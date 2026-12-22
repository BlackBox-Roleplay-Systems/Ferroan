// Copyright (c) 1995-2022 Jean-loup Gailly and Mark Adler
//
// zlib.h -- interface of the 'zlib' general purpose compression library
//   version 1.2.13, October 13th, 2022
//
//   This software is provided 'as-is', without any express or implied
//   warranty.  In no event will the authors be held liable for any damages
//   arising from the use of this software.
//
//   Permission is granted to anyone to use this software for any purpose,
//   including commercial applications, and to alter it and redistribute it
//   freely, subject to the following restrictions:
//
//   1. The origin of this software must not be misrepresented; you must not
//      claim that you wrote the original software. If you use this software
//      in a product, an acknowledgment in the product documentation would be
//      appreciated but is not required.
//   2. Altered source versions must be plainly marked as such, and must not be
//      misrepresented as being the original software.
//   3. This notice may not be removed or altered from any source distribution.
//
//   Jean-loup Gailly        Mark Adler
//   jloup@gzip.org          madler@alumni.caltech.edu
//
//   The data format used by the zlib library is described by RFCs (Request for
//   Comments) 1950 to 1952 in the files http://tools.ietf.org/html/rfc1950
//   (zlib format), rfc1951 (deflate format) and rfc1952 (gzip format).
//
// deflate.c -- compress data using the deflation algorithm
// Copyright (C) 1995-2022 Jean-loup Gailly and Mark Adler
// For conditions of distribution and use, see copyright notice in zlib.h
//
// trees.c -- output deflated data using Huffman coding
// Copyright (C) 1995-2021 Jean-loup Gailly
// detect_data_type() function provided freely by Cosmin Truta, 2006
// For conditions of distribution and use, see copyright notice in zlib.h
//
// Ported to Rust for Ferroan from
//   Source/Phlox.ScriptEngine/Codecs/ZlibDeflate.cs
//   OpenSim-NGC/OpenSim-Tranquillity @ 7dbaf74dd6d4c520d31875b7e37a31fade29323a.
// That file is the pin's own altered (ported) version of deflate.c and trees.c
// from zlib 1.2.13 -- "Raw deflate, byte for byte as zlib 1.2.13 writes it with
// level 6, windowBits -15, memLevel 8 and the default strategy: deflate_slow,
// longest_match, fill_window (deflate.c) and the block and Huffman code
// (trees.c), for one whole input finished at once" (ZlibDeflate.cs 42-45) --
// and this file is a port of that C# port, altered again as the zlib notice's
// second condition requires: every constant, field, table and branch below
// carries the C# line it mirrors, and where C#'s truncating casts stand
// (`(ushort)`, `(byte)`), the Rust side wraps the same way. The pin's own note
// on the file this ports records why it exists: Halcyon's `iwStringCodec`
// "gzip" compressed with .NET Framework's GZipStream, whose body is stock zlib
// at level 6, and .NET 10's DeflateStream writes different bytes (zlib-ng);
// the pin's golden vectors hold the equality, and
// `fixtures/codec-golden/gzip-cases.txt` carries the vectors this port is
// compared against. Two of the C#'s locals are dead there and dropped here:
// `strend` in `LongestMatch` (305, computed and never read) and the
// `bl_max_code` field (192, assigned at 695 and never read). Nothing else
// differs.
// Ferroan changes: Copyright (c) 2026 Ferroan contributors.
// SPDX-License-Identifier: MIT

//! The pin's raw-deflate compressor: `ZlibDeflate.Compress` (ZlibDeflate.cs
//! 159-165), zlib 1.2.13's `deflate(Z_FINISH)` after `deflateInit2(6,
//! Z_DEFLATED, -15, 8)` for one whole input finished at once.
//!
//! [`compress`] is the whole of the public face; [`crate::framework_gzip`]'s
//! `compress` wraps it in the gzip header, footer and CRC. The port is line
//! for line: the state fields (167-203), `FillWindow` (240-296), `LongestMatch`
//! (298-337), `DeflateSlow` (346-407) and the trees.c half (409-795) each keep
//! the C# names and order beside a citation.

/// `deflate.h` / `deflate.c` constants for windowBits 15, memLevel 8, level 6
/// (ZlibDeflate.cs 69-91; `configuration_table[6] = {8, 16, 128, 128,
/// deflate_slow}`).
const MIN_MATCH: i32 = 3;
const MAX_MATCH: i32 = 258;
const MIN_LOOKAHEAD: i32 = MAX_MATCH + MIN_MATCH + 1;
const W_BITS: i32 = 15;
const W_SIZE: i32 = 1 << W_BITS;
const W_MASK: i32 = W_SIZE - 1;
const HASH_BITS: i32 = 8 + 7;
const HASH_SIZE: i32 = 1 << HASH_BITS;
const HASH_MASK: i32 = HASH_SIZE - 1;
const HASH_SHIFT: i32 = (HASH_BITS + MIN_MATCH - 1) / MIN_MATCH;
const WINDOW_SIZE: i32 = 2 * W_SIZE;
const MAX_DIST: i32 = W_SIZE - MIN_LOOKAHEAD;
const TOO_FAR: i32 = 4096;
const WIN_INIT: i32 = MAX_MATCH;
const LIT_BUFSIZE: i32 = 1 << (8 + 6);
const SYM_END: i32 = (LIT_BUFSIZE - 1) * 3;
const NIL: i32 = 0;
const GOOD_MATCH: i32 = 8;
const MAX_LAZY: i32 = 16;
const NICE_MATCH: i32 = 128;
const MAX_CHAIN: i32 = 128;

/// trees.c constants (ZlibDeflate.cs 93-108).
const LENGTH_CODES: i32 = 29;
const LITERALS: i32 = 256;
const L_CODES: i32 = LITERALS + 1 + LENGTH_CODES;
const D_CODES: i32 = 30;
const BL_CODES: i32 = 19;
const HEAP_SIZE: i32 = 2 * L_CODES + 1;
const MAX_BITS: i32 = 15;
const MAX_BL_BITS: i32 = 7;
const END_BLOCK: i32 = 256;
const REP_3_6: i32 = 16;
const REPZ_3_10: i32 = 17;
const REPZ_11_138: i32 = 18;
const STORED_BLOCK: i32 = 0;
const STATIC_TREES: i32 = 1;
const DYN_TREES: i32 = 2;

/// ZlibDeflate.cs 110-113.
const EXTRA_LBITS: [i32; 29] = [
    0, 0, 0, 0, 0, 0, 0, 0, 1, 1, 1, 1, 2, 2, 2, 2, 3, 3, 3, 3, 4, 4, 4, 4, 5, 5, 5, 5, 0,
];
const EXTRA_DBITS: [i32; 30] = [
    0, 0, 0, 0, 1, 1, 2, 2, 3, 3, 4, 4, 5, 5, 6, 6, 7, 7, 8, 8, 9, 9, 10, 10, 11, 11, 12, 12, 13,
    13,
];
const EXTRA_BLBITS: [i32; 19] = [0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 2, 3, 7];
const BL_ORDER: [u8; 19] = [
    16, 17, 18, 0, 8, 7, 9, 6, 10, 5, 11, 4, 12, 3, 13, 2, 14, 1, 15,
];

/// The `tr_static_init` half of the C# static constructor (ZlibDeflate.cs
/// 115-157), built once: the distance and length code tables and the two
/// static trees' codes. The fill order is the C#'s.
struct StaticTables {
    /// `_dist_code` (120, filled 134-144): the distance code per distance,
    /// two halves -- the first 256 entries one per distance, the rest seven
    /// distances per code.
    dist_code: [u8; 512],
    /// `_length_code` (121, filled 128-133): the length code per match length.
    length_code: [u8; 256],
    /// `base_length` (122): the first match length of each length code.
    base_length: [i32; 29],
    /// `base_dist` (123): the first distance of each distance code.
    base_dist: [i32; 30],
    /// `static_ltree_code` / `static_ltree_len` (116-117, 145-151): the static
    /// literal/length tree, canonical codes over the 8/9/7/8-bit lengths.
    static_ltree_code: [u16; 288],
    static_ltree_len: [u16; 288],
    /// `static_dtree_code` / `static_dtree_len` (118-119, 152-156): the static
    /// distance tree, five-bit bit-reversed codes.
    static_dtree_code: [u16; 30],
    static_dtree_len: [u16; 30],
}

impl StaticTables {
    const fn new() -> Self {
        // ZlibDeflate.cs 127-133: the length codes over the extra bits, the
        // last code closing the table.
        let mut length_code = [0u8; 256];
        let mut base_length = [0i32; 29];
        let mut length = 0i32;
        let mut code = 0i32;
        while code < LENGTH_CODES - 1 {
            base_length[code as usize] = length;
            let mut n = 0;
            while n < (1 << EXTRA_LBITS[code as usize]) {
                length_code[length as usize] = code as u8;
                length += 1;
                n += 1;
            }
            code += 1;
        }
        length_code[(length - 1) as usize] = code as u8;
        // ZlibDeflate.cs 134-144: the distance codes, the second half seven
        // distances per code.
        let mut dist_code = [0u8; 512];
        let mut base_dist = [0i32; 30];
        let mut dist = 0i32;
        let mut code = 0i32;
        while code < 16 {
            base_dist[code as usize] = dist;
            let mut n = 0;
            while n < (1 << EXTRA_DBITS[code as usize]) {
                dist_code[dist as usize] = code as u8;
                dist += 1;
                n += 1;
            }
            code += 1;
        }
        dist >>= 7;
        while code < D_CODES {
            base_dist[code as usize] = dist << 7;
            let mut n = 0;
            while n < (1 << (EXTRA_DBITS[code as usize] - 7)) {
                dist_code[(256 + dist) as usize] = code as u8;
                dist += 1;
                n += 1;
            }
            code += 1;
        }
        // ZlibDeflate.cs 145-151: the static literal/length tree's lengths
        // (144 eights, 112 nines, 24 sevens, 8 eights) and canonical codes.
        let mut static_ltree_len = [0u16; 288];
        let mut bl_count = [0u16; 16];
        let mut n = 0i32;
        while n <= 143 {
            static_ltree_len[n as usize] = 8;
            bl_count[8] += 1;
            n += 1;
        }
        while n <= 255 {
            static_ltree_len[n as usize] = 9;
            bl_count[9] += 1;
            n += 1;
        }
        while n <= 279 {
            static_ltree_len[n as usize] = 7;
            bl_count[7] += 1;
            n += 1;
        }
        while n <= 287 {
            static_ltree_len[n as usize] = 8;
            bl_count[8] += 1;
            n += 1;
        }
        let static_ltree_code = gen_codes(&static_ltree_len, 287, &bl_count);
        // ZlibDeflate.cs 152-156: the static distance tree, five bits each,
        // bit-reversed.
        let mut static_dtree_len = [0u16; 30];
        let mut static_dtree_code = [0u16; 30];
        let mut n = 0i32;
        while n < D_CODES {
            static_dtree_len[n as usize] = 5;
            static_dtree_code[n as usize] = bi_reverse(n, 5) as u16;
            n += 1;
        }
        Self {
            dist_code,
            length_code,
            base_length,
            base_dist,
            static_ltree_code,
            static_ltree_len,
            static_dtree_code,
            static_dtree_len,
        }
    }
}

/// The tables, built once per process; the C# fills them in its static
/// constructor (125-157), and Rust has no static constructor over computed
/// arrays, so a lazy lock carries the same once-per-process shape.
static TABLES: std::sync::LazyLock<StaticTables> = std::sync::LazyLock::new(StaticTables::new);

/// `BiReverse` (ZlibDeflate.cs 460-470): the code's bits reversed over `len`
/// places, the extra shift dropped by the final `>> 1`.
const fn bi_reverse(code: i32, len: i32) -> i32 {
    let mut res = 0i32;
    let mut code = code;
    let mut len = len;
    loop {
        res |= code & 1;
        code >>= 1;
        res <<= 1;
        len -= 1;
        if len <= 0 {
            break;
        }
    }
    res >> 1
}

/// `GenCodes` (ZlibDeflate.cs 472-487): the canonical codes over the length
/// counts. The C# writes them into the `code` array beside the `len` array it
/// reads -- the `ct_data` union's two halves share one field (185) -- so this
/// answers a new array and the callers copy it over the frequency array's
/// first `max_code + 1` slots, where the C#'s write lands; the slots the C#
/// leaves (a zero length's entry) keep their frequency here too, and
/// `init_block` zeroes them at the next block either way (411-419). Const so
/// the static tables (a `const fn`) can call it.
const fn gen_codes(len: &[u16], max_code: i32, bl_count: &[u16; 16]) -> [u16; 288] {
    let mut code = [0u16; 288];
    let mut next_code = [0u16; 16];
    let mut c = 0i32;
    let mut bits = 1;
    while bits <= MAX_BITS {
        c = (c + bl_count[(bits - 1) as usize] as i32) << 1;
        next_code[bits as usize] = c as u16;
        bits += 1;
    }
    let mut n = 0;
    while n <= max_code {
        let l = len[n as usize];
        if l != 0 {
            code[n as usize] = bi_reverse(next_code[l as usize] as i32, l as i32) as u16;
            next_code[l as usize] = next_code[l as usize].wrapping_add(1);
        }
        n += 1;
    }
    code
}

/// Raw deflate of the whole input (`ZlibDeflate.Compress`, ZlibDeflate.cs
/// 159-165): `deflate(Z_FINISH)` after `deflateInit2(6, Z_DEFLATED, -15, 8)`.
pub(crate) fn compress(input: &[u8]) -> Vec<u8> {
    let mut s = ZlibDeflate::new(input);
    s.deflate_slow();
    s.output
}

/// Which of the three trees a trees.c method works on. The C# tells them
/// apart by which arrays it passes (`BuildTree(dyn_ltree_fc, dyn_ltree_dl,
/// ...)`, 770-771, 695); the accessors below answer the same dispatch, so the
/// methods can take `&mut self` and touch the heap, the depths and the
/// bit counts beside them without two borrows of one object.
#[derive(Clone, Copy, PartialEq, Eq)]
enum TreeSel {
    Lit,
    Dist,
    Bl,
}

/// Which tree a code or length is read from when a block is written: the two
/// static trees (in [`TABLES`]) or the two dynamic ones (in the state, codes
/// over the frequencies `GenCodes` wrote back, 609).
#[derive(Clone, Copy, PartialEq, Eq)]
enum TreeSrc {
    StaticLit,
    StaticDist,
    DynLit,
    DynDist,
}

/// The `deflate_state` (ZlibDeflate.cs 167-203). Field names and order follow
/// the C#; `ct_data`'s union halves are the `*_fc` arrays that `GenBitlen` and
/// `GenCodes` overwrite with codes, as the C#'s do (185). The C#'s
/// `bl_max_code` field (192) is dropped: `BuildBlTree` assigns it (695) and
/// nothing reads it.
struct ZlibDeflate {
    input: Vec<u8>,
    next_in: i32,
    window: Vec<u8>,
    prev: Vec<u16>,
    head: Vec<u16>,
    ins_h: i32,
    block_start: i64,
    match_length: i32,
    prev_match: i32,
    match_available: bool,
    strstart: i32,
    match_start: i32,
    lookahead: i32,
    prev_length: i32,
    insert: i32,
    high_water: i64,
    dyn_ltree_fc: Vec<u16>,
    dyn_ltree_dl: Vec<u16>,
    dyn_dtree_fc: Vec<u16>,
    dyn_dtree_dl: Vec<u16>,
    bl_tree_fc: Vec<u16>,
    bl_tree_dl: Vec<u16>,
    l_max_code: i32,
    d_max_code: i32,
    bl_count: [u16; 16],
    heap: Vec<i32>,
    heap_len: i32,
    heap_max: i32,
    depth: Vec<u8>,
    sym_buf: Vec<u8>,
    sym_next: i32,
    opt_len: i64,
    static_len: i64,
    output: Vec<u8>,
    bi_buf: u64,
    bi_valid: i32,
}

impl ZlibDeflate {
    /// The constructor (205-209): the input, then `InitBlock` (411-419), whose
    /// zeroing of fresh arrays the allocations below already are.
    fn new(input: &[u8]) -> Self {
        let mut s = Self {
            input: input.to_vec(),
            next_in: 0,
            window: vec![0u8; WINDOW_SIZE as usize],
            prev: vec![0u16; W_SIZE as usize],
            head: vec![0u16; HASH_SIZE as usize],
            ins_h: 0,
            block_start: 0,
            match_length: MIN_MATCH - 1,
            prev_match: 0,
            match_available: false,
            strstart: 0,
            match_start: 0,
            lookahead: 0,
            prev_length: MIN_MATCH - 1,
            insert: 0,
            high_water: 0,
            dyn_ltree_fc: vec![0u16; HEAP_SIZE as usize],
            dyn_ltree_dl: vec![0u16; HEAP_SIZE as usize],
            dyn_dtree_fc: vec![0u16; (2 * D_CODES + 1) as usize],
            dyn_dtree_dl: vec![0u16; (2 * D_CODES + 1) as usize],
            bl_tree_fc: vec![0u16; (2 * BL_CODES + 1) as usize],
            bl_tree_dl: vec![0u16; (2 * BL_CODES + 1) as usize],
            l_max_code: 0,
            d_max_code: 0,
            bl_count: [0u16; 16],
            heap: vec![0i32; HEAP_SIZE as usize],
            heap_len: 0,
            heap_max: 0,
            depth: vec![0u8; HEAP_SIZE as usize],
            sym_buf: vec![0u8; (LIT_BUFSIZE * 3) as usize],
            sym_next: 0,
            opt_len: 0,
            static_len: 0,
            output: Vec::new(),
            bi_buf: 0,
            bi_valid: 0,
        };
        s.init_block();
        s
    }

    // ---- the tree accessors (see [`TreeSel`]) ----

    fn fc(&self, sel: TreeSel, i: usize) -> u16 {
        match sel {
            TreeSel::Lit => self.dyn_ltree_fc[i],
            TreeSel::Dist => self.dyn_dtree_fc[i],
            TreeSel::Bl => self.bl_tree_fc[i],
        }
    }

    fn set_fc(&mut self, sel: TreeSel, i: usize, v: u16) {
        match sel {
            TreeSel::Lit => self.dyn_ltree_fc[i] = v,
            TreeSel::Dist => self.dyn_dtree_fc[i] = v,
            TreeSel::Bl => self.bl_tree_fc[i] = v,
        }
    }

    fn dl(&self, sel: TreeSel, i: usize) -> u16 {
        match sel {
            TreeSel::Lit => self.dyn_ltree_dl[i],
            TreeSel::Dist => self.dyn_dtree_dl[i],
            TreeSel::Bl => self.bl_tree_dl[i],
        }
    }

    fn set_dl(&mut self, sel: TreeSel, i: usize, v: u16) {
        match sel {
            TreeSel::Lit => self.dyn_ltree_dl[i] = v,
            TreeSel::Dist => self.dyn_dtree_dl[i] = v,
            TreeSel::Bl => self.bl_tree_dl[i] = v,
        }
    }

    fn code_of(&self, src: TreeSrc, c: usize) -> u16 {
        match src {
            TreeSrc::StaticLit => TABLES.static_ltree_code[c],
            TreeSrc::StaticDist => TABLES.static_dtree_code[c],
            TreeSrc::DynLit => self.dyn_ltree_fc[c],
            TreeSrc::DynDist => self.dyn_dtree_fc[c],
        }
    }

    fn len_of(&self, src: TreeSrc, c: usize) -> u16 {
        match src {
            TreeSrc::StaticLit => TABLES.static_ltree_len[c],
            TreeSrc::StaticDist => TABLES.static_dtree_len[c],
            TreeSrc::DynLit => self.dyn_ltree_dl[c],
            TreeSrc::DynDist => self.dyn_dtree_dl[c],
        }
    }

    // ---- deflate.c (ZlibDeflate.cs 205-407) ----

    /// `AvailIn` (211).
    fn avail_in(&self) -> i32 {
        self.input.len() as i32 - self.next_in
    }

    /// `ReadBuf` (213-221).
    fn read_buf(&mut self, dest: i32, size: i32) -> i32 {
        let mut len = self.avail_in();
        if len > size {
            len = size;
        }
        if len == 0 {
            return 0;
        }
        let start = self.next_in as usize;
        let dest = dest as usize;
        let len = len as usize;
        self.window[dest..dest + len].copy_from_slice(&self.input[start..start + len]);
        self.next_in += len as i32;
        len as i32
    }

    /// `UpdateHash` (223).
    fn update_hash(&mut self, c: u8) {
        self.ins_h = ((self.ins_h << HASH_SHIFT) ^ c as i32) & HASH_MASK;
    }

    /// `InsertString` (225-232).
    fn insert_string(&mut self, str: i32) -> i32 {
        let c = self.window[(str + MIN_MATCH - 1) as usize];
        self.update_hash(c);
        let match_head = self.head[self.ins_h as usize] as i32;
        self.prev[(str & W_MASK) as usize] = match_head as u16;
        self.head[self.ins_h as usize] = str as u16;
        match_head
    }

    /// `SlideHash` (234-238).
    fn slide_hash(&mut self) {
        for n in 0..HASH_SIZE {
            let m = self.head[n as usize] as i32;
            self.head[n as usize] = if m >= W_SIZE {
                (m - W_SIZE) as u16
            } else {
                NIL as u16
            };
        }
        for n in 0..W_SIZE {
            let m = self.prev[n as usize] as i32;
            self.prev[n as usize] = if m >= W_SIZE {
                (m - W_SIZE) as u16
            } else {
                NIL as u16
            };
        }
    }

    /// `FillWindow` (240-296): read more input into the window, sliding it and
    /// re-hashing when the start passes `W_SIZE + MAX_DIST`, and keeping the
    /// `WIN_INIT` bytes ahead of the read position clear, as zlib's
    /// `high_water` logic does.
    fn fill_window(&mut self) {
        loop {
            let mut more = WINDOW_SIZE - self.lookahead - self.strstart;
            if self.strstart >= W_SIZE + MAX_DIST {
                // ZlibDeflate.cs 249: `Buffer.BlockCopy(window, W_SIZE,
                // window, 0, W_SIZE - more)` — source above destination, so
                // the forward copy is the C#'s and memmove's alike; the
                // regions cannot overlap destructively because `more` is the
                // space left after `strstart + lookahead`, which ReadBuf never
                // passes (258) and the slide re-establishes (255).
                let copy_len = (W_SIZE - more) as usize;
                let (front, back) = self.window.split_at_mut(W_SIZE as usize);
                front[..copy_len].copy_from_slice(&back[..copy_len]);
                self.match_start -= W_SIZE;
                self.strstart -= W_SIZE;
                self.block_start -= W_SIZE as i64;
                if self.insert > self.strstart {
                    self.insert = self.strstart;
                }
                self.slide_hash();
                more += W_SIZE;
            }
            if self.avail_in() == 0 {
                break;
            }
            let n = self.read_buf(self.strstart + self.lookahead, more);
            self.lookahead += n;
            if self.lookahead + self.insert >= MIN_MATCH {
                let mut str = self.strstart - self.insert;
                self.ins_h = self.window[str as usize] as i32;
                let c = self.window[(str + 1) as usize];
                self.update_hash(c);
                while self.insert != 0 {
                    let c = self.window[(str + MIN_MATCH - 1) as usize];
                    self.update_hash(c);
                    self.prev[(str & W_MASK) as usize] = self.head[self.ins_h as usize];
                    self.head[self.ins_h as usize] = str as u16;
                    str += 1;
                    self.insert -= 1;
                    if self.lookahead + self.insert < MIN_MATCH {
                        break;
                    }
                }
            }
            if !(self.lookahead < MIN_LOOKAHEAD && self.avail_in() != 0) {
                break;
            }
        }

        // ZlibDeflate.cs 277-295: the high-water clear.
        if self.high_water < WINDOW_SIZE as i64 {
            let curr = self.strstart as i64 + self.lookahead as i64;
            if self.high_water < curr {
                let mut init = WINDOW_SIZE as i64 - curr;
                if init > WIN_INIT as i64 {
                    init = WIN_INIT as i64;
                }
                self.clear_window(curr as usize, init as usize);
                self.high_water = curr + init;
            } else if self.high_water < curr + WIN_INIT as i64 {
                let mut init = curr + WIN_INIT as i64 - self.high_water;
                if init > WINDOW_SIZE as i64 - self.high_water {
                    init = WINDOW_SIZE as i64 - self.high_water;
                }
                self.clear_window(self.high_water as usize, init as usize);
                self.high_water += init;
            }
        }
    }

    /// `Array.Clear(window, curr, init)` (285, 292).
    fn clear_window(&mut self, start: usize, len: usize) {
        for slot in self.window.iter_mut().take(start + len).skip(start) {
            *slot = 0;
        }
    }

    /// `LongestMatch` (298-337). The C#'s `strend` local (305) is computed and
    /// never read; it is dropped here and nowhere else does the body differ.
    fn longest_match(&mut self, cur_match: i32) -> i32 {
        let mut chain_length = MAX_CHAIN;
        let scan = self.strstart;
        let mut best_len = self.prev_length;
        let mut nice_match = NICE_MATCH;
        let limit = if self.strstart > MAX_DIST {
            self.strstart - MAX_DIST
        } else {
            NIL
        };
        let mut scan_end1 = self.window[(scan + best_len - 1) as usize];
        let mut scan_end = self.window[(scan + best_len) as usize];

        if self.prev_length >= GOOD_MATCH {
            chain_length >>= 2;
        }
        if nice_match > self.lookahead {
            nice_match = self.lookahead;
        }

        let mut cur_match = cur_match;
        loop {
            if self.window[(cur_match + best_len) as usize] != scan_end
                || self.window[(cur_match + best_len - 1) as usize] != scan_end1
                || self.window[cur_match as usize] != self.window[scan as usize]
                || self.window[(cur_match + 1) as usize] != self.window[(scan + 1) as usize]
            {
                // The C# `continue` (318) runs the chain step in the `while`
                // condition (333); the step stands below the compare, so the
                // empty arm is the `continue`.
            } else {
                // zlib skips scan[2]/match[2] (equal whenever the hashes are)
                // and compares from offset 3 (ZlibDeflate.cs 320-322).
                let mut k = 3;
                while k < MAX_MATCH
                    && self.window[(scan + k) as usize] == self.window[(cur_match + k) as usize]
                {
                    k += 1;
                }
                let len = k;
                if len > best_len {
                    self.match_start = cur_match;
                    best_len = len;
                    if len >= nice_match {
                        break;
                    }
                    scan_end1 = self.window[(scan + best_len - 1) as usize];
                    scan_end = self.window[(scan + best_len) as usize];
                }
            }
            // ZlibDeflate.cs 333: `(cur_match = prev[cur_match & W_MASK]) >
            // limit && --chain_length != 0`.
            cur_match = self.prev[(cur_match & W_MASK) as usize] as i32;
            if !(cur_match > limit) {
                break;
            }
            chain_length -= 1;
            if chain_length == 0 {
                break;
            }
        }

        if best_len <= self.lookahead {
            return best_len;
        }
        self.lookahead
    }

    /// `FlushBlockOnly` (339-344). `block_start` below zero is zlib's NULL
    /// buffer: the block started before the window slid past it (764).
    fn flush_block_only(&mut self, last: bool) {
        if self.block_start >= 0 {
            let buf = self.block_start as i32;
            let stored = self.strstart - buf;
            self.tr_flush_block(buf, stored, last);
        } else {
            // 342: the C# computes `strstart - block_start` as a `long`
            // (`strstart` is an `int`, `block_start` a `long`) and truncates.
            let stored = (self.strstart as i64 - self.block_start) as i32;
            self.tr_flush_block(-1, stored, last);
        }
        self.block_start = self.strstart as i64;
    }

    /// `DeflateSlow` (346-407).
    fn deflate_slow(&mut self) {
        loop {
            if self.lookahead < MIN_LOOKAHEAD {
                self.fill_window();
                if self.lookahead == 0 {
                    break;
                }
            }
            let mut hash_head = NIL;
            if self.lookahead >= MIN_MATCH {
                hash_head = self.insert_string(self.strstart);
            }

            self.prev_length = self.match_length;
            self.prev_match = self.match_start;
            self.match_length = MIN_MATCH - 1;

            if hash_head != NIL
                && self.prev_length < MAX_LAZY
                && self.strstart - hash_head <= MAX_DIST
            {
                self.match_length = self.longest_match(hash_head);
                if self.match_length <= 5
                    && self.match_length == MIN_MATCH
                    && self.strstart - self.match_start > TOO_FAR
                {
                    self.match_length = MIN_MATCH - 1;
                }
            }

            if self.prev_length >= MIN_MATCH && self.match_length <= self.prev_length {
                let max_insert = self.strstart + self.lookahead - MIN_MATCH;
                let bflush = self.tr_tally(
                    self.strstart - 1 - self.prev_match,
                    self.prev_length - MIN_MATCH,
                );
                self.lookahead -= self.prev_length - 1;
                self.prev_length -= 2;
                loop {
                    self.strstart += 1;
                    if self.strstart <= max_insert {
                        self.insert_string(self.strstart);
                    }
                    self.prev_length -= 1;
                    if self.prev_length == 0 {
                        break;
                    }
                }
                self.match_available = false;
                self.match_length = MIN_MATCH - 1;
                self.strstart += 1;
                if bflush {
                    self.flush_block_only(false);
                }
            } else if self.match_available {
                let c = self.window[(self.strstart - 1) as usize];
                let bflush = self.tr_tally(0, c as i32);
                if bflush {
                    self.flush_block_only(false);
                }
                self.strstart += 1;
                self.lookahead -= 1;
            } else {
                self.match_available = true;
                self.strstart += 1;
                self.lookahead -= 1;
            }
        }
        if self.match_available {
            let c = self.window[(self.strstart - 1) as usize];
            self.tr_tally(0, c as i32);
            self.match_available = false;
        }
        self.insert = if self.strstart < MIN_MATCH - 1 {
            self.strstart
        } else {
            MIN_MATCH - 1
        };
        self.flush_block_only(true);
    }

    // ---------------- trees.c (ZlibDeflate.cs 409-795) ----------------

    /// `InitBlock` (411-419): the trees' frequencies cleared, the
    /// end-of-block frequency set and the block totals restarted.
    fn init_block(&mut self) {
        for n in 0..L_CODES {
            self.dyn_ltree_fc[n as usize] = 0;
        }
        for n in 0..D_CODES {
            self.dyn_dtree_fc[n as usize] = 0;
        }
        for n in 0..BL_CODES {
            self.bl_tree_fc[n as usize] = 0;
        }
        self.dyn_ltree_fc[END_BLOCK as usize] = 1;
        self.opt_len = 0;
        self.static_len = 0;
        self.sym_next = 0;
    }

    /// `DCode` (421).
    fn d_code(&self, dist: i32) -> i32 {
        if dist < 256 {
            TABLES.dist_code[dist as usize] as i32
        } else {
            TABLES.dist_code[(256 + (dist >> 7)) as usize] as i32
        }
    }

    /// `TrTally` (423-439): one symbol into `sym_buf` and the two trees'
    /// frequencies.
    fn tr_tally(&mut self, dist: i32, lc: i32) -> bool {
        self.sym_buf[self.sym_next as usize] = dist as u8;
        self.sym_buf[(self.sym_next + 1) as usize] = (dist >> 8) as u8;
        self.sym_buf[(self.sym_next + 2) as usize] = lc as u8;
        if dist == 0 {
            self.dyn_ltree_fc[lc as usize] = self.dyn_ltree_fc[lc as usize].wrapping_add(1);
        } else {
            let dist = dist - 1;
            let code = TABLES.length_code[lc as usize] as i32;
            let slot = (code + LITERALS + 1) as usize;
            self.dyn_ltree_fc[slot] = self.dyn_ltree_fc[slot].wrapping_add(1);
            let d = self.d_code(dist);
            self.dyn_dtree_fc[d as usize] = self.dyn_dtree_fc[d as usize].wrapping_add(1);
        }
        self.sym_next += 3;
        self.sym_next == SYM_END
    }

    /// `SendBits` (441-451). The C#'s `(uint)value` is Rust's `value as u32`,
    /// the same two's-complement bits; the shift stands at `bi_valid`, which
    /// the drain below keeps under 8 before each call adds at most 15 (a code's
    /// bits or a field's), so the shift never passes the width.
    fn send_bits(&mut self, value: i32, length: i32) {
        self.bi_buf |= ((value as u32) as u64) << (self.bi_valid as u32);
        self.bi_valid += length;
        while self.bi_valid >= 8 {
            self.output.push(self.bi_buf as u8);
            self.bi_buf >>= 8;
            self.bi_valid -= 8;
        }
    }

    /// `BiWindup` (453-458).
    fn bi_windup(&mut self) {
        if self.bi_valid > 0 {
            self.output.push(self.bi_buf as u8);
        }
        self.bi_buf = 0;
        self.bi_valid = 0;
    }

    /// `PqDownHeap` (494-507), with `Smaller` (489-492) inlined at its two
    /// sites: the heap, the depths and the tree's frequencies are three
    /// arrays of one object in the C#, and the accessors keep the borrows
    /// sequential here.
    fn pq_down_heap(&mut self, sel: TreeSel, k0: i32) {
        let mut k = k0;
        let v = self.heap[k as usize];
        let mut j = k << 1;
        while j <= self.heap_len {
            if j < self.heap_len {
                let a = self.heap[(j + 1) as usize] as usize;
                let b = self.heap[j as usize] as usize;
                let fa = self.fc(sel, a);
                let fb = self.fc(sel, b);
                if fa < fb || (fa == fb && self.depth[a] <= self.depth[b]) {
                    j += 1;
                }
            }
            let hv = self.heap[j as usize] as usize;
            let fv = self.fc(sel, v as usize);
            let fh = self.fc(sel, hv);
            if fv < fh || (fv == fh && self.depth[v as usize] <= self.depth[hv]) {
                break;
            }
            self.heap[k as usize] = self.heap[j as usize];
            k = j;
            j <<= 1;
        }
        self.heap[k as usize] = v;
    }

    /// `GenBitlen` (510-559): the code lengths over the heap-ordered tree,
    /// the overflow fix-up included, and the `opt_len`/`static_len` totals.
    /// `stree_len` is `None` for the bit-length tree, the C#'s null (695).
    fn gen_bitlen(
        &mut self,
        sel: TreeSel,
        max_code: i32,
        stree_len: Option<&[u16]>,
        extra: &[i32],
        extra_base: i32,
        max_length: i32,
    ) {
        let mut overflow = 0i32;
        for bits in 0..=MAX_BITS {
            self.bl_count[bits as usize] = 0;
        }

        let root = self.heap[self.heap_max as usize];
        self.set_dl(sel, root as usize, 0);
        let mut h = self.heap_max + 1;
        while h < HEAP_SIZE {
            let n = self.heap[h as usize];
            let parent = self.dl(sel, n as usize) as usize;
            let mut bits = self.dl(sel, parent) as i32 + 1;
            if bits > max_length {
                bits = max_length;
                overflow += 1;
            }
            self.set_dl(sel, n as usize, bits as u16);
            h += 1;
            if n > max_code {
                continue;
            }
            self.bl_count[bits as usize] += 1;
            let mut xbits = 0;
            if n >= extra_base {
                xbits = extra[(n - extra_base) as usize];
            }
            let f = self.fc(sel, n as usize) as i64;
            self.opt_len += f * (bits as i64 + xbits as i64);
            if let Some(stree_len) = stree_len {
                self.static_len += f * (stree_len[n as usize] as i64 + xbits as i64);
            }
        }
        if overflow == 0 {
            return;
        }

        loop {
            let mut bits = max_length - 1;
            while self.bl_count[bits as usize] == 0 {
                bits -= 1;
            }
            self.bl_count[bits as usize] -= 1;
            self.bl_count[(bits + 1) as usize] += 2;
            self.bl_count[max_length as usize] -= 1;
            overflow -= 2;
            if !(overflow > 0) {
                break;
            }
        }

        // ZlibDeflate.cs 544-558: `h` stands where the first loop left it,
        // `HEAP_SIZE` (518's `for` exit), and `heap[--h]` walks down from the
        // top. The `continue` at 550 leaves `n` alone and takes the next slot.
        let mut h = HEAP_SIZE;
        let mut bits = max_length;
        loop {
            let mut n = self.bl_count[bits as usize];
            while n != 0 {
                h -= 1;
                let m = self.heap[h as usize];
                if m > max_code {
                    continue;
                }
                if self.dl(sel, m as usize) as i32 != bits {
                    self.opt_len += (bits - self.dl(sel, m as usize) as i32) as i64
                        * self.fc(sel, m as usize) as i64;
                    self.set_dl(sel, m as usize, bits as u16);
                }
                n -= 1;
            }
            bits -= 1;
            if bits == 0 {
                break;
            }
        }
    }

    /// `BuildTree` (561-611): the heap build, the merge loop, then
    /// `GenBitlen` (608) and `GenCodes` (609), the codes written over the
    /// frequencies in the same array, as the `ct_data` union's two halves
    /// share one field (185).
    fn build_tree(
        &mut self,
        sel: TreeSel,
        stree_len: Option<&[u16]>,
        extra: &[i32],
        extra_base: i32,
        elems: i32,
        max_length: i32,
    ) -> i32 {
        let mut max_code = -1i32;
        self.heap_len = 0;
        self.heap_max = HEAP_SIZE;
        for n in 0..elems {
            if self.fc(sel, n as usize) != 0 {
                self.heap_len += 1;
                max_code = n;
                self.heap[self.heap_len as usize] = max_code;
                self.depth[n as usize] = 0;
            } else {
                self.set_dl(sel, n as usize, 0);
            }
        }
        while self.heap_len < 2 {
            self.heap_len += 1;
            let node = if max_code < 2 {
                max_code += 1;
                max_code
            } else {
                0
            };
            self.heap[self.heap_len as usize] = node;
            self.set_fc(sel, node as usize, 1);
            self.depth[node as usize] = 0;
            self.opt_len -= 1;
            if let Some(stree_len) = stree_len {
                self.static_len -= stree_len[node as usize] as i64;
            }
        }
        let mut n = self.heap_len / 2;
        while n >= 1 {
            self.pq_down_heap(sel, n);
            n -= 1;
        }

        let mut node = elems;
        loop {
            let a = self.heap[1];
            self.heap[1] = self.heap[self.heap_len as usize];
            self.heap_len -= 1;
            self.pq_down_heap(sel, 1);
            let b = self.heap[1];
            self.heap_max -= 1;
            self.heap[self.heap_max as usize] = a;
            self.heap_max -= 1;
            self.heap[self.heap_max as usize] = b;
            let fa = self.fc(sel, a as usize);
            let fb = self.fc(sel, b as usize);
            self.set_fc(sel, node as usize, fa.wrapping_add(fb));
            self.depth[node as usize] = self.depth[a as usize]
                .max(self.depth[b as usize])
                .wrapping_add(1);
            self.set_dl(sel, a as usize, node as u16);
            self.set_dl(sel, b as usize, node as u16);
            self.heap[1] = node;
            node += 1;
            self.pq_down_heap(sel, 1);
            if !(self.heap_len >= 2) {
                break;
            }
        }
        self.heap_max -= 1;
        self.heap[self.heap_max as usize] = self.heap[1];

        self.gen_bitlen(sel, max_code, stree_len, extra, extra_base, max_length);
        let bl_count = self.bl_count;
        let codes = gen_codes(self.dl_slice(sel), max_code, &bl_count);
        for (n, code) in codes.iter().enumerate().take(max_code as usize + 1) {
            self.set_fc(sel, n, *code);
        }
        max_code
    }

    fn dl_slice(&self, sel: TreeSel) -> &[u16] {
        match sel {
            TreeSel::Lit => &self.dyn_ltree_dl,
            TreeSel::Dist => &self.dyn_dtree_dl,
            TreeSel::Bl => &self.bl_tree_dl,
        }
    }

    /// `ScanTree` (613-643): the run-length counts of the code lengths into
    /// the bit-length tree's frequencies. The sentinel at 623 is what lets
    /// `SendTree` flush the last run, and `SendTree` reads it back (658).
    fn scan_tree(&mut self, sel: TreeSel, max_code: i32) {
        let mut prevlen = -1i32;
        let mut count = 0i32;
        let mut max_count = 7i32;
        let mut min_count = 4i32;
        let mut nextlen = self.dl(sel, 0) as i32;
        if nextlen == 0 {
            max_count = 138;
            min_count = 3;
        }
        self.set_dl(sel, (max_code + 1) as usize, 0xffff);
        for n in 0..=max_code {
            let curlen = nextlen;
            nextlen = self.dl(sel, (n + 1) as usize) as i32;
            count += 1;
            if count < max_count && curlen == nextlen {
                continue;
            } else if count < min_count {
                self.bl_tree_fc[curlen as usize] =
                    self.bl_tree_fc[curlen as usize].wrapping_add(count as u16);
            } else if curlen != 0 {
                if curlen != prevlen {
                    self.bl_tree_fc[curlen as usize] =
                        self.bl_tree_fc[curlen as usize].wrapping_add(1);
                }
                self.bl_tree_fc[REP_3_6 as usize] =
                    self.bl_tree_fc[REP_3_6 as usize].wrapping_add(1);
            } else if count <= 10 {
                self.bl_tree_fc[REPZ_3_10 as usize] =
                    self.bl_tree_fc[REPZ_3_10 as usize].wrapping_add(1);
            } else {
                self.bl_tree_fc[REPZ_11_138 as usize] =
                    self.bl_tree_fc[REPZ_11_138 as usize].wrapping_add(1);
            }
            count = 0;
            prevlen = curlen;
            if nextlen == 0 {
                max_count = 138;
                min_count = 3;
            } else if curlen == nextlen {
                max_count = 6;
                min_count = 3;
            } else {
                max_count = 7;
                min_count = 4;
            }
        }
    }

    /// `SendCode` (645), over the bit-length tree — the only tree it sends.
    fn send_code_bl(&mut self, c: i32) {
        let v = self.bl_tree_fc[c as usize] as i32;
        let l = self.bl_tree_dl[c as usize] as i32;
        self.send_bits(v, l);
    }

    /// `SendTree` (647-688).
    fn send_tree(&mut self, sel: TreeSel, max_code: i32) {
        let mut prevlen = -1i32;
        let mut count = 0i32;
        let mut max_count = 7i32;
        let mut min_count = 4i32;
        let mut nextlen = self.dl(sel, 0) as i32;
        if nextlen == 0 {
            max_count = 138;
            min_count = 3;
        }
        for n in 0..=max_code {
            let curlen = nextlen;
            nextlen = self.dl(sel, (n + 1) as usize) as i32;
            count += 1;
            if count < max_count && curlen == nextlen {
                continue;
            } else if count < min_count {
                loop {
                    self.send_code_bl(curlen);
                    count -= 1;
                    if count == 0 {
                        break;
                    }
                }
            } else if curlen != 0 {
                if curlen != prevlen {
                    self.send_code_bl(curlen);
                    count -= 1;
                }
                self.send_code_bl(REP_3_6);
                self.send_bits(count - 3, 2);
            } else if count <= 10 {
                self.send_code_bl(REPZ_3_10);
                self.send_bits(count - 3, 3);
            } else {
                self.send_code_bl(REPZ_11_138);
                self.send_bits(count - 11, 7);
            }
            count = 0;
            prevlen = curlen;
            if nextlen == 0 {
                max_count = 138;
                min_count = 3;
            } else if curlen == nextlen {
                max_count = 6;
                min_count = 3;
            } else {
                max_count = 7;
                min_count = 4;
            }
        }
    }

    /// `BuildBlTree` (690-702). The C#'s `bl_max_code` field assignment (695)
    /// is dropped with the field: nothing reads it.
    fn build_bl_tree(&mut self) -> i32 {
        let l_max_code = self.l_max_code;
        let d_max_code = self.d_max_code;
        self.scan_tree(TreeSel::Lit, l_max_code);
        self.scan_tree(TreeSel::Dist, d_max_code);
        self.build_tree(TreeSel::Bl, None, &EXTRA_BLBITS, 0, BL_CODES, MAX_BL_BITS);
        let mut max_blindex = BL_CODES - 1;
        while max_blindex >= 3 {
            if self.bl_tree_dl[BL_ORDER[max_blindex as usize] as usize] != 0 {
                break;
            }
            max_blindex -= 1;
        }
        self.opt_len += 3 * (max_blindex as i64 + 1) + 5 + 5 + 4;
        max_blindex
    }

    /// `SendAllTrees` (704-712).
    fn send_all_trees(&mut self, lcodes: i32, dcodes: i32, blcodes: i32) {
        self.send_bits(lcodes - 257, 5);
        self.send_bits(dcodes - 1, 5);
        self.send_bits(blcodes - 4, 4);
        for rank in 0..blcodes {
            let v = self.bl_tree_dl[BL_ORDER[rank as usize] as usize] as i32;
            self.send_bits(v, 3);
        }
        self.send_tree(TreeSel::Lit, lcodes - 1);
        self.send_tree(TreeSel::Dist, dcodes - 1);
    }

    /// `SendCode` (645), over either block's two trees.
    fn send_code_src(&mut self, c: i32, src: TreeSrc) {
        let v = self.code_of(src, c as usize) as i32;
        let l = self.len_of(src, c as usize) as i32;
        self.send_bits(v, l);
    }

    /// `CompressBlock` (714-751): the symbols over the given trees. The C#
    /// takes the four arrays as parameters; the two tree sources say which
    /// they are (the statics live in [`TABLES`], the dynamics in this state
    /// with the codes over the frequencies, 609).
    fn compress_block(&mut self, lsrc: TreeSrc, dsrc: TreeSrc) {
        let mut sx = 0usize;
        if self.sym_next != 0 {
            loop {
                let mut dist = self.sym_buf[sx] as i32;
                sx += 1;
                dist += (self.sym_buf[sx] as i32) << 8;
                sx += 1;
                let mut lc = self.sym_buf[sx] as i32;
                sx += 1;
                if dist == 0 {
                    self.send_code_src(lc, lsrc);
                } else {
                    let mut code = TABLES.length_code[lc as usize] as i32;
                    self.send_code_src(code + LITERALS + 1, lsrc);
                    let mut extra = EXTRA_LBITS[code as usize];
                    if extra != 0 {
                        lc -= TABLES.base_length[code as usize];
                        self.send_bits(lc, extra);
                    }
                    dist -= 1;
                    code = self.d_code(dist);
                    self.send_code_src(code, dsrc);
                    extra = EXTRA_DBITS[code as usize];
                    if extra != 0 {
                        dist -= TABLES.base_dist[code as usize];
                        self.send_bits(dist, extra);
                    }
                }
                if !(sx < self.sym_next as usize) {
                    break;
                }
            }
        }
        self.send_code_src(END_BLOCK, lsrc);
    }

    /// `TrStoredBlock` (753-762). `buf < 0` never reaches it — 778's
    /// `buf >= 0` guard stands between — so the window reads are in bounds.
    fn tr_stored_block(&mut self, buf: i32, stored_len: i32, last: bool) {
        self.send_bits((STORED_BLOCK << 1) + if last { 1 } else { 0 }, 3);
        self.bi_windup();
        self.output.push(stored_len as u8);
        self.output.push((stored_len >> 8) as u8);
        // The C#'s `(byte)~stored_len` and `(byte)(~stored_len >> 8)` are the
        // low byte of the complement and the next byte up: the same bytes the
        // complement of the two halves written above are.
        self.output.push(!(stored_len as u8));
        self.output.push(!((stored_len >> 8) as u8));
        for i in 0..stored_len {
            let b = self.window[(buf + i) as usize];
            self.output.push(b);
        }
    }

    /// `TrFlushBlock` (765-795): the three block shapes and the choice between
    /// them.
    fn tr_flush_block(&mut self, buf: i32, stored_len: i32, last: bool) {
        self.l_max_code = self.build_tree(
            TreeSel::Lit,
            Some(&TABLES.static_ltree_len),
            &EXTRA_LBITS,
            LITERALS + 1,
            L_CODES,
            MAX_BITS,
        );
        self.d_max_code = self.build_tree(
            TreeSel::Dist,
            Some(&TABLES.static_dtree_len),
            &EXTRA_DBITS,
            0,
            D_CODES,
            MAX_BITS,
        );
        let max_blindex = self.build_bl_tree();

        let mut opt_lenb = (self.opt_len + 3 + 7) >> 3;
        let static_lenb = (self.static_len + 3 + 7) >> 3;
        if static_lenb <= opt_lenb {
            opt_lenb = static_lenb;
        }

        if (stored_len as i64) + 4 <= opt_lenb && buf >= 0 {
            self.tr_stored_block(buf, stored_len, last);
        } else if static_lenb == opt_lenb {
            self.send_bits((STATIC_TREES << 1) + if last { 1 } else { 0 }, 3);
            self.compress_block(TreeSrc::StaticLit, TreeSrc::StaticDist);
        } else {
            self.send_bits((DYN_TREES << 1) + if last { 1 } else { 0 }, 3);
            self.send_all_trees(self.l_max_code + 1, self.d_max_code + 1, max_blindex + 1);
            self.compress_block(TreeSrc::DynLit, TreeSrc::DynDist);
        }
        self.init_block();
        if last {
            self.bi_windup();
        }
    }
}
