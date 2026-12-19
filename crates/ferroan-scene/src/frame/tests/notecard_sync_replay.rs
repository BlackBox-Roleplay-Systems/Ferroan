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
//! integer `llFindNotecardTextSync` (5860-5879), the list form (10400-10428)
//! over `NotecardMatches` (10369-10381) and `NotecardPattern` (10383-10391),
//! `llFindNotecardTextCount` (10435-10457), and the three `os` reads
//! (13971-13997) over `OsslNotecardLines` (13958-13968).
//!
//! The frame's own machinery is covered here too, driven through its real
//! paths: a cold synchronous read deferring to the region's fetch queue with
//! its reply parked for the answer, the one-deferral collision guard that
//! answers a second arriving call instead of queueing behind the parked one,
//! the three `os` arms' VeryHigh gate in both stances, the count find's
//! inline key, and the recording's own `line` script compiled and run through
//! a real region start. The earlier round's test of the deferred answer hung
//! for the reason `docs/found/Q376.md` now records: it read the start's
//! outcome before answering the fetch the start's own script was parked on,
//! and neither could finish without the other.
//!
//! The pin's harness carries no `DeferServiceCall` (SchedulerHarness.cs sets
//! none), so `SyscallShim.Defer` ran every body inline (SyscallShim.cs
//! 1132-1141) and the recording holds the body's answer whatever the asset
//! cache held. Ferroan answers the same value from its own fetch worker.

use super::notecard_replay::{
    NC_TICK, NC_WAIT, Run, card_row, notecard_config, notecard_frame, script_item, script_row,
};
use super::notecard_sync_oracle_replay::{
    NOTECARD_SYNC_PREFIX, notecard_sync_lsl_sources, notecard_sync_sections,
};
use super::*;
use crate::notecard::{
    Card, NOTECARD_EOF, NOTECARD_NAK, NotecardFetch, NotecardInbox, NotecardJob, NotecardQ376Read,
    invalid_pattern_body, inventory_notecard_asset, notecard_find_line, notecard_match_cap,
    notecard_match_count, notecard_matches, notecard_not_found_body, notecard_not_found_short_body,
    notecard_pattern, notecard_sync_line, ossl_notecard_text,
};
use ferroan_scripting::scene_ids::{
    SCENE_FIND_NOTECARD_TEXT_COUNT, SCENE_FIND_NOTECARD_TEXT_SYNC,
    SCENE_FIND_NOTECARD_TEXT_SYNC_LIST, SCENE_GET_NOTECARD_LINE_SYNC, SCENE_OS_GET_NOTECARD,
    SCENE_OS_GET_NOTECARD_LINE, SCENE_OS_GET_NUMBER_OF_NOTECARD_LINES,
};
use ferroan_scripting::{DEBUG_CHANNEL, SceneAnswer, SceneArgs, SceneValue, SessionId};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::mpsc;

/// The three-line card every section reads, as the run's `card card` line
/// names it: `SyncCardText` in the set.
const CARD_TEXT: &str = "alpha\nbeta\ngamma\n";

/// The character count of the line the no-cut case reads (`SyncLongLine`).
const LONG_LINE_CHARS: usize = 1400;

/// The CR-ending card's text, as the set's `SyncCrlfCardText` holds it: every
/// stored line ends in a carriage return and the second ends in two, so the
/// stored lines are "alpha\r", "beta\r\r" and "gamma\r" where `Card.Line`
/// (`PhloxNotecardCache.cs` 94) answers "alpha", "beta" and "gamma".
const CRLF_CARD_TEXT: &str = "alpha\r\nbeta\r\r\ngamma\r\n";

/// The run's four cards, in the order the set adds them, and the item and asset
/// ids each is stored under in the row's key space.
const CARDS: [(&str, &str, u128, u128); 4] = [
    ("card", CARD_TEXT, 0x376_0301, 0x376_0001),
    ("long", "", 0x376_0302, 0x376_0002),
    ("many", "", 0x376_0303, 0x376_0003),
    ("crlf", CRLF_CARD_TEXT, 0x376_0304, 0x376_0005),
];

/// The 1400-character line the run's `long` card carries, the seventy-line
/// card the match ceiling is read off (`SyncLongCardText`, `SyncManyCardText`)
/// and the CR-ending card the two pattern walks read (`SyncCrlfCardText`).
fn card_text(name: &str) -> String {
    match name {
        "card" => CARD_TEXT.to_owned(),
        "long" => format!("head\nL{}W\ntail\n", "z".repeat(LONG_LINE_CHARS - 2)),
        "many" => (0..70).map(|i| format!("line{i}\n")).collect(),
        "crlf" => CRLF_CARD_TEXT.to_owned(),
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
    // A name in no inventory shouts the short "not found" (5849) and answers
    // the EOF; a UUID that names no item goes down the same road (5848), so it
    // shouts the same text with the UUID as its name. The empty name is the one
    // miss with no shout at all: 5847's IsNullOrEmpty answers before the
    // lookup. Three shouts for four misses, in that order.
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
    // name answers -1 before the lookup (5863) with no shout.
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
    // engine's own message (10383-10391).
    assert_eq!(recorded_int("find-list", "bad="), 0);
    let message = refused_pattern_message();

    // A missing card: the one-element NAK list, and the card resolved BEFORE
    // the pattern is built (10403-10409), so the last say is a missing card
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
    // first (10438 before the card lookup at 10440), so a missing card with a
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
fn the_crlf_section_is_the_trimmed_walk_the_pin_recorded() {
    // The card whose every stored line ends in a carriage return, and the two
    // pattern walks over it. `NotecardMatches` (10369-10381) matches
    // `card.Line(line)` (10374) — the stored line without its trailing `'\r'`s,
    // `PhloxNotecardCache.cs` 94 — and the count body counts through the same
    // helper (10449). Every say here is one a walk over the **stored** lines
    // answers differently: `a$` matches the three trimmed lines and no stored
    // one, `\r$` matches the stored lines' last carriage return and no trimmed
    // line, and `.+` measures a tail the trimmed text does not hold. The
    // section's two integer-find says are the control on the other side: that
    // reader keeps the stored line (5875), and a needle both texts hold answers
    // the same in either — which is why the section carries the patterns too.
    let card = Card::new(CRLF_CARD_TEXT);
    let cap = notecard_match_cap(0);

    for (pattern, key, len_key) in [
        ("a$", "dollar=", "dollar-len="),
        ("\\r$", "cr=", "cr-len="),
        (".+", "any=", "any-len="),
    ] {
        let strided = notecard_matches(&card, pattern, 0, cap).expect("the pattern parses");
        assert_eq!(
            items_csv(&strided),
            recorded("find-crlf", key),
            "the {pattern} walk over the CR-ending card is not the value the pin recorded"
        );
        assert_eq!(
            recorded_int("find-crlf", len_key) as usize,
            strided.len(),
            "the {pattern} walk's length is not its stride"
        );
    }

    // The count body over the same card, through the event the pin posted.
    assert_eq!(
        notecard_match_count(&card, "a$").expect("the pattern parses"),
        recorded("find-crlf", "count="),
        "the count the event carried is not the number of matches of the trimmed lines"
    );
    assert_eq!(
        recorded("find-crlf", "key set"),
        "",
        "a real query is not NULL_KEY"
    );

    // The integer find's two controls: the stored-line reader over the same
    // card, from line 0 and from line 1.
    for (from, key) in [(0, "int-a="), (1, "int-from1=")] {
        assert_eq!(
            notecard_find_line(&card, "a", from, true),
            recorded_int("find-crlf", key),
            "the integer find from {from} is not the line the pin recorded"
        );
    }

    // The card is there and every pattern parses, so the section shouts nothing.
    assert!(
        shouts("find-crlf").is_empty(),
        "the find-crlf section shouted {:?}",
        shouts("find-crlf")
    );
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

    // The misses: "ERROR!", "ERROR!" and -1 (13975, 13983, 13995), each with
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

// ── The frame's own machinery, driven through its real paths ────────────────

/// The frame-level tests' prim and script item: this row's key space at a
/// tail the recording stores no row under, so no test id can collide with a
/// recorded one.
const SYNC_FRAME_ROOT: u128 = 0x376_F010;
const SYNC_FRAME_ITEM: u128 = 0x376_F011;

/// The prim the frame-level tests drive: the script item the calls carry and
/// the run's three cards, the same rows the recorded sections read.
fn sync_frame_part() -> ObjectPart {
    let mut part = crate::xml::blank_part();
    part.uuid = Uuid::from_u128(SYNC_FRAME_ROOT);
    part.items.push(script_row(SYNC_FRAME_ITEM, "main"));
    for (name, _text, item, asset) in CARDS {
        part.items.push(card_row(item, asset, name));
    }
    part
}

/// One `llGetNotecardLineSync` call's arguments: the card's name and the
/// line.
fn line_args(name: &str, line: i32) -> SceneArgs {
    SceneArgs {
        ints: vec![line],
        texts: vec![name.as_bytes().to_vec()],
        ..SceneArgs::default()
    }
}

/// One `os` notecard read's arguments: the card's name, and the line for the
/// line read (`args=si`, 13971 at Pin10).
fn os_args(func: i32, name: &str, line: i32) -> SceneArgs {
    let mut args = SceneArgs {
        texts: vec![name.as_bytes().to_vec()],
        ..SceneArgs::default()
    };
    if func == SCENE_OS_GET_NOTECARD_LINE {
        args.ints = vec![line];
    }
    args
}

/// One scene call through the frame's real request path — the `ScriptScene`
/// arm, `scene_call` and the dispatch arm the binding names — and the
/// channel its answer rides. A deferred notecard read parks the answer for
/// its fetch, so the caller polls the inbox and answers the job before this
/// channel carries a value.
fn scene_call_send(
    frame: &TerrainFrame,
    func: i32,
    args: SceneArgs,
) -> mpsc::Receiver<SceneAnswer> {
    let (tx, rx) = mpsc::channel();
    frame
        .request(Request::ScriptScene {
            call: SceneCall {
                func,
                // The nil form the sibling replays hold for a handler that
                // never reads the call's session (Q510); the seven notecard
                // handlers read the item and the owner, not the session.
                session: SessionId::Item(Uuid::nil()),
                owner: SceneOwner::Part(Uuid::from_u128(SYNC_FRAME_ROOT)),
                item: Some(Uuid::from_u128(SYNC_FRAME_ITEM)),
                args,
            },
            reply: tx,
        })
        .expect("the frame is running");
    rx
}

/// The job the frame's inbox holds by the deadline. The job lands when the
/// frame processes the call that queued it, and a loaded host stretches the
/// wait like every other one here.
fn poll_job(inbox: &mut NotecardInbox) -> NotecardJob {
    let deadline = Instant::now() + NC_WAIT;
    loop {
        match inbox.try_recv() {
            Ok(job) => return job,
            Err(tokio::sync::mpsc::error::TryRecvError::Empty) => {
                assert!(
                    Instant::now() < deadline,
                    "the read queued no fetch for the inbox"
                );
                std::thread::sleep(NC_TICK);
            }
            Err(other) => panic!("the notecard inbox {other:?}"),
        }
    }
}

/// Answer a job with the card its asset holds in the run's three, the way
/// the region's worker answers it: the card the fetch came back with.
fn answer_with_run_card(frame: &TerrainFrame, job: NotecardJob) {
    for (name, text, _item, asset) in CARDS {
        if Uuid::from_u128(asset) == job.asset {
            let text = if text.is_empty() {
                card_text(name)
            } else {
                text.to_owned()
            };
            frame
                .notecard_fetched(job, NotecardFetch::Card(Arc::new(Card::new(&text))))
                .expect("the answer posts");
            return;
        }
    }
    panic!(
        "the frame fetched an asset the run stores no card under: {}",
        job.asset
    );
}

/// The value a parked call's fetch answers, or the panic that says which
/// call went unanswered.
fn value_text<E: std::fmt::Display>(answer: Result<SceneAnswer, E>, what: &str) -> Vec<u8> {
    match answer {
        Ok(SceneAnswer::Value(SceneValue::Text(text))) => text,
        Ok(other) => panic!("{what} answered {other:?}"),
        Err(error) => panic!("{what} was never answered: {error}"),
    }
}

/// A cold synchronous read is the pin's deferral reproduced from the frame's
/// end: the call queues its fetch and parks its reply, nothing answers it
/// until the fetch lands, the landing answers the parked call with the
/// card's own value, and the card the fetch brought back is left cached —
/// the pin's `AssetService` behaviour the cache write stands in for — so the
/// next read of the card is a hit answered now with no job behind it.
#[test]
fn a_synchronous_read_defers_its_fetch_and_the_card_it_brings_back_is_answered_and_cached() {
    let frame = notecard_frame(notecard_config(""), vec![sync_frame_part()]);
    let mut inbox = frame.notecard_inbox().expect("the inbox is there");

    let rx = scene_call_send(&frame, SCENE_GET_NOTECARD_LINE_SYNC, line_args("card", 0));
    let job = poll_job(&mut inbox);
    assert_eq!(job.asset, Uuid::from_u128(0x376_0001), "the job's asset");
    assert_eq!(
        job.asker,
        Uuid::from_u128(SYNC_FRAME_ITEM),
        "the job's asker"
    );
    assert_eq!(job.name, "card", "the job's name");
    assert_eq!(
        job.q376,
        Some(NotecardQ376Read::Line(0)),
        "the job's read is not the call's own"
    );
    assert!(
        rx.try_recv().is_err(),
        "the parked call was answered before its fetch"
    );

    answer_with_run_card(&frame, job);
    assert_eq!(
        value_text(rx.recv_timeout(NC_WAIT), "the parked call"),
        b"alpha".to_vec(),
        "the parked call's value is not the card's line 0"
    );

    // The same card's line 1: the cache holds the card the fetch cached, so
    // the read is answered from it and queues nothing.
    let rx = scene_call_send(&frame, SCENE_GET_NOTECARD_LINE_SYNC, line_args("card", 1));
    assert_eq!(
        value_text(rx.recv_timeout(NC_WAIT), "the cached read"),
        b"beta".to_vec(),
        "the cached read's value is not the card's line 1"
    );
    assert!(
        inbox.try_recv().is_err(),
        "the cached read queued a job behind the cache"
    );
}

/// One deferral at a time. A second read arriving while the first is parked
/// is answered with the fetch's own failure shape — the EOF value
/// `llGetNotecardLineSync`'s body answers when its fetch fails — and queues
/// no job, so the landing job can only answer the call it was queued for:
/// the parked sender is never taken over, never answered early, and the park
/// is free again when the fetch lands. Every assertion here fails on the
/// guard this replaced, which answered the parked call and then queued a
/// second job against the second call's sender.
#[test]
fn a_second_read_arriving_while_one_is_parked_is_answered_and_queues_no_job() {
    let frame = notecard_frame(notecard_config(""), vec![sync_frame_part()]);
    let mut inbox = frame.notecard_inbox().expect("the inbox is there");

    let rx1 = scene_call_send(&frame, SCENE_GET_NOTECARD_LINE_SYNC, line_args("card", 0));
    let job1 = poll_job(&mut inbox);

    let rx2 = scene_call_send(&frame, SCENE_GET_NOTECARD_LINE_SYNC, line_args("card", 1));
    assert_eq!(
        value_text(rx2.recv_timeout(NC_WAIT), "the newcomer"),
        NOTECARD_EOF.as_bytes().to_vec(),
        "the newcomer is not answered the fetch's failure shape"
    );
    assert!(
        inbox.try_recv().is_err(),
        "a second job queued behind the parked call"
    );
    assert!(
        rx1.try_recv().is_err(),
        "the parked call was answered early: the collision moved its sender"
    );

    // The first job still answers the first call, with the card's own value.
    answer_with_run_card(&frame, job1);
    assert_eq!(
        value_text(rx1.recv_timeout(NC_WAIT), "the parked call"),
        b"alpha".to_vec(),
        "the parked call's value is not the card's line 0"
    );

    // And the park is free again: a third read of another card defers.
    let rx3 = scene_call_send(&frame, SCENE_GET_NOTECARD_LINE_SYNC, line_args("long", 0));
    let job3 = poll_job(&mut inbox);
    assert!(
        rx3.try_recv().is_err(),
        "the third call was answered before its fetch"
    );
    answer_with_run_card(&frame, job3);
    assert_eq!(
        value_text(rx3.recv_timeout(NC_WAIT), "the third call"),
        b"head".to_vec(),
        "the third call's value is not the long card's line 0"
    );
}

/// A fetch that brings no card answers the call it was queued for with the
/// fetch's own failure shape — the EOF value `llGetNotecardLineSync`'s body
/// answers when its fetch fails (`AnswerNotecardRead` 420-428, 433-438 at
/// Pin10) — and takes the park with it, so the next read defers as if the
/// failure had never happened. This is the only shape a fetch can fail in:
/// `notecard_drive::run` answers every job the worker receives and
/// `fetch_card` yields `Card` or `Failed`, never nothing, so a stranded park
/// would need the worker task itself to die — a property of the worker and
/// not of this row, which `docs/found/Q376.md` records.
#[test]
fn a_failed_fetch_answers_the_parked_sync_read_and_frees_the_park() {
    let frame = notecard_frame(notecard_config(""), vec![sync_frame_part()]);
    let mut inbox = frame.notecard_inbox().expect("the inbox is there");

    let rx = scene_call_send(&frame, SCENE_GET_NOTECARD_LINE_SYNC, line_args("card", 0));
    let job = poll_job(&mut inbox);
    assert_eq!(
        job.q376,
        Some(NotecardQ376Read::Line(0)),
        "the job's read is not the call's own"
    );
    assert!(
        rx.try_recv().is_err(),
        "the parked call was answered before its fetch"
    );

    // The fetch comes back with no card: the failure posts, the parked call
    // is answered with the fetch's failure shape, and the park is taken with
    // it.
    frame
        .notecard_fetched(job, NotecardFetch::Failed)
        .expect("the failure posts");
    assert_eq!(
        value_text(rx.recv_timeout(NC_WAIT), "the parked call"),
        NOTECARD_EOF.as_bytes().to_vec(),
        "the parked call is not answered the fetch's failure shape"
    );

    // And the park is free: the next read of another card defers as usual.
    let rx2 = scene_call_send(&frame, SCENE_GET_NOTECARD_LINE_SYNC, line_args("long", 0));
    let job2 = poll_job(&mut inbox);
    assert!(
        rx2.try_recv().is_err(),
        "the second call was answered before its fetch"
    );
    answer_with_run_card(&frame, job2);
    assert_eq!(
        value_text(rx2.recv_timeout(NC_WAIT), "the second call"),
        b"head".to_vec(),
        "the second call's value is not the long card's line 0"
    );
}

/// The three `os` arms' VeryHigh gate, in both stances the recording's two
/// `os` sections hold. The shipped stance refuses all three at the gate with
/// the pin's thrown text — two spaces after "denied" as `OsslGate.cs`
/// 208-212 spells them, the shipped allowed level VeryLow against the
/// functions' VeryHigh — before any body runs and with no job queued; the
/// raised stance (`OSFunctionThreatLevel = VeryHigh`, the recording's `os`
/// section's own config) admits them, and the admitted read is the body's:
/// deferred to the fetch, answered by it with the value the recording holds.
#[test]
fn the_three_os_reads_run_the_veryhigh_gate_before_their_body() {
    let frame = notecard_frame(notecard_config(""), vec![sync_frame_part()]);
    let mut inbox = frame.notecard_inbox().expect("the inbox is there");
    for (func, name) in [
        (SCENE_OS_GET_NOTECARD_LINE, "osGetNotecardLine"),
        (SCENE_OS_GET_NOTECARD, "osGetNotecard"),
        (
            SCENE_OS_GET_NUMBER_OF_NOTECARD_LINES,
            "osGetNumberOfNotecardLines",
        ),
    ] {
        let rx = scene_call_send(&frame, func, os_args(func, "card", 0));
        let expected = format!(
            "OSSL Permission Error: {name} permission denied.  \
             Allowed threat level is VeryLow but function threat level is VeryHigh"
        );
        match rx.recv_timeout(NC_WAIT) {
            Ok(SceneAnswer::Failed(text)) => {
                assert_eq!(text, expected, "the gate's refusal of {name}")
            }
            Ok(other) => panic!("{name} answered {other:?}, not the gate's refusal"),
            Err(error) => panic!("{name} was never answered: {error}"),
        }
    }
    assert!(inbox.try_recv().is_err(), "a refused os read queued a job");

    let frame = notecard_frame(
        notecard_config("\n[OSSL]\nOSFunctionThreatLevel = VeryHigh\n"),
        vec![sync_frame_part()],
    );
    let mut inbox = frame.notecard_inbox().expect("the inbox is there");
    let rx = scene_call_send(
        &frame,
        SCENE_OS_GET_NOTECARD,
        os_args(SCENE_OS_GET_NOTECARD, "card", 0),
    );
    let job = poll_job(&mut inbox);
    assert_eq!(
        job.q376,
        Some(NotecardQ376Read::OsslAll),
        "the admitted read's payload is not the os read"
    );
    answer_with_run_card(&frame, job);
    assert_eq!(
        value_text(rx.recv_timeout(NC_WAIT), "the admitted os read"),
        recorded("os", "os-all=").as_bytes().to_vec(),
        "the admitted os read is not the value the pin recorded"
    );
}

/// The five arms the deferred-answer tests above do not name: the integer
/// find and the list find answer their deferred fetches with the line and
/// the stride, the count find answers its query key inline with the pin's
/// none-pause (10432) and its job takes the event branch, and the two
/// remaining `os` arms answer from the cache the earlier fetches filled —
/// the gate, the body and the value read all behind one call each.
#[test]
fn the_remaining_synchronous_arms_answer_through_the_frame() {
    let frame = notecard_frame(
        notecard_config("\n[OSSL]\nOSFunctionThreatLevel = VeryHigh\n"),
        vec![sync_frame_part()],
    );
    let mut inbox = frame.notecard_inbox().expect("the inbox is there");

    // The integer find: the first line at or after `from` holding `text`
    // under the case the call names — line 0 of the run's card.
    let rx = scene_call_send(
        &frame,
        SCENE_FIND_NOTECARD_TEXT_SYNC,
        SceneArgs {
            ints: vec![0, 1],
            texts: vec![b"card".to_vec(), b"a".to_vec()],
            ..SceneArgs::default()
        },
    );
    let job = poll_job(&mut inbox);
    assert_eq!(
        job.q376,
        Some(NotecardQ376Read::FindLine {
            text: "a".to_owned(),
            from: 0,
            case_sensitive: true,
        }),
        "the integer find's payload is not the call's own"
    );
    answer_with_run_card(&frame, job);
    match rx.recv_timeout(NC_WAIT) {
        Ok(SceneAnswer::Value(SceneValue::Int(line))) => {
            assert_eq!(line, 0, "the integer find's line is not the first match")
        }
        Ok(other) => panic!("the integer find answered {other:?}"),
        Err(error) => panic!("the integer find was never answered: {error}"),
    }

    // The list find: the strided matches of the pattern over the seventy-line
    // card, compared with the walk both sides share — the recording holds no
    // say for this walk's contents at this start, so the pin's own anchor for
    // it is its length: `cap=`, 192 integers, the sixty-four matches three
    // each, below. The stride's shape rides the recording twice more: the
    // crlf arm further down pins it against the `dollar=` say, and the
    // section's `skip=` say holds the start-68 contents in
    // `the_list_find_is_the_strided_matches_the_pin_recorded`.
    let rx = scene_call_send(
        &frame,
        SCENE_FIND_NOTECARD_TEXT_SYNC_LIST,
        SceneArgs {
            ints: vec![0, 0],
            texts: vec![b"many".to_vec(), b"[0-9]+".to_vec()],
            ..SceneArgs::default()
        },
    );
    let job = poll_job(&mut inbox);
    assert!(
        matches!(job.q376, Some(NotecardQ376Read::FindList { .. })),
        "the list find's payload is not the call's own"
    );
    answer_with_run_card(&frame, job);
    let want = notecard_matches(
        &Card::new(&card_text("many")),
        "[0-9]+",
        0,
        notecard_match_cap(0),
    )
    .expect("the pattern parses");
    match rx.recv_timeout(NC_WAIT) {
        Ok(SceneAnswer::Value(SceneValue::List(found))) => {
            let got: Vec<i32> = found
                .into_iter()
                .map(|element| match element {
                    ListValue::Int(number) => number,
                    other => panic!("the list's element is not an integer: {other:?}"),
                })
                .collect();
            assert_eq!(got, want, "the list find's stride");
            // The recording's own `cap=` say for this exact walk — 192
            // integers, the sixty-four matches three each — anchored beside
            // the comparison above: both sides of that comparison share the
            // walk, and only this one is pinned to the pin's bytes.
            assert_eq!(
                got.len() as i32,
                recorded_int("find-list", "cap="),
                "the list find's length is not the recording's cap="
            );
        }
        Ok(other) => panic!("the list find answered {other:?}"),
        Err(error) => panic!("the list find was never answered: {error}"),
    }

    // The same arm over the CR-ending card and a pattern the two texts answer
    // differently over: the binding's dispatch id, the frame's deferral, the
    // worker's card and the walk's subject together, compared with the say the
    // pin's engine made (10374 over `PhloxNotecardCache.cs` 94). A walk that
    // kept the stored line answers the empty list here and fails on the
    // recording's own `dollar=`.
    let rx = scene_call_send(
        &frame,
        SCENE_FIND_NOTECARD_TEXT_SYNC_LIST,
        SceneArgs {
            ints: vec![0, 0],
            texts: vec![b"crlf".to_vec(), b"a$".to_vec()],
            ..SceneArgs::default()
        },
    );
    let job = poll_job(&mut inbox);
    assert!(
        matches!(job.q376, Some(NotecardQ376Read::FindList { .. })),
        "the CR card's list find's payload is not the call's own"
    );
    answer_with_run_card(&frame, job);
    match rx.recv_timeout(NC_WAIT) {
        Ok(SceneAnswer::Value(SceneValue::List(found))) => {
            let got: Vec<i32> = found
                .into_iter()
                .map(|element| match element {
                    ListValue::Int(number) => number,
                    other => panic!("the list's element is not an integer: {other:?}"),
                })
                .collect();
            assert_eq!(
                items_csv(&got),
                recorded("find-crlf", "dollar="),
                "the frame's walk of the CR-ending card is not the value the pin recorded"
            );
        }
        Ok(other) => panic!("the CR card's list find answered {other:?}"),
        Err(error) => panic!("the CR card's list find was never answered: {error}"),
    }

    // The count find: the key inline, the pause the pin's 10432 refuses and
    // no shout on the cold read; the job then takes the event branch and
    // fans the count out to the asker's prim, where no session holds the
    // item in this drive, so the event lands where the pin's
    // `HasOrIsLoading` skips it and the frame's own line is all this reads.
    let rx = scene_call_send(
        &frame,
        SCENE_FIND_NOTECARD_TEXT_COUNT,
        SceneArgs {
            texts: vec![b"long".to_vec(), b"[ab]".to_vec()],
            ..SceneArgs::default()
        },
    );
    match rx.recv_timeout(NC_WAIT) {
        Ok(SceneAnswer::ValueDelayed {
            value: SceneValue::Key(key),
            sleep_ms,
            shout,
        }) => {
            assert_eq!(sleep_ms, 0, "the count's pause is the pin's none (10432)");
            assert!(shout.is_none(), "the cold count's inline answer shouts");
            let drawn = Uuid::parse_str(&String::from_utf8_lossy(&key)).expect("the count's key");
            assert_ne!(drawn, Uuid::nil(), "the count answered the nil key");
        }
        Ok(other) => panic!("the count answered {other:?}"),
        Err(error) => panic!("the count was never answered: {error}"),
    }
    let job = poll_job(&mut inbox);
    assert!(
        matches!(job.q376, Some(NotecardQ376Read::MatchCount { .. })),
        "the count's payload is not the call's own"
    );
    answer_with_run_card(&frame, job);

    // The two remaining `os` arms, admitted by the raised stance and answered
    // from the cache: the line read the recording's `os` section holds, and
    // the seventy-line card's count from its `os-many-count` say.
    let rx = scene_call_send(
        &frame,
        SCENE_OS_GET_NOTECARD_LINE,
        os_args(SCENE_OS_GET_NOTECARD_LINE, "card", 0),
    );
    assert_eq!(
        value_text(rx.recv_timeout(NC_WAIT), "the os line read"),
        recorded("os", "os-line0=").as_bytes().to_vec(),
        "the os line read is not the value the pin recorded"
    );
    assert!(
        inbox.try_recv().is_err(),
        "the cached os line read queued a job"
    );

    let rx = scene_call_send(
        &frame,
        SCENE_OS_GET_NUMBER_OF_NOTECARD_LINES,
        os_args(SCENE_OS_GET_NUMBER_OF_NOTECARD_LINES, "many", 0),
    );
    match rx.recv_timeout(NC_WAIT) {
        Ok(SceneAnswer::Value(SceneValue::Int(count))) => assert_eq!(
            count,
            recorded_int("os", "os-many-count="),
            "the os count is not the value the pin recorded"
        ),
        Ok(other) => panic!("the os count answered {other:?}"),
        Err(error) => panic!("the os count was never answered: {error}"),
    }
    assert!(
        inbox.try_recv().is_err(),
        "the cached os count read queued a job"
    );
}

/// The recording's own `line` script compiled and run through a real region
/// start: the engine's table lookup (`GetNotecardLineSync` under the `ll`
/// table, the name the `lsl=` key carries) is part of what this drives, and
/// a binding registered under the wrong name refuses the start here as it
/// once did in production. Every read the script makes is synchronous, so
/// the first drive parks on each fetch — the start's outcome only lands when
/// the drive completes, and the drive completes only after the fetches
/// answer it. The answers therefore come from a thread of their own: the
/// earlier round's test read the start's outcome first and deadlocked, the
/// deadlock `docs/found/Q376.md` records. What comes back is the whole
/// recorded section — every say in the order the engine made them — and the
/// session at rest behind it.
#[test]
fn the_recorded_line_script_compiles_and_runs_through_the_deferred_answer() {
    let frame = Arc::new(notecard_frame(notecard_config(""), vec![sync_frame_part()]));
    let (thread, notes, tx) = Run::open(&frame);
    let mut run = Run::at(Arc::clone(&thread), notes, SYNC_FRAME_ITEM);

    // The source is the one the hash test pins to the recording.
    let source = notecard_sync_lsl_sources()
        .into_iter()
        .find(|(tag, _)| *tag == "line")
        .expect("the recording's line script")
        .1;

    let stop = Arc::new(AtomicBool::new(false));
    let served = Arc::new(AtomicUsize::new(0));
    let mut inbox = frame.notecard_inbox().expect("the inbox is there");
    let responder = {
        let frame = Arc::clone(&frame);
        let stop = Arc::clone(&stop);
        let served = Arc::clone(&served);
        std::thread::spawn(move || {
            let deadline = Instant::now() + NC_WAIT;
            loop {
                if stop.load(Ordering::Acquire) {
                    break;
                }
                match inbox.try_recv() {
                    Ok(job) => {
                        answer_with_run_card(&frame, job);
                        served.fetch_add(1, Ordering::AcqRel);
                    }
                    Err(tokio::sync::mpsc::error::TryRecvError::Empty) => {
                        assert!(
                            Instant::now() < deadline,
                            "the recorded script's reads never queued their fetches"
                        );
                        std::thread::sleep(NC_TICK);
                    }
                    Err(other) => panic!("the notecard inbox {other:?}"),
                }
            }
        })
    };

    let outcome = run
        .start_hold(
            &frame,
            script_item(SYNC_FRAME_ITEM, Uuid::from_u128(SYNC_FRAME_ROOT)),
            source.as_bytes(),
            tx,
        )
        .blocking_wait()
        .expect("the start answers");
    stop.store(true, Ordering::Release);
    responder.join().expect("the responder ran");
    assert_eq!(
        served.load(Ordering::Acquire),
        3,
        "the recorded script's fetches are not the card, the long card and the many card"
    );

    let RegionScriptOutcome::Started {
        ran_state_entry, ..
    } = &outcome
    else {
        panic!("the recorded script did not start: {outcome:?}");
    };
    assert!(
        *ran_state_entry,
        "the start's state_entry did not complete: the deferred answer never woke the script"
    );

    // Every say of the recording's `line` section, in order, and nothing
    // else reaching the sink.
    run.wait_say_prefix("done");
    run.assert_quiet();
    let got: Vec<String> = run.says_on(0).iter().map(|s| (*s).to_owned()).collect();
    let want: Vec<String> = says("line")
        .into_iter()
        .filter(|(channel, _)| *channel == 0)
        .map(|(_, text)| text)
        .collect();
    assert_eq!(
        got, want,
        "the frame's says are not the pin's recorded ones"
    );
}

/// The line sync's inventory miss answers the pin's own two observables, and
/// the recording's `line-miss` section holds both: the shout `ShoutError`
/// raises at 5849 rides the answer with no pause, and the value is the EOF
/// marker. The empty name is the miss with no shout at all (5847's guard
/// answers before the lookup), and the UUID that names no item goes down the
/// name's road (5848), shouting the same text with the UUID as its name. The
/// handler carried a bare EOF as this miss answer — the value without the
/// shout — until the round's self-review caught it, and no test could: the
/// miss test above compares the recording's shouts with the helpers that
/// build them, and every frame test reads cards that exist. This one drives
/// the handler's real call path for all four misses and compares each shout
/// with the recording's own.
#[test]
fn the_line_sync_miss_answers_the_recording_s_shout_and_the_eof() {
    let frame = notecard_frame(notecard_config(""), vec![sync_frame_part()]);
    let mut inbox = frame.notecard_inbox().expect("the inbox is there");
    let recorded = shouts("line-miss");
    assert_eq!(recorded.len(), 3, "the recording's line-miss shouts");

    // The name miss: the recording's first shout and the EOF.
    let rx = scene_call_send(&frame, SCENE_GET_NOTECARD_LINE_SYNC, line_args("nope", 0));
    match rx.recv_timeout(NC_WAIT) {
        Ok(SceneAnswer::ValueDelayed {
            value: SceneValue::Text(value),
            sleep_ms: 0,
            shout: raised,
        }) => {
            assert_eq!(
                value,
                NOTECARD_EOF.as_bytes().to_vec(),
                "the name miss's value is not the EOF"
            );
            assert_eq!(
                raised.as_deref(),
                Some(recorded[0].as_str()),
                "the name miss's shout is not the pin's"
            );
        }
        Ok(other) => panic!("the name miss answered {other:?}, not the shout and the EOF"),
        Err(error) => panic!("the name miss was never answered: {error}"),
    }

    // The empty name: the EOF with no shout at all.
    let rx = scene_call_send(&frame, SCENE_GET_NOTECARD_LINE_SYNC, line_args("", 0));
    match rx.recv_timeout(NC_WAIT) {
        Ok(SceneAnswer::Value(SceneValue::Text(value))) => assert_eq!(
            value,
            NOTECARD_EOF.as_bytes().to_vec(),
            "the empty name's value is not the EOF"
        ),
        Ok(other) => panic!("the empty name answered {other:?}, not the silent EOF"),
        Err(error) => panic!("the empty name was never answered: {error}"),
    }

    // The UUID that names no item, and again: the same road (5848) and the
    // recording's other two shouts, in its order.
    for want in [1, 2] {
        let rx = scene_call_send(
            &frame,
            SCENE_GET_NOTECARD_LINE_SYNC,
            line_args(&uuid_miss_name(), 0),
        );
        match rx.recv_timeout(NC_WAIT) {
            Ok(SceneAnswer::ValueDelayed {
                value: SceneValue::Text(value),
                sleep_ms: 0,
                shout: raised,
            }) => {
                assert_eq!(
                    value,
                    NOTECARD_EOF.as_bytes().to_vec(),
                    "the uuid miss's value is not the EOF"
                );
                assert_eq!(
                    raised.as_deref(),
                    Some(recorded[want].as_str()),
                    "the uuid miss's shout is not the pin's"
                );
            }
            Ok(other) => panic!("the uuid miss answered {other:?}, not the shout and the EOF"),
            Err(error) => panic!("the uuid miss was never answered: {error}"),
        }
    }

    assert!(
        inbox.try_recv().is_err(),
        "a miss queued a fetch behind the miss"
    );
}

/// A pattern's timeout inside the two pattern reads answers the pin's own
/// timeout observables, and the recording never made them fire: the list
/// find's catch shouts `llFindNotecardTextSync: regex timed out` and answers
/// the empty list (10423-10426), and the count's closure shouts
/// `llFindNotecardTextCount: regex timed out` and answers "0" (10450-10453).
/// The card is the backtracking one the walk's own timeout test builds and
/// the deadline is the walk's real 250 ms, so the card spends it and the
/// error back is the engine's own.
///
/// The two expected shouts below are spelled out as literals and not built
/// with the production `pattern_timeout_body`: a helper on both sides of the
/// comparison moves with the text it checks, so the shout it builds proves
/// nothing even if `REGEX_TIMED_OUT` or the format string itself were wrong.
/// The transcription is the pin's own lines — the catches' sentences at
/// 10425 and 10452, `ScriptRegex.TimedOutMessage` at `ScriptRegex.cs` 23 and
/// `ShoutError`'s `Script error: ` prefix at 658-663 — and the constant part
/// is corroborated by the pin's engine's own recorded bytes: the `timeouts`
/// section of `fixtures/script-oracle/regex-calls.txt` holds
/// `Script error: regex timed out` for the engine's regex calls. These are
/// the two answers the notecard-sync recording holds nowhere, the one case
/// where this file's never-transcribe rule has nothing to read back.
#[test]
fn the_pattern_reads_answer_the_timeout_the_walk_s_deadline_raises() {
    let card = Card::new(&"a".repeat(40));
    let pattern = "(a+)+b".to_owned();

    let list = NotecardQ376Read::FindList {
        pattern: pattern.clone(),
        start: 0,
        count: 0,
    };
    let error = match list.answer(&card) {
        Ok(_) => panic!("the backtracking card answered instead of spending the deadline"),
        Err(error) => error,
    };
    assert!(
        matches!(error, ferroan_regex::MatchError::Timeout { .. }),
        "the error is not the walk's timeout"
    );
    match q376_pattern_error(&list, &error) {
        SceneAnswer::ValueDelayed {
            value: SceneValue::List(found),
            sleep_ms: 0,
            shout: raised,
        } => {
            assert!(found.is_empty(), "the timeout list is not the empty list");
            assert_eq!(
                raised.as_deref(),
                Some("Script error: llFindNotecardTextSync: regex timed out"),
                "the list find's timeout shout is not the pin's"
            );
        }
        other => panic!("the list find's timeout answered {other:?}"),
    }

    let (text, count_shout) = q376_count_event(&card, &pattern);
    assert_eq!(text, "0", "the count's timeout answer is not \"0\"");
    assert_eq!(
        count_shout.as_deref(),
        Some("Script error: llFindNotecardTextCount: regex timed out"),
        "the count's timeout shout is not the pin's"
    );
}

/// The count's timeout shout reaches the script before the event it answers:
/// the pin's closure shouts inside the answer it posts (10447-10455), and
/// Ferroan posts the shout and only then fans the "0" out, in
/// `notecard_q376_fetched`'s event branch. The run is the recorded line
/// script's shape — a started script — but it carries no responder thread:
/// the count call parks nothing, so its job is already in the inbox when the
/// start answers, and this thread takes it and answers it. A polling
/// responder would race the job, which lands between the call and the
/// outcome; the recorded line test's responder works only because the
/// synchronous reads park the drive until it answers them. The card is the
/// run's `long` card's 1398-character run walked under `(z+)+b`, the one
/// card-and-pattern pair here that spends the walk's 250 ms, and the walk
/// runs on this thread inside the answer. What the says' arrival order has
/// to show is the claim: the shout on DEBUG_CHANNEL before the event's say,
/// and the event's text the timeout's "0".
#[test]
fn the_count_s_timeout_shout_is_posted_before_the_event_it_answers() {
    let frame = Arc::new(notecard_frame(notecard_config(""), vec![sync_frame_part()]));
    let (thread, notes, tx) = Run::open(&frame);
    let mut run = Run::at(Arc::clone(&thread), notes, SYNC_FRAME_ITEM);

    let source = "key gQ;\ndefault\n{\n    state_entry()\n    {\n        gQ = llFindNotecardTextCount(\"long\", \"(z+)+b\", []);\n        if (gQ == NULL_KEY) llSay(0, \"key null\");\n        else llSay(0, \"key set\");\n        llSay(0, \"done\");\n    }\n    dataserver(key q, string data)\n    {\n        if (q == gQ) llSay(0, \"got=\" + data);\n    }\n}\n";

    let outcome = run
        .start_hold(
            &frame,
            script_item(SYNC_FRAME_ITEM, Uuid::from_u128(SYNC_FRAME_ROOT)),
            source.as_bytes(),
            tx,
        )
        .blocking_wait()
        .expect("the start answers");

    let RegionScriptOutcome::Started {
        ran_state_entry, ..
    } = &outcome
    else {
        panic!("the count script did not start: {outcome:?}");
    };
    assert!(
        *ran_state_entry,
        "the start's state_entry did not complete: {outcome:?}"
    );

    // The call drew its key inside `state_entry` with no pause, so its job
    // is in the inbox already, carrying the count's own payload.
    let mut inbox = frame.notecard_inbox().expect("the inbox is there");
    let job = poll_job(&mut inbox);
    assert_eq!(
        job.q376,
        Some(NotecardQ376Read::MatchCount {
            pattern: "(z+)+b".to_owned(),
        }),
        "the job's read is not the call's own"
    );
    assert_eq!(job.name, "long", "the job's name is not the call's own");

    // Answered with the run's long card, whose 1398-character run is what
    // spends the walk's deadline — on this thread, inside the answer.
    answer_with_run_card(&frame, job);

    // The shout posts before the fan-out, so the event's say ends the wait,
    // and the arrival order of the says is the ordering the claim is.
    run.wait_say_prefix("got=");
    run.assert_quiet();
    let all = run.says_all();
    // The same transcription as the timeout test's two literals (10452,
    // `ScriptRegex.cs` 23, `ShoutError` 658-663): the production helper on
    // both sides would move with the text and witness nothing.
    let want_shout = "Script error: llFindNotecardTextCount: regex timed out".to_owned();
    let shout_at = all
        .iter()
        .position(|(channel, text)| *channel == DEBUG_CHANNEL && text == &want_shout);
    let got_at = all
        .iter()
        .position(|(channel, text)| *channel == 0 && text.starts_with("got="));
    let shout_at = shout_at.expect("the timeout shout never reached the script");
    let got_at = got_at.expect("the event's say never reached the script");
    assert!(
        shout_at < got_at,
        "the shout was posted after the event it answers: {all:?}"
    );
    assert_eq!(
        all[got_at].1, "got=0",
        "the event's text is not the timeout's \"0\""
    );
}

/// The card's second visit answers in the pin's order too, and this run
/// pins how that order is made. The pin's cached branch posts the event
/// with the closure's text as the post's argument
/// (`PostDataserverEvent(queryID, answer(cached))`, 412), so the closure
/// runs — and a timing-out count's `ShoutError` queues — before the event
/// does, on both of `AnswerNotecardRead`'s branches, the fetch branch's
/// post (431) included. Ferroan's cached branch makes the same
/// interleaving by a different mechanism: the fan-out queues the event as
/// a command the script thread delivers only after its handler returns,
/// while the shout rides the in-flight call's answer, and the shim speaks
/// it during the unwind — `scene_answer_pause` in `executor.cpp`, spoken
/// first, "the pin's order is the shout's, then the sleep's, then the
/// return". The script therefore hears the shout before the event and
/// before the handler's next say. This run is the test above's with the
/// script's own dataserver handler making the second count call: the first
/// call is the cold one whose job this thread answers, and the fetch's
/// answer leaves the run's card cached — as the pin's does — so the
/// handler's call is the cache hit, its `(z+)+b` walk spending the same
/// 250 ms on the same 1398-character run, on the frame. The handler's
/// phase guard keeps the second event from making a third call, so the run
/// ends with one cold pair and one cached pair. The says' arrival order is
/// the claim: each timeout shout precedes the event it answers, and the
/// cached one's say also precedes the handler's own say after the call —
/// the position a shape that queued the shout from the frame ahead of the
/// fan-out would lose. The finding that asked for this run read the queued
/// order as the delivery order; `docs/found/Q376.md` records the
/// adjudication and the measurement that refuted it.
#[test]
fn the_cached_count_s_timeout_shout_is_posted_before_the_event_it_answers() {
    let frame = Arc::new(notecard_frame(notecard_config(""), vec![sync_frame_part()]));
    let (thread, notes, tx) = Run::open(&frame);
    let mut run = Run::at(Arc::clone(&thread), notes, SYNC_FRAME_ITEM);

    let source = "key gQ;\ninteger phase;\ndefault\n{\n    state_entry()\n    {\n        gQ = llFindNotecardTextCount(\"long\", \"(z+)+b\", []);\n        if (gQ == NULL_KEY) llSay(0, \"key null\");\n        else llSay(0, \"key set\");\n    }\n    dataserver(key q, string data)\n    {\n        if (q != gQ) return;\n        if (phase == 0)\n        {\n            phase = 1;\n            llSay(0, \"got1=\" + data);\n            gQ = llFindNotecardTextCount(\"long\", \"(z+)+b\", []);\n            llSay(0, \"second\");\n        }\n        else\n        {\n            llSay(0, \"got2=\" + data);\n        }\n    }\n}\n";

    let outcome = run
        .start_hold(
            &frame,
            script_item(SYNC_FRAME_ITEM, Uuid::from_u128(SYNC_FRAME_ROOT)),
            source.as_bytes(),
            tx,
        )
        .blocking_wait()
        .expect("the start answers");

    let RegionScriptOutcome::Started {
        ran_state_entry, ..
    } = &outcome
    else {
        panic!("the count script did not start: {outcome:?}");
    };
    assert!(
        *ran_state_entry,
        "the start's state_entry did not complete: {outcome:?}"
    );

    // The first call drew its key inside `state_entry` with no pause, so its
    // job is in the inbox already, carrying the count's own payload.
    let mut inbox = frame.notecard_inbox().expect("the inbox is there");
    let job = poll_job(&mut inbox);
    assert_eq!(
        job.q376,
        Some(NotecardQ376Read::MatchCount {
            pattern: "(z+)+b".to_owned(),
        }),
        "the job's read is not the call's own"
    );
    assert_eq!(job.name, "long", "the job's name is not the call's own");

    // Answered with the run's long card: the cold walk times out on this
    // thread, and the card the fetch brought back is left cached, so the
    // handler's second call is the hit whose walk runs on the frame.
    answer_with_run_card(&frame, job);

    // The cached count's shout rides the call's answer and the shim speaks
    // it during the unwind, so the second event's say ends the wait and
    // the says' order is the claim's.
    run.wait_say_prefix("got2=");
    run.assert_quiet();
    let all = run.says_all();
    // The same transcription as the cold run's and the timeout test's two
    // literals (10452, `ScriptRegex.cs` 23, `ShoutError` 658-663): the
    // production helper on both sides would move with the text and witness
    // nothing.
    let want_shout = "Script error: llFindNotecardTextCount: regex timed out".to_owned();
    let shouts: Vec<usize> = all
        .iter()
        .enumerate()
        .filter(|(_, (channel, text))| *channel == DEBUG_CHANNEL && text == &want_shout)
        .map(|(i, _)| i)
        .collect();
    assert_eq!(
        shouts.len(),
        2,
        "the run's two timeout shouts are not both there: {all:?}"
    );
    let got1_at = all
        .iter()
        .position(|(channel, text)| *channel == 0 && text.starts_with("got1="))
        .expect("the cold event's say never reached the script");
    let got2_at = all
        .iter()
        .position(|(channel, text)| *channel == 0 && text.starts_with("got2="))
        .expect("the cached event's say never reached the script");
    assert!(
        shouts[0] < got1_at,
        "the cold shout was posted after the event it answers: {all:?}"
    );
    assert!(
        shouts[1] < got2_at,
        "the cached count's shout was posted after the event it answers: {all:?}"
    );
    // The pin's interleaving down to the say's position: the cached
    // branch's shout is spoken during the call's unwind, so it precedes
    // the handler's own say after the call. A shape that queued the shout
    // from the frame ahead of the fan-out records it after "second"
    // instead, and reddens here — the measurement `docs/found/Q376.md`
    // records against the finding that proposed that shape.
    let second_at = all
        .iter()
        .position(|(channel, text)| *channel == 0 && text == "second")
        .expect("the handler's say after the cached call never reached the script");
    assert!(
        shouts[1] < second_at,
        "the cached count's shout was spoken after the handler's say: {all:?}"
    );
    assert!(
        second_at < got2_at,
        "the handler's say did not precede the cached event's: {all:?}"
    );
    assert_eq!(
        all[got1_at].1, "got1=0",
        "the cold event's text is not the timeout's \"0\""
    );
    assert_eq!(
        all[got2_at].1, "got2=0",
        "the cached event's text is not the timeout's \"0\""
    );
}

/// Every one of the seven bindings is reachable from a single started
/// script, and each call's miss answers the pin's own miss shape at the LSL
/// surface. The frame tests above drive `Scene::call`'s dispatch ids with
/// `scene_call_send`, which bypasses the Lua shim, the generated
/// registration and the `lua_gettop` arity trampoline — the exact path a
/// wrong `lsl=` name on a `tables=ll` marker breaks, the defect three of
/// this row's markers carried until the recorded line replay caught it
/// (`docs/found/Q376.md`), and only `llGetNotecardLineSync` and
/// `llFindNotecardTextCount` started scripts of their own before this. One
/// script covers all seven because a binding the engine cannot find refuses
/// the start whole, and one whose arity the trampoline rejects kills the
/// script mid-`state_entry`: either way the say list stops at the call that
/// broke, and the full list below is the witness. Every name here misses, so
/// nothing parks, no responder is needed and the inbox stays empty; the
/// raised gate stance admits the three `os` reads where the shipped one
/// would kill the script at the master switch. The says are the recording's
/// own miss values, read back out of `fixtures/script-oracle/notecard-sync.txt`
/// at run time as this file's header requires and not written here: the EOF
/// the `line-miss` section's miss answers, the -1 the `find-int` section's,
/// the NAK list the `find-list` section's (10406), the nil key the `count`
/// section's `miss-key=1` boolean stands for, and the two `ERROR!` strings
/// (13975, 13984) and the -1 count (13995) the `os` section's misses answer,
/// in the script's order. The list form's say renders its list the way the
/// recording's own `nak` say renders it, so the comparison is over the pin's
/// NAK text and not over a length the recording never held.
#[test]
fn every_one_of_the_seven_bindings_is_reachable_from_a_started_script() {
    let frame = Arc::new(notecard_frame(
        notecard_config("\n[OSSL]\nOSFunctionThreatLevel = VeryHigh\n"),
        vec![sync_frame_part()],
    ));
    let (thread, notes, tx) = Run::open(&frame);
    let mut run = Run::at(Arc::clone(&thread), notes, SYNC_FRAME_ITEM);

    // The witness's own source: one call of each of the seven, every name
    // missing. The list form's answer is rendered by the same `items` helper
    // the recording's `find-list` script uses, so what it says is a value the
    // recording holds (its `nak` say) and not a length only the implementation
    // under test would produce.
    let source = r#"string items(list v)
{
    integer n = llGetListLength(v);
    string s = "";
    integer i;
    for (i = 0; i < n; i++)
    {
        if (i > 0) s = s + ", ";
        s = s + llList2String(v, i);
    }
    return s;
}

key gQ;
default
{
    state_entry()
    {
        llSay(0, "miss-line=" + llGetNotecardLineSync("nope", 0));
        llSay(0, "miss-int=" + (string)llFindNotecardTextSync("nope", "a", 0, 0));
        llSay(0, "miss-list=" + items(llFindNotecardTextSync("nope", "[ab]", 0, 0, [])));
        gQ = llFindNotecardTextCount("nope", "a", []);
        if (gQ == NULL_KEY) llSay(0, "miss-key=null");
        else llSay(0, "miss-key=set");
        llSay(0, "miss-os-line=" + osGetNotecardLine("nope", 0));
        llSay(0, "miss-os-all=" + osGetNotecard("nope"));
        llSay(0, "miss-os-count=" + (string)osGetNumberOfNotecardLines("nope"));
        llSay(0, "done");
    }
}
"#;

    let outcome = run
        .start_hold(
            &frame,
            script_item(SYNC_FRAME_ITEM, Uuid::from_u128(SYNC_FRAME_ROOT)),
            source.as_bytes(),
            tx,
        )
        .blocking_wait()
        .expect("the start answers");

    let RegionScriptOutcome::Started {
        ran_state_entry, ..
    } = &outcome
    else {
        panic!("the seven-binding script did not start: {outcome:?}");
    };
    assert!(
        *ran_state_entry,
        "the start's state_entry did not complete: {outcome:?}"
    );

    run.wait_say_prefix("done");
    run.assert_quiet();

    let said = run.says_on(0);
    // Every expected say is this script's own label over a value the recording
    // holds, read out of the fixture at run time: the EOF, the -1, the NAK
    // list's text, the nil key the count section's boolean stands for, and the
    // three the `os` misses answer. `done` is the script's own sentinel and
    // the one say no value is read for.
    let wants = [
        format!("miss-line={}", recorded("line-miss", "miss=")),
        format!("miss-int={}", recorded_int("find-int", "miss=")),
        format!("miss-list={}", recorded("find-list", "nak=")),
        format!(
            "miss-key={}",
            if recorded("count", "miss-key=") == "1" {
                "null"
            } else {
                "set"
            }
        ),
        format!("miss-os-line={}", recorded("os", "os-miss-line=")),
        format!("miss-os-all={}", recorded("os", "os-miss-all=")),
        format!("miss-os-count={}", recorded_int("os", "os-miss-count=")),
        "done".to_owned(),
    ];
    let want_refs: Vec<&str> = wants.iter().map(String::as_str).collect();
    assert_eq!(
        said, want_refs,
        "the says are not the recording's miss values in order"
    );

    let mut inbox = frame.notecard_inbox().expect("the inbox is there");
    assert!(
        inbox.try_recv().is_err(),
        "a miss queued a job: nothing here resolves a card"
    );
}
