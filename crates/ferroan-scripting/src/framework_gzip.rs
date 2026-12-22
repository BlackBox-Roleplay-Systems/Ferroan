// ==++==
//
//  Copyright (c) Microsoft Corporation.  All rights reserved.
//
//  zlib.h -- interface of the 'zlib' general purpose compression library
//  version 1.2.1, November 17th, 2003
//
//  Copyright (C) 1995-2003 Jean-loup Gailly and Mark Adler
//
//  This software is provided 'as-is', without any express or implied
//  warranty.  In no event will the authors be held liable for any damages
//  arising from the use of this software.
//
//  Permission is granted to anyone to use this software for any purpose,
//  including commercial applications, and to alter it and redistribute it
//  freely, subject to the following restrictions:
//
//  1. The origin of this software must not be misrepresented; you must not
//     claim that you wrote the original software. If you use this software
//     in a product, an acknowledgment in the product documentation would be
//     appreciated but is not required.
//  2. Altered source versions must be plainly marked as such, and must not be
//     misrepresented as being the original software.
//  3. This notice may not be removed or altered from any source distribution.
//
//
// ==--==
//
//
// The MIT License (MIT)
//
// Copyright (c) Microsoft Corporation
//
// Permission is hereby granted, free of charge, to any person obtaining a copy
// of this software and associated documentation files (the "Software"), to deal
// in the Software without restriction, including without limitation the rights
// to use, copy, modify, merge, publish, distribute, sublicense, and/or sell
// copies of the Software, and to permit persons to whom the Software is
// furnished to do so, subject to the following conditions:
//
// The above copyright notice and this permission notice shall be included in all
// copies or substantial portions of the Software.
//
// THE SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF ANY KIND, EXPRESS OR
// IMPLIED, INCLUDING BUT NOT LIMITED TO THE WARRANTIES OF MERCHANTABILITY,
// FITNESS FOR A PARTICULAR PURPOSE AND NONINFRINGEMENT. IN NO EVENT SHALL THE
// AUTHORS OR COPYRIGHT HOLDERS BE LIABLE FOR ANY CLAIM, DAMAGES OR OTHER
// LIABILITY, WHETHER IN AN ACTION OF CONTRACT, TORT OR OTHERWISE, ARISING FROM,
// OUT OF OR IN CONNECTION WITH THE SOFTWARE OR THE USE OR OTHER DEALINGS IN THE
// SOFTWARE.
//
//
//
// The managed inflater below (Inflater, InputBuffer, OutputWindow, HuffmanTree and the GZip header and footer
// reading) follows the one in Microsoft's .NET Framework reference source,
// https://github.com/microsoft/referencesource, System/sys/system/IO/compression: Inflater.cs, InputBuffer.cs,
// OutputWindow.cs, HuffmanTree.cs and GZipDecoder.cs. The notice at the top of Inflater.cs (Microsoft, and the
// zlib 1.2.1 licence it carries) is copied above, and the MIT licence that repository states for its files
// follows it. The error messages come from the same source's System.txt resource strings.
// Adapted 2026 by Legion Builds
//
//
//
// gzip as Halcyon's iwStringCodec "gzip" got it from .NET Framework 4.x System.IO.Compression.GZipStream
// (Halcyon targets .NET Framework 4.7.1). .NET 10's GZipStream differs in three ways a script can see:
//  - compression: Framework writes the fixed header 1f 8b 08 00 00000000 04 00 and a stock-zlib level 6 body;
//    .NET 10 writes 00 0a in the last two header bytes and a zlib-ng body (ZlibDeflate reproduces zlib);
//    an empty input gives no bytes at all;
//  - decompression reads the first member only (.NET 10 reads every member);
//  - Framework decompresses with its own managed inflater, read through an 8192-byte input buffer and
//    Stream.CopyTo's 81920-byte reads. A stream that ends early gives what that inflater had handed out
//    (so a short truncated stream gives nothing), a distance before the start of the output reads zeros
//    instead of failing, and bad data fails with the Framework's own messages.
// The inflater below follows the Framework's (Inflater, InputBuffer, OutputWindow, HuffmanTree,
// GZipDecoder) and is checked against Framework 4.8.1 on a 6431-stream fuzz corpus of truncations,
// bit flips and random blocks (IwStringCodecTests.GzipDecodeMatchesFrameworkOnTheFuzzCorpus).
//

// Ported to Rust for Ferroan from
//   Source/Phlox.ScriptEngine/Codecs/FrameworkGzip.cs
//   OpenSim-NGC/OpenSim-Tranquillity @ 7dbaf74dd6d4c520d31875b7e37a31fade29323a.
// Every type, field, constant and branch below carries the C# line it mirrors;
// the C#'s `short` node values are Rust `i16`, and its throwing
// `new InvalidDataException(...)` sites answer this module's `&'static str`
// error. The C#'s five parameterless `new InvalidDataException()` sites (904,
// 907, 913, 919, 935) answer the .NET 10 default message "Found invalid data
// while decoding." here, because the pin's observable behavior on the runtime
// the recording is made on is that message: `InvalidDataException`'s
// parameterless default on .NET 10 is `Messages.GenericInvalidData`'s text,
// and the pin's harness on .NET 10 agrees with the Framework 4.8.1 fuzz corpus
// answers on all 6431 vectors, the parameterless sites among them. One behavior
// differs, and only on input the C# cannot answer either: where the C# would
// let the inflater walk out of its node arrays (an `IndexOutOfRangeException`,
// unrecorded in the pin's corpora and the fuzz corpus), the walk below is
// bounds-checked and answers the `InvalidHuffmanData` message instead of
// faulting. `decompress` takes the output cap the C# has no
// (`script.codec-inflate-bytes`, the answer string's heap bound in bytes), so a
// stream whose output passes the cap is refused instead of decompressed whole.
// Ferroan changes: Copyright (c) 2026 Ferroan contributors.
// SPDX-License-Identifier: MIT

//! The pin's gzip container: `FrameworkGzip.Compress` (FrameworkGzip.cs
//! 88-100) and `FrameworkGzip.Decompress` (108-138), the two the `iwStringCodec`
//! "gzip" arm reaches through `gzipCompress`/`gzipDecompress`
//! (HalcyonStringCodec.cs 712-724).
//!
//! [`compress`] writes the fixed header over a [`crate::zlib_deflate`] body
//! with the CRC-32 and the length, little-endian; [`decompress`] runs the
//! Framework's managed inflater -- first member only, partial output on a
//! truncated stream, zeros for a distance before the output start -- and
//! answers the Framework's own messages on bad data. The two do not share a
//! compressor: compression is zlib 1.2.13 through the port beside this file,
//! decompression is the Framework's inflater, and neither reaches the other's
//! code.

/// The fixed ten-byte header `Compress` writes (FrameworkGzip.cs 86).
const HEADER: [u8; 10] = [0x1f, 0x8b, 0x08, 0x00, 0x00, 0x00, 0x00, 0x00, 0x04, 0x00];

/// What [`decompress`] can answer: a Framework message, or the Ferroan-only
/// output cap. The C# has no refusal of its own for the cap -- a stream the
/// heap cannot hold decompresses whole there and fails at string creation;
/// `script.codec-inflate-bytes` refuses it at the cap instead, and the pin's
/// recording carries no such stream (docs/limits/script.codec-inflate-bytes.md).
#[derive(Debug)]
pub(crate) enum InflateError {
    /// A Framework `InvalidDataException` message, verbatim from `Messages`
    /// (166-177). The C#'s five parameterless `new InvalidDataException()`
    /// sites (904, 907, 913, 919, 935) carry no message of their own, but the
    /// runtime the recording is made on -- .NET 10 -- answers a parameterless
    /// `InvalidDataException` with the default message "Found invalid data
    /// while decoding.", which is `Messages.GenericInvalidData`'s text; the
    /// pin's observable behavior at those five sites is that message, and this
    /// port answers it there (measured: the pin's harness on .NET 10 and the
    /// Framework 4.8.1 corpus answers agree on all 6431 fuzz vectors, the
    /// parameterless sites among them).
    Invalid(&'static str),
    /// The decompressed output passed `max_output` bytes; Ferroan's refusal,
    /// reported through the diagnostics helper by the caller, carrying the
    /// bytes the result held when the stream's next chunk would have passed
    /// the cap.
    OverBudget(usize),
}

/// `Messages` (166-177), the .NET Framework reference source's System.txt
/// strings, verbatim.
mod messages {
    pub(super) const CORRUPTED_GZIP_HEADER: &str = "The magic number in GZip header is not correct. Make sure you are passing in a GZip stream.";
    pub(super) const UNKNOWN_COMPRESSION_MODE: &str =
        "The compression mode specified in GZip header is unknown.";
    pub(super) const UNKNOWN_BLOCK_TYPE: &str = "Unknown block type. Stream might be corrupted.";
    pub(super) const INVALID_BLOCK_LENGTH: &str =
        "Block length does not match with its complement.";
    pub(super) const INVALID_HUFFMAN_DATA: &str =
        "Failed to construct a huffman tree using the length array. The stream might be corrupted.";
    pub(super) const GENERIC_INVALID_DATA: &str = "Found invalid data while decoding.";
    pub(super) const INVALID_CRC: &str =
        "The CRC in GZip footer does not match the CRC calculated from the decompressed data.";
    pub(super) const INVALID_STREAM_SIZE: &str =
        "The stream size in GZip footer does not match the real stream size.";
    pub(super) const UNKNOWN_STATE: &str =
        "Decoder is in some unknown state. This might be caused by corrupted data.";
}

use messages::{
    CORRUPTED_GZIP_HEADER, GENERIC_INVALID_DATA, INVALID_BLOCK_LENGTH, INVALID_CRC,
    INVALID_HUFFMAN_DATA, INVALID_STREAM_SIZE, UNKNOWN_BLOCK_TYPE, UNKNOWN_COMPRESSION_MODE,
    UNKNOWN_STATE,
};

/// `Crc32` (140-164): the table-driven CRC-32, the table `MakeTable` (144-154)
/// builds. `Update` complements before and after the byte loop (158-161).
mod crc32 {
    /// `MakeTable` (144-154), evaluated at compile time: entry `n` is `n`
    /// shifted right through eight rounds of the reflected polynomial.
    const TABLE: [u32; 256] = {
        let mut table = [0u32; 256];
        let mut n = 0u32;
        while n < 256 {
            let mut c = n;
            let mut k = 0;
            while k < 8 {
                c = if c & 1 != 0 {
                    0xEDB8_8320 ^ (c >> 1)
                } else {
                    c >> 1
                };
                k += 1;
            }
            table[n as usize] = c;
            n += 1;
        }
        table
    };

    /// `Update` (156-161).
    pub(super) fn update(crc: u32, b: &[u8]) -> u32 {
        let mut crc = !crc;
        for &byte in b {
            crc = TABLE[((crc ^ byte as u32) & 0xff) as usize] ^ (crc >> 8);
        }
        !crc
    }

    /// `Compute` (163).
    pub(super) fn compute(b: &[u8]) -> u32 {
        update(0, b)
    }
}

/// `Compress` (88-100): the fixed header, the zlib 1.2.13 body from
/// [`crate::zlib_deflate`], then the CRC-32 and the input length, each
/// little-endian (`WriteUInt32`, 102-105). An empty input gives no bytes at
/// all (90), which is Framework 4.x's answer and one of the three ways .NET
/// 10's `GZipStream` differs from it.
pub(crate) fn compress(data: &[u8]) -> Vec<u8> {
    if data.is_empty() {
        return Vec::new();
    }
    let body = crate::zlib_deflate::compress(data);
    let crc = crc32::compute(data);
    let mut result = Vec::with_capacity(HEADER.len() + body.len() + 8);
    result.extend_from_slice(&HEADER);
    result.extend_from_slice(&body);
    result.extend_from_slice(&crc.to_le_bytes());
    result.extend_from_slice(&(data.len() as u32).to_le_bytes());
    result
}

/// `InputBuffer` (179-269): the driver's 8192-byte window onto the
/// compressed stream with the bit-level front on top. The C# reassigns
/// `buffer` on every `SetInput` (251-256) -- always to the same scratch
/// array, at offset 0, after the `BlockCopy` (129) has filled it with the
/// chunk. This one owns the chunk's bytes instead: the `Vec` holds exactly
/// what the scratch array held, and `start`/`end` index it the same way, so
/// the driver may refill its scratch while the inflater holds the window --
/// the C# has no borrow to hold, and the bytes are the same either way.
/// `bit_buffer` holds at most 23 valid bits (15 after `TryLoad16Bits`'s
/// second load, 8 more from `EnsureBitsAvailable`), so every shift below
/// stands under the width.
struct InputBuffer {
    buffer: Vec<u8>,
    start: usize,
    end: usize,
    bit_buffer: u32,
    bits_in_buffer: i32,
}

impl InputBuffer {
    fn new() -> Self {
        Self {
            buffer: Vec::new(),
            start: 0,
            end: 0,
            bit_buffer: 0,
            bits_in_buffer: 0,
        }
    }

    /// `AvailableBits` (187).
    fn available_bits(&self) -> i32 {
        self.bits_in_buffer
    }

    /// `AvailableBytes` (188): the window's whole bytes plus the bit
    /// buffer's.
    fn available_bytes(&self) -> usize {
        (self.end - self.start) + (self.bits_in_buffer / 8) as usize
    }

    /// `NeedsInput` (249).
    fn needs_input(&self) -> bool {
        self.start == self.end
    }

    /// `SetInput` (251-256): takes the driver's chunk. The chunk lands at
    /// the front of the owned storage, so `start`/`end` stand at 0 and
    /// `length` -- the C#'s `offset`/`offset + length` into the scratch
    /// array, which the one call site passes at offset 0 (596 from 131).
    fn set_input(&mut self, buffer: &[u8], offset: usize, length: usize) {
        self.buffer.clear();
        self.buffer
            .extend_from_slice(&buffer[offset..offset + length]);
        self.start = 0;
        self.end = length;
    }

    /// `EnsureBitsAvailable` (190-205): loads whole bytes until the bit
    /// buffer holds `count` bits, answering false at the window's end. The
    /// second load (199-201) stands for a `count` past 8, which no caller
    /// passes; it is here as the C# has it.
    fn ensure_bits_available(&mut self, count: i32) -> bool {
        if self.bits_in_buffer < count {
            if self.needs_input() {
                return false;
            }
            self.bit_buffer |= (self.buffer[self.start] as u32) << (self.bits_in_buffer as u32);
            self.start += 1;
            self.bits_in_buffer += 8;
            if self.bits_in_buffer < count {
                if self.needs_input() {
                    return false;
                }
                self.bit_buffer |= (self.buffer[self.start] as u32) << (self.bits_in_buffer as u32);
                self.start += 1;
                self.bits_in_buffer += 8;
            }
        }
        true
    }

    /// `TryLoad16Bits` (207-219): the peek `GetNextSymbol` reads through; it
    /// loads without the `NeedsInput` refusal, so a short window peeks short.
    fn try_load_16_bits(&mut self) -> u32 {
        if self.bits_in_buffer < 8 {
            if self.start < self.end {
                self.bit_buffer |= (self.buffer[self.start] as u32) << (self.bits_in_buffer as u32);
                self.start += 1;
                self.bits_in_buffer += 8;
            }
            if self.start < self.end {
                self.bit_buffer |= (self.buffer[self.start] as u32) << (self.bits_in_buffer as u32);
                self.start += 1;
                self.bits_in_buffer += 8;
            }
        } else if self.bits_in_buffer < 16 && self.start < self.end {
            self.bit_buffer |= (self.buffer[self.start] as u32) << (self.bits_in_buffer as u32);
            self.start += 1;
            self.bits_in_buffer += 8;
        }
        self.bit_buffer
    }

    /// `GetBits` (221-228): the low `count` bits, or -1 at the window's end.
    /// The C#'s `(int)(bitBuffer & (((uint)1 << count) - 1))` is the same
    /// mask; `count` stands at 8 or below at every call site.
    fn get_bits(&mut self, count: i32) -> i32 {
        if !self.ensure_bits_available(count) {
            return -1;
        }
        let result = (self.bit_buffer & ((1u32 << (count as u32)) - 1)) as i32;
        self.bit_buffer >>= count as u32;
        self.bits_in_buffer -= count;
        result
    }

    /// `CopyTo` (230-247): the bit buffer's whole bytes first, then the
    /// window's. `offset + length` stays inside `output`: the one caller
    /// (`OutputWindow::copy_from`) hands it the window, whose size bounds the
    /// request.
    fn copy_to(&mut self, output: &mut [u8], offset: usize, mut length: usize) -> usize {
        let mut offset = offset;
        let mut bytes_from_bit_buffer = 0usize;
        while self.bits_in_buffer > 0 && length > 0 {
            output[offset] = self.bit_buffer as u8;
            offset += 1;
            self.bit_buffer >>= 8;
            self.bits_in_buffer -= 8;
            length -= 1;
            bytes_from_bit_buffer += 1;
        }
        if length == 0 {
            return bytes_from_bit_buffer;
        }
        let avail = self.end - self.start;
        if length > avail {
            length = avail;
        }
        output[offset..offset + length]
            .copy_from_slice(&self.buffer[self.start..self.start + length]);
        self.start += length;
        bytes_from_bit_buffer + length
    }

    /// `SkipBits` (258-262). The C#'s `uint >>= n` masks `n` to the word; the
    /// callers pass a code's length, 15 or below (508-511), so the shift
    /// stands under the width here as it stands under 32 there.
    fn skip_bits(&mut self, n: i32) {
        self.bit_buffer >>= n as u32;
        self.bits_in_buffer -= n;
    }

    /// `SkipToByteBoundary` (264-268).
    fn skip_to_byte_boundary(&mut self) {
        let drop = self.bits_in_buffer % 8;
        self.bit_buffer >>= drop as u32;
        self.bits_in_buffer -= drop;
    }
}

/// `OutputWindow`'s size (273-274).
const WINDOW_SIZE: usize = 32768;
const WINDOW_MASK: usize = 32767;

/// `OutputWindow` (271-360): the 32768-byte ring the inflater decodes into.
/// The C#'s array is a heap allocation; so is the `Vec` here.
struct OutputWindow {
    window: Vec<u8>,
    end: usize,
    bytes_used: usize,
}

impl OutputWindow {
    fn new() -> Self {
        Self {
            window: vec![0u8; WINDOW_SIZE],
            end: 0,
            bytes_used: 0,
        }
    }

    /// `Write` (279-284): one literal.
    fn write(&mut self, b: u8) {
        self.window[self.end] = b;
        self.end = (self.end + 1) & WINDOW_MASK;
        self.bytes_used += 1;
    }

    /// `WriteLengthDistance` (286-312): a match out of the ring. The three
    /// shapes are the C#'s: the run inside the ring with no overlap, the run
    /// inside the ring with the source overtaken by the writes (the repeat
    /// case, byte by byte as 300 has it), and the run crossing the ring's end
    /// (masked, byte by byte as 305-310 has it). `bytes_used` takes the whole
    /// length up front (288), as there.
    fn write_length_distance(&mut self, length: i32, distance: i32) {
        self.bytes_used += length as usize;
        // 289: the C#'s `(end - distance) & WindowMask` on an `int` can go
        // negative before the mask; the mask lands the same bits here.
        let copy_start = ((self.end as i32 - distance) & WINDOW_MASK as i32) as usize;
        let border = WINDOW_SIZE as i32 - length;
        if copy_start as i32 <= border && (self.end as i32) < border {
            if length <= distance {
                // 295: `Array.Copy` over regions that cannot overlap -- with
                // `length <= distance`, `copy_start + length` stands at or
                // before `end`, and `end + length` short of the ring's end --
                // so the byte loop is the same copy.
                for i in 0..length {
                    let b = self.window[copy_start + i as usize];
                    self.window[self.end + i as usize] = b;
                }
                self.end += length as usize;
            } else {
                let mut copy_start = copy_start;
                let mut end = self.end;
                let mut length = length;
                while length > 0 {
                    self.window[end] = self.window[copy_start];
                    end += 1;
                    copy_start += 1;
                    length -= 1;
                }
                self.end = end;
            }
        } else {
            let mut copy_start = copy_start;
            let mut end = self.end;
            let mut length = length;
            while length > 0 {
                self.window[end] = self.window[copy_start];
                end = (end + 1) & WINDOW_MASK;
                copy_start = (copy_start + 1) & WINDOW_MASK;
                length -= 1;
            }
            self.end = end;
        }
    }

    /// `CopyFrom` (314-331): into the ring from the input, the run split at
    /// the ring's end when it wraps (318-323). The length takes the smallest
    /// of the three bounds (316).
    fn copy_from(&mut self, input: &mut InputBuffer, length: i32) -> i32 {
        let mut length = length;
        let avail = input.available_bytes() as i32;
        if avail < length {
            length = avail;
        }
        let free = WINDOW_SIZE as i32 - self.bytes_used as i32;
        if free < length {
            length = free;
        }
        let tail_len = WINDOW_SIZE as i32 - self.end as i32;
        let mut copied: i32;
        if length > tail_len {
            copied = input.copy_to(&mut self.window, self.end, tail_len as usize) as i32;
            if copied == tail_len {
                copied += input.copy_to(&mut self.window, 0, (length - tail_len) as usize) as i32;
            }
        } else {
            copied = input.copy_to(&mut self.window, self.end, length as usize) as i32;
        }
        self.end = (self.end + copied as usize) & WINDOW_MASK;
        self.bytes_used += copied as usize;
        copied
    }

    /// `FreeBytes` (333) and `AvailableBytes` (334).
    fn free_bytes(&self) -> i32 {
        WINDOW_SIZE as i32 - self.bytes_used as i32
    }

    fn available_bytes(&self) -> i32 {
        self.bytes_used as i32
    }

    /// `CopyTo` (336-359): drains the oldest `length` bytes -- bounded by
    /// `bytes_used` (339-347) -- to `output` at `offset`, splitting the run at
    /// the ring's end when it wraps. `offset + length` stays inside `output`:
    /// the caller hands it the copy buffer's remaining space.
    fn copy_to(&mut self, output: &mut [u8], offset: usize, length: usize) -> usize {
        let mut offset = offset as i32;
        let mut length = length as i32;
        let copy_end: i32;
        if length > self.bytes_used as i32 {
            copy_end = self.end as i32;
            length = self.bytes_used as i32;
        } else {
            // 346: `end - bytesUsed + length` can go negative before the mask;
            // the mask lands the same bits here.
            copy_end = ((self.end as i32) - (self.bytes_used as i32) + length) & WINDOW_MASK as i32;
        }
        let copied = length;
        let tail_len = length - copy_end;
        if tail_len > 0 {
            // 352: the run's tail, at the ring's end. `tail_len` stands at or
            // below `length`, which the caller bounded by `output`'s free
            // space, and `start + tail_len` at or below the ring's size.
            let start = (WINDOW_SIZE as i32 - tail_len) as usize;
            let end = start + tail_len as usize;
            output[offset as usize..(offset + tail_len) as usize]
                .copy_from_slice(&self.window[start..end]);
            offset += tail_len;
            length = copy_end;
        }
        // 356: the run's head -- the whole of it when the tail stood at or
        // below zero, `copy_end` bytes from the ring's start after the split.
        let start = (copy_end - length) as usize;
        output[offset as usize..(offset + length) as usize]
            .copy_from_slice(&self.window[start..copy_end as usize]);
        self.bytes_used -= copied as usize;
        copied as usize
    }
}

/// `HuffmanTree`'s element counts (364-367).
const MAX_LITERAL_TREE_ELEMENTS: usize = 288;
const MAX_DIST_TREE_ELEMENTS: usize = 32;
const END_OF_BLOCK_CODE: usize = 256;
const NUMBER_OF_CODE_LENGTH_TREE_ELEMENTS: usize = 19;

/// `HuffmanTree` (362-514): a block's decoded Huffman tables. The C# keeps
/// two `static readonly` trees (376-377) that 670-671 hands to the inflater;
/// `Inflater::new` builds the same two per inflater from the same hardcoded
/// lengths -- the values cannot differ, and building them inside the fallible
/// constructor keeps `CreateTable`'s two throws (458, 481) structured here
/// instead of behind a static initializer. The `short` node values are `i16`;
/// a zero-length slot reads as 0, and the walk's node indices are the
/// negations of the `avail` counter (477-487).
struct HuffmanTree {
    table_bits: i32,
    table: Vec<i16>,
    left: Vec<i16>,
    right: Vec<i16>,
    code_lengths: Vec<u8>,
    table_mask: i32,
}

impl HuffmanTree {
    /// The constructor (379-385): `tableBits` is 9 for the 288-entry literal
    /// tree, 7 for everything else, and `CreateTable` fills the tables.
    fn new(code_lengths: &[u8]) -> Result<Self, &'static str> {
        let table_bits = if code_lengths.len() == MAX_LITERAL_TREE_ELEMENTS {
            9
        } else {
            7
        };
        let mut tree = Self {
            table_bits,
            table: vec![0i16; 1usize << table_bits],
            left: vec![0i16; 2 * code_lengths.len()],
            right: vec![0i16; 2 * code_lengths.len()],
            code_lengths: code_lengths.to_vec(),
            table_mask: (1 << table_bits) - 1,
        };
        tree.create_table()?;
        Ok(tree)
    }

    /// `GetStaticLiteralTreeLength` (387-395).
    fn static_literal_tree_lengths() -> [u8; MAX_LITERAL_TREE_ELEMENTS] {
        let mut lengths = [0u8; MAX_LITERAL_TREE_ELEMENTS];
        lengths[0..144].fill(8);
        lengths[144..256].fill(9);
        lengths[256..280].fill(7);
        lengths[280..].fill(8);
        lengths
    }

    /// `GetStaticDistanceTreeLength` (397-402).
    fn static_distance_tree_lengths() -> [u8; MAX_DIST_TREE_ELEMENTS] {
        [5u8; MAX_DIST_TREE_ELEMENTS]
    }

    /// `BitReverse` (404-414): the code's bits reversed over `length` places.
    fn bit_reverse(code: u32, length: i32) -> u32 {
        let mut new_code = 0u32;
        let mut code = code;
        let mut length = length;
        loop {
            new_code |= code & 1;
            new_code <<= 1;
            code >>= 1;
            length -= 1;
            if length <= 0 {
                break;
            }
        }
        new_code >> 1
    }

    /// `CalculateHuffmanCode` (416-439) and `CreateTable` (441-491), in the
    /// C#'s order: the canonical codes over the length counts, then the table
    /// and the overflow nodes.
    fn create_table(&mut self) -> Result<(), &'static str> {
        // CalculateHuffmanCode (416-439). A length over 16 would run the
        // count array over; the lengths that reach here are the statics'
        // 5/7/8/9, the code-length tree's 3-bit values (873) and the code
        // list's, which 890 keeps at 15 or below.
        let mut bit_length_count = [0u32; 17];
        for &len in &self.code_lengths {
            bit_length_count[len as usize] += 1;
        }
        bit_length_count[0] = 0;
        let mut next_code = [0u32; 17];
        let mut temp_code = 0u32;
        for bits in 1..=16u32 {
            temp_code = (temp_code + bit_length_count[(bits - 1) as usize]) << 1;
            next_code[bits as usize] = temp_code;
        }
        let mut code_array = vec![0u32; MAX_LITERAL_TREE_ELEMENTS];
        for (i, &len) in self.code_lengths.iter().enumerate() {
            let len = len as i32;
            if len > 0 {
                code_array[i] = Self::bit_reverse(next_code[len as usize], len);
                next_code[len as usize] += 1;
            }
        }

        // CreateTable (441-491).
        let mut avail = self.code_lengths.len() as i16;
        for ch in 0..self.code_lengths.len() {
            let len = self.code_lengths[ch] as i32;
            if len > 0 {
                let mut start = code_array[ch] as i32;
                if len <= self.table_bits {
                    let increment = 1 << len;
                    if start >= increment {
                        return Err(INVALID_HUFFMAN_DATA);
                    }
                    let locs = 1i32 << (self.table_bits - len);
                    for _ in 0..locs {
                        self.table[start as usize] = ch as i16;
                        start += increment;
                    }
                } else {
                    let mut overflow_bits = len - self.table_bits;
                    let mut code_bit_mask: i32 = 1 << self.table_bits;
                    let mut index = (start & ((1 << self.table_bits) - 1)) as usize;
                    // 471-487: the walk reads `table` first, then `left` or
                    // `right` by the code's next bit; `in_table` and
                    // `go_left` say which array `index` stands in. The C#
                    // indexes the two node arrays at `-value` without a bound
                    // (483, 487) and faults past `2 * Length` slots on a tree
                    // no valid stream builds; the checks below answer the
                    // tree's own message there instead (the file header
                    // records the divergence).
                    let mut in_table = true;
                    let mut go_left = false;
                    loop {
                        let mut value = if in_table {
                            self.table[index]
                        } else if go_left {
                            self.left[index]
                        } else {
                            self.right[index]
                        };
                        if value == 0 {
                            let node = -avail;
                            if in_table {
                                self.table[index] = node;
                            } else if go_left {
                                self.left[index] = node;
                            } else {
                                self.right[index] = node;
                            }
                            value = node;
                            avail = avail.wrapping_add(1);
                        }
                        if value > 0 {
                            return Err(INVALID_HUFFMAN_DATA);
                        }
                        go_left = (start & code_bit_mask) == 0;
                        in_table = false;
                        index = (-value) as usize;
                        if index >= self.left.len() || index >= self.right.len() {
                            return Err(INVALID_HUFFMAN_DATA);
                        }
                        code_bit_mask <<= 1;
                        overflow_bits -= 1;
                        if overflow_bits == 0 {
                            break;
                        }
                    }
                    if go_left {
                        self.left[index] = ch as i16;
                    } else {
                        self.right[index] = ch as i16;
                    }
                }
            }
        }
        Ok(())
    }

    /// `GetNextSymbol` (493-513): -1 when the window cannot carry the code,
    /// the symbol otherwise; a code of no length or a walk off the tree's
    /// leaves is the invalid-Huffman-data throw.
    fn get_next_symbol(&self, input: &mut InputBuffer) -> Result<i32, &'static str> {
        let bit_buffer = input.try_load_16_bits();
        if input.available_bits() == 0 {
            return Ok(-1);
        }
        let mut symbol = self.table[(bit_buffer & self.table_mask as u32) as usize] as i32;
        if symbol < 0 {
            let mut mask: u32 = 1u32 << (self.table_bits as u32);
            loop {
                symbol = -symbol;
                let idx = symbol as usize;
                if idx >= self.left.len() || idx >= self.right.len() {
                    // 504: the C# indexes `left`/`right` here without a bound
                    // and faults past the arrays; the header records the
                    // divergence.
                    return Err(INVALID_HUFFMAN_DATA);
                }
                symbol = if (bit_buffer & mask) == 0 {
                    self.left[idx]
                } else {
                    self.right[idx]
                } as i32;
                mask <<= 1;
                if symbol >= 0 {
                    break;
                }
            }
        }
        // 508: the table and the walk hold only leaf values below the length
        // array's size, or 0 for an empty slot.
        let code_length = self.code_lengths[symbol as usize] as i32;
        if code_length <= 0 {
            return Err(INVALID_HUFFMAN_DATA);
        }
        if code_length > input.available_bits() {
            return Ok(-1);
        }
        input.skip_bits(code_length);
        Ok(symbol)
    }
}

/// `State` (516-541), as `i32` constants: the C# enum's explicit
/// discriminants, kept numeric because the machine arithmetic and ordering on
/// the enum are part of it -- 731's `state += 1`, 723's
/// `state - State.UncompressedByte1` and 686's `state < State.DecodeTop`. The
/// C# leaves 1 and 14 unassigned; no branch produces them.
const READING_HEADER: i32 = 0;
const READING_BFINAL: i32 = 2;
const READING_BTYPE: i32 = 3;
const READING_NUM_LIT_CODES: i32 = 4;
const READING_NUM_DIST_CODES: i32 = 5;
const READING_NUM_CODE_LENGTH_CODES: i32 = 6;
const READING_CODE_LENGTH_CODES: i32 = 7;
const READING_TREE_CODES_BEFORE: i32 = 8;
const READING_TREE_CODES_AFTER: i32 = 9;
const DECODE_TOP: i32 = 10;
const HAVE_INITIAL_LENGTH: i32 = 11;
const HAVE_FULL_LENGTH: i32 = 12;
const HAVE_DIST_CODE: i32 = 13;
const UNCOMPRESSED_ALIGNING: i32 = 15;
const UNCOMPRESSED_BYTE1: i32 = 16;
const UNCOMPRESSED_BYTE2: i32 = 17;
const UNCOMPRESSED_BYTE3: i32 = 18;
const UNCOMPRESSED_BYTE4: i32 = 19;
const DECODING_UNCOMPRESSED: i32 = 20;
const START_READING_FOOTER: i32 = 21;
const READING_FOOTER: i32 = 22;
const VERIFYING_FOOTER: i32 = 23;
const DONE: i32 = 24;

/// `HeaderState` (543-548): the gzip header's byte positions; the footer
/// reuses two of them (587, 1072, 1084). Equality is the only test the C#
/// makes on it, so the enum needs no ordering.
#[derive(Clone, Copy, PartialEq, Eq)]
enum HeaderState {
    ReadingId1,
    ReadingId2,
    ReadingCm,
    ReadingFlg,
    ReadingMmTime,
    ReadingXfl,
    ReadingOs,
    ReadingXLen1,
    ReadingXLen2,
    ReadingXLenData,
    ReadingFileName,
    ReadingComment,
    ReadingCrc16Part1,
    ReadingCrc16Part2,
    Done,
    ReadingCrc,
    ReadingFileSize,
}

/// The block types (561).
const BLOCK_UNCOMPRESSED: i32 = 0;
const BLOCK_STATIC: i32 = 1;
const BLOCK_DYNAMIC: i32 = 2;

/// The inflater's tables (552-559), verbatim.
const EXTRA_LENGTH_BITS: [i32; 29] = [
    0, 0, 0, 0, 0, 0, 0, 0, 1, 1, 1, 1, 2, 2, 2, 2, 3, 3, 3, 3, 4, 4, 4, 4, 5, 5, 5, 5, 0,
];
const LENGTH_BASE: [i32; 29] = [
    3, 4, 5, 6, 7, 8, 9, 10, 11, 13, 15, 17, 19, 23, 27, 31, 35, 43, 51, 59, 67, 83, 99, 115, 131,
    163, 195, 227, 258,
];
const DISTANCE_BASE_POSITION: [i32; 32] = [
    1, 2, 3, 4, 5, 7, 9, 13, 17, 25, 33, 49, 65, 97, 129, 193, 257, 385, 513, 769, 1025, 1537,
    2049, 3073, 4097, 6145, 8193, 12289, 16385, 24577, 0, 0,
];
const CODE_ORDER: [u8; 19] = [
    16, 17, 18, 0, 8, 7, 9, 6, 10, 5, 11, 4, 12, 3, 13, 2, 14, 1, 15,
];
/// 556-559: the static block's five-bit distance codes read through this
/// table; the first entry maps code 0 to distance 0, and 832's `+ 1` turns it
/// into distance 1, as the C# does.
const STATIC_DISTANCE_TREE_TABLE: [i32; 32] = [
    0x00, 0x10, 0x08, 0x18, 0x04, 0x14, 0x0c, 0x1c, 0x02, 0x12, 0x0a, 0x1a, 0x06, 0x16, 0x0e, 0x1e,
    0x01, 0x11, 0x09, 0x19, 0x05, 0x15, 0x0d, 0x1d, 0x03, 0x13, 0x0b, 0x1b, 0x07, 0x17, 0x0f, 0x1f,
];

/// `Inflater` (550-1097): the state machine. Every field keeps the C#'s name
/// and default; `literal_length_tree` and `distance_tree` are `Option`
/// because the C# declares them nullable (565-566) and assigns them at
/// 670-671 and 936-937 -- the `None` answers below are the unreachable arms
/// the C#'s null references would fault on.
struct Inflater {
    output: OutputWindow,
    input: InputBuffer,
    literal_length_tree: Option<HuffmanTree>,
    distance_tree: Option<HuffmanTree>,
    state: i32,
    bfinal: i32,
    block_type: i32,
    block_length_buffer: [u8; 4],
    block_length: i32,
    length: i32,
    distance_code: i32,
    extra_bits: i32,
    loop_counter: i32,
    literal_length_code_count: i32,
    distance_code_count: i32,
    code_length_code_count: i32,
    code_array_size: i32,
    length_code: i32,
    code_list: [u8; MAX_LITERAL_TREE_ELEMENTS + MAX_DIST_TREE_ELEMENTS],
    code_length_tree_code_length: [u8; NUMBER_OF_CODE_LENGTH_TREE_ELEMENTS],
    code_length_tree: Option<HuffmanTree>,
    gzip_header_substate: HeaderState,
    gzip_footer_substate: HeaderState,
    gzip_header_flag: i32,
    gzip_header_xlen: i32,
    expected_crc32: u32,
    expected_output_stream_size_modulo: u32,
    gzip_loop_counter: i32,
    actual_crc32: u32,
    /// 594's `long`, masked to 32 bits at every step (609): a `u32` wrap is
    /// the same value.
    actual_stream_size_modulo: u32,
}

impl Inflater {
    fn new() -> Result<Self, &'static str> {
        // The two static trees (376-377, 670-671), built per inflater: the
        // lengths are hardcoded and the tables they build cannot throw (both
        // are complete canonical codes), so the `?` never fires.
        let literal_length_tree = HuffmanTree::new(&HuffmanTree::static_literal_tree_lengths())?;
        let distance_tree = HuffmanTree::new(&HuffmanTree::static_distance_tree_lengths())?;
        Ok(Self {
            output: OutputWindow::new(),
            input: InputBuffer::new(),
            literal_length_tree: Some(literal_length_tree),
            distance_tree: Some(distance_tree),
            state: READING_HEADER,        // 567
            bfinal: 0,                    // 568
            block_type: 0,                // 569
            block_length_buffer: [0; 4],  // 570
            block_length: 0,              // 571
            length: 0,                    // 572
            distance_code: 0,             // 573
            extra_bits: 0,                // 574
            loop_counter: 0,              // 575
            literal_length_code_count: 0, // 576
            distance_code_count: 0,       // 577
            code_length_code_count: 0,    // 578
            code_array_size: 0,           // 579
            length_code: 0,               // 580
            code_list: [0; MAX_LITERAL_TREE_ELEMENTS + MAX_DIST_TREE_ELEMENTS], // 581
            code_length_tree_code_length: [0; NUMBER_OF_CODE_LENGTH_TREE_ELEMENTS], // 582
            code_length_tree: None,       // 583
            gzip_header_substate: HeaderState::ReadingId1, // 586
            gzip_footer_substate: HeaderState::ReadingCrc, // 587
            gzip_header_flag: 0,          // 588
            gzip_header_xlen: 0,          // 589
            expected_crc32: 0,            // 590
            expected_output_stream_size_modulo: 0, // 591
            gzip_loop_counter: 0,         // 592
            actual_crc32: 0,              // 593
            actual_stream_size_modulo: 0, // 594
        })
    }
}

impl Inflater {
    /// `SetInput` (596).
    fn set_input(&mut self, buffer: &[u8], offset: usize, length: usize) {
        self.input.set_input(buffer, offset, length);
    }

    /// `Finished` (598).
    fn finished(&self) -> bool {
        self.state == DONE || self.state == VERIFYING_FOOTER
    }

    /// `Inflate` (600-622): `DeflateStream.Read` over the window. The CRC and
    /// the size modulo take the bytes as they are copied out (608-609), and
    /// the footer verifies once the window has drained (617-620).
    fn inflate(
        &mut self,
        bytes: &mut [u8],
        offset: usize,
        mut length: usize,
    ) -> Result<usize, &'static str> {
        let mut offset = offset;
        let mut count = 0usize;
        loop {
            let copied = self.output.copy_to(bytes, offset, length);
            if copied > 0 {
                self.actual_crc32 =
                    crc32::update(self.actual_crc32, &bytes[offset..offset + copied]);
                self.actual_stream_size_modulo =
                    self.actual_stream_size_modulo.wrapping_add(copied as u32);
                offset += copied;
                count += copied;
                length -= copied;
            }
            if length == 0 {
                break;
            }
            if self.finished() {
                break;
            }
            if !self.decode()? {
                break;
            }
        }
        if self.state == VERIFYING_FOOTER && self.output.available_bytes() == 0 {
            self.validate()?;
        }
        Ok(count)
    }

    /// `Validate` (624-628): the footer's two checks.
    fn validate(&self) -> Result<(), &'static str> {
        if self.expected_crc32 != self.actual_crc32 {
            return Err(INVALID_CRC);
        }
        if self.expected_output_stream_size_modulo != self.actual_stream_size_modulo {
            return Err(INVALID_STREAM_SIZE);
        }
        Ok(())
    }

    /// `Decode` (630-704): one step of the machine. The three `if` groups run
    /// in sequence (637, 649, 656, 684), so one call can carry the header, a
    /// block header and a run of symbols; the re-entries land wherever the
    /// state stands.
    fn decode(&mut self) -> Result<bool, &'static str> {
        let mut eob = false;

        if self.finished() {
            return Ok(true);
        }

        if self.state == READING_HEADER {
            if !self.read_header()? {
                return Ok(false);
            }
            self.state = READING_BFINAL;
        } else if self.state == START_READING_FOOTER || self.state == READING_FOOTER {
            // 642: nothing ever assigns `READING_FOOTER` -- 516-541 declares
            // it and this line is its only reference -- so the second test
            // never holds; it stands as the C# has it.
            if !self.read_footer()? {
                return Ok(false);
            }
            self.state = VERIFYING_FOOTER;
            return Ok(true);
        }

        if self.state == READING_BFINAL {
            if !self.input.ensure_bits_available(1) {
                return Ok(false);
            }
            self.bfinal = self.input.get_bits(1);
            self.state = READING_BTYPE;
        }

        if self.state == READING_BTYPE {
            if !self.input.ensure_bits_available(2) {
                self.state = READING_BTYPE;
                return Ok(false);
            }
            self.block_type = self.input.get_bits(2);
            if self.block_type == BLOCK_DYNAMIC {
                self.state = READING_NUM_LIT_CODES;
            } else if self.block_type == BLOCK_STATIC {
                // 670-671: the C# assigns the two static trees here, so a
                // static block that follows a dynamic block decodes its
                // literals through the static tree and not the previous
                // block's dynamic one -- the dynamic header overwrites the
                // same two fields at 936-937. The lengths are hardcoded and
                // the tables they build cannot throw (both are complete
                // canonical codes), so the `?` never fires.
                self.literal_length_tree = Some(HuffmanTree::new(
                    &HuffmanTree::static_literal_tree_lengths(),
                )?);
                self.distance_tree = Some(HuffmanTree::new(
                    &HuffmanTree::static_distance_tree_lengths(),
                )?);
                self.state = DECODE_TOP;
            } else if self.block_type == BLOCK_UNCOMPRESSED {
                self.state = UNCOMPRESSED_ALIGNING;
            } else {
                return Err(UNKNOWN_BLOCK_TYPE);
            }
        }

        let result = if self.block_type == BLOCK_DYNAMIC {
            if self.state < DECODE_TOP {
                self.decode_dynamic_block_header()?
            } else {
                self.decode_block(&mut eob)?
            }
        } else if self.block_type == BLOCK_STATIC {
            self.decode_block(&mut eob)?
        } else if self.block_type == BLOCK_UNCOMPRESSED {
            self.decode_uncompressed_block(&mut eob)?
        } else {
            return Err(UNKNOWN_BLOCK_TYPE);
        };

        if eob && self.bfinal != 0 {
            self.state = START_READING_FOOTER;
        }
        Ok(result)
    }

    /// `DecodeUncompressedBlock` (706-748): a stored block's four length
    /// bytes, then the run out of the input. The C#'s `goto case` (716) is the
    /// loop re-entry: the aligning arm sets the state and the next pass runs
    /// the byte arm.
    fn decode_uncompressed_block(&mut self, end_of_block: &mut bool) -> Result<bool, &'static str> {
        *end_of_block = false;
        loop {
            match self.state {
                UNCOMPRESSED_ALIGNING => {
                    self.input.skip_to_byte_boundary();
                    self.state = UNCOMPRESSED_BYTE1;
                }
                UNCOMPRESSED_BYTE1 | UNCOMPRESSED_BYTE2 | UNCOMPRESSED_BYTE3
                | UNCOMPRESSED_BYTE4 => {
                    let bits = self.input.get_bits(8);
                    if bits < 0 {
                        return Ok(false);
                    }
                    self.block_length_buffer[(self.state - UNCOMPRESSED_BYTE1) as usize] =
                        bits as u8;
                    if self.state == UNCOMPRESSED_BYTE4 {
                        self.block_length = self.block_length_buffer[0] as i32
                            + self.block_length_buffer[1] as i32 * 256;
                        let complement = self.block_length_buffer[2] as i32
                            + self.block_length_buffer[3] as i32 * 256;
                        // 728: the C#'s `(ushort)` casts truncate both sides;
                        // `!complement` is its `~blockLengthComplement`.
                        if (self.block_length as u16) != ((!complement) as u16) {
                            return Err(INVALID_BLOCK_LENGTH);
                        }
                    }
                    self.state += 1;
                }
                DECODING_UNCOMPRESSED => {
                    let bytes_copied = self.output.copy_from(&mut self.input, self.block_length);
                    self.block_length -= bytes_copied;
                    if self.block_length == 0 {
                        self.state = READING_BFINAL;
                        *end_of_block = true;
                        return Ok(true);
                    }
                    if self.output.free_bytes() == 0 {
                        return Ok(true);
                    }
                    return Ok(false);
                }
                _ => return Err(UNKNOWN_STATE),
            }
        }
    }

    /// `DecodeBlock` (750-843): the compressed block's symbols while the
    /// window has room. `free_bytes` is the C#'s local (753), re-read per
    /// call; the `goto case` chains (793, 807, 820) run as the helper calls
    /// below, and the standalone arms are the re-entries 799, 806 and 819
    /// leave when the window runs out mid-pair.
    fn decode_block(&mut self, end_of_block_code_seen: &mut bool) -> Result<bool, &'static str> {
        *end_of_block_code_seen = false;
        let mut free_bytes = self.output.free_bytes();
        while free_bytes > 258 {
            match self.state {
                DECODE_TOP => {
                    // 760: the dispatcher (684-692) reaches `DecodeBlock` only
                    // with a tree set; the C#'s null reference here is
                    // unreachable, and this is the arm it would fault on.
                    let tree = match &self.literal_length_tree {
                        Some(tree) => tree,
                        None => return Err(UNKNOWN_STATE),
                    };
                    let symbol = tree.get_next_symbol(&mut self.input)?;
                    if symbol < 0 {
                        return Ok(false);
                    }
                    if symbol < 256 {
                        self.output.write(symbol as u8);
                        free_bytes -= 1;
                    } else if symbol == END_OF_BLOCK_CODE as i32 {
                        *end_of_block_code_seen = true;
                        self.state = READING_BFINAL;
                        return Ok(true);
                    } else {
                        let mut symbol = symbol - 257;
                        if symbol < 8 {
                            symbol += 3;
                            self.extra_bits = 0;
                        } else if symbol == 28 {
                            symbol = 258;
                            self.extra_bits = 0;
                        } else {
                            // 788: the C#'s `symbol < 0` stands unreachable
                            // here as well; both tests are its.
                            if symbol < 0 || symbol as usize >= EXTRA_LENGTH_BITS.len() {
                                return Err(GENERIC_INVALID_DATA);
                            }
                            self.extra_bits = EXTRA_LENGTH_BITS[symbol as usize];
                        }
                        self.length = symbol;
                        if !self.have_initial_length()? {
                            return Ok(false);
                        }
                        if !self.have_full_length()? {
                            return Ok(false);
                        }
                        if !self.have_dist_code(&mut free_bytes)? {
                            return Ok(false);
                        }
                    }
                }
                HAVE_INITIAL_LENGTH => {
                    if !self.have_initial_length()? {
                        return Ok(false);
                    }
                    if !self.have_full_length()? {
                        return Ok(false);
                    }
                    if !self.have_dist_code(&mut free_bytes)? {
                        return Ok(false);
                    }
                }
                HAVE_FULL_LENGTH => {
                    if !self.have_full_length()? {
                        return Ok(false);
                    }
                    if !self.have_dist_code(&mut free_bytes)? {
                        return Ok(false);
                    }
                }
                HAVE_DIST_CODE => {
                    if !self.have_dist_code(&mut free_bytes)? {
                        return Ok(false);
                    }
                }
                _ => return Err(UNKNOWN_STATE),
            }
        }
        Ok(true)
    }

    /// `DecodeBlock`'s `HaveInitialLength` case (796-807): the match length's
    /// extra bits over `length_base`.
    fn have_initial_length(&mut self) -> Result<bool, &'static str> {
        if self.extra_bits > 0 {
            self.state = HAVE_INITIAL_LENGTH;
            let bits = self.input.get_bits(self.extra_bits);
            if bits < 0 {
                return Ok(false);
            }
            if self.length < 0 || self.length as usize >= LENGTH_BASE.len() {
                return Err(GENERIC_INVALID_DATA);
            }
            self.length = LENGTH_BASE[self.length as usize] + bits;
        }
        self.state = HAVE_FULL_LENGTH;
        Ok(true)
    }

    /// `DecodeBlock`'s `HaveFullLength` case (808-820): the distance code,
    /// from the tree in a dynamic block or the five-bit table in a static one.
    fn have_full_length(&mut self) -> Result<bool, &'static str> {
        if self.block_type == BLOCK_DYNAMIC {
            let tree = match &self.distance_tree {
                Some(tree) => tree,
                None => return Err(UNKNOWN_STATE),
            };
            self.distance_code = tree.get_next_symbol(&mut self.input)?;
        } else {
            let mut distance_code = self.input.get_bits(5);
            if distance_code >= 0 {
                distance_code = STATIC_DISTANCE_TREE_TABLE[distance_code as usize];
            }
            self.distance_code = distance_code;
        }
        if self.distance_code < 0 {
            return Ok(false);
        }
        self.state = HAVE_DIST_CODE;
        Ok(true)
    }

    /// `DecodeBlock`'s `HaveDistCode` case (821-837): the match's offset, the
    /// write out of the window, and the state back to `DecodeTop`.
    fn have_dist_code(&mut self, free_bytes: &mut i32) -> Result<bool, &'static str> {
        let offset: i32 = if self.distance_code > 3 {
            self.extra_bits = (self.distance_code - 2) >> 1;
            let bits = self.input.get_bits(self.extra_bits);
            if bits < 0 {
                return Ok(false);
            }
            DISTANCE_BASE_POSITION[self.distance_code as usize] + bits
        } else {
            self.distance_code + 1
        };
        self.output.write_length_distance(self.length, offset);
        *free_bytes -= self.length;
        self.state = DECODE_TOP;
        Ok(true)
    }

    /// `DecodeDynamicBlockHeader` (845-940): the header of a dynamic block --
    /// the three counts, the code-length tree, the code list, then the two
    /// trees over it. The C#'s `goto case` chains are the loop re-entry; the
    /// `ReadingTreeCodesBefore | ReadingTreeCodesAfter` arm is 882-883's
    /// shared body, whose `break` (925) leaves the loop for the tree build.
    fn decode_dynamic_block_header(&mut self) -> Result<bool, &'static str> {
        loop {
            match self.state {
                READING_NUM_LIT_CODES => {
                    let bits = self.input.get_bits(5);
                    if bits < 0 {
                        return Ok(false);
                    }
                    self.literal_length_code_count = bits + 257;
                    self.state = READING_NUM_DIST_CODES;
                }
                READING_NUM_DIST_CODES => {
                    let bits = self.input.get_bits(5);
                    if bits < 0 {
                        return Ok(false);
                    }
                    self.distance_code_count = bits + 1;
                    self.state = READING_NUM_CODE_LENGTH_CODES;
                }
                READING_NUM_CODE_LENGTH_CODES => {
                    let bits = self.input.get_bits(4);
                    if bits < 0 {
                        return Ok(false);
                    }
                    self.code_length_code_count = bits + 4;
                    self.loop_counter = 0;
                    self.state = READING_CODE_LENGTH_CODES;
                }
                READING_CODE_LENGTH_CODES => {
                    while self.loop_counter < self.code_length_code_count {
                        let bits = self.input.get_bits(3);
                        if bits < 0 {
                            return Ok(false);
                        }
                        self.code_length_tree_code_length
                            [CODE_ORDER[self.loop_counter as usize] as usize] = bits as u8;
                        self.loop_counter += 1;
                    }
                    let mut i = self.code_length_code_count;
                    while i < CODE_ORDER.len() as i32 {
                        self.code_length_tree_code_length[CODE_ORDER[i as usize] as usize] = 0;
                        i += 1;
                    }
                    let code_length_tree = HuffmanTree::new(&self.code_length_tree_code_length)?;
                    self.code_length_tree = Some(code_length_tree);
                    self.code_array_size =
                        self.literal_length_code_count + self.distance_code_count;
                    self.loop_counter = 0;
                    self.state = READING_TREE_CODES_BEFORE;
                }
                READING_TREE_CODES_BEFORE | READING_TREE_CODES_AFTER => {
                    while self.loop_counter < self.code_array_size {
                        if self.state == READING_TREE_CODES_BEFORE {
                            // 886-889: the symbol reads on the Before entry;
                            // the After entry (898's pause) re-tries the
                            // repeat's bits with `length_code` still 16, 17 or
                            // 18, and 923 has set Before again by every path
                            // that stores.
                            let tree = match &self.code_length_tree {
                                Some(tree) => tree,
                                None => return Err(UNKNOWN_STATE),
                            };
                            let symbol = tree.get_next_symbol(&mut self.input)?;
                            if symbol < 0 {
                                return Ok(false);
                            }
                            self.length_code = symbol;
                        }
                        if self.length_code <= 15 {
                            self.code_list[self.loop_counter as usize] = self.length_code as u8;
                            self.loop_counter += 1;
                        } else if !self.input.ensure_bits_available(7) {
                            // 896-900: the repeat's bits are not in the window.
                            self.state = READING_TREE_CODES_AFTER;
                            return Ok(false);
                        } else if self.length_code == 16 {
                            if self.loop_counter == 0 {
                                // 904: parameterless in the C#; the .NET 10
                                // default message is this port's answer (the
                                // `InflateError::Invalid` doc carries the
                                // measurement).
                                return Err(GENERIC_INVALID_DATA);
                            }
                            let previous_code = self.code_list[(self.loop_counter - 1) as usize];
                            let repeat_count = self.input.get_bits(2) + 3;
                            if self.loop_counter + repeat_count > self.code_array_size {
                                return Err(GENERIC_INVALID_DATA);
                            }
                            for _ in 0..repeat_count {
                                self.code_list[self.loop_counter as usize] = previous_code;
                                self.loop_counter += 1;
                            }
                        } else if self.length_code == 17 {
                            let repeat_count = self.input.get_bits(3) + 3;
                            if self.loop_counter + repeat_count > self.code_array_size {
                                return Err(GENERIC_INVALID_DATA);
                            }
                            for _ in 0..repeat_count {
                                self.code_list[self.loop_counter as usize] = 0;
                                self.loop_counter += 1;
                            }
                        } else {
                            let repeat_count = self.input.get_bits(7) + 11;
                            if self.loop_counter + repeat_count > self.code_array_size {
                                return Err(GENERIC_INVALID_DATA);
                            }
                            for _ in 0..repeat_count {
                                self.code_list[self.loop_counter as usize] = 0;
                                self.loop_counter += 1;
                            }
                        }
                        self.state = READING_TREE_CODES_BEFORE;
                    }
                    break;
                }
                _ => return Err(UNKNOWN_STATE),
            }
        }

        // 930-939: the two trees over the code list. The counts stand within
        // their arrays: 257..288 literals, 1..32 distances, the pair at or
        // below the code list's 320.
        let mut literal_tree_code_length = [0u8; MAX_LITERAL_TREE_ELEMENTS];
        let mut distance_tree_code_length = [0u8; MAX_DIST_TREE_ELEMENTS];
        let lit = self.literal_length_code_count as usize;
        let dist = self.distance_code_count as usize;
        literal_tree_code_length[..lit].copy_from_slice(&self.code_list[..lit]);
        distance_tree_code_length[..dist].copy_from_slice(&self.code_list[lit..lit + dist]);
        // 934-935: no code for end-of-block: the block could never end.
        if literal_tree_code_length[END_OF_BLOCK_CODE] == 0 {
            return Err(GENERIC_INVALID_DATA);
        }
        self.literal_length_tree = Some(HuffmanTree::new(&literal_tree_code_length)?);
        self.distance_tree = Some(HuffmanTree::new(&distance_tree_code_length)?);
        self.state = DECODE_TOP;
        Ok(true)
    }

    /// `ReadHeader` (942-1067): the gzip header, byte by byte through
    /// `gzipHeaderSubstate`. The C#'s `goto case` chains are the loop
    /// re-entry; the one jump that does not move the substate (996, into
    /// `ReadingFileName` without assigning it) sets it here instead, which is
    /// the same arm on the next pass and the same state on any pause, since
    /// the `ReadingFileName` arm is pure up to its first `GetBits`.
    fn read_header(&mut self) -> Result<bool, &'static str> {
        loop {
            match self.gzip_header_substate {
                HeaderState::ReadingId1 => {
                    let bits = self.input.get_bits(8);
                    if bits < 0 {
                        return Ok(false);
                    }
                    if bits != 0x1F {
                        return Err(CORRUPTED_GZIP_HEADER);
                    }
                    self.gzip_header_substate = HeaderState::ReadingId2;
                }
                HeaderState::ReadingId2 => {
                    let bits = self.input.get_bits(8);
                    if bits < 0 {
                        return Ok(false);
                    }
                    if bits != 0x8B {
                        return Err(CORRUPTED_GZIP_HEADER);
                    }
                    self.gzip_header_substate = HeaderState::ReadingCm;
                }
                HeaderState::ReadingCm => {
                    let bits = self.input.get_bits(8);
                    if bits < 0 {
                        return Ok(false);
                    }
                    if bits != 0x8 {
                        return Err(UNKNOWN_COMPRESSION_MODE);
                    }
                    self.gzip_header_substate = HeaderState::ReadingFlg;
                }
                HeaderState::ReadingFlg => {
                    let bits = self.input.get_bits(8);
                    if bits < 0 {
                        return Ok(false);
                    }
                    self.gzip_header_flag = bits;
                    self.gzip_header_substate = HeaderState::ReadingMmTime;
                    self.gzip_loop_counter = 0;
                }
                HeaderState::ReadingMmTime => {
                    while self.gzip_loop_counter < 4 {
                        let bits = self.input.get_bits(8);
                        if bits < 0 {
                            return Ok(false);
                        }
                        self.gzip_loop_counter += 1;
                    }
                    self.gzip_header_substate = HeaderState::ReadingXfl;
                    self.gzip_loop_counter = 0;
                }
                HeaderState::ReadingXfl => {
                    let bits = self.input.get_bits(8);
                    if bits < 0 {
                        return Ok(false);
                    }
                    self.gzip_header_substate = HeaderState::ReadingOs;
                }
                HeaderState::ReadingOs => {
                    let bits = self.input.get_bits(8);
                    if bits < 0 {
                        return Ok(false);
                    }
                    self.gzip_header_substate = HeaderState::ReadingXLen1;
                }
                HeaderState::ReadingXLen1 => {
                    if (self.gzip_header_flag & 0x04) == 0 {
                        self.gzip_header_substate = HeaderState::ReadingFileName;
                        continue;
                    }
                    let bits = self.input.get_bits(8);
                    if bits < 0 {
                        return Ok(false);
                    }
                    self.gzip_header_xlen = bits;
                    self.gzip_header_substate = HeaderState::ReadingXLen2;
                }
                HeaderState::ReadingXLen2 => {
                    let bits = self.input.get_bits(8);
                    if bits < 0 {
                        return Ok(false);
                    }
                    self.gzip_header_xlen |= bits << 8;
                    self.gzip_header_substate = HeaderState::ReadingXLenData;
                    self.gzip_loop_counter = 0;
                }
                HeaderState::ReadingXLenData => {
                    while self.gzip_loop_counter < self.gzip_header_xlen {
                        let bits = self.input.get_bits(8);
                        if bits < 0 {
                            return Ok(false);
                        }
                        self.gzip_loop_counter += 1;
                    }
                    self.gzip_header_substate = HeaderState::ReadingFileName;
                    self.gzip_loop_counter = 0;
                }
                HeaderState::ReadingFileName => {
                    if (self.gzip_header_flag & 0x08) == 0 {
                        self.gzip_header_substate = HeaderState::ReadingComment;
                        continue;
                    }
                    loop {
                        let bits = self.input.get_bits(8);
                        if bits < 0 {
                            return Ok(false);
                        }
                        if bits == 0 {
                            break;
                        }
                    }
                    self.gzip_header_substate = HeaderState::ReadingComment;
                }
                HeaderState::ReadingComment => {
                    if (self.gzip_header_flag & 0x10) == 0 {
                        self.gzip_header_substate = HeaderState::ReadingCrc16Part1;
                        continue;
                    }
                    loop {
                        let bits = self.input.get_bits(8);
                        if bits < 0 {
                            return Ok(false);
                        }
                        if bits == 0 {
                            break;
                        }
                    }
                    self.gzip_header_substate = HeaderState::ReadingCrc16Part1;
                }
                HeaderState::ReadingCrc16Part1 => {
                    if (self.gzip_header_flag & 0x02) == 0 {
                        self.gzip_header_substate = HeaderState::Done;
                        continue;
                    }
                    let bits = self.input.get_bits(8);
                    if bits < 0 {
                        return Ok(false);
                    }
                    self.gzip_header_substate = HeaderState::ReadingCrc16Part2;
                }
                HeaderState::ReadingCrc16Part2 => {
                    let bits = self.input.get_bits(8);
                    if bits < 0 {
                        return Ok(false);
                    }
                    self.gzip_header_substate = HeaderState::Done;
                }
                HeaderState::Done => return Ok(true),
                // 1063's default: the footer's two states are the values that
                // land here, and nothing assigns them to the header substate.
                HeaderState::ReadingCrc | HeaderState::ReadingFileSize => {
                    return Err(UNKNOWN_STATE);
                }
            }
        }
    }

    /// `ReadFooter` (1069-1096): the CRC and the size modulo, little-endian.
    /// The two `if`s run in sequence (1072, 1084), so one call reads both once
    /// the CRC is whole; a pause re-enters wherever `gzipLoopCounter` stands,
    /// and only the size's first entry zeroes its accumulator (1086).
    fn read_footer(&mut self) -> Result<bool, &'static str> {
        self.input.skip_to_byte_boundary();
        if self.gzip_footer_substate == HeaderState::ReadingCrc {
            while self.gzip_loop_counter < 4 {
                let bits = self.input.get_bits(8);
                if bits < 0 {
                    return Ok(false);
                }
                self.expected_crc32 |= (bits as u32) << (8 * self.gzip_loop_counter);
                self.gzip_loop_counter += 1;
            }
            self.gzip_footer_substate = HeaderState::ReadingFileSize;
            self.gzip_loop_counter = 0;
        }
        if self.gzip_footer_substate == HeaderState::ReadingFileSize {
            if self.gzip_loop_counter == 0 {
                self.expected_output_stream_size_modulo = 0;
            }
            while self.gzip_loop_counter < 4 {
                let bits = self.input.get_bits(8);
                if bits < 0 {
                    return Ok(false);
                }
                self.expected_output_stream_size_modulo |=
                    (bits as u32) << (8 * self.gzip_loop_counter);
                self.gzip_loop_counter += 1;
            }
        }
        Ok(true)
    }
}

/// `Decompress` (108-138): `GZipStream(Decompress).CopyTo(MemoryStream)` as
/// .NET Framework 4.x ran it -- `Inflater.Inflate` into an 81920-byte copy
/// buffer (`Stream.CopyTo`'s), fed from an 8192-byte input buffer
/// (`DeflateStream.DefaultBufferSize`), until the inflater is finished or the
/// input runs out. What it handed out is the answer: the first member only, a
/// truncated stream giving what the inflater had emitted before the end.
/// `max_output` is the Ferroan cap the C# has not
/// (`script.codec-inflate-bytes`): a stream whose output passes it is refused
/// instead of decompressed whole.
pub(crate) fn decompress(data: &[u8], max_output: usize) -> Result<Vec<u8>, InflateError> {
    let mut inflater = Inflater::new().map_err(InflateError::Invalid)?;
    let mut result: Vec<u8> = Vec::new();
    let mut copy_buffer = [0u8; 81920];
    let mut input_buffer = [0u8; 8192];
    let mut input_pos = 0usize;
    loop {
        let mut offset = 0usize;
        let mut remaining = copy_buffer.len();
        loop {
            let n = inflater
                .inflate(&mut copy_buffer, offset, remaining)
                .map_err(InflateError::Invalid)?;
            offset += n;
            remaining -= n;
            if remaining == 0 {
                break;
            }
            if inflater.finished() {
                break;
            }
            let bytes = std::cmp::min(input_buffer.len(), data.len() - input_pos);
            if bytes == 0 {
                break;
            }
            input_buffer[..bytes].copy_from_slice(&data[input_pos..input_pos + bytes]);
            input_pos += bytes;
            inflater.set_input(&input_buffer, 0, bytes);
        }
        let read = copy_buffer.len() - remaining;
        if read == 0 {
            break;
        }
        if result.len() + read > max_output {
            return Err(InflateError::OverBudget(result.len()));
        }
        result.extend_from_slice(&copy_buffer[..read]);
    }
    Ok(result)
}

#[cfg(test)]
mod tests {
    use super::*;
    use sha2::Digest as _;

    fn unhex(s: &str) -> Vec<u8> {
        assert!(s.len().is_multiple_of(2), "odd hex length");
        (0..s.len() / 2)
            .map(|i| u8::from_str_radix(&s[2 * i..2 * i + 2], 16).expect("hex digits"))
            .collect()
    }

    /// `Encoding.Unicode.GetString`'s text, the semantics
    /// `halcyon::unicode_get_string` carries: little-endian units, an odd
    /// trailing byte one U+FFFD, a lone surrogate U+FFFD, a pair stays a pair.
    fn get_string(bytes: &[u8]) -> String {
        let mut units: Vec<u16> = Vec::with_capacity(bytes.len() / 2 + 1);
        let mut i = 0;
        while i + 1 < bytes.len() {
            let unit = u16::from_le_bytes([bytes[i], bytes[i + 1]]);
            i += 2;
            if (0xD800..0xDC00).contains(&unit) {
                let paired = i + 1 < bytes.len()
                    && (0xDC00..0xE000).contains(&u16::from_le_bytes([bytes[i], bytes[i + 1]]));
                if paired {
                    units.push(unit);
                    units.push(u16::from_le_bytes([bytes[i], bytes[i + 1]]));
                    i += 2;
                    continue;
                }
                units.push(0xFFFD);
            } else if (0xDC00..0xE000).contains(&unit) {
                units.push(0xFFFD);
            } else {
                units.push(unit);
            }
        }
        if i < bytes.len() {
            units.push(0xFFFD);
        }
        String::from_utf16_lossy(&units)
    }

    /// Golden vector 539's gzip bytes (`iwStringCodec-vectors.jsonl` at the
    /// pin, its base4096 `ret` decoded): "Hello, World!" through
    /// `Encoding.Unicode.GetBytes`, Framework's fixed header, the zlib 1.2.13
    /// level-6 body, then the CRC and the length, little-endian. Python's
    /// zlib 1.3.2 writes the same body, which is the cross-check the pin's
    /// own note (ZlibDeflate.cs 47-48) records.
    const V539_GZIP: &str =
        "1f8b0800000000000400f3604865c801c27c061d06058670205d04e4a53028320000b8be6df81a000000";

    #[test]
    fn compress_matches_the_pins_golden_gzip_bytes() {
        let input: Vec<u8> = "Hello, World!"
            .encode_utf16()
            .flat_map(|u| u.to_le_bytes())
            .collect();
        assert_eq!(compress(&input), unhex(V539_GZIP));
        // 90: the empty input gives no bytes at all.
        assert!(compress(&[]).is_empty());
    }

    #[test]
    fn the_golden_round_trip_holds() {
        // 540: vector 539's bytes decode back to the text.
        assert_eq!(
            get_string(&decompress(&unhex(V539_GZIP), 1 << 32).expect("decode")),
            "Hello, World!"
        );
        // The container is byte-exact over the inputs the arm can carry: the
        // BMP text, a surrogate pair, and runs that make the compressor choose
        // between its stored, static and dynamic block shapes.
        let texts: Vec<String> = vec![
            "a".to_string(),
            "x".repeat(1000),
            "The quick brown fox jumps over the lazy dog. ".repeat(40),
            "\u{1F600} emoji \u{1F600}".to_string(),
        ];
        for text in &texts {
            let input: Vec<u8> = text.encode_utf16().flat_map(|u| u.to_le_bytes()).collect();
            let packed = compress(&input);
            assert_eq!(
                decompress(&packed, 1 << 32).expect("round trip"),
                input,
                "round trip for {text:?}"
            );
        }
    }

    /// A gzip stream whose first block is dynamic and whose second, final block
    /// is static -- crafted to pin the per-block re-assignment of the literal
    /// tree. The C# assigns the two static trees in the static arm
    /// (`FrameworkGzip.cs` 670-671, `literalLengthTree =
    /// HuffmanTree.StaticLiteralLengthTree;` and `distanceTree =
    /// HuffmanTree.StaticDistanceTree;`) before `DecodeBlock` reads
    /// `literalLengthTree` at 760, and the dynamic header overwrites the same
    /// two fields at 936-937; an inflater that seeds the statics once at `new`
    /// and does not re-assign them in the static arm decodes a static block that
    /// follows a dynamic block through the previous block's dynamic tree.
    ///
    /// The stream: the Framework fixed header, a dynamic block (HLIT 257, HDIST
    /// 1, HCLEN 14, a two-symbol one-bit literal tree -- 'A'(65) to code 0, EOB
    /// (256) to code 1) encoding 'A', then a static final block encoding
    /// "World!" through the RFC 1951 fixed codes and the EOB, then the CRC and
    /// the length, little-endian. It is hand-built at the bit level -- the two
    /// block headers and their payloads exactly as described -- and Python's
    /// zlib validates it (`zlib.decompress` gives `b"AWorld!"`); the committed
    /// const is the artifact, so the test runs no generator.
    ///
    /// The expected answer is the compiled pin's own: `FrameworkGzip.cs` and
    /// `ZlibDeflate.cs` copied verbatim from `OpenSim-Tranquillity @
    /// 7dbaf74dd6d4c520d31875b7e37a31fade29323a`, built as a net10.0 console and
    /// run on this stream, answer `ok`, 7 bytes, `41576f726c6421` ("AWorld!"),
    /// sha256 `aaebe1733a382faa2b9df9c996bc8659ba77b0e9a2373528811ff9e148bedcf5`
    /// -- the same digest `sha256` gives the seven bytes. `halcyon::
    /// gzip_decompress` reaches this same `decompress` (`halcyon.rs` 1743), so
    /// the arm carries the fix unchanged.
    const STATIC_AFTER_DYNAMIC_GZIP: &str = "1f8b080000000000040004c00104000000001000000000000000000100000000000000000000000000000000000000000000805c787e514e8a2200ce9dfab807000000";

    #[test]
    fn the_static_block_after_a_dynamic_block_decodes_through_the_static_tree() {
        let out = decompress(&unhex(STATIC_AFTER_DYNAMIC_GZIP), 1 << 32)
            .expect("the pin's C# decompresses this stream to AWorld!");
        assert_eq!(out, b"AWorld!".to_vec());
    }

    /// The pin's golden gzip encode vectors: `id input_hex ret_hex` lines, the
    /// `ret` of every literal- and gen-input `iwStringCodec-vectors.jsonl`
    /// gzip encode decoded from its own output codec (base16, base64,
    /// base64-safe, base4096, uuid) to the raw gzip bytes, the input bytes
    /// through `unicode_get_bytes`'s substitution (a lone surrogate is
    /// U+FFFD, a pair stays a pair) -- what the arm feeds the compressor, and
    /// the substitution golden vector 138 records for this very text. Path from
    /// `FERROAN_GZIP_ENCODE_VECTORS`; the test returns when it is unset.
    /// Python's zlib is not the oracle here: the box carries 1.3.2, whose
    /// output differs from zlib 1.2.13's on some inputs (golden vector 549's
    /// lone-surrogate text among them), and the golden README's own equality
    /// check ran against 1.2.13.
    #[test]
    fn compress_matches_the_golden_encode_vectors() {
        let Ok(path) = std::env::var("FERROAN_GZIP_ENCODE_VECTORS") else {
            return;
        };
        let text = std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("read {path}: {e}"));
        let mut n = 0;
        for line in text.lines() {
            let mut parts = line.split(' ');
            let id: &str = parts.next().expect("id");
            let input = unhex(parts.next().expect("input hex"));
            let want = unhex(parts.next().expect("ret hex"));
            assert_eq!(compress(&input), want, "golden vector {id}");
            n += 1;
        }
        assert!(n >= 89, "vector count {n}");
    }

    /// The pin's own fuzz corpus: `gzip-decoder-vectors.jsonl` at the pin,
    /// 6431 streams -- the five bases, their truncations and bit flips, and
    /// random blocks -- each with Framework 4.8.1's answer, which the pin's
    /// `GzipDecodeMatchesFrameworkOnTheFuzzCorpus` holds the pin to. The path
    /// comes from `FERROAN_GZIP_CORPUS`; the test returns without comparing
    /// when that variable is unset, so it never runs where the pin is absent.
    #[test]
    fn decompress_matches_the_fuzz_corpus() {
        let Ok(path) = std::env::var("FERROAN_GZIP_CORPUS") else {
            return;
        };
        let text = std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("read {path}: {e}"));
        let mut bases: Vec<Vec<u8>> = Vec::new();
        let mut n = 0i64;
        for line in text.lines() {
            let v: serde_json::Value = serde_json::from_str(line).unwrap();
            if let Some(b) = v.get("base").and_then(|b| b.as_i64()) {
                let idx = b as usize;
                if bases.len() <= idx {
                    bases.resize(idx + 1, Vec::new());
                }
                bases[idx] = unhex(v["hex"].as_str().unwrap());
                continue;
            }
            let stream: Vec<u8> = if let Some(hx) = v.get("hex").and_then(|h| h.as_str()) {
                unhex(hx)
            } else {
                let of = v["of"].as_i64().unwrap() as usize;
                let base = bases[of].clone();
                if let Some(t) = v.get("trunc").and_then(|t| t.as_i64()) {
                    base[..t as usize].to_vec()
                } else {
                    let mut s = base;
                    let flip = v["flip"].as_array().unwrap();
                    let byte = flip[0].as_i64().unwrap() as usize;
                    let bit = flip[1].as_i64().unwrap() as usize;
                    s[byte] ^= 1u8 << bit;
                    s
                }
            };
            n += 1;
            let result = decompress(&stream, 1 << 32);
            if let Some(ex) = v.get("ex").and_then(|e| e.as_str()) {
                match result {
                    Ok(bytes) => {
                        panic!(
                            "vector {n} decoded {} bytes, the corpus expects {ex}",
                            bytes.len()
                        )
                    }
                    Err(InflateError::Invalid(msg)) => assert_eq!(
                        format!("System.IO.InvalidDataException: {msg}"),
                        ex,
                        "vector {n} message"
                    ),
                    Err(InflateError::OverBudget(_)) => panic!("vector {n}: over budget"),
                }
            } else if let Some(ok) = v.get("ok").and_then(|e| e.as_str()) {
                let bytes = match result {
                    Ok(bytes) => bytes,
                    Err(e) => panic!("vector {n} threw {e:?}, the corpus expects text"),
                };
                assert_eq!(
                    get_string(&bytes),
                    get_string(&unhex(ok)),
                    "vector {n} text"
                );
            } else {
                let bytes = match result {
                    Ok(bytes) => bytes,
                    Err(e) => panic!("vector {n} threw {e:?}, the corpus expects a length"),
                };
                let len = v["okLen"].as_i64().unwrap();
                // IwStringCodecTests.TextOfBytesWithHash: the text's unit count
                // against the bytes, and the digest when the text is lossless.
                let text = get_string(&bytes);
                assert_eq!(
                    text.encode_utf16().count() as i64,
                    len / 2 + len % 2,
                    "vector {n} length"
                );
                if len % 2 == 0 && !text.contains('\u{FFFD}') {
                    let digest = format!(
                        "{:x}",
                        sha2::Sha256::digest(
                            text.encode_utf16()
                                .flat_map(|u| u.to_le_bytes())
                                .collect::<Vec<u8>>()
                        )
                    );
                    assert_eq!(digest, v["okSha256"].as_str().unwrap(), "vector {n} digest");
                }
            }
        }
        assert_eq!(n, 6431, "corpus size");
    }
}
