// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

//! Q836's (P4.F3.3a) production replay of `fixtures/script-oracle/listens.txt`:
//! the recording's eleven `chat` rows spoken through the region's own say door
//! and answered by a real script on the frame's region-start thread, whose
//! `listen` handler reports what the pin posted.
//!
//! The other listen module replays the same file's `listen` rows through
//! [`ListenManager`] and the frame's handlers through a request gated with
//! tests. This module does neither: every line below crosses the production
//! route the region runs. The registrations are the fixture script's own
//! `llListen` calls on the frame's region-start thread; the chats are
//! `TerrainFrame::object_chat`, the door `llSay`'s scene call and
//! `ferroan_client::deliver_script_say` both reach; the match runs on the frame
//! thread over the one store the frame owns; and the event crosses to the
//! script thread through `post_listen`, which never waits. What the listener
//! says back is read from the region sink, so a hand-over that stopped, a
//! filter that stopped filtering, a range measured from the wrong point or a
//! prim hearing its own words fails here and not only in the manager.
//!
//! What the run witnesses is the file's own five `listen` rows and the six
//! chats that made no row: the name filter, the key filter, the text filter,
//! the exact range being outside it, the speaker's key as posted, and a script
//! not hearing its own words. Every expected value is the recording's, and the
//! caps and the ranges the frame enforces are read out of its `caps` and
//! `ranges` lines and not typed beside them.
//!
//! The chain the run reproduces is the pin's own and in its order:
//! `PhloxListenManager.DeliverChat` 485-583 at Pin10 `7dbaf74dd6` — the exact
//! range outside it at 557, a prim not hearing its own words at 537-538 — and
//! the match leaving through `PostListenEvent` 751-778 into the scheduler's
//! queue, never as a reply the frame waits for.

use super::*;
use ferroan_scripting::{CHAT_SAY, RegionNote};
use std::sync::mpsc;

const LISTENS_RECORDING: &str = include_str!("../../../../../fixtures/script-oracle/listens.txt");
const LISTENS_DIGEST: &str = include_str!("../../../../../fixtures/script-oracle/listens.sha256");
const LISTENS_LSL: &str = include_str!("../../../../../fixtures/script-oracle/listens.lsl");

/// The wait for the run's first note, and the quiet window after each one: the
/// posted events cross to the script thread and the thread runs them on its own
/// drive, so a report is not in the queue when the chat that made it is answered.
const LISTENS_WAIT: Duration = Duration::from_secs(60);
const LISTENS_SETTLE: Duration = Duration::from_millis(500);
/// The whole drain's bound, so a run that posts nothing fails instead of
/// hanging, and fails with what it did get printed beside it.
const LISTENS_DEADLINE: Duration = Duration::from_secs(60);

/// The fixture's own prim and owner, which the file names, and the item and the
/// asset the frame's run starts it under, which no line of the file carries.
const LISTENS_PART: u128 = 0x6666;
const LISTENS_OWNER: u128 = 0x2222;
const LISTENS_ITEM: u128 = 0x1e3301;
const LISTENS_ASSET: u128 = 0x1e3302;

/// The families the file may open a line with. A line outside this set fails
/// instead of passing unseen.
const LISTENS_FAMILIES: &[&str] = &[
    "pin",
    "engine",
    "script",
    "caps",
    "rate-window",
    "ranges",
    "listener",
    "speaker",
    "ratee",
    "burst",
    "chat",
    "listen",
    "rate",
    "probe",
    "order",
    "yscript",
    "ylistener",
    "yspeaker",
    "ychat",
    "yheard",
    "fill",
    "listens",
    "queue",
];

/// One prim the file names, with the position the file gives it.
struct ListensPrim {
    name: String,
    key: Uuid,
    at: [f32; 3],
}

/// One `chat` row: the speaker by name, the channel and the message.
struct ListensChat {
    speaker: String,
    channel: i32,
    message: String,
}

/// One `listen` row, as the pin posted it: the channel, the speaker's name, the
/// speaker's key and the message.
#[derive(Debug, PartialEq, Eq)]
struct ListensHeard {
    channel: i32,
    name: String,
    key: String,
    message: String,
}

/// The recording, parsed strictly.
struct Listens {
    listener: ListensPrim,
    speakers: Vec<ListensPrim>,
    chats: Vec<ListensChat>,
    heard: Vec<ListensHeard>,
    caps: (i32, i32, i32),
    ranges: (i32, i32, i32),
}

fn listens_sha256(bytes: &[u8]) -> String {
    use sha2::{Digest, Sha256};
    let mut digest = Sha256::new();
    digest.update(bytes);
    digest
        .finalize()
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect()
}

fn listens_hex(at: &str, text: &str) -> String {
    assert!(
        text.len().is_multiple_of(2),
        "the {at} row's {text} is not hex pairs"
    );
    let bytes: Vec<u8> = (0..text.len() / 2)
        .map(|index| {
            u8::from_str_radix(&text[index * 2..index * 2 + 2], 16)
                .unwrap_or_else(|error| panic!("the {at} row's {text} is not hex: {error}"))
        })
        .collect();
    String::from_utf8(bytes)
        .unwrap_or_else(|error| panic!("the {at} row's {text} is not utf-8: {error}"))
}

fn listens_number(at: &str, text: &str) -> i32 {
    text.parse()
        .unwrap_or_else(|error| panic!("the {at} row's {text} is not a number: {error}"))
}

fn listens_parse(at: &str, text: &str) -> f32 {
    text.parse()
        .unwrap_or_else(|error| panic!("the {at} row's {text} is not a number: {error}"))
}

fn listens_key(at: &str, text: &str) -> Uuid {
    text.parse()
        .unwrap_or_else(|error| panic!("the {at} row's {text} is not a key: {error}"))
}

fn listens_recording() -> Listens {
    assert_eq!(
        listens_sha256(LISTENS_RECORDING.as_bytes()),
        LISTENS_DIGEST.trim(),
        "the recording is not the digest the oracle wrote beside it"
    );
    let mut listener: Option<ListensPrim> = None;
    let mut speakers: Vec<ListensPrim> = Vec::new();
    let mut chats: Vec<ListensChat> = Vec::new();
    let mut heard: Vec<ListensHeard> = Vec::new();
    let mut caps: Option<(i32, i32, i32)> = None;
    let mut ranges: Option<(i32, i32, i32)> = None;
    for (number, line) in LISTENS_RECORDING.lines().enumerate() {
        let at = format!("line {}", number + 1);
        let mut words = line.split(' ').filter(|word| !word.is_empty());
        let Some(family) = words.next() else {
            panic!("the {at} is empty");
        };
        assert!(
            LISTENS_FAMILIES.contains(&family),
            "the {at} opens with {family}, which the file's families do not name"
        );
        let rest: Vec<&str> = words.collect();
        match family {
            "listener" => {
                assert_eq!(rest.len(), 8, "the {at} does not carry the eight words");
                assert_eq!(rest[2], "owner", "the {at} does not name its owner");
                listener = Some(ListensPrim {
                    name: rest[0].to_owned(),
                    key: listens_key(&at, rest[1]),
                    at: [
                        listens_parse(&at, rest[5]),
                        listens_parse(&at, rest[6]),
                        listens_parse(&at, rest[7]),
                    ],
                });
            }
            "speaker" => {
                assert_eq!(rest.len(), 6, "the {at} does not carry the six words");
                speakers.push(ListensPrim {
                    name: rest[0].to_owned(),
                    key: listens_key(&at, rest[1]),
                    at: [
                        listens_parse(&at, rest[3]),
                        listens_parse(&at, rest[4]),
                        listens_parse(&at, rest[5]),
                    ],
                });
            }
            "caps" => {
                assert_eq!(rest.len(), 6, "the {at} does not carry the six words");
                assert_eq!(
                    rest[0], "per-script",
                    "the {at} does not open with per-script"
                );
                assert_eq!(rest[2], "per-region", "the {at} does not name per-region");
                assert_eq!(rest[4], "rate", "the {at} does not name rate");
                caps = Some((
                    listens_number(&at, rest[1]),
                    listens_number(&at, rest[3]),
                    listens_number(&at, rest[5]),
                ));
            }
            "ranges" => {
                assert_eq!(rest.len(), 6, "the {at} does not carry the six words");
                assert_eq!(rest[0], "whisper", "the {at} does not open with whisper");
                assert_eq!(rest[2], "say", "the {at} does not name say");
                assert_eq!(rest[4], "shout", "the {at} does not name shout");
                ranges = Some((
                    listens_number(&at, rest[1]),
                    listens_number(&at, rest[3]),
                    listens_number(&at, rest[5]),
                ));
            }
            "chat" => {
                assert_eq!(rest.len(), 3, "the {at} does not carry the three words");
                chats.push(ListensChat {
                    speaker: rest[0].to_owned(),
                    channel: listens_number(&at, rest[1]),
                    message: listens_hex(&at, rest[2]),
                });
            }
            "listen" => {
                assert_eq!(rest.len(), 4, "the {at} does not carry the four words");
                heard.push(ListensHeard {
                    channel: listens_number(&at, rest[0]),
                    name: rest[1].to_owned(),
                    key: rest[2].to_owned(),
                    message: listens_hex(&at, rest[3]),
                });
            }
            _ => {}
        }
    }
    let listener = listener.expect("the file names its listener");
    Listens {
        caps: caps.expect("the file names its caps"),
        ranges: ranges.expect("the file names its ranges"),
        listener,
        speakers,
        chats,
        heard,
    }
}

/// The region's config, built from the caps and the ranges the file's own
/// `caps` and `ranges` lines carry, so the run enforces the numbers the pin
/// enforced.
fn listens_ini(recording: &Listens) -> String {
    format!(
        "[Startup]\nphysics = Jolt\n\n[LL-Functions]\nmax_listens_per_region = {}\n\
         max_listens_per_script = {}\nmax_listen_events_per_second = {}\n\n\
         [Chat]\nwhisper_distance = {}\nsay_distance = {}\nshout_distance = {}\n",
        recording.caps.1,
        recording.caps.0,
        recording.caps.2,
        recording.ranges.0,
        recording.ranges.1,
        recording.ranges.2,
    )
}

/// The fixture's own script with its empty `listen` handler made to report.
///
/// `listens.lsl` registers the four filters the file's `listen` rows exercise
/// and speaks once on channel 11, and its handler is empty: the oracle's tool
/// read the posted events and not the script. A production replay has to hear
/// through the script, so the handler is given the one line that reports what
/// was posted, and the fixture's own text — the four registrations and the
/// self-say — is the rest of the run's script. The splice is asserted, so a
/// fixture that gained or lost a registration reddens this module rather than
/// quietly changing what the run executes.
fn listens_run_lsl() -> String {
    let empty = "    listen(integer channel, string name, key id, string message)\n    {\n    }\n";
    assert_eq!(
        LISTENS_LSL.matches(empty).count(),
        1,
        "the fixture's `listen` handler is not the one empty body the splice replaces"
    );
    let reported = "    listen(integer channel, string name, key id, string message)\n    {\n        llSay(0, (string)channel + \"|\" + name + \"|\" + (string)id + \"|\" + message);\n    }\n";
    LISTENS_LSL.replacen(empty, reported, 1)
}

/// One part of the region, alone in its own group: a group answers a member's
/// pose from its root, so every prim in one group would report the first one's
/// position and the ranges would prove nothing.
fn listens_group(prim: &ListensPrim, stored_item: bool) -> ObjectGroup {
    let mut part = crate::xml::blank_part();
    part.uuid = prim.key;
    part.owner_id = Uuid::from_u128(LISTENS_OWNER);
    part.name = prim.name.clone();
    part.group_position = prim.at;
    if stored_item {
        let mut item = crate::xml::blank_item(1);
        item.item_id = Uuid::from_u128(LISTENS_ITEM);
        item.inv_type = INV_TYPE_LSL;
        item.running = true;
        item.asset_id = Uuid::from_u128(LISTENS_ASSET);
        part.items.push(item);
    }
    ObjectGroup {
        from_item_id: Uuid::nil(),
        rez_parameter: None,
        parts: vec![part],
    }
}

/// The run: the frame over the recording's five prims, the fixture script
/// started on it, and the sink's notes drained once the start has answered and
/// the queue has settled.
fn listens_run(recording: &Listens) -> (TerrainFrame, mpsc::Receiver<RegionNote>) {
    let mut groups: Vec<ObjectGroup> = Vec::new();
    for prim in std::iter::once(&recording.listener).chain(recording.speakers.iter()) {
        let stored_item = prim.key == recording.listener.key;
        groups.push(listens_group(prim, stored_item));
    }
    let frame = TerrainFrame::with_object_settings(
        None,
        None,
        Arc::new(groups),
        None,
        crate::PhysicsScaleLimits::default(),
        true,
        true,
        String::new(),
        ferroan_config::Config::parse(&listens_ini(recording)).expect("the ini parses"),
    )
    .expect("the frame starts");
    let (tx, rx) = mpsc::sync_channel::<RegionNote>(64);
    let sink: ferroan_scripting::RegionSink = Box::new(move |note| {
        let _ = tx.send(note);
    });
    frame
        .start_region_script(
            RegionScriptItem {
                item_id: Uuid::from_u128(LISTENS_ITEM),
                part_id: Uuid::from_u128(LISTENS_PART),
                asset_id: Uuid::from_u128(LISTENS_ASSET),
            },
            listens_run_lsl().as_bytes(),
            true,
            sink,
            shipped_layout(),
        )
        .expect("the start opens")
        .blocking_wait()
        .expect("the start answers");
    (frame, rx)
}

/// Every note the run made, until the sink goes quiet. The drain is here and
/// not in [`listens_run`], because the chats are spoken between the start and
/// the drain and the reports they make are posted to the script thread's queue
/// and run on its own drive, so none of them is in the sink when the chat that
/// made it is answered. The bound is the quiet window and not a count: one event
/// makes more than one note, so a count would stop the drain on the run's own
/// bookkeeping and read the rest as silence.
fn listens_notes(rx: &mpsc::Receiver<RegionNote>) -> Vec<RegionNote> {
    let until = std::time::Instant::now() + LISTENS_DEADLINE;
    let mut notes: Vec<RegionNote> = Vec::new();
    let mut wait = LISTENS_WAIT;
    while std::time::Instant::now() < until {
        match rx.recv_timeout(wait) {
            Ok(note) => {
                notes.push(note);
                wait = LISTENS_SETTLE;
            }
            Err(_) => break,
        }
    }
    notes
}

/// The lines the run's script said, in the order the sink carried them.
fn listens_says(notes: &[RegionNote]) -> Vec<String> {
    notes
        .iter()
        .flat_map(|note| match note {
            RegionNote::Says(says) => says.clone(),
            _ => Vec::new(),
        })
        .map(|say| String::from_utf8_lossy(&say.message).into_owned())
        .collect()
}

/// The eleven chats through the region's own say door, and the five the pin
/// posted, read off what the listener said back.
#[test]
fn the_listens_recording_replays_through_the_production_path() {
    let recording = listens_recording();
    assert_eq!(
        recording.caps,
        (64, 1000, 20),
        "the caps are not the shipped ones"
    );
    assert_eq!(
        recording.ranges,
        (10, 20, 100),
        "the ranges are not the pin's"
    );
    assert_eq!(
        recording.listener.name, "Listener",
        "the file's listener is not the prim the script runs on"
    );
    assert_eq!(recording.listener.key, Uuid::from_u128(LISTENS_PART));
    assert_eq!(recording.chats.len(), 11, "the file holds eleven chat rows");
    assert_eq!(recording.heard.len(), 5, "the file holds five listen rows");

    let (frame, rx) = listens_run(&recording);

    // The self-say the fixture's own `state_entry` makes. It is the file's
    // first `chat` row and the file posts no `listen` for it: a prim does not
    // hear its own words. Driven by the script and not by this test's door, so
    // the witness is the fixture's own line and not a chat invented here.
    let self_say = recording
        .chats
        .iter()
        .find(|chat| chat.speaker == recording.listener.name)
        .expect("the file's first chat row is the listener's own");
    assert_eq!(
        (self_say.channel, self_say.message.as_str()),
        (11, "myself"),
        "the file's self-say row is not the one the fixture's script speaks"
    );

    // The other ten through the door the region's own say path reaches.
    let mut spoken = 0;
    for chat in &recording.chats {
        if chat.speaker == recording.listener.name {
            continue;
        }
        let speaker = recording
            .speakers
            .iter()
            .find(|prim| prim.name == chat.speaker)
            .unwrap_or_else(|| {
                panic!(
                    "the {} chat row names a speaker the file does not place",
                    chat.speaker
                )
            });
        let answer = frame
            .object_chat(speaker.key, CHAT_SAY, chat.channel, &chat.message)
            .expect("the say door answers");
        assert!(
            answer.is_some(),
            "the {} speaker's chat on channel {} built no line",
            chat.speaker,
            chat.channel
        );
        spoken += 1;
    }
    assert_eq!(
        spoken, 10,
        "the file's ten spoken rows are not the ten this ran"
    );

    // What the run said, read off the sink. The fixture's own `state_entry`
    // line is one of the notes and the only one that is not a report: the file
    // posts no `listen` for it, because a prim does not hear its own words, and
    // the note is the script speaking and not the listener hearing.
    let notes = listens_notes(&rx);
    let says = listens_says(&notes);
    let own = says.iter().filter(|say| *say == &self_say.message).count();
    assert_eq!(
        own,
        1,
        "the fixture's own line was said {} times, out of the {} notes the run made",
        own,
        notes.len()
    );
    let mut got: Vec<ListensHeard> = Vec::new();
    for line in says.iter().filter(|say| **say != self_say.message) {
        let parts: Vec<&str> = line.split('|').collect();
        assert_eq!(
            parts.len(),
            4,
            "the listener said {line:?}, which is not the reported shape"
        );
        got.push(ListensHeard {
            channel: listens_number("the listener's report", parts[0]),
            name: parts[1].to_owned(),
            key: parts[2].to_owned(),
            message: parts[3].to_owned(),
        });
    }
    assert_eq!(
        got,
        recording.heard,
        "the listens the production path posted are not the ones the pin recorded, \
         out of the {} notes the run made",
        notes.len()
    );
}
