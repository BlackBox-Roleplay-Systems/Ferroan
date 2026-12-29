// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

//! Q366's (P4.F3.3) listen recording against the pin:
//! `fixtures/script-oracle/listen-handles.txt`, written by `tools/script-oracle`
//! from a real Phlox engine on the Tranquillity pin, replayed here on the
//! Ferroan frame — the four listen calls through the region-start path and the
//! frame's own scene-call channel (D39: the frame owns the scene state, and
//! the region's listen manager is scene state), and the manager's own
//! registrations, controls, removals and deliveries beside them.
//!
//! The recording holds what the row names and nothing of P4.19c's: two
//! identical `llListen` calls and the one handle they share, the lowest free
//! handle after a remove, handle 0 never issued, the 65th call's -1 with the
//! script running on past it, the control off and on around a chat the listen
//! does not hear, the removal and the silence after it, `osListenRegex` over
//! bit 1, bit 2, both and neither, an empty name with bit 1, a bad pattern's
//! shout and -1 with the script running, a bad key's -1 with no shout, and one
//! run under `Allow_osListenRegex = false` that stops the script with the
//! disabled-in-configuration text instead of reaching the pattern check.
//!
//! The two halves are two mechanisms because the recording's lines are two
//! kinds of fact. The `reg`, `shout` and `gate` lines are what the four calls
//! answered, and only the real path produces them: the gate run is the
//! recording's own script through the frame's region start, and the other
//! three calls go over the frame's own request channel in the shape the
//! generated arm hands the bridge, so a binding, an arm, a handler or a bridge
//! that answers differently fails. The `held`, `state`, `listen` and
//! `held-count` lines are what the manager holds and delivers, and a handle, a
//! cap count and a stored filter are not what any chat carries: Q836 (P4.F3.3a)
//! put the match on the frame's thread and replays the other recording through
//! that route in `listen_delivery_replay.rs` — `listens`, whose own script
//! speaks one of its `chat` rows and whose ten others cross the frame's say
//! door, and whose five `listen` rows are then read off what the listener said
//! back, that file carrying no `heard` row
//! — so these replay through [`ListenManager`] itself, the manager the frame's
//! handlers own, with the registrations the calls made.
//!
//! Every expected value is the recording's, not the C# lines the plan cites.
//! Every line of the file is parsed strictly against the sixteen families below
//! and the families are counted, so a line the parse does not know fails
//! instead of passing unseen, and a case the file dropped fails its count.

use super::*;
use ferroan_scripting::{
    CHAT_REGION, Chat, DEBUG_CHANNEL, ListenEvent, ListenLimits, ListenManager, ListenSink,
    RegionNote, SceneArgs,
};
use std::sync::mpsc;

const LISTEN_HANDLES_PIN: &str = "7dbaf74dd6d4c520d31875b7e37a31fade29323a";
const LISTEN_HANDLES_ENGINE: &str = "InWorldz.Phlox";
const LISTEN_HANDLES_WAIT: Duration = Duration::from_secs(90);
const LISTEN_HANDLES_SETTLE: Duration = Duration::from_millis(500);

/// The recording's three prims and the speaker its deliveries name (Q366). The
/// file spells each id `00000000-0000-0000-0000-00000036600N`, so the low half
/// is `0x36600N`: the row's number and the set's index run together with no
/// separator between them, which is not where an underscore wants to fall.
const HANDLES_PART: u128 = 0x366001;
const CAP_PART: u128 = 0x366002;
const REGEX_PART: u128 = 0x366003;
const SPEAKER: u128 = 0x366005;

/// A part no frame holds, reached by sending a call whose owner the stored
/// scene does not know — the pin's null host. It is drawn from the same block
/// and appears in no line of the file.
const NO_PART: u128 = 0x366006;

/// The part the state change's release run drives (Q366's review FIX). Drawn
/// from the same block and in no line of the recording: the recording's script
/// has no `state` statement and no reset, so the release is not a case the
/// file witnesses.
const STATE_PART: u128 = 0x366007;

/// The recording's own handle script with its five `llSleep(1.0)` calls removed.
/// The sleeps are the tool's: they let it deliver between the registration, the
/// control and the removal, and a Ferroan run delivers nothing, so they carry
/// nothing here and a drain that had to outlast five one-second sleeps on a
/// loaded host would be a flake rather than a check.
///
/// What this returns is [`HANDLES_LSL`]'s own text with those five lines taken
/// out of it, and not a second copy of the script written beside the fixture:
/// the count removed is asserted, so a fixture that gained or lost a sleep
/// reddens this module rather than quietly changing what the run executes, and
/// every number and every line the run's case expects is then read out of the
/// two fixture files and not typed into the test.
fn handles_run_lsl() -> String {
    let mut kept: Vec<&str> = Vec::new();
    let mut removed = 0;
    for line in HANDLES_LSL.lines() {
        if line.trim_start().starts_with("llSleep(") {
            removed += 1;
        } else {
            kept.push(line);
        }
    }
    assert_eq!(
        removed, 5,
        "the fixture's `llSleep` count is not the five the script's own header names"
    );
    let mut text = kept.join("\n");
    text.push('\n');
    text
}

/// The asset the recording's gate script was rez'd under. The pin's kill shout
/// names it, so the file carries it and the run checks the shout whole against
/// it; the frame's own gate run rez's under [`ASSET`] instead, which is the one
/// field the two disagree on.
const GATE_ASSET: &str = "00000000-0000-0000-0000-000000366004";

/// The prim, item, owner and asset the frame's own runs use. The recording's
/// gate script ran on the harness prim under a random item id, and none of the
/// four appears in the file, so these are this test's alone — drawn from the
/// same block, and [`GATE_PART`] sharing [`GATE_ASSET`]'s number by that
/// block's reckoning and not by any relation between the two.
const GATE_PART: u128 = 0x366004;
const ITEM: u128 = 0x366010;
const OWNER: u128 = 0x366020;
const ASSET: u128 = 0x366030;

const RECORDING: &str = include_str!("../../../../../fixtures/script-oracle/listen-handles.txt");
const DIGEST: &str = include_str!("../../../../../fixtures/script-oracle/listen-handles.sha256");
const HANDLES_LSL: &str = include_str!("../../../../../fixtures/script-oracle/listen-handles.lsl");
const CAP_LSL: &str = include_str!("../../../../../fixtures/script-oracle/listen-cap.lsl");
const REGEX_LSL: &str = include_str!("../../../../../fixtures/script-oracle/listen-regex.lsl");
const GATE_LSL: &str = include_str!("../../../../../fixtures/script-oracle/listen-gate.lsl");

/// The region the recording ran under: the shipped caps and chat ranges
/// (`RegionServerDefaults.ini` 996-1007, 2180-2184) and the shipped
/// `Allow_osListenRegex` line (`config-include/osslDefaultEnable.ini` 118).
/// The line matters twice over: it is what permits a Low-threat function at
/// the default ceiling, because a line that parses true leaves the function's
/// control at `ALL` and the threat test never runs (`OsslGate.cs` 173-176,
/// 213-216), and turning it off is the recording's gate run.
const LISTEN_HANDLES_INI: &str = "[Startup]\n\
                                 physics = Jolt\n\
                                 \n\
                                 [LL-Functions]\n\
                                 max_listens_per_region = 1000\n\
                                 max_listens_per_script = 64\n\
                                 \n\
                                 [Chat]\n\
                                 whisper_distance = 10\n\
                                 say_distance = 20\n\
                                 shout_distance = 100\n\
                                 \n\
                                 [OSSL]\n\
                                 Allow_osListenRegex = true\n";

/// The same region with the shipped line turned off
/// (`docs/plans/PHASE4-FUNCTIONS-COMMS.md` 74).
const LISTEN_DENIED_INI: &str = "[Startup]\n\
                                 physics = Jolt\n\
                                 \n\
                                 [LL-Functions]\n\
                                 max_listens_per_region = 1000\n\
                                 max_listens_per_script = 64\n\
                                 \n\
                                 [Chat]\n\
                                 whisper_distance = 10\n\
                                 say_distance = 20\n\
                                 shout_distance = 100\n\
                                 \n\
                                 [OSSL]\n\
                                 Allow_osListenRegex = false\n";

/// The families the recording is written in. A line outside them fails the
/// parse, so a fact the file dropped or changed cannot pass unseen.
const LISTEN_HANDLES_FAMILIES: [&str; 16] = [
    "pin ",
    "engine ",
    "script ",
    "capscript ",
    "regexscript ",
    "gatescript ",
    "caps ",
    "ranges ",
    "prim ",
    "reg ",
    "held ",
    "held-count ",
    "state ",
    "listen ",
    "shout ",
    "gate ",
];

/// The four registrations the handle script leaves the manager holding, as the
/// file's `held` lines name them: the label, the handle and the channel. The
/// two reads the tool takes mid-run are why `first` and `freed` are the same
/// handle on two channels, and `removed` is the handle the removal then drops.
const HANDLES_HELD: [(&str, i32, i32); 4] = [
    ("first", 1, 51),
    ("other", 2, 52),
    ("freed", 1, 53),
    ("removed", 3, 54),
];

/// The five `osListenRegex` registrations, as the file's `held` lines name
/// them: the label, the handle, the channel, the name filter, the message
/// filter and the bitfield. The last row is the empty name with bit 1, which
/// the pin stores as the wildcard after the pattern check
/// (`PhloxListenManager.cs` 288-289).
const REGEX_HELD: [(&str, i32, i32, &str, &str, i32); 5] = [
    ("name", 1, 71, "Reg.*", "", 1),
    ("msg", 2, 72, "", "match.*", 2),
    ("both", 3, 73, "Reg.*", "match.*", 3),
    ("neither", 4, 74, "Exact", "text", 0),
    ("empty", 5, 75, "", "", 1),
];

/// The `name-regex` and `msg-regex` marks the file's five regex `held` lines
/// carry, in the same order as [`REGEX_HELD`] and under the same labels. They
/// are the file's own bytes — the pin's storage rule read out of
/// `PhloxListenManager` (`PhloxListenManager.cs` 288-289) — and not a
/// predicate recomputed here from the bitfield the manager is handed, which
/// would make the assertion a copy of the rule it checks. The empty name with
/// bit 1 carries `no` and the exact pair carries `no` at bitfield 0. What the
/// rule stores is read by the nine deliveries below and not here: dropping the
/// rule's bit test makes `Exact` a search that matches inside `Exacta`, and
/// the delivery on 74 from Exacta then posts where the file says it does not.
const REGEX_MARKS: [(&str, &str, &str); 5] = [
    ("name", "yes", "no"),
    ("msg", "no", "yes"),
    ("both", "yes", "yes"),
    ("neither", "no", "no"),
    ("empty", "no", "no"),
];

/// The nine deliveries the tool made inside the regex script's park: the
/// channel, the speaker, the message, and whether the manager must post one.
/// Each refusal answers a wrong implementation rather than only the right one
/// — "Other" is heard by a name filter that ignored bit 1 only if the pattern
/// were the empty wildcard, "nope" on 73 by a listener that ran bit 2 alone,
/// and "Exacta" by one that built a regex where bit 0 says exact.
const REGEX_DELIVERIES: [(i32, &str, &str, bool); 9] = [
    (71, "Regexp", "matches", true),
    (71, "Other", "matches", false),
    (72, "Anyone", "matched", true),
    (72, "Anyone", "nope", false),
    (73, "Regexp", "nope", false),
    (73, "Regexp", "matched", true),
    (74, "Exacta", "text", false),
    (74, "Exact", "text", true),
    (75, "Anyone", "", true),
];

// ── The recording ───────────────────────────────────────────────────────────

/// Every line of the recording, in order, against its own digest.
fn listen_handles_lines() -> Vec<String> {
    assert_eq!(
        listen_handles_sha256(RECORDING.as_bytes()),
        DIGEST.trim(),
        "listen-handles.sha256 does not cover listen-handles.txt"
    );
    let mut lines = Vec::new();
    for line in RECORDING.lines() {
        assert!(
            LISTEN_HANDLES_FAMILIES
                .iter()
                .any(|family| line.starts_with(family)),
            "an unknown line in listen-handles.txt: {line}"
        );
        lines.push(line.to_owned());
    }
    lines
}

/// The lines of one family, each with its prefix stripped.
fn listen_handles_after<'a>(lines: &'a [String], family: &str) -> Vec<&'a str> {
    lines
        .iter()
        .filter_map(|line| line.strip_prefix(family))
        .collect()
}

/// The `reg` lines as (label, answer) pairs, in the file's order.
fn listen_handles_regs(lines: &[String]) -> Vec<(String, String)> {
    listen_handles_after(lines, "reg ")
        .into_iter()
        .map(|line| {
            let (label, answer) = line
                .split_once(' ')
                .unwrap_or_else(|| panic!("a reg line has no answer: reg {line}"));
            (label.to_owned(), answer.to_owned())
        })
        .collect()
}

/// One answer the file recorded for a label, as a number.
fn listen_handles_want(lines: &[String], label: &str) -> i32 {
    listen_handles_regs(lines)
        .iter()
        .find(|(held, _)| held == label)
        .unwrap_or_else(|| panic!("the file holds no reg {label} line"))
        .1
        .parse()
        .unwrap_or_else(|error| panic!("the reg {label} answer is not a number: {error}"))
}

/// One `held` line's fields, each read by its own label so an empty filter's
/// `-` is one token and no field is read by position alone.
fn listen_handles_held(lines: &[String]) -> Vec<Vec<String>> {
    listen_handles_after(lines, "held ")
        .into_iter()
        .map(|line| line.split(' ').map(str::to_owned).collect())
        .collect()
}

/// One `held` line's field, read by its own label. The first word is the line's
/// own label, and the regex set's `name` and `msg` rows share that word with two
/// of the fields, so the search starts past it; no value collides with a field
/// label, a value being a number, hex, a key, `-` or `yes`/`no`.
fn listen_handles_field(words: &[String], label: &str) -> String {
    let at = words
        .iter()
        .enumerate()
        .skip(1)
        .find(|(_, word)| *word == label)
        .map(|(at, _)| at)
        .unwrap_or_else(|| panic!("a held line has no {label} field: {}", words.join(" ")));
    words
        .get(at + 1)
        .cloned()
        .unwrap_or_else(|| panic!("the {label} field of a held line is empty"))
}

/// The `listen` lines, with the hex decoded.
fn listen_handles_listens(lines: &[String]) -> Vec<(i32, String, Uuid, String)> {
    listen_handles_after(lines, "listen ")
        .into_iter()
        .map(|line| {
            let words: Vec<&str> = line.split(' ').collect();
            assert_eq!(
                words.len(),
                4,
                "a listen line does not carry four fields: {line}"
            );
            (
                words[0].parse().expect("a listen channel"),
                listen_handles_text(words[1]),
                words[2].parse().expect("a listen speaker key"),
                listen_handles_text(words[3]),
            )
        })
        .collect()
}

/// One text field: lowercase hex, or `-` for the empty text.
fn listen_handles_text(field: &str) -> String {
    if field == "-" {
        return String::new();
    }
    String::from_utf8(listen_handles_hex(field))
        .unwrap_or_else(|error| panic!("a text field is not UTF-8: {error}"))
}

fn listen_handles_hex(text: &str) -> Vec<u8> {
    assert!(text.len().is_multiple_of(2), "hex with a half byte: {text}");
    (0..text.len() / 2)
        .map(|at| u8::from_str_radix(&text[2 * at..2 * at + 2], 16).expect("a hex byte"))
        .collect()
}

fn listen_handles_sha256(bytes: &[u8]) -> String {
    use sha2::{Digest, Sha256};
    Sha256::digest(bytes)
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect()
}

// ── The frame ───────────────────────────────────────────────────────────────

/// A frame holding one stored part with one running LSL item, on the region's
/// config.
fn listen_handles_frame(ini: &str, part: u128) -> TerrainFrame {
    let mut stored = crate::xml::blank_part();
    stored.uuid = Uuid::from_u128(part);
    stored.owner_id = Uuid::from_u128(OWNER);
    let mut item = crate::xml::blank_item(1);
    item.item_id = Uuid::from_u128(ITEM);
    item.inv_type = INV_TYPE_LSL;
    item.running = true;
    stored.items.push(item);
    let group = ObjectGroup {
        from_item_id: Uuid::nil(),
        rez_parameter: None,
        parts: vec![stored],
    };
    TerrainFrame::with_object_settings(
        None,
        None,
        Arc::new(vec![group]),
        None,
        crate::PhysicsScaleLimits::default(),
        true,
        true,
        String::new(),
        ferroan_config::Config::parse(ini).expect("the recording's ini parses"),
    )
    .expect("the frame starts")
}

/// One script through the frame's region start — the production path's, as the
/// ossl-info replay's start runs it — and the notes the sink carried.
fn listen_handles_start(frame: &TerrainFrame, part: u128, source: &str) -> Vec<RegionNote> {
    let item = RegionScriptItem {
        item_id: Uuid::from_u128(ITEM),
        part_id: Uuid::from_u128(part),
        asset_id: Uuid::from_u128(ASSET),
    };
    let (tx, rx) = mpsc::channel();
    let sink: ferroan_scripting::RegionSink = Box::new(move |note| {
        let _ = tx.send(note);
    });
    frame
        .start_region_script(item, source.as_bytes(), true, sink, shipped_layout())
        .expect("the start opens")
        .blocking_wait()
        .expect("the start answers");
    let mut notes = Vec::new();
    let mut wait = LISTEN_HANDLES_WAIT;
    while let Ok(note) = rx.recv_timeout(wait) {
        notes.push(note);
        wait = LISTEN_HANDLES_SETTLE;
    }
    notes
}

/// Every said line the run carried, in order.
fn listen_handles_says(notes: &[RegionNote]) -> Vec<ferroan_scripting::HostSay> {
    notes
        .iter()
        .flat_map(|note| match note {
            RegionNote::Says(says) => says.clone(),
            _ => Vec::new(),
        })
        .collect()
}

/// One scene call on the frame's own request channel, as the bridge's shape.
fn listen_handles_scene_call(frame: &TerrainFrame, call: SceneCall) -> SceneAnswer {
    let (tx, rx) = mpsc::channel();
    frame
        .request(Request::ScriptScene { call, reply: tx })
        .expect("the frame is running");
    rx.recv_timeout(LISTEN_HANDLES_WAIT)
        .expect("the frame answered")
}

/// One scene call in the shape the generated arm hands the bridge: the
/// marker's text and integer slots, the part's owner and the script's item.
fn listen_handles_call(func: i32, part: u128, texts: Vec<Vec<u8>>, ints: Vec<i32>) -> SceneCall {
    SceneCall {
        func,
        owner: SceneOwner::Part(Uuid::from_u128(part)),
        session: ferroan_scripting::SessionId::Item(Uuid::from_u128(ITEM)),
        item: Some(Uuid::from_u128(ITEM)),
        args: SceneArgs {
            texts,
            ints,
            ..SceneArgs::default()
        },
    }
}

/// One region chat through the frame's own manager, answered with the item of
/// every event it posted. The frame's request channel carries no read of the
/// manager, so this is how a run's registrations are read back: the delivery
/// chain checks the item's own registration, and a post names the script that
/// holds it, so a count of zero is a registration that is gone and not one that
/// went somewhere else.
fn listen_handles_heard(frame: &TerrainFrame, channel: i32) -> Vec<Uuid> {
    let (tx, rx) = mpsc::channel();
    frame
        .request(Request::ListenDeliver {
            channel,
            message: "heard".to_owned(),
            reply: tx,
        })
        .expect("the frame is running");
    rx.recv_timeout(LISTEN_HANDLES_WAIT)
        .expect("the frame answered the delivery")
}

/// The all-zeros key text the engine renders for `NULL_KEY`.
const NIL_KEY: &str = "00000000-0000-0000-0000-000000000000";

// ── The recording against the row ───────────────────────────────────────────

/// The file ties to the pin, the engine and the four scripts, and carries the
/// caps, the ranges and the prims the row names.
#[test]
fn the_listen_handles_recording_matches_the_p4_f3_3_row() {
    let lines = listen_handles_lines();
    assert_eq!(listen_handles_after(&lines, "pin "), [LISTEN_HANDLES_PIN]);
    assert_eq!(
        listen_handles_after(&lines, "engine "),
        [LISTEN_HANDLES_ENGINE]
    );
    // The four scripts behind the four `*script` lines are the four the
    // recording hashes, so a section cannot be compared against a script the
    // run never made.
    for (family, script) in [
        ("script ", HANDLES_LSL),
        ("capscript ", CAP_LSL),
        ("regexscript ", REGEX_LSL),
        ("gatescript ", GATE_LSL),
    ] {
        let recorded = listen_handles_after(&lines, family);
        assert_eq!(
            recorded.len(),
            1,
            "the file holds {} {family}lines",
            recorded.len()
        );
        assert_eq!(
            recorded[0],
            listen_handles_sha256(script.as_bytes()),
            "the {family}line is not the hash of this script"
        );
    }

    // The caps and the ranges are the ones the config gives, read the way the
    // pin reads them: a limit that hard-coded them fails here.
    let limits = ListenLimits::from_config(
        &ferroan_config::Config::parse(LISTEN_HANDLES_INI).expect("the ini parses"),
    );
    let caps = listen_handles_after(&lines, "caps ");
    assert_eq!(caps.len(), 1);
    assert_eq!(
        caps[0].split(' ').collect::<Vec<_>>(),
        ["per-script", "64", "per-region", "1000", "rate", "20"]
    );
    assert_eq!(limits.max_listens_per_script, 64);
    assert_eq!(limits.max_listens_per_region, 1000);
    assert_eq!(limits.max_listen_events_per_second, 20);
    let ranges = listen_handles_after(&lines, "ranges ");
    assert_eq!(ranges.len(), 1);
    assert_eq!(
        ranges[0].split(' ').collect::<Vec<_>>(),
        ["whisper", "10", "say", "20", "shout", "100"]
    );
    assert_eq!(limits.whisper_distance, 10);
    assert_eq!(limits.say_distance, 20);
    assert_eq!(limits.shout_distance, 100);

    // The four prims and the speaker the deliveries name.
    let prims = listen_handles_after(&lines, "prim ");
    assert_eq!(prims.len(), 4);
    for (index, (role, name, part)) in [
        ("handles", "Handles", HANDLES_PART),
        ("cap", "Cap", CAP_PART),
        ("regex", "Regex", REGEX_PART),
    ]
    .into_iter()
    .enumerate()
    {
        assert!(
            prims[index].starts_with(&format!("{role} {name} {}", Uuid::from_u128(part))),
            "the {role} prim is not {name}: {}",
            prims[index]
        );
    }
    assert!(prims[3].starts_with(&format!("speaker Speaker {}", Uuid::from_u128(SPEAKER))));

    // The families the row's cases live in, counted: a case the file dropped
    // fails here rather than passing as an absent line.
    assert_eq!(listen_handles_after(&lines, "reg ").len(), 15);
    assert_eq!(listen_handles_after(&lines, "held ").len(), 9);
    assert_eq!(listen_handles_after(&lines, "held-count "), ["cap 64"]);
    assert_eq!(listen_handles_after(&lines, "state ").len(), 7);
    assert_eq!(listen_handles_after(&lines, "listen ").len(), 6);
    assert_eq!(listen_handles_after(&lines, "shout ").len(), 2);
    assert_eq!(listen_handles_after(&lines, "gate ").len(), 8);

    // Every `reg` label the file holds is one a replay below compares, so a
    // case neither mechanism reads cannot sit in the file unseen.
    let compared = [
        "first", "same", "other", "freed", "next", "held", "refused", "name", "msg", "both",
        "neither", "empty", "badname", "badmsg", "badkey",
    ];
    let regs = listen_handles_regs(&lines);
    let recorded: Vec<&str> = regs.iter().map(|(label, _)| label.as_str()).collect();
    assert_eq!(recorded, compared);
}

// ── The four calls through the frame ────────────────────────────────────────

/// `llListen`, `llListenControl` and `llListenRemove` over the frame's own
/// scene-call channel: the handles the region's manager answers, the control
/// and the removal, the no-op shapes, and the calls a binding's marker cannot
/// produce.
#[test]
fn the_listen_calls_answer_through_the_frame() {
    let lines = listen_handles_lines();
    let frame = listen_handles_frame(LISTEN_HANDLES_INI, HANDLES_PART);
    let listen = |channel: i32| {
        listen_handles_scene_call(
            &frame,
            listen_handles_call(
                SCENE_LISTEN,
                HANDLES_PART,
                vec![Vec::new(), NIL_KEY.as_bytes().to_vec(), Vec::new()],
                vec![channel],
            ),
        )
    };
    let handle = |answer: SceneAnswer| -> i32 {
        match answer {
            SceneAnswer::Value(SceneValue::Int(value)) => value,
            other => panic!("llListen answered {other:?}, not a handle"),
        }
    };

    // The first registration takes handle 1, so handle 0 is never issued; the
    // identical call answers the handle the first took, and the next channel
    // takes the next free one. These are the file's own five answers.
    assert_eq!(handle(listen(51)), listen_handles_want(&lines, "first"));
    assert_eq!(handle(listen(51)), listen_handles_want(&lines, "same"));
    assert_eq!(handle(listen(52)), listen_handles_want(&lines, "other"));
    assert_eq!(
        listen_handles_scene_call(
            &frame,
            listen_handles_call(SCENE_LISTEN_REMOVE, HANDLES_PART, Vec::new(), vec![1]),
        ),
        SceneAnswer::Value(SceneValue::Void)
    );
    assert_eq!(handle(listen(53)), listen_handles_want(&lines, "freed"));
    assert_eq!(handle(listen(54)), listen_handles_want(&lines, "next"));

    // The control answers nothing, at either switch, and a handle the script
    // does not hold is a no-op as the pin's is.
    for active in [0, 1] {
        assert_eq!(
            listen_handles_scene_call(
                &frame,
                listen_handles_call(
                    SCENE_LISTEN_CONTROL,
                    HANDLES_PART,
                    Vec::new(),
                    vec![1, active]
                ),
            ),
            SceneAnswer::Value(SceneValue::Void)
        );
    }
    assert_eq!(
        listen_handles_scene_call(
            &frame,
            listen_handles_call(SCENE_LISTEN_REMOVE, HANDLES_PART, Vec::new(), vec![99]),
        ),
        SceneAnswer::Value(SceneValue::Void)
    );
    // A negative switch is off, as `active != 0` reads it: the file's
    // `control-off disabled` is the switch at 0.
    assert_eq!(
        listen_handles_scene_call(
            &frame,
            listen_handles_call(SCENE_LISTEN_CONTROL, HANDLES_PART, Vec::new(), vec![-7, 0]),
        ),
        SceneAnswer::Value(SceneValue::Void)
    );

    // The shapes the generated arm's count check cannot produce: a call
    // without its arguments, and one without the item its script is stored
    // in. The part is a different case and a different answer, and
    // `a_missing_part_is_a_kept_minus_one_where_ll_listen_stops` reads it.
    assert!(matches!(
        listen_handles_scene_call(
            &frame,
            listen_handles_call(SCENE_LISTEN, HANDLES_PART, Vec::new(), vec![])
        ),
        SceneAnswer::Failed(_)
    ));
    assert!(matches!(
        listen_handles_scene_call(
            &frame,
            SceneCall {
                item: None,
                ..listen_handles_call(
                    SCENE_LISTEN,
                    HANDLES_PART,
                    vec![Vec::new(), NIL_KEY.as_bytes().to_vec(), Vec::new()],
                    vec![55]
                )
            }
        ),
        SceneAnswer::Failed(_)
    ));
    // A registration under the cap is never refused, so the loop below takes
    // every handle it asks for.
    for channel in 60..70 {
        assert!(handle(listen(channel)) > 0, "channel {channel} was refused");
    }
}

/// The pin's `llListen` key rule at `LSLSystemAPI.cs` 5327-5328: `UUID
/// filterKey = UUID.Zero; UUID.TryParse(id, out filterKey);` — a key text the
/// parse refuses leaves the zero key, and the zero key is the wildcard
/// (`listens.rs` 951-952's `entry.key.is_nil()`), so the registration hears
/// every speaker. The engine renders `NULL_KEY` as the all-zeros text, which
/// parses into that zero key, and both the empty text an LSL script can pass
/// and a text no parse accepts answer `None` from `uuid_try_parse`, which this
/// handler turns into the same zero key with `unwrap_or_default`. A handle
/// cannot tell the wildcard from a registration that parsed to something
/// else, so each registration is read back through a delivery: the frame's
/// `Request::ListenDeliver` speaker is a part-less nil key, which the
/// wildcard admits and a parsed non-nil key filters — the fourth registration
/// is that control, and it is what tells "a refusal takes the zero key" from
/// "the key text is never read".
#[test]
fn an_unparseable_and_an_empty_key_text_register_the_zero_key_wildcard() {
    let frame = listen_handles_frame(LISTEN_HANDLES_INI, HANDLES_PART);
    let listen_key = |channel: i32, key: &[u8]| -> i32 {
        let answer = listen_handles_scene_call(
            &frame,
            listen_handles_call(
                SCENE_LISTEN,
                HANDLES_PART,
                vec![Vec::new(), key.to_vec(), Vec::new()],
                vec![channel],
            ),
        );
        match answer {
            SceneAnswer::Value(SceneValue::Int(value)) => value,
            other => panic!("llListen answered {other:?}, not a handle"),
        }
    };
    let registered = |channel: i32, key: &[u8]| {
        let value = listen_key(channel, key);
        assert!(value > 0, "channel {channel} key was refused: {value}");
    };
    // The all-zeros text is the parse succeeding into the zero key, and the
    // control the other three are compared against.
    registered(81, NIL_KEY.as_bytes());
    // A text no parse accepts, and the empty text: both leave the pin's zero
    // key and both hear the delivery.
    registered(82, b"not-a-key");
    registered(83, b"");
    // The parsed non-nil key registers like the wildcards and posts to no
    // delivery, because the delivery's speaker is not that key.
    registered(84, b"11111111-1111-1111-1111-111111111111");

    assert_eq!(
        listen_handles_heard(&frame, 81),
        vec![Uuid::from_u128(ITEM)],
        "the all-zeros key stopped being the wildcard"
    );
    assert_eq!(
        listen_handles_heard(&frame, 82),
        vec![Uuid::from_u128(ITEM)],
        "an unparseable key text did not take the pin's zero key"
    );
    assert_eq!(
        listen_handles_heard(&frame, 83),
        vec![Uuid::from_u128(ITEM)],
        "an empty key text did not take the pin's zero key"
    );
    assert!(
        listen_handles_heard(&frame, 84).is_empty(),
        "a parsed non-nil key posted to a delivery whose speaker is not it"
    );
}

/// A script cap the file sets small, so the frame's own construction is the code
/// under test rather than a manager the case builds by hand.
const LISTEN_CAP_INI: &str = "[Startup]\n\
                                 physics = Jolt\n\
                                 \n\
                                 [LL-Functions]\n\
                                 max_listens_per_region = 1000\n\
                                 max_listens_per_script = 3\n\
                                 \n\
                                 [Chat]\n\
                                 whisper_distance = 10\n\
                                 say_distance = 20\n\
                                 shout_distance = 100\n\
                                 \n\
                                 [OSSL]\n\
                                 Allow_osListenRegex = true\n";

/// The frame's `ListenLimits::from_config` wiring, pressed through the frame.
///
/// The case above registers ten listens on the shipped ini, whose 64 is one
/// below the code default 65, and `the_cap_replay_through_ferroan_listens`
/// presses the cap on a manager the test builds from the same ini itself. So
/// neither reads the frame's construction at
/// `frame.rs`, where the region's manager is built from the region's config:
/// replace that with `ListenLimits::default()` and every case here stays green
/// while the call past a file's own cap is accepted. This one runs on an ini
/// whose `max_listens_per_script` is 3, registers three distinct channels
/// through `SCENE_LISTEN`, and reads the fourth's -1. The cap the file sets is
/// the cap the frame refuses at, which is the row's claim and nothing else's:
/// the code default is 65, the shipped ini 64, and only this file's 3 tells the
/// two apart through the frame.
#[test]
fn the_frame_refuses_at_the_cap_the_file_sets() {
    let frame = listen_handles_frame(LISTEN_CAP_INI, HANDLES_PART);
    let listen = |channel: i32| {
        listen_handles_scene_call(
            &frame,
            listen_handles_call(
                SCENE_LISTEN,
                HANDLES_PART,
                vec![Vec::new(), NIL_KEY.as_bytes().to_vec(), Vec::new()],
                vec![channel],
            ),
        )
    };
    let handle = |answer: SceneAnswer| -> i32 {
        match answer {
            SceneAnswer::Value(SceneValue::Int(value)) => value,
            other => panic!("llListen answered {other:?}, not a handle"),
        }
    };

    // Three distinct channels are three distinct registrations, so the count
    // the cap reads is the number of calls and not of channels held twice. The
    // manager hands back the lowest free handle, so these are 1, 2 and 3.
    assert_eq!(handle(listen(21)), 1, "the first registration was refused");
    assert_eq!(handle(listen(22)), 2, "the second registration was refused");
    assert_eq!(handle(listen(23)), 3, "the third registration was refused");

    // The fourth is past the file's 3. A manager built without reading the file
    // holds the code default 65 and answers a handle here, which is the only
    // place that divergence shows.
    assert_eq!(
        handle(listen(24)),
        -1,
        "the call past the file's cap of 3 was accepted"
    );
}

/// `llListenControl`'s effect on the registration the frame holds, read through
/// a delivery.
///
/// The run's three marks prove the call reached the handler, and the script says
/// them whatever the control did, so the one line between them had no case
/// behind it: making `Scene::scene_listen_control` a no-op was measured to leave
/// every case in this module green, at the eleven it then held. This closes it.
/// It delivers a region chat through the frame's own manager between the
/// controls, which is what the flag decides, and the answer is the item of every
/// event the delivery posted, so a post to another script cannot pass for this
/// one's. Both wrong shapes are measured to die here and nowhere else: the
/// no-op, and `active > 0` in place of the pin's `active != 0`
/// (`LSLSystemAPI.cs` 5355), each run the module at 12 passed and 1 failed.
#[test]
fn the_control_stops_a_delivery_through_the_frame() {
    let frame = listen_handles_frame(LISTEN_HANDLES_INI, HANDLES_PART);
    let listen = listen_handles_scene_call(
        &frame,
        listen_handles_call(
            SCENE_LISTEN,
            HANDLES_PART,
            vec![Vec::new(), NIL_KEY.as_bytes().to_vec(), Vec::new()],
            vec![81],
        ),
    );
    // A delivery through the frame's own manager, made as the manager's own
    // cases make it: the region-chat kind, so no distance and no speaker prim.
    // The answer names the script every post went to, so the count and the
    // owner of the registration are both read and a post to another script
    // cannot pass for this one's.
    let heard = |frame: &TerrainFrame| -> usize {
        let (tx, rx) = mpsc::channel();
        frame
            .request(Request::ListenDeliver {
                channel: 81,
                message: "heard".to_owned(),
                reply: tx,
            })
            .expect("the frame is running");
        let posted = rx
            .recv_timeout(LISTEN_HANDLES_WAIT)
            .expect("the frame answered the delivery");
        assert!(
            posted.iter().all(|item| *item == Uuid::from_u128(ITEM)),
            "a delivery posted to a script holding no registration: {posted:?}"
        );
        posted.len()
    };
    let control = |active: i32| {
        listen_handles_scene_call(
            &frame,
            listen_handles_call(
                SCENE_LISTEN_CONTROL,
                HANDLES_PART,
                Vec::new(),
                vec![1, active],
            ),
        )
    };

    assert_eq!(
        listen,
        SceneAnswer::Value(SceneValue::Int(1)),
        "the registration did not take handle 1"
    );
    assert_eq!(heard(&frame), 1, "a fresh registration heard nothing");

    // The switch at 0 is off, as `active != 0` reads it, and the file's
    // `control-off disabled` line is that switch.
    assert_eq!(control(0), SceneAnswer::Value(SceneValue::Void));
    assert_eq!(heard(&frame), 0, "a listen turned off still heard");

    // Every value but zero switches on, which is the pin's own reading:
    // `llListenControl`'s whole body is `SetActive(m_itemID, number, active != 0)`
    // (`LSLSystemAPI.cs` 5355), so a negative switch enables. A handler that
    // tested `active > 0` would answer the same three `Void`s and leave this
    // delivery hearing nothing, which is the second wrong shape the count reads.
    assert_eq!(control(-7), SceneAnswer::Value(SceneValue::Void));
    assert_eq!(
        heard(&frame),
        1,
        "a negative switch did not turn the listen on"
    );
    assert_eq!(control(0), SceneAnswer::Value(SceneValue::Void));
    assert_eq!(heard(&frame), 0, "the switch at 0 turned it off again");
    assert_eq!(control(1), SceneAnswer::Value(SceneValue::Void));
    assert_eq!(heard(&frame), 1, "a listen turned back on heard nothing");

    // The removal drops the registration, so the delivery finds nothing to post
    // to, and a control on the handle the script no longer holds is the pin's
    // no-op and does not bring it back.
    assert_eq!(
        listen_handles_scene_call(
            &frame,
            listen_handles_call(SCENE_LISTEN_REMOVE, HANDLES_PART, Vec::new(), vec![1]),
        ),
        SceneAnswer::Value(SceneValue::Void)
    );
    assert_eq!(heard(&frame), 0, "a removed listen still heard");
    assert_eq!(control(1), SceneAnswer::Value(SceneValue::Void));
    assert_eq!(
        heard(&frame),
        0,
        "a control on a removed handle brought it back"
    );
}

/// A pattern past `regex.pattern-chars`: Ferroan's own stop, not the pin's
/// catch.
///
/// The pin's `ScriptRegex.Create` caps no pattern, so a pattern this long is one
/// the pin would have compiled and the refusal is the row's own divergence,
/// recorded in `docs/found/Q366.md` under the bound's own name, along with the
/// fact that no fixture line carries it. `Scene::scene_listen_pattern` separates
/// the two - a `MatchError::Limit` stops the script with the bound's own text and
/// no shout, and every other engine error takes the pin's catch - and the first
/// half had no case behind it: folding the limit into `Invalid` would have
/// answered the invalid-regex shout and -1 with the script running, and every
/// case in this module stayed green, because every pattern the recording carries
/// is a few characters.
///
/// The length is a literal and not `PATTERN_CHAR_LIMIT + 1`: a bound test derived
/// from the constant it checks cannot move with it. The figure both
/// `docs/LIMITS.md`'s `regex.pattern-chars` row and that bullet carry is 65,536
/// UTF-16 code units, and a pattern at the cap still parses.
#[test]
fn a_pattern_past_the_bound_stops_the_call_with_the_limit_id() {
    let frame = listen_handles_frame(LISTEN_HANDLES_INI, REGEX_PART);
    let name = ferroan_scripting::OS_LISTEN_REGEX_NAME;
    let message = ferroan_scripting::OS_LISTEN_REGEX_MESSAGE;
    // 65,537 ASCII characters are 65,537 UTF-16 code units, one past the bound,
    // which `parse` counts and refuses before it reads a character.
    let over = "a".repeat(65_537);
    let regex = |name_pattern: &str, key: &str, msg_pattern: &str, bits: i32| {
        listen_handles_scene_call(
            &frame,
            listen_handles_call(
                SCENE_OS_LISTEN_REGEX,
                REGEX_PART,
                vec![
                    name_pattern.as_bytes().to_vec(),
                    key.as_bytes().to_vec(),
                    msg_pattern.as_bytes().to_vec(),
                ],
                vec![91, bits],
            ),
        )
    };
    // The bound's own text and no shout. `Failed` carries no shout by
    // construction, which is the difference from the two `Invalid` shouts
    // `oslistenregex_answers_through_the_frame` reads beside their -1.
    let stopped = |call: SceneAnswer| -> String {
        match call {
            SceneAnswer::Failed(text) => text.into_owned(),
            SceneAnswer::ValueDelayed {
                shout: Some(shout), ..
            } => panic!("a bound answered the shout {shout}, not the stop"),
            other => panic!("osListenRegex answered {other:?}, not the stop"),
        }
    };

    assert_eq!(
        stopped(regex(&over, NIL_KEY, "", name)),
        "the call was refused: regex.pattern-chars",
        "an over-cap name pattern did not stop with the bound's id"
    );
    assert_eq!(
        stopped(regex("", NIL_KEY, &over, message)),
        "the call was refused: regex.pattern-chars",
        "an over-cap message pattern did not stop with the bound's id"
    );
    // Both bits at once: the body checks the name first, so the stop is the same
    // bound and the message's pattern never runs.
    assert_eq!(
        stopped(regex(&over, NIL_KEY, &over, 3)),
        "the call was refused: regex.pattern-chars"
    );
    // The check runs only for the bit that names the filter, so an invalid
    // pattern under a bitfield that names neither registers. The three refusals
    // above registered nothing, so this is the frame's first handle.
    assert_eq!(
        regex("(unclosed", NIL_KEY, "(unclosed", 0),
        SceneAnswer::Value(SceneValue::Int(1)),
        "a pattern the bitfield does not name was checked anyway"
    );
    // The same over-cap pattern under that bitfield is refused by the manager's
    // own filter bound and not by the check, which never ran:
    // `script.listen-filter-bytes` is 1,024 UTF-8 bytes, far below
    // `regex.pattern-chars`'s 65,536 units, so the two refusals are told apart by
    // their answer and not by their text - -1 from the manager, `Failed` from the
    // check. A handler that ran the pattern check for every filter would answer
    // the stop here and not the -1.
    assert_eq!(
        regex(&over, NIL_KEY, &over, 0),
        SceneAnswer::Value(SceneValue::Int(-1)),
        "an over-cap pattern under a bitfield that names neither was stopped by the check"
    );
}

/// `osListenRegex` over the frame's own scene-call channel: the four
/// bitfields and the empty name, the two pattern shouts beside their -1, the
/// bad key's -1 with no shout, and the gate's two stances.
#[test]
fn oslistenregex_answers_through_the_frame() {
    let lines = listen_handles_lines();
    let frame = listen_handles_frame(LISTEN_HANDLES_INI, REGEX_PART);
    let regex = |channel: i32, name: &str, key: &str, msg: &str, bits: i32| {
        listen_handles_scene_call(
            &frame,
            listen_handles_call(
                SCENE_OS_LISTEN_REGEX,
                REGEX_PART,
                vec![
                    name.as_bytes().to_vec(),
                    key.as_bytes().to_vec(),
                    msg.as_bytes().to_vec(),
                ],
                vec![channel, bits],
            ),
        )
    };
    let handle = |call: SceneAnswer| -> i32 {
        match call {
            SceneAnswer::Value(SceneValue::Int(value)) => value,
            other => panic!("osListenRegex answered {other:?}, not a handle"),
        }
    };
    let name = ferroan_scripting::OS_LISTEN_REGEX_NAME;
    let message = ferroan_scripting::OS_LISTEN_REGEX_MESSAGE;

    // The four bitfields and the empty name, each taking the next handle —
    // the file's own five answers.
    assert_eq!(
        handle(regex(71, "Reg.*", NIL_KEY, "", name)),
        listen_handles_want(&lines, "name")
    );
    assert_eq!(
        handle(regex(72, "", NIL_KEY, "match.*", message)),
        listen_handles_want(&lines, "msg")
    );
    assert_eq!(
        handle(regex(73, "Reg.*", NIL_KEY, "match.*", 3)),
        listen_handles_want(&lines, "both")
    );
    assert_eq!(
        handle(regex(74, "Exact", NIL_KEY, "text", 0)),
        listen_handles_want(&lines, "neither")
    );
    assert_eq!(
        handle(regex(75, "", NIL_KEY, "", name)),
        listen_handles_want(&lines, "empty")
    );

    // The two bad patterns: the shout beside the -1, in the body's order. A
    // handler that refused without the shout, that put the message's sentence
    // first, or that carried an engine message beside it fails here.
    let shouted = |call: SceneAnswer| -> String {
        match call {
            SceneAnswer::ValueDelayed {
                value,
                shout: Some(shout),
                ..
            } => {
                assert!(
                    matches!(value, SceneValue::Int(-1)),
                    "a shout rode a value that is not -1"
                );
                shout
            }
            other => panic!("osListenRegex answered {other:?}, not a shout beside -1"),
        }
    };
    assert_eq!(
        shouted(regex(76, "(unclosed", NIL_KEY, "", name)),
        "Script error: Name regex is invalid."
    );
    assert_eq!(
        shouted(regex(77, "", NIL_KEY, "(unclosed", message)),
        "Script error: Message regex is invalid."
    );
    // The bad key: -1 with no shout, whatever the bitfield names.
    match regex(78, "(unclosed", "not-a-key", "(unclosed", 3) {
        SceneAnswer::Value(SceneValue::Int(-1)) => {}
        other => panic!("a bad key answered {other:?}, not -1"),
    }
    // A refused call registered nothing, so the next handle is the one after
    // the five that took.
    assert_eq!(handle(regex(79, "", NIL_KEY, "", 0)), 6);
    // The empty key is bad for the same reason and the plan names it beside the
    // other (`docs/plans/PHASE4-FUNCTIONS-COMMS.md` 132: "A bad key, including
    // an empty string, returns -1 with no shout (14060)"). It is a distinct
    // input and not a second spelling of the one above: `uuid_try_parse`
    // refuses under 32 characters, so both fail at that guard, but a handler
    // that read an empty text as the zero key the way `llListen` reads a failed
    // parse (5327-5328) would register this call and answer a handle instead.
    // The recording's own key argument is `NULL_KEY`, whose canonical text
    // parses, and the file carries no empty-key line, so this case is the
    // frame's and not the recording's.
    match regex(80, "", "", "", 0) {
        SceneAnswer::Value(SceneValue::Int(-1)) => {}
        other => panic!("an empty key answered {other:?}, not -1"),
    }

    // The file's three refusals and its two shouts, in order.
    assert_eq!(listen_handles_want(&lines, "badname"), -1);
    assert_eq!(listen_handles_want(&lines, "badmsg"), -1);
    assert_eq!(listen_handles_want(&lines, "badkey"), -1);
    let file_shouts: Vec<String> = listen_handles_after(&lines, "shout ")
        .into_iter()
        .map(listen_handles_text)
        .collect();
    // The file's two shouts are the whole DEBUG_CHANNEL lines the run raised:
    // `Script error: ` beside the sentence the handler answers with
    // (`LSLSystemAPI.cs` 658-662), and not the handler's own text alone.
    assert_eq!(
        file_shouts,
        [
            "Script error: Name regex is invalid.",
            "Script error: Message regex is invalid."
        ]
    );

    // The gate's two stances on one call. The shipped line permits at any
    // ceiling because the function's control is `ALL` once it parses true
    // (`OsslGate.cs` 173-176, 213-216); turning it off leaves the control at
    // zero, and the threat level never comes into it.
    let denied = listen_handles_frame(LISTEN_DENIED_INI, GATE_PART);
    match listen_handles_scene_call(
        &denied,
        listen_handles_call(
            SCENE_OS_LISTEN_REGEX,
            GATE_PART,
            vec![
                "(unclosed".as_bytes().to_vec(),
                NIL_KEY.as_bytes().to_vec(),
                Vec::new(),
            ],
            vec![81, name],
        ),
    ) {
        SceneAnswer::Failed(text) => assert!(
            text.contains("osListenRegex disabled in region configuration"),
            "the denied call's text is not the pin's: {text}"
        ),
        other => panic!("the denied call answered {other:?}, not a stop"),
    }
    // The master switch is the first test the generated arm runs, and its text
    // is the pin's bare `Check()`'s.
    let off = listen_handles_frame(
        "[Startup]\nphysics = Jolt\n\n[OSSL]\nAllowOSFunctions = false\n\n\n[InWorldz.Phlox]\nChatThrottle = false\n",
        GATE_PART,
    );
    match listen_handles_scene_call(
        &off,
        listen_handles_call(
            SCENE_OS_LISTEN_REGEX,
            GATE_PART,
            vec![
                "(unclosed".as_bytes().to_vec(),
                NIL_KEY.as_bytes().to_vec(),
                Vec::new(),
            ],
            vec![82, name],
        ),
    ) {
        SceneAnswer::Failed(text) => assert!(
            text.contains("OSSL Permission Error: All unsafe OSSL funtions disabled"),
            "the switch-off call's text is not the pin's: {text}"
        ),
        other => panic!("the switch-off call answered {other:?}, not a stop"),
    }
}

/// The gate run: the recording's own gate script through the frame's region
/// start, under `Allow_osListenRegex = false`. The pin's body runs `OsslCheck`
/// before it builds either pattern (`LSLSystemAPI.cs` 14058, 14061-14062), so
/// the script stops with the disabled-in-configuration text and never answers
/// -1; the file holds the stop's shout, the run state, the full status, that
/// the script is off the run queue and that its queue is empty.
#[test]
fn the_denied_call_stops_the_script_through_the_frame() {
    let lines = listen_handles_lines();
    let frame = listen_handles_frame(LISTEN_DENIED_INI, GATE_PART);
    let notes = listen_handles_start(&frame, GATE_PART, GATE_LSL);
    let says = listen_handles_says(&notes);

    // The script's own line before the call ran, and the gate's text ran in
    // its place: the pin's kill shout rides the says on the debug channel.
    assert!(
        says.iter()
            .any(|say| say.channel == 0 && String::from_utf8_lossy(&say.message) == "mark before"),
        "the denied script never said its line before the call: {says:?}"
    );
    assert!(
        says.iter().any(|say| String::from_utf8_lossy(&say.message)
            .contains("osListenRegex disabled in region configuration")),
        "the stopped script never shouted the gate's text: {says:?}"
    );
    // The same shout whole, as Ferroan's kill shout builds it: `Script error: `
    // beside the asset the script was rez'd under and the engine's message
    // (`thread.rs`'s `kill_shout`, from `PhloxExecutionScheduler.cs` 3475 and
    // `LSLSystemAPI.cs` 658-662). The file's gate say carries the pin's text
    // under the asset the tool rez'd it under, so the two agree on every field
    // but that one.
    let wanted = format!(
        "Script error: Script {} encountered a problem and was stopped: \
         OSSL Permission Error: osListenRegex disabled in region configuration",
        Uuid::from_u128(ASSET)
    );
    assert!(
        says.iter()
            .any(|say| say.channel == DEBUG_CHANNEL
                && String::from_utf8_lossy(&say.message) == wanted),
        "the stopped script never shouted the pin's whole kill text: {says:?}"
    );
    assert!(
        !says
            .iter()
            .any(|say| String::from_utf8_lossy(&say.message).contains("Name regex is invalid")),
        "the denied run reached the pattern check"
    );
    assert!(
        !says
            .iter()
            .any(|say| String::from_utf8_lossy(&say.message).contains("mark after")),
        "the denied script ran on past the call"
    );
    // The stop is the pin's `TerminateWithError`: the session is killed and
    // the note carries the engine's message.
    assert!(
        notes.iter().any(|note| matches!(
            note,
            RegionNote::Killed { message }
                if message.contains("osListenRegex disabled in region configuration")
        )),
        "the denied session raised no kill note carrying the gate's text: {notes:?}"
    );

    // The file's gate lines.
    assert_eq!(listen_handles_after(&lines, "gate state "), ["Killed"]);
    assert_eq!(
        listen_handles_after(&lines, "gate on-run-queue "),
        ["false"]
    );
    assert_eq!(listen_handles_after(&lines, "gate queue "), ["0"]);
    let status = listen_handles_after(&lines, "gate status ");
    assert_eq!(status.len(), 1);
    assert!(
        status[0].contains("RunState=Killed"),
        "the status is {status:?}"
    );
    assert!(
        status[0].contains("GeneralEnable=False"),
        "the status is {status:?}"
    );
    assert!(
        status[0].contains("osListenRegex disabled in region configuration"),
        "the status carries no terminated reason: {status:?}"
    );
    // The two says the file holds, in the order the run raised them: the
    // script's own line on channel 0, then the pin's kill shout on the debug
    // channel. Each line is the channel and then the text in hex, so both
    // halves are read, and the shout is the pin's whole text and not a
    // fragment of it.
    let gate_says = listen_handles_after(&lines, "gate say ");
    assert_eq!(
        gate_says.len(),
        2,
        "the file holds {} gate says",
        gate_says.len()
    );
    assert_eq!(
        gate_says[0].strip_prefix("0 ").map(listen_handles_text),
        Some("mark before".to_owned()),
        "the first gate say is not the script's own line on channel 0"
    );
    let debug = format!("{DEBUG_CHANNEL} ");
    assert_eq!(
        gate_says[1]
            .strip_prefix(debug.as_str())
            .map(listen_handles_text),
        Some(format!(
            "Script error: Script {GATE_ASSET} encountered a problem and was stopped: \
             OSSL Permission Error: osListenRegex disabled in region configuration"
        )),
        "the second gate say is not the pin's whole kill text"
    );
    // The asset the gate script was rez'd under, which is what makes the shout
    // above reproducible: the harness randomises it unless the run names one.
    assert_eq!(listen_handles_after(&lines, "gate asset "), [GATE_ASSET]);
}

/// The recording's own regex script through the frame's region start, on a
/// region that allows the call: the shout path end to end, which is the one
/// part of this row no other case reads. The handler answers
/// [`SceneAnswer::ValueDelayed`] with the shout and a zero sleep, and
/// `oslistenregex_answers_through_the_frame` inspects that answer, but the
/// shout reaches the drive's outbox only through the shim's own pause —
/// `scene_answer_pause` speaking the text the frame cut and prefixed — and
/// nothing else in the suite runs a script far enough to speak one. Here the
/// file's two `shout` lines are decoded and compared
/// whole against what the run said on the debug channel, the eight `reg` lines
/// against the channel-0 says in the run's order, and the script is shown to
/// have run on past both refusals to the bad key and the lines after it. A
/// handler that answered the shout as a plain value, one that carried the
/// sentence unprefixed, or a missing part fails this and fails no other case.
#[test]
fn the_pattern_shouts_reach_the_debug_channel_through_a_real_run() {
    let lines = listen_handles_lines();
    let frame = listen_handles_frame(LISTEN_HANDLES_INI, REGEX_PART);
    let notes = listen_handles_start(&frame, REGEX_PART, REGEX_LSL);
    let says = listen_handles_says(&notes);

    // The file's two shouts, decoded, each a whole DEBUG_CHANNEL line: the
    // pin's `ShoutError` rides `Script error: ` beside the handler's sentence
    // (`LSLSystemAPI.cs` 658-663), and the sentence alone is not the line.
    let shouted: Vec<String> = listen_handles_after(&lines, "shout ")
        .iter()
        .map(|hex| listen_handles_text(hex))
        .collect();
    assert_eq!(
        shouted,
        [
            "Script error: Name regex is invalid.".to_owned(),
            "Script error: Message regex is invalid.".to_owned()
        ],
        "the file's two shouts are not the two the body's order gives"
    );
    let debug = |text: &str| {
        says.iter()
            .position(|say| {
                say.channel == DEBUG_CHANNEL && String::from_utf8_lossy(&say.message) == text
            })
            .unwrap_or_else(|| panic!("the run never shouted {text:?}: {says:?}"))
    };
    let first = debug(&shouted[0]);
    let second = debug(&shouted[1]);
    assert!(
        first < second,
        "the run shouted the message's sentence before the name's: {says:?}"
    );

    // The script ran on: every channel-0 line the file's regex script said,
    // in the run's order, the three refusals included. The family carries the
    // handles script's five and the cap script's two ahead of them, so the
    // slice is the last eight of fifteen.
    let regs = listen_handles_after(&lines, "reg ");
    assert_eq!(
        regs.len(),
        15,
        "the file's reg family is not the three scripts' fifteen lines"
    );
    let spoken: Vec<String> = says
        .iter()
        .filter(|say| say.channel == 0)
        .map(|say| String::from_utf8_lossy(&say.message).into_owned())
        .collect();
    assert_eq!(
        spoken,
        regs[7..]
            .iter()
            .map(|line| format!("reg {line}"))
            .collect::<Vec<_>>(),
        "the run's channel-0 lines are not the file's regex script lines"
    );
    // Each shout lands inside the call that raised it: the name's before the
    // line the script said after that call, and the message's before the line
    // after its own. A drain that spoke both after the run would fail here.
    // Both positions are read out of `says`, the one list carrying the debug
    // channel's lines too: a shout's index in `says` and a say's index in the
    // channel-0 filter are different numbers for the same order.
    let after = |text: &str| {
        says.iter()
            .position(|say| say.channel == 0 && String::from_utf8_lossy(&say.message) == text)
            .unwrap_or_else(|| panic!("the run never said {text:?}: {says:?}"))
    };
    assert!(
        first < after("reg badname -1"),
        "the name's shout did not land inside its call: {says:?}"
    );
    assert!(
        second < after("reg badmsg -1"),
        "the message's shout did not land inside its call: {says:?}"
    );
    // The bad key's -1 carries no shout of its own (14060), and the session
    // was never killed: the script ran to the end of its state.
    assert!(
        !says.iter().any(|say| say.channel == DEBUG_CHANNEL
            && String::from_utf8_lossy(&say.message).contains("badkey")),
        "the bad key shouted: {says:?}"
    );
    assert!(
        !notes
            .iter()
            .any(|note| matches!(note, RegionNote::Killed { .. })),
        "the script that ran on past both refusals was killed: {notes:?}"
    );
}

/// The null host and the missing item, told apart because the pin tells them
/// apart. 14059 refuses a null host with a kept -1 and no shout and the script
/// runs on; 5329 dereferences `m_host.UUID`, so `llListen` on the same missing
/// part stops the script. Both handlers answered either half with one refusal,
/// which killed a script the pin keeps running.
///
/// The bad pattern in the `osListenRegex` calls is what fixes the order: 14059
/// answers before 14061 compiles, so a call whose part is missing and whose
/// name would shout answers the plain -1. A handler that ran the pattern check
/// first answers a shout and fails here.
#[test]
fn a_missing_part_is_a_kept_minus_one_where_ll_listen_stops() {
    let frame = listen_handles_frame(LISTEN_HANDLES_INI, REGEX_PART);
    let name_bit = ferroan_scripting::OS_LISTEN_REGEX_NAME;
    let regex = |part: u128, channel: i32, pattern: &str| {
        listen_handles_scene_call(
            &frame,
            listen_handles_call(
                SCENE_OS_LISTEN_REGEX,
                part,
                vec![
                    pattern.as_bytes().to_vec(),
                    NIL_KEY.as_bytes().to_vec(),
                    Vec::new(),
                ],
                vec![channel, name_bit],
            ),
        )
    };
    // The part the frame holds answers a handle, so the call's shape is right
    // and the two answers below are about the part and not the arguments.
    match regex(REGEX_PART, 90, "Reg.*") {
        SceneAnswer::Value(SceneValue::Int(handle)) => {
            assert!(handle > 0, "the held part answered {handle}")
        }
        other => panic!("the held part answered {other:?}, not a handle"),
    }
    // The same call on a part the frame does not hold: the pin's 14059, and
    // the bad pattern is what shows it answers before 14061.
    match regex(NO_PART, 91, "(unclosed") {
        SceneAnswer::Value(SceneValue::Int(-1)) => {}
        other => panic!(
            "a missing part answered {other:?}, not the pin's kept -1; a shout \
             beside it would mean 14059 ran after 14061"
        ),
    }
    // llListen dereferences the host, so the same missing part stops it.
    match listen_handles_scene_call(
        &frame,
        listen_handles_call(
            SCENE_LISTEN,
            NO_PART,
            vec![Vec::new(), NIL_KEY.as_bytes().to_vec(), Vec::new()],
            vec![92],
        ),
    ) {
        SceneAnswer::Failed(text) => assert!(
            text.contains("llListen arrived without"),
            "the missing part's stop text is not the handler's: {text}"
        ),
        other => panic!("llListen answered {other:?} a missing part, not a stop"),
    }
    // The missing item is Ferroan's own gap and not the pin's: every script
    // the pin runs has an item id (Q443), and `Add` keys the manager's
    // per-item map by it, so a registration cannot be made without one.
    let mut itemless = listen_handles_call(
        SCENE_OS_LISTEN_REGEX,
        REGEX_PART,
        vec![Vec::new(), NIL_KEY.as_bytes().to_vec(), Vec::new()],
        vec![93, 0],
    );
    itemless.item = None;
    match listen_handles_scene_call(&frame, itemless) {
        SceneAnswer::Failed(text) => assert!(
            text.contains("osListenRegex arrived without its item"),
            "the missing item's stop text is not the handler's: {text}"
        ),
        other => panic!("osListenRegex answered {other:?} a missing item, not a stop"),
    }
}

/// `llListen`, `llListenControl` and `llListenRemove` on the tested path: a
/// real run of a script that calls all three, through the frame's region start.
///
/// The frame's two scene-call cases build a `SceneCall` by hand and send it on
/// the request channel, which reaches the handler and not the binding — the C++
/// trampoline, the generated arm's slot marshalling and the `item` and `owner`
/// plumbing all sit above it, and only a run of a script that calls the
/// function goes through them. `osListenRegex` already has its run; this is the
/// other three. The five handles the script says are the file's own, the reuse
/// and the freed handle after the removal and the next handle after it
/// included, so a binding that marshalled a slot wrong, or an arm that passed
/// the wrong item or owner, answers a different number and fails here.
///
/// What the run shows and what it cannot, both measured. The removal is in the
/// numbers: making `Scene::scene_listen_remove` a no-op moves the file's freed
/// handle from 1 to 3 and reddens this case and
/// `the_listen_calls_answer_through_the_frame` together. The control is not, and
/// was not at the eleven cases the module then held: making
/// `Scene::scene_listen_control` a no-op left every one of them green, because
/// the frame's manager lives on the frame's thread, a run reaches it only
/// through the request channel, which carries no read of it, and the script says
/// its three marks whatever the control did. That survivor is closed here and
/// not carried: `Request::ListenDeliver` is a test-only request that runs one
/// region chat through the frame's own manager and answers the item of every
/// event it posted, `the_control_stops_a_delivery_through_the_frame` delivers
/// between the controls, and the same no-op now runs the module at 12 passed and
/// 1 failed in that case, which `docs/found/Q366.md` records. What this run
/// still cannot show is the control's effect on a delivery, and that is the
/// other case's.
#[test]
fn the_handle_script_runs_the_three_ll_bindings_through_a_real_run() {
    let lines = listen_handles_lines();
    let frame = listen_handles_frame(LISTEN_HANDLES_INI, HANDLES_PART);
    let notes = listen_handles_start(&frame, HANDLES_PART, &handles_run_lsl());
    assert!(
        !notes
            .iter()
            .any(|note| matches!(note, RegionNote::Killed { .. })),
        "the handle script was stopped: {notes:?}"
    );
    let spoken: Vec<String> = listen_handles_says(&notes)
        .iter()
        .filter(|say| say.channel == 0)
        .map(|say| String::from_utf8_lossy(&say.message).into_owned())
        .collect();
    // The line count is the fixture script's own, counted out of it and not
    // written here: eight `llSay` calls in the file, eight channel-0 lines in
    // the run.
    let says_in_file = HANDLES_LSL
        .lines()
        .filter(|line| line.trim_start().starts_with("llSay("))
        .count();
    assert_eq!(
        spoken.len(),
        says_in_file,
        "the run said {} channel-0 lines, not the script's {says_in_file}: {spoken:?}",
        spoken.len()
    );
    // The file's five `reg` lines for this script, the first five of the
    // family's fifteen: the handles script runs first, then the cap script's
    // two and the regex script's eight.
    let regs = listen_handles_after(&lines, "reg ");
    assert_eq!(
        regs.len(),
        15,
        "the file's reg family is not the three scripts' fifteen lines"
    );
    let held: Vec<String> = regs[..5].iter().map(|line| format!("reg {line}")).collect();
    assert_eq!(
        &spoken[..held.len()],
        held.as_slice(),
        "the run's registrations are not the handles the file holds"
    );
    // The control and the removal ran and stopped neither: the script said its
    // marks after them, in the file's order. The marks are the fixture's own
    // `llSay` literals - the five `reg` lines are concatenations and are read
    // out of the pin's recording above - so nothing in this assertion is typed
    // here, and there are three of them, which is what the run's last three
    // lines have to be.
    let marks: Vec<String> = HANDLES_LSL
        .lines()
        .filter_map(|line| {
            let text = line.trim();
            let text = text.strip_prefix("llSay(0, \"")?;
            let text = text.strip_suffix("\");")?;
            (!text.contains('+')).then(|| text.to_owned())
        })
        .collect();
    assert_eq!(
        marks.len(),
        3,
        "the fixture's plain `llSay` texts are not three"
    );
    assert_eq!(
        &spoken[held.len()..],
        marks.as_slice(),
        "the run did not reach the control's and the removal's marks"
    );
}

/// The release script of Q366's review FIX: the departing state arms one
/// channel and changes at the end of its own `state_entry`, and the new state
/// arms a different one. The two channels differ on purpose — the reuse branch
/// would hand a state the filters the item already holds back that handle, and
/// a release that ran after the drive would drop the registration the new state
/// armed with the old ones.
const STATE_CHANGE_LSL: &str = r#"
default {
    state_entry() {
        llListen(51, "", NULL_KEY, "");
        llSay(0, "armed");
        state other;
    }
}
state other {
    state_entry() {
        llListen(52, "", NULL_KEY, "");
        llSay(0, "other");
    }
}
"#;

/// A state change releases the departing state's registrations and keeps the
/// new state's own (Q366's review FIX). The run is the production path's — a
/// real frame, a real region start, the script's own `state` statement — and
/// both deliveries read the frame's own manager back through the request
/// channel, which carries no read of it.
///
/// Each half kills a different wrong implementation. A manager that kept the
/// departing state's registration hears channel 51. A release that landed after
/// the drive — the host's own reset hook is one, and the drive's later slices
/// arm the new state before the host sees the report — hears neither, because
/// the registration the new state armed went out with the old ones. The pin's
/// end is `OnStateChange` (`LSLSystemAPI.cs` 704) into
/// `ReleaseScriptResources` (807–811) and `PhloxListenManager.Remove(UUID)`
/// (415–423), whose body is `RemoveAllOf` (369–374); a stop is not one of the
/// ends (`OnScriptStopped` 720–725) and neither is a kill or a fault, so the
/// run's two marks and its untouched session are the control.
#[test]
fn a_state_change_releases_the_departing_state_and_keeps_the_new_states() {
    let frame = listen_handles_frame(LISTEN_HANDLES_INI, STATE_PART);
    let notes = listen_handles_start(&frame, STATE_PART, STATE_CHANGE_LSL);
    assert!(
        !notes
            .iter()
            .any(|note| matches!(note, RegionNote::Killed { .. })),
        "the release script was stopped: {notes:?}"
    );
    // Both states ran, in order: the departure armed and said its mark, and the
    // new state's own `state_entry` ran after the change.
    let spoken: Vec<String> = listen_handles_says(&notes)
        .iter()
        .filter(|say| say.channel == 0)
        .map(|say| String::from_utf8_lossy(&say.message).into_owned())
        .collect();
    assert_eq!(
        spoken,
        vec!["armed".to_string(), "other".to_string()],
        "the run did not carry both states' marks: {spoken:?}"
    );

    // One region chat per channel through the frame's own manager, made as the
    // control case makes it, and answered with the item of every post.
    assert!(
        listen_handles_heard(&frame, 51).is_empty(),
        "the departing state's registration survived the change"
    );
    assert_eq!(
        listen_handles_heard(&frame, 52),
        vec![Uuid::from_u128(ITEM)],
        "the new state's own registration did not survive the release"
    );
}

// ── The manager's own state ─────────────────────────────────────────────────

/// A sink that collects what the manager posted.
#[derive(Default)]
struct ListenCollector(Vec<ListenEvent>);

impl ListenSink for ListenCollector {
    fn post(&mut self, event: ListenEvent) {
        self.0.push(event);
    }
}

/// One region-chat delivery through the manager, as the tool's made it: the
/// region-chat entry point's infinite range skips the distance check and the
/// speaker's position lookup, so no speaker prim is rez'd.
fn listen_collect(
    listens: &mut ListenManager,
    channel: i32,
    speaker: &str,
    message: &str,
) -> Vec<ListenEvent> {
    let mut collector = ListenCollector::default();
    listens.deliver_chat(
        &Chat {
            kind: CHAT_REGION,
            channel,
            speaker_name: speaker,
            speaker_key: Uuid::from_u128(SPEAKER),
            message,
            speaker_position: [0.0; 3],
            destination: Uuid::nil(),
        },
        &|_| None,
        &|_| None,
        &mut collector,
    );
    collector.0
}

fn listen_manager() -> ListenManager {
    ListenManager::new(ListenLimits::from_config(
        &ferroan_config::Config::parse(LISTEN_HANDLES_INI).expect("the ini parses"),
    ))
}

/// The allocation rule, the reuse, the freed handle, the control, the removal
/// and the cap, replayed on the manager the frame's handlers own: every `reg`,
/// `held`, `state` and `held-count` line of the handles and cap scripts, and
/// the one `listen` line their three deliveries earn.
#[test]
fn the_handles_replay_through_ferroan_listens() {
    let lines = listen_handles_lines();
    let mut listens = listen_manager();
    let item = Uuid::from_u128(ITEM);
    let host = Uuid::from_u128(HANDLES_PART);
    let nil = Uuid::nil();

    // The five registrations, in the script's order, each answer the file's.
    assert_eq!(
        listens.add(item, host, 51, "", nil, ""),
        listen_handles_want(&lines, "first")
    );
    assert_eq!(
        listens.add(item, host, 51, "", nil, ""),
        listen_handles_want(&lines, "same")
    );
    assert_eq!(
        listens.add(item, host, 52, "", nil, ""),
        listen_handles_want(&lines, "other")
    );
    listens.remove(item, listen_handles_want(&lines, "first"));
    assert_eq!(
        listens.add(item, host, 53, "", nil, ""),
        listen_handles_want(&lines, "freed")
    );
    assert_eq!(
        listens.add(item, host, 54, "", nil, ""),
        listen_handles_want(&lines, "next")
    );

    // The four registrations the manager holds at the file's two reads, field
    // for field: the label, the handle, the channel, the three filters, the
    // bitfield and the two pattern marks. A plain registration carries none.
    let held = listen_handles_held(&lines);
    assert_eq!(held.len(), 9, "the file's nine held lines");
    for (words, (label, handle, channel)) in held.iter().zip(HANDLES_HELD).take(4) {
        assert_eq!(
            words[0], label,
            "the held lines are not in the file's order"
        );
        assert_eq!(listen_handles_field(words, "handle"), handle.to_string());
        assert_eq!(listen_handles_field(words, "channel"), channel.to_string());
        assert_eq!(listen_handles_field(words, "name"), "-");
        assert_eq!(listen_handles_field(words, "msg"), "-");
        assert_eq!(listen_handles_field(words, "key"), nil.to_string());
        assert_eq!(listen_handles_field(words, "bits"), "0");
        assert_eq!(listen_handles_field(words, "name-regex"), "no");
        assert_eq!(listen_handles_field(words, "msg-regex"), "no");
    }

    // The control off, the chat the listen does not hear, the control on and
    // the chat it does hear: the file's `control-off disabled`, `while-on`
    // heard and `control-on active`.
    listens.set_active(item, 1, false);
    assert!(
        listen_collect(&mut listens, 53, "Speaker", "while-off").is_empty(),
        "the switched-off listen heard a chat"
    );
    listens.set_active(item, 1, true);
    assert_eq!(
        listen_collect(&mut listens, 53, "Speaker", "while-on").len(),
        1,
        "the switched-on listen heard nothing"
    );

    // The removal takes one handle and leaves the script's others, and the
    // channel goes silent: the file's `removed gone` and `kept active`.
    listens.remove(item, 3);
    assert!(
        listen_collect(&mut listens, 54, "Speaker", "after-remove").is_empty(),
        "the removed listen heard a chat"
    );
    assert_eq!(
        listen_collect(&mut listens, 52, "Speaker", "kept").len(),
        1,
        "the removal took a handle the script did not remove"
    );
    // A negative handle and a repeated removal are no-ops, as the pin's
    // `TryGetValue` pair is.
    listens.remove(item, 99);
    listens.remove(item, 3);
    assert_eq!(listens.listen_count(), 2);

    // The file's state lines, the cap's count, and the one heard line.
    let states = listen_handles_after(&lines, "state ");
    assert_eq!(states.len(), 7);
    for want in [
        "other active",
        "control-off disabled",
        "control-on active",
        "removed gone",
        "kept active",
    ] {
        assert!(states.contains(&want), "the file holds no `{want}` line");
    }
    assert_eq!(listen_handles_after(&lines, "held-count "), ["cap 64"]);
    let file_listens = listen_handles_listens(&lines);
    assert_eq!(file_listens.len(), 6, "the recording's six heard lines");
    assert_eq!(file_listens[0].0, 53);
    assert_eq!(file_listens[0].1, "Speaker");
    assert_eq!(file_listens[0].2, Uuid::from_u128(SPEAKER));
    assert_eq!(file_listens[0].3, "while-on");
}

/// The per-script cap: 64 registrations, the 65th refused with -1, and the
/// item's own count — the file's `held 64`, `refused 64`, `held-count cap 64`
/// and `state cap Waiting`.
#[test]
fn the_cap_replay_through_ferroan_listens() {
    let lines = listen_handles_lines();
    let mut listens = listen_manager();
    let item = Uuid::from_u128(ITEM);
    let host = Uuid::from_u128(CAP_PART);
    let mut held = 0;
    let mut refused = -2;
    for index in 0..70 {
        let answer = listens.add(item, host, 200 + index, "", Uuid::nil(), "");
        if answer < 0 {
            refused = index;
            break;
        }
        held = index + 1;
    }
    assert_eq!(held, listen_handles_want(&lines, "held"));
    assert_eq!(refused, listen_handles_want(&lines, "refused"));
    assert_eq!(held, 64, "the loop did not reach the shipped cap");
    assert_eq!(refused, 64, "the refusal is not the 65th call");
    // The manager counts in a usize and the script's own answer is an integer,
    // so the count is converted; `held` is the loop's index plus one, and the
    // assert above just pinned it at the shipped cap.
    assert_eq!(
        listens.listen_count(),
        usize::try_from(held).expect("the cap replay counted")
    );
    assert_eq!(listen_handles_after(&lines, "held-count "), ["cap 64"]);
    // The script ran on past its refusal: the file's run state is Waiting, and
    // the region-start run below is what proves a refusal does not stop one.
    assert_eq!(
        listen_handles_after(&lines, "state "),
        [
            "other active",
            "control-off disabled",
            "control-on active",
            "removed gone",
            "kept active",
            "cap Waiting",
            "regex Waiting"
        ]
    );
}

/// The five regex registrations and the nine deliveries: the file's `held`
/// lines proved through what the manager lets through, and its `listen` lines
/// in post order.
#[test]
fn the_regex_replay_through_ferroan_listens() {
    let lines = listen_handles_lines();
    let mut listens = listen_manager();
    let item = Uuid::from_u128(ITEM);
    let host = Uuid::from_u128(REGEX_PART);
    let nil = Uuid::nil();
    let pattern = |text: &str| ferroan_regex::prepare_match(text).ok();
    let mut register = |channel: i32, name: &str, msg: &str, bits: i32| {
        // Both patterns are handed over whenever one compiles, whatever the
        // bitfield says and however short the filter is, so the storage rule
        // the file's `name-regex` and `msg-regex` marks record — and the filter
        // the nine deliveries below run — is the manager's own
        // (`PhloxListenManager.cs` 288-289) and not a copy made here. Bit 0 with
        // a name that would match stores nothing, and bit 1 with an empty name
        // stores nothing; a closure that pre-filtered would pass both and the
        // rule would go untested. The handler's own bit test is a different
        // check and a different one's: it is what keeps a bad pattern in an
        // unnamed slot from shouting, and `oslistenregex_answers_through_the_frame`
        // proves it.
        listens.add_regex(
            item,
            host,
            channel,
            name,
            nil,
            msg,
            bits,
            pattern(name),
            pattern(msg),
        )
    };

    for (label, _handle, channel, name, msg, bits) in REGEX_HELD {
        assert_eq!(
            register(channel, name, msg, bits),
            listen_handles_want(&lines, label),
            "the {label} registration is not the handle the file holds"
        );
    }

    // The file's five `held` lines, field for field.
    let held = listen_handles_held(&lines);
    assert_eq!(held.len(), 9);
    for ((words, registration), marks) in held.iter().skip(4).zip(REGEX_HELD).zip(REGEX_MARKS) {
        let (label, handle, channel, name, msg, bits) = registration;
        let (mark_label, name_regex, msg_regex) = marks;
        assert_eq!(
            words[0], label,
            "the held lines are not in the file's order"
        );
        assert_eq!(
            mark_label, label,
            "the mark table and the registration table are not in one order"
        );
        assert_eq!(listen_handles_field(words, "handle"), handle.to_string());
        assert_eq!(listen_handles_field(words, "channel"), channel.to_string());
        assert_eq!(
            listen_handles_field(words, "name"),
            listen_handles_hex_field(name)
        );
        assert_eq!(
            listen_handles_field(words, "msg"),
            listen_handles_hex_field(msg)
        );
        assert_eq!(listen_handles_field(words, "key"), nil.to_string());
        assert_eq!(listen_handles_field(words, "bits"), bits.to_string());
        // The two pattern marks are the file's own, held as literals in
        // REGEX_MARKS and not recomputed here from the bitfield above.
        assert_eq!(
            listen_handles_field(words, "name-regex"),
            name_regex,
            "the {label} line's name-regex mark is not the one the file holds"
        );
        assert_eq!(
            listen_handles_field(words, "msg-regex"),
            msg_regex,
            "the {label} line's msg-regex mark is not the one the file holds"
        );
    }

    // The nine deliveries: five heard, four refused, each in the file's order.
    let mut heard = 0;
    for (channel, speaker, message, expected) in REGEX_DELIVERIES {
        let posted = listen_collect(&mut listens, channel, speaker, message);
        assert_eq!(
            posted.len(),
            usize::from(expected),
            "the delivery on {channel} from {speaker} was {}posted, the filters say it is {expected}",
            if posted.is_empty() { "not " } else { "" }
        );
        heard += usize::from(expected);
        if expected {
            assert_eq!(posted[0].channel, channel);
            assert_eq!(posted[0].name, speaker);
            assert_eq!(posted[0].key, Uuid::from_u128(SPEAKER).to_string());
            assert_eq!(posted[0].message, message);
        }
    }
    assert_eq!(heard, 5);

    // The file's six `listen` lines: the handles script's one heard delivery
    // first, then the regex script's five, in post order. Each channel and each
    // speaker is read as a list rather than by index, because the handles
    // script's line shifts every index the regex script's would otherwise have.
    let file_listens = listen_handles_listens(&lines);
    assert_eq!(
        file_listens.iter().map(|line| line.0).collect::<Vec<i32>>(),
        [53, 71, 72, 73, 74, 75]
    );
    assert_eq!(
        file_listens
            .iter()
            .map(|line| line.1.as_str())
            .collect::<Vec<_>>(),
        ["Speaker", "Regexp", "Anyone", "Regexp", "Exact", "Anyone"]
    );
    assert!(
        file_listens
            .iter()
            .all(|line| line.2 == Uuid::from_u128(SPEAKER)),
        "a delivery is not attributed to the speaker the run named"
    );
    assert_eq!(
        file_listens[5].3, "",
        "the wildcard delivery's message is not empty"
    );
    assert_eq!(
        file_listens[4].3, "text",
        "the exact delivery's message is not the exact pair's"
    );
}

/// A filter text as the file writes it: hex, or `-` when empty.
fn listen_handles_hex_field(text: &str) -> String {
    if text.is_empty() {
        "-".to_owned()
    } else {
        text.bytes().map(|byte| format!("{byte:02x}")).collect()
    }
}
