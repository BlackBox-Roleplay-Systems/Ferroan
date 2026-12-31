// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

//! The land-stat report's script section, against
//! `EstateManagementModule.HandleLandStatRequest` 1927-2092 and
//! `LLClientView.SendLandStatReply` 3611-3688 at Pin10 `7dbaf74dd6`.
//!
//! The figures here are hand-built `ObjectScriptStats`, not engine marks:
//! `ferroan-scripting`'s own tests carry the admission filter and the
//! millisecond unit
//! (`runtime::tests::the_reports_figure_is_milliseconds_and_its_bounds_are_strict`),
//! and what these carry is the report's own walk — the three empty replies and
//! which type each carries, the order rule, the cap, the two skips, the parcel
//! flag, the three filter branches and the element's shape.

use super::*;
use ferroan_llsd::Map;

fn root(local_id: u32, owner: Uuid, name: &str, parcel: (i32, &str)) -> LandStatRoot {
    LandStatRoot {
        local_id,
        task_id: Uuid::from_u128(u128::from(local_id) * 7),
        task_name: name.to_owned(),
        owner_id: owner,
        position: [1.0, 2.0, 3.0],
        rezzed_unix: 1_700_000_000 + local_id,
        parcel_id: parcel.0,
        parcel_name: parcel.1.to_owned(),
        urls: 0,
    }
}

fn stat(local_id: u32, time_ms: f32, memory: i32) -> ObjectScriptStats {
    ObjectScriptStats {
        local_id,
        time_ms,
        memory,
    }
}

fn request(report_type: u32, request_flags: u32, filter: &str) -> LandStatRequest {
    LandStatRequest {
        parcel_id: 0,
        report_type,
        request_flags,
        filter: filter.to_owned(),
    }
}

const OWNER_A: Uuid = Uuid::from_u128(742_000_000_000_000_000_000_000_000_000_001);

/// The two names the report's rows carry: one resolved and one the pin's miss
/// text for, which is what `GetUserName` answers when `GetUser` does
/// (`UserManagementModule.cs` 399-404).
fn names() -> LandStatNames {
    let mut names = LandStatNames::new();
    names.insert(OWNER_A, Some(("Ada".to_owned(), "Lovelace".to_owned())));
    names
}

/// The element's `body`, which is where every field the report writes lives.
fn body(event: &Llsd) -> &Llsd {
    match event {
        Llsd::Map(map) => map.get("body").expect("the event carries a body"),
        other => panic!("the event is not a map: {other:?}"),
    }
}

/// A map element's keys in the order the writer emitted them, read as `&str`.
/// The order is what these tests assert — `SendLandStatReply` writes each key
/// with a literal, so the element's shape is the pin's key sequence and a
/// reordering is a wire change. The `&str` is not cosmetic: `collect::<Vec<_>>`
/// against a `vec![…into()]` leaves the target type to infer, and six unrelated
/// `From<&str>` impls in the workspace's dependency graph make that inference
/// ambiguous.
fn key_order(map: &Map) -> Vec<&str> {
    map.keys().map(String::as_str).collect()
}

/// An unknown report type answers an empty reply carrying **its own** type and
/// then the script report, because 1935-1936 has no `return` — the outcome TB236
/// records and the double send the TASKS.md row names. A known type answers one
/// reply, and the empty reply an engine with no figures answers carries the
/// **literal 0** at 1983 and not the request's type, which is the difference
/// from 1946.
#[test]
fn an_unknown_type_answers_its_own_empty_reply_and_then_the_report() {
    let roots = [root(1, OWNER_A, "Box", (0, "Home"))];
    let stats = [stat(1, 19.0, 4096)];

    let unknown = land_stat_plan(&request(2, 0, ""), &roots, &stats, true);
    assert_eq!(
        unknown.sends.len(),
        2,
        "the unknown type did not double-send"
    );
    assert_eq!(
        unknown.sends[0].report_type, 2,
        "the first reply is not the request's type"
    );
    assert!(
        unknown.sends[0].candidates.is_empty(),
        "the first reply carries rows"
    );
    assert_eq!(
        unknown.sends[1].report_type, 0,
        "the second reply is not the literal 0"
    );
    assert_eq!(
        unknown.sends[1].candidates.len(),
        1,
        "the report lost its row"
    );

    let known = land_stat_plan(&request(0, 0, ""), &roots, &stats, true);
    assert_eq!(known.sends.len(), 1, "a known type double-sent");

    let bare = land_stat_plan(&request(0, 0, ""), &roots, &[], true);
    assert_eq!(
        bare.sends.len(),
        1,
        "an engine with no figures answered twice"
    );
    assert_eq!(
        bare.sends[0].report_type, 0,
        "the empty reply is not the literal 0"
    );

    // 1983 against 1946 in the one case that tells the two literals apart: an
    // unknown type has no `return` at 1936, so it double-sends over an empty
    // merge too, and the second reply still carries the literal 0 where 1946
    // carries the request's own type. With a known type the two are the same
    // word and no test can see the difference.
    let unknown_bare = land_stat_plan(&request(2, 0, ""), &roots, &[], true);
    assert_eq!(
        unknown_bare.sends.len(),
        2,
        "an unknown type with no figures did not double-send"
    );
    assert_eq!(
        unknown_bare.sends[1].report_type, 0,
        "1983 answered the request's type, not the literal 0"
    );
    assert!(
        unknown_bare.sends[1].candidates.is_empty(),
        "1983 answered rows"
    );

    // 1944-1948: with no script module answering, the empty reply carries the
    // request's own type — 2 here, where 1983 would have carried 0.
    let engineless = land_stat_plan(&request(2, 0, ""), &roots, &stats, false);
    assert_eq!(
        engineless.sends.len(),
        2,
        "the engineless path did not double-send"
    );
    assert_eq!(
        engineless.sends[0].report_type, 2,
        "the first reply is not the request's type"
    );
    assert_eq!(
        engineless.sends[1].report_type, 2,
        "1946 answers the request's type, not 0"
    );
    assert!(
        engineless.sends[1].candidates.is_empty(),
        "1946 answers rows"
    );

    // 1929-1933: the colliders report is Q742a's and the pin's handler returns
    // there, so Ferroan plans nothing for it.
    let colliders = land_stat_plan(&request(1, 0, ""), &roots, &stats, true);
    assert!(colliders.sends.is_empty(), "report 1 is not this row's");
}

/// [`ROW_ORDER_RULE`]: descending `Score`, stable. Two roots carrying an equal
/// figure keep the order the engine enumerated them in, which is what makes two
/// servers' rows differ in order while carrying the same figures.
#[test]
fn the_rows_run_in_descending_score_and_stably() {
    let roots = [
        root(1, OWNER_A, "Slow", (0, "Home")),
        root(2, OWNER_A, "Fast", (0, "Home")),
        root(3, OWNER_A, "Middle", (0, "Home")),
        root(4, OWNER_A, "Twin", (0, "Home")),
        root(5, OWNER_A, "TwinTwo", (0, "Home")),
    ];
    // 4 and 5 carry an equal figure and 4 is enumerated first, so the stable
    // sort keeps 4 ahead of 5; a sort that is not stable, or one that orders by
    // local id instead, puts 5 first.
    let stats = [
        stat(4, 50.0, 2048),
        stat(2, 100.0, 2048),
        stat(5, 50.0, 2048),
        stat(3, 75.0, 2048),
    ];
    let plan = land_stat_plan(&request(0, 0, ""), &roots, &stats, true);
    let send = finish_send(&request(0, 0, ""), &plan.sends[0], &names());
    let ids: Vec<u32> = send.rows.iter().map(|row| row.task_local_id).collect();
    assert_eq!(
        ids,
        vec![2, 3, 4, 5],
        "the rows are not descending and stable"
    );
    assert_eq!(
        send.rows.iter().map(|row| row.score).collect::<Vec<_>>(),
        vec![100.0, 75.0, 50.0, 50.0],
        "the scores are not the figures in descending order"
    );
}

/// The cap at 2087-2088: `if (items >= 100) break`, tested after the add, so a report
/// holds 100 rows and not 101 however many roots the engine answers for.
#[test]
fn the_report_holds_at_most_one_hundred_rows() {
    let roots: Vec<LandStatRoot> = (1..=140)
        .map(|id| root(id, OWNER_A, "Box", (0, "Home")))
        .collect();
    // Descending figures, so the cap keeps the loudest 100 and the skip of the
    // quietest 40 is the cap's and not the filter's.
    let stats: Vec<ObjectScriptStats> = (1..=140).map(|id| stat(id, id as f32, 2048)).collect();
    let plan = land_stat_plan(&request(0, 0, ""), &roots, &stats, true);
    assert_eq!(
        plan.sends[0].candidates.len(),
        140,
        "the walk capped before the cap"
    );
    let send = finish_send(&request(0, 0, ""), &plan.sends[0], &names());
    assert_eq!(
        send.rows.len(),
        REPORT_ROWS,
        "the report is not capped at 100"
    );
    assert_eq!(
        send.rows.first().map(|row| row.score),
        Some(140.0),
        "the loudest row is not first"
    );
    assert_eq!(
        send.rows.last().map(|row| row.score),
        Some(41.0),
        "the cap kept the wrong end"
    );
}

/// A figure whose root the scene no longer holds is the pin's `sop == null` at
/// 2019 and is skipped, and the row-level skip at 2034-2038 is ported even
/// though one engine cannot reach it: a figure of zero time and zero memory with
/// no urls is dropped, and the same figure with a url is kept.
#[test]
fn a_missing_root_is_skipped_and_the_row_level_skip_is_ported() {
    let roots = [root(1, OWNER_A, "Box", (0, "Home"))];
    // Root 9 is a figure whose part the scene no longer holds — the pin's
    // `sop == null` at 2019 — and root 1's figure is zero time and zero memory
    // with no urls, which 2034-2038 drops.
    let stats = [stat(9, 19.0, 4096), stat(1, 0.0, 0)];
    let plan = land_stat_plan(&request(0, 0, ""), &roots, &stats, true);
    assert!(
        plan.sends[0].candidates.is_empty(),
        "a figure the walk should have dropped reached its second half"
    );

    // The same figure with a url survives the skip, which is the third conjunct
    // at 2029 and the only way that conjunct is observable.
    let mut with_url = roots[0].clone();
    with_url.urls = 3;
    let plan = land_stat_plan(&request(0, 0, ""), &[with_url], &[stat(1, 0.0, 0)], true);
    assert_eq!(
        plan.sends[0].candidates.len(),
        1,
        "the url conjunct dropped a row"
    );
    let send = finish_send(&request(0, 0, ""), &plan.sends[0], &names());
    assert_eq!(send.rows[0].urls, 3, "the url count did not reach the row");
}

/// The parcel flag at 2040-2042 keeps only the roots on the requested parcel,
/// and a flag of zero keeps every root however many parcels they stand on.
#[test]
fn the_parcel_flag_keeps_only_the_requested_parcel() {
    let roots = [
        root(1, OWNER_A, "Here", (7, "Home")),
        root(2, OWNER_A, "There", (8, "Elsewhere")),
    ];
    let stats = [stat(1, 19.0, 2048), stat(2, 9.0, 2048)];

    let flagged = LandStatRequest {
        parcel_id: 7,
        ..request(0, 1, "")
    };
    let plan = land_stat_plan(&flagged, &roots, &stats, true);
    let send = finish_send(&flagged, &plan.sends[0], &names());
    assert_eq!(send.rows.len(), 1, "the parcel flag kept both roots");
    assert_eq!(
        send.rows[0].task_name, "Here",
        "the parcel flag kept the wrong root"
    );

    let plain = land_stat_plan(&request(0, 0, ""), &roots, &stats, true);
    let send = finish_send(&request(0, 0, ""), &plain.sends[0], &names());
    assert_eq!(send.rows.len(), 2, "a flag of zero dropped a root");
}

/// The three filter branches run in the pin's order — owner at 2052, task at
/// 2057, parcel at 2062 — and the `0x02` branch rejoins `firstname.lastname` at
/// 1995-2003 before matching. A word carrying no bit inside `0x0e` never reaches
/// them: the guard at 1991 is `(requestFlags & 0x0e) != 0`, and the three branches
/// test exactly `0x02`, `0x04` and `0x08`, so `hasfilter` cannot be true with none
/// of the three set and the pin's chain has no fall-through to take.
#[test]
fn the_three_filter_branches_run_in_the_pins_order() {
    let roots = [root(1, OWNER_A, "Widget", (0, "Home Sweet Home"))];
    let stats = [stat(1, 19.0, 2048)];
    let resolved = names();

    // 0x02: the owner, and the rejoin turns `ada.lovelace` into `ada lovelace`.
    let by_owner = land_stat_plan(&request(0, 0x02, "ada.lovelace"), &roots, &stats, true);
    let send = finish_send(
        &request(0, 0x02, "ada.lovelace"),
        &by_owner.sends[0],
        &resolved,
    );
    assert_eq!(send.rows.len(), 1, "the owner filter dropped a match");
    assert_eq!(
        send.rows[0].owner_name, "Ada Lovelace",
        "the name is not the pin's join"
    );

    // The same word with the owner resolved to nothing reads as the pin's miss
    // text, which the filter then does not match.
    let bare = finish_send(
        &request(0, 0x02, "ada.lovelace"),
        &by_owner.sends[0],
        &LandStatNames::new(),
    );
    assert!(
        bare.rows.is_empty(),
        "the miss text matched the owner filter"
    );

    // 0x04: the task.
    let by_task = land_stat_plan(&request(0, 0x04, "WIDGET"), &roots, &stats, true);
    assert_eq!(
        finish_send(&request(0, 0x04, "WIDGET"), &by_task.sends[0], &resolved)
            .rows
            .len(),
        1,
        "the task filter is case sensitive"
    );

    // 0x08: the parcel.
    let by_parcel = land_stat_plan(&request(0, 0x08, "sweet"), &roots, &stats, true);
    assert_eq!(
        finish_send(&request(0, 0x08, "sweet"), &by_parcel.sends[0], &resolved)
            .rows
            .len(),
        1,
        "the parcel filter dropped a match"
    );

    // 0x02 wins over 0x04 and 0x08 when the word carries both, which is the
    // order of the pin's `else if` chain.
    let both = land_stat_plan(&request(0, 0x06, "widget"), &roots, &stats, true);
    assert!(
        finish_send(&request(0, 0x06, "widget"), &both.sends[0], &resolved)
            .rows
            .is_empty(),
        "the owner branch did not win over the task branch"
    );

    // 0x10 carries no bit inside `0x0e`, so the guard at 1991 is false, `hasfilter`
    // stays false, `reformatted_filter` answers `None` and no branch runs at all:
    // every row is kept, and it is kept by the absent filter rather than by a
    // branch that matched nothing.
    let none = land_stat_plan(&request(0, 0x10, "widget"), &roots, &stats, true);
    assert_eq!(
        finish_send(&request(0, 0x10, "widget"), &none.sends[0], &resolved)
            .rows
            .len(),
        1,
        "a word with no filter bit filtered"
    );

    // 1991: no filter bit at all, so the text is never read.
    let unflagged = land_stat_plan(&request(0, 0, "widget"), &roots, &stats, true);
    assert_eq!(
        finish_send(&request(0, 0, "widget"), &unflagged.sends[0], &resolved)
            .rows
            .len(),
        1,
        "an unflagged filter was applied"
    );

    // 1997-2003: the cut at the first dot is made whenever 1996's index is
    // greater than zero, and only the text after it is appended when a character
    // follows. A filter whose dot is last therefore loses the dot and matches,
    // where a reading that leaves the text alone would carry the dot into 2048's
    // `contains` and match nothing.
    let trailing = land_stat_plan(&request(0, 0x02, "ada."), &roots, &stats, true);
    assert_eq!(
        finish_send(&request(0, 0x02, "ada."), &trailing.sends[0], &resolved)
            .rows
            .len(),
        1,
        "the pin's cut at a last-character dot was not made"
    );

    // 1996's guard: a dot at index zero is no rejoin, and the text reaches 2008
    // as it came, where a lone dot matches no owner name. A cut made
    // unconditionally empties that filter, 2008 then reads it as no filter at
    // all and the row is kept — so this is the case that reddens on the guard.
    let leading = land_stat_plan(&request(0, 0x02, "."), &roots, &stats, true);
    assert!(
        finish_send(&request(0, 0x02, "."), &leading.sends[0], &resolved)
            .rows
            .is_empty(),
        "1996's `indx > 0` guard was not carried"
    );
}

/// 1999's `indx < filter.Length - 1` counts `char`s on both sides, so a filter
/// carrying a multi-byte character before the dot still gets the rejoin 2001
/// writes. A byte index read against a char count answers differently there:
/// `"adaé.b"`'s dot is at byte 5 of 6 characters, so `5 < 5` is false and the
/// rejoin is skipped.
///
/// One row alone cannot show it. The owner branch matches with `contains`, and
/// the text before the dot is a prefix of the rejoined text, so a truncation
/// still matches the owner the rejoin would have matched. Two owners sharing
/// that prefix — `Adaé B` and `Adaé C` — answer one row to the rejoin and two to
/// the truncation, so this reddens on the byte reading and not only on a rejoin
/// that is missing altogether.
#[test]
fn the_owner_rejoin_counts_characters_and_not_bytes() {
    let owner_b = Uuid::from_u128(742_000_000_000_000_000_000_000_000_000_002);
    let roots = [
        root(1, OWNER_A, "Widget", (0, "Home")),
        root(2, owner_b, "Gadget", (0, "Home")),
    ];
    let stats = [stat(1, 19.0, 2048), stat(2, 9.0, 2048)];
    let mut resolved = LandStatNames::new();
    resolved.insert(OWNER_A, Some(("Adaé".to_owned(), "B".to_owned())));
    resolved.insert(owner_b, Some(("Adaé".to_owned(), "C".to_owned())));
    let req = request(0, 0x02, "adaé.b");
    let plan = land_stat_plan(&req, &roots, &stats, true);
    let send = finish_send(&req, &plan.sends[0], &resolved);
    let owners: Vec<&str> = send
        .rows
        .iter()
        .map(|row| row.owner_name.as_str())
        .collect();
    assert_eq!(
        owners,
        ["Adaé B"],
        "a multi-byte character before the dot skipped the rejoin"
    );
}

/// 2006's `filter.Trim()` discards its result, so a trailing space survives into
/// the lowercased text the branches match against and a filter that would match
/// on the pin does not match here. The test pins the bug rather than the fix.
#[test]
fn the_discarded_trim_leaves_its_space_in_the_filter() {
    let roots = [root(1, OWNER_A, "Widget", (0, "Home"))];
    let stats = [stat(1, 19.0, 2048)];
    let resolved = names();
    let plan = land_stat_plan(&request(0, 0x04, "widget "), &roots, &stats, true);
    assert!(
        finish_send(&request(0, 0x04, "widget "), &plan.sends[0], &resolved)
            .rows
            .is_empty(),
        "the discarded trim was carried as a fix"
    );
    // The same text without the space matches, which is what tells the two
    // apart rather than a filter that matches nothing at all.
    let plan = land_stat_plan(&request(0, 0x04, "widget"), &roots, &stats, true);
    assert_eq!(
        finish_send(&request(0, 0x04, "widget"), &plan.sends[0], &resolved)
            .rows
            .len(),
        1,
        "the unspaced filter did not match"
    );
}

/// The merge at 1950-1977 accumulates two entries under one root local id, and
/// its memory accumulation wraps the way the pin's unchecked C# `int` does. One
/// engine answers one entry per root, so the accumulation is reachable only by a
/// second engine, and the test hands the merge both.
#[test]
fn the_merge_accumulates_two_engines_and_wraps_its_memory() {
    let merged =
        merge_engine_stats(&[stat(1, 10.0, i32::MAX), stat(1, 5.0, 2048), stat(2, 1.0, 1)]);
    let first = merged.iter().find(|(id, _, _)| *id == 1).expect("root 1");
    assert_eq!(first.1, 15.0, "the times did not accumulate");
    assert_eq!(first.2, -2_147_481_601, "the memory did not wrap");
    let second = merged.iter().find(|(id, _, _)| *id == 2).expect("root 2");
    assert_eq!((second.1, second.2), (1.0, 1), "the second root moved");
}

/// The element's shape: `message` beside `body`, the three-word `RequestData`
/// inside its array of one map, and the two row arrays with the pin's key order
/// inside each map.
#[test]
fn the_event_carries_the_header_and_the_two_arrays() {
    let roots = [root(1, OWNER_A, "Widget", (0, "Home"))];
    let stats = [stat(1, 19.0, 4096)];
    let plan = land_stat_plan(&request(0, 1, ""), &roots, &stats, true);
    let send = finish_send(&request(0, 1, ""), &plan.sends[0], &names());
    let event = land_stat_event(&send);

    let Llsd::Map(map) = &event else {
        panic!("the event is not a map");
    };
    assert_eq!(
        map.get("message"),
        Some(&Llsd::String("LandStatReply".to_owned()))
    );
    let body = body(&event);
    let Llsd::Map(body) = body else {
        panic!("the body is not a map");
    };
    assert_eq!(
        key_order(body),
        vec!["RequestData", "ReportData", "DataExtended"],
        "the body's keys are not the pin's order"
    );

    // 3643-3647: `AddArrayAndMap` opens the array and the map with one call and
    // `AddEndMapAndArray` closes both, so the header is an array of one map and
    // a viewer reads it as `RequestData[0]`.
    let Llsd::Array(request_data) = body.get("RequestData").expect("RequestData") else {
        panic!("RequestData is not an array");
    };
    assert_eq!(
        request_data.len(),
        1,
        "RequestData holds more than the one map the pin opens"
    );
    let Llsd::Map(request_data) = &request_data[0] else {
        panic!("RequestData's one element is not a map");
    };
    // The three header words are `uint`s and leave as `<binary>` over four
    // big-endian bytes. They are spelled out as bytes and not written through
    // [`Llsd::uint`], because an assertion that called the same helper the
    // encoder calls would pass on any conversion the helper made.
    assert_eq!(
        request_data.get("ReportType"),
        Some(&Llsd::Binary(vec![0, 0, 0, 0]))
    );
    assert_eq!(
        request_data.get("RequestFlags"),
        Some(&Llsd::Binary(vec![0, 0, 0, 1]))
    );
    assert_eq!(
        request_data.get("TotalObjectCount"),
        Some(&Llsd::Binary(vec![0, 0, 0, 1]))
    );

    let Llsd::Array(report) = body.get("ReportData").expect("ReportData") else {
        panic!("ReportData is not an array");
    };
    let Llsd::Map(row) = &report[0] else {
        panic!("a row is not a map");
    };
    assert_eq!(
        key_order(row),
        vec![
            "LocationX",
            "LocationY",
            "LocationZ",
            "OwnerName",
            "Score",
            "TaskID",
            "TaskLocalID",
            "TaskName",
        ],
        "the row's keys are not the pin's order at 3656-3663"
    );
    // `Score` is the engine's millisecond figure and `OwnerName` the resolved
    // pair, which is the pair of fields the two named rules are about.
    assert_eq!(row.get("Score"), Some(&Llsd::Real(19.0)));
    assert_eq!(
        row.get("OwnerName"),
        Some(&Llsd::String("Ada Lovelace".to_owned()))
    );
    assert_eq!(row.get("TaskID"), Some(&Llsd::Uuid(Uuid::from_u128(7))));

    let Llsd::Array(extended) = body.get("DataExtended").expect("DataExtended") else {
        panic!("DataExtended is not an array");
    };
    let Llsd::Map(extra) = &extended[0] else {
        panic!("an extended row is not a map");
    };
    assert_eq!(
        key_order(extra),
        vec![
            "MonoScore",
            "OwnerID",
            "ParcelName",
            "PublicURLs",
            "Size",
            "TimeStamp",
        ],
        "the extended row's keys are not the pin's order at 3674-3679"
    );
    assert_eq!(extra.get("MonoScore"), Some(&Llsd::Real(0.0)));
    assert_eq!(extra.get("Size"), Some(&Llsd::Real(4096.0)));
    // `Time` is a `uint` (3679) and `1700000001` leaves as the four bytes the
    // pin base64s to `ZVPxAQ==`, not as the integer 1700000001.
    assert_eq!(
        extra.get("TimeStamp"),
        Some(&Llsd::Binary(vec![0x65, 0x53, 0xF1, 0x01]))
    );
}

/// 3649: both arrays are written only when `lsrpia.Length > 0`, so an empty
/// reply's element carries the header alone.
#[test]
fn the_two_arrays_are_absent_when_there_are_no_rows() {
    let send = LandStatSend {
        report_type: 2,
        request_flags: 0,
        rows: Vec::new(),
    };
    let event = land_stat_event(&send);
    let body = body(&event);
    let Llsd::Map(body) = body else {
        panic!("the body is not a map");
    };
    assert_eq!(
        key_order(body),
        vec!["RequestData"],
        "an empty reply wrote the row arrays"
    );
    let Llsd::Array(request_data) = body.get("RequestData").expect("RequestData") else {
        panic!("RequestData is not an array");
    };
    let Llsd::Map(request_data) = &request_data[0] else {
        panic!("RequestData's one element is not a map");
    };
    assert_eq!(
        request_data.get("ReportType"),
        Some(&Llsd::Binary(vec![0, 0, 0, 2]))
    );
    // A zero `uint` is four zero bytes and not the empty byte array the builder
    // family reduces to `<binary />`: `uintToByteArray` writes the word's own
    // four bytes whatever its value, so the element carries `AAAAAA==`.
    assert_eq!(
        request_data.get("TotalObjectCount"),
        Some(&Llsd::Binary(vec![0, 0, 0, 0]))
    );
}

/// [`single`]'s round trip, at the figures the widening got wrong: the tree holds
/// the double nearest the single's text and not the single widened, and the two
/// are a different double at every figure below. The element's figures elsewhere
/// in this file are 1.0, 2.0, 3.0, 19.0 and 4096.0, exact in both widths, which
/// is why they could not see the difference; `fixtures/land-stat/events.txt` is
/// the measured side of the same claim and its `fractional-row` and `ties` cases
/// carry the bytes.
#[test]
fn a_fractional_figure_carries_the_single_s_digits() {
    assert_eq!(single(128.3), Llsd::Real(128.3));
    assert_eq!(single(256.7), Llsd::Real(256.7));
    assert_eq!(single(0.1), Llsd::Real(0.1));
    // The cast at 3678 rounds past 2^24, where an `int` is no longer exact as a
    // `float`, so the element carries the rounded value and not the byte count.
    assert_eq!(single(16_777_217i32 as f32), Llsd::Real(16_777_216.0));
    // The two figures Q754 measured against the pin's tie rule. Bits
    // `0x43000003` is exactly 128.0000457763671875, where both `128.00004` and
    // `128.00005` read back as it and the assembly keeps the nearer one; bits
    // `0x43000400` is exactly 128.015625, an exact decimal midpoint, where .NET
    // keeps the even final digit. Rust's `Display` breaks a midpoint the odd way,
    // so the second is the one a widened value or an untied rule would miss.
    assert_eq!(single(f32::from_bits(0x4300_0003)), Llsd::Real(128.00005));
    assert_eq!(single(f32::from_bits(0x4300_0400)), Llsd::Real(128.01562));
    // The overload's own zero branch catches `-0f`, whose text keeps the sign and
    // whose bytes do not: the element carries a positive zero. `Llsd`'s equality
    // compares `f64`s and `-0.0 == 0.0`, so the sign is read off the bits and not
    // off the comparison above.
    let Llsd::Real(zero) = single(-0.0) else {
        panic!("the zero is not a real");
    };
    assert!(zero.is_sign_positive(), "the zero kept the sign of -0f");
}

/// A word above `i32::MAX` leaves unchanged. `RequestFlags` is the viewer's own
/// word, `SendLandStatReply` takes it as a `uint` (3611), and the overload writes
/// the word's four big-endian bytes with no branch that narrows them — so the
/// pin echoes `0x80000001` as `gAAAAQ==` and `u32::MAX` as `/////w==`. The test
/// this replaces asserted a saturation to `i32::MAX`, which is a number no viewer
/// sent and no viewer reads as the one it sent.
#[test]
fn a_word_above_the_integer_width_leaves_unchanged() {
    let send = LandStatSend {
        report_type: u32::MAX,
        request_flags: 0x8000_0001,
        rows: vec![LandStatRow {
            location: [0.0, 0.0, 0.0],
            owner_name: String::new(),
            score: 0.0,
            task_id: Uuid::nil(),
            task_local_id: 0x8000_0001,
            task_name: String::new(),
            owner_id: Uuid::nil(),
            parcel_name: String::new(),
            urls: 0,
            bytes: 0,
            time: 0x8000_0001,
        }],
    };
    let event = land_stat_event(&send);
    let body = body(&event);
    let Llsd::Map(body) = body else {
        panic!("the body is not a map");
    };
    let Llsd::Array(header) = body.get("RequestData").expect("RequestData") else {
        panic!("RequestData is not an array");
    };
    let Llsd::Map(header) = &header[0] else {
        panic!("RequestData's one element is not a map");
    };
    assert_eq!(
        header.get("ReportType"),
        Some(&Llsd::Binary(vec![0xFF, 0xFF, 0xFF, 0xFF]))
    );
    assert_eq!(
        header.get("RequestFlags"),
        Some(&Llsd::Binary(vec![0x80, 0, 0, 1]))
    );

    let Llsd::Array(report) = body.get("ReportData").expect("ReportData") else {
        panic!("ReportData is not an array");
    };
    let Llsd::Map(row) = &report[0] else {
        panic!("a row is not a map");
    };
    assert_eq!(
        row.get("TaskLocalID"),
        Some(&Llsd::Binary(vec![0x80, 0, 0, 1]))
    );

    let Llsd::Array(extended) = body.get("DataExtended").expect("DataExtended") else {
        panic!("DataExtended is not an array");
    };
    let Llsd::Map(extra) = &extended[0] else {
        panic!("an extended row is not a map");
    };
    assert_eq!(
        extra.get("TimeStamp"),
        Some(&Llsd::Binary(vec![0x80, 0, 0, 1]))
    );
}

/// The two named rules the module doc carries, pinned as strings so a doc and a
/// constant cannot drift and so a comparison between two servers' reports has
/// one place to read them from.
#[test]
fn the_two_named_rules_are_the_ones_the_docs_name() {
    assert_eq!(ROW_ORDER_RULE, "descending Score, stable");
    assert_eq!(
        SCORE_UNIT_RULE,
        "Score is milliseconds; ScriptTotal is seconds"
    );
}

/// [`joined_owner_name`]: the pin's join and its miss text.
#[test]
fn the_owner_name_is_the_pins_join_or_its_miss_text() {
    assert_eq!(
        joined_owner_name(Some(&("Ada".to_owned(), "Lovelace".to_owned())), OWNER_A),
        "Ada Lovelace"
    );
    assert_eq!(
        joined_owner_name(None, OWNER_A),
        format!("UnknownUMM2 {OWNER_A}")
    );
}
/// `fixtures/land-stat/events.txt`, read the way
/// `crates/ferroan-client/src/circuit_groups.rs` reads the group-membership
/// recording: the `env` line names the assembly, and each `case` line carries the
/// oracle's canonical form of its input beside the exact bytes it recorded.
/// `tools/land-stat-oracle` builds no Tranquillity source and needs no pin
/// checkout, because the package version is the whole stack — so what is recorded
/// here is `LLSDxmlEncode2`'s own code and not a runtime table.
fn land_stat_recording() -> Vec<(&'static str, &'static str, Vec<u8>)> {
    let recording = include_str!("../../../../fixtures/land-stat/events.txt");
    assert!(
        recording.starts_with("env structured-data=1.2.0.0\n"),
        "the recording is not the 1.2.9 assembly's"
    );
    recording
        .lines()
        .filter_map(|line| line.strip_prefix("case "))
        .map(|rest| {
            let (name, fields) = rest
                .split_once(" in=")
                .expect("case line without an input field");
            let (input, out_hex) = fields
                .split_once(" out=")
                .unwrap_or_else(|| panic!("case {name} without an output field: {fields}"));
            let out = if out_hex == "-" {
                Vec::new()
            } else {
                unhex(name, out_hex)
            };
            (name, input, out)
        })
        .collect()
}

/// One case's recorded bytes, with the case's own input checked against the send
/// the caller means to feed, so no case answers for a different one.
fn recorded_bytes(name: &str, input: &str) -> Vec<u8> {
    let (_, recorded_input, out) = land_stat_recording()
        .into_iter()
        .find(|(case, _, _)| *case == name)
        .unwrap_or_else(|| panic!("the recording carries no case {name}"));
    assert_eq!(
        recorded_input, input,
        "case {name}'s recorded input is not the test's"
    );
    out
}

fn unhex(name: &str, hex: &str) -> Vec<u8> {
    assert_eq!(
        hex.len() % 2,
        0,
        "case {name}'s recorded bytes are not whole"
    );
    (0..hex.len())
        .step_by(2)
        .map(|i| {
            u8::from_str_radix(&hex[i..i + 2], 16)
                .unwrap_or_else(|error| panic!("case {name}: bad hex {hex}: {error}"))
        })
        .collect()
}

/// The six cases `tools/land-stat-oracle/Program.cs` 58-168 records, rebuilt here
/// from the same figures. The rebuild is not a second transcription of the input:
/// `canonical` formats these very values into the string the recording's `in=`
/// field holds, so a case whose figures drifted would fail that comparison before
/// it reached the bytes.
///
/// The ids are the seeded-uuid shape `fixtures/group-memberships/seed.sql` uses,
/// which is what the oracle's own three carry (`Program.cs` 54-56).
fn recorded_cases() -> Vec<(&'static str, LandStatSend)> {
    let owner = Uuid::from_u128(9);
    let task = Uuid::from_u128(7);
    let other = Uuid::from_u128(10);
    vec![
        // The unknown type's empty answer, which carries that type and no rows
        // (`EstateManagementModule.cs` 1935-1936) and so no two arrays at 3649.
        (
            "empty-reply",
            LandStatSend {
                report_type: 2,
                request_flags: 0,
                rows: Vec::new(),
            },
        ),
        (
            "fractional-row",
            LandStatSend {
                report_type: 0,
                request_flags: 1,
                rows: vec![LandStatRow {
                    location: [128.3, 256.7, 30.125],
                    owner_name: "Ada Lovelace".to_owned(),
                    score: 0.1,
                    task_id: task,
                    task_local_id: 1,
                    task_name: "Widget".to_owned(),
                    owner_id: owner,
                    parcel_name: "Home".to_owned(),
                    urls: 3,
                    bytes: 4096,
                    time: 1_700_000_001,
                }],
            },
        ),
        // An encoder input, and not a report this module carries. Type 1 is
        // Q742a's: 1929-1933 delegates it to `LandCollidersStatRequest`, which
        // answers at 2195 with the colliders' own rows, and `land_stat_plan`
        // answers type 1 with no send at all. Nor is the case the empty merged
        // figure's answer, 1981-1986, which carries the literal 0 and
        // `new LandStatReportItem[0]`. What it witnesses is the four shapes the
        // builder family reduces to `<real>0</real>`, `<string />`, `<uuid />` and
        // `<integer />`, and the other serializers do not.
        (
            "zero-nil-empty",
            LandStatSend {
                report_type: 1,
                request_flags: 0,
                rows: vec![LandStatRow {
                    location: [0.0, 0.0, 0.0],
                    owner_name: String::new(),
                    score: 0.0,
                    task_id: Uuid::nil(),
                    task_local_id: 0,
                    task_name: String::new(),
                    owner_id: Uuid::nil(),
                    parcel_name: String::new(),
                    urls: 0,
                    bytes: 0,
                    time: 0,
                }],
            },
        ),
        (
            "flags-above-int-max",
            LandStatSend {
                report_type: 0,
                request_flags: 0x8000_0001,
                rows: vec![LandStatRow {
                    location: [1.0, 2.0, 3.0],
                    owner_name: "A".to_owned(),
                    score: 5.0,
                    task_id: task,
                    task_local_id: 0x8000_0001,
                    task_name: "B".to_owned(),
                    owner_id: other,
                    parcel_name: "P".to_owned(),
                    urls: 2,
                    bytes: 8,
                    time: 0x8000_0001,
                }],
            },
        ),
        (
            "wide-size",
            LandStatSend {
                report_type: 0,
                request_flags: 0,
                rows: vec![LandStatRow {
                    // 16777217 is 2^24 + 1, past the point where an `int` stops
                    // being exact as a `float`, so the cast at 3678 rounds it; and
                    // `Urls` at `int.MaxValue` is the one figure typed `int`, which
                    // stays an integer at its own width's ceiling.
                    location: [4.0, 5.0, 6.0],
                    owner_name: "C".to_owned(),
                    score: 7.0,
                    task_id: task,
                    task_local_id: 9,
                    task_name: "D".to_owned(),
                    owner_id: owner,
                    parcel_name: "E".to_owned(),
                    urls: i32::MAX,
                    bytes: 16_777_217,
                    time: 10,
                }],
            },
        ),
        (
            "ties",
            LandStatSend {
                report_type: 0,
                request_flags: 0,
                rows: vec![
                    LandStatRow {
                        location: [1.0, 2.0, 3.0],
                        owner_name: "Tie".to_owned(),
                        score: f32::from_bits(0x4300_0003),
                        task_id: task,
                        task_local_id: 11,
                        task_name: "U".to_owned(),
                        owner_id: owner,
                        parcel_name: "V".to_owned(),
                        urls: 1,
                        bytes: 12,
                        time: 13,
                    },
                    LandStatRow {
                        location: [1.0, 2.0, 3.0],
                        owner_name: "Tie".to_owned(),
                        score: f32::from_bits(0x4300_0400),
                        task_id: task,
                        task_local_id: 12,
                        task_name: "V".to_owned(),
                        owner_id: other,
                        parcel_name: "W".to_owned(),
                        urls: 1,
                        bytes: 12,
                        time: 13,
                    },
                ],
            },
        ),
    ]
}

/// One case's input in the oracle's canonical form, which
/// `tools/land-stat-oracle/Program.cs` 267-290 writes: `reportType,requestFlags`
/// and then one `|`-separated group of thirteen comma-separated fields per row in
/// `LandStatReportItem`'s own field order — the order that decides which `AddElem`
/// overload each figure takes at 3656-3679. The three positions and the score are
/// the eight hex digits of their bits and not a decimal spelling, so a recorded
/// figure is exact and a reader need not guess the width it was read at; the names
/// are their UTF-8 bytes in uppercase hex, or `-` when empty, so the empty string
/// and a name of one NUL are different fields. The two ids come off `as_bytes` and
/// not off an integer form, the way `circuit_groups.rs`'s `hex32` takes them, so
/// the digits are the pin's field order and not a width the crate chose.
fn canonical(send: &LandStatSend) -> String {
    let mut text = format!("{},{}", send.report_type, send.request_flags);
    for row in &send.rows {
        text.push('|');
        text.push_str(&bits(row.location[0]));
        text.push(',');
        text.push_str(&bits(row.location[1]));
        text.push(',');
        text.push_str(&bits(row.location[2]));
        text.push(',');
        text.push_str(&hex_text(&row.owner_name));
        text.push(',');
        text.push_str(&hex32(row.owner_id));
        text.push(',');
        text.push_str(&bits(row.score));
        text.push(',');
        text.push_str(&hex32(row.task_id));
        text.push(',');
        text.push_str(&row.task_local_id.to_string());
        text.push(',');
        text.push_str(&hex_text(&row.task_name));
        text.push(',');
        text.push_str(&row.bytes.to_string());
        text.push(',');
        text.push_str(&row.urls.to_string());
        text.push(',');
        text.push_str(&row.time.to_string());
        text.push(',');
        text.push_str(&hex_text(&row.parcel_name));
    }
    text
}

/// A `float` as the eight uppercase hex digits of its own bits, which is what
/// `Program.cs` 294's `SingleToUInt32Bits(value).ToString("X8")` writes.
fn bits(value: f32) -> String {
    format!("{:08X}", value.to_bits())
}

/// A name as its UTF-8 bytes in uppercase hex, or `-` when it is empty, which is
/// `Program.cs` 298-302.
fn hex_text(value: &str) -> String {
    let bytes = value.as_bytes();
    if bytes.is_empty() {
        return "-".to_owned();
    }
    let mut text = String::with_capacity(bytes.len() * 2);
    for byte in bytes {
        text.push_str(&format!("{byte:02X}"));
    }
    text
}

fn hex32(value: Uuid) -> String {
    let mut text = String::with_capacity(32);
    for byte in value.as_bytes() {
        text.push_str(&format!("{byte:02X}"));
    }
    text
}

/// FIX 4's evidence: [`land_stat_event`] against the bytes
/// `LLClientView.SendLandStatReply` (3611-3688) enqueued through
/// `EventQueueGetHandlers.StartEvent`/`EndEventToBytes` (48-56, 68-73), which is
/// the encoder's own output and not a Ferroan round trip. `to_xml_builder`'s
/// wrapper comes off the way the event queue takes it, because the queue stores
/// the element and not the document (`event_queue.rs`), and the builder family is
/// the one whose empty rules the pin's encoder writes.
///
/// What this does **not** cover is the walk: the order rule, the 100-row cap, the
/// two skips, the parcel flag and the three filter branches are proved against the
/// lines at 1927-2092 and not against a recording, because the pin's rows come out
/// of a live engine's figures and no fixture can carry them.
/// `docs/found/Q742.md` says the same of its own evidence line.
#[test]
fn the_event_is_the_bytes_the_pin_enqueued() {
    let recording = land_stat_recording();
    let cases = recorded_cases();
    assert_eq!(
        recording
            .iter()
            .map(|(name, _, _)| *name)
            .collect::<Vec<_>>(),
        cases.iter().map(|(name, _)| *name).collect::<Vec<_>>(),
        "the recording and the test's cases are not the same list"
    );
    for (name, send) in &cases {
        let document = ferroan_llsd::to_xml_builder(&land_stat_event(send));
        assert!(
            document.starts_with(b"<llsd>") && document.ends_with(b"</llsd>"),
            "case {name}'s document carries no wrapper to strip"
        );
        assert_eq!(
            &document[6..document.len() - 7],
            recorded_bytes(name, &canonical(send)).as_slice(),
            "case {name}'s event is not the bytes the pin enqueued"
        );
    }
}
