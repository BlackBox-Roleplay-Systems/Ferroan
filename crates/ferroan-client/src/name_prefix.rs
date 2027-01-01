// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT
//
// The rule this file answers is the one the pin gives one cached name and one
// people-search query at
//   Source/OpenSim.Region.CoreModules/Framework/UserManagement/UserManagementModule.cs 310, 317-318
//   OpenSim-NGC/OpenSim-Tranquillity @ 7dbaf74dd6d4c520d31875b7e37a31fade29323a
// referenced, not ported: no C# source is in this file. The two tables beside
// `key` below are measurements taken by *running* the pin's own expression on the
// runtime the recording's `runtime` field names, and not source read off it, so
// there is no .NET Foundation notice to carry — the reading
// `notice/q953-name-prefix-normalization.md` gives to the fixture's other measured
// fields, and the entry is where the two tables, the probe that produced each and
// the pin each was taken at are recorded. What was measured at the pin is which
// comparison the one-argument `StartsWith` at 317-318 behaves as, over the seventeen
// pairs `tools/profiles-oracle/PickerCases.cs` records under `search.culture.pairs`
// in `fixtures/avatar-picker/picker.json`, with the culture a region installs and
// not the invariant one a bare console run would give; and which code points that
// same comparison weighs as having no weight at all, asked of every code point in
// U+0000..U+10FFFF and recorded under `search.culture.ignorable`. The implementation
// is `icu_normalizer` 2.4.0, copyright Unicode, Inc. 2020-2024, Unicode-3.0 — the
// licence `icu_collator` already carries in this crate — and the notice entry
// records the crate, the measurement and what the two tables cost.

//! Whether one cached name begins with one people-search query, under the rule
//! [`UserManagementModule.GetUserData`] gives its cache pass at 309-319.
//!
//! The pass builds `string q = query.ToLower();` at 310 — once, and outside the
//! loop at 311 that walks the name cache — and then tests
//! `data.FirstName.ToLower().StartsWith(q) || data.LastName.ToLower().StartsWith(q)`
//! at 317-318 for each entry. Both `ToLower` and the one-argument `StartsWith` read
//! the current culture, which a region installs as en-US (`Culture.cs` 84
//! `new CultureInfo("en-US", false)`, applied by `ProcessSetupService.cs` 31-35 with
//! `ProcessSetupOptions.cs` 18-19 defaulting both), so the answer to "does `José`
//! begin with `jose\u{301}`?" is a question about .NET's en-US data and not about
//! the bytes of either string. [`QueryKey`] is that pair of expressions: the query
//! keyed once per search as 310 keys it, and each name tested against that one key
//! as 317 tests it.
//!
//! What the recording measured, and what makes the rule below a measurement rather
//! than a guess. Seventeen pairs carry the name and the query in both Unicode
//! spellings of one accented letter, carry three dotted capital Is and three join
//! controls, carry the lower-cased form of each side under both `ToLower` and
//! `ToLowerInvariant`, and carry the pin's own expression against six comparisons.
//! The expression agrees with `CurrentCulture`, `CurrentCultureIgnoreCase`,
//! `InvariantCulture` and `InvariantCultureIgnoreCase` on all seventeen and
//! disagrees with `Ordinal` and `OrdinalIgnoreCase` on the five pairs whose two
//! sides are not byte-equal after lower-casing: the two whose spellings of one
//! accented letter differ, and the three whose difference is a U+200C join control
//! one side carries and the other does not. So the comparison half is
//! canonically-equality-aware and ignores the join control, and it is not
//! accent-folding — an accented name under a query without the accent is false, and
//! the mirror is false — does not expand ß to ss or Æ to ae, and an empty query
//! matches everything, which is the case `MAX_PICKER_ROWS` in
//! `crates/ferroan-region/src/avatar_picker.rs` exists for.
//!
//! The rule, and why each of its four steps is the step it is. **Lower-case both
//! sides** the way 310's and 317's own `ToLower` does, which is en-US's case mapping
//! and not Unicode's full mapping — the two differ on twenty-one code points,
//! measured over all of U+0000..U+10FFFF, and [`CASE_DELTA`] is the whole of that
//! difference. **Then drop the code points the comparison weighs as nothing**, which
//! is [`IGNORABLE`] and which has to come before the composing step so a join
//! control sitting between a letter and its accent cannot keep the two apart. **Then
//! compose both sides to NFC**: two strings that compose to the same NFC string are
//! exactly two strings that are canonically equivalent, which is the equality the
//! culture comparison gives and the whole of what pairs one and two need; the order
//! is lower-case first and compose last because the pin lower-cases first and
//! canonicalises inside the comparison that follows. **Then an ordinal
//! `starts_with`**, which folds nothing and expands nothing, and is the only
//! comparison left that answers all seventeen: it answers false on the same five
//! pairs the pin answers false — the accented name under a query without the accent
//! and its mirror, ß against ss, Æ against ae, and a query longer than the name —
//! and true on the twelve the pin answers true.
//!
//! Why not the collator this crate's neighbour uses. `crates/ferroan-client/src/pick_order.rs`
//! answers a different question with `icu_collator` — the order two whole names
//! leave in, for the twenty-pick cut — and no setting of it answers these seventeen
//! pairs. Primary strength weighs an accent as nothing and so makes
//! `an-accented-name-under-a-query-without-the-accent` true; any strength that
//! expands ß makes `a-sharp-s-against-two-s` true; and a prefix scan cannot be done
//! by slicing a collation that is not code-point aligned, so the query would have
//! to be weighed against each name's whole weight and asked whether it is a prefix
//! of it, which is a question the library does not answer. Seven settings were run
//! against all seventeen and none answered them all.
//!
//! The two tables below are not the shape that objection was against. A table of
//! ranks per character built from a handful of pairs is a guess with the guesses
//! hidden in it, and Q860's three reviews each found another pair of names wrong
//! under one. [`IGNORABLE`] and [`CASE_DELTA`] are each the whole of a measured set:
//! one is every code point a scan of U+0000..U+10FFFF found the comparison weighing
//! as nothing, and the other is every code point where two whole-range lower-casing
//! maps — .NET 10.0.15's and Rust 1.100's — differ, 21 lines out of 1,112,064.
//! Neither is a sample, and the test that compares [`IGNORABLE`] with the recording
//! element by element means neither can quietly become one.
//!
//! What this file no longer claims. It used to record U+0130, the dotted capital I,
//! as a divergence left standing: en-US lower-cases it to a single U+0069, Rust's
//! `to_lowercase` follows Unicode's full mapping and gives U+0069 U+0307, and a C#
//! region found `İstanbul` for the query `istanbul` while this one did not. It is
//! settled now, by [`CASE_DELTA`], and the recording's three dotted-I rows and the
//! row for a dotted capital I in the query are what the settlement is measured
//! against. What is left standing is not a divergence but a dependency: both tables
//! are functions of the runtime the recording's `runtime` field names, so a pin move
//! that carries a new ICU or a new Unicode re-measures them, and the notice entry
//! says so beside each.
//!
//! No bound is added here and none is owed. The query reaches this file from the
//! (26) packet's `Data.Name` and is bounded where the circuit decodes it, the names
//! it is tested against are the ones `region.name-cache` already holds to 8,192, and
//! a key is a function of one of those two, so a key is bounded by a constant
//! multiple of an already-bounded quantity. That claim used to be stated more
//! strongly and was false: it said a key is never longer than the lower-cased string
//! it replaces, because NFC composes and does not expand. NFC does not only compose.
//! U+0344 COMBINING GREEK DIALYTIKA AND TONOS has no composed form and its canonical
//! decomposition is U+0308 U+0301, two bytes to four, so a key can be longer than the
//! string it replaces. The widest widening of the whole pipeline, measured over every
//! code point in U+0000..U+10FFFF, is a factor of exactly **three**, at U+1D160
//! MUSICAL SYMBOL EIGHTH NOTE: four bytes whose canonical decomposition U+1D158
//! U+1D165 U+1D16E composes to nothing, so its key holds twelve. Nothing in the range
//! widens by more than three times, and repeating that one code point 256 times keeps
//! the ratio at exactly three — 1024 bytes to 3072 — so three is the figure a whole
//! name reaches and not one a single code point reaches on its way to more.
//! [`culture_lower`] widens nothing at all, and the measurement behind that is the
//! pin's own API and not a character's. `UserManagementModule.cs` 310 and 317 call
//! `String.ToLower()`, which returns a string and can widen; `char.ToLower` returns a
//! `char` and cannot, so a map built with it witnesses nothing about widening. Taken
//! over every code point in U+0000..U+10FFFF under the culture the pin installs,
//! **zero** of them widen, and the one code point the workspace's pinned 1.100.0
//! widens is U+0130, which [`CASE_DELTA`] maps to a single U+0069; the strip only
//! removes. A query key is therefore at most 765 bytes — three times the 255
//! `AvatarPickerRequest.Data.Name` carries as a `Variable 1` field,
//! `crates/ferroan-protocol/message_template.msg` 537-540 — and a name key at most
//! three times the name's own UTF-8 length; both are derived from bounds already
//! reported and neither adds one. `notice/q953-name-prefix-normalization.md` records
//! the probe beside the figure. The rows one answer may carry stay cut at
//! `MAX_PICKER_ROWS`, reported, which is where the pin's own unbounded cache scan is
//! bounded.

use icu_normalizer::{ComposingNormalizer, ComposingNormalizerBorrowed};

/// The NFC normalizer, held for the life of the process.
///
/// [`ComposingNormalizer::new_nfc`] is a `const fn` over the compiled-in tables the
/// `compiled_data` feature carries, so there is nothing to build, no locale to
/// resolve and no options to choose — unlike the collator in `pick_order.rs`, which
/// takes a locale and a set of preferences and answers a [`Result`]. A `static` is
/// therefore the whole of the initialisation and no fallback path is needed: there
/// is no input that can make it fail, because no input reaches it.
static NFC: ComposingNormalizerBorrowed<'static> = ComposingNormalizer::new_nfc();

/// The code points the one-argument `StartsWith` at 317 weighs as having no weight
/// at all, as inclusive `(low, high)` ranges in increasing order with no gaps
/// between them.
///
/// Measured over the whole range and not taken from a sample of pairs, which is the
/// difference between this table and the shape Q860's three reviews each found
/// another name wrong under. `tools/profiles-oracle/PickerCases.cs`'s `IgnorableRow`
/// asks every code point in U+0000..U+10FFFF the question one pair asks — does
/// `("Qa" + c + "Zb").ToLower()` begin with `"QaZb".ToLower()` — under the culture a
/// region installs, and records the hits it found under `search.culture.ignorable` in
/// `fixtures/avatar-picker/picker.json`. The test `the_ignorable_table_is_the_measured_one_and_the_lookup_finds_it`
/// compares this table with that element by element and checks the count behind it,
/// so the table cannot drift from the recording without a test reddening, and the
/// recording is regenerated by running the pin and not by editing this file.
///
/// Two absences in it are results and not oversights. The first is a block and not a
/// code point, and is not quite the whole block: of the 112 in U+0300..U+036F,
/// **111** are not in it, and the one that is — U+034F the combining grapheme
/// joiner, which joins two graphemes and carries no accent of its own — is a mark.
/// Those 111 are what the accent argument rests on, U+0300, U+0301, U+0307 and
/// U+0308 among them, and they are why an accented name under a query without the
/// accent is false and the mirror is false, and what rules out a rule that folded
/// accents away. A test reads the block out of the recording and asserts its one
/// member, so the 111 is measured and not rounded.
/// U+005A and U+007A are not in it because the probe left them out — `Z` and `z`
/// both lower-case to `z`, which would make the prefix hold for a reason that has
/// nothing to do with `c` — and neither would have been a hit had it asked.
///
/// Of the 962 code points behind these 88 ranges, 207 are non-spacing marks, 639 lie
/// above U+FFFF, 59 are controls and the rest — 43 format, 5 enclosing, 4 spacing
/// combining, 2 modifier letter, 2 punctuation and one letter — are the other 57.
/// Two readings agree on that split exactly and neither is the other's source: the
/// probe's own `CharUnicodeInfo` category column over the same 962 code points, and
/// Python's `unicodedata` 16.0.0 over these same 88 ranges, which places 207 of its
/// non-spacing marks below U+FFFF and the other 503 above, exactly where the probe
/// places its 639-code-point surrogate bucket. The table is the measurement and not
/// a Unicode property.
static IGNORABLE: [(u32, u32); 88] = [
    (0x00000, 0x00008),
    (0x0000E, 0x0001F),
    (0x0007F, 0x00084),
    (0x00086, 0x0009F),
    (0x000AD, 0x000AD),
    (0x0034F, 0x0034F),
    (0x00488, 0x00489),
    (0x00591, 0x005AF),
    (0x005BD, 0x005BD),
    (0x005C4, 0x005C5),
    (0x00600, 0x00605),
    (0x00610, 0x0061A),
    (0x0061C, 0x0061C),
    (0x00640, 0x00640),
    (0x006D6, 0x006DD),
    (0x006DF, 0x006E4),
    (0x006E7, 0x006E8),
    (0x006EA, 0x006ED),
    (0x0070F, 0x0070F),
    (0x00740, 0x00740),
    (0x00743, 0x00744),
    (0x00747, 0x0074A),
    (0x007FA, 0x007FA),
    (0x00890, 0x00891),
    (0x00898, 0x0089D),
    (0x008CA, 0x008E2),
    (0x008EA, 0x008EF),
    (0x008F3, 0x008F3),
    (0x00951, 0x00952),
    (0x00F18, 0x00F19),
    (0x00F35, 0x00F35),
    (0x00F37, 0x00F37),
    (0x00F3E, 0x00F3F),
    (0x00F86, 0x00F87),
    (0x00FC6, 0x00FC6),
    (0x017B4, 0x017B5),
    (0x017D3, 0x017D3),
    (0x0180A, 0x0180F),
    (0x01A7F, 0x01A7F),
    (0x01B6B, 0x01B73),
    (0x01CD0, 0x01CE8),
    (0x01CF4, 0x01CF4),
    (0x01CF7, 0x01CF9),
    (0x0200B, 0x0200F),
    (0x0202A, 0x0202E),
    (0x02060, 0x02064),
    (0x02066, 0x0206F),
    (0x02D7F, 0x02D7F),
    (0x0A670, 0x0A672),
    (0x0A8E0, 0x0A8F1),
    (0x0FE00, 0x0FE0F),
    (0x0FE21, 0x0FE21),
    (0x0FE23, 0x0FE26),
    (0x0FE28, 0x0FE28),
    (0x0FE2A, 0x0FE2D),
    (0x0FE2F, 0x0FE2F),
    (0x0FE73, 0x0FE73),
    (0x0FEFF, 0x0FEFF),
    (0x0FFF9, 0x0FFFB),
    (0x102E0, 0x102E0),
    (0x10EFB, 0x10EFB),
    (0x10EFD, 0x10EFF),
    (0x110BD, 0x110BD),
    (0x110CD, 0x110CD),
    (0x11366, 0x1136C),
    (0x11370, 0x11374),
    (0x113E1, 0x113E2),
    (0x13430, 0x13440),
    (0x13447, 0x13455),
    (0x16FE4, 0x16FE4),
    (0x1BCA0, 0x1BCA3),
    (0x1CF00, 0x1CF2D),
    (0x1CF30, 0x1CF46),
    (0x1D165, 0x1D169),
    (0x1D16D, 0x1D182),
    (0x1D185, 0x1D18B),
    (0x1D1AA, 0x1D1AD),
    (0x1D242, 0x1D244),
    (0x1DA00, 0x1DA36),
    (0x1DA3B, 0x1DA6C),
    (0x1DA75, 0x1DA75),
    (0x1DA84, 0x1DA84),
    (0x1DA9B, 0x1DA9F),
    (0x1DAA1, 0x1DAAF),
    (0x1E8D0, 0x1E8D6),
    (0xE0001, 0xE0001),
    (0xE0020, 0xE007F),
    (0xE0100, 0xE01EF),
];

/// Whether `code` is one of the code points 317 weighs as nothing.
///
/// Seven comparisons at most over 88 ranges, and the scan runs once per code point of
/// a name the cache already holds to 8,192 entries.
///
/// The search is on the *start* of each range and not on the range, because
/// `binary_search_by` wants the closure to say how the element compares with the
/// target and a range has no one value to answer with. The ranges are increasing and
/// disjoint, so what comes back is the index of the last range starting at or below
/// `code`, or the index one would have gone in at; containment is then a second
/// comparison, and it is that comparison which decides — so a table with a gap in it
/// answers false for the gap and not for the range before it.
fn ignorable(code: u32) -> bool {
    let index = match IGNORABLE.binary_search_by(|&(low, _)| low.cmp(&code)) {
        Ok(index) => index,
        // No range starts at or below `code`, so none contains it.
        Err(0) => return false,
        Err(index) => index - 1,
    };
    let (low, high) = IGNORABLE[index];
    low <= code && code <= high
}

/// The code points where en-US's case mapping and Rust's `to_lowercase` disagree,
/// with what the pin gives for each.
///
/// The same whole-range measurement as [`IGNORABLE`] and by the same two programs:
/// .NET 10.0.15's `char.ToLower` over every code point in U+0000..U+10FFFF, and Rust
/// 1.100's `char::to_lowercase` over the same, diffed line by line. Both maps were
/// written out in full and the diff is 21 lines out of 1,112,064, so this table is
/// the whole of the difference and not a sample of it.
///
/// One of the 21 is a difference of kind and twenty are differences of data version.
/// U+0130 is the dotted capital I, which en-US lower-cases to a single U+0069 and
/// Unicode's SpecialCasing default lower-cases to U+0069 U+0307; the recording's
/// three dotted-I pairs witness it and the test
/// `the_dotted_capital_i_lowers_to_one_code_point_and_a_plain_query_finds_it` holds it. The other twenty are code points Unicode 16.0.0 does not assign and
/// Rust 1.100 does: U+A7DD, U+A7E2, U+AB6C, U+AB6D and the sixteen from U+1DF40 to
/// U+1DF7E. Python's `unicodedata` on this host calls them `Cn` and leaves them
/// alone, as the pin does, and Rust maps each to a letter one above or to a different
/// letter entirely. They are recorded as themselves because that is what the pin
/// gives, and a viewer that typed one of them into a resident's name would find that
/// resident under a query spelled the same way.
///
/// The table is re-measured whenever the pin moves, because it is a function of the
/// runtime the recording's `runtime` field names and not of the C# source; the
/// measurement, the probe and both figures are in
/// `notice/q953-name-prefix-normalization.md`.
static CASE_DELTA: [(char, char); 21] = [
    ('\u{00130}', 'i'),
    ('\u{0A7DD}', '\u{0A7DD}'),
    ('\u{0A7E2}', '\u{0A7E2}'),
    ('\u{0AB6C}', '\u{0AB6C}'),
    ('\u{0AB6D}', '\u{0AB6D}'),
    ('\u{1DF40}', '\u{1DF40}'),
    ('\u{1DF48}', '\u{1DF48}'),
    ('\u{1DF4A}', '\u{1DF4A}'),
    ('\u{1DF4D}', '\u{1DF4D}'),
    ('\u{1DF51}', '\u{1DF51}'),
    ('\u{1DF68}', '\u{1DF68}'),
    ('\u{1DF6A}', '\u{1DF6A}'),
    ('\u{1DF6C}', '\u{1DF6C}'),
    ('\u{1DF6E}', '\u{1DF6E}'),
    ('\u{1DF72}', '\u{1DF72}'),
    ('\u{1DF74}', '\u{1DF74}'),
    ('\u{1DF76}', '\u{1DF76}'),
    ('\u{1DF78}', '\u{1DF78}'),
    ('\u{1DF7A}', '\u{1DF7A}'),
    ('\u{1DF7C}', '\u{1DF7C}'),
    ('\u{1DF7E}', '\u{1DF7E}'),
];

/// What the pin gives for `code` where Rust's own lower-casing would give something
/// else, and `None` where the two agree.
fn case_delta(code: char) -> Option<char> {
    CASE_DELTA
        .binary_search_by(|&(from, _)| from.cmp(&code))
        .ok()
        .map(|index| CASE_DELTA[index].1)
}

/// One code point's lower-casing, written the way the pin lower-cases it.
fn push_lowered(code: char, out: &mut String) {
    match case_delta(code) {
        Some(replacement) => out.push(replacement),
        None => out.extend(code.to_lowercase()),
    }
}

/// The lower-casing 310 and 317 do, and nothing else: en-US's case mapping, with no
/// code point dropped and no composing.
///
/// `crates/ferroan-region/src/avatar_picker.rs` needs this on its own for the two
/// `Equals` at `HGUserManagementModule.cs` 99-100, which compare lower-cased strings
/// ordinally and so must be lower-cased the way the pin lower-cases them rather than
/// keyed the way [`key`] keys. The difference is observable and not theoretical: the
/// pin finds a cached last name of `İstanbul` for the qualified query
/// `first.istanbul@grid.example`, because 92 lower-cases both sides to `istanbul` and
/// 99 compares them, while a port that lower-cased with Unicode's full mapping would
/// compare `i\u{307}stanbul` against `istanbul` and answer false. It is also why the
/// strip cannot be folded into this function: 99 is an ordinal equality, and folding
/// the join control away there would make two names equal that the pin holds unequal.
pub fn culture_lower(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for code in text.chars() {
        push_lowered(code, &mut out);
    }
    out
}

/// One side of the test, lower-cased the way the pin lower-cases it and then stripped
/// of the code points it weighs as nothing, in that order.
///
/// The strip comes before the composing step in [`key`] and not after it, because a
/// join control sitting between a letter and its combining mark would otherwise keep
/// the two from meeting: `e`, U+200C and U+0301 compose to nothing while NFC would
/// have composed `e` with the U+0301 had the control not been between them.
fn keyed(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for code in text.chars() {
        if ignorable(code as u32) {
            continue;
        }
        push_lowered(code, &mut out);
    }
    out
}

/// One side of the test, keyed the way 310 and 317 key it: lower-cased with en-US's
/// case mapping, stripped of what the comparison weighs as nothing, and then composed
/// to NFC, in that order, because the pin lower-cases first at 310 and 317 and
/// canonicalises inside the comparison that follows.
///
/// The owned form is what comes back, so a caller can hold the key it needs. That
/// is one more allocation per name than the lower-casing alone cost — the
/// lower-cased `String` is a temporary the composed form borrows from and cannot
/// outlive, so returning a `Cow` tied to `text` does not typecheck — and it is
/// the price of one spelling of the rule here rather than two spellings of it at
/// the call site. The pass runs once per viewer per search and not per frame, and
/// the scan it is in is cut at `MAX_PICKER_ROWS` whatever it finds.
fn key(text: &str) -> String {
    NFC.normalize(&keyed(text)).into_owned()
}

/// One people-search query, keyed once for the search that asks it.
///
/// This is `string q = query.ToLower();` at `UserManagementModule.cs` 310, and the
/// reason it is a type and not a `String` is the same reason 310 is a line outside
/// the loop at 311 and not one inside it: the key is built once per search and
/// every name the cache holds is tested against that one key. [`QueryKey::matches`]
/// takes no query of its own, so a caller cannot key a name against a second,
/// differently-spelled query and get an answer 317 would not give.
#[derive(Debug)]
pub struct QueryKey(String);

impl QueryKey {
    /// Key one query: lower-cased the way en-US lower-cases it, stripped of the code
    /// points the comparison weighs as nothing, and then composed to NFC. The empty
    /// query keys to the empty string, which every name begins with.
    pub fn new(query: &str) -> Self {
        Self(key(query))
    }

    /// Whether one cached name begins with this key, which is the test at
    /// `UserManagementModule.cs` 317-318 gives for one side of its two disjuncts.
    ///
    /// The name is keyed the same way the query was, in the same call, so the two
    /// spellings of one accented letter meet and so does a join control one side
    /// carries and the other does not. Nothing about the name is folded,
    /// transliterated or expanded beyond that: `straße` does not begin with
    /// `strasse` and `Ægir` does not begin with `aegir`, both measured.
    pub fn matches(&self, name: &str) -> bool {
        key(name).starts_with(self.0.as_str())
    }
}

#[cfg(test)]
mod tests {
    use super::{IGNORABLE, QueryKey, culture_lower, ignorable, key};

    /// The recording the rule was measured from. It is read through `include_str!`
    /// rather than through the file system so a test run cannot pass on a checkout
    /// that lacks it, and the same file `crates/ferroan-region/src/main.rs` replays
    /// the search through the running region's dispatch against.
    fn recording() -> serde_json::Value {
        serde_json::from_str(include_str!("../../../fixtures/avatar-picker/picker.json"))
            .expect("the recording")
    }

    /// One array inside the recording's `search` block, addressed by the dotted path
    /// the file holds it at.
    fn search_block<'a>(
        recording: &'a serde_json::Value,
        path: &str,
    ) -> Vec<&'a serde_json::Value> {
        let mut node = recording
            .get("search")
            .expect("the recording carries a `search` block");
        for part in path.split('.') {
            node = node
                .get(part)
                .unwrap_or_else(|| panic!("`search.{path}` carries no `{part}`"));
        }
        node.as_array()
            .unwrap_or_else(|| panic!("`search.{path}` is not an array"))
            .iter()
            .collect()
    }

    /// The recorded cache pass replayed over the recording's own seeds: every entry
    /// the pin would have searched, tested with [`QueryKey`] exactly as 317 tests
    /// it, and the ids the pin's answer carries.
    ///
    /// The two skips at 315 are applied here too, because a prefix rule that matched
    /// an entry the pin passes over would be a rule the recording does not witness:
    /// `data.Id.IsZero()` and `data.IsUnknownUser`, which is what
    /// [`ferroan_client::RegionNames::cached_users`] already filters and what the
    /// two recorded cases `a-zero-id-entry-is-skipped` and
    /// `an-unknown-user-entry-is-skipped` hold.
    fn cache_pass(case: &serde_json::Value) -> Vec<String> {
        let key = QueryKey::new(case["query"].as_str().expect("the recorded query"));
        case["seeds"]
            .as_array()
            .unwrap_or_else(|| panic!("case {} carries no seeds", case["name"]))
            .iter()
            .filter(|seed| seed["unknown"].as_bool() != Some(true))
            .filter(|seed| seed["id"].as_str() != Some("00000000-0000-0000-0000-000000000000"))
            .filter(|seed| {
                key.matches(seed["first"].as_str().expect("the recorded first name"))
                    || key.matches(seed["last"].as_str().expect("the recorded last name"))
            })
            .map(|seed| seed["id"].as_str().expect("the recorded id").to_string())
            .collect()
    }

    /// The ids the pin's answer carries for one case, in the order it carried them.
    fn answered_ids(case: &serde_json::Value) -> Vec<String> {
        case["answer"]
            .as_array()
            .unwrap_or_else(|| panic!("case {} carries no answer", case["name"]))
            .iter()
            .map(|row| row["id"].as_str().expect("the recorded id").to_string())
            .collect()
    }

    /// The seventeen pairs, each answered by this file and by the pin, side by side.
    ///
    /// All seventeen agree. One of them did not before the two tables landed — the
    /// dotted capital I, which the module's own doc used to record as a divergence
    /// left standing — and the assertion is the whole set and not a list of the ones
    /// that agree, so a pair added to the recording is tested the day it lands rather
    /// than when someone remembers this list.
    ///
    /// Seven mutations were run against this test and each reddens it: no composing,
    /// three of the seventeen; no strip, three; strip after composing rather than
    /// before, one; Rust's own case map in place of [`CASE_DELTA`], four; no
    /// lower-casing at all, eleven; NFD in place of NFC, one; and
    /// [`QueryKey::matches`] answering false whatever it is asked, twelve. The counts
    /// are those runs' and not a model of the rule over the fixture, and they are
    /// recorded in `notice/q953-name-prefix-normalization.md` beside the tables. The
    /// rule as written is an eighth run and is not one of the seven: it diverges from
    /// the pin on none of the seventeen, which is the claim this test makes and not a
    /// mutation of it.
    #[test]
    fn the_seventeen_recorded_pairs_answer_as_the_pin_answers_them() {
        let recording = recording();
        let pairs = search_block(&recording, "culture.pairs");
        assert_eq!(pairs.len(), 17, "the recording measured seventeen pairs");

        let mut differ = Vec::new();
        for pair in pairs {
            let name = pair["name"].as_str().expect("the pair's name");
            let here = QueryKey::new(pair["query"].as_str().expect("the query"))
                .matches(pair["first"].as_str().expect("the name"));
            let pin = pair["pin_expression_317"]
                .as_bool()
                .expect("the pin's answer");
            if here != pin {
                differ.push((name.to_string(), here, pin));
            }
        }

        assert!(
            differ.is_empty(),
            "every recorded pair answers as the pin answers it, and these do not: {differ:?}"
        );
    }

    /// The lower-casing half of the rule against the lower-casing the recording
    /// recorded: [`culture_lower`] over `first` and `query` of all seventeen pairs,
    /// each compared with the `lower_first` and `lower_query` the pin wrote beside
    /// them. That is thirty-four comparisons against values a C# program produced and
    /// not against values this file produced, and U+0130 is among them on three pairs,
    /// on the name side and on the query side.
    ///
    /// [`CASE_DELTA`]'s other twenty entries are not witnessed by the recording and
    /// cannot be: they are code points Unicode 16.0.0 does not assign, none of them
    /// occurs in a recorded name, and the measurement that puts them in the table is
    /// the whole-range diff the notice entry records.
    #[test]
    fn the_lower_casing_is_the_lower_casing_the_recording_recorded() {
        let recording = recording();
        let pairs = search_block(&recording, "culture.pairs");
        let mut checked = 0;
        for pair in pairs {
            let name = pair["name"].as_str().expect("the pair's name");
            for side in ["first", "query"] {
                let text = pair[side]
                    .as_str()
                    .unwrap_or_else(|| panic!("{name}: no `{side}`"));
                let recorded = pair[format!("lower_{side}")]
                    .as_str()
                    .unwrap_or_else(|| panic!("{name}: no `lower_{side}`"));
                assert_eq!(
                    culture_lower(text),
                    recorded,
                    "{name}: the `{side}` side, lower-cased the way 310 and 317 lower-case it"
                );
                checked += 1;
            }
        }
        assert_eq!(checked, 34, "seventeen pairs, two sides each");
    }

    /// The ignorable table against the recording it was measured from, element by
    /// element, and the lookup against the table.
    ///
    /// The table is 88 ranges over 962 code points and the recording holds the same
    /// 88 under `search.culture.ignorable`, written there by running the pin's own
    /// expression over every code point in U+0000..U+10FFFF. Comparing the two means
    /// the table cannot drift from the measurement without this test reddening, and
    /// comparing the lookup against both ends means a table that is right and a
    /// search that is not — which is a real shape and not a hypothetical one, since
    /// the first version of [`ignorable`] had its comparison backwards and answered
    /// false for every code point, leaving the strip step to do nothing at all.
    #[test]
    fn the_ignorable_table_is_the_measured_one_and_the_lookup_finds_it() {
        let recording = recording();
        let node = recording
            .get("search")
            .expect("the recording carries a `search` block")
            .get("culture")
            .expect("`search.culture`")
            .get("ignorable")
            .expect("`search.culture.ignorable`");

        assert_eq!(
            node["count"].as_u64().expect("the measured count"),
            962,
            "the recording measured 962 code points"
        );
        assert_eq!(
            node["range_count"].as_u64().expect("the range count"),
            IGNORABLE.len() as u64,
            "the recording's range count is this table's length"
        );
        assert_eq!(
            node["scanned"].as_u64().expect("the scanned count"),
            0x110000 - 2048 - 2,
            "every code point but the 2048 surrogates and the two the probe excluded"
        );

        let ranges = node["ranges"].as_array().expect("the ranges");
        assert_eq!(ranges.len(), IGNORABLE.len(), "the same number of ranges");
        let mut code_points = 0u64;
        for (index, range) in ranges.iter().enumerate() {
            let pair = range
                .as_array()
                .unwrap_or_else(|| panic!("range {index} is not a pair"));
            assert_eq!(pair.len(), 2, "range {index} is not a pair");
            let (low, high) = (
                pair[0].as_u64().expect("the low"),
                pair[1].as_u64().expect("the high"),
            );
            assert_eq!(
                (IGNORABLE[index].0 as u64, IGNORABLE[index].1 as u64),
                (low, high),
                "range {index} differs from the recording"
            );
            code_points += high - low + 1;
        }
        assert_eq!(
            code_points, 962,
            "the ranges add up to the count beside them"
        );

        // The one block the doc comment above names a figure for, read out of the
        // recording and not restated: of the 112 code points in U+0300..U+036F exactly
        // one is ignorable, so 111 are not, and the one is the joiner and not an
        // accent. It is the sixth range of the table.
        let block: Vec<u32> = (0x0300u32..=0x036F)
            .filter(|code| ignorable(*code))
            .collect();
        assert_eq!(
            block,
            vec![0x034F],
            "one code point of the 112 in U+0300..U+036F, and it is the combining \
             grapheme joiner, so the other 111 are absences"
        );

        // The lookup, at both ends of a range and in the gaps between them.
        assert!(ignorable(0x200C), "the zero-width non-joiner");
        assert!(ignorable(0x034F), "the combining grapheme joiner");
        assert!(ignorable(0xE0100), "a variation selector above U+FFFF");
        assert!(
            !ignorable(0x2010),
            "the gap just above the range at 0x200B-0x200F"
        );
        assert!(
            !ignorable(0x0301),
            "the combining acute is weighed, which is why an accent is a difference"
        );
        assert!(!ignorable(0x0300), "nor is the combining grave");
        assert!(!ignorable(0x0307), "nor the combining dot above");
        assert!(!ignorable(0x0308), "nor the combining diaeresis");
        assert!(!ignorable(0x005A), "nor is the Z the probe excluded");
        assert!(!ignorable(0x007A), "nor the z");
        assert!(!ignorable(0x00E9), "nor a precomposed accented letter");
        assert!(
            !ignorable(0x0645),
            "nor an Arabic letter, which is what the Persian pairs are made of"
        );
    }

    /// The order of the two steps, on the one pair that decides it.
    ///
    /// `e`, U+200C and U+0301 keys to the precomposed U+00E9 and not to `e` U+0301,
    /// because the join control is dropped before the composing step runs and the
    /// letter and its mark meet. The other order composes nothing — the control sits
    /// between them — and then drops the control, leaving two code points where the
    /// pin has one. The recording answers that pair true, so the seventeen-pair test
    /// above reddens on a reordering, and this one names what the reordering costs.
    #[test]
    fn the_join_control_is_dropped_before_the_two_spellings_are_composed() {
        assert_eq!(
            key("e\u{200C}\u{0301}"),
            "\u{00E9}",
            "the letter and its combining mark compose once the control between them is gone"
        );
        assert_eq!(
            culture_lower("e\u{200C}\u{0301}"),
            "e\u{200C}\u{0301}",
            "and the lower-casing on its own drops nothing, which is what 99-100 of HGUserManagementModule.cs compares"
        );
        assert!(
            QueryKey::new("\u{00E9}").matches("e\u{200C}\u{0301}"),
            "the recording's `a-combining-mark-separated-from-its-letter-by-a-join-control` row answers true"
        );
    }

    /// The pair set discriminates, which is what makes the test above a measurement
    /// and not a tautology. The recording carries the ordinal answer beside the pin's
    /// on every row, and the two disagree on exactly five of the seventeen: the two
    /// whose two sides are two spellings of one accented letter, which the composing
    /// step adds, and the three whose two sides differ by a join control, which the
    /// strip adds. No comparison an ordinal gives answers either group, so the equality
    /// those five need is not the equality a plain comparison has and it is the reason
    /// both tables are in the rule.
    ///
    /// The other four culture comparisons the recording ran — the current culture with
    /// and without ignore-case, and the invariant culture with and without it — agree
    /// with the pin's expression on every one of the seventeen, which is what licenses
    /// calling the rule a culture's rule rather than one .NET overload's.
    ///
    /// The seven mutations the seventeen-pair test's doc names are the runs' and not
    /// this test's, and they are counted there rather than here because the counts are
    /// about that test and not about this one; both sets are recorded in
    /// `notice/q953-name-prefix-normalization.md` with the probe each came from.
    #[test]
    fn the_five_pairs_ordinal_cannot_answer_are_the_five_the_two_steps_add() {
        let recording = recording();
        let pairs = search_block(&recording, "culture.pairs");

        assert_eq!(pairs.len(), 17, "the recording measured seventeen pairs");

        let mut ordinal_differs = Vec::new();
        let mut culture_differs = Vec::new();
        for pair in pairs {
            let name = pair["name"].as_str().expect("the pair's name");
            let pin = pair["pin_expression_317"]
                .as_bool()
                .expect("the pin's answer");
            if pair["ordinal"].as_bool().expect("the ordinal answer") != pin {
                ordinal_differs.push(name.to_string());
            }
            if pair["current_culture"]
                .as_bool()
                .expect("the culture answer")
                != pin
            {
                culture_differs.push(name.to_string());
            }
            // The four culture comparisons the recording ran all agree with each
            // other on every pair, which is what licenses calling the rule a
            // culture's rule rather than one .NET overload's.
            assert_eq!(
                pair["current_culture_ignore_case"]
                    .as_bool()
                    .expect("the ignore-case culture answer"),
                pin,
                "{}: CurrentCultureIgnoreCase",
                name
            );
            assert_eq!(
                pair["invariant_culture"]
                    .as_bool()
                    .expect("the invariant answer"),
                pin,
                "{}: InvariantCulture",
                name
            );
            assert_eq!(
                pair["invariant_culture_ignore_case"]
                    .as_bool()
                    .expect("the invariant ignore-case answer"),
                pin,
                "{}: InvariantCultureIgnoreCase",
                name
            );
        }

        assert_eq!(
            ordinal_differs,
            vec![
                "nfc-name-under-an-nfd-query".to_string(),
                "nfd-name-under-an-nfc-query".to_string(),
                "a-join-control-in-the-name-and-not-in-the-query".to_string(),
                "a-join-control-in-the-query-and-not-in-the-name".to_string(),
                "a-combining-mark-separated-from-its-letter-by-a-join-control".to_string()
            ],
            "Ordinal and the pin's expression disagree on the two spellings and the \
             three join controls, and on nothing else"
        );
        assert!(
            culture_differs.is_empty(),
            "no culture comparison in the recording disagrees with the pin's expression"
        );
    }

    /// The rule that is not there, on the four pairs that say so. Accent folding,
    /// ß expansion and Æ expansion are each a plausible reading of "culture-aware
    /// prefix match" and each is false at the pin, so each is asserted here rather
    /// than left to the reader of the recording.
    #[test]
    fn nothing_is_folded_and_no_ligature_is_expanded() {
        let key = QueryKey::new("jose");
        assert!(
            !key.matches("José"),
            "an accented name is not found by a query without the accent"
        );
        assert!(
            !key.matches("jose\u{301}"),
            "nor by the decomposed spelling of the accent"
        );

        let key = QueryKey::new("josé");
        assert!(!key.matches("Jose"), "the mirror is false too");
        assert!(
            !QueryKey::new("strasse").matches("straße"),
            "no ß expansion"
        );
        assert!(
            !QueryKey::new("straße").matches("strasse"),
            "nor the reverse"
        );
        assert!(!QueryKey::new("aegir").matches("Ægir"), "no Æ expansion");
        assert!(!QueryKey::new("ægir").matches("aegir"), "nor the reverse");
    }

    /// Fifteen of the thirty recorded cases replayed through the cache pass, ids and
    /// all, and the fifteen left out named in `NOT_CACHE_PASS` below, where the test
    /// holds the list against the recording in both directions so the omission is a
    /// decision and not a number a reader takes on trust.
    ///
    /// Left out: `the-account-pass-takes-what-the-service-answers` and
    /// `an-entry-the-account-pass-returned-is-not-duplicated`, where the account
    /// service at 285-306 answers and the cache pass runs after it;
    /// `initialise-seeds-two-system-users-into-the-cache`, where the two system
    /// users `Init` adds are in the cache and not in the recorded seeds;
    /// `no-scene-answers-the-empty-list-and-makes-no-lookup`,
    /// `a-disabled-module-subscribes-nothing-and-is-never-asked` and
    /// `no-modules-section-raises-out-of-initialise`, where no handler runs at all;
    /// `no-account-service-answers-the-empty-list-over-a-matching-cache`, where the
    /// guard at 278-279 answers the empty list before either pass and so a matching
    /// entry is not searched; and the eight the recording runs under
    /// `ProbeHGModule`, where `HGUserManagementModule.AddAdditionalUsers` at 321 is a
    /// third pass this file does not answer for. Two of the eight are the "twice"
    /// shape: the base pass at 317 adds a resident and the HG pass at 84 adds the same
    /// resident again, so the answer carries one row per pass per person and a replay
    /// of the cache pass alone would carry half of it. The second of those two is the
    /// one whose domain spells its only accent the other way round, and it is the
    /// witness for the bare-domain branch of the HG matcher at 84, where the query's
    /// `e` plus U+0301 and the cached name's U+00E9 are one string to a culture and
    /// two to an ordinal.
    #[test]
    fn the_recorded_cache_pass_replays_over_every_seed_it_decides_alone() {
        let recording = recording();
        const CASES: &[&str] = &[
            "the-query-is-given-to-the-account-service-as-it-came",
            "the-cache-pass-matches-a-prefix-of-either-name",
            "the-cache-pass-matches-the-last-name-alone",
            "an-expired-entry-is-still-searched-until-a-sweep-takes-it",
            "an-entry-stamped-never-to-expire-is-searched-and-never-swept",
            "an-entry-with-a-future-stamp-is-searched-like-any-other",
            "a-zero-id-entry-is-skipped",
            "an-unknown-user-entry-is-skipped",
            "the-qualified-form-under-the-basic-module-finds-nobody",
            "an-accented-name-in-one-spelling-under-a-query-in-the-other",
            "an-accented-name-in-the-other-spelling-under-a-query-in-this-one",
            "a-name-without-the-accent-under-an-accented-query",
            "an-accented-name-under-a-query-without-the-accent",
            "the-dotted-capital-I-is-found-by-a-plain-query",
            "a-join-control-in-a-cached-name-is-no-difference-to-a-query-without-it",
        ];
        // The fifteen the loop below does not replay, named once. Seven drive a pass
        // this file does not answer for or never reach, and eight the recording runs
        // under `ProbeHGModule`; the assertion at the end of the test requires this
        // list and the names the recording leaves out to be the same set in both
        // directions, so a case the fixture gains or loses reddens here and not only
        // in the doc comment above.
        const NOT_CACHE_PASS: &[&str] = &[
            "the-account-pass-takes-what-the-service-answers",
            "an-entry-the-account-pass-returned-is-not-duplicated",
            "initialise-seeds-two-system-users-into-the-cache",
            "no-scene-answers-the-empty-list-and-makes-no-lookup",
            "a-disabled-module-subscribes-nothing-and-is-never-asked",
            "no-modules-section-raises-out-of-initialise",
            "no-account-service-answers-the-empty-list-over-a-matching-cache",
            "the-hypergrid-module-finds-a-cached-person-of-another-grid",
            "the-domain-form-lists-every-resident-of-the-grid-twice",
            "the-domain-form-finds-a-resident-whose-domain-spells-the-accent-the-other-way",
            "an-address-that-is-not-two-parts-adds-nobody",
            "a-url-the-framework-rejects-is-asked-of-nobody",
            "a-url-already-marked-bad-is-not-asked-again",
            "an-uncached-person-is-asked-of-the-other-world",
            "the-other-world-which-does-not-answer-adds-nobody",
        ];

        let all = search_block(&recording, "cases");
        assert_eq!(all.len(), 30, "the recording carries thirty cases");
        let replayed = CASES.len();

        for name in CASES {
            let case = all
                .iter()
                .copied()
                .find(|case| case["name"].as_str() == Some(name))
                .unwrap_or_else(|| panic!("the recording carries no case named {name}"));
            // Every case named above is one the base module answers, with no account
            // service in the answer, so the cache pass is the whole of it. Asserted
            // rather than assumed, because the assertion below compares an id set
            // against an answer that would otherwise carry another pass's rows.
            assert_eq!(
                case["module_type"].as_str().expect("the module type"),
                "ProbeModule",
                "{name}: the base module only"
            );
            assert!(
                case["accounts"]
                    .as_array()
                    .expect("the accounts")
                    .is_empty(),
                "{name}: no account service in the answer"
            );
            assert_eq!(
                cache_pass(case),
                answered_ids(case),
                "{name}: the cache pass replays the recorded answer"
            );
        }

        assert_eq!(
            replayed + 15,
            all.len(),
            "fifteen replayed and fifteen left out is the whole file"
        );

        // The fifteen are a named set and not a remainder, and the two directions are
        // held on their own with no length assertion between them, because one there
        // would make the second unreachable: a length plus "every named entry is left
        // out" already forces the two sets to be equal, so a name the recording no
        // longer carries could never be the one that reddens. Each loop is therefore
        // a mutation away from red alone — the first on a case the fixture gains that
        // the list does not name, the second on an entry the list holds and the
        // recording has lost.
        let named: Vec<&str> = NOT_CACHE_PASS.to_vec();
        let left_out: Vec<&str> = all
            .iter()
            .filter_map(|case| case["name"].as_str())
            .filter(|name| !CASES.contains(name))
            .collect();
        for name in &named {
            assert!(
                left_out.contains(name),
                "{name}: named as left out, and the recording replays it"
            );
        }
        for name in &left_out {
            assert!(
                named.contains(name),
                "{name}: left out by the recording, and not named above"
            );
        }
    }

    /// The two cases Q953's second item names, read out of the recording rather than
    /// restated here: `José` with one code point for the accented E found by the
    /// spelling with two, and the other way round.
    ///
    /// These are the same two the pair list holds, and they are asserted again
    /// because they are asked end to end — a whole recorded case, seeds and query
    /// and answer — and because they are the reason the composing step is in the
    /// rule at all.
    #[test]
    fn one_code_point_finds_the_spelling_with_two_and_the_other_way_round() {
        let recording = recording();
        let all = search_block(&recording, "cases");
        let case = |name: &str| {
            all.iter()
                .copied()
                .find(|case| case["name"].as_str() == Some(name))
                .unwrap_or_else(|| panic!("the recording carries no case named {name}"))
        };

        let one = case("an-accented-name-in-one-spelling-under-a-query-in-the-other");
        assert_eq!(
            one["seeds"][0]["first_codepoints"]
                .as_str()
                .expect("the code points"),
            "U+004A U+006F U+0073 U+00E9",
            "the name carries U+00E9 in one code point"
        );
        assert_eq!(
            one["query_codepoints"].as_str().expect("the code points"),
            "U+006A U+006F U+0073 U+0065 U+0301",
            "the query carries the acute in a second code point"
        );
        assert_eq!(cache_pass(one), answered_ids(one));
        assert_eq!(answered_ids(one).len(), 1, "and it is found");

        let other = case("an-accented-name-in-the-other-spelling-under-a-query-in-this-one");
        assert_eq!(
            other["seeds"][0]["first_codepoints"]
                .as_str()
                .expect("the code points"),
            "U+006A U+006F U+0073 U+0065 U+0301",
            "the name carries the acute in a second code point"
        );
        assert_eq!(
            other["query_codepoints"].as_str().expect("the code points"),
            "U+004A U+006F U+0073 U+00E9",
            "the query carries U+00E9 in one code point, with a capital 310 lower-cases away"
        );
        assert_eq!(cache_pass(other), answered_ids(other));
        assert_eq!(
            answered_ids(other).len(),
            1,
            "and it is found the other way round"
        );

        // And the two that decide whether the accent is a difference at all, both
        // of them recorded as nobody.
        for name in [
            "a-name-without-the-accent-under-an-accented-query",
            "an-accented-name-under-a-query-without-the-accent",
        ] {
            let found = case(name);
            assert_eq!(cache_pass(found), answered_ids(found), "{name}");
            assert!(answered_ids(found).is_empty(), "{name} finds nobody");
        }
    }

    /// U+0130 taken apart: what the pin's lower-casing does to it, what this file's
    /// does, and why the two are now the same.
    ///
    /// This is the row the review named — `İstanbul` under `istanbul` — and the one
    /// that made this file answer the opposite of the pin, because Rust's own case map
    /// lower-cases U+0130 to `i` U+0307 and the pin's lower-cases it to a single `i`.
    /// [`CASE_DELTA`] holds the twenty-one code points where the two maps differ over
    /// U+0000..U+10FFFF; this test is the recording's half of that measurement, and it
    /// says so in three parts: which of the seventeen pairs carry U+0130, what each
    /// side keys to, and what is *not* folded away.
    ///
    /// The last part matters because a lower-casing that dropped everything would
    /// answer the row too. U+0307 is not in the ignorable set the pin's own expression
    /// measured: 111 of the 112 code points in U+0300..U+036F came out of that scan as
    /// differences, U+034F being the one that did not, and that is what makes an
    /// accent a difference. A query carrying the dot is therefore a difference and not
    /// a match, exactly as a query carrying U+0301 is.
    #[test]
    fn the_dotted_capital_i_lowers_to_one_code_point_and_a_plain_query_finds_it() {
        let recording = recording();
        let pairs = search_block(&recording, "culture.pairs");
        let pair = pairs
            .iter()
            .find(|pair| pair["name"].as_str() == Some("a-dotted-capital-I-under-a-plain-i"))
            .expect("the dotted capital I row");

        // The recording's own lower-cased form, read back out of the file.
        assert_eq!(
            pair["lower_first_codepoints"]
                .as_str()
                .expect("the code points"),
            "U+0069 U+0073 U+0074 U+0061 U+006E U+0062 U+0075 U+006C",
            "en-US lower-cases U+0130 to a single U+0069"
        );

        // Which of the seventeen carry it, on the name side.
        let dotted: Vec<&str> = pairs
            .iter()
            .filter(|pair| {
                pair["first_codepoints"]
                    .as_str()
                    .expect("the code points")
                    .split(' ')
                    .any(|code| code == "U+0130")
            })
            .map(|pair| pair["name"].as_str().expect("the pair's name"))
            .collect();
        assert_eq!(
            dotted,
            vec![
                "a-dotted-capital-I-under-a-plain-i",
                "a-dotted-capital-I-pek",
                "a-dotted-capital-I-in-the-middle-of-a-name"
            ],
            "three of the seventeen carry U+0130 in the name"
        );
        for row in &pairs {
            let name = row["name"].as_str().expect("the pair's name");
            assert_eq!(
                row["lower_is_invariant"].as_bool().expect("the flag"),
                !dotted.contains(&name),
                "{name}: ToLowerInvariant leaves the capital alone on the name rows only"
            );
        }

        // What this file keys the three of them to, and the recording's own string
        // beside the first.
        assert_eq!(key("İstanbul"), "istanbul");
        assert_eq!(key("İpek"), "ipek");
        assert_eq!(key("Maİle"), "maile");
        assert_eq!(
            key("İstanbul"),
            pair["lower_first"]
                .as_str()
                .expect("the recorded lower-cased name"),
            "the eight code points, and the string the recording holds beside them"
        );

        // The row the review named, and the two spellings it asked about.
        assert!(
            QueryKey::new("istanbul").matches("İstanbul"),
            "the row the pin answers true, which this file answered false before the \
             case-delta table landed"
        );
        assert!(
            QueryKey::new("ipek").matches("İpek"),
            "and the second spelling the review asked about"
        );
        assert!(
            QueryKey::new("istanbul").matches("istanbul"),
            "and a name without the capital is found by the same query"
        );

        // What is not folded: the dot is a difference, as the acute is.
        assert!(
            !QueryKey::new("i\u{307}stanbul").matches("İstanbul"),
            "U+0307 is not ignorable at the pin, so a query carrying it is a difference"
        );
        assert!(
            !QueryKey::new("i\u{307}stanbul").matches("istanbul"),
            "and the same for a name without the capital"
        );
    }

    /// An empty query matches every name the recording holds, which is the pair the
    /// recording marks and the case the row bound exists for.
    ///
    /// Asserted over every seed in the whole file rather than over the one pair,
    /// because that is the shape a viewer produces by clearing the picker's search
    /// box and it is the one query whose answer is unbounded before
    /// `MAX_PICKER_ROWS` cuts it.
    #[test]
    fn an_empty_query_matches_every_cached_name_in_the_whole_file() {
        let recording = recording();
        let all = search_block(&recording, "cases");
        let key = QueryKey::new("");
        let mut seeds = 0usize;

        for case in all {
            for seed in case["seeds"].as_array().expect("the seeds") {
                if seed["unknown"].as_bool() == Some(true) {
                    continue;
                }
                seeds += 1;
                assert!(
                    key.matches(seed["first"].as_str().expect("the first name"))
                        || key.matches(seed["last"].as_str().expect("the last name")),
                    "{}: {} {} is not found by the empty query",
                    case["name"].as_str().expect("the case name"),
                    seed["first"].as_str().expect("the first name"),
                    seed["last"].as_str().expect("the last name")
                );
            }
        }

        assert_eq!(
            seeds, 33,
            "the whole file was read: thirty cases carry thirty-three seeds that are \
             not unknown users, and a read that stopped short reddens here"
        );
    }
}
