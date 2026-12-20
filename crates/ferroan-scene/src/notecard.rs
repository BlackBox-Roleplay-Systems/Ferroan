// Copyright (c) 2015, InWorldz Halcyon Developers
// Copyright (c) Contributors, http://opensimulator.org/
//
// Ported from LSL_Api.cs
// Massively adapted by InWorldz, LLC in March 2011
//
// Copyright (c) 2015, InWorldz Halcyon Developers
// All rights reserved.
//
// Redistribution and use in source and binary forms, with or without
// modification, are permitted provided that the following conditions are met:
//
//   * Redistributions of source code must retain the above copyright notice, this
//     list of conditions and the following disclaimer.
//
//   * Redistributions in binary form must reproduce the above copyright notice,
//     this list of conditions and the following disclaimer in the documentation
//     and/or other materials provided with the distribution.
//
//   * Neither the name of halcyon nor the names of its
//     contributors may be used to endorse or promote products derived from
//     this software without specific prior written permission.
//
// THIS SOFTWARE IS PROVIDED BY THE COPYRIGHT HOLDERS AND CONTRIBUTORS "AS IS"
// AND ANY EXPRESS OR IMPLIED WARRANTIES, INCLUDING, BUT NOT LIMITED TO, THE
// IMPLIED WARRANTIES OF MERCHANTABILITY AND FITNESS FOR A PARTICULAR PURPOSE ARE
// DISCLAIMED. IN NO EVENT SHALL THE COPYRIGHT HOLDER OR CONTRIBUTORS BE LIABLE
// FOR ANY DIRECT, INDIRECT, INCIDENTAL, SPECIAL, EXEMPLARY, OR CONSEQUENTIAL
// DAMAGES (INCLUDING, BUT NOT LIMITED TO, PROCUREMENT OF SUBSTITUTE GOODS OR
// SERVICES; LOSS OF USE, DATA, OR PROFITS; OR BUSINESS INTERRUPTION) HOWEVER
// CAUSED AND ON ANY THEORY OF LIABILITY, WHETHER IN CONTRACT, STRICT LIABILITY,
// OR TORT (INCLUDING NEGLIGENCE OR OTHERWISE) ARISING IN ANY WAY OUT OF THE USE
// OF THIS SOFTWARE, EVEN IF ADVISED OF THE POSSIBILITY OF SUCH DAMAGE.
//
// Cite LSLSystemAPI.cs 1–7 and 9–37 and PhloxNotecardCache.cs 1–7 and 9–37.
// The full Halcyon terms are also in licenses/Halcyon.txt.
//
// Ported to Rust for Ferroan from
//   Source/Phlox.ScriptEngine/LSLSystemAPI.cs
//   Source/Phlox.ScriptEngine/PhloxNotecardCache.cs
//   Source/Phlox.ScriptEngine/PhloxEngine.cs
//   OpenSim-NGC/OpenSim-Tranquillity @ 7dbaf74dd6d4c520d31875b7e37a31fade29323a
// Ferroan changes: Copyright (c) 2026 Ferroan contributors,
// SPDX-License-Identifier: MIT

//! The notecard reads of P4.F3.11 (Q375): the parsed card, the answers the
//! six calls give, the region's parsed-card cache, the four `[InWorldz.Phlox]`
//! knobs and the pause tables, all ported from the pin so the frame-side
//! scene handlers stay thin.
//!
//! The parse is Halcyon's: `HasEmbeddedItems` and `StripNotecardHeader`
//! (`LSLSystemAPI.cs` 19558-19596 at Pin10) read the asset's bytes the way
//! libomv's `AssetNotecard.Encode` and OSSL's SaveNotecard write them, and
//! `PhloxNotecardCache.Card` (the whole file at Pin10) splits the text the
//! way YEngine's reader does — a `'\n'` ends the line before it and does not
//! start another, so a text ending in `'\n'` has no empty line after it and
//! an empty text has no lines. A line answers without its trailing `'\r'`s,
//! and a line index past either end is `None` (the EOF marker the callers
//! turn into `"\n\n\n"`).
//!
//! The answers are the pin's: `NotecardLineAnswer` (498-507) cuts a line to
//! the configured byte cap and answers `"\n\n\n"` past the end and `""` for a
//! negative index; `NotecardSegmentAnswer` (509-525) takes a
//! `[startOffset, startOffset+maxLength)` slice of one line, in UTF-16 code
//! units as C# strings count them, with `""` for a negative line or a
//! maxLength of zero or less and `"\n\n\n"` past the end. `CutToUtf8Bytes`
//! (487-496) and `CapUtf8Bytes` (1573-1582) are one algorithm: the text
//! whole when its UTF-8 fits, else cut at the cap with a split multibyte
//! character dropped whole.
//!
//! The pauses are the pin's tables under `[InWorldz.Phlox] NotecardThrottle`
//! (default on, `PhloxEngine.cs` 308): the SL preset's 100 ms for every
//! count and line answer, Halcyon's (`NotecardPause = halcyon`,
//! `PhloxEngine.cs` 319-323) 25/50 ms for a count and 25 ms for an uncached
//! line, and the cached-line rule `NotecardLineCachedSleep` (389-393) — 1 ms
//! on every 16th line read from offset 0, none otherwise. The miss paths
//! carry their own: `ScriptShoutError`'s 15 ms under `ChatThrottle`, and the
//! count miss's 100 ms that replaces it (`NotecardSleep`, 341-344, writes
//! `ScriptSleep`, which replaces the wake). A fetch that finds no notecard
//! shouts without a pause, as the pin's thread-pool path does (its
//! `AnswerNotecardRead` doc, 395-404: a `ScriptSleep` from the pool would set
//! the run state off the script's own thread).
//!
//! The cache is Halcyon's `PhloxNotecardCache` with Ferroan's bounds: one
//! per region, the first text stored for an asset id stays, every read
//! refreshes the entry, and a miss sweeps the entries not read for 60 s
//! (`NOTECARD_CACHE_TIMEOUT_MS`). The pin's cache is unbounded in entries and
//! bytes; this one holds at most [`NOTECARD_CACHE_ENTRIES`] cards and
//! [`NOTECARD_CACHE_BYTES`] bytes of text, and a card over either is answered
//! but not cached, reported under `region.notecard-cache-entries` /
//! `region.notecard-cache-bytes` (docs/found/Q375.md records the divergence).
//!
//! The asset lookups are the pin's: `NotecardAssetIn` (5777-5785) takes the
//! first notecard item of that name in the prim's inventory, else the name
//! read as an asset key; `LinkNotecardAssets` (6387-6399) walks the link's
//! prims in order for the first named notecard, else the name as a key. The
//! key parse itself is the caller's: the frame hands these functions the
//! OpenMetaverse `UUID.TryParse` port's answer ([`crate::omv_uuid`], nil on
//! a name that is not a key), as the pin's `UUID.TryParse(name, out asset)`
//! does.
//!
//! The section after the reads and their tests is the notecard write of
//! Q537 (P4.G19.3): the text and the item `osMakeNotecard` stores, as pure
//! pieces the frame's handler composes. That section is Ferroan's own code
//! under the MIT line the header carries; the Halcyon port notice above it
//! covers the read side above that section.

use std::collections::HashMap;
use std::fmt;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

use ferroan_config::Config;
use ferroan_diag::{Kind, drop_bound};
use ferroan_scripting::ListValue;
use tokio::sync::mpsc::{Receiver, error::TryRecvError};
use uuid::Uuid;

use crate::objects::InventoryItem;

/// The asset type number of a notecard (`AssetType.Notecard`, the pin's
/// `kvp.Value.Type == (int)AssetType.Notecard` at 5782 and 6393; the same 7
/// the inventory paths carry).
pub const ASSET_TYPE_NOTECARD: i32 = 7;

/// The asset type number of a script's own inventory item
/// (`AssetType.LSLText`, the pin's `item.Type == (int)AssetType.LSLText ||
/// item.Type == 10` at `PhloxEngine.cs` 2146 — the two tests are the same
/// number and the fan-out walks them as one). `TaskInventoryItem.Type` is
/// the stored row's `asset_type`, as the XML reader (`xml_read.rs`'s `Type`
/// element) and Q476's grant read carry it.
pub const ASSET_TYPE_LSL_TEXT: i32 = 10;

/// Halcyon's `NOTECARD_CACHE_TIMEOUT_MS`: an entry is dropped when its last
/// read is more than this many milliseconds before the sweep's clock
/// (`PhloxNotecardCache.cs`).
pub const NOTECARD_CACHE_TIMEOUT_MS: u64 = 60_000;

/// Ferroan's entry bound on the region's notecard cache. The pin's cache is
/// unbounded; a region past this many distinct cards answers from fetches
/// instead of memory, reported under `region.notecard-cache-entries`.
pub const NOTECARD_CACHE_ENTRIES: usize = 64;

/// Ferroan's byte bound on the region's notecard cache: the stored cards'
/// text bytes plus [`LINE_OVERHEAD_BYTES`] for every line's storage. The
/// pin's cache is unbounded; a card over the bound is answered but not
/// cached, reported under `region.notecard-cache-bytes`.
pub const NOTECARD_CACHE_BYTES: usize = 8 * 1024 * 1024;

/// The bytes charged per cached line on top of its text: a `String`'s header
/// and slack, the pin paying the same per line without a bound. An estimate
/// for the byte budget, not an accounting of the allocator.
const LINE_OVERHEAD_BYTES: usize = 32;

/// SL's notecard line limit (`NOTECARD_LINE_BYTES_DEFAULT`, 459): the most
/// bytes a line read returns when no config names one.
pub const NOTECARD_LINE_BYTES_DEFAULT: i32 = 1024;

/// The ceiling on `NotecardLineReadCharsMax` (`NOTECARD_LINE_BYTES_MAX`,
/// 462): YEngine's cap for the same key, the largest the pin's read takes.
pub const NOTECARD_LINE_BYTES_MAX: i32 = 65_535;

/// `MaxChatBytes` (1563): SL's 1024 bytes of UTF-8 for a chat line, which
/// the DEBUG_CHANNEL error shout is cut to (`ShoutError`, 658-663).
pub const MAX_CHAT_BYTES: usize = 1024;

/// The pin's five pause numbers (`LSLSystemAPI.cs` 347-353): the count miss's
/// 100, Halcyon's fetched and cached counts (50, 25), Halcyon's fetched line
/// and cached-line tick (25, 1), and the 16 lines one cached tick covers.
const NOTECARD_COUNT_ERROR_DELAY_MS: u32 = 100;
const NOTECARD_COUNT_LONG_DELAY_MS: u32 = 50;
const NOTECARD_COUNT_FAST_DELAY_MS: u32 = 25;
const NOTECARD_LINE_LONG_DELAY_MS: u32 = 25;
const NOTECARD_LINE_FAST_DELAY_MS: u32 = 1;
const NOTECARD_LINES_PER_DELAY: i32 = 16;

/// `NOTECARD_SL_DELAY` (355-359): SL's 0.1 s, the shipped `NotecardPause = sl`
/// pause for every count and line answer, cached or fetched.
const NOTECARD_SL_DELAY_MS: u32 = 100;

/// `ChatSleep`'s 15 ms (258-261) under `ChatThrottle`, the pause a shout
/// error carries.
const CHAT_SLEEP_MS: u32 = 15;

/// The EOF answer past the end of a card (`NotecardLineAnswer`, 506).
pub const NOTECARD_EOF: &str = "\n\n\n";

/// The marker before the text's byte count (`NotecardTextLengthMarker`,
/// 19548).
const NOTECARD_TEXT_LENGTH_MARKER: &[u8] = b"\nText length ";

/// The marker that opens an asset's embedded-items block
/// (`NotecardEmbeddedItemsMarker`, 19550).
const NOTECARD_EMBEDDED_ITEMS_MARKER: &[u8] =
    b"Linden text version 2\n{\nLLEmbeddedItems version 1\n{\ncount ";

/// Does the notecard asset carry embedded inventory items? SL
/// llGetNotecardLine: a notecard with items embedded in it makes the call
/// answer EOF, and the card holds no lines (`HasEmbeddedItems`, 19558-19567:
/// the marker, then up to five digits whose value must not be zero, the
/// count guard stopping at 100000).
#[must_use]
pub fn has_embedded_items(data: &[u8]) -> bool {
    if data.len() <= NOTECARD_EMBEDDED_ITEMS_MARKER.len() {
        return false;
    }
    if !data.starts_with(NOTECARD_EMBEDDED_ITEMS_MARKER) {
        return false;
    }
    let mut i = NOTECARD_EMBEDDED_ITEMS_MARKER.len();
    let mut count: i64 = 0;
    while i < data.len() && data[i].is_ascii_digit() && count < 100_000 {
        count = count * 10 + i64::from(data[i] - b'0');
        i += 1;
    }
    count != 0
}

/// The text of a notecard asset, without the header before it and the `}`
/// after it (`StripNotecardHeader`, 19575-19596). "Text length N" counts
/// bytes of UTF-8: the header is found and the text cut in the asset's bytes,
/// and only then decoded. A text that is not the "Linden text" form is the
/// whole asset decoded; a declared length that does not fit, or is missing or
/// unparseable, falls back to decoding the rest and stripping the trailing
/// `}\n`, `\n}` or `}`.
#[must_use]
pub fn strip_notecard_header(data: &[u8]) -> String {
    if data.is_empty() {
        return String::new();
    }
    let raw = String::from_utf8_lossy(data);
    if !raw.starts_with("Linden text") {
        return raw.into_owned();
    }
    let Some(marker) = data
        .windows(NOTECARD_TEXT_LENGTH_MARKER.len())
        .position(|window| window == NOTECARD_TEXT_LENGTH_MARKER)
    else {
        return raw.into_owned();
    };
    let len_start = marker + NOTECARD_TEXT_LENGTH_MARKER.len();
    let Some(relative) = data[len_start..].iter().position(|&byte| byte == b'\n') else {
        return String::new();
    };
    let len_end = len_start + relative;
    let body_start = len_end + 1;
    // The pin decodes the length with `Encoding.ASCII` and trims it; the
    // ASCII decode's replacement of a high byte and a lossy decode's U+FFFD
    // both fail the integer parse below, so the two readings answer alike.
    let len_text = String::from_utf8_lossy(&data[len_start..len_end]);
    if let Ok(declared) = len_text.trim().parse::<i32>()
        && declared >= 0
        && usize::try_from(declared).is_ok_and(|n| n <= data.len() - body_start)
    {
        let end = body_start + declared.max(0) as usize;
        return String::from_utf8_lossy(&data[body_start..end]).into_owned();
    }
    let mut body = String::from_utf8_lossy(&data[body_start..]).into_owned();
    if body.ends_with("}\n") || body.ends_with("\n}") {
        body.truncate(body.len() - 2);
    } else if body.ends_with('}') {
        body.truncate(body.len() - 1);
    }
    body
}

/// One notecard's text as the read calls see it (`PhloxNotecardCache.Card`):
/// the lines split once at parse time, every read answering from them.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Card {
    lines: Vec<String>,
}

impl Card {
    /// The card for `body`, the notecard's text with its header already
    /// stripped.
    #[must_use]
    pub fn new(body: &str) -> Self {
        Self {
            lines: Self::split_lines(body),
        }
    }

    /// The card an asset's bytes hold: no lines for an asset with embedded
    /// items, else the header-stripped text split (`AnswerNotecardRead`'s
    /// `new Card(HasEmbeddedItems(...) ? string.Empty : StripNotecardHeader(...))`).
    #[must_use]
    pub fn from_asset(data: &[u8]) -> Self {
        if has_embedded_items(data) {
            Self::new("")
        } else {
            Self::new(&strip_notecard_header(data))
        }
    }

    /// The text split at `'\n'`, where a `'\n'` ends the line before it and
    /// does not start another (`Card.SplitLines`: a text ending with `'\n'`
    /// has no empty line after it, and an empty text has no lines).
    #[must_use]
    pub fn split_lines(body: &str) -> Vec<String> {
        if body.is_empty() {
            return Vec::new();
        }
        let mut lines: Vec<String> = body.split('\n').map(str::to_owned).collect();
        if body.ends_with('\n') {
            lines.pop();
        }
        lines
    }

    /// What llGetNumberOfNotecardLines answers (`Card.LineCount`).
    #[must_use]
    pub fn line_count(&self) -> usize {
        self.lines.len()
    }

    /// The card's stored lines, each exactly as `SplitLines` cut it and
    /// **without** the trailing `'\r'`s [`Self::line`] strips. Exactly one of
    /// the row's readers searches a stored line as it is — the integer
    /// `llFindNotecardTextSync`, whose `IndexOf` reads what the card holds
    /// (`LSLSystemAPI.cs` 5871-5874 at Pin10), so a `'\r'` at the end of a line
    /// is part of the text it searches — and every reader that answers text
    /// answers from the stripped line: the line answer (5856), both pattern
    /// walks (`NotecardMatches` 10369-10381 matches `card.Line(line)`, which is
    /// `PhloxNotecardCache.cs` 94's `TrimEnd('\r')`, and the count body reaches
    /// the same helper through it at 10449) and the `os` join (13985-13986).
    /// [`Self::line`] is that stripped text (Q376).
    #[must_use]
    pub fn lines(&self) -> &[String] {
        &self.lines
    }

    /// Line `n` without its trailing `'\r'`s (`Card.Line`), or `None` past
    /// either end — the EOF the line answer turns into [`NOTECARD_EOF`].
    #[must_use]
    pub fn line(&self, n: i32) -> Option<&str> {
        if n < 0 {
            return None;
        }
        self.lines
            .get(usize::try_from(n).ok()?)
            .map(|line| line.trim_end_matches('\r'))
    }

    /// The stored text's bytes plus the per-line overhead, what
    /// [`NotecardCache`] charges an entry against its byte bound.
    #[must_use]
    pub fn charged_bytes(&self) -> usize {
        self.lines
            .iter()
            .map(|line| line.len() + 1 + LINE_OVERHEAD_BYTES)
            .sum()
    }
}

/// Text cut to `max` bytes of UTF-8; a multibyte character the cut would
/// split is dropped whole (`CutToUtf8Bytes` 487-496 and `CapUtf8Bytes`
/// 1573-1582 are this one algorithm: in Rust the encoded length is the
/// string's own byte length, so both of the pin's fast paths land on the
/// same answer as the single check here).
#[must_use]
pub fn cut_to_utf8_bytes(text: &str, max: usize) -> String {
    let bytes = text.as_bytes();
    if bytes.len() <= max {
        return text.to_owned();
    }
    let mut cut = max;
    // The byte at `cut` is the first byte the slice would drop: a
    // continuation byte means the slice ends inside that character, so back
    // up to the character's start and drop it whole.
    while cut > 0 && bytes[cut] & 0xC0 == 0x80 {
        cut -= 1;
    }
    // `bytes[cut]` is now a lead byte or ASCII (or `cut` is 0), so `cut` is a
    // character boundary and the slice is valid UTF-8; the lossy decode
    // cannot replace anything.
    String::from_utf8_lossy(&bytes[..cut]).into_owned()
}

/// The DEBUG_CHANNEL error shout's text: the pin's `"Script error: "` prefix
/// with the whole line cut to SL's 1024 bytes (`ShoutError` 658-663 through
/// `CapChatBytes`).
#[must_use]
pub fn script_error_shout(body: &str) -> String {
    cut_to_utf8_bytes(&format!("Script error: {body}"), MAX_CHAT_BYTES)
}

/// `Notecard '<name>' could not be found.` — the miss shout of the two ll
/// calls, the segment call and every fetch failure, link variants included
/// (5799, 5821, 5835 and the fetch path's 426/437).
#[must_use]
pub fn notecard_not_found_body(name: &str) -> String {
    format!("Notecard '{name}' could not be found.")
}

/// `iwGetLinkNumberOfNotecardLines: Link number <n> does not contain
/// notecard '<name>'.` (6336).
#[must_use]
pub fn link_count_not_found_body(linknumber: i32, name: &str) -> String {
    format!(
        "iwGetLinkNumberOfNotecardLines: Link number {linknumber} does not contain notecard '{name}'."
    )
}

/// `iwGetLinkNotecardLine: Notecard '<name>' not found in link <n>.` (6355).
#[must_use]
pub fn link_line_not_found_body(linknumber: i32, name: &str) -> String {
    format!("iwGetLinkNotecardLine: Notecard '{name}' not found in link {linknumber}.")
}

/// `iwGetLinkNotecardSegment: Notecard '<name>' not found in link <n>.`
/// (6377).
#[must_use]
pub fn link_segment_not_found_body(linknumber: i32, name: &str) -> String {
    format!("iwGetLinkNotecardSegment: Notecard '{name}' not found in link {linknumber}.")
}

/// The number of UTF-16 code units a C# string of `text` holds — the unit
/// `NotecardSegmentAnswer` counts its offset and length in.
fn utf16_len(text: &str) -> usize {
    text.encode_utf16().count()
}

/// The byte index of UTF-16 unit offset `unit` in `text`. An offset that
/// lands inside a surrogate pair clamps to the pair's start: the pin's
/// `Substring` would keep a lone surrogate there, which cannot live in a
/// Rust `str` and does not survive the trip to the engine as UTF-8 either;
/// the whole character rides instead (docs/found/Q375.md records the
/// divergence, and no recording reads a mid-pair offset).
fn unit_to_byte(text: &str, unit: usize) -> usize {
    if unit == 0 {
        return 0;
    }
    let mut acc = 0usize;
    for (idx, ch) in text.char_indices() {
        let width = ch.len_utf16();
        if acc + width > unit {
            return idx;
        }
        acc += width;
        if acc == unit {
            return idx + ch.len_utf8();
        }
    }
    text.len()
}

/// What a line read answers (`NotecardLineAnswer`, 498-507): the line cut to
/// `cap` bytes, the EOF marker past the end, `""` for a negative line.
#[must_use]
pub fn notecard_line_answer(card: &Card, line: i32, cap: usize) -> String {
    if line < 0 {
        return String::new();
    }
    match card.line(line) {
        None => NOTECARD_EOF.to_owned(),
        Some(text) => cut_to_utf8_bytes(text, cap),
    }
}

/// What iwGetNotecardSegment answers (`NotecardSegmentAnswer`, 509-525):
/// the part of the line from `start_offset` (a negative offset reads the
/// whole line, an offset at or past the end is `""`), at most `maxLength`
/// UTF-16 units, `""` for a negative line or a maxLength of zero or less,
/// and the EOF marker past the end. The segment answer is not cut to bytes:
/// the pin cuts only line reads (`CutToUtf8Bytes` stays out of
/// `NotecardSegmentAnswer`).
#[must_use]
pub fn notecard_segment_answer(
    card: &Card,
    line: i32,
    start_offset: i32,
    max_length: i32,
) -> String {
    if line < 0 || max_length <= 0 {
        return String::new();
    }
    let Some(result) = card.line(line) else {
        return NOTECARD_EOF.to_owned();
    };
    let units = utf16_len(result);
    let start = if start_offset > 0 {
        let start = usize::try_from(start_offset).unwrap_or(usize::MAX);
        if start >= units {
            return String::new();
        }
        start
    } else {
        0
    };
    let end = if (max_length as usize) < units - start {
        start + max_length as usize
    } else {
        units
    };
    let from = unit_to_byte(result, start);
    let to = unit_to_byte(result, end);
    result[from..to].to_owned()
}

// ── The Q376 synchronous and `os` readers ────────────────────────────────────
//
// The seven bodies of P4.F3.12 read a card's text the way Q375's six do and
// answer it as the call's own value instead of through a `dataserver` event,
// so their texts live beside the async ones: the two synchronous reads shout
// `not found.` where the async reads shout `could not be found.`, the list
// find answers a missing card with the NAK element, the count find answers a
// match count, and the two pattern failures shout the engine's own message.
//
// Every one of the seven answers from the same parsed card the async reads
// do — [`Card::from_asset`], the embedded-items and header rules included —
// where the pin's four non-pattern bodies call `SplitLines(StripNotecardHeader
// (data))` with no embedded-items test (5854, 5870, 13965 at Pin10). The two
// agree on every card that carries no embedded items, and part company on one
// that does: the pin reads its raw text and Ferroan answers it the empty card,
// as its async readers do. docs/found/Q376.md records the divergence; the
// row's own list-form case ("a card with embedded items yields no matches",
// 10419) agrees either way, because that form does run the test.

/// `Notecard '<name>' not found.` — the miss shout of the two synchronous
/// reads, `llGetNotecardLineSync` (`LSLSystemAPI.cs` 5849 at Pin10) and the
/// integer `llFindNotecardTextSync` (5865). The async reads' sentence is
/// [`notecard_not_found_body`], and the two are not the same text: a recording
/// that holds one does not hold the other.
#[must_use]
pub fn notecard_not_found_short_body(name: &str) -> String {
    format!("Notecard '{name}' not found.")
}

/// The `NotecardNak` element (10333 at Pin10): newline, U+0015, newline. The
/// list find answers it as the one element of the list a missing notecard
/// gives, and the async fetch's failure has no counterpart — every card the
/// async reads can name can also be read (10398's comment).
pub const NOTECARD_NAK: &str = "\n\u{15}\n";

/// `ScriptRegex.TimedOutMessage` (`ScriptRegex.cs` 23 at Pin10): the text the
/// pin's two pattern catches shout after the function name and a colon.
pub const REGEX_TIMED_OUT: &str = "regex timed out";

/// `<function>: invalid regular expression: <message>` — the shout
/// `NotecardPattern` runs when `ScriptRegex.Create` throws
/// (`LSLSystemAPI.cs` 10383-10391 at Pin10). `message` is the engine's own
/// text: the pin carries `ArgumentException.Message`, and D131's rows keep
/// `ferroan-regex`'s `Invalid` message the same sentence, probed against
/// .NET (docs/found/Q347.md).
#[must_use]
pub fn invalid_pattern_body(function: &str, message: &str) -> String {
    format!("{function}: invalid regular expression: {message}")
}

/// `<function>: regex timed out` — the shout the list find's catch runs
/// (10425 at Pin10) and the one the count find's answer closure runs (10452).
#[must_use]
pub fn pattern_timeout_body(function: &str) -> String {
    format!("{function}: {REGEX_TIMED_OUT}")
}

/// `NotecardPattern` (`LSLSystemAPI.cs` 10383-10391 at Pin10): build the
/// pattern the two find reads search with, before either reads a card.
/// `Err(message)` is the engine's own text, which the caller shouts after
/// `<function>: invalid regular expression: ` and answers its failure value
/// with; `Ok(())` is the pattern the two bodies then carry into the card.
///
/// The pin catches one exception there, `ArgumentException`, which is what a
/// pattern .NET refuses to compile is. Ferroan's engine refuses two more
/// shapes the pin builds — a pattern past `PATTERN_CHAR_LIMIT` and a balancing
/// group, which `ferroan_regex` does not execute — and both come back here as
/// a refusal the caller shouts the same way, the engine's text standing in for
/// the message .NET would have carried. The shout's shape is the pin's and the
/// answers part company after it: .NET has no pattern-length cap and it
/// executes balancing groups, so for a pattern past `PATTERN_CHAR_LIMIT` or
/// holding one the pin compiles, searches the card and answers its matches,
/// where Ferroan refuses in the build and answers its failure value.
/// docs/found/Q376.md records the pair, the reach of each shape and why the
/// divergence is recorded and not reproduced; no recording reads either.
pub fn notecard_pattern(pattern: &str) -> Result<(), String> {
    match ferroan_regex::prepare_match(pattern) {
        Ok(_) => Ok(()),
        Err(ferroan_regex::MatchError::Invalid { message }) => Err(message),
        Err(other) => Err(other.to_string()),
    }
}

/// What `llGetNotecardLineSync` answers (5844-5859 at Pin10) and what
/// `osGetNotecardLine` answers for a line in range (13971-13977): the line
/// without its trailing `'\r'`s, or [`NOTECARD_EOF`] for a negative line or
/// one past the end. Neither is cut to the configured byte cap — the pin cuts
/// only the async line read (`NotecardLineAnswer`), so a line longer than
/// `NotecardLineReadCharsMax` answers whole here.
#[must_use]
pub fn notecard_sync_line(card: &Card, line: i32) -> String {
    match card.line(line) {
        None => NOTECARD_EOF.to_owned(),
        Some(text) => text.to_owned(),
    }
}

/// What the integer `llFindNotecardTextSync` answers (5860-5879 at Pin10):
/// the number of the first line at or after `from` that holds `text`, or -1.
/// `case_sensitive` is the pin's `caseSensitive != 0` — false searches under
/// `StringComparison.OrdinalIgnoreCase`, true under `StringComparison.Ordinal`
/// — and the search reads the **stored** line, trailing `'\r'`s included, as
/// [`Card::lines`] gives it. It is the one reader of the row that does not: the
/// two pattern walks match [`Card::line`]'s stripped text, as `NotecardMatches`
/// does at 10374. A `from` past the last line answers -1, as `Math.Max(0, line)`
/// running off the end does.
#[must_use]
pub fn notecard_find_line(card: &Card, text: &str, from: i32, case_sensitive: bool) -> i32 {
    let needle: Vec<u16> = text.encode_utf16().collect();
    let fold = !case_sensitive;
    let start = usize::try_from(from.max(0)).unwrap_or(usize::MAX);
    for (index, line) in card.lines().iter().enumerate().skip(start) {
        let haystack: Vec<u16> = line.encode_utf16().collect();
        if ferroan_scripting::ordinal_index_of(&haystack, &needle, fold) >= 0 {
            return i32::try_from(index).unwrap_or(i32::MAX);
        }
    }
    -1
}

/// The list find's match cap (10420 at Pin10): `count` at or below zero means
/// 64, and a larger count is capped at 64.
#[must_use]
pub fn notecard_match_cap(count: i32) -> i32 {
    if count <= 0 {
        NOTECARD_MATCH_CAP
    } else {
        count.min(NOTECARD_MATCH_CAP)
    }
}

/// The 64 of that cap (10420 at Pin10, `count <= 0 ? 64 : Math.Min(count, 64)`).
pub const NOTECARD_MATCH_CAP: i32 = 64;

/// The pattern walk's bound (Q376): one 250 ms deadline across a whole card,
/// reported under `region.notecard-walk-timeout` and not under D131's
/// `regex.match-timeout`.
///
/// The pin builds the pattern once per call (`NotecardPattern` into
/// `ScriptRegex.Create`, `LSLSystemAPI.cs` 10383-10391, `ScriptRegex.cs`'s
/// 250 ms `MatchTimeout`) and .NET budgets that timeout per match operation:
/// the list form's walk runs on the script's own thread (10421) and the count
/// form's inside the fetch's answer closure (10447-10455), so neither blocks
/// a thread the region needs. Both walks run here on the frame thread, which
/// answers one scene call at a time and does no I/O (D39), so the deadline is
/// one per card and not one per match: a walk of many lines shares a single
/// 250 ms budget, and the pattern is prepared once per call and not per line.
/// The free `ferroan_regex::match_spans` and `match_count` keep the pin's
/// per-match shape for the script regex calls, where one slow match is the
/// caller's own.
///
/// The subject cap stays the engine's own `regex.subject-chars`: a line is one
/// line of a card `region.notecard-cache-bytes` already bounds, and a line
/// past that cap reports under that id and route, the readout the engine's
/// free walk gives today. See [`ferroan_regex::MatchBound`].
const WALK_BOUND: ferroan_regex::MatchBound = ferroan_regex::MatchBound {
    id: ferroan_diag::REGION_NOTECARD_WALK_TIMEOUT,
    millis: 250,
    route: "notecard.walk",
    subject_units: ferroan_regex::SUBJECT_CHAR_LIMIT,
    subject_id: ferroan_diag::REGEX_SUBJECT_CHARS,
    subject_route: "regex.subject",
};

/// The strided list `NotecardMatches` builds (10369-10381 at Pin10):
/// `[line, column, length]` per match, `skip` matches passed over and at most
/// `max` taken, the column and the length in UTF-16 code units as
/// `Match.Index` and `Match.Length` report. A card with embedded items holds no
/// lines ([`Card::from_asset`]), so it yields nothing, as the pin's does.
///
/// The subject of every match is `card.Line(line)` (10374) — the stored line
/// with its trailing `'\r'`s cut, `PhloxNotecardCache.cs` 94 — so the column and
/// the length are measured on the trimmed text: a pattern anchored at `$` sees
/// the line without its `'\r'`s and one that consumes a trailing `'\r'` never
/// matches, while the integer find keeps the stored line (Q376's review FIX).
///
/// The walk is `Regex.Matches` per line — a search from the previous match's
/// end, one unit past an empty match — run by
/// `ferroan_regex::MatchClock::match_spans` under `WALK_BOUND`: the pattern is
/// prepared once for the call and one 250 ms deadline is carried across every
/// line of the card, because the walk runs on the frame thread. `seen` counts
/// every match examined across every line, so a `skip` past the card's matches
/// answers the empty list.
///
/// # Errors
///
/// [`ferroan_regex::MatchError`]: an invalid pattern, a line past the engine's
/// subject cap, a balancing group the engine does not execute, or a match that
/// passes the card's one 250 ms deadline. The last is the pin's
/// `RegexMatchTimeoutException`, which both pattern bodies catch and shout
/// ([`pattern_timeout_body`]).
pub fn notecard_matches(
    card: &Card,
    pattern: &str,
    skip: i32,
    max: i32,
) -> Result<Vec<i32>, ferroan_regex::MatchError> {
    let prepared = ferroan_regex::prepare_match(pattern)?;
    let mut clock = ferroan_regex::MatchClock::new(WALK_BOUND);
    let mut found: Vec<i32> = Vec::new();
    let skip = i64::from(skip.max(0));
    let max = i64::from(max);
    let mut seen: i64 = 0;
    let mut taken: i64 = 0;
    for (line, stored) in card.lines().iter().enumerate() {
        if taken >= max {
            break;
        }
        // `rx.Matches(card.Line(line))` (10374): the trimmed text, not the
        // stored line the integer find searches.
        let text = stored.trim_end_matches('\r');
        for (start, end) in clock.match_spans(&prepared, text)? {
            seen = seen.saturating_add(1);
            if seen <= skip {
                continue;
            }
            found.push(i32::try_from(line).unwrap_or(i32::MAX));
            found.push(i32::try_from(start).unwrap_or(i32::MAX));
            found.push(i32::try_from(end.saturating_sub(start)).unwrap_or(i32::MAX));
            taken = taken.saturating_add(1);
            if taken >= max {
                break;
            }
        }
    }
    Ok(found)
}

/// What the count find's answer closure returns (10447-10455 at Pin10): the
/// number of matches of `pattern` in the card, as text. The pin computes it as
/// `NotecardMatches(rx, card, 0, int.MaxValue).Count / 3` and every match
/// contributes exactly three entries, so the count is the number of matches
/// `Regex.Matches` walks — `ferroan_regex::MatchClock::match_count` under
/// `WALK_BOUND`, the list walk without the list's record bound, which is the
/// wider of the two and the one the pin's own unbounded `max` reads: one
/// pattern prepared for the call and one 250 ms deadline carried across every
/// line, as in [`notecard_matches`]. The count body reaches the same helper, so
/// it counts the matches of the **trimmed** line too (10449 over 10374).
///
/// # Errors
///
/// As [`notecard_matches`].
pub fn notecard_match_count(
    card: &Card,
    pattern: &str,
) -> Result<String, ferroan_regex::MatchError> {
    let prepared = ferroan_regex::prepare_match(pattern)?;
    let mut clock = ferroan_regex::MatchClock::new(WALK_BOUND);
    let mut total = 0usize;
    for stored in card.lines() {
        // As in [`notecard_matches`]: `Card.Line`, the stored line without its
        // trailing `'\r'`s, is the subject the pin counts on.
        let text = stored.trim_end_matches('\r');
        total = total.saturating_add(clock.match_count(&prepared, text)?);
    }
    Ok(total.to_string())
}

/// What `osGetNotecard` answers (13980-13988 at Pin10): every line joined with
/// a newline **after** each, so the text ends with one and an empty card
/// answers the empty string. Each line is the stored line with its trailing
/// `'\r'`s stripped, as `OsslNotecardLines` trims before joining.
#[must_use]
pub fn ossl_notecard_text(card: &Card) -> String {
    let mut out = String::new();
    for line in card.lines() {
        out.push_str(line.trim_end_matches('\r'));
        out.push('\n');
    }
    out
}

/// The region's parsed-notecard cache (`PhloxNotecardCache`): entries keyed
/// by asset id, the first text stored for an id staying, every read
/// refreshing its entry, and [`NotecardCache::cache_check`] dropping the
/// entries not read for [`NOTECARD_CACHE_TIMEOUT_MS`]. The frame thread owns
/// it, as it owns the frame's other per-region state; Ferroan's entry and
/// byte bounds stand where the pin's cache has none.
#[derive(Debug, Default)]
pub struct NotecardCache {
    cards: HashMap<Uuid, Entry>,
    bytes: usize,
}

#[derive(Debug)]
struct Entry {
    card: Arc<Card>,
    last_ref_ms: u64,
    bytes: usize,
}

impl NotecardCache {
    /// An empty cache.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// The cached card for `asset`, refreshing its last read
    /// (`PhloxNotecardCache.TryGet`).
    pub fn try_get(&mut self, asset: Uuid, now_ms: u64) -> Option<Arc<Card>> {
        let entry = self.cards.get_mut(&asset)?;
        entry.last_ref_ms = now_ms;
        Some(Arc::clone(&entry.card))
    }

    /// Store `card` for `asset` (`PhloxNotecardCache.Cache`): the first text
    /// stored for an asset id stays, so an id already held is left alone. A
    /// card over either bound is not stored and is reported; the read it
    /// answers is unaffected.
    pub fn cache(&mut self, asset: Uuid, card: Arc<Card>, now_ms: u64) {
        if self.cards.contains_key(&asset) {
            return;
        }
        let bytes = card.charged_bytes();
        let entries = u64::try_from(self.cards.len()).unwrap_or(u64::MAX);
        let bound = u64::try_from(NOTECARD_CACHE_ENTRIES).unwrap_or(u64::MAX);
        if entries >= bound {
            drop_bound(
                ferroan_diag::REGION_NOTECARD_CACHE_ENTRIES,
                Kind::Soft,
                bound,
                entries + 1,
                "notecard-cache",
            );
            return;
        }
        let byte_bound = u64::try_from(NOTECARD_CACHE_BYTES).unwrap_or(u64::MAX);
        let charged = u64::try_from(self.bytes + bytes).unwrap_or(u64::MAX);
        if charged > byte_bound {
            drop_bound(
                ferroan_diag::REGION_NOTECARD_CACHE_BYTES,
                Kind::Soft,
                byte_bound,
                charged,
                "notecard-cache",
            );
            return;
        }
        self.bytes += bytes;
        self.cards.insert(
            asset,
            Entry {
                card,
                last_ref_ms: now_ms,
                bytes,
            },
        );
    }

    /// Drop every entry whose last read is more than
    /// [`NOTECARD_CACHE_TIMEOUT_MS`] before `now_ms`
    /// (`PhloxNotecardCache.CacheCheck`, run on every read that missed). The
    /// pin's `LastRef + TIMEOUT < now` cannot overflow on a millisecond
    /// clock; the saturating add stands in for it.
    pub fn cache_check(&mut self, now_ms: u64) {
        let expired: Vec<Uuid> = self
            .cards
            .iter()
            .filter(|(_, entry)| {
                entry.last_ref_ms.saturating_add(NOTECARD_CACHE_TIMEOUT_MS) < now_ms
            })
            .map(|(id, _)| *id)
            .collect();
        for id in expired {
            if let Some(entry) = self.cards.remove(&id) {
                self.bytes -= entry.bytes;
            }
        }
    }

    /// How many cards the cache holds.
    #[must_use]
    pub fn len(&self) -> usize {
        self.cards.len()
    }

    /// Whether the cache is empty.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.cards.is_empty()
    }

    /// The bytes the cache charges its entries.
    #[must_use]
    pub fn charged_bytes(&self) -> usize {
        self.bytes
    }
}

/// The four `[InWorldz.Phlox]` knobs the reads run under, read once where
/// the pin reads them (`PhloxEngine.Initialise` 304-323): `NotecardThrottle`
/// and `NotecardCache`, both default true, and `NotecardPause`, `sl` unless
/// it says `halcyon` (anything else is `sl` with a warning). The line cap is
/// the pin's lazy `NotecardLineCap` (466-485): `NotecardLineReadCharsMax`
/// from `[InWorldz.Phlox]`, else the same key from `[YEngine]` so one setting
/// governs both engines, else SL's 1024; a value of zero or less is 1024 and
/// the read never exceeds 65535. The pin reads the cap on the first notecard
/// call of a script API's life; Ferroan resolves it here, once per scene
/// open, as the row resolves `GetWallclockTimeZone` — and a value Nini's
/// `GetInt` would throw on stops the open instead of the first call
/// (docs/found/Q375.md).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct NotecardConfig {
    /// `[InWorldz.Phlox] NotecardThrottle`, default true: every pause below
    /// is taken only while this is on (`NotecardSleep` 341-344).
    pub throttle: bool,
    /// `[InWorldz.Phlox] NotecardPause = halcyon`: Halcyon's timing instead
    /// of SL's 100 ms for the count and line answers.
    pub halcyon_timing: bool,
    /// `[InWorldz.Phlox] NotecardCache`, default true: the region's
    /// [`NotecardCache`] is consulted and filled.
    pub cache_enabled: bool,
    /// The most bytes a line read returns, after the pin's zero-or-less and
    /// 65535 rules.
    pub line_cap: usize,
}

impl Default for NotecardConfig {
    /// The pin's shipped settings: every pause on, SL's timing, the cache
    /// on, SL's 1024-byte line cap.
    fn default() -> Self {
        Self {
            throttle: true,
            halcyon_timing: false,
            cache_enabled: true,
            line_cap: NOTECARD_LINE_BYTES_DEFAULT as usize,
        }
    }
}

impl NotecardConfig {
    /// Read the knobs from the region's resolved configuration, with Nini's
    /// semantics: `GetBoolean` throws on a value that is neither `true` nor
    /// `false` case-insensitively after the trim, and `GetInt`'s
    /// `Convert.ToInt32` throws on text that is not a signed 32-bit integer
    /// — both stop the scene open here, as the pin's `Initialise` throwing
    /// out of the module stops the region (`RegionModulesControllerPlugin.cs`
    /// 401). An unknown `NotecardPause` is `sl` with a warning, as the pin's
    /// is.
    ///
    /// # Errors
    ///
    /// [`NotecardConfigError::Boolean`] or [`NotecardConfigError::Integer`]
    /// for a value the pin's Nini read would throw on.
    pub fn from_config(config: &Config) -> Result<Self, NotecardConfigError> {
        let has_section = config.section_names().any(|name| name == "InWorldz.Phlox");
        if !has_section {
            // The pin's `Initialise` returns before its reads
            // (`PhloxEngine.cs` 252-256), leaving every property at its
            // initializer; the lazy cap read still consults `[YEngine]`
            // (478-479).
            return Ok(Self {
                line_cap: normalised_cap(yengine_line_cap(config)?),
                ..Self::default()
            });
        }
        let keys: Vec<(String, String)> = config
            .keys("InWorldz.Phlox")
            .map(|(key, value)| (key.to_owned(), value.to_owned()))
            .collect();
        let throttle = boolean(&keys, "NotecardThrottle")?;
        let cache_enabled = boolean(&keys, "NotecardCache")?;
        let pause = keys
            .iter()
            .find(|(name, _)| name == "NotecardPause")
            .map(|(_, value)| value.trim().to_lowercase())
            .unwrap_or_else(|| "sl".to_owned());
        if pause != "sl" && pause != "halcyon" {
            log::warn!(
                "ferroan-scene: NotecardPause = '{pause}' is not 'sl' or 'halcyon'; using sl"
            );
        }
        let own_cap = keys
            .iter()
            .find(|(name, _)| name == "NotecardLineReadCharsMax")
            .map(|(_, value)| value.as_str());
        let cap = match own_cap {
            Some(text) => csharp_int(text).ok_or_else(|| NotecardConfigError::Integer {
                section: "InWorldz.Phlox".to_owned(),
                key: "NotecardLineReadCharsMax",
                value: text.to_owned(),
            })?,
            None => yengine_line_cap(config)?,
        };
        Ok(Self {
            throttle,
            halcyon_timing: pause == "halcyon",
            cache_enabled,
            line_cap: normalised_cap(cap),
        })
    }
}

/// The cap the `[YEngine]` section gives, the pin's fallback read (479):
/// absent keeps SL's 1024, present must parse.
fn yengine_line_cap(config: &Config) -> Result<i32, NotecardConfigError> {
    match config.get("YEngine", "NotecardLineReadCharsMax") {
        None => Ok(NOTECARD_LINE_BYTES_DEFAULT),
        Some(text) => csharp_int(text).ok_or_else(|| NotecardConfigError::Integer {
            section: "YEngine".to_owned(),
            key: "NotecardLineReadCharsMax",
            value: text.to_owned(),
        }),
    }
}

/// The pin's cap rules (481-482): a value of zero or less is SL's 1024, and
/// the read never exceeds YEngine's 65535 ceiling.
fn normalised_cap(cap: i32) -> usize {
    let cap = if cap <= 0 {
        NOTECARD_LINE_BYTES_DEFAULT
    } else {
        cap
    };
    usize::try_from(cap.min(NOTECARD_LINE_BYTES_MAX)).unwrap_or(usize::MAX)
}

/// Nini `GetInt`, the cap property's read (`LSLSystemAPI.cs` 478-479): the edges
/// the probe of the pinned 0.9.2.16 records — leading U+0009 through U+000D
/// and U+0020, then trailing NULs, then trailing white of that set again,
/// and no loop — then an optional sign and ASCII digits within i32's range.
/// The probe answers `"8"`, `" 8 "`, `"+8"`, `"8\0"`, `"8\0\0"`, `"8 \0"` and
/// a leading vertical tab, and throws `FormatException` or
/// `OverflowException` on U+00A0-, U+0085- or U+3000-leading text, a leading
/// or interior NUL, and `"8\0 \0"`. A throw stops the region's start, which
/// is the `None` here; the same edges ferroan-services' `convert_i32`
/// documents from its own probe of `Convert.ToInt32`.
fn csharp_int(text: &str) -> Option<i32> {
    let head = text.trim_start_matches(is_dotnet_integer_ws);
    let without_nuls = head.trim_end_matches('\0');
    without_nuls
        .trim_end_matches(is_dotnet_integer_ws)
        .parse()
        .ok()
}

/// The six white the pin's integer parsers strip — the set `docs/found/Q570.md`
/// measured on the .NET the pin ships and ferroan-services' `dotnet.rs`
/// carries beside its `Convert.ToInt32` probe.
fn is_dotnet_integer_ws(c: char) -> bool {
    matches!(c, '\t' | '\n' | '\u{b}' | '\u{c}' | '\r' | ' ')
}

/// Nini `GetBoolean`, the throttle reads' getter (`PhloxEngine.cs` 308-309):
/// every NUL removed from the stored text, then the case-insensitive words
/// `true` and `false` and nothing else — the getter trims no white at all.
/// The probe of the pinned 0.9.2.16 answers `"\0true"`, `"true\0"`,
/// `"\0\0true"`, `"t\0rue"` and `"\0TRUE\0"` true, and throws on U+00A0-,
/// U+0085-, U+3000- or U+000B-leading text and on a NUL beside a space
/// (`"\0 true"`, `"true \0"`), which the removal leaves around the word. A
/// throw stops the region's start, which is the `None` here; a missing key
/// gives the caller's default.
fn dotnet_bool(text: &str) -> Option<bool> {
    let cleaned = text.replace('\0', "");
    if cleaned.eq_ignore_ascii_case("true") {
        Some(true)
    } else if cleaned.eq_ignore_ascii_case("false") {
        Some(false)
    } else {
        None
    }
}

fn boolean(keys: &[(String, String)], key: &'static str) -> Result<bool, NotecardConfigError> {
    match keys.iter().find(|(name, _)| name == key) {
        None => Ok(true),
        Some((_, value)) => dotnet_bool(value).ok_or_else(|| NotecardConfigError::Boolean {
            section: "InWorldz.Phlox".to_owned(),
            key,
            value: value.clone(),
        }),
    }
}

/// The reader's structured error, shaped as the engine throttles' boolean
/// error and the region config's are: the pin's Nini read throws, and the
/// throw stops the open.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum NotecardConfigError {
    /// The key holds neither `true` nor `false`, case-insensitive.
    Boolean {
        /// The section the pin reads.
        section: String,
        /// The key: `NotecardThrottle`, `NotecardCache` or the pause.
        key: &'static str,
        /// The stored value.
        value: String,
    },
    /// The key holds text `Convert.ToInt32` refuses.
    Integer {
        /// The section the pin reads: `InWorldz.Phlox` or `YEngine`.
        section: String,
        /// `NotecardLineReadCharsMax`.
        key: &'static str,
        /// The stored value.
        value: String,
    },
}

impl fmt::Display for NotecardConfigError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Boolean {
                section,
                key,
                value,
            } => {
                write!(
                    f,
                    "[{section}] {key}: expected true or false, got {value:?}"
                )
            }
            Self::Integer {
                section,
                key,
                value,
            } => {
                write!(
                    f,
                    "[{section}] {key}: expected a signed 32-bit integer, got {value:?}"
                )
            }
        }
    }
}

impl std::error::Error for NotecardConfigError {}

/// The count answer's pause (`NotecardCountSleep` 365-371): SL's 100 ms, or
/// Halcyon's 25 ms answered from the cache and 50 ms fetched. Zero with the
/// throttle off.
#[must_use]
pub fn count_answer_sleep(cfg: &NotecardConfig, cached: bool) -> u32 {
    if !cfg.throttle {
        return 0;
    }
    if cfg.halcyon_timing {
        if cached {
            NOTECARD_COUNT_FAST_DELAY_MS
        } else {
            NOTECARD_COUNT_LONG_DELAY_MS
        }
    } else {
        NOTECARD_SL_DELAY_MS
    }
}

/// The line answer's pause (`NotecardLineSleep` 377-386): SL's 100 ms, or
/// Halcyon's cached-line rule and 25 ms fetched. Zero with the throttle off.
#[must_use]
pub fn line_answer_sleep(cfg: &NotecardConfig, cached: bool, line: i32) -> u32 {
    if !cfg.throttle {
        return 0;
    }
    if cfg.halcyon_timing {
        if cached {
            cached_line_sleep(line, 0)
        } else {
            NOTECARD_LINE_LONG_DELAY_MS
        }
    } else {
        NOTECARD_SL_DELAY_MS
    }
}

/// The segment answer's pause (`iwGetNotecardSegment` 5840-5841 and
/// `iwGetLinkNotecardSegment` 6372-6373): the cached-line rule when the
/// cache answered, Halcyon's 25 ms when the fetch will. Zero with the
/// throttle off. The segments take these delays whatever `NotecardPause`
/// says — the pin's two segment calls do not consult
/// `NotecardHalcyonTiming`.
#[must_use]
pub fn segment_answer_sleep(
    cfg: &NotecardConfig,
    cached: bool,
    line: i32,
    start_offset: i32,
) -> u32 {
    if !cfg.throttle {
        return 0;
    }
    if cached {
        cached_line_sleep(line, start_offset)
    } else {
        NOTECARD_LINE_LONG_DELAY_MS
    }
}

/// Halcyon `NotecardLineCachedSleep` (389-393): 1 ms on every 16th line
/// read from offset 0, none otherwise. The throttle gate is the caller's,
/// as in the pin (`NotecardSleep` checks it).
fn cached_line_sleep(line: i32, start_offset: i32) -> u32 {
    if line % NOTECARD_LINES_PER_DELAY == 0 && start_offset == 0 {
        NOTECARD_LINE_FAST_DELAY_MS
    } else {
        0
    }
}

/// The pause a count miss leaves (`llGetNumberOfNotecardLines` 5799-5800 and
/// `iwGetLinkNumberOfNotecardLines` 6336-6339): the shout's 15 ms under
/// `ChatThrottle`, replaced by the miss's 100 ms under `NotecardThrottle`
/// when `sleep_100` — the ll call always, the link call only when its
/// selector is one prim (`GetLinkParts(linknumber).Take(2).Count() == 1`).
#[must_use]
pub fn count_miss_sleep(cfg: &NotecardConfig, chat_throttle: bool, sleep_100: bool) -> u32 {
    if sleep_100 && cfg.throttle {
        NOTECARD_COUNT_ERROR_DELAY_MS
    } else if chat_throttle {
        CHAT_SLEEP_MS
    } else {
        0
    }
}

/// The pause a line or segment miss leaves (`llGetNotecardLine` 5821-5822,
/// `iwGetNotecardSegment` 5835): the shout's 15 ms under `ChatThrottle` and
/// nothing else — `ScriptShoutError` is `ShoutError` then `ChatSleep`, and
/// the miss paths take no `NotecardSleep`.
#[must_use]
pub fn line_miss_sleep(chat_throttle: bool) -> u32 {
    if chat_throttle { CHAT_SLEEP_MS } else { 0 }
}

/// The pause a link line or segment miss leaves (`iwGetLinkNotecardLine`
/// 6355-6358 and `iwGetLinkNotecardSegment` 6377-6378): the shout carries no
/// pause of its own, and the 15 ms follows only when the link selector names
/// at least one prim (`GetLinkParts(linknumber).Any()`).
#[must_use]
pub fn link_miss_sleep(chat_throttle: bool, any_part: bool) -> u32 {
    if any_part && chat_throttle {
        CHAT_SLEEP_MS
    } else {
        0
    }
}

/// The notecard an ll call reads (`NotecardAssetIn` 5777-5785): the asset id
/// of the first notecard item of `name` in the prim's inventory, else
/// `key` — the name read as an asset key, the caller's OpenMetaverse
/// `UUID.TryParse` port ([`crate::omv_uuid`]), nil when the name is not one
/// — which the caller reads as the miss, as the pin reads `UUID.Zero`. An
/// empty name is the miss without a parse.
#[must_use]
pub fn notecard_asset_in(items: &[InventoryItem], name: &str, key: Uuid) -> Uuid {
    if name.is_empty() {
        return Uuid::nil();
    }
    for item in items {
        if item.asset_type == ASSET_TYPE_NOTECARD && item.name == name {
            return item.asset_id;
        }
    }
    key
}

/// The asset id of the first notecard item of `name` in the prim's task
/// inventory (`FindInventoryItem(name, (int)AssetType.Notecard)`,
/// `LSLSystemAPI.cs` 19519-19527 at Pin10), or `None` when there is none.
///
/// The name alone, with no UUID fallback: that is what separates the two
/// synchronous reads from [`notecard_asset_in`], and a name that happens to
/// spell a key names no card here where the async reads would take the key
/// (5848 and 5864 — the plan's "a UUID name (missing, because this form does
/// not take an asset id)"). The lookup is ordinal and case sensitive over the
/// inventory's own order, answering the first match, as the pin's does.
#[must_use]
pub fn inventory_notecard_asset(items: &[InventoryItem], name: &str) -> Option<Uuid> {
    items
        .iter()
        .find(|item| item.asset_type == ASSET_TYPE_NOTECARD && item.name == name)
        .map(|item| item.asset_id)
}

/// The notecard an iwGetLink call reads (`LinkNotecardAssets` 6387-6399):
/// the asset id of the first notecard item of `name` in the link's prims, in
/// order, else `key` when the name reads as a non-nil asset key, else `None`
/// — the caller's miss. The pin returns a list of at most one id and the
/// callers take its first.
#[must_use]
pub fn link_notecard_assets(parts: &[&[InventoryItem]], name: &str, key: Uuid) -> Option<Uuid> {
    for items in parts {
        for item in *items {
            if item.asset_type == ASSET_TYPE_NOTECARD && item.name == name {
                return Some(item.asset_id);
            }
        }
    }
    if key != Uuid::nil() { Some(key) } else { None }
}

/// What the fetch answers the event with — the pin's `answer` closures
/// (`AnswerNotecardRead` 406-442 at Pin10: `c => c.LineCount.ToString()`,
/// `c => NotecardLineAnswer(c, lineNum)` and the segment's). The read rides
/// the job so the answer is computed where the card lands, as the pin
/// computes it inside the fetch itself.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NotecardRead {
    /// `llGetNumberOfNotecardLines` and `iwGetLinkNumberOfNotecardLines`:
    /// the card's line count as text.
    Count,
    /// `llGetNotecardLine` and `iwGetLinkNotecardLine`: the line at the
    /// number, cut to the configured cap (`NotecardLineAnswer` 502-507).
    Line(i32),
    /// `iwGetNotecardSegment` and `iwGetLinkNotecardSegment`: the segment of
    /// the line (`NotecardSegmentAnswer` 509-525), uncapped as the pin's is.
    Segment {
        /// The line the segment is cut from.
        line: i32,
        /// The first UTF-16 unit the segment starts at.
        start_offset: i32,
        /// The most UTF-16 units the segment carries.
        max_length: i32,
    },
}

impl NotecardRead {
    /// The pause the call leaves after the answer, as the pin's callers do
    /// (`NotecardCountSleep` 365-371, `NotecardLineSleep` 377-386, and the
    /// two segment callers' cached-line rule at 5840-5841 and 6372-6373):
    /// the count and line reads take `NotecardPause`'s numbers, the segments
    /// Halcyon's whatever that key says. `cached` is [`NotecardCache::try_get`]'s
    /// answer — true when the cache held the card.
    #[must_use]
    pub fn answer_sleep(&self, cfg: &NotecardConfig, cached: bool) -> u32 {
        match self {
            Self::Count => count_answer_sleep(cfg, cached),
            Self::Line(line) => line_answer_sleep(cfg, cached, *line),
            Self::Segment {
                line, start_offset, ..
            } => segment_answer_sleep(cfg, cached, *line, *start_offset),
        }
    }

    /// The event's text for `card`: the count as text, the line cut to
    /// `cap` bytes as the pin cuts line reads only, or the segment uncapped.
    #[must_use]
    pub fn answer_text(&self, card: &Card, cap: usize) -> String {
        match self {
            Self::Count => card.line_count().to_string(),
            Self::Line(line) => notecard_line_answer(card, *line, cap),
            Self::Segment {
                line,
                start_offset,
                max_length,
            } => notecard_segment_answer(card, *line, *start_offset, *max_length),
        }
    }
}

/// What a Q376 read answers when its fetch lands: the count find's event
/// text, or one of the five synchronous and `os` reads' own value. The
/// strided list carries integers only — line, column and length are all
/// numbers — so the frame maps it to the engine's list without a second walk.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum NotecardQ376Answer {
    /// The `dataserver` event's text: the number of matches
    /// (`llFindNotecardTextCount`, 10447-10455 at Pin10).
    Event(String),
    /// The call's own text answer.
    Text(String),
    /// The call's own integer answer.
    Int(i32),
    /// The call's own list answer, `[line, column, length, ...]`.
    List(Vec<i32>),
}

/// The read Q376's six cache-missed calls queue (P4.F3.12). Q375's
/// [`NotecardRead`] stays the six async readers' and `Copy`; this rides
/// beside it on the job, so neither row's answers reach the other's path.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum NotecardQ376Read {
    /// `llFindNotecardTextCount` (`LSLSystemAPI.cs` 10435-10457 at Pin10):
    /// the call answers the query key inline and the event carries the number
    /// of matches of `pattern`. Its shim is the one of the seven that is not
    /// `Defer` (7480-7487), so nothing about it waits on the fetch.
    MatchCount {
        /// The pattern the call resolved before it queued the job.
        pattern: String,
    },
    /// `llGetNotecardLineSync` (5844-5859): the line at `line`, uncapped.
    Line(i32),
    /// The integer `llFindNotecardTextSync` (5860-5879): the first line at or
    /// after `from` holding `text`.
    FindLine {
        /// The text searched for.
        text: String,
        /// The line the search starts at, clamped up to zero by the body.
        from: i32,
        /// The pin's `caseSensitive != 0`.
        case_sensitive: bool,
    },
    /// The list `llFindNotecardTextSync` (10400-10428): the strided list of
    /// the matches of `pattern`, `start` matches passed over and `count`
    /// capped at 64.
    FindList {
        /// The pattern.
        pattern: String,
        /// The number of matches to skip, clamped up to zero by the body.
        start: i32,
        /// The most matches to return; at or below zero means 64.
        count: i32,
    },
    /// `osGetNotecardLine` (13971-13977): the line at `line`, uncapped.
    OsslLine(i32),
    /// `osGetNotecard` (13980-13988): every line joined with a newline.
    OsslAll,
    /// `osGetNumberOfNotecardLines` (13991-13997): the number of lines.
    OsslCount,
}

impl NotecardQ376Read {
    /// The answer `card` gives this read.
    ///
    /// # Errors
    ///
    /// [`ferroan_regex::MatchError`] for the two pattern reads: an invalid
    /// pattern, a line past the engine's subject cap, a balancing group the
    /// engine does not execute, or a match that passes the card's one 250 ms
    /// deadline — the pin's `RegexMatchTimeoutException`, which both bodies
    /// catch and shout. The five non-pattern reads cannot fail.
    #[must_use = "the caller answers the fetch-failure or the timeout shape"]
    pub fn answer(&self, card: &Card) -> Result<NotecardQ376Answer, ferroan_regex::MatchError> {
        Ok(match self {
            Self::MatchCount { pattern } => {
                NotecardQ376Answer::Event(notecard_match_count(card, pattern)?)
            }
            Self::Line(line) => NotecardQ376Answer::Text(notecard_sync_line(card, *line)),
            Self::FindLine {
                text,
                from,
                case_sensitive,
            } => NotecardQ376Answer::Int(notecard_find_line(card, text, *from, *case_sensitive)),
            Self::FindList {
                pattern,
                start,
                count,
            } => NotecardQ376Answer::List(notecard_matches(
                card,
                pattern,
                *start,
                notecard_match_cap(*count),
            )?),
            Self::OsslLine(line) => NotecardQ376Answer::Text(notecard_sync_line(card, *line)),
            Self::OsslAll => NotecardQ376Answer::Text(ossl_notecard_text(card)),
            Self::OsslCount => {
                NotecardQ376Answer::Int(i32::try_from(card.line_count()).unwrap_or(i32::MAX))
            }
        })
    }

    /// Whether the read's answer is a `dataserver` event's text rather than
    /// the call's own value — the count find alone, whose shim is inline
    /// (7480-7487 at Pin10) and whose answer therefore fans out to the
    /// asker's prim as Q375's six do.
    #[must_use]
    pub fn is_event(&self) -> bool {
        matches!(self, Self::MatchCount { .. })
    }
}

/// One cache-missed read bound for the region's notecard worker (Q375): the
/// fetch the pin queues on its thread pool (`AnswerNotecardRead` 415-439)
/// with everything the answer owes. The worker fetches `asset` and hands the
/// job and what came back to the frame, which caches the card, answers the
/// asker's prim's scripts and shouts the miss — the job rides back with the
/// answer, so the frame never re-resolves what the call resolved.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct NotecardJob {
    /// The notecard asset to fetch.
    pub asset: Uuid,
    /// The asking script's item — the pin's `m_itemID`, the fan-out's asker
    /// (`PostDataserverToPrim`'s `asker`, `PhloxEngine.cs` 2137).
    pub asker: Uuid,
    /// The asker's part's local id. The fan-out runs on the asker's prim
    /// (`PostDataserverEvent` posts to `m_host`, `LSLSystemAPI.cs` 19545),
    /// whatever prim held the notecard.
    pub asker_part: u32,
    /// The query key the call drew (`NewDataserverQuery` 846-850), compact:
    /// the event's key and the call's answer intern to the same key.
    pub query: [u8; 16],
    /// What the event carries.
    pub read: NotecardRead,
    /// Q376: the read this job answers when it is not one of the six event
    /// texts above — `Some` for the seven synchronous, `os` and count reads
    /// of P4.F3.12, `None` for Q375's six. The two never mix: a job carries
    /// one or the other, and [`NotecardQ376Read::is_event`] is what tells the
    /// frame's answer path which of the two the job's is.
    pub q376: Option<NotecardQ376Read>,
    /// The card's name as the script passed it, for the fetch-failure shout
    /// (`ShoutError("Notecard '<name>' could not be found.")` 426, 437).
    pub name: String,
}

/// What the worker's fetch found — the pin's fetch half
/// (`AnswerNotecardRead` 415-439): the parsed card, or the fetch failure.
/// The pin's three failure branches and its catch all answer one thing
/// (420-428, 433-438): the miss shout, no dataserver event, and no pause.
/// Ferroan's client collapses "no asset" and "empty data" into one answer
/// (`remote_asset.rs`'s `get`), so a zero-byte notecard asset takes the
/// failure shape where the pin would answer the empty card; the difference
/// is recorded in docs/found/Q375.md.
#[derive(Debug)]
pub enum NotecardFetch {
    /// The card the asset's bytes hold ([`Card::from_asset`], the pin's
    /// embedded-items and header rules included).
    Card(Arc<Card>),
    /// The fetch found no notecard: the service gave no asset, no data, a
    /// type other than a notecard's, or the call itself failed.
    Failed,
}

/// The queue the frame's fetch jobs travel on, mirroring
/// [`crate::buy::BuyInbox`]: the region's notecard worker takes the receiver
/// once and fetches each admitted job, freeing its `region.notecard-fetch-jobs`
/// slot as it goes.
pub struct NotecardInbox {
    rx: Receiver<NotecardJob>,
    waiting: Arc<AtomicUsize>,
}

impl NotecardInbox {
    /// Pair a receiver with the counter the frame reserves against.
    pub fn new(rx: Receiver<NotecardJob>, waiting: Arc<AtomicUsize>) -> Self {
        Self { rx, waiting }
    }

    /// Take the next job, freeing its slot when one arrives. `None` once the
    /// channel is closed and drained.
    pub async fn recv(&mut self) -> Option<NotecardJob> {
        let job = self.rx.recv().await?;
        self.free_slot();
        Some(job)
    }

    /// The non-blocking [`Self::recv`].
    pub fn try_recv(&mut self) -> Result<NotecardJob, TryRecvError> {
        match self.rx.try_recv() {
            Ok(job) => {
                self.free_slot();
                Ok(job)
            }
            Err(error) => Err(error),
        }
    }

    fn free_slot(&self) {
        self.waiting.fetch_sub(1, Ordering::AcqRel);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn item(name: &str, asset_type: i32, asset_id: Uuid) -> InventoryItem {
        InventoryItem {
            name: name.to_owned(),
            asset_type,
            asset_id,
            ..crate::xml::blank_item(1)
        }
    }

    // ── the parse ─────────────────────────────────────────────────────────

    fn libomv_asset(text: &str) -> Vec<u8> {
        // libomv's AssetNotecard.Encode (the harness's AddNotecard form).
        let mut data = format!(
            "Linden text version 2\n{{\nLLEmbeddedItems version 1\n{{\ncount 0\n}}\nText length {}\n{}",
            text.len(),
            text
        )
        .into_bytes();
        if !text.is_empty() {
            data.push(0);
        }
        data
    }

    #[test]
    fn the_libomv_form_strips_to_its_text() {
        let data = libomv_asset("alpha\nbeta\n");
        assert!(!has_embedded_items(&data));
        assert_eq!(strip_notecard_header(&data), "alpha\nbeta\n");
        let card = Card::from_asset(&data);
        assert_eq!(card.line_count(), 2);
        assert_eq!(card.line(0), Some("alpha"));
        assert_eq!(card.line(1), Some("beta"));
    }

    #[test]
    fn an_empty_libomv_text_is_an_empty_card() {
        // Encode writes "Text length -1" for an empty text; the declared
        // length fails the fit check and the fallback finds no trailing brace.
        let data = b"Linden text version 2\n{\nLLEmbeddedItems version 1\n{\ncount 0\n}\nText length -1\n}".to_vec();
        assert_eq!(strip_notecard_header(&data), "");
        assert_eq!(Card::from_asset(&data).line_count(), 0);
    }

    #[test]
    fn an_ossl_form_strips_its_trailing_brace() {
        // OSSL's SaveNotecard writes the text then "}": a declared length the
        // parse refuses sends the fallback, which decodes the rest and strips
        // the trailing "\n}" (then the one-character "}" tail).
        let data = b"Linden text version 2\n{\nText length abc\none\n}".to_vec();
        assert_eq!(strip_notecard_header(&data), "one");
        let plain = b"Linden text version 2\n{\nText length abc\none}".to_vec();
        assert_eq!(strip_notecard_header(&plain), "one");
        // A declared length that fits is taken exactly, trailing brace or no
        // brace: the count rule wins over the tail strip.
        let exact = b"Linden text version 2\n{\nText length 3\nabcdef}".to_vec();
        assert_eq!(strip_notecard_header(&exact), "abc");
        // A length with no newline after it is the empty text.
        let no_nl = b"Linden text version 2\n{\nText length 5".to_vec();
        assert_eq!(strip_notecard_header(&no_nl), "");
    }

    #[test]
    fn a_text_that_is_not_the_linden_form_is_whole() {
        let data = b"plain notecard text\n".to_vec();
        assert_eq!(strip_notecard_header(&data), "plain notecard text\n");
        assert!(!has_embedded_items(&data));
        assert_eq!(strip_notecard_header(&[]), "");
    }

    #[test]
    fn a_declared_length_that_does_not_fit_falls_back() {
        // The length says 99 but only 4 bytes follow: the fit check refuses
        // and the fallback strips the tail.
        let data = b"Linden text version 2\n{\nText length 99\nabc}".to_vec();
        assert_eq!(strip_notecard_header(&data), "abc");
        // A length with no newline after it is the empty text.
        let no_newline = b"Linden text version 2\n{\nText length 5".to_vec();
        assert_eq!(strip_notecard_header(&no_newline), "");
        // A marker with no length marker at all keeps the raw decode.
        let no_marker = b"Linden text version 2\nno length here\n".to_vec();
        assert_eq!(
            strip_notecard_header(&no_marker),
            "Linden text version 2\nno length here\n"
        );
    }

    #[test]
    fn embedded_items_give_an_empty_card() {
        let mut data = libomv_asset("alpha\nbeta\n").to_vec();
        // Rewrite the count to 1: the card holds no lines (SL: EOF).
        let start = data
            .windows(NOTECARD_EMBEDDED_ITEMS_MARKER.len())
            .position(|w| w == NOTECARD_EMBEDDED_ITEMS_MARKER)
            .expect("marker");
        let digit = start + NOTECARD_EMBEDDED_ITEMS_MARKER.len();
        assert_eq!(data[digit], b'0');
        data[digit] = b'1';
        assert!(has_embedded_items(&data));
        let card = Card::from_asset(&data);
        assert_eq!(card.line_count(), 0);
        assert_eq!(card.line(0), None);
    }

    #[test]
    fn the_embedded_count_rules_follow_the_pin() {
        let prefixed = |count: &str| -> Vec<u8> {
            let mut data = NOTECARD_EMBEDDED_ITEMS_MARKER.to_vec();
            data.extend_from_slice(count.as_bytes());
            data
        };
        assert!(!has_embedded_items(&prefixed("0\n")));
        assert!(!has_embedded_items(&prefixed("00000\n")));
        assert!(has_embedded_items(&prefixed("3\n")));
        assert!(has_embedded_items(&prefixed("100000")));
        // The guard stops the count at 100000; a longer run of digits still
        // reads non-zero, as the pin's loop does.
        assert!(has_embedded_items(&prefixed("000001")));
        // No digit at all: count 0, no embedded items.
        assert!(!has_embedded_items(&prefixed("\ncount")));
        // The marker itself and shorter: no.
        assert!(!has_embedded_items(NOTECARD_EMBEDDED_ITEMS_MARKER));
        assert!(!has_embedded_items(b"short"));
    }

    #[test]
    fn the_split_rules_follow_the_pin() {
        assert!(Card::split_lines("").is_empty());
        assert_eq!(Card::split_lines("a\n"), vec!["a".to_owned()]);
        assert_eq!(
            Card::split_lines("a\nb"),
            vec!["a".to_owned(), "b".to_owned()]
        );
        assert_eq!(
            Card::split_lines("a\n\nb\n"),
            vec!["a".to_owned(), "".to_owned(), "b".to_owned()]
        );
        assert_eq!(Card::split_lines("\n"), vec!["".to_owned()]);
        let card = Card::new("a\r\nb\r\r\n");
        assert_eq!(card.line(0), Some("a"));
        assert_eq!(card.line(1), Some("b"));
        assert_eq!(card.line(-1), None);
        assert_eq!(card.line(2), None);
        assert_eq!(card.line_count(), 2);
    }

    #[test]
    fn the_find_reads_the_stored_line_and_the_readers_trim_it() {
        // A card whose lines end in '\r's: the split keeps them, `Card::line`
        // and the os join strip them, and the integer find is the one reader
        // of the seven that searches the stored line — the pin's `IndexOf`
        // reads what the card holds (5875), and its `TrimEnd('\r')` belongs
        // to the line reader's body (5856), not the find's. Every other card
        // in the suite and the recording is `'\n'`-only, so this is the one
        // that tells the stored line from the trimmed one.
        let card = Card::new("a\r\nb\r\r\n");
        // The stored second line is "b\r\r": the needles only the stored text
        // holds answer line 1, and the trimmed text never does.
        assert_eq!(notecard_find_line(&card, "b\r\r", 0, true), 1);
        assert_eq!(notecard_find_line(&card, "b\r", 0, true), 1);
        // The trimmed readers answer without the stored tail.
        assert_eq!(notecard_sync_line(&card, 1), "b");
        assert_eq!(ossl_notecard_text(&card), "a\nb\n");
    }

    /// The two pattern walks match `Card.Line` — the stored line without its
    /// trailing `'\r'`s (`PhloxNotecardCache.cs` 94, read at
    /// `LSLSystemAPI.cs` 10374 and through it by the count body at 10449) —
    /// where the integer find keeps the stored line. A walk over the stored
    /// lines answers differently in three ways at once on a `'\r'` card: a
    /// pattern anchored at `$` matches nothing and the pin matches, a pattern
    /// that consumes a trailing `'\r'` matches and the pin never does, and a
    /// pattern whose length the tail changes measures the tail (Q376's review
    /// FIX). Every card the recording holds is `'\n'`-only, so these three are
    /// the only place the two texts are told apart.
    #[test]
    fn the_pattern_walks_match_the_trimmed_line_and_the_integer_find_the_stored() {
        let card = Card::new("a\r\nb\r\r\n");
        // `a$`: the trimmed lines are "a" and "b", so line 0 matches at column
        // 0 with length 1. The stored "a\r" has no end anchor after its 'a' —
        // both engines' `$` end at the text, or before a final '\n' only — so a
        // stored-line walk answers the empty list.
        assert_eq!(
            notecard_matches(&card, "a$", 0, NOTECARD_MATCH_CAP).unwrap(),
            vec![0, 0, 1]
        );
        // `\r$`: the trimmed text holds no carriage return, so the pin answers
        // the empty list. The stored lines end in one, and a stored walk would
        // answer line 0's at column 1 — and nothing for line 1, whose second
        // `'\r'` is not at the end of "b\r\r".
        assert_eq!(
            notecard_matches(&card, "\\r$", 0, NOTECARD_MATCH_CAP).unwrap(),
            Vec::<i32>::new()
        );
        // `.+`: `.` stops at '\n' and takes a `'\r'`, so a stored walk would
        // measure the tail — lengths 2 and 3 — where the pin measures 1 and 1.
        assert_eq!(
            notecard_matches(&card, ".+", 0, NOTECARD_MATCH_CAP).unwrap(),
            vec![0, 0, 1, 1, 0, 1]
        );
        // The count body over the same card counts the same three walks.
        assert_eq!(notecard_match_count(&card, "a$").unwrap(), "1");
        assert_eq!(notecard_match_count(&card, ".+").unwrap(), "2");
        assert_eq!(notecard_match_count(&card, "\\r$").unwrap(), "0");
        // And the integer find is still the stored-line reader: the needle only
        // the stored text holds answers line 1 (5875).
        assert_eq!(notecard_find_line(&card, "b\r\r", 0, true), 1);
        assert_eq!(notecard_find_line(&card, "b", 0, true), 1);
    }

    #[test]
    fn a_multibyte_line_counts_bytes_not_characters() {
        // A line of an astral character (4 UTF-8 bytes, 2 UTF-16 units) and
        // four ASCII bytes: the cap counts the line's UTF-8 bytes.
        let card = Card::new("ok\n\u{1f7dc}tail\n");
        // The trailing '\n' ends the second line and starts no third.
        assert_eq!(card.line_count(), 2);
        assert_eq!(card.line(1), Some("\u{1f7dc}tail"));
        assert_eq!(notecard_line_answer(&card, 1, 8), "\u{1f7dc}tail");
        // A cap inside the pair drops it whole rather than split it.
        assert_eq!(notecard_line_answer(&card, 1, 4), "\u{1f7dc}");
        assert_eq!(notecard_line_answer(&card, 1, 3), "");
        assert_eq!(notecard_line_answer(&card, 1, 1), "");
        // A cap after the pair keeps it and as many ASCII bytes as fit.
        assert_eq!(notecard_line_answer(&card, 1, 6), "\u{1f7dc}ta");
    }

    // ── the cuts ──────────────────────────────────────────────────────────

    #[test]
    fn the_cut_drops_a_split_character_whole() {
        assert_eq!(cut_to_utf8_bytes("abc", 10), "abc");
        assert_eq!(cut_to_utf8_bytes("abc", 3), "abc");
        assert_eq!(cut_to_utf8_bytes("abc", 2), "ab");
        // A 3-byte character at the boundary: the last byte kept would be a
        // continuation, so the character goes whole.
        assert_eq!(cut_to_utf8_bytes("a\u{70ab}", 2), "a"); // 灪 = 3 bytes
        assert_eq!(cut_to_utf8_bytes("a\u{70ab}", 4), "a\u{70ab}");
        // A 4-byte pair split after its first byte: dropped whole.
        assert_eq!(cut_to_utf8_bytes("\u{1f600}b", 1), "");
        assert_eq!(cut_to_utf8_bytes("\u{1f600}b", 5), "\u{1f600}b");
        assert_eq!(cut_to_utf8_bytes("", 0), "");
    }

    #[test]
    fn the_shout_carries_the_prefix_and_the_chat_cut() {
        let shout = script_error_shout("x");
        assert_eq!(shout, "Script error: x");
        // The prefix counts: a 1024-byte cut of the whole line drops the
        // tail, never splitting a character. 2000 ASCII bytes leave the cut
        // exactly at the cap.
        let long = "y".repeat(2000);
        let shout = script_error_shout(&long);
        assert_eq!(shout.len(), MAX_CHAT_BYTES);
        assert!(shout.starts_with("Script error: y"));
        // The 14-byte prefix over 3-byte characters: the cap lands mid
        // character, and the cut backs up to the character's start — the
        // shout is 14 + 336*3 = 1022 bytes, ending on a whole character.
        let multibyte = "\u{70ab}".repeat(400); // 1200 bytes
        let shout = script_error_shout(&multibyte);
        assert_eq!(shout.len(), 14 + 336 * 3);
        assert_eq!(shout, format!("Script error: {}", "\u{70ab}".repeat(336)));
    }

    // ── the answers ───────────────────────────────────────────────────────

    #[test]
    fn the_line_answer_follows_the_pin() {
        let card = Card::new("alpha\nbeta\n");
        assert_eq!(notecard_line_answer(&card, 0, 1024), "alpha");
        assert_eq!(notecard_line_answer(&card, 1, 1024), "beta");
        assert_eq!(notecard_line_answer(&card, -1, 1024), "");
        assert_eq!(notecard_line_answer(&card, 2, 1024), NOTECARD_EOF);
        assert_eq!(notecard_line_answer(&Card::new(""), 0, 1024), NOTECARD_EOF);
        // The cap cuts the line's bytes, a split character dropped whole.
        assert_eq!(notecard_line_answer(&card, 0, 3), "alp");
        assert_eq!(notecard_line_answer(&card, 0, 5), "alpha");
    }

    #[test]
    fn the_segment_answer_counts_utf16_units() {
        let card = Card::new("alpha\nbeta\n");
        assert_eq!(notecard_segment_answer(&card, 0, 0, 100), "alpha");
        assert_eq!(notecard_segment_answer(&card, 0, 2, 100), "pha");
        assert_eq!(notecard_segment_answer(&card, 0, 5, 100), "");
        assert_eq!(notecard_segment_answer(&card, 0, 6, 100), "");
        assert_eq!(notecard_segment_answer(&card, 0, -1, 100), "alpha");
        assert_eq!(notecard_segment_answer(&card, 0, 0, 0), "");
        assert_eq!(notecard_segment_answer(&card, 0, 0, -3), "");
        assert_eq!(notecard_segment_answer(&card, -1, 0, 10), "");
        assert_eq!(notecard_segment_answer(&card, 9, 0, 10), NOTECARD_EOF);
        assert_eq!(notecard_segment_answer(&card, 0, 1, 2), "lp");
        // The length counts units, and an astral character is two.
        let emoji = Card::new("a\u{1f600}b\n");
        assert_eq!(notecard_segment_answer(&emoji, 0, 0, 100), "a\u{1f600}b");
        assert_eq!(notecard_segment_answer(&emoji, 0, 1, 2), "\u{1f600}");
        assert_eq!(notecard_segment_answer(&emoji, 0, 3, 100), "b");
        assert_eq!(notecard_segment_answer(&emoji, 0, 0, 3), "a\u{1f600}");
        // A mid-pair offset clamps to the whole character (the documented
        // divergence: the pin would keep the lone low surrogate and the
        // "b" after it). A mid-pair length clamps to the pair's start, so
        // the pair is dropped whole (the pin would keep the lone high).
        assert_eq!(notecard_segment_answer(&emoji, 0, 2, 100), "\u{1f600}b");
        assert_eq!(notecard_segment_answer(&emoji, 0, 0, 2), "a");
    }

    // ── the cache ─────────────────────────────────────────────────────────

    #[test]
    fn the_cache_keeps_the_first_text_and_refreshes_on_read() {
        let mut cache = NotecardCache::new();
        let asset = Uuid::new_v4();
        let first = Arc::new(Card::new("first\n"));
        cache.cache(asset, Arc::clone(&first), 1_000);
        let second = Arc::new(Card::new("second\n"));
        cache.cache(asset, second, 2_000);
        assert_eq!(cache.len(), 1);
        let got = cache.try_get(asset, 3_000).expect("cached");
        assert_eq!(got.line(0), Some("first"));
        // The read refreshed the entry: a sweep at 3_000 + 59_999 keeps it.
        cache.cache_check(3_000 + 59_999);
        assert_eq!(cache.len(), 1);
        // And at 60_000 past the last read it goes (LastRef + TIMEOUT < now).
        cache.cache_check(3_000 + 60_001);
        assert!(cache.is_empty());
        assert_eq!(cache.charged_bytes(), 0);
        // An asset never cached reads as a miss.
        assert!(cache.try_get(Uuid::new_v4(), 1).is_none());
    }

    #[test]
    fn the_cache_holds_its_bounds() {
        let mut cache = NotecardCache::new();
        let asset = Uuid::new_v4();
        let big = Arc::new(Card::new(&"x".repeat(NOTECARD_CACHE_BYTES)));
        // One card over the byte bound: answered by the caller, not stored.
        cache.cache(asset, big, 1);
        assert!(cache.is_empty());
        // The entry bound: the 65th distinct card is not stored.
        let mut cache = NotecardCache::new();
        let small = Arc::new(Card::new("a\n"));
        let id_of = |first: u8| -> Uuid {
            let mut bytes = [0u8; 16];
            bytes[0] = first;
            Uuid::from_bytes(bytes)
        };
        for i in 0..NOTECARD_CACHE_ENTRIES {
            cache.cache(
                id_of(u8::try_from(i).expect("fits a byte")),
                Arc::clone(&small),
                1,
            );
        }
        assert_eq!(cache.len(), NOTECARD_CACHE_ENTRIES);
        let one_past = id_of(0xFF);
        // 0xFF is not among 0..64, so this is a distinct id past the bound.
        cache.cache(one_past, small, 1);
        assert_eq!(cache.len(), NOTECARD_CACHE_ENTRIES);
    }

    // ── the config ────────────────────────────────────────────────────────

    #[test]
    fn the_defaults_hold_without_the_section() {
        let config = Config::parse("[Startup]\nSomething = 1\n").expect("parses");
        let cfg = NotecardConfig::from_config(&config).expect("reads");
        assert!(cfg.throttle);
        assert!(cfg.cache_enabled);
        assert!(!cfg.halcyon_timing);
        assert_eq!(cfg.line_cap, 1024);
        // Without the Phlox section the lazy cap read still consults
        // [YEngine], as the pin's property does.
        let config = Config::parse("[YEngine]\nNotecardLineReadCharsMax = 2048\n").expect("parses");
        let cfg = NotecardConfig::from_config(&config).expect("reads");
        assert_eq!(cfg.line_cap, 2048);
        assert!(cfg.throttle);
    }

    #[test]
    fn the_section_reads_the_knobs() {
        let config = Config::parse(
            "[InWorldz.Phlox]\nNotecardThrottle = FALSE\nNotecardCache = true\nNotecardPause = halcyon\nNotecardLineReadCharsMax = 4096\n",
        )
        .expect("parses");
        let cfg = NotecardConfig::from_config(&config).expect("reads");
        assert!(!cfg.throttle);
        assert!(cfg.cache_enabled);
        assert!(cfg.halcyon_timing);
        assert_eq!(cfg.line_cap, 4096);
        // The own section's cap wins over [YEngine]'s.
        let config = Config::parse(
            "[InWorldz.Phlox]\nNotecardLineReadCharsMax = 10\n[YEngine]\nNotecardLineReadCharsMax = 20\n",
        )
        .expect("parses");
        let cfg = NotecardConfig::from_config(&config).expect("reads");
        assert_eq!(cfg.line_cap, 10);
    }

    #[test]
    fn the_cap_rules_follow_the_pin() {
        let cap_of = |text: &str| {
            let config = Config::parse(&format!(
                "[InWorldz.Phlox]\nNotecardLineReadCharsMax = {text}\n"
            ))
            .expect("parses");
            NotecardConfig::from_config(&config)
                .expect("reads")
                .line_cap
        };
        assert_eq!(cap_of("0"), 1024);
        assert_eq!(cap_of("-5"), 1024);
        assert_eq!(cap_of("70000"), 65535);
        assert_eq!(cap_of(" 64 "), 64);
        assert_eq!(cap_of("+128"), 128);
        // A value Nini's GetInt throws on stops the open.
        let config =
            Config::parse("[InWorldz.Phlox]\nNotecardLineReadCharsMax = 12.5\n").expect("parses");
        assert!(matches!(
            NotecardConfig::from_config(&config),
            Err(NotecardConfigError::Integer { .. })
        ));
        let config =
            Config::parse("[InWorldz.Phlox]\nNotecardLineReadCharsMax =\n").expect("parses");
        assert!(matches!(
            NotecardConfig::from_config(&config),
            Err(NotecardConfigError::Integer { .. })
        ));
    }

    #[test]
    fn a_bad_boolean_stops_the_open() {
        let config = Config::parse("[InWorldz.Phlox]\nNotecardThrottle = yes\n").expect("parses");
        assert!(matches!(
            NotecardConfig::from_config(&config),
            Err(NotecardConfigError::Boolean { key, .. }) if key == "NotecardThrottle"
        ));
        let config = Config::parse("[InWorldz.Phlox]\nNotecardCache = 1\n").expect("parses");
        assert!(matches!(
            NotecardConfig::from_config(&config),
            Err(NotecardConfigError::Boolean { key, .. }) if key == "NotecardCache"
        ));
    }

    #[test]
    fn the_cap_refuses_the_white_the_pins_nini_refuses() {
        // The probe of the pinned Nini 0.9.2.16 (docs/found/Q375.md): the
        // reader leaves a leading non-ASCII white in the stored text and
        // GetInt's strip set is U+0009 through U+000D and U+0020, so the pin
        // throws on a value an operator pasted with a non-breaking space, a
        // NEL or an ideographic space, and the region does not start. A
        // leading vertical tab is inside the six and reads.
        for text in ["\u{a0}8", "\u{85}8", "\u{3000}8"] {
            let config = Config::parse(&format!(
                "[InWorldz.Phlox]\nNotecardLineReadCharsMax = {text}\n"
            ))
            .expect("parses");
            assert!(
                matches!(
                    NotecardConfig::from_config(&config),
                    Err(NotecardConfigError::Integer { .. })
                ),
                "the pin's GetInt throws on {text:?} and the open must stop"
            );
        }
        let config =
            Config::parse("[InWorldz.Phlox]\nNotecardLineReadCharsMax = \u{b}8\n").expect("parses");
        assert_eq!(
            NotecardConfig::from_config(&config)
                .expect("reads")
                .line_cap,
            8
        );
    }

    #[test]
    fn the_cap_takes_the_pins_nul_edges() {
        // The same probe: GetInt's strip order takes trailing NULs after the
        // leading white, and white between them, and throws on a leading or
        // interior NUL. "8 \0" reaches the getter with its trailing space,
        // because the reader's trailing trim stops at the NUL.
        let cap_of = |text: &str| {
            let config = Config::parse(&format!(
                "[InWorldz.Phlox]\nNotecardLineReadCharsMax = {text}\n"
            ))
            .expect("parses");
            NotecardConfig::from_config(&config)
        };
        for text in ["8\u{0}", "8\u{0}\u{0}", "8 \u{0}"] {
            assert_eq!(
                cap_of(text).expect("reads").line_cap,
                8,
                "the pin's GetInt reads {text:?} as 8"
            );
        }
        for text in ["\u{0}8", "\u{0} 8", "8\u{0}8", "8\u{0} \u{0}"] {
            assert!(
                matches!(cap_of(text), Err(NotecardConfigError::Integer { .. })),
                "the pin's GetInt throws on {text:?}"
            );
        }
    }

    #[test]
    fn the_bools_take_the_pins_nul_removal() {
        // The probe of the pinned Nini 0.9.2.16: GetBoolean removes every
        // NUL from the stored text and then compares the case-insensitive
        // words — "t\0rue" answers true at the pin, and so do the single and
        // doubled edges. A throw stops the open; these must not.
        for value in [
            "\u{0}true",
            "true\u{0}",
            "\u{0}\u{0}true",
            "t\u{0}rue",
            "\u{0}TRUE\u{0}",
        ] {
            let config = Config::parse(&format!("[InWorldz.Phlox]\nNotecardThrottle = {value}\n"))
                .expect("parses");
            let cfg = NotecardConfig::from_config(&config).expect("reads");
            assert!(cfg.throttle, "the pin's GetBoolean reads {value:?} as true");
        }
    }

    #[test]
    fn the_bools_refuse_the_white_the_pins_nini_refuses() {
        // The getter trims no white at all: the reader's trailing trim has
        // already removed the spaces, and the probe throws on every white the
        // reader leaves — a leading non-breaking space, NEL, ideographic
        // space or vertical tab — and on a NUL beside a space, which the
        // removal leaves around the word.
        for value in [
            "\u{a0}true",
            "\u{85}true",
            "\u{3000}true",
            "\u{b}true",
            "\u{0} true",
            "true \u{0}",
        ] {
            let config = Config::parse(&format!("[InWorldz.Phlox]\nNotecardThrottle = {value}\n"))
                .expect("parses");
            assert!(
                matches!(
                    NotecardConfig::from_config(&config),
                    Err(NotecardConfigError::Boolean { key, .. }) if key == "NotecardThrottle"
                ),
                "the pin's GetBoolean throws on {value:?} and the open must stop"
            );
        }
    }

    #[test]
    fn an_unknown_pause_is_sl() {
        let config =
            Config::parse("[InWorldz.Phlox]\nNotecardPause = HALCYON-ish\n").expect("parses");
        let cfg = NotecardConfig::from_config(&config).expect("reads");
        assert!(!cfg.halcyon_timing);
        // The trim and the case fold, as the pin's Trim().ToLowerInvariant().
        let config =
            Config::parse("[InWorldz.Phlox]\nNotecardPause =  Halcyon \n").expect("parses");
        assert!(
            NotecardConfig::from_config(&config)
                .expect("reads")
                .halcyon_timing
        );
    }

    // ── the pause tables ──────────────────────────────────────────────────

    #[test]
    fn the_answer_pauses_follow_the_tables() {
        let sl = NotecardConfig::default();
        let mut halcyon = sl;
        halcyon.halcyon_timing = true;
        let mut off = sl;
        off.throttle = false;
        // SL: 100 for every answer, cached or not.
        assert_eq!(count_answer_sleep(&sl, true), 100);
        assert_eq!(count_answer_sleep(&sl, false), 100);
        assert_eq!(line_answer_sleep(&sl, true, 3), 100);
        assert_eq!(line_answer_sleep(&sl, false, 0), 100);
        // The segments take Halcyon's numbers under either preset.
        assert_eq!(segment_answer_sleep(&sl, true, 0, 0), 1);
        assert_eq!(segment_answer_sleep(&sl, true, 3, 0), 0);
        assert_eq!(segment_answer_sleep(&sl, true, 16, 0), 1);
        assert_eq!(segment_answer_sleep(&sl, true, 0, 4), 0);
        assert_eq!(segment_answer_sleep(&sl, false, 0, 0), 25);
        // Halcyon: the count's 25/50, the line's cached rule or 25.
        assert_eq!(count_answer_sleep(&halcyon, true), 25);
        assert_eq!(count_answer_sleep(&halcyon, false), 50);
        assert_eq!(line_answer_sleep(&halcyon, false, 7), 25);
        assert_eq!(line_answer_sleep(&halcyon, true, 0), 1);
        assert_eq!(line_answer_sleep(&halcyon, true, 16), 1);
        assert_eq!(line_answer_sleep(&halcyon, true, 15), 0);
        // A negative line's remainder is not zero, as C#'s % answers.
        assert_eq!(line_answer_sleep(&halcyon, true, -1), 0);
        // The throttle off takes every answer pause to zero.
        assert_eq!(count_answer_sleep(&off, true), 0);
        assert_eq!(line_answer_sleep(&off, false, 0), 0);
        assert_eq!(segment_answer_sleep(&off, true, 0, 0), 0);
    }

    #[test]
    fn the_miss_pauses_follow_the_pin() {
        let sl = NotecardConfig::default();
        let mut off = sl;
        off.throttle = false;
        // The ll count miss: the shout's 15 replaced by the 100, whatever
        // the chat throttle (NotecardSleep writes ScriptSleep, which
        // replaces the wake the shout left).
        assert_eq!(count_miss_sleep(&sl, true, true), 100);
        assert_eq!(count_miss_sleep(&sl, false, true), 100);
        // The throttle off leaves the shout's 15.
        assert_eq!(count_miss_sleep(&off, true, true), 15);
        assert_eq!(count_miss_sleep(&off, false, true), 0);
        // The link count miss sleeps 100 only for a one-prim selector.
        assert_eq!(count_miss_sleep(&sl, true, false), 15);
        // The line and segment misses carry only the shout's 15.
        assert_eq!(line_miss_sleep(true), 15);
        assert_eq!(line_miss_sleep(false), 0);
        // The link misses carry it only when the selector names a prim.
        assert_eq!(link_miss_sleep(true, true), 15);
        assert_eq!(link_miss_sleep(true, false), 0);
        assert_eq!(link_miss_sleep(false, true), 0);
    }

    // ── the asset lookups ─────────────────────────────────────────────────

    #[test]
    fn the_asset_lookup_prefers_the_named_item_then_the_key() {
        let card_asset = Uuid::new_v4();
        let items = vec![
            item("other", ASSET_TYPE_NOTECARD, Uuid::new_v4()),
            // 0 is AssetType.Texture: a non-notecard item of the name.
            item("card", 0, Uuid::new_v4()),
            item("card", ASSET_TYPE_NOTECARD, card_asset),
        ];
        let key = Uuid::new_v4();
        // The named notecard item wins over the key.
        assert_eq!(notecard_asset_in(&items, "card", key), card_asset);
        // No named item: the parsed key, nil when the name is not one.
        assert_eq!(notecard_asset_in(&items, "missing", key), key);
        assert_eq!(
            notecard_asset_in(&items, "missing", Uuid::nil()),
            Uuid::nil()
        );
        // An empty name is the miss without a parse.
        assert_eq!(notecard_asset_in(&items, "", key), Uuid::nil());
        // A non-notecard item of the name does not answer.
        let only_texture = vec![item("card", 0, Uuid::new_v4())];
        assert_eq!(
            notecard_asset_in(&only_texture, "card", Uuid::nil()),
            Uuid::nil()
        );
        // The link walk takes the first prim's named card, in order.
        let first_asset = Uuid::new_v4();
        let first_part = [item("card", ASSET_TYPE_NOTECARD, first_asset)];
        let second_part = [item("card", ASSET_TYPE_NOTECARD, card_asset)];
        let parts: Vec<&[InventoryItem]> = vec![&[], &first_part, &second_part];
        assert_eq!(link_notecard_assets(&parts, "card", key), Some(first_asset));
        let other_part = [item("x", ASSET_TYPE_NOTECARD, Uuid::new_v4())];
        let parts: Vec<&[InventoryItem]> = vec![&[], &other_part];
        assert_eq!(link_notecard_assets(&parts, "card", key), Some(key));
        assert_eq!(link_notecard_assets(&parts, "card", Uuid::nil()), None);
        // A named card with a nil asset id is the pin's [Zero] list entry:
        // the fetch of it fails and the script is shouted at, so the walk
        // answers Some(nil) and not the key fallback.
        let nil_card = vec![item("card", ASSET_TYPE_NOTECARD, Uuid::nil())];
        let parts: Vec<&[InventoryItem]> = vec![&nil_card];
        assert_eq!(link_notecard_assets(&parts, "card", key), Some(Uuid::nil()));
    }

    #[test]
    fn the_unit_boundaries_follow_the_characters() {
        assert_eq!(unit_to_byte("abc", 0), 0);
        assert_eq!(unit_to_byte("abc", 3), 3);
        assert_eq!(unit_to_byte("abc", 9), 3);
        let text = "a\u{1f600}b";
        assert_eq!(unit_to_byte(text, 0), 0);
        assert_eq!(unit_to_byte(text, 1), 1);
        // The pair holds units 1 and 2 and bytes 1 to 5.
        assert_eq!(unit_to_byte(text, 3), 5);
        assert_eq!(unit_to_byte(text, 4), 6);
        // A mid-pair unit clamps to the pair's start.
        assert_eq!(unit_to_byte(text, 2), 1);
        assert_eq!(utf16_len(text), 4);
        assert_eq!(utf16_len(""), 0);
    }

    // ── the pattern walk's bound (Q376) ────────────────────────────────────

    /// The count of refusals a bound has reported, read off the diagnostics
    /// readout.
    fn walk_hits(id: &str) -> u64 {
        ferroan_diag::metrics()
            .lines()
            .find(|line| {
                line.contains(&format!("limit=\"{id}\"")) && line.contains("action=\"refuse\"")
            })
            .and_then(|line| line.rsplit_once(' '))
            .and_then(|(_, count)| count.parse().ok())
            .unwrap_or(0)
    }

    /// The walk's bound is the region's own: the id
    /// `region.notecard-walk-timeout`, the pin's 250 ms `ScriptRegex.MatchTimeout`
    /// and the engine's own subject cap. A bound that hardcoded D131's id or a
    /// different deadline would answer identically on every small card and change
    /// only the readout, so the readout's fields are the observables that pin it.
    #[test]
    fn the_walk_bound_is_the_regions_own_250_ms() {
        assert_eq!(WALK_BOUND.id, "region.notecard-walk-timeout");
        assert_eq!(WALK_BOUND.millis, 250);
        assert_eq!(WALK_BOUND.route, "notecard.walk");
        assert_eq!(WALK_BOUND.subject_units, ferroan_regex::SUBJECT_CHAR_LIMIT);
        assert_eq!(WALK_BOUND.subject_id, "regex.subject-chars");
        assert_eq!(WALK_BOUND.subject_route, "regex.subject");
    }

    /// The clock's walk answers what the engine's free walk answers — the frame's
    /// replay oracle strides the free walk against the recording, and the two must
    /// never part company — and the shared deadline stops a walk that passes the
    /// bound, reports the region's id, and has run the bound's time, proving the
    /// clock's deadline is the one used and not a restart per search.
    #[test]
    fn the_walk_agrees_with_the_free_walk_and_times_out_under_its_own_id() {
        let card = Card::new("ab\nabc\n");
        let mut want: Vec<i32> = Vec::new();
        for (line, stored) in card.lines().iter().enumerate() {
            // The walk's subject is `Card.Line` (10374), the stored line without
            // its trailing `'\r'`s. This card holds none, so the trim is the
            // walk's own and not a difference here.
            let text = stored.trim_end_matches('\r');
            for (start, end) in ferroan_regex::match_spans("[abc]", text).unwrap() {
                want.push(i32::try_from(line).unwrap());
                want.push(i32::try_from(start).unwrap());
                want.push(i32::try_from(end.saturating_sub(start)).unwrap());
            }
        }
        assert_eq!(notecard_matches(&card, "[abc]", 0, 64).unwrap(), want);
        let counted: usize = card
            .lines()
            .iter()
            .map(|stored| {
                ferroan_regex::match_count("[abc]", stored.trim_end_matches('\r')).unwrap()
            })
            .sum();
        assert_eq!(
            notecard_match_count(&card, "[abc]").unwrap(),
            counted.to_string()
        );

        // 40 `a`s and no `b`: `(a+)+b` backtracks over every split of the run and
        // never answers, so the walk runs until the card's deadline.
        let slow = Card::new(&"a".repeat(40));
        let before = walk_hits("region.notecard-walk-timeout");
        let started = std::time::Instant::now();
        let error = notecard_matches(&slow, "(a+)+b", 0, 64)
            .expect_err("the card's deadline must stop the walk");
        let elapsed = started.elapsed();
        assert!(
            matches!(&error, ferroan_regex::MatchError::Timeout { message }
                if message.starts_with("The Regex engine has timed out")),
            "{error:?} is not a timeout"
        );
        assert!(
            elapsed.as_millis() >= 250,
            "the walk returned in {elapsed:?}, inside the 250 ms bound"
        );
        assert!(
            walk_hits("region.notecard-walk-timeout") > before,
            "the timeout did not report the region's walk id"
        );
    }
}

// ── The Q537 notecard write ───────────────────────────────────────────────
//
// Ferroan's own code under the MIT line the file header carries; the Halcyon
// port notice above covers the read side above this line. The sources this
// section follows are cited in its docs and in NOTICE.md's Q537 entry:
// `OSSL_Api.cs` 2239-2256 with its `SaveNotecard` 2268-2317,
// `LSLSystemAPI.cs` 12213-12227 with its `OsslSaveNotecard` 12235-12281 and
// `SceneObjectPartInventory.cs` 1011-1024 and 1072-1108 at Pin10 — and none
// of them is copied. The section's original module docs follow as comments.

// The notecard write (Q537, P4.G19.3): the text and the item `osMakeNotecard`
// stores, as pure pieces the frame's handler composes.
//
// The pin's body is `OSSL_Api.cs` 2239-2256 at Pin10 `7dbaf74dd6` (the
// YEngine face) and `LSLSystemAPI.cs` 12213-12227 with its
// `OsslSaveNotecard` helper at 12235-12281 (the Phlox face the oracle runs);
// both build the same asset and the same task-inventory item, and the
// inventory's own rules are `SceneObjectPartInventory.cs` 1011-1024
// (`FindAvailableInventoryName`) and 1072-1108 (`AddInventoryItem`). This
// module holds the parts that carry no scene state:
//
// - [`notecard_asset_data`]: the asset's bytes — the Linden text v2 header
//   with the text's byte length, the text cut to 65,536 bytes by the pin's
//   `osUTF8` conversion ([`ferroan_scripting::string_to_bytes_no_term`]),
//   and the closing brace.
// - [`list_body`]: the list form's text — every item's LSL string and a
//   newline, the pin's `StringBuilder` loop.
// - [`list_item_string`]: one list item's LSL string, the pin's
//   `GetLSLStringItem` (Phlox, `LSLList.cs` 437-464) — which the parity
//   test (`Tests/InWorldz.Phlox.Tests/OsMakeNotecardTests.cs`) shows the
//   YEngine face's `GetStringItem` (`LSL_Types.cs` 968-978) answers the same
//   text for, its `LSLFloat`, `Vector3` and `Quaternion` spell six decimals
//   too (`LSL_Types.cs` 178-182, 694-698, 3180-3183).
// - [`find_available_name`]: the inventory's next-free-name rule, a name
//   already in the prim taking `"name 1"` through `"name 255"` and nothing
//   past that.
//
// The item's write into the part is
// [`StoredScene::add_notecard_item`](crate::stored_scene::StoredScene),
// the asset's store hands off to the region's worker as [`NotecardAsset`],
// and the frame's handler in `frame.rs` composes the three under the pin's
// gate test.
//
// [`StoredScene::add_notecard_item`]: crate::stored_scene::StoredScene

// The write side's asset type number is [`ASSET_TYPE_NOTECARD`] the reads
// above define — `AssetType.Notecard` (libopenmetaverse
// `OpenMetaverse.Types/Enums.cs` 73 at a3596616): the type the pin's
// `SaveNotecard` stamps on the asset (`OSSL_Api.cs` 2271) and on the item's
// `Type` column (2295), as an `sbyte` on the asset and an `int` on the item.

/// `InventoryType.Notecard` (the same file, 210): the item's `InvType`
/// (`OSSL_Api.cs` 2296).
pub const INV_TYPE_NOTECARD: i32 = 7;

/// The description both pin bodies pass to `SaveNotecard`
/// (`OSSL_Api.cs` 2242 and 2254, `LSLSystemAPI.cs` 12216 and 12226): the
/// asset's and the item's description alike.
pub const NOTECARD_DESCRIPTION: &str = "Script generated notecard";

/// The byte cap the pin's `osUTF8` conversion cuts the text to
/// (`OSSL_Api.cs` 2276, `LSLSystemAPI.cs` 12244): 65,536 bytes, cut at a
/// character boundary, the string stopping at its first NUL. The cap is the
/// pin's own and not a Ferroan bound; the bounds this row adds are the
/// engine's argument budgets the bridge already charges and the asset queue's
/// depth ([`crate::frame`]'s notecard inbox, reported as the region's
/// `region.notecard-assets` limit).
pub const NOTECARD_TEXT_BYTES: usize = 65_536;

/// The header the pin appends before the text's length
/// (`OSSL_Api.cs` 2279, `LSLSystemAPI.cs` 12247): the literal the two
/// `AppendASCII` calls write, up to and including the words the decimal
/// length follows.
const HEADER: &[u8] =
    b"Linden text version 2\n{\nLLEmbeddedItems version 1\n{\ncount 0\n}\nText length ";

/// The suffix the next-free-name scan starts at (`SceneObjectPartInventory.cs`
/// 1017: `int suffix=1`).
const NAME_SUFFIX_FIRST: i32 = 1;

/// The suffix the next-free-name scan stops below (1018: `while (suffix <
/// 256)`), so `"name 255"` is the last name it tries.
const NAME_SUFFIX_LAST: i32 = 255;

/// The asset the frame queues for the region's store worker, one per admitted
/// `osMakeNotecard`. The pin stores it inside the deferred call
/// (`World.AssetService.Store`, `OSSL_Api.cs` 2286); Ferroan's frame thread
/// does no I/O (D6), so the store is the region worker's job and the item
/// lands here either way — the pin ignores the store's answer too, and a
/// store that fails leaves the item pointing at an asset the service never
/// took, as the pin's outage does (`take_drive.rs` records the same shape).
#[derive(Clone, Debug)]
pub struct NotecardAsset {
    /// The asset's id, `UUID.Random()` (`OSSL_Api.cs` 2271).
    pub id: Uuid,
    /// The requested name — the asset keeps the name the call asked for even
    /// when the item took a `"name 1"` one (`SceneObjectPartInventory.cs`
    /// 1074 renames the item only, after the asset is built).
    pub name: String,
    /// [`NOTECARD_DESCRIPTION`].
    pub description: String,
    /// The asset's creator: the script's part owner's id as text
    /// (`OSSL_Api.cs` 2271, the `AssetBase` constructor's `creatorID`).
    pub creator_id: String,
    /// [`ASSET_TYPE_NOTECARD`] as the asset service's `sbyte`.
    pub type_code: i8,
    /// The asset's bytes, [`notecard_asset_data`]'s result.
    pub data: Vec<u8>,
}

/// The spec the frame's handler hands the stored scene's write: the item the
/// call creates, minus the fields the part itself answers.
#[derive(Clone, Debug)]
pub struct NotecardSpec {
    /// The asset's id, which the item's `AssetID` references.
    pub asset_id: Uuid,
    /// The requested name; the write resolves it to the part's next free one.
    pub name: String,
    /// [`NOTECARD_DESCRIPTION`].
    pub description: String,
    /// `(uint)Util.UnixTimeSinceEpoch()` (`OSSL_Api.cs` 2292).
    pub creation_date: u32,
}

/// What the stored scene's write landed: the item's own id and final name,
/// and the part's owner and group the item and the asset carry.
#[derive(Clone, Debug)]
pub struct AddedNotecard {
    /// The item's id, `UUID.Random()` through `ResetIDs`
    /// (`TaskInventoryItem.cs` 163-169).
    pub item_id: Uuid,
    /// The name the item took: the requested one or its next free `"name 1"`
    /// through `"name 255"`.
    pub name: String,
    /// The part's owner (`m_host.OwnerID`): the item's owner and creator and
    /// the asset's creator key.
    pub owner_id: Uuid,
    /// The part's group (`m_host.GroupID`): the item's group.
    pub group_id: Uuid,
}

/// The asset's bytes for one notecard body: the pin's `osUTF8`/`osUTF8Slice`
/// build (`OSSL_Api.cs` 2276-2286) — the header, the text's cut byte length
/// in decimal, a newline, the text cut to [`NOTECARD_TEXT_BYTES`], and the
/// closing brace. `body` is the full text the pin hands `SaveNotecard`: the
/// string form's contents plus a newline, or the list form's joined items.
pub fn notecard_asset_data(body: &[u8]) -> Vec<u8> {
    let cut = ferroan_scripting::string_to_bytes_no_term(body, NOTECARD_TEXT_BYTES);
    let mut out = Vec::with_capacity(HEADER.len() + cut.len() + 32);
    out.extend_from_slice(HEADER);
    out.extend_from_slice(cut.len().to_string().as_bytes());
    out.push(b'\n');
    out.extend_from_slice(&cut);
    out.push(b'}');
    out
}

/// The list form's text: every item's LSL string and a newline
/// (`OSSL_Api.cs` 2251-2252, `LSLSystemAPI.cs` 12224-12225), the empty list
/// the empty text.
pub fn list_body(items: &[ListValue]) -> Vec<u8> {
    let mut out = Vec::new();
    for item in items {
        out.extend_from_slice(&list_item_string(item));
        out.push(b'\n');
    }
    out
}

/// One list item's LSL string, the pin's `GetLSLStringItem`
/// (`InWorldz.Phlox/Types/LSLList.cs` 437-464): a string or a key as it is —
/// the engine's bytes, the units a .NET string holds between the two calls
/// and an unpaired surrogate's three-byte UTF-8-style encoding included, so
/// the `osUTF8` cut walks the same units the pin's walk does — a float and a
/// vector and a rotation at six fixed decimals
/// (`Util.Encoding.FloatToStringWith6FractionalDigits` and its two tuple
/// siblings, `Encoding.cs` 151-165), an integer and a nested list by their
/// own `ToString` (`LSLList.cs` 212-225 for the nested list's, whose string
/// members keep their units through [`nested_list_string`]). The YEngine
/// face's `GetStringItem` (`LSL_Types.cs` 968-978) answers the same text for
/// these shapes — its `LSLFloat`, `Vector3` and `Quaternion` spell six
/// decimals too (`LSL_Types.cs` 178-182, 694-698, 3180-3183), and the pin's
/// parity test (`Tests/InWorldz.Phlox.Tests/OsMakeNotecardTests.cs`,
/// `PhloxWritesTheSameNotecardAsTheOsslImplementation`) compares the two
/// engines' stored bytes over exactly those cases.
pub fn list_item_string(value: &ListValue) -> Vec<u8> {
    match value {
        ListValue::Text(text) | ListValue::Key(text) => text.clone(),
        ListValue::Int(value) => value.to_string().into_bytes(),
        ListValue::Float(value) => fixed_six(*value).into_bytes(),
        ListValue::Vector(components) => tuple_string(components),
        ListValue::Rotation(components) => tuple_string(components),
        // A nested list is the pin's `LSLList.ToString` fall-through:
        // brackets and its members' own `ToString`, comma-joined — and the
        // join is the pin's `StringBuilder` over the members' own units, so
        // a string or key member contributes the engine's bytes as they are
        // and the `osUTF8` walk sees the same units the pin's walk sees. The
        // engine's LSL lists hold no null element (`scene.rs`'s
        // `ListValue::Null` is the round trip's honesty), so the null arm
        // has no pin behaviour to match; it answers the empty text, and no
        // recorded call reaches it.
        ListValue::List(items) => nested_list_string(items),
        ListValue::Null => Vec::new(),
    }
}

/// The pin's `FindAvailableInventoryName`
/// (`SceneObjectPartInventory.cs` 1011-1024): the name when the prim does
/// not hold it, otherwise the next free `"name 1"` through `"name 255"`, and
/// `None` for either "" the pin answers and its `AddInventoryItem` then
/// refuses without adding (`1074-1076`: `if (name.Length == 0) return;`) —
/// an empty request the prim does not hold, which the pin answers as it is,
/// and the exhausted scan. An empty request the prim does hold takes
/// `" 1"` through `" 255"` like any other name, as the pin's suffix scan
/// does. The name test is the inventory's own exact match
/// (`InventoryContainsName`, 990-1003). The prim's names arrive as an
/// iterator so the scan collects them once and the caller decides what
/// counts as held.
pub fn find_available_name<'a>(names: impl Iterator<Item = &'a str>, name: &str) -> Option<String> {
    let held: Vec<&str> = names.collect();
    if !held.contains(&name) {
        // The pin answers the empty request as it is and its single
        // `name.Length == 0` check refuses it; `None` carries that refusal
        // so no item lands while the stored asset stays orphaned, as the
        // pin's does.
        if name.is_empty() {
            return None;
        }
        return Some(name.to_string());
    }
    for suffix in NAME_SUFFIX_FIRST..=NAME_SUFFIX_LAST {
        let candidate = format!("{name} {suffix}");
        if !held.contains(&candidate.as_str()) {
            return Some(candidate);
        }
    }
    None
}

/// One f32 as the pin's `Fixed(value, "F6")` prints it
/// (`Encoding.cs` 128-133): the value widened to a double — exact, and what
/// keeps a float's own seven-digit spelling out of the decimal — formatted
/// by .NET's fixed-six-decimals rule, and then Halcyon's rule that a value
/// rounding to all zeros has no sign (`-0.000000` prints `0.000000`;
/// `-Infinity` keeps its sign, the digit set the rule scans carrying `I` and
/// `N`).
///
/// The fixed rendering is [`ferroan_format`]'s, the port of .NET 10's number
/// formatting `tools/format-oracle` verifies; the non-finite spellings are
/// the invariant culture's own, measured on .NET 10.0.114
/// (`double.PositiveInfinity.ToString("F6", invariant)` is `Infinity`), which
/// the port's `∞` convention does not carry on this path. The two engines'
/// agreement on the rounding was measured at the ties the rule can reach:
/// `0.0078125` (2^-7, an exact tie at the sixth decimal) prints `0.007812`
/// on both.
fn fixed_six(value: f32) -> String {
    let wide = f64::from(value);
    let text = if wide.is_nan() {
        "NaN".to_string()
    } else if wide.is_infinite() {
        if wide.is_sign_negative() {
            "-Infinity".to_string()
        } else {
            "Infinity".to_string()
        }
    } else {
        render_fixed_six(wide)
    };
    if text.len() > 1
        && text.starts_with('-')
        && !text.contains(['1', '2', '3', '4', '5', '6', '7', '8', '9', 'I', 'N'])
    {
        text[1..].to_string()
    } else {
        text
    }
}

/// One finite double through the ported .NET fixed-six-decimals rule, the
/// constant `{0:F6}` pattern parsed once behind the same `OnceLock` shape
/// `wind_volumes.rs` gives the console's `0.##`, the fallback keeping a
/// future regression in the log instead of panicking or printing the wrong
/// text.
fn render_fixed_six(value: f64) -> String {
    use std::sync::OnceLock;
    static PARSED: OnceLock<Option<ferroan_format::Parsed>> = OnceLock::new();
    let Some(parsed) = PARSED.get_or_init(|| ferroan_format::parse(Some("{0:F6}")).ok()) else {
        tracing::error!("ferroan-scene: the constant \"{{0:F6}}\" format failed to parse");
        return format!("{value:.6}");
    };
    match ferroan_format::render(parsed, &[ferroan_format::Value::Float(value)]) {
        Ok(text) => text,
        Err(error) => {
            tracing::error!("ferroan-scene: a float argument failed to render: {error}");
            format!("{value:.6}")
        }
    }
}

/// One vector or rotation as the pin's tuple sibling prints it
/// (`Encoding.cs` 151-160): `<` the components at six decimals joined with
/// `", "` and `>`.
fn tuple_string(components: &[f32]) -> Vec<u8> {
    let parts: Vec<String> = components
        .iter()
        .map(|component| fixed_six(*component))
        .collect();
    format!("<{}>", parts.join(", ")).into_bytes()
}

/// A nested list as the pin's `LSLList.ToString` prints it
/// (`InWorldz.Phlox/Types/LSLList.cs` 212-225): `[`, the members' own
/// `ToString` joined with `,` and `]`. The members spell the way C#'s
/// default `ToString` does — a string as it is, an integer in decimal, a
/// float at its shortest round-trip spelling — not the six-decimal forms the
/// top-level conversion uses, because the fall-through reaches `ToString`
/// and not the `Encoding` helpers.
///
/// The join is the pin's `StringBuilder` over the members' own units, and a
/// string or key member contributes the engine's bytes as they are — the
/// same route [`list_item_string`] takes for a top-level string. The pin's
/// .NET string holds every unit its member was built with, an unpaired
/// surrogate's three-byte UTF-8-style encoding included (`strings.rs`'s
/// `units` and `bytes` carry it between the two calls), and `ToString`
/// appends those units as they are (460-462's fall-through). The
/// `osUTF8` walk that cuts the joined body then sees the units and applies
/// its own rule to them — a lone high surrogate consumes the unit after it,
/// the join comma in the two-member shape, and writes nothing for either
/// (the pin's two walks, `UtilsConversions.cs` 2477-2490 and 2070-2082,
/// measured on the pin's compiled assemblies in docs/found/Q537.md). A lossy decode here would rewrite the
/// triple into replacement characters before the walk and keep the comma
/// the pin loses; the review round's fix put the bytes through instead.
///
/// .NET spells a float whose shortest spelling's exponent leaves [-4, +8]
/// with an exponent — `1E+20` for the float nearest 1e20 — where Rust's
/// `Display` writes the digits out, and inside that range the two agree on
/// every value except an exact tie between two equal-length shortest
/// spellings, where .NET keeps the even last digit and Rust steps away from
/// zero (`176071.125` reads `176071.12` there and `176071.13` here). No
/// recorded call reaches either difference, and docs/found/Q537.md records
/// both, measured. The non-finite spellings are .NET's en-US words (`∞`,
/// `-∞`, `NaN`) on every member — the scalar float and each tuple component
/// alike — which Rust's `Display` does not carry; the six-decimal path's
/// `Infinity` words belong to [`fixed_six`]'s invariant path alone
/// ([`float_shortest`]).
fn nested_list_string(items: &[ListValue]) -> Vec<u8> {
    let mut out = Vec::new();
    out.push(b'[');
    for (index, item) in items.iter().enumerate() {
        if index > 0 {
            out.push(b',');
        }
        out.extend_from_slice(&shortest_string(item));
    }
    out.push(b']');
    out
}

/// One nested member's C# `ToString` as the bytes the engine holds it in:
/// the shapes the engine's lists hold, a string or key member as its own
/// bytes so the walk sees the units they carry, the numbers at their
/// spellings.
fn shortest_string(value: &ListValue) -> Vec<u8> {
    match value {
        ListValue::Text(text) | ListValue::Key(text) => text.clone(),
        ListValue::Int(value) => value.to_string().into_bytes(),
        ListValue::Float(value) => float_shortest(*value).into_bytes(),
        ListValue::Vector(components) => tuple_shortest(components).into_bytes(),
        ListValue::Rotation(components) => tuple_shortest(components).into_bytes(),
        ListValue::List(items) => nested_list_string(items),
        ListValue::Null => Vec::new(),
    }
}

/// One nested float as C#'s `float.ToString()` writes it under the culture
/// the pin's nested paths run in: the shortest round-trip spelling for a
/// finite value, and .NET's en-US non-finite words — `NaN`, `-∞`, `∞` —
/// where Rust's `Display` writes `NaN`, `-inf`, `inf`. Both nested float
/// paths run under en-US at the pin: the scalar member's own `ToString`
/// (`LSLList.cs` 212-225's `Append` fall-through) reads the current
/// culture, which the server sets to en-US (`Culture.cs` 84 and 99-107,
/// `ProcessSetupOptions.cs` 18-19 with `ProcessSetupService.cs` 31-35) and
/// the oracle forces (`tools/script-oracle/Program.cs` 63-64); the tuple
/// members' `OpenMetaverse.Types` overrides pass en-US themselves, each
/// component through `float.ToString(Utils.EnUsCulture)` (`Vector3.cs`
/// 1466-1477 and `Quaternion.cs` 1350-1363 at libomv `a3596616c`, the
/// culture at `Utils.cs` 52-53). Measured on .NET 10.0.114 on this host:
/// the en-US `NumberFormatInfo` carries `∞` and `-∞` (U+221E) where the
/// invariant carries `Infinity` and `-Infinity`, and every NaN reads `NaN`
/// whatever its sign. Ferroan's own `ferroan-format` already carries the
/// en-US words (`number.rs`'s convention: "Infinity is `∞`"). The
/// top-level six-decimal path is the pin's own invariant path —
/// `Encoding.Fixed` passes `CultureInfo.InvariantCulture` and its comment
/// names the words — so [`fixed_six`] keeps `Infinity` there and the two
/// paths do not share spellings by accident.
fn float_shortest(value: f32) -> String {
    if value.is_nan() {
        "NaN".to_string()
    } else if value.is_infinite() {
        if value < 0.0 {
            "-∞".to_string()
        } else {
            "∞".to_string()
        }
    } else {
        value.to_string()
    }
}

/// One nested vector or rotation member's C# `ToString`: the components at
/// their shortest round-trip spelling in `<a, b, c>` brackets, the shapes
/// `OpenMetaverse.Types`' `Vector3` and `Quaternion` overrides write — each
/// component through [`float_shortest`], the overrides spelling a non-finite
/// component the way `float.ToString` does.
fn tuple_shortest(components: &[f32]) -> String {
    let parts: Vec<String> = components
        .iter()
        .map(|component| float_shortest(*component))
        .collect();
    format!("<{}>", parts.join(", "))
}

#[cfg(test)]
mod write_tests {
    use super::*;

    #[test]
    fn the_string_form_text_is_the_contents_and_a_newline_under_the_header() {
        // The pin test's own expected build: header, byte length, text,
        // brace (OsMakeNotecardTests.cs `Expected`).
        let data = notecard_asset_data(b"hello\nworld\n");
        assert_eq!(
            data,
            b"Linden text version 2\n{\nLLEmbeddedItems version 1\n{\ncount 0\n}\nText length 12\nhello\nworld\n}"
        );
    }

    #[test]
    fn the_header_counts_bytes_not_characters() {
        // "café 日本\n" is 13 bytes over 8 characters: the header carries 13.
        let data = notecard_asset_data("café 日本\n".as_bytes());
        let text = String::from_utf8_lossy(&data);
        assert!(text.contains("Text length 13\ncafé 日本\n}"), "{text}");
    }

    #[test]
    fn the_empty_body_is_the_header_over_zero() {
        let data = notecard_asset_data(b"");
        assert_eq!(
            data,
            b"Linden text version 2\n{\nLLEmbeddedItems version 1\n{\ncount 0\n}\nText length 0\n}"
        );
    }

    #[test]
    fn the_cut_stops_at_a_character_boundary_not_mid_character() {
        // 21,846 three-byte characters are 65,538 bytes; the cap keeps
        // 21,845 of them (65,535 bytes) and the 21,846th whole one out —
        // the pin's count walk breaks before adding a unit that does not
        // fit (UtilsConversions.cs 2448-2500).
        let body = "日".repeat(21_846);
        let cut = ferroan_scripting::string_to_bytes_no_term(body.as_bytes(), NOTECARD_TEXT_BYTES);
        assert_eq!(cut.len(), 65_535);
        assert_eq!(cut.len() % 3, 0);
        // The last character is whole: the run ends on the character's
        // third byte, not a lead byte or a continuation.
        assert!(cut.ends_with("日".as_bytes()));
        let data = notecard_asset_data(body.as_bytes());
        assert!(String::from_utf8_lossy(&data).contains("Text length 65535\n"));
    }

    #[test]
    fn the_cut_stops_at_the_first_nul() {
        // The pin's walks break at the NUL unit in both the count and the
        // encode (UtilsConversions.cs 2046 and 2461).
        let cut = ferroan_scripting::string_to_bytes_no_term(b"ab\0cd", 65_536);
        assert_eq!(cut, b"ab");
    }

    #[test]
    fn a_lone_surrogate_writes_no_bytes_and_a_high_one_consumes_its_next() {
        // The engine carries an unpaired unit as its three-byte UTF-8-style
        // encoding (strings.rs `units`); the pin's walk skips a lone low
        // unit and consumes a lone high unit with the unit after it, writing
        // neither (UtilsConversions.cs 2476-2489).
        let lone_low = [0xED, 0xB0, 0x80]; // U+DC00, a lone low surrogate
        let cut = ferroan_scripting::string_to_bytes_no_term(&lone_low, 65_536);
        assert!(cut.is_empty(), "{cut:?}");
        // A lone high followed by a non-surrogate: the pin consumes the
        // unit after it and writes nothing for either, so a string ending
        // there counts nothing at all and the conversion answers empty
        // (UtilsConversions.cs 2482-2484 and 2023-2024).
        let lone_high = [0xED, 0xA0, 0x80]; // U+D800
        let mut body = lone_high.to_vec();
        body.push(b'x');
        let cut = ferroan_scripting::string_to_bytes_no_term(&body, 65_536);
        assert!(cut.is_empty(), "{cut:?}");
        // A lone high at the string's end stops the walk.
        let cut = ferroan_scripting::string_to_bytes_no_term(&lone_high, 65_536);
        assert!(cut.is_empty(), "{cut:?}");
        // With four or more bytes still counted after it, the walk resumes
        // past the consumed units: the pin's encode walk passes its
        // four-byte budget check at the high unit and writes the run on
        // (UtilsConversions.cs 2070-2082), and so does this port. The one
        // shape the two walks of the pin disagree on — a lone high with
        // one to three bytes counted after it, where the encode walk breaks
        // and the counted tail lands as NUL padding — docs/found/Q537.md
        // records; no LSL source text reaches it.
        let mut body = b"abcd".to_vec();
        body.extend_from_slice(&lone_high);
        body.extend_from_slice(&lone_high);
        body.extend_from_slice(b"xyzw");
        let cut = ferroan_scripting::string_to_bytes_no_term(&body, 65_536);
        assert_eq!(cut, b"abcdxyzw");
    }

    #[test]
    fn a_surrogate_pair_writes_its_four_bytes() {
        // U+1F600 as the engine's bytes: the pair's standard four-byte
        // UTF-8, counted as four.
        let pair = "😀".as_bytes().to_vec();
        assert_eq!(pair.len(), 4);
        let cut = ferroan_scripting::string_to_bytes_no_term(&pair, 65_536);
        assert_eq!(cut, pair);
        // The pair straddling the cap stays whole: four bytes that do not
        // fit leave the text.
        let mut body = vec![b'a'; 65_534];
        body.extend_from_slice(&pair);
        let cut = ferroan_scripting::string_to_bytes_no_term(&body, 65_536);
        assert_eq!(cut.len(), 65_534);
    }

    #[test]
    fn the_list_form_writes_each_item_on_its_own_line() {
        // The pin test's list case: ["first", "second line", ""].
        let items = vec![
            ListValue::Text(b"first".to_vec()),
            ListValue::Text(b"second line".to_vec()),
            ListValue::Text(Vec::new()),
        ];
        assert_eq!(list_body(&items), b"first\nsecond line\n\n");
        assert!(list_body(&[]).is_empty());
    }

    #[test]
    fn the_mixed_list_spells_the_pin_s_own_formats() {
        // The parity case's elements: the strings as they are, the integers
        // in decimal, the float and the tuples at six decimals, the key as
        // its text (OsMakeNotecardTests.cs `ParityCalls`).
        let items = vec![
            ListValue::Text(b"a".to_vec()),
            ListValue::Int(1),
            ListValue::Int(-2),
            ListValue::Float(2.5),
            ListValue::Vector([1.0, 2.0, 3.0]),
            ListValue::Rotation([0.0, 0.0, 0.0, 1.0]),
            ListValue::Key(b"00000000-0000-4000-8000-000000000001".to_vec()),
        ];
        assert_eq!(
            list_body(&items),
            b"a\n1\n-2\n2.500000\n<1.000000, 2.000000, 3.000000>\n<0.000000, 0.000000, 0.000000, 1.000000>\n00000000-0000-4000-8000-000000000001\n"
        );
    }

    #[test]
    fn a_negative_zero_float_prints_without_its_sign() {
        // Halcyon's rule (Encoding.cs 125-135): -0 prints as 0, while
        // -Infinity keeps its sign.
        assert_eq!(fixed_six(-0.0), "0.000000");
        assert_eq!(fixed_six(f32::NEG_INFINITY), "-Infinity");
        assert_eq!(fixed_six(f32::INFINITY), "Infinity");
        assert_eq!(fixed_six(f32::NAN), "NaN");
        assert_eq!(fixed_six(2.5), "2.500000");
    }

    #[test]
    fn the_available_name_is_the_bare_name_then_the_next_free_suffix() {
        let held = ["made", "made 1"];
        assert_eq!(
            find_available_name(held.iter().copied(), "made").as_deref(),
            Some("made 2")
        );
        assert_eq!(
            find_available_name(["other", "x"].into_iter(), "made").as_deref(),
            Some("made")
        );
        // The scan stops below 256: with "made" through "made 255" held,
        // nothing is available and the pin's AddInventoryItem adds nothing.
        let full: Vec<String> = std::iter::once("made".to_string())
            .chain((1..=255).map(|suffix| format!("made {suffix}")))
            .collect();
        assert_eq!(
            find_available_name(full.iter().map(String::as_str), "made"),
            None
        );
        // "made 255" free with 1..254 held takes it: the last suffix the
        // pin tries.
        let nearly: Vec<String> = std::iter::once("made".to_string())
            .chain((1..=254).map(|suffix| format!("made {suffix}")))
            .collect();
        assert_eq!(
            find_available_name(nearly.iter().map(String::as_str), "made").as_deref(),
            Some("made 255")
        );
        // An empty request the prim does not hold: the pin answers "" and
        // AddInventoryItem's single `name.Length == 0` check (1074-1076)
        // refuses it — no name, so no item, the exhausted scan's own
        // refusal.
        assert_eq!(find_available_name(["other"].into_iter(), ""), None);
        // An empty request the prim does hold takes the suffix scan like
        // any name: " 1" is String.Format("{0} {1}", "", 1).
        assert_eq!(
            find_available_name(["", "x"].into_iter(), "").as_deref(),
            Some(" 1")
        );
    }

    #[test]
    fn a_nested_list_prints_the_pin_s_bracket_form() {
        // LSLList.ToString: brackets, members comma-joined, the members'
        // own ToString (LSLList.cs 212-225).
        let items = [ListValue::List(vec![
            ListValue::Text(b"a".to_vec()),
            ListValue::Int(2),
            ListValue::Float(2.5),
        ])];
        assert_eq!(list_item_string(&items[0]), b"[a,2,2.5]");
    }

    #[test]
    fn a_nested_non_finite_float_prints_the_net_spelling() {
        // The pin's nested scalar member reads the current culture — en-US
        // at the server and the oracle alike — and .NET 10's en-US writes
        // ∞/-∞ where Rust's Display writes inf; every NaN reads NaN
        // whatever its sign (measured on .NET 10.0.114, docs/found/Q537.md).
        let items = [ListValue::List(vec![
            ListValue::Float(f32::INFINITY),
            ListValue::Float(f32::NEG_INFINITY),
            ListValue::Float(f32::NAN),
        ])];
        assert_eq!(list_item_string(&items[0]), "[∞,-∞,NaN]".as_bytes());
    }

    #[test]
    fn a_nested_non_finite_tuple_component_prints_the_net_spelling() {
        // The pin's Vector3 and Quaternion ToString overrides spell every
        // component through float.ToString(Utils.EnUsCulture) (Vector3.cs
        // 1466-1477 and Quaternion.cs 1350-1363 at libomv a3596616c), so a
        // nested vector or rotation member carries the en-US ∞/-∞/NaN where
        // Rust's Display writes inf; the components route through the same
        // helper the scalar member uses.
        let items = [ListValue::List(vec![
            ListValue::Vector([f32::INFINITY, f32::NEG_INFINITY, f32::NAN]),
            ListValue::Rotation([f32::NAN, f32::INFINITY, 0.0, 2.5]),
        ])];
        assert_eq!(
            list_item_string(&items[0]),
            "[<∞, -∞, NaN>,<NaN, ∞, 0, 2.5>]".as_bytes()
        );
    }

    #[test]
    fn a_nested_high_surrogate_consumes_the_join_comma_the_pin_loses() {
        // The review FIX's shape, measured on the pin's own compiled
        // assemblies (docs/found/Q537.md's probe round): a nested member's
        // text and key ride as the engine's bytes, so the osUTF8 walk sees
        // the lone high surrogate's triple and consumes the unit after it —
        // the join comma — writing nothing for either
        // (UtilsConversions.cs 2483-2485 and 2079-2082). A lossy decode here rewrote the
        // triple into replacement characters before the walk and kept the
        // comma the pin loses. With four or more counted bytes behind the
        // surrogate the two walks agree and the pin's card is what Ferroan
        // writes: `[bc]` + the newline for the two-member shape (the pin's
        // cut 5b 62 63 5d 0a) and `[bcde]` + the newline for the four-member
        // one (5b 62 63 64 65 5d 0a).
        let lone_high = [0xED, 0xA0, 0x80u8]; // U+D800, the engine's bytes
        let items = [ListValue::List(vec![
            ListValue::Text(lone_high.to_vec()),
            ListValue::Text(b"bc".to_vec()),
        ])];
        // The join keeps the triple as the engine wrote it: the walk, not
        // the spelling, is where the units meet their rule.
        assert_eq!(list_item_string(&items[0]), b"[\xED\xA0\x80,bc]");
        // The top-level arm already took this route: a top-level member's
        // bytes ride as they are, the way the string form's own contents
        // ride through the frame's handler.
        assert_eq!(
            list_item_string(&ListValue::Text(lone_high.to_vec())),
            lone_high
        );
        let data = notecard_asset_data(&list_body(&items));
        assert_eq!(
            data,
            b"Linden text version 2\n{\nLLEmbeddedItems version 1\n{\ncount 0\n}\nText length 5\n[bc]\n}"
        );
        let items = [ListValue::List(vec![
            ListValue::Text(lone_high.to_vec()),
            ListValue::Text(b"bcde".to_vec()),
        ])];
        let data = notecard_asset_data(&list_body(&items));
        assert_eq!(
            data,
            b"Linden text version 2\n{\nLLEmbeddedItems version 1\n{\ncount 0\n}\nText length 7\n[bcde]\n}"
        );
        // The key arm takes the same route: a nested key's bytes ride as
        // they are, and the pin's card for the key-shaped shape is the same.
        let items = [ListValue::List(vec![
            ListValue::Key(lone_high.to_vec()),
            ListValue::Key(b"bc".to_vec()),
        ])];
        let data = notecard_asset_data(&list_body(&items));
        assert_eq!(
            data,
            b"Linden text version 2\n{\nLLEmbeddedItems version 1\n{\ncount 0\n}\nText length 5\n[bc]\n}"
        );
    }

    #[test]
    fn a_nested_high_surrogate_with_a_short_tail_lands_the_counted_bytes_as_tb382_records() {
        // The review's exact shape — nested [loneHigh, "b"] — is the TB382
        // class: three counted bytes follow the surrogate (b, the bracket,
        // the newline), so the pin's encode walk breaks at its
        // `dst > dstend4` test and the pin's card carries the NUL run
        // 5b 00 00 00 (measured on the pin's compiled assemblies,
        // docs/found/Q537.md). Ferroan's recorded decision (TB382) writes
        // the counted bytes over the pin's NULs at the pin's own array
        // length: `[b]` + the newline, 4 bytes — the comma consumed and the
        // brackets kept, the walk's rule the fix puts the units through.
        let items = [ListValue::List(vec![
            ListValue::Text(vec![0xED, 0xA0, 0x80]),
            ListValue::Text(b"b".to_vec()),
        ])];
        let data = notecard_asset_data(&list_body(&items));
        assert_eq!(
            data,
            b"Linden text version 2\n{\nLLEmbeddedItems version 1\n{\ncount 0\n}\nText length 4\n[b]\n}"
        );
    }

    #[test]
    fn a_nested_lone_low_surrogate_is_skipped_and_the_comma_stays() {
        // The pin skips a lone low surrogate and keeps the join comma
        // (UtilsConversions.cs 2479-2480's `continue`, measured: the cut
        // 5b 2c 62 5d 0a), so nested [loneLow, "b"] reads `[,b]` + the
        // newline at the pin and here alike.
        let items = [ListValue::List(vec![
            ListValue::Text(vec![0xED, 0xB0, 0x80]),
            ListValue::Text(b"b".to_vec()),
        ])];
        let data = notecard_asset_data(&list_body(&items));
        assert_eq!(
            data,
            b"Linden text version 2\n{\nLLEmbeddedItems version 1\n{\ncount 0\n}\nText length 5\n[,b]\n}"
        );
    }

    #[test]
    fn a_nested_surrogate_pair_is_kept_whole() {
        // The astral pair's standard four bytes ride through the raw-byte
        // route unchanged, as the pin's pair writes its four bytes (measured:
        // the cut 5b f09f9880 2c 62 5d 0a). The lossy decode never broke the
        // pair and neither does this; the test is the regression guard that
        // keeps it that way.
        let items = [ListValue::List(vec![
            ListValue::Text("😀".as_bytes().to_vec()),
            ListValue::Text(b"b".to_vec()),
        ])];
        let data = notecard_asset_data(&list_body(&items));
        assert_eq!(
            data,
            b"Linden text version 2\n{\nLLEmbeddedItems version 1\n{\ncount 0\n}\nText length 9\n[\xF0\x9F\x98\x80,b]\n}"
        );
    }
}
