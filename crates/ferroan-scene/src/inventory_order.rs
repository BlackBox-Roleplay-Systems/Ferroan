// Copyright (c) InWorldz Halcyon Developers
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
// The source file carries both grants this notice lists: the Halcyon and
// OpenSimulator contributor lines at LSLSystemAPI.cs 2-3 and the BSD-3-Clause
// grant of 9-36, the Halcyon text in licenses/Halcyon.txt and the
// OpenSimulator text in licenses/OpenSimulator-BSD-3-Clause.txt (NOTICE.md).
//
// Ported to Rust for Ferroan from
//   Source/Phlox.ScriptEngine/LSLSystemAPI.cs
//     (InvNameComparer 5385-5409 — the OrderLSL table 5388, CompareChars
//      5390-5397 and Compare 5399-5408 — with the two that call it,
//      SortedInventoryNames 5412-5425 and InventoryNameAt 5426-5430, and
//      llGetInventoryName 5373-5377 the function they order for)
//   at OpenSim-NGC/OpenSim-Tranquillity
//    7dbaf74dd6d4c520d31875b7e37a31fade29323a
// This file was changed: the table and the comparer's three rules are the
// pin's, reorganised into a place table built in a `const` from one byte
// literal, walked over UTF-16 code units as the pin's `string` indexer
// yields them — carrying the table's one non-ASCII exception, U+017F to
// 'S', in an arm — and sorted stably; all three changes are recorded below
// and in docs/found/Q447.md.
// Ferroan changes:
// Copyright (c) 2026 Ferroan contributors,
// SPDX-License-Identifier: MIT

//! The LSL inventory-name order (Q447, the G6.1 inventory-getters row).
//!
//! Halcyon's `InvNameComparer`, as the pin carries it at
//! `Source/Phlox.ScriptEngine/LSLSystemAPI.cs` 5385-5409 at Pin10
//! `7dbaf74dd6d4c520d31875b7e37a31fade29323a` — the comparer
//! `SortedInventoryNames` (5412-5425) sorts the task inventory's names with
//! before `InventoryNameAt` (5426-5430) indexes them for
//! `llGetInventoryName` (5373-5377). The order is the `OrderLSL` table below:
//! space, then the punctuation and digits, then the letters, then the last
//! punctuation; a character is compared by its place in that table after
//! upper-casing, characters the table does not hold sort after those it does,
//! two of them compare by the character itself, and a name sorts before a
//! longer one it begins.
//!
//! One divergence the port records rather than hides, unreachable from a
//! part's inventory in the recording and not observable through the row's
//! functions:
//!
//! - The pin's `List<string>.Sort` is .NET's unstable introsort, so two items
//!   whose names compare equal (`InvNameComparer.Compare` returns 0 for them,
//!   the pin's own comment noting Halcyon answered 1 and "a sort may not be
//!   given" that) may come out in either order. This port sorts stably and
//!   keeps the stored order of equal names. A part's inventory holds one item
//!   per name in SL's own model, and the recording names every item
//!   distinctly, so no recorded case reaches the difference; the by-name
//!   reads (`llGetInventoryType`, `llGetInventoryKey`, `llGetInventoryDesc`,
//!   `llGetInventoryCreator`, `llGetInventoryPermMask`) walk the inventory
//!   unsorted and answer the first match, which a duplicate name would make
//!   order-dependent on both sides the same way.
//!
//! The walk is over UTF-16 code units because the pin's is: `string`'s
//! indexer yields one unit and `name.Length` counts units, so an astral name
//! meets a Private Use name *below* it — U+1F600's high surrogate D83D is
//! less than U+E001's single unit, while the two code points compare the
//! other way. Both halves of an astral character's pair read -1 at the pin,
//! no more than any other out-of-table unit. [`unit_place`] carries the
//! table's one non-ASCII exception, U+017F (the long s) to 'S' at place 57,
//! measured by `tools/casemap-oracle` over the whole non-ASCII UTF-16
//! code-unit space at .NET 10.0.114; no supplementary code point is in that
//! space and none reaches the pin either, and the record of the scan and of
//! the row's first truncated probe is in docs/found/Q447.md.

use std::cmp::Ordering;

/// `OrderLSL` (`LSLSystemAPI.cs` 5388) as bytes: the table's characters in
/// order, each taking the next place — 69 of them, space and the punctuation
/// through `/`, the digits, the punctuation through `@`, `[` through `` ` ``,
/// the twenty-six letters, and `{|}~`. Spelled as a byte string so the table
/// below can be built in a `const`; the letters sit at their upper-case
/// place, so a lower-case character reads the same place through
/// `to_ascii_uppercase`.
const ORDER_LSL_BYTES: &[u8] =
    b" !\"#$%&'()*+,-./0123456789:;<=>?@[\\]^_`ABCDEFGHIJKLMNOPQRSTUVWXYZ{|}~";

/// The place of every ASCII character `OrderLSL` holds, after upper-casing,
/// or `None` where the pin's `OrderLSL.IndexOf` answers -1. Built once in a
/// `const` from [`ORDER_LSL_BYTES`], so it cannot drift from the literal.
const ORDER_LSL: [Option<u8>; 128] = {
    let mut table = [None; 128];
    let mut place = 0usize;
    while place < ORDER_LSL_BYTES.len() {
        table[ORDER_LSL_BYTES[place] as usize] = Some(place as u8);
        place += 1;
    }
    table
};

/// The place of one character in `OrderLSL` after upper-casing it, the pin's
/// `OrderLSL.IndexOf(char.ToUpperInvariant(c))` — `None` where the pin's
/// `IndexOf` answers -1.
///
/// The non-ASCII arm is measured, not reasoned. `char.ToUpperInvariant` at
/// .NET SDK 10.0.114 (runtime .NET 10.0.15) leaves 62,189 of the 65,408
/// non-ASCII UTF-16 code units alone and the 2,048 surrogates alone with
/// them, sends 1,170 to a non-ASCII character, and sends exactly **one** into
/// ASCII: U+017F (ſ, the long s), which .NET sends to 'S' — Unicode's own
/// simple upper-case mapping for that code point, place 57 in the table. The
/// characters a reading of the rule would have named are not among them:
/// U+0131 (ı) upper-cases to itself, U+00DF (ß) to itself and not to "SS",
/// and U+212A (K) to itself, so all three read -1 at the pin as they do here.
/// The scan is `tools/casemap-oracle`, which re-runs it over the unit space
/// the pin's `Compare` walks and compares the answers against a table
/// committed in the program; docs/found/Q447.md carries the recorded run.
///
/// No supplementary code point is in the space, and none reaches the pin
/// either: a `char` is one UTF-16 code unit, so an astral name arrives at
/// `name1[x]` as its surrogate pair and both halves read -1, as `unit_place`
/// answers for both. The row's first scratch probe walked code points and
/// cast with `(char)cp`, which truncates, so it measured each unit of the
/// sixteen supplementary planes again, printed the iteration counts
/// (1,089,981 / 19,890 / 17) as characters, and read 'ſ' re-measured sixteen
/// times as a mapping of the table. The port's answers do not move; the unit
/// walk is the pin's.
fn order_place(c: char) -> Option<u8> {
    if c.is_ascii() {
        // An ASCII character upper-cases to an ASCII character, so the cast
        // to the table's index is exact.
        ORDER_LSL[c.to_ascii_uppercase() as usize]
    } else {
        match c {
            '\u{017F}' => ORDER_LSL['S' as usize],
            _ => None,
        }
    }
}

/// The place of one UTF-16 code unit in `OrderLSL`, the pin's lookup read
/// over the unit `string`'s indexer yields. A surrogate is not a `char`, and
/// .NET's mapping leaves it alone, so `IndexOf` answers -1 for both halves
/// of an astral character's pair and this answers `None` for both.
fn unit_place(unit: u16) -> Option<u8> {
    match char::from_u32(u32::from(unit)) {
        Some(c) => order_place(c),
        None => None,
    }
}

/// `CompareChars` (5390-5397): two UTF-16 code units of the two names,
/// compared by their place in `OrderLSL` when the table holds both, by the
/// units themselves when it holds neither, and with the unit the table does
/// not hold sorting after the one it does. The pin's `c1 - c2` over two
/// `char`s has the same sign as this comparison over two `u16`s.
fn compare_units(c1: u16, c2: u16) -> Ordering {
    let (v1, v2) = (unit_place(c1), unit_place(c2));
    match (v1, v2) {
        (Some(a), Some(b)) => a.cmp(&b),
        (None, None) => c1.cmp(&c2),
        (None, Some(_)) => Ordering::Greater,
        (Some(_), None) => Ordering::Less,
    }
}

/// `InvNameComparer.Compare` (5399-5408): two inventory names in the LSL
/// order — unit by unit over the shorter name's length, then the shorter
/// name's length against the longer's, so a name sorts before a longer one
/// it begins. Equal names compare equal.
///
/// The walk is over UTF-16 code units because the pin's is: its `name1[x]`
/// is a `char`, one unit, and its `min(name1.Length, name2.Length)` counts
/// units. Two iterators exhaust together exactly when the two names carry
/// the same unit count, so the arms below are the pin's loop over its
/// minimum length followed by `name1.Length.CompareTo(name2.Length)`.
#[must_use]
pub(crate) fn lsl_name_order(name1: &str, name2: &str) -> Ordering {
    let mut left = name1.encode_utf16();
    let mut right = name2.encode_utf16();
    loop {
        match (left.next(), right.next()) {
            (Some(c1), Some(c2)) => {
                let cmp = compare_units(c1, c2);
                if cmp != Ordering::Equal {
                    return cmp;
                }
            }
            // One name ran out of units: the shorter sorts before the longer
            // (5407), and two that ended together are equal.
            (Some(_), None) => return Ordering::Greater,
            (None, Some(_)) => return Ordering::Less,
            (None, None) => return Ordering::Equal,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The table holds the pin's 69 characters, space at 0 and `~` at 68,
    /// the letters at 39 through 64 and the digits at 16 through 25 — the
    /// places the pin's literal spells, read off the built table.
    #[test]
    fn order_table_holds_the_pins_characters_in_place() {
        assert_eq!(ORDER_LSL_BYTES.len(), 69, "the literal holds 69 bytes");
        let held = ORDER_LSL.iter().filter(|place| place.is_some()).count();
        assert_eq!(held, 69, "the table holds {} places", held);
        assert_eq!(order_place(' '), Some(0), "space is first");
        assert_eq!(order_place('!'), Some(1), "! is second");
        assert_eq!(order_place('/'), Some(15), "/ ends the first run");
        assert_eq!(order_place('0'), Some(16), "0 starts the digits");
        assert_eq!(order_place('9'), Some(25), "9 ends the digits");
        assert_eq!(order_place('@'), Some(32), "@ ends the punctuation");
        assert_eq!(order_place('['), Some(33), "[ starts the bracket run");
        assert_eq!(order_place('`'), Some(38), "` ends the bracket run");
        assert_eq!(order_place('A'), Some(39), "A starts the letters");
        assert_eq!(order_place('a'), Some(39), "a upper-cases to A's place");
        assert_eq!(order_place('Z'), Some(64), "Z ends the letters");
        assert_eq!(order_place('{'), Some(65), "the brace opens the last run");
        assert_eq!(order_place('~'), Some(68), "~ is last");
        // Characters the table does not hold: the non-ASCII and the controls
        // outside the printable run.
        assert_eq!(order_place('é'), None, "a non-ASCII character is out");
        assert_eq!(order_place('ß'), None, "sharp s is out");
        assert_eq!(order_place('\t'), None, "tab is out");
        assert_eq!(order_place('\0'), None, "nul is out");
    }

    /// The one non-ASCII character the pin's `char.ToUpperInvariant` sends
    /// into the table, and the three a reading of the rule would have named
    /// but the whole-space measurement at .NET 10.0.114 does not: ſ
    /// (U+017F) reads 'S's place 57, while ı (U+0131), ß (U+00DF) and the
    /// Kelvin sign (U+212A) each upper-case to themselves and read -1 here as
    /// at the pin. The last assertion is the one that fails without the arm:
    /// the long s then reads `None` and sorts after `zz` and after `é` alike.
    #[test]
    fn the_long_s_reads_the_pins_place_and_the_others_do_not() {
        assert_eq!(ORDER_LSL['S' as usize], Some(57), "the table holds S at 57");
        assert_eq!(
            order_place('\u{017F}'),
            Some(57),
            "the long s reads S's place"
        );
        assert_eq!(
            order_place('\u{0131}'),
            None,
            "the dotless i upper-cases to itself"
        );
        assert_eq!(
            order_place('\u{00DF}'),
            None,
            "sharp s upper-cases to itself, not to SS"
        );
        assert_eq!(
            order_place('\u{212A}'),
            None,
            "the Kelvin sign upper-cases to itself"
        );
        assert_eq!(
            order_place('\u{1017F}'),
            None,
            "no supplementary code point reaches the pin's comparer, and this port maps U+017F alone"
        );
        assert_eq!(
            lsl_name_order("\u{017F}", "zz"),
            Ordering::Less,
            "with the S's, so before Z"
        );
        assert_eq!(
            lsl_name_order("\u{017F}", "é"),
            Ordering::Less,
            "and so before an out-of-table name"
        );
        assert_eq!(
            lsl_name_order("\u{017F}a", "Se"),
            Ordering::Less,
            "the mapped place decides the first character and the second decides the rest"
        );
    }

    /// The walk is over UTF-16 code units, and the difference shows only where
    /// an astral name meets a Private Use name: U+1F600's high surrogate D83D
    /// is below U+E001's single unit, so the pin — and this port — sorts the
    /// astral name first, while the two code points compare the other way. A
    /// walk over `char` answers Greater on the first assertion, which is what
    /// this port did before the measurement.
    #[test]
    fn the_units_compare_so_an_astral_name_sorts_before_a_private_use_one() {
        assert_eq!(
            lsl_name_order("\u{1F600}", "\u{E001}"),
            Ordering::Less,
            "the high surrogate is below the Private Use unit"
        );
        assert_eq!(
            u32::from('\u{1F600}').cmp(&u32::from('\u{E001}')),
            Ordering::Greater,
            "the code points order the other way, which is not the pin's rule"
        );
        // Both halves of the pair read -1 at the pin, as every out-of-table
        // unit does, and a surrogate is not a char for this port to look up.
        assert_eq!(unit_place(0xD83D), None, "a high surrogate reads -1");
        assert_eq!(unit_place(0xDE00), None, "and so does a low one");
        assert_eq!(unit_place(0xE001), None, "the Private Use unit reads -1");
        assert_eq!(
            unit_place(0x017F),
            Some(57),
            "the long s reads S's place as a unit"
        );
        assert_eq!(
            unit_place(0x0061),
            Some(39),
            "and a lower-case letter folds to its place"
        );
        // The tie-break counts units, so a name carrying an astral character
        // is two units long where it is one character.
        assert_eq!(
            lsl_name_order("\u{1F600}", "\u{1F600}a"),
            Ordering::Less,
            "two units against three"
        );
        assert_eq!(
            lsl_name_order("a\u{1F600}", "ab"),
            Ordering::Greater,
            "the high surrogate decides before any length can"
        );
    }

    /// The letters fold case and the punctuation and digits order by their
    /// place, before the letters: the order the row's "by type and index"
    /// reads, and the one an ASCII-only fold or a plain byte order gets wrong.
    #[test]
    fn letters_fold_case_and_order_by_the_table() {
        // Lower case folds to the letter's place, so "a" and "A" compare
        // equal on the letter and fall to the length tie-break.
        assert_eq!(lsl_name_order("a", "A"), Ordering::Equal);
        // A digit sorts before a letter (16 < 39).
        assert_eq!(lsl_name_order("1", "a"), Ordering::Less);
        // A space sorts before a digit (0 < 16).
        assert_eq!(lsl_name_order(" 1", "11"), Ordering::Less);
        // Punctuation before digits: "-" is 13, "0" is 16.
        assert_eq!(lsl_name_order("-a", "0a"), Ordering::Less);
        // The last punctuation run {|}~ sorts after Z (65..68 > 64).
        assert_eq!(lsl_name_order("~", "Z"), Ordering::Greater);
        assert_eq!(lsl_name_order("{", "ZZZ"), Ordering::Greater);
    }

    /// A name sorts before a longer one it begins, and a character the table
    /// does not hold sorts after one it does — the two rules the pin's
    /// comment names and a length-first or ASCII-only sort loses.
    #[test]
    fn prefix_sorts_first_and_untabled_sorts_last() {
        assert_eq!(lsl_name_order("ab", "abc"), Ordering::Less);
        assert_eq!(lsl_name_order("abc", "ab"), Ordering::Greater);
        assert_eq!(lsl_name_order("", "a"), Ordering::Less);
        assert_eq!(lsl_name_order("a", ""), Ordering::Greater);
        // "é" is out of the table, so it sorts after any in-table character
        // at the same position — including after "z".
        assert_eq!(lsl_name_order("é", "z"), Ordering::Greater);
        // Two out-of-table characters compare by the character itself.
        assert_eq!(lsl_name_order("é", "è"), Ordering::Greater);
        // One out, one in at the same position: the out-of-table name sorts
        // after, whatever the in-table name's later characters are.
        assert_eq!(lsl_name_order("aé", "az"), Ordering::Greater);
    }

    /// A whole list sorts into one order, the way `SortedInventoryNames`
    /// sorts the names it collected: the row's oracle names ride this.
    #[test]
    fn a_list_sorts_into_the_lsl_order() {
        let mut names = vec!["zz", "Ab", "10", "a", "!", "~1", "é", "A2"];
        names.sort_by(|a, b| lsl_name_order(a, b));
        // "!" (1) first, then the digits "10" (16), then the letters: "a" is
        // a prefix of neither but is shorter than "A2" and "Ab" at the tied
        // letter place, "A2" beats "Ab" on the second character (16 < 40),
        // "zz" (64) then "~1" (68) then "é", the one out-of-table name, last.
        assert_eq!(
            names,
            vec!["!", "10", "a", "A2", "Ab", "zz", "~1", "é"],
            "the sorted order is the pin's"
        );
    }
}
