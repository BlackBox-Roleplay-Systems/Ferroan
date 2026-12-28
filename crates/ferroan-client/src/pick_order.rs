// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT
//
// The order this file answers is the one the pin gives two pick names at
//   Source/OpenSim.Region.ClientStack.LindenUDP/LLClientView.cs 4387
//   OpenSim-NGC/OpenSim-Tranquillity @ 7dbaf74dd6d4c520d31875b7e37a31fade29323a
// referenced, not ported: no C# source and no table recorded from the .NET
// runtime is in this file, so the .NET Foundation notice the two tables this
// module used to hold carried is gone with them. What was measured at the pin is
// which collation options reproduce `string.Compare` under the culture the region
// installs, over the whole-name pairs `tools/profiles-oracle/ReadsCases.cs`'s
// `Pairs` records in `fixtures/profiles/reads.json`; the implementation is
// `icu_collator` 2.4.1 (Unicode-3.0) given those options, and
// `notice/q860-pick-order-collation.md` records the crate, the measurement and
// what still differs. [docs/PORTING.md] gives the reference-only reading this
// header follows.

//! The order [`super::circuit_profiles`] gives the stored picks before it cuts
//! them to twenty.
//!
//! `LLClientView.SendAvatarPicksReply` sorts on the name and then cuts
//! (`LLClientView.cs` 4387 `spicks.Sort((a, b) => string.Compare(a.Value,
//! b.Value))`, 4389 the cut to `Constants.MaxProfilePicks` 41, 4390-4392 the name
//! width), so which twenty names a viewer is shown is decided by the host's
//! collation and not by the bytes of the name. [`compare`] answers that order for
//! any two names, by weighing the whole of each with a real implementation of the
//! Unicode collation rather than with a table of ranks per character: an accent
//! that counts only after the letters is not a property of one code point.
//! `Éclair` against `Elm` is -1 measured at the pin and is decided by the `c`
//! against the `l`, while a per-character rank tells U+00C9 apart from `E` and
//! answers at the initial instead — which is how the twentieth pick of a
//! twenty-one-name list came to carry the wrong id.
//!
//! The locale is en-US, the culture a region installs (`Culture.cs` 84
//! `new CultureInfo("en-US", false)`, applied by `ProcessSetupService.cs` 31-35
//! with `ProcessSetupOptions.cs` 18-19 defaulting both). The options are the
//! library's own defaults for that locale, which is the answer the measurement
//! came to and not an assumption: over every recorded pair the defaults reproduce
//! the pin's signs, and six other settings answer some of them differently, which
//! is what discriminates them. `the_collator_is_the_measured_one` asserts both
//! halves — that the collator builds and that what it resolved to is the settings
//! named here — so a future release changing its defaults for en-US turns a test
//! red rather than quietly changing the order twenty names leave in.
//!
//! Two things the review's third round asked for, and where they are answered.
//! Names the collation calls equal keep the order they came in, which is what a
//! stable [`slice::sort_by`] gives and what the pin's unstable introsort does not:
//! the recording holds nine pairs of different texts the culture calls equal, and
//! [`compare`] answers Equal for each of them and for nothing else. The surviving
//! pick id is asserted for both of the reviewer's boundary cases by
//! `the_reviewed_boundary_cases_leave_the_ids_the_pin_leaves` in
//! `crates/ferroan-client/src/circuit_profiles.rs`. What still differs from the
//! pin, and the measurement that names it, is in
//! `docs/decisions/D-Q860-the-twenty-pick-cut-reads-the-recorded-culture-order.md`.

use std::cmp::Ordering;
use std::sync::OnceLock;

use icu_collator::options::CollatorOptions;
use icu_collator::{Collator, CollatorBorrowed, CollatorPreferences};
use icu_locale_core::locale;
use icu_locale_core::preferences::LocalePreferences;

/// The en-US collator, built once and kept for the life of the process.
///
/// [`Collator::try_new`] answers a [`Result`], and the data it reads is the
/// compiled-in tables `icu_collator`'s `compiled_data` feature carries, so the
/// failure it can report is a broken build and not a bad input: no name reaches
/// it. It is still answered rather than unwrapped, because this workspace forbids
/// `unwrap`, `expect` and `panic` outside a test, and because a comparator that
/// panics on the reply path takes the circuit down with it.
static COLLATOR: OnceLock<Option<CollatorBorrowed<'static>>> = OnceLock::new();

/// The en-US collator, or `None` once and only once if it could not be built, in
/// which case the failure has been read out through the diagnostics helper and
/// [`compare`] falls back to the byte order this module replaced.
fn collator() -> Option<&'static CollatorBorrowed<'static>> {
    COLLATOR.get_or_init(build).as_ref()
}

fn build() -> Option<CollatorBorrowed<'static>> {
    let mut preferences = CollatorPreferences::default();
    preferences.locale_preferences = LocalePreferences::from(&locale!("en-US"));
    match Collator::try_new(preferences, CollatorOptions::default()) {
        Ok(collator) => Some(collator),
        Err(error) => {
            ferroan_diag::log_error("picks", &error);
            None
        }
    }
}

/// The order `LLClientView.cs` 4387 gives two pick names, for the cut at 4389 to
/// take its twenty from.
///
/// The whole of each name is weighed and not its first unequal code point, which
/// is the difference the review's three rounds kept finding: `Alpine` against
/// `azalea` is -1 measured and is decided by the `l` against the `z` at the second
/// position, `Éclair` against `Elm` is -1 measured and is decided by the `c`
/// against the `l`, and `apple` against `Apple` is -1 measured with the two names
/// otherwise identical. A comparison that answered at the first unequal code point
/// decides the first two on the `A` against the `a` and the `É` against the `E`
/// and never reaches either deciding letter.
///
/// Where the collation calls two names equal — nine rows of the recording's 586
/// are of different texts, the two spellings of one accented letter and the
/// characters the culture weighs as having no weight at all — the answer is Equal
/// and the caller's sort decides. [`super::circuit_profiles`] sorts with a stable
/// one, so equal names keep the order they came in; the pin's `List.Sort` is an
/// unstable introsort and has no such answer for them, which is a place where this
/// side is more definite than the pin and not a place where it differs.
pub(super) fn compare(left: &str, right: &str) -> Ordering {
    match collator() {
        Some(collator) => collator.compare(left, right),
        // Reachable only if the compiled-in collation data cannot be read, which
        // is a broken build and has been read out above. The fallback is the byte
        // order this module replaced: deterministic, total, and wrong in the same
        // ways that order was wrong, so a run that takes it is visibly not the
        // pin's order rather than silently a different one.
        None => left.cmp(right),
    }
}

#[cfg(test)]
mod tests {
    use std::cmp::Ordering;

    use icu_collator::options::{AlternateHandling, CaseLevel, MaxVariable, Strength};
    use icu_collator::preferences::{CollationCaseFirst, CollationNumericOrdering};

    use super::{collator, compare};

    /// The recording the measurement behind [`compare`] was taken from. It is read
    /// through `include_str!` rather than through the file system so a test run
    /// cannot pass on a checkout that lacks it.
    fn recording() -> serde_json::Value {
        serde_json::from_str(include_str!("../../../fixtures/profiles/reads.json"))
            .expect("the recording")
    }

    /// The sign of an [`Ordering`], in the shape the recording holds it.
    fn sign(ordering: Ordering) -> i32 {
        match ordering {
            Ordering::Less => -1,
            Ordering::Equal => 0,
            Ordering::Greater => 1,
        }
    }

    /// The names the sample tests below walk. Every one is a name a pick list can
    /// hold, and between them they carry each category the review's third round
    /// named: three case forms of one word, an accented letter spelled precomposed,
    /// spelled decomposed and spelled unaccented, two digit names, a hyphen, an
    /// apostrophe, a space and an exclamation mark inside a name, a control
    /// character inside a name and two beside it, three scripts a Latin-only rule
    /// has no answer for, `apple pie`, the name `apple` is the beginning of, the
    /// sharp s and its expansion, and one name outside the BMP.
    const NAMES: &[&str] = &[
        "",
        " ",
        "A",
        "a",
        "Alpine",
        "azalea",
        "apple",
        "Apple",
        "APPLE",
        "apple pie",
        "Zebra",
        "zebra",
        "Zoo",
        "p01",
        "\u{c9}clair",
        "\u{e9}clair",
        "e\u{301}clair",
        "eclair",
        "Elm",
        "10",
        "9",
        "a-b",
        "a b",
        "a!b",
        "a'b",
        "a\u{7}b",
        "\u{1}",
        "\u{7f}",
        "中",
        "Борис",
        "αβγ",
        "Stra\u{df}e",
        "STRASSE",
        "\u{1f600}",
    ];

    /// The nine rows of the recording whose two names are different texts and that
    /// the pin's culture calls equal, in both orders. They are two faces and not
    /// two accidents.
    ///
    /// One is an accented letter spelled precomposed and spelled with the combining
    /// acute U+0301 after its base, which is the face the per-character tables could
    /// not see at all: a rank is an answer about one code point and the question is
    /// about a sequence. The other seven are the characters the culture weighs as
    /// having no weight at all — the empty name, U+0001, U+007F and U+206F — against
    /// one another, so `""`, a control character and DEL are one name as far as the
    /// sort is concerned and a pick list holding two of them has two names the
    /// collation cannot tell apart. Both orders are recorded so each answer is
    /// measured in the order the two names were given and not assumed symmetric,
    /// and the test below holds the count to this list rather than to zero, so a
    /// tenth row appearing fails instead of being quietly accepted.
    const COLLATION_EQUAL: &[(&str, &str)] = &[
        ("\u{e9}clair", "e\u{301}clair"),
        ("e\u{301}clair", "\u{e9}clair"),
        ("\u{206f}", "\u{7f}"),
        ("", "\u{1}"),
        ("", "\u{7f}"),
        ("\u{1}", ""),
        ("\u{1}", "\u{7f}"),
        ("\u{7f}", ""),
        ("\u{7f}", "\u{1}"),
    ];

    /// The faces a table of ranks per character could not answer, each beside the
    /// sign the pin's runtime gave. Every row is in the recording and the test
    /// asserts both halves — that the recording holds the pair at that sign and
    /// that [`compare`] answers it — so a regenerated fixture that dropped a face
    /// fails here rather than leaving the assertion resting on nothing.
    ///
    /// They are the four the reviews named and the six the tables ordered wrongly:
    /// an emoji sorts before a letter and after DEL, DEL sorts before a space,
    /// U+206F sorts before a space and equal to DEL — which is the three-way cycle
    /// the old key closed, U+206F before U+0020 by rank, U+0020 before U+007F by
    /// code point and U+007F before U+206F by class, and which left the sort's
    /// answer to the algorithm rather than to the names — and a control character
    /// carries no weight, so `""` against it is equal and both sort before a
    /// letter.
    const MEASURED_FACES: &[(&str, &str, Ordering)] = &[
        ("Alpine", "azalea", Ordering::Less),
        ("apple", "Apple", Ordering::Less),
        ("\u{c9}clair", "Elm", Ordering::Less),
        ("Elm", "\u{c9}clair", Ordering::Greater),
        ("Stra\u{df}e", "STRASSE", Ordering::Greater),
        ("\u{1f600}", "a", Ordering::Less),
        ("a", "\u{1f600}", Ordering::Greater),
        ("\u{1f600}", "\u{7f}", Ordering::Greater),
        ("\u{7f}", " ", Ordering::Less),
        (" ", "\u{7f}", Ordering::Greater),
        ("\u{206f}", " ", Ordering::Less),
        ("\u{206f}", "\u{7f}", Ordering::Equal),
        ("\u{1}", "a", Ordering::Less),
        ("", "\u{1}", Ordering::Equal),
    ];

    /// The collator is built, and what it resolved to is the resolution the
    /// decision entry names.
    ///
    /// This is the witness that the options were measured and not assumed: the
    /// library's defaults for en-US resolve to the six values below, they reproduce
    /// every sign the recording holds — the test next — and six settings the review
    /// could have asked for instead are measurably wrong over the same pairs:
    /// numeric ordering on differs on 2 of them, case-first upper on 9, identical
    /// strength on 7, secondary on 12, shifted variable weighting on 26 and primary
    /// on 31. A future `icu_collator` that moves its defaults for this locale fails
    /// here rather than quietly changing which twenty names a viewer is shown.
    #[test]
    fn the_collator_is_the_measured_one() {
        let collator = collator().expect("the en-US collator builds from compiled data");
        let resolved = collator.resolved_options();
        assert_eq!(resolved.strength, Strength::Tertiary);
        assert_eq!(resolved.alternate_handling, AlternateHandling::NonIgnorable);
        assert_eq!(resolved.max_variable, MaxVariable::Punctuation);
        assert_eq!(resolved.case_level, CaseLevel::Off);
        assert!(matches!(resolved.numeric, CollationNumericOrdering::False));
        assert!(matches!(resolved.case_first, CollationCaseFirst::False));
    }

    /// Every recorded pair, one at a time: [`compare`] answers the sign the pin's
    /// runtime answered. This is the whole of the measurement the review's first
    /// point asked for — a few hundred pairs of whole names across the ten
    /// categories it named, compared against the new comparison, and the pairs that
    /// still differ listed rather than hidden. None differ, so the list is empty
    /// and the count below is what says the loop ran: an empty `rows` would agree
    /// with an empty list too.
    #[test]
    fn every_recorded_pair_answers_the_sign_the_pin_answered() {
        let recorded = recording();
        let rows = recorded["pairs"].as_array().expect("the pairs array");
        assert!(
            rows.len() >= 300,
            "the recording holds {} pairs and the review asked for a few hundred",
            rows.len()
        );
        let mut apart: Vec<String> = Vec::new();
        for row in rows {
            let left = row["left"].as_str().expect("the left");
            let right = row["right"].as_str().expect("the right");
            let pin = row["compare"].as_i64().expect("the compare");
            let mine = sign(compare(left, right));
            if mine != pin.signum() as i32 {
                apart.push(format!(
                    "{left:?} against {right:?}: pin {pin}, collation {mine}"
                ));
            }
        }
        assert!(
            apart.is_empty(),
            "pairs the collation still answers apart from the pin:\n{}",
            apart.join("\n")
        );
    }

    /// The two pairs the reviews named, and the two faces that decide them: the
    /// whole name is weighed, so an initial's case or accent is not what answers.
    #[test]
    fn the_reviewed_pairs_answer_the_sign_the_pin_answers() {
        assert_eq!(
            compare("Alpine", "azalea"),
            Ordering::Less,
            "the second review's pair: decided by the `l` against the `z`"
        );
        assert_eq!(
            compare("Elm", "Alpine"),
            Ordering::Greater,
            "the same pair the other way round"
        );
        assert_eq!(
            compare("\u{c9}clair", "Elm"),
            Ordering::Less,
            "the third review's pair: decided by the `c` against the `l`, not by \
             U+00C9 against `E`"
        );
        assert_eq!(
            compare("Elm", "\u{c9}clair"),
            Ordering::Greater,
            "the third review's pair the other way round"
        );
        assert_eq!(
            compare("apple", "Apple"),
            Ordering::Less,
            "the case pair, which no accent or digit face reaches"
        );
        assert_eq!(
            compare("Stra\u{df}e", "STRASSE"),
            Ordering::Greater,
            "the sharp s against its expansion, decided at the fifth position"
        );
    }

    /// The six recorded cuts, reproduced name for name and in order, and the
    /// twenty each one cuts. The first four answer a different twenty under UTF-8
    /// byte order, which is the order this module used to hold: the first sends
    /// `Zoo` from last to first, the second and third keep `apple` and the `p`
    /// names and cut `Zebra`, `Zoo` and `zebra`, and the fourth keeps `Zebra` and
    /// `Zoo` and cuts `zebra`. A comparator that kept the bytes dies here rather
    /// than in a count.
    ///
    /// The fifth does not — bytes and the culture agree on `01` to `19`, `Alpine`,
    /// `azalea` — and what it witnesses is the other half: a comparison that
    /// answered at the first unequal code point ranks `A` above `a`, puts `azalea`
    /// at the twentieth and cuts `Alpine`. The sixth is the same face with the
    /// accented pair the third review named, and a per-character rank puts `Elm`
    /// at the twentieth and cuts the `Éclair` the pin keeps.
    #[test]
    fn the_comparator_reproduces_every_recorded_order() {
        let recorded = recording();
        let cases = recorded["order"].as_array().expect("the order array");
        assert_eq!(
            cases.len(),
            6,
            "the review's third round asked for both of its boundary cases to be \
             kept, and the recording now holds six"
        );
        for case in cases {
            let label = case["label"].as_str().expect("the label");
            let input: Vec<String> = case["input"]
                .as_array()
                .expect("the input")
                .iter()
                .map(|name| name.as_str().expect("a name").to_owned())
                .collect();
            // Every name of a case is its own text, so the recorded permutation is
            // one answer and not one of several.
            let mut distinct = input.clone();
            distinct.sort();
            distinct.dedup();
            assert_eq!(
                distinct.len(),
                input.len(),
                "{label}: the case holds two names of one text"
            );

            let mut sorted = input.clone();
            sorted.sort_by(|left, right| compare(left, right));
            let got: Vec<&str> = sorted.iter().map(String::as_str).collect();
            let want: Vec<&str> = case["sorted"]
                .as_array()
                .expect("the sorted")
                .iter()
                .map(|name| name.as_str().expect("a name"))
                .collect();
            assert_eq!(got, want, "{label}: the order the runtime answered");

            let npicks = case["npicks"].as_u64().expect("the count") as usize;
            let cut: Vec<&str> = case["cut"]
                .as_array()
                .expect("the cut")
                .iter()
                .map(|name| name.as_str().expect("a name"))
                .collect();
            assert_eq!(cut.len(), npicks, "{label}: the cut and its own count");
            assert_eq!(&got[..npicks], &cut[..], "{label}: the twenty");
        }
    }

    /// Equality is collation equality and not equality of text, and the recording
    /// says exactly where the two come apart: the two spellings of one accented
    /// letter, in both orders, and nothing else. Every other row that answers
    /// Equal is a name against itself.
    #[test]
    fn only_the_recorded_pairs_of_different_text_compare_equal() {
        let recorded = recording();
        let rows = recorded["pairs"].as_array().expect("the pairs array");
        let mut equal_apart = 0;
        for row in rows {
            let left = row["left"].as_str().expect("the left");
            let right = row["right"].as_str().expect("the right");
            let equal = compare(left, right) == Ordering::Equal;
            assert_eq!(
                equal,
                left == right || COLLATION_EQUAL.contains(&(left, right)),
                "{left:?} against {right:?}"
            );
            if equal && left != right {
                equal_apart += 1;
            }
        }
        assert_eq!(
            equal_apart,
            COLLATION_EQUAL.len(),
            "the rows of different texts the culture calls equal"
        );
        for (left, right) in COLLATION_EQUAL {
            assert!(
                rows.iter().any(|row| {
                    row["left"].as_str() == Some(*left) && row["right"].as_str() == Some(*right)
                }),
                "{left:?} against {right:?} are named equal and not in the recording"
            );
        }
        for left in NAMES {
            for right in NAMES {
                assert_eq!(
                    compare(left, right) == Ordering::Equal,
                    left == right || COLLATION_EQUAL.contains(&(left, right)),
                    "{left:?} against {right:?}"
                );
            }
        }
    }

    /// The order is an order over the sample: antisymmetric and transitive. A
    /// collation is a preorder over names and this is what makes the stable sort
    /// below well defined on it.
    #[test]
    fn the_order_is_an_order() {
        for left in NAMES {
            for right in NAMES {
                assert_eq!(
                    compare(left, right),
                    compare(right, left).reverse(),
                    "{left:?} against {right:?}"
                );
                for middle in NAMES {
                    if compare(left, middle) != Ordering::Greater
                        && compare(middle, right) != Ordering::Greater
                    {
                        assert_ne!(
                            compare(left, right),
                            Ordering::Greater,
                            "{left:?} is before {middle:?} and {middle:?} is before \
                             {right:?}, and {left:?} is not before {right:?}"
                        );
                    }
                }
            }
        }
    }

    /// The faces above, each asserted twice: the recording holds the pair at that
    /// sign, and [`compare`] answers it. The second half is the measurement the
    /// review's third round asked for over a handful of names rather than over all
    /// 586 rows, and the first half is what stops it resting on a fixture that has
    /// since lost the row.
    #[test]
    fn the_faces_a_rank_cannot_answer_are_measured() {
        let recorded = recording();
        let rows = recorded["pairs"].as_array().expect("the pairs array");
        for (left, right, want) in MEASURED_FACES {
            let row = rows.iter().find(|row| {
                row["left"].as_str() == Some(*left) && row["right"].as_str() == Some(*right)
            });
            let row = row.unwrap_or_else(|| {
                panic!("{left:?} against {right:?} are asserted and not in the recording")
            });
            assert_eq!(
                row["compare"].as_i64().expect("the compare"),
                i64::from(sign(*want)),
                "{left:?} against {right:?}: the sign the pin gave"
            );
            assert_eq!(
                compare(left, right),
                *want,
                "{left:?} against {right:?}: the sign the collation answers"
            );
        }
    }
}
