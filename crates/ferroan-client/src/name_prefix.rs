// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT
//
// The rule this file answers is the one the pin gives one cached name and one
// people-search query at
//   Source/OpenSim.Region.CoreModules/Framework/UserManagement/UserManagementModule.cs 310, 317-318
//   OpenSim-NGC/OpenSim-Tranquillity @ 7dbaf74dd6d4c520d31875b7e37a31fade29323a
// referenced, not ported: no C# source is in this file and no table recorded from
// the .NET runtime is either, so there is no .NET Foundation notice to carry.
// What was measured at the pin is which comparison the one-argument `StartsWith`
// at 317-318 behaves as, over the eleven pairs `tools/profiles-oracle/PickerCases.cs`
// records under `search.culture.pairs` in `fixtures/avatar-picker/picker.json`, with
// the culture a region installs and not the invariant one a bare console run would
// give. The implementation is `icu_normalizer` 2.4.0, copyright Unicode, Inc.
// 2020-2024, Unicode-3.0 — the licence `icu_collator` already carries in this
// crate — and `notice/q953-name-prefix-normalization.md` records the crate, the
// measurement and what still differs.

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
//! than a guess. Eleven pairs carry the name and the query in both Unicode
//! spellings of one accented letter and carry the lower-cased form of each side
//! under both `ToLower` and `ToLowerInvariant`, and beside them the pin's own
//! expression against six comparisons. The expression agrees with `CurrentCulture`,
//! `CurrentCultureIgnoreCase`, `InvariantCulture` and `InvariantCultureIgnoreCase`
//! on all eleven and disagrees with `Ordinal` and `OrdinalIgnoreCase` on exactly
//! the two pairs whose two sides are two spellings of one letter. So the comparison
//! half is canonically-equality-aware, and it is not accent-folding — an accented
//! name under a query without the accent is false, and the mirror is false — does
//! not expand ß to ss or Æ to ae, and an empty query matches everything, which is
//! the case `MAX_PICKER_ROWS` in `crates/ferroan-region/src/avatar_picker.rs`
//! exists for.
//!
//! The rule, and why each of its three steps is the step it is. **Lower-case both
//! sides** with Unicode's full mapping, which is 310's and 317's own `ToLower` and
//! is the step that carries the one divergence below. **Then compose both sides to
//! NFC**: two strings that compose to the same NFC string are exactly two strings
//! that are canonically equivalent, which is the equality the culture comparison
//! gives and the whole of what pairs one and two need; the order is lower-case
//! first and compose second because the pin lower-cases first and canonicalises
//! inside the comparison that follows. **Then an ordinal `starts_with`**, which
//! folds nothing and expands nothing and is the only comparison left that answers
//! the four pairs the pin answers false false.
//!
//! Why not the collator this crate's neighbour uses. `crates/ferroan-client/src/pick_order.rs`
//! answers a different question with `icu_collator` — the order two whole names
//! leave in, for the twenty-pick cut — and no setting of it answers these eleven
//! pairs. Primary strength weighs an accent as nothing and so makes
//! `an-accented-name-under-a-query-without-the-accent` true; any strength that
//! expands ß makes `a-sharp-s-against-two-s` true; and a prefix scan cannot be done
//! by slicing a collation that is not code-point aligned, so the query would have
//! to be weighed against each name's whole weight and asked whether it is a prefix
//! of it, which is a question the library does not answer. A table of ranks per
//! character is not the answer either, for the reason Q860's three reviews each
//! found another pair of names wrong under one.
//!
//! What still differs from the pin, and the test that holds it rather than leaving
//! it untested. U+0130, the dotted capital I. The recording's
//! `a-dotted-capital-I-under-a-plain-i` row measures en-US lower-casing it to a
//! single U+0069 and `ToLowerInvariant` leaving it alone — `lower_is_invariant` is
//! false on that row and on no other of the eleven — while Rust's `to_lowercase`
//! follows Unicode's full mapping and gives U+0069 U+0307, a combining dot above,
//! which NFC leaves as two code points because nothing composes an `i` with it. So
//! a C# region finds `İstanbul` for the query `istanbul` and this one does not.
//! The divergence is in the lower-casing and not in the comparison, and
//! reproducing it needs en-US's own case table, which neither ICU4X crate carries.
//!
//! No bound is added here and none is owed. The query reaches this file from the
//! (26) packet's `Data.Name` and is bounded where the circuit decodes it, the names
//! it is tested against are the ones `region.name-cache` already holds to 8,192,
//! and a key is never longer than the lower-cased string it replaces, because NFC
//! composes and does not expand. The pass therefore allocates what it allocated
//! before this rule existed and composes what it now allocates; the rows one answer
//! may carry stay cut at `MAX_PICKER_ROWS`, reported, which is where the pin's own
//! unbounded cache scan is bounded.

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

/// One side of the test, keyed the way 310 and 317 key it: lower-cased with
/// Unicode's full mapping and then composed to NFC, in that order, because the pin
/// lower-cases first at 310 and 317 and canonicalises inside the comparison that
/// follows.
///
/// The owned form is what comes back, so a caller can hold the key it needs. That
/// is one more allocation per name than the lower-casing alone cost — the
/// lower-cased `String` is a temporary the composed form borrows from and cannot
/// outlive, so returning a `Cow` tied to `text` does not typecheck — and it is
/// the price of one spelling of the rule here rather than two spellings of it at
/// the call site. The pass runs once per viewer per search and not per frame, and
/// the scan it is in is cut at `MAX_PICKER_ROWS` whatever it finds.
fn key(text: &str) -> String {
    NFC.normalize(&text.to_lowercase()).into_owned()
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
    /// Key one query, lower-cased with Unicode's full mapping and then composed to
    /// NFC. The empty query keys to the empty string, which every name begins with.
    pub fn new(query: &str) -> Self {
        Self(key(query))
    }

    /// Whether one cached name begins with this key, which is the test at
    /// `UserManagementModule.cs` 317-318 gives for one side of its two disjuncts.
    ///
    /// The name is keyed the same way the query was, in the same call, so the two
    /// spellings of one accented letter meet. Nothing about the name is folded,
    /// transliterated or expanded beyond that: `straße` does not begin with
    /// `strasse` and `Ægir` does not begin with `aegir`, both measured.
    pub fn matches(&self, name: &str) -> bool {
        key(name).starts_with(self.0.as_str())
    }
}

#[cfg(test)]
mod tests {
    use super::{QueryKey, key};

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

    /// The eleven pairs, each answered by this file and by the pin, side by side.
    ///
    /// Ten of the eleven agree and one does not, and the one that does not is the
    /// dotted capital I the module's own doc names. The assertion is the whole set
    /// and not a list of the ten, so a pair added to the recording is tested the
    /// day it lands rather than when someone remembers this list.
    #[test]
    fn the_eleven_recorded_pairs_answer_as_the_pin_answers_them_and_one_does_not() {
        let recording = recording();
        let pairs = search_block(&recording, "culture.pairs");
        assert_eq!(pairs.len(), 11, "the recording measured eleven pairs");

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

        assert_eq!(
            differ,
            vec![(
                "a-dotted-capital-I-under-a-plain-i".to_string(),
                false,
                true
            )],
            "every pair but the dotted capital I answers as the pin answers it"
        );
    }

    /// The pair set discriminates, which is what makes the test above a measurement
    /// and not a tautology. Over the eleven recorded pairs, with each step of the
    /// rule removed on its own, the set that differs from the pin's answer is: the
    /// dotted capital I alone as the rule stands; three without the composing step,
    /// the two Unicode spellings of one accented letter added; five without the
    /// lower-casing, those two plus a capital accented name under a lower query and
    /// a plain prefix of an accented name. Each omission therefore reddens the test
    /// above, which asserts that the differing set is exactly that one row, and the
    /// Rust runs say four of these seven tests fail under each of the two. The pair
    /// counts are read off the fixture and not reasoned from the rule; the test
    /// counts are the runs' and not the model's, and the two are kept apart because
    /// a model of the rule over the fixture is not the rule.
    ///
    /// The recording carries the ordinal answer beside the pin's on every row, and
    /// the two disagree on exactly the two pairs whose two sides are two spellings
    /// of one letter. So the equality those two need is not the equality an ordinal
    /// comparison gives, and it is the only equality in the set the NFC step adds.
    #[test]
    fn the_two_pairs_ordinal_cannot_answer_are_the_two_the_composing_step_adds() {
        let recording = recording();
        let pairs = search_block(&recording, "culture.pairs");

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
                "nfd-name-under-an-nfc-query".to_string()
            ],
            "Ordinal and the pin's expression disagree on the two Unicode spellings only"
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

    /// Thirteen of the twenty-seven recorded cases replayed through the cache pass,
    /// ids and all, and the fourteen left out named in `NOT_CACHE_PASS` below, where
    /// the test holds the list against the recording in both directions so the
    /// omission is a decision and not a number a reader takes on trust.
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
    /// entry is not searched; and the seven the recording runs under
    /// `ProbeHGModule`, where `HGUserManagementModule.AddAdditionalUsers` at 321 is a
    /// third pass this file does not answer for.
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
        ];
        // The fourteen the loop below does not replay, named once. Seven drive a pass
        // this file does not answer for or never reach, and seven the recording runs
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
            "an-address-that-is-not-two-parts-adds-nobody",
            "a-url-the-framework-rejects-is-asked-of-nobody",
            "a-url-already-marked-bad-is-not-asked-again",
            "an-uncached-person-is-asked-of-the-other-world",
            "the-other-world-which-does-not-answer-adds-nobody",
        ];

        let all = search_block(&recording, "cases");
        assert_eq!(all.len(), 27, "the recording carries twenty-seven cases");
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
            replayed + 14,
            all.len(),
            "thirteen replayed and fourteen left out is the whole file"
        );

        // The fourteen are a named set and not a remainder, and the two directions are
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

    /// The divergence, taken apart: it is the combining dot above and nothing else.
    ///
    /// A test that only said "this row differs" would pass just as well if the
    /// lower-casing stopped happening at all. The assertions below say where the
    /// difference is, in three claims: the query keys to the eight code points the
    /// recording's own `lower_query` holds, the name keys to nine because the dot
    /// survives, and the name still finds itself under a query that carries the dot.
    #[test]
    fn the_divergence_is_the_combining_dot_above_and_nothing_else() {
        let recording = recording();
        let pairs = search_block(&recording, "culture.pairs");
        let pair = pairs
            .iter()
            .find(|pair| pair["name"].as_str() == Some("a-dotted-capital-I-under-a-plain-i"))
            .expect("the dotted capital I row");

        // The recording's own two lower-cased forms, read back out of the file.
        assert_eq!(
            pair["lower_first_codepoints"]
                .as_str()
                .expect("the code points"),
            "U+0069 U+0073 U+0074 U+0061 U+006E U+0062 U+0075 U+006C",
            "en-US lower-cases U+0130 to a single U+0069"
        );
        assert!(
            !pair["lower_is_invariant"].as_bool().expect("the flag"),
            "and ToLowerInvariant leaves the capital alone, on this row and no other"
        );

        // What this file keys the two sides to, and the nine code points the dot
        // makes of the name where the pin holds eight.
        assert_eq!(key("İstanbul"), "i\u{307}stanbul");
        assert_eq!(key("istanbul"), "istanbul");
        assert!(
            !QueryKey::new("istanbul").matches("İstanbul"),
            "the row the pin answers true and this file answers false"
        );
        assert!(
            QueryKey::new("i\u{307}stanbul").matches("İstanbul"),
            "and the name is still found by a query that carries the dot, so the \
             lower-casing happens and only the mapping differs"
        );
        assert!(
            !QueryKey::new("i\u{307}stanbul").matches("istanbul"),
            "the dot is not folded away either, which is the same rule as the acute's"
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

        assert!(
            seeds >= 20,
            "only {seeds} seeds in the file, which is not the cache"
        );
    }
}
