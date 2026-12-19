// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT
//
// `match_spans` — the spans `Regex.Matches(input)` enumerates, which Q376's
// notecard find strides into its `[line, column, length, ...]` list
// (`LSLSystemAPI.cs` 10369-10381 at Pin10). Every case below is a shape the
// walk can get wrong and a wrong implementation answers differently: the
// advance past an empty match, the whole match rather than its groups, the
// unit indices an astral character occupies, and the two errors the caller
// turns into a shout.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use ferroan_regex::{MatchBound, MatchClock, MatchError, match_count, match_spans, prepare_match};

#[test]
fn every_match_is_reported_with_its_own_span() {
    assert_eq!(match_spans("o", "foo bar").unwrap(), vec![(1, 2), (2, 3)]);
    // A pattern that matches twice in one run does not overlap: `Regex.Matches`
    // never re-reads a unit, so `aa` against `a` is two matches and not one.
    assert_eq!(
        match_spans("a", "aaa").unwrap(),
        vec![(0, 1), (1, 2), (2, 3)]
    );
    assert_eq!(
        match_spans("z", "abc").unwrap(),
        Vec::<(usize, usize)>::new()
    );
    assert_eq!(match_spans("", "abc").unwrap().len(), 4, "the empty match");
}

#[test]
fn an_empty_match_advances_one_unit_and_ends_at_the_subject() {
    // `Regex.Matches` of an empty pattern matches at every offset up to and
    // including the subject's end, and the walk must not loop on the last one.
    // An anchor is not this shape: `^` matches at the start alone without
    // `Multiline`, so it answers one zero-width match and the walk stops.
    assert_eq!(
        match_spans("", "ab").unwrap(),
        vec![(0, 0), (1, 1), (2, 2)],
        "a zero-width match at each offset"
    );
    assert_eq!(match_spans("", "").unwrap(), vec![(0, 0)]);
    assert_eq!(match_spans("^", "ab").unwrap(), vec![(0, 0)], "an anchor");
}

#[test]
fn the_span_is_the_whole_match_not_its_groups() {
    // `captures` flattens every successful group of every match into one list,
    // which is why this walk exists: a pattern with groups must still answer
    // the match's own start and length, or the strided list carries a group's
    // index where the pin's `m.Index` is.
    let spans = match_spans("(a)(b)", "abab").unwrap();
    assert_eq!(spans, vec![(0, 2), (2, 4)], "two matches, each two units");
    let groups = ferroan_regex::captures("(a)(b)", "abab", 0).unwrap();
    assert_eq!(groups.len(), 6, "the group walk carries six records");
    // The first record of each match is group 0, whose units are the match, and
    // the second is the group whose index the strided list would carry in place
    // of the match's own if the two were confused.
    assert_eq!(groups[0].index, 0, "group 0 starts the match");
    assert_eq!(groups[0].units.len(), 2);
    assert_eq!(groups[1].index, 0, "group 1 is the match's first unit");
    assert_eq!(groups[1].units.len(), 1);
    assert_eq!(groups[2].index, 1, "group 2 is one unit in");
    assert_eq!(groups[3].index, 2, "the second match starts at unit 2");
}

#[test]
fn the_indices_are_utf16_units_not_bytes_or_code_points() {
    // An astral character is two units, and the pin's `Match.Index` counts
    // units: `é` is one unit and U+1F600 is two, so the second match of
    // `a😀b` starts at 3 and not at 2 (bytes) or 2 (code points).
    let spans = match_spans("b", "a\u{1F600}b").unwrap();
    assert_eq!(spans, vec![(3, 4)]);
    // A character the fold widens is still one unit here: `é` as U+0065 U+0301.
    assert_eq!(match_spans("\u{301}", "e\u{301}x").unwrap(), vec![(1, 2)]);
}

#[test]
fn the_span_count_agrees_with_the_count_walk() {
    // Both walk `Regex.Matches`; a divergence between them is a bug in one of
    // the two, and the notecard reads use the spans for the list and the count
    // for the number, so the two answers must never part company.
    for (pattern, subject) in [
        ("a", "aaa"),
        ("(a|b)+", "abba"),
        ("\\d+", "a1b22c333"),
        ("^", "ab\n"),
        ("", "abc"),
        ("(x)?y", "yy y"),
    ] {
        let spans = match_spans(pattern, subject).unwrap();
        assert_eq!(
            spans.len(),
            match_count(pattern, subject).unwrap(),
            "{pattern:?} against {subject:?}"
        );
    }
}

#[test]
fn a_pattern_the_engine_refuses_is_reported_before_any_subject_is_read() {
    // The notecard bodies build the pattern before they read a card, so the
    // error has to arrive without a subject at all.
    assert!(matches!(
        match_spans("(a", "anything"),
        Err(MatchError::Invalid { .. })
    ));
}

#[test]
fn a_subject_past_the_engine_cap_is_refused_with_its_id() {
    let subject = "a".repeat(ferroan_regex::SUBJECT_CHAR_LIMIT as usize + 1);
    match match_spans("a", &subject) {
        // The id the engine reports, spelled here because the test crate does
        // not carry `ferroan-diag`; `MatchBound::DEFAULT`'s `subject_id` is the
        // same string.
        Err(MatchError::Limit { id }) => assert_eq!(id, "regex.subject-chars"),
        other => panic!("the subject cap was not reported: {other:?}"),
    }
}

#[test]
fn the_clock_walks_agree_with_the_free_walks() {
    // `MatchClock::match_spans` and `MatchClock::match_count` run the same
    // `Regex.Matches` walk under one call's deadline instead of one per match.
    // Where neither reaches a deadline the two must answer alike — the notecard
    // reads walk a card under the clock and the frame's replay oracle strides
    // the free walk, and the two answers must never part company.
    for (pattern, subject) in [
        ("a", "aaa"),
        ("(a|b)+", "abba"),
        ("\\d+", "a1b22c333"),
        ("^", "ab\n"),
        ("", "abc"),
        ("(x)?y", "yy y"),
        ("o", "foo bar"),
        ("(a)(b)", "abab"),
    ] {
        let prepared = prepare_match(pattern).unwrap();
        let mut span_walk = MatchClock::new(MatchBound::DEFAULT);
        assert_eq!(
            span_walk.match_spans(&prepared, subject).unwrap(),
            match_spans(pattern, subject).unwrap(),
            "{pattern:?} against {subject:?}"
        );
        let mut count_walk = MatchClock::new(MatchBound::DEFAULT);
        assert_eq!(
            count_walk.match_count(&prepared, subject).unwrap(),
            match_count(pattern, subject).unwrap(),
            "{pattern:?} against {subject:?}"
        );
    }
}

#[test]
fn a_clock_with_no_time_left_refuses_both_walks() {
    // A bound whose deadline is the moment it started: the first search is
    // already late, so both walks refuse before running one step. This is the
    // deterministic half of the shared deadline; the timing half is
    // ferroan-scene's walk-timeout test, which needs a real 250 ms bound.
    // The id is a test-only string no production code reports, so it has no
    // `docs/LIMITS.md` row, as the other two test bounds in the crate's
    // unit tests use.
    const BOUND: MatchBound = MatchBound {
        id: "test.clock-walk-no-time",
        millis: 0,
        route: "test.clock-walk-no-time",
        subject_units: ferroan_regex::SUBJECT_CHAR_LIMIT,
        subject_id: "regex.subject-chars",
        subject_route: "regex.subject",
    };
    let prepared = prepare_match("a").unwrap();
    let mut span_walk = MatchClock::new(BOUND);
    assert!(matches!(
        span_walk.match_spans(&prepared, "aaa"),
        Err(MatchError::Timeout { .. })
    ));
    let mut count_walk = MatchClock::new(BOUND);
    assert!(matches!(
        count_walk.match_count(&prepared, "aaa"),
        Err(MatchError::Timeout { .. })
    ));
}

#[test]
fn the_clock_walk_keeps_the_record_cap() {
    // The span walk stops at `regex.capture-records` under the clock as the
    // free walk stops: an empty pattern matches at every offset of a subject at
    // the cap, one more span than the cap holds, and the refusal names the
    // record id and not the subject's — the subject is at the cap, not past it.
    //
    // The bound is this file's own and not `MatchBound::DEFAULT`: the walk is
    // 65,537 empty-pattern matches and under DEFAULT's real 250 ms it measures
    // about 240 ms, so a loaded host expires the deadline first and the walk
    // answers `Timeout` where this test witnesses the record cap. Measured two
    // failures in eighty `--exact` runs at loadavg 1.2-1.4 on 19 December 2026,
    // every captured panic the `other =>` arm below reporting
    // `Err(Timeout { .. })`. A deadline far above the work makes the record cap
    // deterministically the first bound the walk reaches, which is what this
    // test is for; the timeout side is witnessed above and the real 250 ms
    // bound is ferroan-scene's walk-timeout test. The id is a test-only string
    // no production code reports, so it has no `docs/LIMITS.md` row, as the
    // bound above and the crate's two unit-test bounds use.
    const BOUND: MatchBound = MatchBound {
        id: "test.clock-walk-record-cap",
        millis: 60_000,
        route: "test.clock-walk-record-cap",
        subject_units: ferroan_regex::SUBJECT_CHAR_LIMIT,
        subject_id: "regex.subject-chars",
        subject_route: "regex.subject",
    };
    let prepared = prepare_match("").unwrap();
    let mut clock = MatchClock::new(BOUND);
    let subject = "a".repeat(ferroan_regex::SUBJECT_CHAR_LIMIT as usize);
    match clock.match_spans(&prepared, &subject) {
        Err(MatchError::Limit { id }) => assert_eq!(id, "regex.capture-records"),
        other => panic!("the record cap was not reported: {other:?}"),
    }
}
