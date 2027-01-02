// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT
//
// The rule this file answers is the one the pin gives one cached name and one
// people-search query at
//   Source/OpenSim.Region.CoreModules/Framework/UserManagement/UserManagementModule.cs 310, 317-318
//   OpenSim-NGC/OpenSim-Tranquillity @ 7dbaf74dd6d4c520d31875b7e37a31fade29323a
// referenced, not ported: no C# source is in this file. The three tables below are
// measurements taken by *running* the pin's own expression on the runtime the
// recording's `runtime` field names, and not source read off it, so there is no .NET
// Foundation notice to carry — the reading
// `notice/q953-name-prefix-normalization.md` gives to the fixture's other measured
// fields, and the entry is where the three tables, the probe that produced each and
// the pin each was taken at are recorded. What was measured at the pin is which
// comparison the one-argument `StartsWith` at 317-318 behaves as, over the twenty-five
// pairs `tools/profiles-oracle/PickerCases.cs` records under `search.culture.pairs`
// in `fixtures/avatar-picker/picker.json` and over the 956-row corpus it records under
// `search.culture.boundary`, with the culture a region installs and not the invariant
// one a bare console run would give; which code points that same comparison weighs as
// having no weight at all, asked of every code point in U+0000..U+10FFFF and recorded
// under `search.culture.ignorable`; and which code points it weighs as nothing at the
// primary level and something at the secondary one, asked the same way and recorded
// under `search.culture.mark`. The implementation is `icu_normalizer` 2.4.0, copyright
// Unicode, Inc. 2020-2024, Unicode-3.0 — the licence `icu_collator` already carries in
// this crate — and the notice entry records the crate, the measurement and what the
// three tables cost.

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
//! than a guess. Twenty-five pairs carry the name and the query in both Unicode
//! spellings of one accented letter, carry four dotted capital Is and six join
//! controls, carry the lower-cased form of each side under both `ToLower` and
//! `ToLowerInvariant`, and carry the pin's own expression against six comparisons.
//! The expression agrees with `CurrentCulture`, `CurrentCultureIgnoreCase`,
//! `InvariantCulture` and `InvariantCultureIgnoreCase` on all twenty-five and
//! disagrees with `Ordinal` and `OrdinalIgnoreCase` on ten of them, in three groups:
//! the three whose two sides are two spellings of one accented letter, the four whose
//! two sides differ by a U+200C join control one side carries and the other does not,
//! and the three whose first letter carries a mark under it. So the comparison is not
//! accent-folding — an accented name under a query without the accent is false, and
//! the mirror is false — does not expand ß to ss or Æ to ae, and an empty query
//! matches everything, which is the case `MAX_PICKER_ROWS` in
//! `crates/ferroan-region/src/avatar_picker.rs` exists for.
//!
//! The third group is the one the review's FIX named, and it is not about spelling:
//! `عَلِيّ` under `ع` is false at the pin and true under every comparison of code
//! points, because the code-point prefix holds and the difference is *where the prefix
//! ends*. That is a question about collation elements, and the next paragraph is why
//! the rule below walks them rather than comparing strings.
//!
//! The rule, and why each of its steps is the step it is. **Lower-case both sides** the
//! way 310's and 317's own `ToLower` does, which is en-US's case mapping and not
//! Unicode's full mapping — the two differ on twenty-one code points, measured over
//! all of U+0000..U+10FFFF, and [`CASE_DELTA`] is the whole of that difference. **Then
//! an empty query answers true and nothing further is asked**, because the pin answers
//! it twice over before any collation happens: `String.Comparison.cs` 1097 returns on
//! `value.Length == 0` and `CompareInfo.IsPrefix` at `CompareInfo.cs` 534 returns on
//! `prefix.IsEmpty`, both ahead of the walk. **Then both sides become element
//! streams** — the collator's iterator yields one element per code point except that a
//! code point with a canonical decomposition yields the decomposition's, and U+00E9 is
//! the case the recording measures: `jos\u{00E9}` under `jose` is false and
//! `jose\u{0301}` under `jos\u{00E9}` is true, which no comparison of code points
//! answers both ways. **Then the two streams are walked in lockstep** as
//! `SimpleAffix_Iterators` at `pal_collation.c` 1081-1147 walks them, an ignorable on
//! either side holding the other in place rather than being dropped from it. **And
//! when the query's stream runs out the name's next element alone decides**, at
//! 1110-1122: the name ran out too, or its next element is ignorable, or that element
//! weighs as nothing at the primary level and something at the secondary one —
//! [`MARK`] — and only the third of the four answers false.
//!
//! Why the walk is over elements and not over code points is the whole of the FIX, and
//! it is why this file no longer composes anything. A code-point rule has one boundary
//! and the collation has one element past it, and the two part company wherever a code
//! point carries more than one element or a mark follows the letter the query ends on.
//! Composing both sides to NFC and comparing ordinally got the six spelling pairs
//! right and the boundary pairs wrong in both directions: `عَلِيّ` under `ع` true where
//! the pin says false, and `a` and U+0301 under a query of `á` false where the pin says
//! true, because composing turns the name's first two code points into one code point
//! the query does not hold. The walk loses neither: the two spellings of one accented
//! letter meet element for element, and the boundary is the element after the query's.
//!
//! Why not the collator this crate's neighbour uses. `crates/ferroan-client/src/pick_order.rs`
//! answers a different question with `icu_collator` — the order two whole names
//! leave in, for the twenty-pick cut — and `icu_collator` has no prefix test to reach:
//! a prefix scan cannot be done by slicing a collation that is not code-point aligned,
//! so the query would have to be weighed against each name's whole weight and asked
//! whether it is a prefix of it, which is a question the library does not answer.
//! Seven settings were run against the seventeen pairs then recorded and none answered
//! them all.
//!
//! The three tables below are not the shape that objection was against. A table of
//! ranks per character built from a handful of pairs is a guess with the guesses
//! hidden in it, and Q860's three reviews each found another pair of names wrong
//! under one. [`IGNORABLE`], [`MARK`] and [`CASE_DELTA`] are each the whole of a
//! measured set: the first is every code point a scan of U+0000..U+10FFFF found the
//! comparison weighing as nothing, the second is every code point it found weighing as
//! nothing at the primary level and something at the secondary, and the third is every
//! code point where two whole-range lower-casing maps — .NET 10.0.15's and Rust
//! 1.100's — differ, 21 lines out of 1,112,064. None is a sample, and the tests that
//! compare the first two with the recording element by element mean neither can
//! quietly become one.
//!
//! What this file no longer claims. It used to record U+0130, the dotted capital I,
//! as a divergence left standing: en-US lower-cases it to a single U+0069, Rust's
//! `to_lowercase` follows Unicode's full mapping and gives U+0069 U+0307, and a C#
//! region found `İstanbul` for the query `istanbul` while this one did not. It is
//! settled now, by [`CASE_DELTA`], and the recording's three dotted-I rows and the
//! row for a dotted capital I in the query are what the settlement is measured
//! against. What is left standing is not a divergence but a dependency: the three
//! tables are functions of the runtime the recording's `runtime` field names, so a pin
//! move that carries a new ICU or a new Unicode re-measures them, and the notice entry
//! says so beside each. The 956-row corpus is the same kind of dependency and the
//! wider witness: it is the rule's own answers, row for row, over an alphabet chosen so
//! that every branch of the four at 1110-1122 is reached.
//!
//! What the walk still answers wrong, and the item that closes it. The walk answers in
//! **written order**, one element per code point, and a script whose collation does not
//! leave its letters in the order they are written is answered by position and not by
//! collation. Two classes do that: a **leading vowel** written before the consonant it
//! belongs to and sorted by it — Thai U+0E40, U+0E42, U+0E44, Lao U+0EC0, U+0EC2 — and a
//! **contraction**, letters the collation weighs as one, which no written-order walk can
//! see at all. The consequence runs in **both directions**. The review of 1 January named
//! two names: `เกษม`, U+0E40 U+0E01 U+0E29 U+0E21, under `เ` is false at the pin and true
//! here and under `ก` the other way round, and `สมเกียรติ`, U+0E2A U+0E21 U+0E40 U+0E01
//! U+0E35 U+0E22 U+0E23 U+0E15 U+0E34, under `สมเ` is false at the pin and true here.
//! Thirty-four pairs — those three, the shapes around both names, the other Thai leading
//! vowels in both written orders, two Lao strings, two Latin controls — asked of the pin's
//! own expression three ways at Pin10 under en-US on .NET 10.0.15 and of
//! [`QueryKey::matches`] once, give **fifteen divergences and nineteen agreements**, eight
//! true here and false at the pin and seven the other way, with **no difference between
//! `StartsWith` and `CompareInfo.IsPrefix`** on any of the thirty-four, so the divergence
//! is the walk's and not the route's. The spelling กไ, its vowel written *after* its
//! consonant, agrees on all three of its rows, which puts the cause on the vowel's
//! position and not on its presence. The 956-row corpus cannot see any of it — its twelve
//! atoms and five triple atoms hold no code point in U+0E00..U+0EFF, and neither does the
//! whole of `fixtures/avatar-picker/picker.json` — and what the reordering *is* is not
//! measured here, three of the fifteen rows not being explained by the vowel simply
//! taking its consonant's place. **Q987** closes it, in the element stream and not in the
//! comparison, so that both sides go through one door, and measures the contraction class
//! there; `docs/found/Q953.md` section 9 carries the fifteen rows.
//!
//! No bound is added here and none is owed. The query reaches this file from the
//! (26) packet's `Data.Name` and is bounded where the circuit decodes it, the names
//! it is tested against are the ones `region.name-cache` already holds to 8,192, and
//! an element stream is a function of one of those two, so it is bounded by a constant
//! multiple of an already-bounded quantity. That claim used to be stated more
//! strongly and was false: it said a stream is never longer than the lower-cased
//! string it replaces, because NFC composes and does not expand. NFC does not only
//! compose, and a decomposition does not only widen. U+0344 COMBINING GREEK DIALYTIKA
//! AND TONOS has no composed form and its canonical decomposition is U+0308 U+0301,
//! two bytes to four, so a stream can be longer than the string it replaces. The
//! widest widening of the whole pipeline, measured over every code point in
//! U+0000..U+10FFFF, is a factor of exactly **three**, at two code points: U+0390 GREEK
//! SMALL LETTER IOTA WITH DIALYTIKA AND OXIA, two bytes whose canonical decomposition
//! is U+0399 U+0308 U+0301 and six bytes, and U+1D160 MUSICAL SYMBOL EIGHTH NOTE, four
//! bytes to U+1D158 U+1D165 U+1D16E and twelve. Nothing in the range widens by more
//! than three times, so repeating either keeps the ratio at exactly three and three is
//! the figure a whole name reaches. The widest *count* is four code points and not
//! three, at U+01F82, whose decomposition is U+03B1 U+0313 U+0300 U+0345; the byte
//! figure is the one a bound is made of and it is three. [`culture_lower`] widens nothing at all, and the
//! measurement behind that is the pin's own API and not a character's.
//! `UserManagementModule.cs` 310 and 317 call `String.ToLower()`, which returns a
//! string and can widen; `char.ToLower` returns a `char` and cannot, so a map built
//! with it witnesses nothing about widening. Taken over every code point in
//! U+0000..U+10FFFF under the culture the pin installs, **zero** of them widen, and
//! the one code point the workspace's pinned 1.100.0 widens is U+0130, which
//! [`CASE_DELTA`] maps to a single U+0069. A query key is therefore at most 765 bytes
//! of content — three times the 255 `AvatarPickerRequest.Data.Name` carries as a
//! `Variable 1` field (`crates/ferroan-protocol/message_template.msg` 537-540) — and at
//! most 765 elements, every element being at least one byte of that content; a name key
//! at most three times the name's own UTF-8 length on both counts. All of it is derived
//! from bounds already reported and none of it adds one.
//! `notice/q953-name-prefix-normalization.md` records the probe beside the figure. The
//! rows one answer may carry stay cut at `MAX_PICKER_ROWS`, reported, which is where the
//! pin's own unbounded cache scan is bounded.

use icu_normalizer::{DecomposingNormalizer, DecomposingNormalizerBorrowed};

/// The NFD normalizer, held for the life of the process.
///
/// [`DecomposingNormalizer::new_nfd`] is a `const fn` over the compiled-in tables the
/// `compiled_data` feature carries, so there is nothing to build, no locale to
/// resolve and no options to choose — unlike the collator in `pick_order.rs`, which
/// takes a locale and a set of preferences and answers a [`Result`]. A `static` is
/// therefore the whole of the initialisation and no fallback path is needed: there
/// is no input that can make it fail, because no input reaches it.
///
/// NFD and not NFC, because what the walk compares is elements and not composed code
/// points: a side of the test is taken apart, one code point at a time, into the
/// elements the collator's iterator yields for it, and composition is the one step
/// that would put two elements back into the one code point the other side does not
/// hold. [`push_element`] is where the difference is spent, and the two normalizers
/// are the only difference between the two rules.
///
/// Neither normalizer strips an ignorable code point: NFD maps U+200C to itself, and
/// `Decomposition::new_with_supplements` is handed `IgnorableBehavior::Unsupported`,
/// which is what leaves the join control in the stream for the two lookups at
/// `pal_collation.c` 1127 and 1131 to skip.
static NFD: DecomposingNormalizerBorrowed<'static> = DecomposingNormalizer::new_nfd();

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

/// The code points whose collation element weighs as nothing at the primary level and as
/// something at the secondary one: the marks 317 turns away at the *boundary* of a prefix.
///
/// This is the second of the two sets the boundary needs and the one [`IGNORABLE`] does not
/// reach. The one-argument `StartsWith` at `UserManagementModule.cs` 317 is
/// `String.Comparison.cs` 1087's `CompareInfo.IsPrefix(this, value, CompareOptions.None)`,
/// which `CompareInfo.Icu.cs` 314 sends to `GlobalizationNative_StartsWith`, which
/// `pal_collation.c` 1225 sends to `SimpleAffix` and 1082 to `SimpleAffix_Iterators`. That
/// routine walks the query's collation elements and the name's in lockstep, dropping the
/// ignorable ones on both sides and comparing the rest at the collator's own strength, and
/// when the query runs out it decides on the name's **next element alone**, at 1110-1122:
///
/// - the name ran out too — true;
/// - the name's next element is ignorable — true, and the comment beside it is
///   `"o\u{0000}".StartsWith("o")`;
/// - its primary weight is zero and its secondary weight is not — **false**, and the comment
///   beside that is `"o\u{0308}".StartsWith("o")`;
/// - anything else — true.
///
/// The third line is this table and the second is [`IGNORABLE`]'s, which is why the two sets
/// are disjoint — 678 and 962 code points with none in both — and why a join control between
/// a letter and its mark answers true where the mark alone answers false. The two pairs
/// `a-join-control-between-a-letter-and-its-mark` and
/// `a-mark-then-a-join-control-after-the-match` are that difference and nothing else.
///
/// 678 code points in 163 ranges, measured by asking the boundary question of every code
/// point in U+0000..U+10FFFF under en-US on .NET 10.0.15: does `("Qa" + c + "Zb")` **not**
/// begin with `"Qa"`? The probe string is the ignorable measurement's with the tail taken
/// off, so a hit can only come from `c`. `tools/profiles-oracle/PickerCases.cs`'s `MarkRow`
/// now writes the same measurement into the fixture's `search.culture.mark` field, and
/// `the_mark_table_is_the_measured_one_and_the_lookup_finds_it` holds this table against
/// that field element by element. Two counts beside the ranges say the branch looks at one
/// element and no further: a join control placed *before* `c` makes the probe answer true
/// for every code point, because the ignorable branch returns before this test is reached,
/// and one placed *after* `c` makes it answer false for exactly these 678 and no others.
///
/// It is not the set of combining marks, and the difference is measured rather than assumed.
/// Python's `unicodedata` gives 934 code points a nonzero canonical combining class over the
/// same range; 458 of them are here and 476 are not, U+093F the Devanagari vowel sign I among
/// them, because it carries a primary weight of its own in this collation and so fails the
/// first half of the test. `a-spacing-mark-with-a-primary-weight-of-its-own` is the pair in
/// the recording that says so. The consequence for a port is that [`is_mark`] is not a
/// property of a code point and cannot be read off one: it is the collator's own weight
/// table, U+093F carries a primary weight of its own where a combining class says a mark
/// carries none, and a code point outside it can still decompose into elements that are
/// marks. Which is why the test that compares it with the recording element by element is
/// the only thing keeping the two from drifting apart.
///
/// The table is re-measured whenever the pin moves, for the reason [`IGNORABLE`]'s doc gives:
/// it is a function of the runtime the recording's `runtime` field names and not of the C#
/// source. The probe, both figures and the two join-control counts are in
/// `notice/q953-name-prefix-normalization.md`.
static MARK: [(u32, u32); 163] = [
    (0x00300, 0x0034E),
    (0x00350, 0x00362),
    (0x00483, 0x00487),
    (0x005B0, 0x005BC),
    (0x005BF, 0x005BF),
    (0x005C1, 0x005C2),
    (0x005C7, 0x005C7),
    (0x0064B, 0x0065F),
    (0x00670, 0x00670),
    (0x00711, 0x00711),
    (0x00730, 0x0073F),
    (0x00741, 0x00742),
    (0x00745, 0x00746),
    (0x007EB, 0x007F3),
    (0x007FD, 0x007FD),
    (0x00818, 0x00819),
    (0x0081C, 0x0082D),
    (0x00859, 0x0085B),
    (0x00897, 0x00897),
    (0x0089E, 0x0089F),
    (0x008E3, 0x008E9),
    (0x008F0, 0x008F2),
    (0x008F4, 0x00903),
    (0x0093C, 0x0093C),
    (0x00953, 0x00954),
    (0x00981, 0x00983),
    (0x009BC, 0x009BC),
    (0x009FE, 0x009FE),
    (0x00A01, 0x00A03),
    (0x00A3C, 0x00A3C),
    (0x00A70, 0x00A71),
    (0x00A81, 0x00A83),
    (0x00ABC, 0x00ABC),
    (0x00AFA, 0x00AFF),
    (0x00B01, 0x00B03),
    (0x00B3C, 0x00B3C),
    (0x00B55, 0x00B55),
    (0x00B82, 0x00B82),
    (0x00C00, 0x00C04),
    (0x00C3C, 0x00C3C),
    (0x00C81, 0x00C83),
    (0x00CBC, 0x00CBC),
    (0x00CF3, 0x00CF3),
    (0x00D00, 0x00D03),
    (0x00D81, 0x00D83),
    (0x00E47, 0x00E4E),
    (0x00EC8, 0x00ECE),
    (0x00F39, 0x00F39),
    (0x00F7E, 0x00F7F),
    (0x00F82, 0x00F83),
    (0x01036, 0x01038),
    (0x0135D, 0x0135F),
    (0x017C6, 0x017D1),
    (0x017DD, 0x017DD),
    (0x01939, 0x0193B),
    (0x01A74, 0x01A7C),
    (0x01AB0, 0x01ABE),
    (0x01AC1, 0x01ACB),
    (0x01ACF, 0x01ADD),
    (0x01AE0, 0x01AEB),
    (0x01B00, 0x01B04),
    (0x01B34, 0x01B34),
    (0x01B80, 0x01B82),
    (0x01BE6, 0x01BE6),
    (0x01C37, 0x01C37),
    (0x01CED, 0x01CED),
    (0x01CF2, 0x01CF3),
    (0x01DC0, 0x01DC9),
    (0x01DCB, 0x01DD1),
    (0x01DF5, 0x01DFF),
    (0x020D0, 0x020F0),
    (0x02CEF, 0x02CF1),
    (0x0302A, 0x0302F),
    (0x03099, 0x0309A),
    (0x0A66F, 0x0A66F),
    (0x0A67C, 0x0A67D),
    (0x0A6F0, 0x0A6F1),
    (0x0A80B, 0x0A80B),
    (0x0A880, 0x0A881),
    (0x0A8C5, 0x0A8C5),
    (0x0A92B, 0x0A92D),
    (0x0A980, 0x0A983),
    (0x0A9B3, 0x0A9B3),
    (0x0AABF, 0x0AABF),
    (0x0AAC1, 0x0AAC1),
    (0x0ABEC, 0x0ABEC),
    (0x0FB1E, 0x0FB1E),
    (0x0FC5E, 0x0FC63),
    (0x0FCF2, 0x0FCF4),
    (0x0FE20, 0x0FE20),
    (0x0FE22, 0x0FE22),
    (0x0FE27, 0x0FE27),
    (0x0FE29, 0x0FE29),
    (0x0FE2E, 0x0FE2E),
    (0x0FE70, 0x0FE72),
    (0x0FE74, 0x0FE74),
    (0x0FE76, 0x0FE7F),
    (0x0FF9E, 0x0FF9F),
    (0x101FD, 0x101FD),
    (0x10A0D, 0x10A0F),
    (0x10A38, 0x10A3A),
    (0x10AE5, 0x10AE6),
    (0x10D24, 0x10D27),
    (0x10D6A, 0x10D6D),
    (0x10EAB, 0x10EAC),
    (0x10EFA, 0x10EFA),
    (0x10EFC, 0x10EFC),
    (0x10F46, 0x10F50),
    (0x10F82, 0x10F85),
    (0x11000, 0x11002),
    (0x11080, 0x11082),
    (0x110BA, 0x110BA),
    (0x11100, 0x11102),
    (0x11173, 0x11173),
    (0x11180, 0x11182),
    (0x111C9, 0x111CC),
    (0x111CF, 0x111CF),
    (0x11234, 0x11234),
    (0x11236, 0x11237),
    (0x1123E, 0x1123E),
    (0x112DF, 0x112DF),
    (0x112E9, 0x112E9),
    (0x11300, 0x11303),
    (0x1133B, 0x1133C),
    (0x113CA, 0x113CA),
    (0x113CC, 0x113CD),
    (0x113D2, 0x113D2),
    (0x11443, 0x11446),
    (0x1145E, 0x1145E),
    (0x114BF, 0x114C1),
    (0x114C3, 0x114C3),
    (0x115BC, 0x115BE),
    (0x115C0, 0x115C0),
    (0x1163D, 0x1163E),
    (0x11640, 0x11640),
    (0x116AB, 0x116AC),
    (0x116B7, 0x116B7),
    (0x11837, 0x11838),
    (0x1183A, 0x1183A),
    (0x1193B, 0x1193C),
    (0x11943, 0x11943),
    (0x119DE, 0x119DF),
    (0x11A33, 0x11A33),
    (0x11A35, 0x11A39),
    (0x11A96, 0x11A98),
    (0x11C3C, 0x11C3E),
    (0x11CB5, 0x11CB6),
    (0x11D40, 0x11D43),
    (0x11D95, 0x11D96),
    (0x11F00, 0x11F01),
    (0x11F03, 0x11F03),
    (0x11F5A, 0x11F5A),
    (0x1612D, 0x1612D),
    (0x16AF0, 0x16AF4),
    (0x16B30, 0x16B36),
    (0x16FF0, 0x16FF1),
    (0x1BC9D, 0x1BC9E),
    (0x1E130, 0x1E136),
    (0x1E2AE, 0x1E2AE),
    (0x1E2EC, 0x1E2EF),
    (0x1E4EC, 0x1E4EF),
    (0x1E5EE, 0x1E5EF),
    (0x1E944, 0x1E94A),
];

/// Whether `code` is one of the code points 317 turns away at the boundary of a prefix.
///
/// Eight comparisons at most over 163 ranges, and the same search [`ignorable`] makes over
/// 88 — the start of each range and not the range, for the reason its doc gives. It is
/// asked of one element and no more. [`walks`] reaches it once the query's stream has run
/// out, on the name's next element, which is the branch at `pal_collation.c` 1118 and the
/// only one of the four at 1110-1122 that answers false; the two lookups answer false of
/// the absence of an element, so the four branches are this one test and nothing else.
fn is_mark(code: u32) -> bool {
    let index = match MARK.binary_search_by(|&(low, _)| low.cmp(&code)) {
        Ok(index) => index,
        Err(0) => return false,
        Err(index) => index - 1,
    };
    let (low, high) = MARK[index];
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
/// keyed the way [`collect`] keys. The difference is observable and not theoretical: the
/// pin finds a cached last name of `İstanbul` for the qualified query
/// `first.istanbul@grid.example`, because 92 lower-cases both sides to `istanbul` and
/// 99 compares them, while a port that lower-cased with Unicode's full mapping would
/// compare `i\u{307}stanbul` against `istanbul` and answer false. It is also why
/// [`collect`] is not folded into this function: 99 is an ordinal equality on the
/// lower-cased string, and [`collect`] hands back an element stream whose ignorables
/// [`walks`] needs to find in place rather than already gone.
pub fn culture_lower(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for code in text.chars() {
        push_lowered(code, &mut out);
    }
    out
}

/// One code point's elements: the canonical decomposition of it, or the code point
/// itself where it has none.
///
/// The collator's iterator yields more than one element for a code point that has a
/// canonical decomposition, and U+00E9 is the case the recording measures: `jos\u{00E9}`
/// under `jose` answers false and `jose\u{0301}` under `jos\u{00E9}` answers true, and
/// no comparison of code points answers both ways. So a side of the test is a stream of
/// elements and not a string, and the stream is built **one code point at a time**
/// because that is what `ucol_next` is — it is handed one code point and answers that
/// code point's elements — and canonical reordering across code points is not part of
/// it. The corpus cannot separate the two readings and
/// `the_corpus_does_not_separate_the_two_readings_of_the_element_stream` records that it
/// cannot: all 956 rows answer the same under a per-code-point decomposition and under a
/// whole-string NFD. The per-code-point one is what the source says.
fn push_element(element: char, out: &mut Vec<u32>) {
    if element.is_ascii() {
        // No code point below U+0080 has a canonical decomposition, and a cached name is
        // mostly ASCII, so the common case is a push and not a normalisation.
        out.push(element as u32);
        return;
    }
    let mut utf8 = [0u8; 4];
    out.extend(
        NFD.normalize(element.encode_utf8(&mut utf8))
            .chars()
            .map(|code| code as u32),
    );
}

/// One side of the test as the collator sees it: every code point's lower-casing and
/// then the canonical decomposition of that lower-casing, taken one code point at a
/// time.
///
/// Nothing is dropped here, and in particular not the ignorable code points, because
/// [`walks`] has to *see* them: `pal_collation.c` 1116 answers true on an ignorable that
/// is still holding the query, and a strip that removed them from both sides would
/// answer whatever came after the ignorable instead. A join control between a letter and
/// its mark is the boundary and the mark is not, which is the pair
/// `a-join-control-between-a-letter-and-its-mark` against
/// `a-mark-then-a-join-control-after-the-match`, and the difference is the two lookups at
/// 1127 and 1131 skipping one side without moving the other.
fn collect(text: &str) -> Vec<u32> {
    let mut out = Vec::with_capacity(text.len());
    let mut lowered = String::with_capacity(4);
    for code in text.chars() {
        lowered.clear();
        push_lowered(code, &mut lowered);
        for element in lowered.chars() {
            push_element(element, &mut out);
        }
    }
    out
}

/// `SimpleAffix_Iterators`, `pal_collation.c` 1081-1147, over two element streams.
///
/// The two are walked in lockstep. An ignorable on the query's side is skipped without
/// the name moving — 1127, `moveSource = false` — and an ignorable on the name's side is
/// skipped without the query moving — 1131, `movePattern = false` — so neither is ever
/// compared against the other and neither is ever dropped from its stream. Anything else
/// is compared as itself at 1135. When the query's stream runs out the name's **next
/// element alone** decides, at 1110-1122, and the four branches are one test: the name
/// ran out too, or its next element is ignorable, or that element weighs as nothing at
/// the primary level and something at the secondary one. [`is_mark`] and [`ignorable`]
/// both answer false of the absence of an element, which is `UCOL_NULLORDER`, so the
/// first two branches and the fourth are that one test's false and the third is its
/// true. A query whose elements are all ignorable is not the empty query and does not
/// take the short circuit at [`QueryKey::matches`]: it walks to the end of its own stream
/// and then decides on the name's first element, which is a different answer for a
/// mark-initial name and the reason the short circuit tests the stream and not the name.
fn walks(pattern: &[u32], source: &[u32]) -> bool {
    let mut key = 0usize;
    let mut at = 0usize;
    loop {
        let element = match pattern.get(key) {
            Some(&element) => element,
            None => return !source.get(at).is_some_and(|&next| is_mark(next)),
        };
        if ignorable(element) {
            key += 1;
            continue;
        }
        match source.get(at) {
            None => return false,
            Some(&next) if ignorable(next) => at += 1,
            Some(&next) => {
                if element != next {
                    return false;
                }
                key += 1;
                at += 1;
            }
        }
    }
}

/// One people-search query, keyed once for the search that asks it.
///
/// This is `string q = query.ToLower();` at `UserManagementModule.cs` 310, and the
/// reason it is a type and not a `String` is the same reason 310 is a line outside
/// the loop at 311 and not one inside it: the key is built once per search and
/// every name the cache holds is tested against that one key. [`QueryKey::matches`]
/// takes no query of its own, so a caller cannot key a name against a second,
/// differently-spelled query and get an answer 317 would not give.
///
/// What it holds is the query's own element stream, [`collect`], and not a string,
/// because what 317 compares is elements and not code points. The stream is empty for
/// the empty query and for nothing else: [`push_lowered`] gives every code point at
/// least one lower-cased code point and [`push_element`] at least one element, so the
/// stream is empty exactly when the query is, which is the case the pin answers true on
/// before any collation happens.
#[derive(Debug)]
pub struct QueryKey(Vec<u32>);

impl QueryKey {
    /// Key one query: lower-cased the way en-US lower-cases it and then taken apart
    /// into the elements the collator's iterator would yield for it. The empty query
    /// keys to the empty stream, which [`QueryKey::matches`] answers true on before it
    /// walks anything.
    pub fn new(query: &str) -> Self {
        Self(collect(query))
    }

    /// Whether one cached name begins with this key, which is the test at
    /// `UserManagementModule.cs` 317-318 gives for one side of its two disjuncts.
    ///
    /// The empty query first, because the pin answers it twice over before it collates:
    /// `String.Comparison.cs` 1097 returns true on `value.Length == 0` and
    /// `CompareInfo.IsPrefix` at `CompareInfo.cs` 534 returns true on `prefix.IsEmpty`,
    /// both ahead of `SimpleAffix_Iterators`. The walk alone would answer it the way it
    /// answers a query of nothing but ignorables — on the name's first element — and a
    /// mark-initial name would come back false where the pin says true. The corpus
    /// measures that group: 89 of its 281 empty-query rows begin with a mark, the first
    /// at index 8 and the last at 952, and dropping this short circuit reddens exactly
    /// those 89 and none of the other 867.
    ///
    /// Then [`walks`], which is the pin's own routine and not an approximation of it. The
    /// rule this replaces composed both sides to NFC and compared ordinally, and it got the
    /// six spelling pairs right and the boundary pairs wrong in both directions: `عَلِيّ`
    /// under `ع` true where the pin says false, because the code-point prefix holds and the
    /// difference is where the prefix ends; and a name of U+00E9 under a query of `a` U+0301
    /// false where the pin says true, because composing turns the name's one code point into
    /// the two the query holds. The walk loses neither: the two
    /// spellings of one accented letter meet element for element, and the boundary is the
    /// element after the query's.
    ///
    /// One stream per name and not one per element, which is the cost [`collect`]'s doc
    /// weighs: it runs over the whole name, where the boundary walk it replaced ran over at
    /// most the key's own length plus one. A name is bounded by `region.name-cache` and the
    /// scan by `MAX_PICKER_ROWS`, so the cost is a constant multiple of quantities already
    /// reported, and the run is once per viewer per search and not per frame.
    pub fn matches(&self, name: &str) -> bool {
        if self.0.is_empty() {
            return true;
        }
        walks(&self.0, &collect(name))
    }
}

#[cfg(test)]
mod tests {
    use super::{
        IGNORABLE, MARK, NFD, QueryKey, collect, culture_lower, ignorable, is_mark, walks,
    };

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

    /// The twenty-five pairs, each answered by this file and by the pin, side by side.
    ///
    /// All twenty-five agree. Eight of them are the ones the review's FIX named and the
    /// recording was re-run to carry, and they are four true and four false: three whose
    /// first letter carries a mark under it and nothing else — the Arabic `عَلِيّ` under
    /// `ع`, the Hebrew `שָׁלוֹם` under `ש`, and the two-code-point `ع` under its own
    /// fatha — which is the boundary rule's false at `pal_collation.c` 1118; one whose
    /// mark comes first and a join control after it, which is that false's complement;
    /// one whose join control stands between the letter and its mark, which is 1116's
    /// true and the pair that decides the order of the two steps in
    /// [`QueryKey::matches`]; one whose *query* carries the join control; one decomposed
    /// name under a composed query; and one whose spacing mark carries a primary weight
    /// of its own, U+093F, which is the reason [`MARK`] is not the set of combining
    /// marks: U+093F is a mark and it weighs at the primary level, so 1118's third
    /// branch does not reach it and 1122 answers the name true.
    ///
    /// One of the seventeen did not agree before the two tables landed — the dotted
    /// capital I, which the module's own doc used to record as a divergence left
    /// standing — and the assertion is the whole set and not a list of the ones that
    /// agree, so a pair added to the recording is tested the day it lands rather than
    /// when someone remembers this list.
    ///
    /// Nine mutations were run against this test and against
    /// `the_boundary_corpus_answers_as_the_pin_answers_it` beside it, each one a step of
    /// the rule taken out or turned over, and each reddens at least one of the two. The
    /// counts are those runs' and not a model of the rule over the fixture — the first
    /// of the twenty-five and then the second of the 956: NFC in place of NFD, four and
    /// none; no decomposition at all, four and none; the strip of the ignorables before
    /// the walk, two and sixteen; the two ignorable branches of [`walks`] reversed, one
    /// and twenty-five; the boundary branch dropped, five and one hundred and thirteen;
    /// no lower-casing, eight and none; Rust's own case map in place of [`CASE_DELTA`],
    /// four and none; the empty short circuit dropped, none and eighty-nine; and
    /// [`QueryKey::matches`] answering false whatever it is asked, sixteen and eight
    /// hundred and forty-three. Three of the nine move no corpus row for a reason the
    /// corpus's own shape gives: every one of its 956 rows carries a query that is a
    /// code-point prefix of its name, so a per-code-point map applied to both sides —
    /// lower-casing, the case map, or one code point's decomposition — cannot break the
    /// prefix relation, and the corpus has no row to turn them on. NFC in place of NFD
    /// composes rather than decomposes and can reorder across a code point, and it moves
    /// none either; the pairs are where that step is witnessed, by the three spelling
    /// pairs. The 89 of the eighth run are [`QueryKey::matches`]'s own doc's group and
    /// not a disagreement of the rule. Every log is in `.scratch/r4-mutations.log`, the
    /// figures are recorded in `notice/q953-name-prefix-normalization.md` beside the
    /// tables, and the rule as written is a tenth run and not one of the nine: it
    /// diverges from the pin on none of the twenty-five and none of the 956, which is
    /// the claim these two tests make and not a mutation of them.
    #[test]
    fn the_twenty_five_recorded_pairs_answer_as_the_pin_answers_them() {
        let recording = recording();
        let pairs = search_block(&recording, "culture.pairs");
        assert_eq!(pairs.len(), 25, "the recording measured twenty-five pairs");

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
            "every recorded pair answers as the pin answers it, and {} of the twenty-five do \
             not: {differ:?}",
            differ.len()
        );
    }

    /// The lower-casing half of the rule against the lower-casing the recording
    /// recorded: [`culture_lower`] over `first` and `query` of all twenty-five pairs,
    /// each compared with the `lower_first` and `lower_query` the pin wrote beside
    /// them. That is fifty comparisons against values a C# program produced and not
    /// against values this file produced, and U+0130 is among them on four pairs —
    /// three on the name side and one on the query side.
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
        assert_eq!(checked, 50, "twenty-five pairs, two sides each");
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

    /// The join control, read as an element and not as something a step removes.
    ///
    /// Under the rule this replaced, the pair the recording names
    /// `a-combining-mark-separated-from-its-letter-by-a-join-control` decided the order of
    /// two steps: the strip had to come *before* the composing step, because compose first
    /// and the control sits between the letter and its mark, nothing composes, and then the
    /// control is dropped and two code points are left where the pin has one. Under the walk
    /// there are no two steps and nothing is dropped. The control is an element like any
    /// other, it is ignorable, and [`walks`] skips it on the query's side at
    /// `pal_collation.c` 1127 without moving the name's — which is the whole of how
    /// `e` U+200C U+0301 comes to meet U+00E9, and the reason the control is not stripped
    /// from either stream. The order that decided the old rule survives as the order of the
    /// two lookups here, and reversing them is a mutation the corpus reddens.
    #[test]
    fn the_join_control_is_an_element_the_walk_skips_rather_than_a_code_point_it_strips() {
        let control = collect("e\u{200C}\u{0301}");
        assert_eq!(
            control,
            vec![0x65, 0x200C, 0x301],
            "three elements — the letter, the control and the mark — and the control is not \
             dropped on the way in, because 99-100 of HGUserManagementModule.cs compares the \
             lower-cased string and not the stream"
        );
        assert_eq!(
            collect("\u{00E9}"),
            vec![0x65, 0x301],
            "two elements: the decomposition is what puts the letter and the mark in the stream"
        );
        assert_eq!(
            collect("\u{00E9}"),
            collect("e\u{0301}"),
            "so the composed letter and the pair of code points are the same stream, which is \
             why `jos\u{00E9}` under `jose` is false and `jose\u{0301}` under `jos\u{00E9}` is \
             true and no comparison of code points answers both ways"
        );
        assert_eq!(
            control
                .iter()
                .copied()
                .filter(|&element| !ignorable(element))
                .collect::<Vec<_>>(),
            collect("\u{00E9}"),
            "and the control is the whole of the difference between the two spellings, being \
             ignorable, which is what makes the walk skip it on one side and hold the other"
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
        assert!(
            !QueryKey::new("jose").matches("jos\u{00E9}"),
            "and the accent is a difference at the primary level and not something folded away: \
             the composed name under the query without it is the pair the recording names \
             `an-accented-name-under-a-query-without-the-accent` and answers false"
        );
        assert!(
            QueryKey::new("jos\u{00E9}").matches("jose\u{0301}"),
            "while the decomposed name under the composed query is the pair the recording names \
             `a-decomposed-name-under-a-composed-query` and answers true, the two spellings \
             meeting element for element with neither running out first"
        );
        assert!(
            !QueryKey::new("jose\u{0301}z").matches("jos\u{00E9}"),
            "and a query one element longer than the name is false for the third reason: the \
             name runs out against a pattern element that is neither ignorable nor a mark, which \
             is the pair the recording names `a-query-longer-than-the-name`"
        );
    }

    /// The pair set discriminates, which is what makes the test above a measurement
    /// and not a tautology. The recording carries the ordinal answer beside the pin's
    /// on every row, and the two disagree on exactly ten of the twenty-five, in three
    /// groups: the three whose two sides are two spellings of one accented letter,
    /// which the decomposition puts on the same elements; the four whose two sides
    /// differ by a join control, which the two ignorable lookups in [`walks`] answer;
    /// and the three whose first letter carries a mark under it, which no comparison of
    /// code points answers at all and which the boundary branch answers. The first two
    /// groups are what the lower-casing and the decomposition are for. The third is
    /// what [`MARK`] and the boundary branch of [`walks`] are for, and it is the group
    /// the review's FIX named: an ordinal prefix holds on `عَلِيّ` under `ع` because the
    /// mark composes into nothing, so the disagreement there is not about spelling but
    /// about where the prefix ends.
    ///
    /// The other four culture comparisons the recording ran — the current culture with
    /// and without ignore-case, and the invariant culture with and without it — agree
    /// with the pin's expression on every one of the twenty-five, which is what licenses
    /// calling the rule a culture's rule rather than one .NET overload's.
    ///
    /// The nine mutations the twenty-five-pair test's doc names are the runs' and not
    /// this test's, and they are counted there rather than here because the counts are
    /// about that test and not about this one; both sets are recorded in
    /// `notice/q953-name-prefix-normalization.md` with the probe each came from.
    #[test]
    fn the_pair_set_discriminates_over_the_ten_ordinal_cannot_answer() {
        let recording = recording();
        let pairs = search_block(&recording, "culture.pairs");

        assert_eq!(pairs.len(), 25, "the recording measured twenty-five pairs");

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
                "a-combining-mark-separated-from-its-letter-by-a-join-control".to_string(),
                "an-arabic-name-with-marks-under-its-first-letter".to_string(),
                "a-hebrew-name-with-marks-under-its-first-letter".to_string(),
                "an-arabic-letter-with-a-fatha-under-the-letter".to_string(),
                "a-mark-then-a-join-control-after-the-match".to_string(),
                "a-decomposed-name-under-a-composed-query".to_string()
            ],
            "Ordinal and the pin's expression disagree on the three spellings, the four \
             join controls and the three boundaries, in the order the recording holds \
             them, and on nothing else"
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
    /// says so in three parts: which of the twenty-five pairs carry U+0130, what each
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

        // Which of the twenty-five carry it, on the name side.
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
            "three of the twenty-five carry U+0130 in the name"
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
        assert_eq!(collect("İstanbul"), collect("istanbul"));
        assert_eq!(collect("İpek"), collect("ipek"));
        assert_eq!(collect("Maİle"), collect("maile"));
        assert_eq!(
            collect("İstanbul").len(),
            8,
            "eight code points, and one element each: the decomposition widens nothing"
        );
        assert_eq!(
            culture_lower("İstanbul"),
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

    /// The mark table against the recording it was measured from, element by element,
    /// and the lookup against the table.
    ///
    /// The table is 163 ranges over 678 code points and the recording holds the same 163
    /// under `search.culture.mark`, written there by asking the boundary question of every
    /// code point in U+0000..U+10FFFF. The comparison is [`IGNORABLE`]'s for the reason
    /// its own test gives — a table that drifts from its measurement reddens here rather
    /// than quietly answering the wrong branch — and the two join-control counts beside
    /// the ranges are what say the branch at `pal_collation.c` 1118 looks at one element
    /// and no further: a join control *before* the probe's code point makes it answer true
    /// for every code point, because the ignorable branch at 1116 returns first, and one
    /// placed *after* it makes it answer false for exactly these 678 and no others.
    ///
    /// The disjointness from [`IGNORABLE`] is measured here over the two tables and not
    /// asserted as a figure, because it is a property of two measurements that can each
    /// move when the pin does. Two sets that overlap would mean the boundary had one
    /// branch and not two, and the pairs
    /// `a-join-control-between-a-letter-and-its-mark` and
    /// `a-mark-then-a-join-control-after-the-match` would answer the same as each other.
    ///
    /// The sortedness is asserted over the table for the same reason: [`is_mark`] is a
    /// binary search and a table that stopped being sorted would answer false for code
    /// points it holds, which is the shape the first version of [`ignorable`] had.
    #[test]
    fn the_mark_table_is_the_measured_one_and_the_lookup_finds_it() {
        let recording = recording();
        let node = recording
            .get("search")
            .expect("the recording carries a `search` block")
            .get("culture")
            .expect("`search.culture`")
            .get("mark")
            .expect("`search.culture.mark`");

        assert_eq!(
            node["count"].as_u64().expect("the measured count"),
            678,
            "the recording measured 678 code points"
        );
        assert_eq!(
            node["range_count"].as_u64().expect("the range count"),
            MARK.len() as u64,
            "the recording's range count is this table's length"
        );
        assert_eq!(
            node["scanned"].as_u64().expect("the scanned count"),
            0x110000 - 2048,
            "every code point but the 2048 surrogates, which this probe steps over rather \
             than excludes by hand the way the ignorable one does"
        );

        let ranges = node["ranges"].as_array().expect("the ranges");
        assert_eq!(ranges.len(), MARK.len(), "the same number of ranges");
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
                (MARK[index].0 as u64, MARK[index].1 as u64),
                (low, high),
                "range {index} differs from the recording"
            );
            code_points += high - low + 1;
        }
        assert_eq!(
            code_points, 678,
            "the ranges add up to the count beside them"
        );

        // Sorted and disjoint, which is what the binary search rests on.
        for window in MARK.windows(2) {
            assert!(
                window[0].1 < window[1].0,
                "range ({:#05X}, {:#05X}) is not below range ({:#05X}, {:#05X})",
                window[0].0,
                window[0].1,
                window[1].0,
                window[1].1
            );
        }

        // Disjoint from the ignorable set, over the two tables and not over a figure.
        let mut overlap = Vec::new();
        for &(mark_low, mark_high) in &MARK {
            for &(ignorable_low, ignorable_high) in &IGNORABLE {
                if mark_low <= ignorable_high && ignorable_low <= mark_high {
                    overlap.push((mark_low, mark_high, ignorable_low, ignorable_high));
                }
            }
        }
        assert!(
            overlap.is_empty(),
            "the two sets are disjoint, and these ranges overlap: {overlap:?}"
        );

        // The two counts beside the ranges, which say the branch looks at one element.
        assert_eq!(
            node["join_control_before"]
                .as_u64()
                .expect("the before count"),
            0,
            "a join control before the probe's code point reaches 1116 first, so nothing \
             is turned away and the count is zero for every code point scanned"
        );
        assert_eq!(
            node["join_control_after"]
                .as_u64()
                .expect("the after count"),
            678,
            "and one after it reaches 1118 for every code point in this table"
        );

        // The canonical-combining-class figures beside them, and the consequence the
        // table's doc draws: 458 of the 934 code points with a nonzero class are here and
        // 476 are not, so `is_mark` is not that class and cannot be read off it.
        assert_eq!(
            node["nonstarter_count"].as_u64().expect("the class count"),
            934,
            "the code points Python's unicodedata gives a nonzero canonical combining \
             class over the same range"
        );
        assert_eq!(
            node["nonstarter_in_mark"]
                .as_u64()
                .expect("the overlap with the class"),
            458,
            "of which 458 are in this table, so the other 476 combine and are still not \
             turned away at the boundary — U+093F among them"
        );

        // The block the ignorable test names a figure for, and the one this table has:
        // 98 of the 112 code points in U+0300..U+036F, in two ranges, and U+034F — the
        // one ignorable code point in the block — is the gap between them.
        let block: Vec<u32> = (0x0300u32..=0x036F).filter(|code| is_mark(*code)).collect();
        assert_eq!(block.len(), 98, "98 of the 112 in U+0300..U+036F");
        assert_eq!(block.first().copied(), Some(0x0300));
        assert_eq!(block.last().copied(), Some(0x0362));
        assert!(
            !is_mark(0x034F),
            "and U+034F, the block's one ignorable code point, is the gap between its two \
             ranges"
        );

        // The lookup, at both ends of a range, in the gaps, and on the code points the
        // review's two named cases are made of.
        assert!(is_mark(0x0301), "the combining acute");
        assert!(
            is_mark(0x0308),
            "the combining diaeresis, the recording's own example"
        );
        assert!(
            is_mark(0x064E),
            "the Arabic fatha, under the `ع` the review named"
        );
        assert!(
            is_mark(0x05B8),
            "the Hebrew qamats, under the `ש` the review named"
        );
        assert!(is_mark(0x1E944), "the low of the table's last range");
        assert!(is_mark(0x1E94A), "and the high of it");
        assert!(
            !is_mark(0x02FF),
            "the code point just below the first range"
        );
        assert!(
            !is_mark(0x0363),
            "the code point just above the block's second range"
        );
        assert!(
            !is_mark(0x200C),
            "the zero-width non-joiner, which is ignorable and not a mark, and which is \
             why a join control between a letter and its mark answers true"
        );
        assert!(
            !is_mark(0x093F),
            "the Devanagari vowel sign I, which carries a primary weight of its own and \
             is the pair `a-spacing-mark-with-a-primary-weight-of-its-own`"
        );
        assert!(!is_mark(0x00E9), "nor a precomposed accented letter");
        assert!(!is_mark(0x0061), "nor a plain letter");
    }

    /// The boundary corpus: 956 rows of the pin's own expression over an alphabet chosen
    /// for the boundary question, each answered by this file's matcher and by the pin.
    ///
    /// The twenty-five pairs are the cases the review named and the cases the module's doc
    /// names. This is the run over the rule rather than over the cases: every string of
    /// length one and two over twelve atoms and of length three over five, and every prefix
    /// of each, asked of `name.ToLower().StartsWith(query.ToLower())` under en-US on the
    /// runtime the recording names. The alphabet is the one a boundary can turn on — the
    /// ignorable code point, the primary-zero code point, the mark that is neither, the
    /// precomposed letter and its decomposition, the two case-folding rows and the plain
    /// letters — so all four branches at `pal_collation.c` 1110-1122 are reached, and the
    /// empty query is among the rows because it is the boundary's other extreme.
    ///
    /// The row count is checked against the enumeration spec the recording carries beside
    /// the rows and not against a figure typed twice, so a fixture that carried a selection
    /// of the corpus reddens here rather than passing quietly over 956 rows of which the
    /// test saw forty.
    ///
    /// Every query in the corpus is a code-point prefix of its name, all 956 of them,
    /// because the enumeration asks each string's own prefixes and not the strings it
    /// does not hold. That is what makes this a boundary corpus and not a general one,
    /// and it is also why the mutations the pairs test's doc counts as moving no corpus
    /// row move none.
    ///
    /// 87 of the 956 disagreed before the walk replaced the code-point rule, in two
    /// groups, and every one of them is a row the group's own shape describes. 83 are the
    /// boundary: the code-point prefix holds, the pin answers false, and the ordinal rule
    /// had no branch for the element past it. A Python pass over the fixture's own
    /// `mark.ranges` put the code point the name carries next after the query's in that
    /// 678-code-point set for all 83 of them, which is `pal_collation.c` 1118 measured
    /// over a corpus rather than argued. The other 4 are interior: the
    /// code-point prefix fails and the pin answers true, and in each of the four a join
    /// control stands between the name's marks and the old rule's strip-then-compose
    /// pulled one of them out of the prefix — rows 525 and 526, the name `a` U+200C
    /// U+0301 under `a` and under `a` U+200C, where composing turns `a` U+0301 into
    /// U+00E9; and rows 733 and 734, the name U+0301 U+200C U+064E under U+0301 and under
    /// U+0301 U+200C, where canonical ordering puts the ccc-30 fatha ahead of the ccc-230
    /// accent. None of the 281 empty-query rows is in either group: `String.Comparison.cs`
    /// 1097 answers them and `"x".starts_with("")` answers them here too, so the two agree
    /// on all 281 without either side's short circuit doing the work. The corpus is what
    /// turned a review's two examples into a count.
    #[test]
    fn the_boundary_corpus_answers_as_the_pin_answers_it() {
        let node = boundary();

        let atoms = node["atoms"].as_array().expect("the atoms").len() as u64;
        let triple = node["triple_atoms"]
            .as_array()
            .expect("the triple atoms")
            .len() as u64;
        let lengths: Vec<u64> = node["lengths"]
            .as_array()
            .expect("the lengths")
            .iter()
            .map(|length| length.as_u64().expect("a length"))
            .collect();
        assert_eq!(lengths, vec![1, 2, 3], "the recorded lengths");

        // The C# walks `lengths` and takes the five-atom alphabet at length three, which
        // is the one place the spec on its own is not enough; anything else in it is.
        let mut expected = 0u64;
        for &length in &lengths {
            let alphabet = if length == 3 { triple } else { atoms };
            let mut strings = 1u64;
            for _ in 0..length {
                strings *= alphabet;
            }
            expected += strings * (length + 1);
        }
        assert_eq!(
            expected, 956,
            "twelve atoms at lengths one and two and five at length three, every prefix of \
             every string: a corpus that shrank reddens here"
        );

        let rows = boundary_rows(&node);
        assert_eq!(
            node["count"].as_u64().expect("the count"),
            expected,
            "the spec and the count beside the rows agree"
        );
        assert_eq!(
            rows.len() as u64,
            expected,
            "and the rows are the whole of the enumeration and not a selection of it"
        );

        let mut differ = Vec::new();
        let mut pin_true = 0u64;
        for (name, query, pin) in &rows {
            if *pin {
                pin_true += 1;
            }
            if QueryKey::new(query).matches(name) != *pin {
                differ.push((name.clone(), query.clone(), *pin));
            }
        }

        assert_eq!(
            pin_true,
            node["true_count"].as_u64().expect("the true count"),
            "the true rows are as many as the walk counted"
        );
        assert!(
            differ.is_empty(),
            "every one of the {expected} rows answers as the pin answers it, and {} of them do \
             not: {differ:?}",
            differ.len()
        );
    }

    /// The one choice [`collect`] makes that the recording cannot witness: the elements
    /// are taken one code point at a time and not from a whole-string NFD, and the two
    /// differ by canonical reordering across code points.
    ///
    /// `ucol_next` is handed one code point and answers that code point's elements, so
    /// the collator's iterator never reorders and [`collect`] reads the same routine. The
    /// corpus does not separate them: every one of the 956 rows answers the same under
    /// both readings, which is what this test measures and what [`push_element`]'s doc
    /// cites. A pair that did separate them would have to carry two marks in one
    /// non-starter run in one order on one side and the other on the other, and the
    /// enumeration's three-code-point alphabet has no such pair: its runs are at most two
    /// marks long and both readings put them in the same order.
    #[test]
    fn the_corpus_does_not_separate_the_two_readings_of_the_element_stream() {
        let node = boundary();
        let rows = boundary_rows(&node);
        assert_eq!(
            rows.len(),
            node["count"].as_u64().expect("the count") as usize,
            "the same rows the test above walks"
        );

        let whole = |text: &str| -> Vec<u32> {
            NFD.normalize(&culture_lower(text))
                .chars()
                .map(|code| code as u32)
                .collect()
        };

        let mut differ = Vec::new();
        for (index, (name, query, pin)) in rows.iter().enumerate() {
            let pattern = whole(query);
            let answer = if pattern.is_empty() {
                true
            } else {
                walks(&pattern, &whole(name))
            };
            if answer != *pin {
                differ.push((index, name.clone(), query.clone(), *pin));
            }
        }

        assert!(
            differ.is_empty(),
            "the whole-string reading answers the corpus the same way the per-code-point \
             one does, and these rows do not: {differ:?}"
        );
    }

    /// `search.culture.boundary`, the corpus the two tests above walk.
    fn boundary() -> serde_json::Value {
        recording()
            .get("search")
            .expect("the recording carries a `search` block")
            .get("culture")
            .expect("`search.culture`")
            .get("boundary")
            .expect("`search.culture.boundary`")
            .clone()
    }

    /// The corpus as `(name, query, pin)` triples, in the order the walk wrote them.
    fn boundary_rows(node: &serde_json::Value) -> Vec<(String, String, bool)> {
        node["rows"]
            .as_array()
            .expect("the rows")
            .iter()
            .enumerate()
            .map(|(index, row)| {
                let row = row
                    .as_array()
                    .unwrap_or_else(|| panic!("row {index} is not a triple"));
                assert_eq!(row.len(), 3, "row {index} is not a triple");
                (
                    row[0]
                        .as_str()
                        .unwrap_or_else(|| panic!("row {index}: no name"))
                        .to_string(),
                    row[1]
                        .as_str()
                        .unwrap_or_else(|| panic!("row {index}: no query"))
                        .to_string(),
                    row[2]
                        .as_bool()
                        .unwrap_or_else(|| panic!("row {index}: no answer")),
                )
            })
            .collect()
    }
}
