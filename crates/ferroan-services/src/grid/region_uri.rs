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
//   Source/OpenSim.Framework/RegionURI.cs
//   Source/OpenSim.Framework/Util.cs (buildHGRegionURI 528-641,
//     GetHostFromDNS 1774-1818)
//   OpenSim-NGC/OpenSim-Tranquillity @ 7dbaf74dd6d4c520d31875b7e37a31fade29323a (Pin10)
// The byte buffer this parser reads through is `osUTF8Slice`,
//   OpenMetaverse.Types/OSUTF8Slice.cs
//   OpenSim-NGC/libopenmetaverse @ a3596616c1c8cf23d2cfb9c71e0b0b4dd36d7d6b
// and `Uri.UnescapeDataString` is
//   src/libraries/System.Private.Uri/src/System/UriExt.cs 574, with
//   UriHelper.cs 380 and PercentEncodingHelper.cs 12
//   dotnet/runtime v10.0.15, as `crates/ferroan-scripting`'s `unescape_url`
// ports it for `llUnescapeURL`. The host gate is `host_name.rs`.
// The C# source is not copied.
// Ferroan changes: Copyright (c) 2026 Ferroan contributors,
// SPDX-License-Identifier: MIT

//! `RegionURI`, the parser the grid service's name lookups read a name through.
//!
//! Every step of [`RegionUri::parse_into`] follows `RegionURI.cs` 106–474,
//! including the places where the pin does not do what it looks like it does:
//!
//! * `osUTF8Slice.IndexOf(byte[])` scans `i < m_len - otherlen`, not `<=`, so a
//!   separator ending exactly at the end of the buffer is never found
//!   (`OSUTF8Slice.cs` 1133–1156). `http://` therefore carries no schema: the
//!   `/` at 5 is read as the coordinate separator at 271, the slice before it
//!   is `"http:"`, and the `:` at 4 passes the `> 0` test at 296, which clears
//!   the flags and returns. The recorded answer is `IsValid` false with every
//!   field at its default — and that answer alone does not separate the miss
//!   from a correct scan, because the guard at 131 clears the flags the same
//!   way when the separator *is* found three bytes from the end. The two
//!   recorded forms that do separate them are `://`, whose region name is `:`
//!   and whose flags are cleared by the coordinate refusal at 324 rather than
//!   by the `indx == 0` return at 124, and `probe|!!`, which is valid with
//!   `HasRegionName` and `IsLocalGrid` (flags 160) and would be cleared at 131
//!   instead. docs/TRANQUILLITY_BUGS.md, TB343.
//! * `tmpSlice.IndexOfAny(forbidonname) > 0` compares against zero, so a
//!   forbidden character in the *first* position of a region name is allowed
//!   (line 296): `.name` and `,name` are region names.
//! * The port and coordinate accumulators are C# `int` with no overflow check
//!   and the project does not set `CheckForOverflowUnderflow`, so a long digit
//!   run wraps. The port wraps too, and the wrapped value is what the
//!   `tmpport > 64 * 1024` test at 193 then answers against, so the wrap is
//!   observable and not an internal detail: `4294967297` is 2^32 + 1, which
//!   accumulates to 1 and passes the cap rather than being refused by it. Four
//!   recorded `uri` forms hold that, one per accumulator — a port of
//!   `4294967297` answering 1, an x of `4294967297` answering 1, and a z of
//!   `-2147483648` answering `int.MinValue` in each of the two coordinate
//!   grammars, where the sign multiply overflows on its own.
//! * `HasCoords` and `HasUserPass` are declared and never set, `UserPass` is
//!   never filled, and `nameSep` (36) is never read.
//! * The schema check trims *every* trailing `s` after testing the last one
//!   (138–142), so `hgss://` is a secure `hg`.
//!
//! `ResolveDNS` is ported as [`RegionUri::resolve_dns`], which goes through the
//! [`DnsResolver`] the grid service holds and which the pin calls on the
//! host-bearing path only (543–546, 601–604 and 642–645). Its
//! `Util.GetHostFromDNS` (`Util.cs` 1774–1818) answers a literal from its text,
//! caches for five minutes and runs a lookup with no deadline of its own;
//! Ferroan bounds every lookup under `hypergrid.dns-seconds` and keeps no
//! cache, and a host nothing resolves answers the pin's null, which
//! `ResolveDNS` reads as false
//! (D-Q37a2a-the-map-search-turns-on-with-the-linker). The
//! `RegionURI(string, GridInfo)` constructor at 77–104, `HostUrlEndSlash` (511)
//! and `RegionUrlAndName` (516) belong to the linker and login, not to this
//! row.
//!
//! The pin's `Parse` throws nothing. `RegionURI.cs` carries no `throw`
//! statement, and every window read clamps instead of running off the buffer:
//! the indexer at `OSUTF8Slice.cs` 127–149 pulls `i` back to `m_len - 1` and
//! then to `m_data.Length - 1`, `SubUTF8` (601–635) clamps `start` and `len`,
//! and `SubUTF8Self` (644–698) empties the window rather than moving past it.
//! `ToString` (242–247) is `Encoding.UTF8.GetString`, whose default replaces an
//! invalid sequence rather than throwing.
//!
//! So a fault is never the pin's exception. It is this port's refusal where
//! following the pin would read a byte outside the window or run the
//! `do { --last; }` loop at `SubUTF8` 618–623 forever ([`RegionUriFault`]).
//! `ProcessRequest` catches every exception inside a handler and answers the
//! bare failure document (`GridServerPostHandler.cs` 131–136), so a fault
//! reaches the caller as that document and never as a Rust error of its own.

use std::fmt;
use std::future::Future;
use std::net::IpAddr;
use std::pin::Pin;
use std::sync::Arc;
use std::time::{Duration, Instant};

use ferroan_diag::{self, HYPERGRID_DNS_SECONDS, Kind};

use crate::grid::host_name::check_host_name;

/// `://`, the schema separator (34).
const SCHEMA_SEP: &[u8] = b"://";
/// `|!!`, the alternate schema separator (35).
const ALT_SCHEMA_SEP: &[u8] = b"|!!";
/// `:|`, the port separator preference (39).
const ALT_PORT_SEP_PREF: &[u8] = b":|";
/// `:/ +|`, the name separators (37).
const ALT_NAME_SEP: &[u8] = b":/ +|";
/// `+%`, the escape prefix (38).
const ESCAPE_PREF: &[u8] = b"+%";
/// `.,:;\/`, forbidden on a region name unless it is first (40).
const FORBID_ON_NAME: &[u8] = b".,:;\\/";

/// `URIFlags.HasHost` (46). `HasResolvedHost` (47), `HasUserPass` (49) and
/// `HasCoords` (51) are declared by the pin and never set by `Parse`; they are
/// kept so the flag word has the pin's width and meaning.
pub const FLAG_HAS_HOST: u32 = 1 << 1;
/// `URIFlags.HasResolvedHost` (47), set only by `ResolveDNS`.
pub const FLAG_HAS_RESOLVED_HOST: u32 = 1 << 2;
/// `URIFlags.HasUserName` (48).
pub const FLAG_HAS_USER_NAME: u32 = 1 << 3;
/// `URIFlags.HasUserPass` (49), never set by the pin.
pub const FLAG_HAS_USER_PASS: u32 = 1 << 4;
/// `URIFlags.HasRegionName` (50).
pub const FLAG_HAS_REGION_NAME: u32 = 1 << 5;
/// `URIFlags.HasCoords` (51), never set by the pin.
pub const FLAG_HAS_COORDS: u32 = 1 << 6;
/// `URIFlags.IsLocalGrid` (53), "this must be set externally".
pub const FLAG_IS_LOCAL_GRID: u32 = 1 << 7;

/// The field defaults (59–67). `Parse` resets only `Flags`, so a parse that
/// refuses late leaves these as they are.
const DEFAULT_SCHEMA: &str = "http://";
const DEFAULT_PORT: i32 = 80;
const DEFAULT_X: i32 = 127;
const DEFAULT_Y: i32 = 127;
const DEFAULT_Z: i32 = 2;

/// The port ceiling: `tmpport > 64 * 1024` refuses (193).
const MAX_PORT: i32 = 64 * 1024;

/// What the pin does where Rust cannot follow it: read past the end of the
/// buffer, pass a negative length to `Encoding.UTF8.GetString`, or run the
/// `do { --last; }` loop at 618–623 and 680–685, whose condition reads
/// `m_data[start]` and so never ends when that byte is a continuation. The last
/// needs a window starting mid-code-point, which well-formed UTF-8 reached
/// through ASCII separators cannot produce, so it is unreachable rather than
/// rare; Ferroan refuses instead of hanging.
///
/// The field names the C# construct, so a readout says which one fired.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RegionUriFault(pub &'static str);

impl fmt::Display for RegionUriFault {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "RegionURI: {}", self.0)
    }
}

impl std::error::Error for RegionUriFault {}

/// `osUTF8Slice`: a window over a UTF-8 byte buffer, with the pin's offset and
/// length arithmetic.
///
/// The C# class shares one `byte[]` between a slice and its `SubUTF8` views, so
/// a writer through a view is visible in the original. Nothing in `RegionURI`
/// writes through a view: the only byte writer is `ToASCIILowerSelf`, and both
/// call sites (136 and 252) run on a `Clone()` or a fresh buffer, which own
/// their array. Every other mutation moves `m_offset` or `m_len`. The port
/// therefore shares the buffer behind an `Arc` and gives `Clone()` a copy of its
/// own, which is the same observation.
#[derive(Clone)]
struct Slice {
    data: Arc<[u8]>,
    offset: isize,
    len: isize,
}

/// The name of the C# read that found no byte to read.
const FAULT_INDEXER: &str = "osUTF8Slice indexer";
/// The name of the C# decode that found a negative length.
const FAULT_GET_STRING: &str = "Encoding.UTF8.GetString";
/// The name of the C# code-point cut that would not end.
const FAULT_CUT: &str = "SubUTF8 code-point cut";

impl Slice {
    /// `new osUTF8Slice(string)` (97–102), whose bytes are
    /// `Utils.StringToBytesNoTerm`: the UTF-8 encoding of the text with no
    /// terminator. A Rust `str` is already UTF-8, so the encoding is the input's
    /// own bytes.
    fn from_text(text: &str) -> Self {
        Self::from_vec(text.as_bytes().to_vec())
    }

    /// The same constructor over bytes another path already produced.
    fn from_vec(data: Vec<u8>) -> Self {
        let len = data.len() as isize;
        Self {
            data: Arc::from(data),
            offset: 0,
            len,
        }
    }

    fn capacity(&self) -> isize {
        self.data.len() as isize
    }

    /// `Length` (151–154). Negative after a cut the pin leaves negative.
    fn len(&self) -> isize {
        self.len
    }

    /// `Clone()` (427–432): a copy of the whole buffer, the same window.
    fn clone_buffer(&self) -> Self {
        Self {
            data: Arc::from(self.data.to_vec()),
            offset: self.offset,
            len: self.len,
        }
    }

    /// The indexer (127–149). Three clamps, then a fallback to the *array's*
    /// first element, which is not necessarily inside this window: with
    /// `m_len == 0` and `i == 0` the pin reads `m_data[m_offset - 1]`, the byte
    /// before the window, or `m_data[0]` when the window starts at zero. An
    /// empty buffer throws `IndexOutOfRangeException` there.
    fn byte(&self, i: isize) -> Option<u8> {
        let mut i = i;
        if i >= self.len {
            i = self.len - 1;
        }
        i = i.wrapping_add(self.offset);
        if i >= self.capacity() {
            i = self.capacity() - 1;
        }
        if i <= 0 {
            return self.data.first().copied();
        }
        // A window whose offset and length satisfy `offset + len <= capacity`
        // never reaches past the array here, so this is the empty-buffer case
        // and nothing else.
        usize::try_from(i)
            .ok()
            .and_then(|index| self.data.get(index).copied())
    }

    /// `SelfTrimStart(byte)` (746–753).
    fn self_trim_start_byte(&mut self, b: u8) {
        while self.len > 0 {
            match self.head() {
                Some(byte) if byte == b => {
                    self.offset += 1;
                    self.len -= 1;
                }
                _ => break,
            }
        }
    }

    /// `SelfTrimStart(byte[])` (755–762).
    fn self_trim_start_set(&mut self, set: &[u8]) {
        while self.len > 0 {
            match self.head() {
                Some(byte) if set.contains(&byte) => {
                    self.offset += 1;
                    self.len -= 1;
                }
                _ => break,
            }
        }
    }

    /// `SelfTrimEnd(byte)` (785–795).
    fn self_trim_end_byte(&mut self, b: u8) {
        if self.len == 0 {
            return;
        }
        let mut last = self.offset.wrapping_add(self.len).wrapping_sub(1);
        while self.len > 0 {
            match self.at(last) {
                Some(byte) if byte == b => {
                    last -= 1;
                    self.len -= 1;
                }
                _ => break,
            }
        }
    }

    /// `IndexOf(byte)` (1067–1075): the window's own index, or -1.
    fn index_of_byte(&self, b: u8) -> isize {
        for index in 0..self.len {
            match self.at(self.offset.wrapping_add(index)) {
                Some(byte) if byte == b => return index,
                // An out-of-window read cannot happen while `offset + len` is
                // inside the buffer, which every constructor here keeps.
                _ => {}
            }
        }
        -1
    }

    /// `IndexOf(byte[])` (1133–1156), **with the pin's off-by-one**: the scan
    /// runs `i < m_len - otherlen`, so a match ending at the window's last byte
    /// is never found, and a window exactly as long as the needle answers -1
    /// without scanning at all.
    fn index_of_bytes(&self, other: &[u8]) -> isize {
        let other_len = other.len() as isize;
        if other_len > self.len || other_len == 0 {
            return -1;
        }
        for index in 0..(self.len - other_len) {
            let mut matched = true;
            for (offset, &want) in other.iter().enumerate() {
                match self.at(self
                    .offset
                    .wrapping_add(index)
                    .wrapping_add(offset as isize))
                {
                    Some(byte) if byte == want => {}
                    _ => {
                        matched = false;
                        break;
                    }
                }
            }
            if matched {
                return index;
            }
        }
        -1
    }

    /// `IndexOfAny(byte[])` (1166–1174): the first index whose byte is in the
    /// set, or -1.
    fn index_of_any(&self, set: &[u8]) -> isize {
        for index in 0..self.len {
            match self.at(self.offset.wrapping_add(index)) {
                Some(byte) if set.contains(&byte) => return index,
                _ => {}
            }
        }
        -1
    }

    /// `EndsWith(byte)` (1000–1003): the window's last byte, read with no
    /// bound. An empty window reads `m_data[m_offset - 1]`, the byte before it.
    fn end_with_byte(&self, b: u8) -> Option<bool> {
        let at = self.offset.wrapping_add(self.len).wrapping_sub(1);
        Some(self.at(at)? == b)
    }

    /// `ToASCIILowerSelf()` (560–575): `A`–`Z` in place. The pin walks raw
    /// pointers, so a negative length runs no loop and an out-of-range window
    /// writes past the array; this leaves both alone and rebuilds the buffer
    /// when the window is real, which is what the pin does for the two windows
    /// it is called on.
    fn ascii_lower_self(&mut self) {
        if self.len <= 0 {
            return;
        }
        let (Some(start), Some(count)) = (
            usize::try_from(self.offset).ok(),
            usize::try_from(self.len).ok(),
        ) else {
            return;
        };
        let Some(end) = start.checked_add(count) else {
            return;
        };
        if end > self.data.len() {
            return;
        }
        let mut rebuilt = self.data.to_vec();
        for byte in &mut rebuilt[start..end] {
            if (0x41..=0x5A).contains(byte) {
                *byte |= 0x20;
            }
        }
        self.data = Arc::from(rebuilt);
    }

    /// `SubUTF8(int)` (595–598), a view.
    fn sub_utf8(&self, start: isize) -> Option<Self> {
        self.sub_utf8_from(start, self.len - start)
    }

    /// `SubUTF8(int, int)` (601–635), a view: the window is clamped, the start
    /// becomes absolute, and both ends are cut back to a code point.
    fn sub_utf8_from(&self, start: isize, len: isize) -> Option<Self> {
        let start = if start < 0 { 0 } else { start };
        let len = if len > self.len { self.len } else { len };
        let start = start.wrapping_add(self.offset);
        if start >= self.capacity() {
            // `new osUTF8Slice(m_data, m_data.Length - 1, 0)`: an empty window
            // parked on the last byte, or on -1 for an empty buffer.
            return Some(Self {
                data: Arc::clone(&self.data),
                offset: self.capacity() - 1,
                len: 0,
            });
        }
        let last = cut(self, start, len)?;
        Some(Self {
            data: Arc::clone(&self.data),
            offset: start,
            len: last - start + 1,
        })
    }

    /// `SubUTF8Self(int)` (638–641), in place.
    fn sub_utf8_self(&mut self, start: isize) -> Option<()> {
        self.sub_utf8_self_to(start, self.len - start)
    }

    /// `SubUTF8Self(int, int)` (644–698), in place.
    fn sub_utf8_self_to(&mut self, start: isize, len: isize) -> Option<()> {
        if self.len == 0 {
            return Some(());
        }
        let start = if start < 0 {
            0
        } else if start >= self.len {
            self.offset = self.offset.wrapping_add(self.len - 1);
            self.len = 0;
            return Some(());
        } else {
            start
        };
        if len == 0 {
            self.len = 0;
            return Some(());
        }
        let len = if len > self.len { self.len } else { len };
        let start = start.wrapping_add(self.offset);
        if start >= self.capacity() {
            self.offset = self.capacity() - 1;
            self.len = 0;
            return Some(());
        }
        let last = cut(self, start, len)?;
        self.offset = start;
        self.len = last - start + 1;
        Some(())
    }

    /// `ToString()` (242–247): the window's bytes decoded as UTF-8. A negative
    /// length or a range past the buffer throws `ArgumentException` there.
    fn to_text(&self) -> Option<String> {
        if self.len == 0 {
            return Some(String::new());
        }
        if self.len < 0 {
            return None;
        }
        let start = usize::try_from(self.offset).ok()?;
        let end = start.checked_add(usize::try_from(self.len).ok()?)?;
        let bytes = self.data.get(start..end)?;
        // `Encoding.UTF8.GetString` replaces a malformed subpart with U+FFFD,
        // as `from_utf8_lossy` does.
        Some(String::from_utf8_lossy(bytes).into_owned())
    }

    /// The byte at a window-relative index, or `None` where the pin's raw read
    /// would leave the array.
    fn at(&self, index: isize) -> Option<u8> {
        if index < 0 {
            return None;
        }
        usize::try_from(index)
            .ok()
            .and_then(|index| self.data.get(index).copied())
    }

    /// The byte at the window's start, for the trims, which the pin reads
    /// through the array's own indexer and so never bounds.
    fn head(&self) -> Option<u8> {
        self.at(self.offset)
    }
}

/// The two "cut at code points" walks both `SubUTF8` and `SubUTF8Self` run
/// (616–632 and 678–694). They are the same statements, so they are one here.
///
/// The first walk's condition reads `m_data[start]`, which the loop body does
/// not change, so a continuation byte at `start` makes it run for ever. That
/// needs a window starting mid-code-point, which well-formed UTF-8 reached
/// through ASCII separators cannot produce.
fn cut(slice: &Slice, start: isize, len: isize) -> Option<isize> {
    let mut last = start.wrapping_add(len).wrapping_sub(1);
    if start > 0 {
        let head = slice.at(start)?;
        if head & 0x80 != 0 {
            if head & 0xC0 != 0xC0 {
                return None;
            }
            last -= 1;
        }
    }
    if last > start {
        let tail = slice.at(last)?;
        if tail & 0x80 != 0 {
            // This walk's condition moves with `last`, so it ends at `start`
            // at the latest.
            while last > start {
                let byte = slice.at(last)?;
                if byte & 0xC0 == 0xC0 {
                    break;
                }
                last -= 1;
            }
        }
    }
    Some(last)
}

/// `Uri.UnescapeDataString(string)`, as `crates/ferroan-scripting`'s
/// `unescape_url` ports it for `llUnescapeURL`: a maximal run of `%XX` decodes
/// as UTF-8, and an undecodable subpart leaves as the three characters that
/// wrote it. `+` is a `+`; nothing throws.
///
/// The runtime's own words for the mode the pin gets are "just unescape
/// everything, leave bad escaped sequences as is" (`UriEnumTypes.cs` 92 at
/// dotnet/runtime v10.0.15): the entry point is `UriExt.cs` 574, the scan is
/// `UriHelper.cs` 380 and the run decoding is `PercentEncodingHelper.cs` 12,
/// which reads a run of escapes above `0x7F` with `Rune.DecodeFromUtf8` and
/// appends the original `%XX` text for the bytes it cannot decode. An escape
/// that decodes to a reserved character is decoded like any other; a `%` whose
/// hex digits are not stays.
///
/// The pin calls the string overload and then re-encodes through
/// `new osUTF8Slice(string)`, so decoding the UTF-8 bytes and keeping UTF-8 out
/// is the same observation. The eight `uri` forms that carry an escape — six
/// invalid ones, `Ferr%FFoan`, `%C3%A9%zz`, `Ferroan%E0%A4%A`, `caf%C3%A9%FF`,
/// and the host and user name forms, and two the runtime decodes,
/// `Ferroan%25East` and `Ferroan%2BEast` —
/// record these answers from the pin's own runtime in
/// `fixtures/grid/service.json`, so the U+FFFD replacement an
/// `Encoding.UTF8.GetString` port would give is excluded by a recording and
/// not by this comment.
fn unescape_data_string(text: &str) -> String {
    let src = text.as_bytes();
    let mut out = Vec::with_capacity(src.len());
    let mut index = 0usize;
    while index < src.len() {
        if starts_run(src, index) {
            let mut run: Vec<u8> = Vec::new();
            let mut original: Vec<u8> = Vec::new();
            while starts_run(src, index) {
                run.push((hex_value(src[index + 1]) << 4) | hex_value(src[index + 2]));
                original.extend_from_slice(&src[index..index + 3]);
                index += 3;
            }
            flush_run(&mut out, &run, &original);
        } else {
            out.push(src[index]);
            index += 1;
        }
    }
    String::from_utf8_lossy(&out).into_owned()
}

fn starts_run(src: &[u8], index: usize) -> bool {
    index + 2 < src.len()
        && src[index] == b'%'
        && src[index + 1].is_ascii_hexdigit()
        && src[index + 2].is_ascii_hexdigit()
}

fn hex_value(byte: u8) -> u8 {
    match byte {
        b'0'..=b'9' => byte - b'0',
        b'a'..=b'f' => byte - b'a' + 10,
        // `starts_run` admitted A-F; the guard keeps this total.
        _ => byte - b'A' + 10,
    }
}

fn flush_run(out: &mut Vec<u8>, run: &[u8], original: &[u8]) {
    let mut done = 0usize;
    while done < run.len() {
        let rest = &run[done..];
        match std::str::from_utf8(rest) {
            Ok(decoded) => {
                out.extend_from_slice(decoded.as_bytes());
                done = run.len();
            }
            Err(error) => {
                let valid = error.valid_up_to();
                if valid > 0 {
                    out.extend_from_slice(&rest[..valid]);
                    done += valid;
                }
                let invalid = error.error_len().unwrap_or(rest.len() - valid);
                out.extend_from_slice(&original[done * 3..(done + invalid) * 3]);
                done += invalid;
            }
        }
    }
}

/// `string.IsNullOrWhiteSpace` (109): the empty string, or every character
/// Unicode whitespace. A probe on .NET 10.0.15, the runtime the grid's
/// recording names, answers false for U+001B to U+001F, U+007F, U+200B and
/// NUL and true for U+0020, U+0085, U+00A0 and U+3000: the runtime's
/// whitespace set is the Unicode `White_Space` property itself, and Rust's
/// `char::is_whitespace` tests that property.
/// The probe, its answers and its source are recorded in
/// `docs/found/Q29d.md`.
fn is_null_or_whitespace(text: &str) -> bool {
    text.is_empty() || text.chars().all(|c| c.is_whitespace())
}

/// A parsed `RegionURI`. The fields are public because the pin's are, and the
/// six lookups read `RegionName`, `Host`, `Port`, `Username` and the flags.
#[derive(Clone, Debug)]
pub struct RegionUri {
    /// `originalURI` (58): the text the parse started from.
    pub original_uri: String,
    /// `Flags` (56), the `URIFlags` word.
    pub flags: u32,
    /// `Schema` (59): `http://` or `https://`.
    pub schema: String,
    /// `Host` (60): lower-cased, unescaped and `+`-turned-into-space, or empty.
    pub host: String,
    /// `Port` (61): 80 by default, 443 for a secure schema.
    pub port: i32,
    /// `RegionName` (62).
    pub region_name: String,
    /// `Username` (63).
    pub username: String,
    /// `UserPass` (64), which the pin never fills.
    pub user_pass: String,
    /// `X`, `Y` and `Z` (65–67): 127, 127 and 2 by default.
    pub x: i32,
    pub y: i32,
    pub z: i32,
    /// `IP` (58): the address [`RegionUri::resolve_dns`] found, and `None`
    /// until it runs. The pin's field is an `IPAddress`, whose null is Rust's
    /// `None`; nothing in the linker path reads it, and the teleport rows that
    /// do read it are Q37b's.
    pub ip: Option<IpAddr>,
}

impl RegionUri {
    /// `new RegionURI(string)` (69–75): `Parse`, then `IsLocalGrid` when there
    /// is no host but there is a region name.
    pub fn parse(original_uri: &str) -> Result<Self, RegionUriFault> {
        let mut uri = Self::default_fields(original_uri);
        uri.parse_into(original_uri)?;
        if !uri.has_host() && uri.has_region_name() {
            uri.flags |= FLAG_IS_LOCAL_GRID;
        }
        Ok(uri)
    }

    fn default_fields(original_uri: &str) -> Self {
        Self {
            original_uri: original_uri.to_owned(),
            flags: 0,
            schema: DEFAULT_SCHEMA.to_owned(),
            host: String::new(),
            port: DEFAULT_PORT,
            region_name: String::new(),
            username: String::new(),
            user_pass: String::new(),
            x: DEFAULT_X,
            y: DEFAULT_Y,
            z: DEFAULT_Z,
            ip: None,
        }
    }

    /// `Parse(string)` (106–474), step for step.
    fn parse_into(&mut self, input_uri: &str) -> Result<(), RegionUriFault> {
        self.flags = 0;
        if is_null_or_whitespace(input_uri) {
            return Ok(());
        }

        let mut input = Slice::from_text(input_uri);
        input.self_trim_start_byte(b' ');
        input.self_trim_start_byte(b'+');

        let mut first_dot = input.index_of_byte(b'.');
        if first_dot == 0 {
            return Ok(());
        }

        // The schema. Both separators go through `IndexOf(byte[])`, so the
        // off-by-one applies to each.
        let mut index = input.index_of_bytes(SCHEMA_SEP);
        if index == 0 {
            return Ok(());
        }
        if index < 0 {
            index = input.index_of_bytes(ALT_SCHEMA_SEP);
        }
        if index == 0 {
            return Ok(());
        }
        if index > 0 {
            if index < 2 || input.len() < index + 4 || (first_dot > 0 && index > first_dot) {
                return Ok(());
            }

            let mut is_secure = false;
            let mut schema = input
                .sub_utf8_from(0, index)
                .ok_or(RegionUriFault(FAULT_CUT))?
                .clone_buffer();
            schema.ascii_lower_self();
            if schema
                .end_with_byte(b's')
                .ok_or(RegionUriFault(FAULT_INDEXER))?
            {
                is_secure = true;
                schema.self_trim_end_byte(b's');
            }

            let text = schema.to_text().ok_or(RegionUriFault(FAULT_GET_STRING))?;
            match text.as_str() {
                "http" | "hg" | "hop" | "surl" | "x-grid-info" => {
                    // Only https has this defined.
                    if is_secure {
                        self.schema = "https://".to_owned();
                        self.port = 443;
                    }
                }
                _ => return Ok(()),
            }

            index += 3;
            input
                .sub_utf8_self(index)
                .ok_or(RegionUriFault(FAULT_CUT))?;
            first_dot -= index;
        }

        let mut name_start: isize = 0;
        if first_dot > 0 {
            // The C# starts `hostEnd` at -1; both arms of the `index > 0` test
            // below assign it before line 724's `hostEnd <= 0` reads it, so
            // there is no initial value to carry.
            let host_end: isize;
            let mut host = input.clone_buffer();

            index = input.index_of_any(ALT_PORT_SEP_PREF);
            if index > 0 {
                if index < first_dot {
                    return Ok(());
                }
                host_end = index;
                index += 1;
                let mut port: i32 = 0;
                while index < input.len() {
                    let c = input.byte(index).ok_or(RegionUriFault(FAULT_INDEXER))?;
                    if !c.is_ascii_digit() {
                        break;
                    }
                    port = port.wrapping_mul(10).wrapping_add(i32::from(c - b'0'));
                    index += 1;
                }
                if index > host_end + 1 {
                    if port > MAX_PORT {
                        return Ok(());
                    }
                    self.port = port;
                }
                input
                    .sub_utf8_self(index)
                    .ok_or(RegionUriFault(FAULT_CUT))?;
                input.self_trim_start_set(ALT_NAME_SEP);
            } else {
                index = input.index_of_any(ALT_NAME_SEP);
                if index < 0 {
                    host_end = input.len();
                    name_start = -1;
                } else {
                    host_end = index;
                    name_start = index + 1;
                }
            }

            if host_end <= 0 {
                return Ok(());
            }

            host.sub_utf8_self_to(0, host_end)
                .ok_or(RegionUriFault(FAULT_CUT))?;
            index = host.index_of_byte(b'@');
            if index >= 0 {
                if index > 0 {
                    let user = host
                        .sub_utf8_from(0, index)
                        .ok_or(RegionUriFault(FAULT_CUT))?;
                    let text = user.to_text().ok_or(RegionUriFault(FAULT_GET_STRING))?;
                    // 224–232: unescape first, then the `+` for a space.
                    self.username = if user.index_of_any(ESCAPE_PREF) >= 0 {
                        unescape_data_string(&text).replace('+', " ")
                    } else {
                        text
                    };
                    if !self.username.is_empty() {
                        self.flags |= FLAG_HAS_USER_NAME;
                    }
                }
                index += 1;
                host.sub_utf8_self(index).ok_or(RegionUriFault(FAULT_CUT))?;
            }
            if host.len() == 0 {
                self.flags = 0;
                return Ok(());
            }

            // 245–251: unescape, then the `+` for a space, then a fresh slice
            // over the unescaped text.
            if host.index_of_any(ESCAPE_PREF) >= 0 {
                let text = host.to_text().ok_or(RegionUriFault(FAULT_GET_STRING))?;
                host = Slice::from_vec(unescape_data_string(&text).replace('+', " ").into_bytes());
            }
            host.ascii_lower_self();
            self.host = host.to_text().ok_or(RegionUriFault(FAULT_GET_STRING))?;

            // `Uri.CheckHostName`, and the pin refuses `Unknown` and `Basic`.
            // On .NET 10.0.15 `CheckHostName` never answers `Basic`, so the
            // accept set is `Dns`, `IPv4` and `IPv6` (host_name.rs).
            let units: Vec<u16> = self.host.encode_utf16().collect();
            if check_host_name(&units).is_none() {
                self.flags = 0;
                return Ok(());
            }

            self.flags |= FLAG_HAS_HOST;
        }

        if name_start < 0 || input.len() == 0 {
            return Ok(());
        }

        input
            .sub_utf8_self(name_start)
            .ok_or(RegionUriFault(FAULT_CUT))?;
        input.self_trim_start_byte(b' ');
        input.self_trim_start_byte(b'+');

        let mut first_coord = input.index_of_byte(b'/');
        if first_coord == 0 {
            self.flags = 0;
            return Ok(());
        }
        if first_coord < 0 {
            first_coord = input.index_of_byte(b'(');
        }

        let mut name = if first_coord > 0 {
            input
                .sub_utf8_from(0, first_coord)
                .ok_or(RegionUriFault(FAULT_CUT))?
        } else {
            input.clone()
        };
        // 284–290: the region name takes the same unescape, then the `+` for a
        // space, into a fresh slice.
        if name.index_of_any(ESCAPE_PREF) >= 0 {
            let text = name.to_text().ok_or(RegionUriFault(FAULT_GET_STRING))?;
            name = Slice::from_vec(unescape_data_string(&text).replace('+', " ").into_bytes());
        }

        name.self_trim_end_byte(b' ');
        if name.len() <= 0 {
            return Ok(());
        }

        // `> 0`, not `>= 0`: a forbidden character in the first position is
        // allowed, so ".name" and ",name" are region names.
        if name.index_of_any(FORBID_ON_NAME) > 0 {
            self.flags = 0;
            return Ok(());
        }

        self.region_name = name.to_text().ok_or(RegionUriFault(FAULT_GET_STRING))?;
        self.flags |= FLAG_HAS_REGION_NAME;

        if first_coord > 0 {
            let separator = input
                .byte(first_coord)
                .ok_or(RegionUriFault(FAULT_INDEXER))?;
            if separator == b'/' {
                self.slash_coordinates(&mut input, first_coord)?;
            } else {
                self.parenthesis_coordinates(&mut input, first_coord)?;
            }
        }
        Ok(())
    }

    /// The `/x/y/z` form (307–382). Each part is an unchecked `int` accumulator,
    /// and a run of no digits is the pin's `Flags = URIFlags.None; return;`.
    fn slash_coordinates(
        &mut self,
        input: &mut Slice,
        first_coord: isize,
    ) -> Result<(), RegionUriFault> {
        let mut part = input
            .sub_utf8(first_coord.wrapping_add(1))
            .ok_or(RegionUriFault(FAULT_CUT))?;

        let Some((x, taken, _)) = decimal_part(&part, false) else {
            self.flags = 0;
            return Ok(());
        };
        self.x = x;
        part.sub_utf8_self(taken).ok_or(RegionUriFault(FAULT_CUT))?;

        if slash_after(&mut part).is_none() {
            return Ok(());
        }
        let Some((y, taken, _)) = decimal_part(&part, false) else {
            self.flags = 0;
            return Ok(());
        };
        self.y = y;
        part.sub_utf8_self(taken).ok_or(RegionUriFault(FAULT_CUT))?;

        if slash_after(&mut part).is_none() {
            return Ok(());
        }

        // Z alone takes a sign (359–364), and the sign counts toward `indx2`,
        // so a bare `-` is not the refusal.
        let Some((z, _, sign)) = decimal_part(&part, true) else {
            self.flags = 0;
            return Ok(());
        };
        self.z = sign.wrapping_mul(z);
        Ok(())
    }

    /// The `(x,y,z)` form (383–471). A `)` at the very start returns without
    /// touching the coordinates, and each part is trimmed of spaces and `+`
    /// before its digits.
    fn parenthesis_coordinates(
        &mut self,
        input: &mut Slice,
        first_coord: isize,
    ) -> Result<(), RegionUriFault> {
        let mut part = input
            .sub_utf8(first_coord.wrapping_add(1))
            .ok_or(RegionUriFault(FAULT_CUT))?;

        let close = part.index_of_byte(b')');
        if close == 0 {
            return Ok(());
        }
        if close > 0 {
            part.sub_utf8_self_to(0, close)
                .ok_or(RegionUriFault(FAULT_CUT))?;
        }

        part.self_trim_start_byte(b' ');
        part.self_trim_start_byte(b'+');

        let Some((x, taken, _)) = decimal_part(&part, false) else {
            self.flags = 0;
            return Ok(());
        };
        self.x = x;
        part.sub_utf8_self(taken).ok_or(RegionUriFault(FAULT_CUT))?;

        if comma_after(&mut part).is_none() {
            return Ok(());
        }

        part.self_trim_start_byte(b' ');
        part.self_trim_start_byte(b'+');

        let Some((y, taken, _)) = decimal_part(&part, false) else {
            self.flags = 0;
            return Ok(());
        };
        self.y = y;
        part.sub_utf8_self(taken).ok_or(RegionUriFault(FAULT_CUT))?;

        if comma_after(&mut part).is_none() {
            return Ok(());
        }

        part.self_trim_start_byte(b' ');
        part.self_trim_start_byte(b'+');

        // The same sign, at 448–452.
        let Some((z, _, sign)) = decimal_part(&part, true) else {
            self.flags = 0;
            return Ok(());
        };
        self.z = sign.wrapping_mul(z);
        Ok(())
    }

    /// `IsValid` (491–494).
    pub fn is_valid(&self) -> bool {
        self.flags & (FLAG_HAS_HOST | FLAG_HAS_REGION_NAME) != 0
    }

    /// `HasHost` (496–499).
    pub fn has_host(&self) -> bool {
        self.flags & FLAG_HAS_HOST != 0
    }

    /// `HasRegionName` (501–504).
    pub fn has_region_name(&self) -> bool {
        self.flags & FLAG_HAS_REGION_NAME != 0
    }

    /// `HostUrl` (506–509): the empty string without a host.
    pub fn host_url(&self) -> String {
        if self.has_host() {
            format!("{}{}:{}", self.schema, self.host, self.port)
        } else {
            String::new()
        }
    }

    /// `RegionHostPortSpaceName` (527–536): the host, the port, a slash and a
    /// space — "space needed for compatibility" — then the region name. This is
    /// the text the map search matches stored names against.
    pub fn region_host_port_space_name(&self) -> String {
        let mut text = if self.has_host() {
            format!("{}:{}/ ", self.host, self.port)
        } else {
            String::new()
        };
        if self.has_region_name() {
            text.push_str(&self.region_name);
        }
        text
    }

    /// `IsLocalGrid`'s getter (539–541).
    pub fn is_local_grid(&self) -> bool {
        self.flags & FLAG_IS_LOCAL_GRID != 0
    }

    /// `IsLocalGrid`'s setter (542–550): setting true clears the host and the
    /// `HasHost` flag. Setting false does nothing.
    pub fn set_is_local_grid(&mut self, value: bool) {
        if value {
            self.host.clear();
            self.flags &= !FLAG_HAS_HOST;
            self.flags |= FLAG_IS_LOCAL_GRID;
        }
    }

    /// `ResolveDNS()` (476–489): with a host, look it up and store the address;
    /// the answer is the pin's `bool`, which every caller in `GridService.cs`
    /// (543, 601, 642) tests before it goes on. `false` when there is no host,
    /// when the host is not a valid address text and the lookup fails, or when
    /// the lookup is refused.
    ///
    /// The pin's own five-minute `dnscache` (`Util.cs` 1779) is not ported: it
    /// caches for the process and a cached address outlives the config that
    /// named it. Every call goes to the resolver, which is where the deadline
    /// is charged.
    pub async fn resolve_dns(&mut self, resolver: &dyn DnsResolver) -> bool {
        if self.flags & FLAG_HAS_HOST == 0 {
            return false;
        }
        match resolver.lookup(&self.host).await {
            Ok(Some(address)) => {
                self.ip = Some(address);
                self.flags |= FLAG_HAS_RESOLVED_HOST;
                true
            }
            // `Ok(None)` is the pin's `return null` from `GetHostFromDNS`: an
            // empty name, an address that is `Any`, or a host nothing resolves.
            Ok(None) => false,
            Err(()) => false,
        }
    }
}

/// The lookup [`RegionUri::resolve_dns`] goes through, so a test can answer it
/// without a resolver on the host. [`SystemDns`] is the production one.
pub trait DnsResolver: Send + Sync {
    /// `Util.GetHostFromDNS` (`Util.cs` 1774–1818): the address, or `None`
    /// where the pin returns null. `Err(())` is the pin's `catch` at 1796–1799
    /// and the deadline behind it, both of which the callers read as `false`.
    ///
    /// An implementation owns that deadline: it bounds the lookup at
    /// [`DNS_TIMEOUT`] itself and reports the expiry under
    /// `hypergrid.dns-seconds`, and a caller that wrapped it in a timeout of its
    /// own would enforce the same bound twice from the same instant and publish
    /// neither — the outer one is registered first and wins, so the readout
    /// inside is the one dropped. [`SystemDns`] does, through
    /// [`within_dns_deadline`], which is the only place the bound is enforced and
    /// the only place the id is reported; the region's URL host gate
    /// (`ferroan-region`'s `settle_url_host`) reads its `Err(())` and adds no
    /// bound of its own.
    fn lookup<'a>(&'a self, host: &'a str) -> DnsFuture<'a, Option<IpAddr>>;
}

/// The future [`DnsResolver::lookup`] answers with.
pub type DnsFuture<'a, T> = Pin<Box<dyn Future<Output = Result<T, ()>> + Send + 'a>>;

/// The deadline `RegionURI.ResolveDNS` runs under.
///
/// A departure, and reported under `hypergrid.dns-seconds` (docs/LIMITS.md).
/// The pin gives `Dns.GetHostEntry` no deadline of its own (`Util.cs` 1794), so
/// a resolver that never answers holds the grid-service request open for as
/// long as the OS resolver takes; Ferroan bounds it at the same ten seconds the
/// gatekeeper call is bounded at, so a hung lookup cannot outlast a link.
pub const DNS_TIMEOUT: Duration = Duration::from_secs(10);

/// [`DnsResolver`] over the system resolver.
#[derive(Clone, Copy, Debug, Default)]
pub struct SystemDns;

/// The bound [`SystemDns::lookup`] runs a lookup under, and the one place
/// `hypergrid.dns-seconds` is reported.
///
/// The deadline and its readout live together because the readout belongs to
/// whoever enforces the bound. A caller that wrapped a lookup in a timeout of
/// its own enforced the same bound twice from the same instant and published
/// neither: the outer one is registered first and wins, so the expiry it sees is
/// the inner one's, and the counter behind the inner one is the one dropped. That
/// is what happened at the region's URL host gate until Q844a's review found it —
/// with a resolver that never answered the module went silently disabled and the
/// limit counters stayed unchanged (`docs/limits/hypergrid.dns-seconds.md`).
///
/// `Err(())` is the pin's own answer, the `catch` at `Util.cs` 1796–1799, which
/// takes a deadline and a socket exception alike.
async fn within_dns_deadline<F>(lookup: F) -> Result<F::Output, ()>
where
    F: Future,
{
    let started = Instant::now();
    match tokio::time::timeout(DNS_TIMEOUT, lookup).await {
        Ok(looked) => Ok(looked),
        // The pin gives `Dns.GetHostEntry` no deadline of its own (`Util.cs`
        // 1794), so this is the one refusal on this path with no counterpart at
        // the pin, and the readout's observed value is the elapsed milliseconds.
        Err(_) => {
            ferroan_diag::refuse(
                HYPERGRID_DNS_SECONDS,
                Kind::Hard,
                u64::try_from(DNS_TIMEOUT.as_millis()).unwrap_or(u64::MAX),
                u64::try_from(started.elapsed().as_millis()).unwrap_or(u64::MAX),
                "grid",
            );
            Err(())
        }
    }
}

impl DnsResolver for SystemDns {
    fn lookup<'a>(&'a self, host: &'a str) -> DnsFuture<'a, Option<IpAddr>> {
        Box::pin(async move {
            // 1776–1789: the text is answered before any resolver is asked.
            if let Some(answer) = literal_host(host) {
                return Ok(answer);
            }
            let looked = match within_dns_deadline(tokio::net::lookup_host((host, 0))).await {
                Ok(looked) => looked.map_err(|_| ())?,
                Err(()) => return Err(()),
            };
            // `foreach (IPAddress Adr in IPH.AddressList) { ia ??= Adr; if
            // (Adr.AddressFamily == InterNetwork) { ia = Adr; break; } }`
            // (1804–1812): the first IPv4 wins, and the first address of any
            // family stands in when no IPv4 is there.
            let mut first: Option<IpAddr> = None;
            for found in looked {
                let address = found.ip();
                if first.is_none() {
                    first = Some(address);
                }
                if address.is_ipv4() {
                    return Ok(Some(address));
                }
            }
            Ok(first)
        })
    }
}

/// `Util.GetHostFromDNS` (1774–1789) before it reaches the resolver: a null or
/// whitespace name is null, and an address text that is already a literal is
/// answered from the text without a lookup — except `IPAddress.Any` and
/// `IPAddress.IPv6Any`, which 1785–1786 refuse.
///
/// `Some(None)` is "answered from the text, and the answer is null"; this is
/// the half of the function that touches no I/O, so the tests can hold it to
/// the pin without a resolver on the host.
pub fn literal_host(host: &str) -> Option<Option<IpAddr>> {
    if host.trim().is_empty() {
        return Some(None);
    }
    let Ok(address) = host.trim().parse::<IpAddr>() else {
        return None;
    };
    if address.is_unspecified() {
        return Some(None);
    }
    Some(Some(address))
}

/// `Util.buildHGRegionURI(string inputName, out string serverURI, out string
/// regionName)` (`Util.cs` 528–641): the four descriptor forms the map search
/// and the `link-region` console command accept, split into an address and a
/// region name, then canonicalised through .NET's `Uri`.
///
/// `None` is the pin's `return false`, and the sanity check at 621–630 is the
/// only part that reaches it: `String.Split` never answers an empty array, so
/// the two `Length == 0` guards at 549 and 601 cannot fire. An address no `Uri`
/// accepts is one refusal, and an address whose scheme .NET has no default port
/// for is the other — there `uri.Port` at 634 throws `InvalidOperationException`
/// into the same empty `catch`, and `port_or_known_default` answers `None` for
/// it. `"httpfoo://grid.example.org"` reaches the second: it starts with
/// `"http"`, so 534 sends it to the `Split()` branch and the parse accepts it.
///
/// Two differences from the pin, both recorded rather than papered over. The
/// cuts at 553–559, 570–578 and 585–586 are C# string indices, which count
/// UTF-16 code units, and this reads bytes, so a descriptor carrying a
/// character outside ASCII cuts at a different place than the pin does; every
/// recorded case is ASCII. And `Url::parse`'s `as_str` stands in for
/// `Uri.AbsoluteUri`: both lower-case the scheme and the host and escape what
/// must be escaped, and they disagree only on an input .NET's `Uri` accepts and
/// the `url` crate does not, which 621–630 refuses either way.
pub fn build_hg_region_uri(input: &str) -> Option<(String, String)> {
    let text = input.trim();
    let mut region_name = String::new();

    // 534–618, behind 534's own test. The pin writes `serverURI` in every arm
    // of both, so the `string.Empty` at 530 never reaches the sanity check.
    let server_uri = if text.starts_with("http") || text.starts_with("https") {
        // 592–618: `inputName.Split()`, which drops the empty entries, then the
        // last slash in the address decides where the name starts.
        let parts: Vec<&str> = text.split_whitespace().collect();
        let head = *parts.first()?;
        match head.rfind('/').filter(|at| *at > 10) {
            Some(at) => {
                if at + 2 < text.len() {
                    region_name = text[at + 1..].to_owned();
                }
                text[..at + 1].to_owned()
            }
            None => {
                // 611–614: the address is still `parts[0]` here, which is what
                // the pin cuts `inputName` at.
                if parts.len() >= 2 {
                    region_name = text[head.len()..].to_owned();
                }
                head.to_owned()
            }
        }
    } else {
        // 536–591: `grid.example.com:8002:region name`, `…:8002`, `…` and the
        // slash forms of the first two.
        let parts: Vec<&str> = text.split(':').collect();
        if parts.len() == 1 {
            match text.find('/') {
                None => format!("http://{text}/"),
                Some(at) => {
                    if at + 2 < text.len() {
                        region_name = text[at + 1..].to_owned();
                    }
                    format!("http://{}", &text[..at + 1])
                }
            }
        } else {
            let host = parts[0];
            let mut port: i32 = DEFAULT_PORT;
            if parts.len() >= 2 {
                match parts[1].find('/') {
                    // "If it's a number then assume it's a port. Otherwise,
                    // it's a region name." (565–572)
                    None => match parse_port(parts[1]) {
                        Some(found) => port = found,
                        None => {
                            port = DEFAULT_PORT;
                            region_name = parts[1].to_owned();
                        }
                    },
                    Some(at) => {
                        if at + 2 < parts[1].len() {
                            region_name = parts[1][at + 1..].to_owned();
                        }
                        port = parse_port(&parts[1][..at]).unwrap_or(DEFAULT_PORT);
                    }
                }
            }
            // "always take the last one" (583–587).
            if parts.len() >= 3 {
                region_name = parts[2].to_owned();
            }
            format!("http://{host}:{port}/")
        }
    };

    // 621–630: the sanity check, then the name's trim.
    let parsed = url::Url::parse(&server_uri).ok()?;
    if !region_name.is_empty() {
        region_name = region_name
            .trim_matches(|c| matches!(c, '"' | ' '))
            .to_owned();
    }
    // 632–639: `uri.AbsoluteUri`, and the port the address ends up carrying.
    let absolute = parsed.as_str();
    let port = i32::from(parsed.port_or_known_default()?);
    if port == DEFAULT_PORT || port == 443 {
        Some((
            format!(
                "{}:{port}/",
                absolute.trim_matches(|c| matches!(c, '/' | ' '))
            ),
            region_name,
        ))
    } else {
        Some((absolute.to_owned(), region_name))
    }
}

/// `int.TryParse(parts[1], out port)` (568, 576): the pin's `int`, so a value
/// outside `u16` is still accepted here and the sanity check at 621–630 is what
/// refuses it, as a negative port is refused there too. The grammar is
/// [`crate::dotnet::parse_i32`]'s — the strip the pin's own integer parsers
/// answer and the friends fixture records: leading U+0009–U+000D and U+0020,
/// then trailing NULs, then whitespace again — not Rust's `trim`/`from_str`,
/// which trims the whole Unicode white-space set and refuses the trailing NUL,
/// answering a U+00A0-padded port a port and `8002<NUL>` a region name where
/// the pin answers the reverse.
fn parse_port(text: &str) -> Option<i32> {
    crate::dotnet::parse_i32(text)
}

/// `++indx; tmpSlice.SubUTF8Self(indx);` after an `IndexOf('/')` (329–333,
/// 352–356). `None` is "there is no slash", and the pin stops there.
fn slash_after(part: &mut Slice) -> Option<()> {
    let index = part.index_of_byte(b'/');
    if index < 0 {
        return None;
    }
    part.sub_utf8_self(index + 1)?;
    Some(())
}

/// The same for a `,` (414–418, 439–443).
fn comma_after(part: &mut Slice) -> Option<()> {
    let index = part.index_of_byte(b',');
    if index < 0 {
        return None;
    }
    part.sub_utf8_self(index + 1)?;
    Some(())
}

/// One coordinate part: the digits from the start of the window, as an
/// unchecked C# `int`, the count the walk stopped at, and the sign.
///
/// `signed` reads a leading `-` first and counts it, as the pin does for Z
/// alone (360–364 and 449–452) and for no other part. Counting it matters: a
/// bare `-` leaves `indx2` at 1 when the digit loop reads nothing, so the pin
/// stores `sig * 0` and does not refuse.
///
/// `None` is the pin's `indx2 == 0` refusal (322–326, 345–349, 374–378,
/// 407–411, 432–436, 463–467), which sets `Flags = URIFlags.None` and stops
/// the parse.
fn decimal_part(part: &Slice, signed: bool) -> Option<(i32, isize, i32)> {
    let mut value: i32 = 0;
    let mut count: isize = 0;
    let mut sign: i32 = 1;
    if signed && part.byte(0) == Some(b'-') {
        sign = -1;
        count = 1;
    }
    while count < part.len() {
        // `count < len` keeps the window inside the buffer, so the pin's raw
        // read cannot leave the array here.
        let Some(c) = part.byte(count) else { break };
        if !c.is_ascii_digit() {
            break;
        }
        value = value.wrapping_mul(10).wrapping_add(i32::from(c - b'0'));
        count += 1;
    }
    if count == 0 {
        return None;
    }
    Some((value, count, sign))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The unescape, on the cases the pin's runtime answers. Several entries
    /// are the escapes a recorded `uri` form of `fixtures/grid/service.json`
    /// carries: `Ferr%FFoan`, `caf%C3%A9%FF` and `%C3%A9%zz` answer exactly
    /// what those forms' recorded region names answer, and `("%25", "%")`,
    /// `("%2B", "+")` and `("Ferroan%2BEast", "Ferroan+East")` are the escapes
    /// of the reserved-character and escaped-plus forms — the last one stops
    /// before the caller's `+`-for-a-space `Replace` at 245–251 and 284–290,
    /// which is why that form's recorded region name is `Ferroan East`. The
    /// test and the replay answer the same question at two levels: the
    /// function here, the parse that calls it there.
    #[test]
    fn unescape_matches_the_runtime() {
        let cases = [
            ("%41", "A"),
            ("%zz", "%zz"),
            ("%", "%"),
            ("%2", "%2"),
            ("%C3%A9", "é"),
            ("%c3%a9", "é"),
            ("%FF", "%FF"),
            ("+", "+"),
            ("a+b", "a+b"),
            ("%25", "%"),
            ("%2B", "+"),
            ("Ferroan%2BEast", "Ferroan+East"),
            ("%%41", "%A"),
            ("%4", "%4"),
            ("%G1", "%G1"),
            ("caf%C3%A9", "café"),
            ("%E0%A4%A", "%E0%A4%A"),
            ("%aF%65", "%aFe"),
            ("Ferr%FFoan", "Ferr%FFoan"),
            ("caf%C3%A9%FF", "café%FF"),
            ("%C3%A9%zz", "é%zz"),
        ];
        for (input, want) in cases {
            assert_eq!(unescape_data_string(input), want, "{input:?}");
        }
    }

    #[test]
    fn whitespace_is_the_pins() {
        assert!(is_null_or_whitespace(""));
        assert!(is_null_or_whitespace("   "));
        assert!(is_null_or_whitespace("\t\n\r"));
        assert!(is_null_or_whitespace("\u{00A0}"));
        assert!(is_null_or_whitespace("\u{3000}"));
        assert!(!is_null_or_whitespace(" a "));
        assert!(!is_null_or_whitespace("a"));
        // Probed on .NET 10.0.15: the controls below answer false to the
        // runtime's whitespace set, so they are not whitespace here either,
        // alone or beside a letter, and U+0085 is. The probe, its answers
        // and its source are recorded in `docs/found/Q29d.md`.
        assert!(is_null_or_whitespace("\u{85}"));
        assert!(!is_null_or_whitespace("\u{1B}"));
        assert!(!is_null_or_whitespace("\u{1C}"));
        assert!(!is_null_or_whitespace("\u{1F}"));
        assert!(!is_null_or_whitespace("\u{7F}"));
        assert!(!is_null_or_whitespace("\u{200B}"));
        assert!(!is_null_or_whitespace("\0"));
        assert!(!is_null_or_whitespace("a\u{1C}"));
        assert!(!is_null_or_whitespace("\u{1C}a"));
    }

    /// The Z scan's sign read (360 and 449) runs off the end of the window on a
    /// trailing separator. `osUTF8Slice`'s indexer clamps instead of throwing
    /// (`OSUTF8Slice.cs` 127–149), so that read answers the byte before the
    /// window — here a digit of `Y`, and never `-` — the zero-length run takes
    /// the `indx2 == 0` refusal at 374 and 463, and the flags word the region
    /// name was recorded under is cleared while the fields keep their values.
    #[test]
    fn a_trailing_separator_clears_the_flags_and_keeps_the_fields() {
        for name in ["Ferroan/128/128/", "Ferroan(128,128,)"] {
            let uri = RegionUri::parse(name).expect("the pin throws nothing");
            assert_eq!(uri.flags, 0, "{name:?} flags");
            assert!(!uri.is_valid(), "{name:?} is valid");
            assert_eq!(uri.region_name, "Ferroan", "{name:?} region name");
            assert_eq!(
                (uri.x, uri.y, uri.z),
                (128, 128, 2),
                "{name:?} coordinates keep their values and the default Z"
            );
        }
    }

    /// `Util.buildHGRegionURI` (`Util.cs` 528–641), the four descriptor forms
    /// the map search and the `link-region` console command accept, and the
    /// canonicalisation at 632–639: `Uri.AbsoluteUri`, then `:80/` or `:443/`
    /// written back onto it when the port is a default one. Every case here is
    /// ASCII, because the cuts at 553–559, 570–578 and 585–586 are C# string
    /// indices, which count UTF-16 code units, and this reads bytes.
    #[test]
    fn the_descriptor_forms_split_into_an_address_and_a_name() {
        let cases = [
            // 549–559: one colon-separated part, with and without a slash.
            ("grid.example.org", "http://grid.example.org:80/", ""),
            ("grid.example.org/", "http://grid.example.org:80/", ""),
            (
                "grid.example.org/Ferroan",
                "http://grid.example.org:80/",
                "Ferroan",
            ),
            // 561–592: the port is a number, a region name, or absent.
            ("grid.example.org:8002", "http://grid.example.org:8002/", ""),
            (
                "grid.example.org:region name",
                "http://grid.example.org:80/",
                "region name",
            ),
            (
                "grid.example.org:8002/region name",
                "http://grid.example.org:8002/",
                "region name",
            ),
            // 587–589: "always take the last one".
            (
                "grid.example.org:8002:region name",
                "http://grid.example.org:8002/",
                "region name",
            ),
            // 601–618: the http forms, where the last slash past 10 decides and
            // a descriptor with no slash takes its name from the rest of the
            // text after the address.
            ("http://grid.example.org", "http://grid.example.org:80/", ""),
            (
                "http://grid.example.org region name",
                "http://grid.example.org:80/",
                "region name",
            ),
            (
                "http://grid.example.org/region name",
                "http://grid.example.org:80/",
                "region name",
            ),
            (
                "http://grid.example.org:8002/region name",
                "http://grid.example.org:8002/",
                "region name",
            ),
            // 637–638: https carries 443 the way 80 carries itself.
            (
                "https://grid.example.org/region name",
                "https://grid.example.org:443/",
                "region name",
            ),
        ];
        for (input, address, name) in cases {
            assert_eq!(
                build_hg_region_uri(input),
                Some((address.to_owned(), name.to_owned())),
                "{input:?}"
            );
        }
    }

    /// The port read's own grammar, spelled out beside the table above, which
    /// keeps every case ASCII for the UTF-16 index caveat and so cannot carry
    /// these: `int.TryParse` (568, 576) strips the runtime's integer edges —
    /// leading U+0009–U+000D and U+0020, then trailing NULs, then whitespace
    /// again — and nothing else, while Rust's `trim` strips the whole Unicode
    /// white-space set and `from_str` refuses the trailing NUL, answering
    /// `<U+00A0>8002` a port and `8002<NUL>` a region name where the pin
    /// answers the reverse. The friends fixture's `integer_cases` records the
    /// pin's own answers for these edges. No index cut runs on these paths:
    /// the whole part reaches the parser, the name trim matches the pin's
    /// `SplitDoubleQuoteSpaceArray` (`Util.cs` 173, `['"', ' ']`) and leaves
    /// U+00A0 standing, and the NUL is one byte in both readings.
    #[test]
    fn the_port_read_carries_the_pins_integer_grammar() {
        let cases = [
            // U+00A0 and U+3000 are white space to Rust's trim and not to the
            // pin's parsers, so the part is a region name and the port stands
            // at the default.
            (
                "grid.example.org:\u{a0}8002",
                "http://grid.example.org:80/",
                "\u{a0}8002",
            ),
            (
                "grid.example.org:\u{3000}8002",
                "http://grid.example.org:80/",
                "\u{3000}8002",
            ),
            // A trailing NUL is the pin's accepted edge: the port stands and no
            // region name is recorded.
            (
                "grid.example.org:8002\u{0}",
                "http://grid.example.org:8002/",
                "",
            ),
        ];
        for (input, address, name) in cases {
            assert_eq!(
                build_hg_region_uri(input),
                Some((address.to_owned(), name.to_owned())),
                "{input:?}"
            );
        }
    }

    /// 621–630 is the only part that reaches the pin's `return false`, and it
    /// does so two ways: an address no `Uri` accepts, and an address whose
    /// scheme .NET has no default port for — there `uri.Port` at 634 throws
    /// `InvalidOperationException` into the same empty `catch`.
    /// `"httpfoo://grid.example.org"` reaches the second: it starts with
    /// `"http"`, so 534 sends it to the `Split()` branch and the parse accepts
    /// it. An empty descriptor reaches the first, as `http:///`.
    #[test]
    fn the_sanity_check_refuses_an_unparseable_and_a_portless_address() {
        for input in ["", "   ", "httpfoo://grid.example.org"] {
            assert_eq!(build_hg_region_uri(input), None, "{input:?}");
        }
    }

    /// `Util.GetHostFromDNS` (`Util.cs` 1774–1789) before it reaches the
    /// resolver: the half that touches no I/O. `Some(None)` is the pin's
    /// `return null` — an empty name, or an address `IPAddress.Any` and
    /// `IPAddress.IPv6Any` refuse at 1785–1786 — and `None` is "not a literal,
    /// go and look it up".
    #[test]
    fn the_literal_address_is_answered_from_the_text() {
        assert_eq!(literal_host(""), Some(None));
        assert_eq!(literal_host("   "), Some(None));
        assert_eq!(literal_host("0.0.0.0"), Some(None));
        assert_eq!(literal_host("::"), Some(None));
        assert_eq!(
            literal_host("127.0.0.1"),
            Some(Some("127.0.0.1".parse().expect("a literal")))
        );
        assert_eq!(
            literal_host("::1"),
            Some(Some("::1".parse().expect("a literal")))
        );
        assert_eq!(literal_host("grid.example.org"), None);
        assert_eq!(literal_host(" localhost "), None);
    }

    /// One refusal counter's value from a metrics snapshot, the shape
    /// `ferroan-region`'s bound tests read it in.
    fn refuse_count(snapshot: &str, limit: &str) -> u64 {
        let prefix = format!("ferroan_limit_hits_total{{limit=\"{limit}\",action=\"refuse\"}} ");
        snapshot
            .lines()
            .find_map(|line| line.strip_prefix(&prefix)?.parse().ok())
            .unwrap_or(0)
    }

    /// Q844a: the deadline the region's URL host gate depends on is reported, and
    /// reported once.
    ///
    /// `settle_url_host` wrapped this lookup in a timeout of its own, and the two
    /// ran from the same instant: the outer was registered first, so it won, and
    /// its expiry was folded into an ordinary `Ok(None)`. A name the operating
    /// system's resolver never answered then disabled the URL module and left
    /// every limit counter unchanged — the readout's whole reason for existing,
    /// lost to the bound beside it. The deadline now has one owner,
    /// [`within_dns_deadline`], and this is its expiry: exactly one
    /// `hypergrid.dns-seconds` refusal, and the `Err(())` the pin's `catch`
    /// answers (`Util.cs` 1796–1799), which is what every caller reads as a host
    /// that did not resolve.
    ///
    /// The lookup here is a future that never answers rather than `SystemDns`
    /// itself: the expiry can only be witnessed where the bound is enforced, and
    /// no host name makes the operating system's resolver hang on demand. Paused
    /// time makes the ten seconds the deadline's own and not a wait this suite
    /// pays, and nothing else is runnable, so the clock advances to it.
    /// `SystemDns::lookup` reaches the same bound through the same call, and
    /// `ferroan-region`'s `the_url_gate_leaves_its_deadline_to_the_resolver`
    /// witnesses the caller side — that the gate adds no second one.
    #[tokio::test(start_paused = true)]
    async fn the_dns_deadline_reports_one_hit_when_it_expires() {
        let before = refuse_count(&ferroan_diag::metrics(), HYPERGRID_DNS_SECONDS);
        let looked = within_dns_deadline(std::future::pending::<()>()).await;
        let after = refuse_count(&ferroan_diag::metrics(), HYPERGRID_DNS_SECONDS);
        assert!(
            looked.is_err(),
            "the pin's `catch` answers the expiry as well as the socket exception, \
             got {looked:?}"
        );
        assert_eq!(
            after.saturating_sub(before),
            1,
            "one refusal per expiry, not none and not two: a caller that wrapped \
             this bound in a deadline of its own publishes neither"
        );
    }
}
