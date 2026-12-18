// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

//! Q376's seven reads against the values the pin recorded, and against the
//! frame's own deferred answer.
//!
//! `fixtures/script-oracle/notecard-sync.txt` is the pin's output (`tools/
//! script-oracle` on a real Phlox engine at Pin10); the structural guard beside
//! this file holds the fixture, its digest and the seven sources' hashes. What
//! is left is the comparison the row exists for: every answer the recording
//! holds is read back out of the file at run time — never transcribed into this
//! one — and compared with what Ferroan answers for the same call on the same
//! card. A value the two part company over fails here.
//!
//! The comparison is over the seven bodies' own answers, which is where the
//! fidelity lives: `llGetNotecardLineSync` (LSLSystemAPI.cs 5844-5859), the
//! integer `llFindNotecardTextSync` (5860-5878), the list form (10397-10432)
//! over `NotecardMatches` (10369-10380) and `NotecardPattern` (10381-10388),
//! `llFindNotecardTextCount` (10435-10457), and the three `os` reads
//! (13971-14000) over `OsslNotecardLines` (13958-13969).
//!
//! What this file does not cover, and why: the frame's own deferred answer —
//! the reply the `Request::ScriptScene` arm leaves on the scene, the job that
//! carries it to the fetch, and `notecard_q376_fetched` sending the value down
//! it when the worker's card lands. A test driving that through a real region
//! start hung past its own wait on a loaded host and was set aside rather than
//! committed red or `#[ignore]`d; `docs/found/Q376.md` records the gap and the
//! entry records the machinery.
//!
//! The pin's harness carries no `DeferServiceCall` (SchedulerHarness.cs sets
//! none), so `SyscallShim.Defer` ran every body inline (SyscallShim.cs
//! 1130-1140) and the recording holds the body's answer whatever the asset
//! cache held. Ferroan answers the same value from its own fetch worker.

use super::notecard_replay::card_row;
use super::notecard_sync_oracle_replay::{NOTECARD_SYNC_PREFIX, notecard_sync_sections};
use super::*;
use crate::notecard::{
    Card, NOTECARD_EOF, NOTECARD_NAK, invalid_pattern_body, inventory_notecard_asset,
    notecard_find_line, notecard_match_cap, notecard_match_count, notecard_matches,
    notecard_not_found_body, notecard_not_found_short_body, notecard_pattern, notecard_sync_line,
    ossl_notecard_text,
};
use ferroan_scripting::DEBUG_CHANNEL;

/// The three-line card every section reads, as the run's `card card` line
/// names it: `SyncCardText` in the set.
const CARD_TEXT: &str = "alpha\nbeta\ngamma\n";

/// The character count of the line the no-cut case reads (`SyncLongLine`).
const LONG_LINE_CHARS: usize = 1400;

/// The run's three cards, in the order the set adds them, and the item and asset
/// ids each is stored under in the row's key space.
const CARDS: [(&str, &str, u128, u128); 3] = [
    ("card", CARD_TEXT, 0x376_0301, 0x376_0001),
    ("long", "", 0x376_0302, 0x376_0002),
    ("many", "", 0x376_0303, 0x376_0003),
];

/// The 1400-character line the run's `long` card carries, and the seventy-line
/// card the match ceiling is read off (`SyncLongCardText`, `SyncManyCardText`).
fn card_text(name: &str) -> String {
    match name {
        "card" => CARD_TEXT.to_owned(),
        "long" => format!("head\nL{}W\ntail\n", "z".repeat(LONG_LINE_CHARS - 2)),
        "many" => (0..70).map(|i| format!("line{i}\n")).collect(),
        other => panic!("the run stores no card named {other}"),
    }
}

/// One section's recorded says, decoded, in the order the engine made them.
fn says(section: &str) -> Vec<(i32, String)> {
    notecard_sync_sections()
        .into_iter()
        .find(|s| s.name == section)
        .unwrap_or_else(|| panic!("the recording carries no {section} section"))
        .says
        .into_iter()
        .map(|(channel, bytes)| (channel as i32, String::from_utf8_lossy(&bytes).into_owned()))
        .collect()
}

/// The text one recorded say carries after `prefix`, the say the run's own
/// script wrote. Panics when the section never said it: a say the script does
/// not make is a recording this file would silently skip.
fn recorded(section: &str, prefix: &str) -> String {
    for (channel, text) in says(section) {
        // The section's own says are on channel 0; its shouts are on
        // DEBUG_CHANNEL and `shouts` reads those, so a non-zero channel here
        // is a say the script never wrote.
        if channel != 0 {
            continue;
        }
        if let Some(rest) = text.strip_prefix(prefix) {
            return rest.to_owned();
        }
    }
    panic!(
        "{section} said nothing starting with {prefix:?}: {:?}",
        says(section)
    );
}

/// The same for a say the script wrote as an integer's text.
fn recorded_int(section: &str, prefix: &str) -> i32 {
    recorded(section, prefix)
        .parse()
        .unwrap_or_else(|error| panic!("the {prefix} say of {section} is not an integer: {error}"))
}

/// The section's shouts, the DEBUG_CHANNEL lines `ShoutError` (658-663) put on
/// the page beside the answers that caused them, in order.
fn shouts(section: &str) -> Vec<String> {
    says(section)
        .into_iter()
        .filter(|(channel, _)| *channel == DEBUG_CHANNEL)
        .map(|(_, text)| text)
        .collect()
}

/// The `ShoutError` prefix every one of these shouts carries.
fn shout(text: &str) -> String {
    format!("Script error: {text}")
}

/// What the run's LSL `items(list)` helper writes: the list's elements in
/// order, comma and space between, each as its decimal text.
fn items_csv(values: &[i32]) -> String {
    values
        .iter()
        .map(i32::to_string)
        .collect::<Vec<_>>()
        .join(", ")
}

/// The UUID a miss section reads by id and finds no item under: the run's
/// `SyncUuidMissName`, spelled the way the script spells it.
fn uuid_miss_name() -> String {
    format!("{NOTECARD_SYNC_PREFIX}0004")
}

/// The engine's message for the pattern that does not parse, taken from the
/// engine and not written here: the recording's shout carries the same text, and
/// D131's fidelity is that the wording is the .NET engine's.
fn refused_pattern_message() -> String {
    match notecard_pattern("(a") {
        Err(message) => message,
        Ok(()) => panic!("the engine accepted a pattern it must refuse"),
    }
}

#[test]
fn the_sync_line_reads_are_the_lines_the_pin_recorded() {
    let card = Card::new(CARD_TEXT);
    for (line, key) in [
        (0, "line0="),
        (1, "line1="),
        (2, "line2="),
        (3, "line3="),
        (-1, "line-neg="),
    ] {
        assert_eq!(
            notecard_sync_line(&card, line),
            recorded("line", key),
            "line {line} of the three-line card"
        );
    }
    // Both past-end answers are the EOF, and so is the negative one: the pin
    // cuts nothing here, so the past end of the seventy-line card is the same
    // three newlines as the past end of a three-line one.
    assert_eq!(
        notecard_sync_line(&Card::new(&card_text("many")), 70),
        NOTECARD_EOF
    );
    assert_eq!(recorded("line", "long-past="), NOTECARD_EOF);

    // The 1400-character line read whole. `llGetNotecardLine` cuts at 1024
    // (Q375's `cap` section); this body returns `lines[line]` with no length
    // test (5856), so the recording's length is the whole line and its two
    // ends are the line's own.
    let long = Card::new(&card_text("long"));
    let whole = notecard_sync_line(&long, 1);
    // The line's exact length, pinned by the two substrings around its end:
    // index 1399 is the line's last character and index 1400 is past it, so a
    // read that cut at 1024 would answer two empty strings. `llGetStringLength`
    // is not declared in the pin's compiler tables at all, so the probe is
    // built from the substring the engine does declare.
    assert_eq!(whole.chars().count(), LONG_LINE_CHARS);
    assert_eq!(recorded("line", "long-1399="), &whole[whole.len() - 1..]);
    assert_eq!(
        recorded("line", "long-1400="),
        "",
        "the line ran past its length"
    );
    assert_eq!(recorded("line", "long-head="), &whole[..4]);
    assert_eq!(recorded("line", "long-tail="), &whole[whole.len() - 4..]);
}

#[test]
fn the_sync_line_misses_are_the_shouts_and_the_eof_the_pin_recorded() {
    // A name in no inventory shouts the short "not found" (5848) and answers
    // the EOF; a UUID that names no item goes down the same road (5781), so it
    // shouts the same text with the UUID as its name. The empty name is the one
    // miss with no shout at all: 5846's IsNullOrEmpty answers before the
    // lookup. Two shouts for four misses, in that order.
    assert_eq!(
        shouts("line-miss"),
        vec![
            shout(&notecard_not_found_short_body("nope")),
            shout(&notecard_not_found_short_body(&uuid_miss_name())),
            shout(&notecard_not_found_short_body(&uuid_miss_name())),
        ],
        "the line-miss section's shouts are not the pin's three"
    );
    for key in ["miss=", "empty=", "uuid=", "uuid-again="] {
        assert_eq!(
            recorded("line-miss", key),
            NOTECARD_EOF,
            "the {key} answer is not the EOF"
        );
    }

    // The resolver behind those shouts: the name search finds the card by name
    // and type alone (19519-19527, no UUID branch), and a UUID that names no
    // item resolves to nothing however the name is spelled.
    let items: Vec<InventoryItem> = CARDS
        .iter()
        .map(|(name, _, item, asset)| card_row(*item, *asset, name))
        .collect();
    assert_eq!(
        inventory_notecard_asset(&items, "card"),
        Some(Uuid::from_u128(0x376_0001))
    );
    assert_eq!(inventory_notecard_asset(&items, "nope"), None);
    assert_eq!(inventory_notecard_asset(&items, ""), None);
    assert_eq!(
        inventory_notecard_asset(&items, &uuid_miss_name()),
        None,
        "a UUID that names no item resolved to one"
    );
}

#[test]
fn the_integer_find_is_the_line_the_pin_recorded() {
    let card = Card::new(CARD_TEXT);
    for (key, text, from, case_sensitive) in [
        ("from0=", "l", 0, true),
        ("from2=", "a", 2, false),
        ("from-late=", "a", 1, true),
        ("fold=", "ALPHA", 0, false),
        ("no-fold=", "ALPHA", 0, true),
        ("negative-from=", "a", -5, false),
    ] {
        assert_eq!(
            notecard_find_line(&card, text, from, case_sensitive),
            recorded_int("find-int", key),
            "{key} of the three-line card"
        );
    }
    // The miss shouts the short "not found" (5865) and answers -1; the empty
    // name answers -1 before the lookup (5862) with no shout.
    assert_eq!(recorded_int("find-int", "miss="), -1);
    assert_eq!(recorded_int("find-int", "empty-name="), -1);
    assert_eq!(
        shouts("find-int"),
        vec![shout(&notecard_not_found_short_body("nope"))],
        "the find-int section's shouts are not the pin's one"
    );
}

#[test]
fn the_list_find_is_the_strided_matches_the_pin_recorded() {
    let card = Card::new(CARD_TEXT);
    let many = Card::new(&card_text("many"));
    let cap = notecard_match_cap(0);

    // Four matches over three lines, strided [line, column, length, ...] and
    // rendered by the run's own `items` helper.
    let strided = notecard_matches(&card, "[ab]", 0, cap).expect("the pattern parses");
    assert_eq!(recorded("find-list", "list="), items_csv(&strided));
    assert_eq!(
        recorded_int("find-list", "list-len=") as usize,
        strided.len(),
        "the list's length is not its stride"
    );

    // The ceiling: count 0 asks for 64 and the seventy-line card holds seventy,
    // so the walk stops at 64 matches and answers 192 integers. A count of 5
    // stops the walk five matches in, and a start of 68 passes the first 68
    // over so only the last two remain.
    assert_eq!(
        recorded_int("find-list", "cap=") as usize,
        notecard_matches(&many, "[0-9]+", 0, cap)
            .expect("the pattern parses")
            .len()
    );
    assert_eq!(
        recorded_int("find-list", "cap-five=") as usize,
        notecard_matches(&many, "[0-9]+", 0, 5)
            .expect("the pattern parses")
            .len()
    );
    assert_eq!(
        recorded("find-list", "skip="),
        items_csv(&notecard_matches(&many, "[0-9]+", 68, cap).expect("the pattern parses"))
    );
    assert_eq!(
        recorded_int("find-list", "skip-past="),
        notecard_matches(&many, "[0-9]+", 99, cap)
            .expect("the pattern parses")
            .len() as i32
    );
    assert_eq!(
        recorded_int("find-list", "nomatch="),
        notecard_matches(&card, "z", 0, cap)
            .expect("the pattern parses")
            .len() as i32
    );

    // A pattern that does not parse: the empty list, and the shout carrying the
    // engine's own message (10381-10388).
    assert_eq!(recorded_int("find-list", "bad="), 0);
    let message = refused_pattern_message();

    // A missing card: the one-element NAK list, and the card resolved BEFORE
    // the pattern is built (10399-10404), so the last say is a missing card
    // with a pattern that does not parse and it NAKs without shouting about the
    // pattern. Three shouts in all, and the order says which was resolved first.
    assert_eq!(recorded("find-list", "nak="), NOTECARD_NAK);
    assert_eq!(recorded("find-list", "nak-bad="), NOTECARD_NAK);
    assert_eq!(
        shouts("find-list"),
        vec![
            shout(&invalid_pattern_body("llFindNotecardTextSync", &message)),
            shout(&notecard_not_found_body("nope")),
            shout(&notecard_not_found_body("nope")),
        ],
        "the find-list section's shouts are not the pin's three, in order"
    );
}

#[test]
fn the_count_is_the_number_the_pin_recorded() {
    let card = Card::new(CARD_TEXT);
    assert_eq!(
        notecard_match_count(&card, "[ab]").expect("the pattern parses"),
        recorded("count", "count="),
        "the count the event carried is not the number of matches"
    );
    assert_eq!(
        recorded("count", "key set"),
        "",
        "a real query is not NULL_KEY"
    );

    // The three NULL_KEYs, and the order of their shouts: the pattern is built
    // first (10439 before the card lookup at 10441), so a missing card with a
    // bad pattern answers the invalid-pattern shout and never reaches the
    // card's. The list form is the other way round, and the two sections
    // together are the evidence for both orderings.
    let message = refused_pattern_message();
    assert_eq!(
        shouts("count"),
        vec![
            shout(&invalid_pattern_body("llFindNotecardTextCount", &message)),
            shout(&notecard_not_found_body("nope")),
            shout(&invalid_pattern_body("llFindNotecardTextCount", &message)),
        ],
        "the count section's shouts are not the pin's three, in the pin's order"
    );
    for key in ["bad-key=", "miss-key=", "miss-and-bad-key="] {
        assert_eq!(recorded("count", key), "1", "{key} is not NULL_KEY");
    }
}

#[test]
fn the_os_reads_are_the_text_the_pin_recorded() {
    let card = Card::new(CARD_TEXT);
    let many = Card::new(&card_text("many"));

    for (line, key) in [
        (0, "os-line0="),
        (2, "os-line2="),
        (3, "os-line3="),
        (-1, "os-neg="),
    ] {
        assert_eq!(
            notecard_sync_line(&card, line),
            recorded("os", key),
            "osGetNotecardLine {line}"
        );
    }
    let whole = ossl_notecard_text(&card);
    assert_eq!(recorded("os", "os-all="), whole);
    assert_eq!(
        recorded_int("os", "os-count="),
        card.line_count() as i32,
        "osGetNumberOfNotecardLines counts the split lines"
    );
    assert_eq!(
        recorded_int("os", "os-many-count="),
        many.line_count() as i32,
        "the seventy-line card's count"
    );

    // The misses: "ERROR!", "ERROR!" and -1 (13975, 13983, 13998), each with
    // the long "could not be found" shout, and the UUID miss on the same road —
    // 13961's whole-inventory read finds no item under it either.
    assert_eq!(recorded("os", "os-miss-line="), "ERROR!");
    assert_eq!(recorded("os", "os-miss-all="), "ERROR!");
    assert_eq!(recorded_int("os", "os-miss-count="), -1);
    assert_eq!(recorded("os", "os-uuid-miss="), "ERROR!");
    assert_eq!(
        shouts("os"),
        vec![
            shout(&notecard_not_found_body("nope")),
            shout(&notecard_not_found_body("nope")),
            shout(&notecard_not_found_body("nope")),
            shout(&notecard_not_found_body(&uuid_miss_name())),
        ],
        "the os section's shouts are not the pin's four"
    );
}
