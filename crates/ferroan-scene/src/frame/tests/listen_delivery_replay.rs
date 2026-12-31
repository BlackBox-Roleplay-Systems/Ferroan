// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

//! Q836's (P4.F3.3a) production replay of `fixtures/script-oracle/listens.txt`:
//! the recording's `chat` rows answered by a real script on the frame's
//! region-start thread, whose `listen` handler reports what the pin posted. Ten
//! of the file's eleven rows cross the region's own say door below; the
//! eleventh is the fixture script's own self-say, which the file posts no
//! `listen` for, and the run keeps the two apart.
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
//! The module's second run is the one the recording cannot carry, because every
//! speaker the file places is a prim: an avatar's words. It seats the file's own
//! `Inside` and `Edge` speakers as avatars under their own keys and drives
//! `TerrainFrame::viewer_chat` on channel 0, on a private channel, and from the
//! avatar the say range puts outside it, so the channel a listen hears, the pose
//! the range is measured from and the line an agent with no presence raises are
//! each witnessed, and the lines and the script are this run's own and not the
//! fixture's.
//!
//! The module's third run is the addressed line, of which the recording carries
//! none: a second real script on the file's own `Other` speaker speaks one line
//! to the file's listener and one past it, on the file's own first two listened
//! channels, so the host resolver an addressed chat asks for
//! (`PhloxListenManager.cs` 544-556 at Pin10) is witnessed from the stored scene
//! and not from a map a caller hand-builds.
//!
//! The module's fourth run is the region say, which this file carries no row of:
//! its replay drives ten of the file's `chat` rows through `object_chat` with
//! `CHAT_SAY` and the file's own script speaks the eleventh, and the pin's
//! region-say rows are the other recording's. A real script on the file's own
//! `Other` speaker speaks one line with `llRegionSay` on a channel the file's
//! own `listen` rows name, so the frame's region-say arm — the one that answers
//! with an audience and no destination, and whose chat half Q365 already
//! witnesses at the sink — is witnessed reaching the one store and posting
//! through it, and not only the store behind it.
//!
//! The module's fifth run is the NPC's words, of which no recording carries a
//! row and whose speaker is no prim: the file places no NPC, so the run creates
//! one and speaks it through the frame's own NPC door. Two things are witnessed
//! there and nowhere else. The four arguments a match posts for an NPC line —
//! the channel, the NPC's name, its agent id and the message — are compared, so
//! a wrong name or key in the door's line fails here. And the line one byte past
//! the delivered-text bound reaches no listener, which is Ferroan's own bound and
//! not the pin's: `PostListenEvent` bounds no message and delivers it whole
//! (`PhloxListenManager.cs` 751-778 at Pin10).
//!
//! The module's sixth run is the line the other recording delivers and no replay
//! in this crate crossed the post with: `region-say-owner-say.txt`'s `regioncut`
//! section carries a `heard` row of 1026 bytes, a legal `llRegionSay` wider than
//! the object-chat cut, and the run speaks two of those lines through the
//! region's own arm — the pin's emoji-fit case and the densest 3072-byte one —
//! with the listener reporting the message's unit count and its last four units
//! rather than the message itself, because `llSay` cuts what it says at 1024
//! bytes and a report of the whole line cannot be read back through it.
//!
//! The module's seventh run is the two type bytes no script route produces and
//! only an avatar's packet carries: `DebugChannel`, heard at say range and not at
//! its own, and `Direct` with no destination, which is unaddressed and reaches
//! the whole region. The file's own `Inside` and `Edge` speakers are the avatars
//! and their own distance pair is the discriminator, as the second run reads it.
//!
//! The module's eighth run is the speaker name the post carries and no recording
//! places: a part named past the viewer's 255-byte name field, whose line the pin
//! still delivers whole, because `PostListenEvent` bounds no name
//! (`PhloxListenManager.cs` 765 at Pin10). The name is the run's own; the speaker,
//! its key, its position and the channel are the file's own `Other` speaker's and
//! its own region say, so the line the run hears is the fourth run's line with
//! only the name changed.
//!
//! The chain the run reproduces is the pin's own and in its order:
//! `PhloxListenManager.DeliverChat` 485-583 at Pin10 `7dbaf74dd6` — the exact
//! range outside it at 557, a prim not hearing its own words at 537-538 — and
//! the match leaving through `PostListenEvent` 751-778 into the scheduler's
//! queue, never as a reply the frame waits for.

use super::*;
use ferroan_scripting::{CHAT_DEBUG_CHANNEL, CHAT_DIRECT, CHAT_SAY, RegionNote};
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

/// The two agents the avatar run seats and the one it does not. The first two
/// take the keys the file gives its `Inside` and `Edge` speakers, so the key
/// argument the run reports is the file's own string and not a key invented
/// here; the third is an agent no presence answers, which is the line the
/// frame's viewer door refuses fail-closed.
const LISTENS_NEAR: u128 = 0x9999;
const LISTENS_FAR: u128 = 0xaaaa;
const LISTENS_UNSEATED: u128 = 0x5151;

/// The NPC the fifth run creates, and the group its create carries. The keys are
/// the run's and not the file's, because the file places no NPC; the name is the
/// two strings the module stores at the create and posts joined by a space, as
/// `NPCAvatar.Name` reads them (`NPCAvatar.cs` 597-600 at Pin10).
const LISTENS_NPC: u128 = 0x6e70;
const LISTENS_NPC_GROUP: u128 = 0x6e71;
const LISTENS_NPC_FIRST: &str = "Speaker";
const LISTENS_NPC_LAST: &str = "Npc";

/// The script the avatar run starts. The recording carries no avatar speaker,
/// so no fixture registers for one: the two wildcard registrations are this
/// run's own, on channel 0 and on a private channel, and the reporting line is
/// the one the fixture's own splice writes into its empty handler.
const LISTENS_AVATAR_LSL: &str = r#"default
{
    state_entry()
    {
        llListen(0, "", NULL_KEY, "");
        llListen(5, "", NULL_KEY, "");
    }
    listen(integer channel, string name, key id, string message)
    {
        llSay(0, (string)channel + "|" + name + "|" + (string)id + "|" + message);
    }
}
"#;

/// The item and the asset the addressed run starts a second script under, on
/// the file's own `Other` speaker: the frame answers a start for a part or an
/// item the live layers do not hold with `Stopped`, so a script that is to speak
/// needs a stored item of its own beside the listener's.
const LISTENS_SPEAKING_ITEM: u128 = 0x1e3303;
const LISTENS_SPEAKING_ASSET: u128 = 0x1e3304;

/// Where a stored script's item and asset live. The part is the prim's own key,
/// which the file carries for its listener and for the `Other` speaker.
#[derive(Clone, Copy)]
struct ListensScript {
    item: u128,
    asset: u128,
}

const LISTENS_LISTENER_SCRIPT: ListensScript = ListensScript {
    item: LISTENS_ITEM,
    asset: LISTENS_ASSET,
};
const LISTENS_SPEAKING_SCRIPT: ListensScript = ListensScript {
    item: LISTENS_SPEAKING_ITEM,
    asset: LISTENS_SPEAKING_ASSET,
};

/// The two literals the sixth run's speaker holds, interpolated into its script
/// rather than written in it: a raw string carries no escape, and both are
/// characters a reader cannot see in a terminal. The first is the pin's own
/// supplementary character from `region-say-owner-say-regioncut.lsl`, two code
/// units and four UTF-8 bytes; the second is four code units outside the
/// surrogate range, three UTF-8 bytes each, which is the density
/// `ferroan_scripting::LISTEN_TEXT_BYTES` is grounded on.
const LISTENS_FIT_CHARACTER: &str = "\u{1F600}";
const LISTENS_DENSE_UNITS: &str = "\u{4E00}\u{4E01}\u{4E02}\u{4E03}";
/// How many times the speaker appends those four units: 256 of them is 1024 code
/// units, the count `llRegionSay`'s `CapCharacters` cut leaves whole, and 3072
/// UTF-8 bytes.
const LISTENS_DENSE_COPIES: i32 = 256;
/// How many ASCII characters the speaker builds before the supplementary one:
/// 1022 of them plus the character's two units is the pin's `emoji-fit` case at
/// 1024 code units and 1026 bytes.
const LISTENS_FIT_FILL: i32 = 1022;
/// The index `llGetSubString` reads from in the wide report, and the count of
/// units it reads: the four a line of 1024 ends with.
const LISTENS_TAIL_FROM: i32 = 1020;
const LISTENS_TAIL_TO: i32 = 1023;
/// How many bytes the long-named speaker's part name holds. It sits between the
/// two bounds a name meets: past the viewer's 255-byte name field —
/// `osUTF8Getbytes`' destination with its terminator (`Util.cs` 2993 at Pin10),
/// the number `script.chat-name` reports — and well under the 3,072-byte
/// delivered-text bound the store admits a name to and the post carries, so the
/// line is cut on the wire and delivered whole to a listen.
const LISTENS_LONG_NAME_BYTES: usize = 300;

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

/// One wide line, read back as the four arguments the pin posts plus the two
/// numbers that carry the message's width (Q836's sixth run). `llStringLength`
/// counts UTF-16 code units (`LSLSystemAPI.cs` 15568 at Pin10) and
/// `llGetSubString(message, 1020, 1023)` reads the four units a line of 1024 ends
/// with (15588-15601), so the pair tells a whole line from a cut one without
/// carrying the line itself through `llSay`, which cuts what it says at 1024
/// bytes and would report neither.
#[derive(Debug, PartialEq, Eq)]
struct ListensWide {
    channel: i32,
    name: String,
    key: String,
    units: i32,
    tail: String,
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

/// The squared distance between two positions, which is what the pin's range
/// test compares (`PhloxListenManager.cs` 557 at Pin10, `DistanceSquared`
/// against the squared range).
fn listens_squared(from: [f32; 3], to: [f32; 3]) -> f32 {
    let delta = [to[0] - from[0], to[1] - from[1], to[2] - from[2]];
    delta[0] * delta[0] + delta[1] * delta[1] + delta[2] * delta[2]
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

/// One of the file's speakers, by the name its own `speaker` row gives it.
fn listens_speaker<'a>(recording: &'a Listens, name: &str) -> &'a ListensPrim {
    recording
        .speakers
        .iter()
        .find(|prim| prim.name == name)
        .unwrap_or_else(|| panic!("the file places no {name} speaker"))
}

/// The region's config, built from the caps and the ranges the file's own
/// `caps` and `ranges` lines carry, so the run enforces the numbers the pin
/// enforced.
fn listens_ini(recording: &Listens) -> String {
    format!(
        "[Startup]\nphysics = Jolt\n\n[LL-Functions]\nmax_listens_per_region = {}\n\
         max_listens_per_script = {}\nmax_listen_events_per_second = {}\n\n\
         [Chat]\nwhisper_distance = {}\nsay_distance = {}\nshout_distance = {}\n\n\n[InWorldz.Phlox]\nChatThrottle = false\n",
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
    listens_scripted_group(prim, stored_item.then_some(LISTENS_LISTENER_SCRIPT))
}

/// The same part with whichever stored item the run asks for, which is how the
/// addressed run gives the file's `Other` speaker a script of its own.
fn listens_scripted_group(prim: &ListensPrim, script: Option<ListensScript>) -> ObjectGroup {
    let mut part = crate::xml::blank_part();
    part.uuid = prim.key;
    part.owner_id = Uuid::from_u128(LISTENS_OWNER);
    part.name = prim.name.clone();
    part.group_position = prim.at;
    if let Some(script) = script {
        let mut item = crate::xml::blank_item(1);
        item.item_id = Uuid::from_u128(script.item);
        item.inv_type = INV_TYPE_LSL;
        item.running = true;
        item.asset_id = Uuid::from_u128(script.asset);
        part.items.push(item);
    }
    ObjectGroup {
        from_item_id: Uuid::nil(),
        rez_parameter: None,
        parts: vec![part],
    }
}

/// The frame over the groups handed it, under the caps and the ranges the
/// recording's own `caps` and `ranges` lines carry, so a run enforces the
/// numbers the pin enforced and not numbers typed beside them.
fn listens_frame(ini: &str, groups: Vec<ObjectGroup>) -> TerrainFrame {
    TerrainFrame::with_object_settings(
        None,
        None,
        Arc::new(groups),
        None,
        crate::PhysicsScaleLimits::default(),
        true,
        true,
        String::new(),
        ferroan_config::Config::parse(ini).expect("the ini parses"),
    )
    .expect("the frame starts")
}

/// The script started on one of the frame's stored parts, and the region sink's
/// receiver: every note the script makes arrives there, which is how a run reads
/// what the frame posted to it. The start is asserted to have opened, so a run
/// whose script never ran fails here and not only at its own last assertion.
fn listens_start(
    frame: &TerrainFrame,
    lsl: &str,
    part: Uuid,
    script: ListensScript,
) -> mpsc::Receiver<RegionNote> {
    let (tx, rx) = mpsc::sync_channel::<RegionNote>(64);
    let sink: ferroan_scripting::RegionSink = Box::new(move |note| {
        let _ = tx.send(note);
    });
    let outcome = frame
        .start_region_script(
            RegionScriptItem {
                item_id: Uuid::from_u128(script.item),
                part_id: part,
                asset_id: Uuid::from_u128(script.asset),
            },
            lsl.as_bytes(),
            true,
            sink,
            shipped_layout(),
        )
        .expect("the start opens")
        .blocking_wait()
        .expect("the start answers");
    assert!(
        matches!(outcome, RegionScriptOutcome::Started { .. }),
        "the script did not start: {outcome:?}"
    );
    rx
}

/// The run: the frame over the recording's five prims and the fixture script
/// started on its listener.
fn listens_run(recording: &Listens) -> (TerrainFrame, mpsc::Receiver<RegionNote>) {
    let mut groups: Vec<ObjectGroup> = Vec::new();
    for prim in std::iter::once(&recording.listener).chain(recording.speakers.iter()) {
        let stored_item = prim.key == recording.listener.key;
        groups.push(listens_group(prim, stored_item));
    }
    let frame = listens_frame(&listens_ini(recording), groups);
    let rx = listens_start(
        &frame,
        &listens_run_lsl(),
        recording.listener.key,
        LISTENS_LISTENER_SCRIPT,
    );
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

/// Those lines read as the four arguments the pin posted, in the order the sink
/// carried them. The reporting line every run's script gives its `listen` handler
/// is `channel|name|key|message` and nothing else, so a line that does not split
/// into four is a script that ran something other than the report.
fn listens_reports(notes: &[RegionNote]) -> Vec<ListensHeard> {
    listens_says(notes)
        .iter()
        .map(|line| {
            let parts: Vec<&str> = line.split('|').collect();
            assert_eq!(
                parts.len(),
                4,
                "the listener said {line:?}, which is not the reported shape"
            );
            ListensHeard {
                channel: listens_number("the listener's report", parts[0]),
                name: parts[1].to_owned(),
                key: parts[2].to_owned(),
                message: parts[3].to_owned(),
            }
        })
        .collect()
}

/// Those lines read as the sixth run's five fields, in the order the sink
/// carried them. Its reporting line is `channel|name|key|units|tail` and nothing
/// else, so a line that does not split into five is a script that ran something
/// other than the report; the tail is the only field that may hold a character
/// the report's own cut would not carry, and it holds at most four code units.
fn listens_wide_reports(notes: &[RegionNote]) -> Vec<ListensWide> {
    listens_says(notes)
        .iter()
        .map(|line| {
            let parts: Vec<&str> = line.split('|').collect();
            assert_eq!(
                parts.len(),
                5,
                "the listener said {line:?}, which is not the wide reported shape"
            );
            ListensWide {
                channel: listens_number("wide report", parts[0]),
                name: parts[1].to_owned(),
                key: parts[2].to_owned(),
                units: listens_number("wide report", parts[3]),
                tail: parts[4].to_owned(),
            }
        })
        .collect()
}

/// The recording's eleven chats — ten through the region's own say door and the
/// fixture script's own self-say — and the five the pin posted, read off what
/// the listener said back.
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

/// An avatar's words through the door `ChatFromViewer` reaches, on channel 0 and
/// on a private channel, answered by a real script on the frame's thread. The
/// pin raises the script engine's event before it serves the avatars
/// (`ChatModule.OnChatFromClient` 164 ahead of the channel return at 167 at
/// Pin10), so a listen hears an avatar on every channel; and the range is
/// measured from the position the pin reads off the scene agent
/// (`LLClientView.cs` 9078 at Pin10), which on Ferroan is the presence.
///
/// The recording carries no avatar speaker — every speaker it places is a prim —
/// so the three lines and the script are this run's own and the fixture's four
/// registrations are not. What the file does carry is used as it carries it: the
/// listener, the two positions, the two keys, and the say range its own `ranges`
/// line makes the exact one fall outside.
#[test]
fn an_avatars_words_reach_a_listen_on_zero_and_on_a_private_channel() {
    let recording = listens_recording();
    let listener = &recording.listener;
    let inside = listens_speaker(&recording, "Inside");
    let edge = listens_speaker(&recording, "Edge");

    // The file's own pair is the range discriminator, read out of the file and
    // not typed beside it: one speaker inside the say range and one at the exact
    // range, which the pin's `>=` at 557 puts outside it.
    let say_sq = (recording.ranges.1 * recording.ranges.1) as f32;
    assert!(
        listens_squared(listener.at, inside.at) < say_sq,
        "the file's {} speaker is not inside the say range its own row witnesses",
        inside.name
    );
    assert!(
        listens_squared(listener.at, edge.at) >= say_sq,
        "the file's {} speaker is not outside the say range its own row witnesses",
        edge.name
    );

    let frame = listens_frame(
        &listens_ini(&recording),
        vec![listens_group(listener, true)],
    );
    let rx = listens_start(
        &frame,
        LISTENS_AVATAR_LSL,
        listener.key,
        LISTENS_LISTENER_SCRIPT,
    );

    let near = Uuid::from_u128(LISTENS_NEAR);
    let far = Uuid::from_u128(LISTENS_FAR);
    let unseated = Uuid::from_u128(LISTENS_UNSEATED);
    for (agent, prim) in [(near, inside), (far, edge)] {
        let pose = pose_at(prim.at);
        login(&frame, agent, pose);
        frame
            .arrive(agent, pose, EAST)
            .expect("the arrival opens")
            .blocking_wait()
            .expect("the arrival answers");
    }

    // The pose the range is measured from is the presence's, so it is read back
    // before any line is spoken: an avatar the frame moved would make the two
    // rows below come out the wrong way and this is where that would show.
    for (agent, prim) in [(near, inside), (far, edge)] {
        assert_eq!(
            read(&frame, agent).position,
            prim.at,
            "the avatar seated at the file's {} position is not there",
            prim.name
        );
    }

    // The line from an agent the scene holds no presence for. The pin refuses
    // the avatars once the seat is gone and serves the listens off the position
    // the line carries, while Ferroan's presence is that agent, so this side
    // refuses the whole line fail-closed and answers the fan-out with the seated
    // alone — the same refusal read from both halves.
    let places = frame
        .viewer_chat(
            crate::chat::ViewerChat {
                speaker: unseated,
                name: "Nobody".to_owned(),
                kind: CHAT_SAY,
                channel: 0,
                message: "no presence".to_owned(),
            },
            &[near, far, unseated],
        )
        .expect("the door answers")
        .blocking_wait()
        .expect("the door runs");
    assert_eq!(
        places.len(),
        2,
        "the fan-out answered an agent the scene holds no presence for"
    );

    // The three lines that have a speaker: channel 0, a private channel, and the
    // private channel from the avatar the say range puts outside it.
    for (speaker, prim, channel, message) in [
        (near, inside, 0, "on zero"),
        (near, inside, 5, "on five"),
        (far, edge, 5, "out of range"),
    ] {
        frame
            .viewer_chat(
                crate::chat::ViewerChat {
                    speaker,
                    name: prim.name.clone(),
                    kind: CHAT_SAY,
                    channel,
                    message: message.to_owned(),
                },
                &[near, far],
            )
            .expect("the door answers")
            .blocking_wait()
            .expect("the door runs");
    }

    let notes = listens_notes(&rx);
    let got = listens_reports(&notes);
    assert_eq!(
        got,
        vec![
            ListensHeard {
                channel: 0,
                name: inside.name.clone(),
                key: inside.key.to_string(),
                message: "on zero".to_owned(),
            },
            ListensHeard {
                channel: 5,
                name: inside.name.clone(),
                key: inside.key.to_string(),
                message: "on five".to_owned(),
            },
        ],
        "the listens an avatar's words posted are not the ones the pin's chain \
         would post, out of the {} notes the run made",
        notes.len()
    );
}

/// An addressed line spoken by a second real script and heard by the file's own
/// listener: the one link of the chain the other two runs cannot reach, because
/// an avatar's line is never addressed (`PhloxEngine.DeliverSceneChat` at
/// `PhloxEngine.cs` 1048) and the file carries no addressed chat at all.
///
/// What it witnesses is the host resolver. The pin resolves a registration's
/// host per delivery (`PhloxListenManager.cs` 544-556 at Pin10) and
/// `DestIdMatches` (589-596) admits the destination prim itself, or an
/// attachment whose `OwnerID` is the destination avatar; the frame's resolver
/// reads both facts off the stored scene. The run registers the listener on two
/// of the file's own channels and the speaker addresses one line to each: to the
/// listener on the first, which the destination admits, and to the file's `Named`
/// speaker on the second, which it does not. A resolver that answered nothing
/// for a part would refuse both lines and leave the first assertion below empty,
/// and a chain that dropped the destination filter would hear the second as well.
///
/// The channels are the file's own — its first two listened channels, read out of
/// its `listen` rows and not typed beside them — and the two destinations are the
/// file's listener and its `Named` speaker. The two lines and the two scripts are
/// this run's own: the recording's `Other` speaker speaks on two of the same
/// channels and posts nothing on either, because those rows are the filters'
/// witness and not an address.
#[test]
fn an_addressed_line_reaches_the_listen_whose_host_is_the_destination() {
    let recording = listens_recording();
    let listener = &recording.listener;
    let speaking = listens_speaker(&recording, "Other");
    let named = listens_speaker(&recording, "Named");

    // The file's first two listened channels, in the order its rows give them,
    // so neither line below is on a channel the file never listened on.
    let mut channels: Vec<i32> = Vec::new();
    for row in &recording.heard {
        if !channels.contains(&row.channel) {
            channels.push(row.channel);
        }
    }
    assert!(
        channels.len() >= 2,
        "the file listens on {} distinct channel(s) and the run needs two",
        channels.len()
    );
    let (addressed, past) = (channels[0], channels[1]);

    let frame = listens_frame(
        &listens_ini(&recording),
        vec![
            listens_scripted_group(listener, Some(LISTENS_LISTENER_SCRIPT)),
            listens_scripted_group(speaking, Some(LISTENS_SPEAKING_SCRIPT)),
            listens_scripted_group(named, None),
        ],
    );

    // The listener registers on both channels and reports what it hears. Its
    // start is answered before the speaker's opens, so both registrations are in
    // the store when the first addressed line is spoken.
    let rx = listens_start(
        &frame,
        &format!(
            r#"default
{{
    state_entry()
    {{
        llListen({addressed}, "", NULL_KEY, "");
        llListen({past}, "", NULL_KEY, "");
    }}
    listen(integer channel, string name, key id, string message)
    {{
        llSay(0, (string)channel + "|" + name + "|" + (string)id + "|" + message);
    }}
}}
"#
        ),
        listener.key,
        LISTENS_LISTENER_SCRIPT,
    );

    // The speaker addresses one line to the listener and one past it. Both are
    // spoken from its own `state_entry`, and the line past it is the one that
    // says whether the destination is the filter or the resolver is.
    let to_listener = listener.key.to_string();
    let to_named = named.key.to_string();
    listens_start(
        &frame,
        &format!(
            r#"default
{{
    state_entry()
    {{
        llRegionSayTo((key)"{to_listener}", {addressed}, "to the listener");
        llRegionSayTo((key)"{to_named}", {past}, "past the listener");
    }}
}}
"#
        ),
        speaking.key,
        LISTENS_SPEAKING_SCRIPT,
    );

    let notes = listens_notes(&rx);
    let got = listens_reports(&notes);
    assert_eq!(
        got,
        vec![ListensHeard {
            channel: addressed,
            name: speaking.name.clone(),
            key: speaking.key.to_string(),
            message: "to the listener".to_owned(),
        }],
        "the listens an addressed line posted are not the ones the pin's chain \
         would post, out of the {} notes the run made",
        notes.len()
    );
}

/// A region say through the frame's own `llRegionSay` arm, the one chat door
/// whose listen delivery no recording in this crate carries. The chat half of
/// that arm is witnessed at the sink by Q365's own case, and the store behind it
/// by `ferroan-scripting`'s region case over a hand-built `Chat`; neither
/// reaches through the arm, so a call the arm stopped making would leave both
/// green. This run is the one that reddens.
///
/// The speaker is the file's own `Other` prim and the channel one of the
/// channels its `listen` rows name, so neither is invented here. A region chat
/// reaches the whole region — the pin gives it positive infinity
/// (`PhloxListenManager.cs` 506-507 at Pin10) and the manager answers it with no
/// distance test — so the distance is not what this run turns on. What it turns
/// on is the arm handing the line to the store at all, and the four arguments
/// the pin posts when it does: the channel, the speaker's name, the speaker's
/// key as canonical text and the message, read back out of what the listener
/// said.
#[test]
fn a_region_say_reaches_the_listen_through_the_frames_own_arm() {
    let recording = listens_recording();
    let listener = &recording.listener;
    let speaking = listens_speaker(&recording, "Other");

    // A channel the file's own `listen` rows name and 0 is not, because
    // `llRegionSay` refuses 0 as a `ShoutError` before it builds any line, and
    // the frame answers that refusal with a shout and no chat: a run on 0 would
    // fail on the refusal and witness nothing of the arm.
    let channel = recording
        .heard
        .iter()
        .map(|row| row.channel)
        .find(|heard| *heard != 0)
        .expect(
            "every channel the file's listen rows name is 0, and the run needs one that is not",
        );

    let frame = listens_frame(
        &listens_ini(&recording),
        vec![
            listens_scripted_group(listener, Some(LISTENS_LISTENER_SCRIPT)),
            listens_scripted_group(speaking, Some(LISTENS_SPEAKING_SCRIPT)),
        ],
    );

    // The listener registers on that channel alone and reports what it hears, as
    // the other runs' scripts do. Its start is answered before the speaker's
    // opens, so the registration is in the store when the line is spoken.
    let rx = listens_start(
        &frame,
        &format!(
            r#"default
{{
    state_entry()
    {{
        llListen({channel}, "", NULL_KEY, "");
    }}
    listen(integer channel, string name, key id, string message)
    {{
        llSay(0, (string)channel + "|" + name + "|" + (string)id + "|" + message);
    }}
}}
"#
        ),
        listener.key,
        LISTENS_LISTENER_SCRIPT,
    );

    listens_start(
        &frame,
        &format!(
            r#"default
{{
    state_entry()
    {{
        llRegionSay({channel}, "the region spoke");
    }}
}}
"#
        ),
        speaking.key,
        LISTENS_SPEAKING_SCRIPT,
    );

    let notes = listens_notes(&rx);
    assert_eq!(
        listens_reports(&notes),
        vec![ListensHeard {
            channel,
            name: speaking.name.clone(),
            key: speaking.key.to_string(),
            message: "the region spoke".to_owned(),
        }],
        "the listens a region say posted are not the ones the pin's chain would \
         post, out of the {} notes the run made",
        notes.len()
    );
}

/// The NPC's words through the region's own NPC door, which no recording carries
/// a row of: `NPCModule.Say` (294-312 at Pin10) reaches `NPCAvatar.Say`
/// (`NPCAvatar.cs` 143-146), which calls `NPCAvatar.SendOnChatFromClient`
/// (255-278) and raises `OnChatFromClient` (277). The line the frame gives the
/// store carries the NPC's name, its agent id, its presence's position and the
/// trimmed text. What a match then posts is the channel, that name, that id and
/// the message (`PhloxListenManager.PostListenEvent` 751-778), and the run reads
/// all four back out of what the listener said, so a door that named the wrong
/// speaker or keyed the wrong id fails here and not only in the manager.
///
/// The middle line is past the one bound the pin does not have. The store's text
/// bound is `script.listen-text-bytes` at 3072 UTF-8 bytes and the posted
/// event's cap is that same number — `POST_MESSAGE_BYTES` is `LISTEN_TEXT_BYTES`,
/// tied at compile time in `events.rs` — so a line one byte past it is refused
/// before the channel walk and the listener hears nothing. The post used to carry
/// `CapChatBytes`'s 1024 beside it and dropped every line between the two, which
/// the pin delivers whole; `a_wide_region_say_reaches_the_listen_through_the_post`
/// hears those. The cap is pinned where it lives, by
/// `an_oversize_listen_post_is_refused_before_it_is_queued` in
/// `ferroan-scripting`'s `thread.rs`; what this run adds is that the region's own
/// path refuses the line and the silence is the bound's and not a path that
/// stopped, which the two short lines either side of it hold open.
#[test]
fn an_npcs_words_reach_a_listen_and_one_past_the_text_bound_reaches_none() {
    let recording = listens_recording();
    let listener = &recording.listener;
    let channel = recording
        .heard
        .iter()
        .map(|row| row.channel)
        .find(|heard| *heard != 0)
        .expect(
            "every channel the file's listen rows name is 0, and the run needs one that is not",
        );

    let frame = listens_frame(
        &listens_ini(&recording),
        vec![listens_scripted_group(
            listener,
            Some(LISTENS_LISTENER_SCRIPT),
        )],
    );
    // The shipped `[NPC]` section, installed by hand: this ini carries none, and
    // a region with no such section holds no `INPCModule` and so has no create
    // path at all (`NPCModule.cs` 78-82).
    frame
        .set_npc_config(crate::npc::NpcModuleConfig::default())
        .expect("the frame is running")
        .blocking_wait()
        .expect("the module installs");

    frame
        .create_npc(crate::npc::NpcCreate {
            agent_id: Some(Uuid::from_u128(LISTENS_NPC)),
            first_name: LISTENS_NPC_FIRST.to_owned(),
            last_name: LISTENS_NPC_LAST.to_owned(),
            // A metre off the listener and inside the say range the file's own
            // `ranges` line gives, so the distance is not what the run turns on.
            position: [listener.at[0] + 1.0, listener.at[1], listener.at[2]],
            owner: Uuid::from_u128(LISTENS_OWNER),
            sense_as_agent: true,
            group_title: "- NPC -".to_owned(),
            group_id: Uuid::from_u128(LISTENS_NPC_GROUP),
            appearance: crate::npc::NpcAppearance {
                outfit: Default::default(),
                visual_params: vec![9, 8, 7],
                texture: vec![6, 5],
                height: 1.85,
                hover: 0.25,
            },
        })
        .expect("the create is admitted")
        .blocking_wait()
        .expect("the create answers")
        .expect("the npc is held");

    let rx = listens_start(
        &frame,
        &format!(
            r#"default
{{
    state_entry()
    {{
        llListen({channel}, "", NULL_KEY, "");
    }}
    listen(integer channel, string name, key id, string message)
    {{
        llSay(0, (string)channel + "|" + name + "|" + (string)id + "|" + message);
    }}
}}
"#
        ),
        listener.key,
        LISTENS_LISTENER_SCRIPT,
    );

    // One byte past the store's text bound, which is the post's: the two are one
    // number, so the middle line is refused before the channel walk and the
    // silence below is the bound's and not a post's. The line used to be one byte
    // past the post cap and well under the bound, and the window between the two
    // is what the old cap dropped.
    let past_the_text = ferroan_scripting::LISTEN_TEXT_BYTES + 1;

    let speak = |text: &str| {
        let verdict = frame
            .npc_say_channel(Uuid::from_u128(LISTENS_NPC), channel, text)
            .expect("the door answers")
            .blocking_wait()
            .expect("the door replies");
        assert!(
            matches!(
                verdict,
                crate::npc::NpcChatVerdict::Raised(crate::npc::NpcChatRaised::Line(_))
            ),
            "the door answered {verdict:?}, so the line never reached the store"
        );
    };
    speak("the npc spoke");
    speak(&"c".repeat(past_the_text));
    speak("the npc spoke again");

    let notes = listens_notes(&rx);
    let name = format!("{LISTENS_NPC_FIRST} {LISTENS_NPC_LAST}");
    let key = Uuid::from_u128(LISTENS_NPC).to_string();
    assert_eq!(
        listens_reports(&notes),
        vec![
            ListensHeard {
                channel,
                name: name.clone(),
                key: key.clone(),
                message: "the npc spoke".to_owned(),
            },
            ListensHeard {
                channel,
                name,
                key,
                message: "the npc spoke again".to_owned(),
            },
        ],
        "the listens the NPC's door posted are not the ones the pin's chain would \
         post, and the line past the text bound should have posted none, out of the {} \
         notes the run made",
        notes.len()
    );
}

/// The two legal `llRegionSay` lines wider than the object-chat cut, through the
/// frame's own region-say arm and through the post that carries them to a
/// listening script.
///
/// `fixtures/script-oracle/region-say-owner-say.txt`'s `regioncut` section is the
/// evidence and this run reproduces two of its cases: `cut emoji-fit in 1026 out
/// 1026` (line 34) is 1022 ASCII characters and one supplementary character —
/// 1024 UTF-16 code units, which `CapCharacters` (`LSLSystemAPI.cs` 1585-1591 at
/// Pin10) keeps whole, and 1026 UTF-8 bytes — and its `heard` row (line 39)
/// carries all 1026 bytes into `RsoCutListener`'s `listen` on channel 8, because
/// on a channel that is neither 0 nor `DEBUG_CHANNEL` the listen *is* the whole
/// delivery (`ChatModule.cs` 192) and `PostListenEvent` bounds no message and
/// copies the text as it stands (`PhloxListenManager.cs` 751-778). The second
/// line is the densest a cut of 1024 code units can leave: 1024 three-byte units
/// is 3072 bytes, which is the width `script.listen-text-bytes` is grounded on.
///
/// What the run turns on is the bound between that cut and the handler. The
/// store admits a line to `LISTEN_TEXT_BYTES` and the posted event's cap is that
/// same number, so both lines cross. The post's cap used to be `CapChatBytes`'s
/// 1024 — an outbound cut on `llSay` (`LSLSystemAPI.cs` 1570-1582), not a bound on
/// what a script hears — and it dropped both, which is the defect this run is the
/// witness against; `an_npcs_words_reach_a_listen_and_one_past_the_text_bound_
/// reaches_none` covers the line past the bound and this covers the two the pin
/// delivers.
///
/// The listener reports the message's unit count and its last four units and not
/// the message itself, because `llSay` cuts what it says at 1024 bytes and a
/// report of a 3072-byte line cannot be read back through it: a whole line is 1024
/// units, where a 1024-byte cut leaves 341 of the dense one and 1022 of the
/// emoji-fit one, and the tail is present in neither.
#[test]
fn a_wide_region_say_reaches_the_listen_through_the_post() {
    let recording = listens_recording();
    let listener = &recording.listener;
    let speaking = listens_speaker(&recording, "Other");

    // As the fourth run's: a channel the file's own `listen` rows name and 0 is
    // not, because `llRegionSay` refuses 0 as a `ShoutError` before it builds any
    // line, and a run on 0 would fail on the refusal and witness nothing.
    let channel = recording
        .heard
        .iter()
        .map(|row| row.channel)
        .find(|heard| *heard != 0)
        .expect(
            "every channel the file's listen rows name is 0, and the run needs one that is not",
        );

    let frame = listens_frame(
        &listens_ini(&recording),
        vec![
            listens_scripted_group(listener, Some(LISTENS_LISTENER_SCRIPT)),
            listens_scripted_group(speaking, Some(LISTENS_SPEAKING_SCRIPT)),
        ],
    );

    // The listener registers on that channel alone, as the fourth run's does, and
    // reports the four posted arguments plus the two numbers that carry the
    // message's width.
    let rx = listens_start(
        &frame,
        &format!(
            r#"default
{{
    state_entry()
    {{
        llListen({channel}, "", NULL_KEY, "");
    }}
    listen(integer channel, string name, key id, string message)
    {{
        llSay(0, (string)channel + "|" + name + "|" + (string)id + "|" + (string)llStringLength(message) + "|" + llGetSubString(message, {LISTENS_TAIL_FROM}, {LISTENS_TAIL_TO}));
    }}
}}
"#,
            channel = channel,
            LISTENS_TAIL_FROM = LISTENS_TAIL_FROM,
            LISTENS_TAIL_TO = LISTENS_TAIL_TO,
        ),
        listener.key,
        LISTENS_LISTENER_SCRIPT,
    );

    // The two wide lines, each built in the script the way the pin's own script
    // builds it: 1022 appended characters and the supplementary one, then four
    // units appended 256 times. Both are built by a loop rather than written as a
    // literal because a literal of that width in this file would be unreadable and
    // would carry the same characters a reader cannot see.
    listens_start(
        &frame,
        &format!(
            r#"default
{{
    state_entry()
    {{
        integer i = 0;
        string fill = "";
        string wide = "";
        for (i = 0; i < {LISTENS_FIT_FILL}; i++)
        {{
            fill += "a";
        }}
        llRegionSay({channel}, fill + "{fit}");
        for (i = 0; i < {LISTENS_DENSE_COPIES}; i++)
        {{
            wide += "{dense}";
        }}
        llRegionSay({channel}, wide);
    }}
}}
"#,
            channel = channel,
            LISTENS_FIT_FILL = LISTENS_FIT_FILL,
            LISTENS_DENSE_COPIES = LISTENS_DENSE_COPIES,
            fit = LISTENS_FIT_CHARACTER,
            dense = LISTENS_DENSE_UNITS,
        ),
        speaking.key,
        LISTENS_SPEAKING_SCRIPT,
    );

    // The two lines the script builds, in Rust, so the rows below are grounded on
    // their shape and not typed beside it.
    let fit = format!(
        "{}{LISTENS_FIT_CHARACTER}",
        "a".repeat(LISTENS_FIT_FILL as usize)
    );
    assert_eq!(
        fit.len(),
        1026,
        "the emoji-fit line is {} bytes, and the recording's `cut emoji-fit` case is \
         1026 in and 1026 out",
        fit.len()
    );
    assert_eq!(
        fit.encode_utf16().count(),
        1024,
        "the emoji-fit line is {} code units, and the cut leaves 1024 whole",
        fit.encode_utf16().count()
    );
    let dense = LISTENS_DENSE_UNITS.repeat(LISTENS_DENSE_COPIES as usize);
    assert_eq!(
        dense.len(),
        ferroan_scripting::LISTEN_TEXT_BYTES,
        "the densest line is {} bytes and the delivered-text bound is {}",
        dense.len(),
        ferroan_scripting::LISTEN_TEXT_BYTES
    );
    assert_eq!(
        dense.encode_utf16().count(),
        ferroan_scripting::LISTEN_TEXT_BYTES / 3,
        "the densest line is not three UTF-8 bytes to the code unit"
    );
    assert!(
        fit.len() > 1024 && dense.len() > 1024,
        "neither line is wider than the object-chat cut the old post cap sat at, \
         so the run would witness nothing of it"
    );

    let notes = listens_notes(&rx);
    let name = speaking.name.clone();
    let key = speaking.key.to_string();
    let (fit_units, fit_tail) = listens_width(&fit);
    let (dense_units, dense_tail) = listens_width(&dense);
    assert_ne!(
        fit_tail, dense_tail,
        "the two lines end the same way, so the tail field tells a whole line from a \
         cut one for only one of them"
    );
    assert_eq!(
        listens_wide_reports(&notes),
        vec![
            ListensWide {
                channel,
                name: name.clone(),
                key: key.clone(),
                units: fit_units,
                tail: fit_tail,
            },
            ListensWide {
                channel,
                name,
                key,
                units: dense_units,
                tail: dense_tail,
            },
        ],
        "the two wide lines the pin delivers whole are not the two the run's \
         listener heard, out of the {} notes the run made",
        notes.len()
    );
}

/// The two numbers the wide report carries, read off the line the way the pin's
/// two string bodies read it: `llStringLength` is `str?.Length ?? 0`
/// (`LSLSystemAPI.cs` 15568 at Pin10), the UTF-16 unit count, and
/// `llGetSubString(message, 1020, 1023)` (15588-15601) is the pin's range rule
/// over those units — an end past the string clamps to its length and a start at
/// or past the end answers the empty string, which is what a line shorter than
/// 1024 units gives.
fn listens_width(line: &str) -> (i32, String) {
    let units = line.encode_utf16().collect::<Vec<u16>>();
    let from = LISTENS_TAIL_FROM.min(units.len() as i32);
    let to = (LISTENS_TAIL_TO + 1).min(units.len() as i32);
    let tail = if from >= to {
        String::new()
    } else {
        String::from_utf16_lossy(&units[from as usize..to as usize])
    };
    (units.len() as i32, tail)
}

/// The two type bytes no script route produces and only an avatar's packet
/// carries, through the frame's own viewer door: `DebugChannel`, heard at say
/// range and not at its own, and `Direct` with no destination, which is
/// unaddressed and reaches the whole region.
///
/// `PhloxEngine.OnChatFromClient` 1048 at Pin10 delivers a viewer's chat with
/// `UUID.Zero` as the destination and the packet's own type byte, and the engine
/// hears that line through `TriggerOnChatFromClient` (`ChatModule.cs` 164 at
/// Pin10), ahead of `DeliverChatToAvatars`' rewrite of the shared message on
/// `DEBUG_CHANNEL` (212) — so the type the manager is handed from that door is
/// the byte the packet carried and not one the chat module chose. Two of those
/// bytes have no script route beside them: a Ferroan script's line carries the
/// type it spoke (`ferroan-scene`'s `build_chat` and `spoken_line` take whisper,
/// say, shout, region, direct and owner, and `object_chat_packet`'s rewrite is
/// the viewer packet's alone), so both arms are reached from a region only
/// through an avatar's packet.
///
/// `DebugChannel` is heard at say range and not at its own, the pin's
/// `SpokenType ?? ChatTypeEnum.Say` (497-498) with the field null on this route.
/// The file's own `Inside` and `Edge` speakers are the avatars and their own
/// distance pair is the discriminator, read out of the file as the second run
/// reads it: the inside speaker hears the line and the edge speaker, which the
/// say range's `>=` at 557 puts outside, does not. That pair is what tells the
/// say arm from the region arm, a rewrite to `Region` hearing the edge too, and
/// `ferroan-scripting`'s `a_debug_channel_line_is_heard_at_say_range` holds the
/// same claim over four distances beside the switch.
///
/// `Direct` with no destination is unaddressed rather than refused: the type's
/// range is positive infinity (506-507) and the pin's host block runs only for a
/// ranged chat or a non-zero destination (540), so with both false the walk
/// skips it and posts the event to every listen on the channel (581). The edge
/// speaker is the witness again — it is outside the say range, so a line answered
/// at say range refuses it and a region-wide one hears it. `llRegionSayTo` never
/// produces that line, the pin refusing a key that does not parse or is
/// `NULL_KEY` before the call (`LSLSystemAPI.cs` 1649 at Pin10), but a packet's
/// type byte is the viewer's to send.
#[test]
fn a_packet_type_byte_reaches_the_listen_the_pin_gives_it() {
    let recording = listens_recording();
    let listener = &recording.listener;
    let inside = listens_speaker(&recording, "Inside");
    let edge = listens_speaker(&recording, "Edge");

    // The file's own pair is the range discriminator, as the second run reads
    // it: one speaker inside the say range and one at the exact range, which the
    // pin's `>=` at 557 puts outside it.
    let say_sq = (recording.ranges.1 * recording.ranges.1) as f32;
    assert!(
        listens_squared(listener.at, inside.at) < say_sq,
        "the file's {} speaker is not inside the say range this run turns on",
        inside.name
    );
    assert!(
        listens_squared(listener.at, edge.at) >= say_sq,
        "the file's {} speaker is not outside the say range this run turns on",
        edge.name
    );

    let frame = listens_frame(
        &listens_ini(&recording),
        vec![listens_group(listener, true)],
    );
    // The second run's script: it registers on channel 0 and on a private
    // channel and reports the four posted arguments, which is the shape
    // `listens_reports` reads.
    let rx = listens_start(
        &frame,
        LISTENS_AVATAR_LSL,
        listener.key,
        LISTENS_LISTENER_SCRIPT,
    );

    let near = Uuid::from_u128(LISTENS_NEAR);
    let far = Uuid::from_u128(LISTENS_FAR);
    for (agent, prim) in [(near, inside), (far, edge)] {
        let pose = pose_at(prim.at);
        login(&frame, agent, pose);
        frame
            .arrive(agent, pose, EAST)
            .expect("the arrival opens")
            .blocking_wait()
            .expect("the arrival answers");
    }

    // Three lines on the private channel the fixture's own script registers: the
    // debug byte from inside the say range, the same byte from the speaker the
    // range puts outside it, and the direct byte from that speaker with no
    // destination — which is what the viewer door always passes, `UUID.Zero` at
    // `PhloxEngine.cs` 1048.
    for (speaker, prim, kind, message) in [
        (near, inside, CHAT_DEBUG_CHANNEL, "debug from inside"),
        (far, edge, CHAT_DEBUG_CHANNEL, "debug from the edge"),
        (far, edge, CHAT_DIRECT, "direct from the edge"),
    ] {
        frame
            .viewer_chat(
                crate::chat::ViewerChat {
                    speaker,
                    name: prim.name.clone(),
                    kind,
                    channel: 5,
                    message: message.to_owned(),
                },
                &[near, far],
            )
            .expect("the door answers")
            .blocking_wait()
            .expect("the door runs");
    }

    let notes = listens_notes(&rx);
    assert_eq!(
        listens_reports(&notes),
        vec![
            ListensHeard {
                channel: 5,
                name: inside.name.clone(),
                key: inside.key.to_string(),
                message: "debug from inside".to_owned(),
            },
            ListensHeard {
                channel: 5,
                name: edge.name.clone(),
                key: edge.key.to_string(),
                message: "direct from the edge".to_owned(),
            },
        ],
        "the listener did not hear the two lines the pin's chain posts for these \
         type bytes, and heard the debug byte from the speaker the say range puts \
         outside it, out of the {} notes the run made",
        notes.len()
    );
}

/// A speaker whose stored part name is past the viewer's name field, and the
/// listener that hears it whole: the name half of the post's bound, and the half
/// of the same line the client's deleted case used to assert beside the packet's.
///
/// The pin bounds no name on the listen path. `HostSimChat` passes `m_host.Name`
/// to `Scene.SimChat` uncapped (`LSLSystemAPI.cs` 670-683 at Pin10) and
/// `PostListenEvent` copies it into the event as `name ?? string.Empty`
/// (`PhloxListenManager.cs` 751-789, the argument at 765), so a part named past
/// 255 bytes is delivered to every listen on the channel while the viewer's
/// packet field for the same line is cut to 254 by `osUTF8Getbytes`
/// (`Util.cs` 2993). That cut is Q364's and is witnessed at the sink; what this
/// run adds is the other half of the same line.
///
/// The post used to refuse it. The store bounds a delivered speaker name and a
/// message together, once and before the copies, at
/// `ferroan_scripting::LISTEN_TEXT_BYTES` (`crates/ferroan-scripting/src/listens.rs`),
/// so the match admitted the line — and `POST_NAME_BYTES`'s 255 then refused the
/// name at the post under `script.chat-name`, the frame logged the refusal and
/// the listener heard nothing where the pin delivers. `POST_LISTEN_NAME_BYTES` is
/// now that same delivered-text bound, tied to it at compile time in `events.rs`,
/// the engine head carries it as `FERROAN_EXECUTOR_POST_NAME_BYTES` and refuses a
/// longer name at the shim, and a refusal reports `script.listen-text-bytes` on
/// the `listen-post` route. So a name the match admits is not then dropped at the
/// engine, and the two numbers are one number rather than two that disagree.
///
/// The name is this run's own and not either recording's: no part in
/// `listens.txt` or `region-say-owner-say.txt` is named past 255 bytes. The
/// speaker is the file's own `Other` prim at its own key and position with that
/// name in place of its recorded one, so the line is the file's own region say on
/// the file's own channel and the name is the only thing the run invents.
#[test]
fn a_speaker_name_past_the_viewer_field_reaches_the_listen_whole() {
    let recording = listens_recording();
    let listener = &recording.listener;
    let speaking = listens_speaker(&recording, "Other");

    // A channel the file's own `listen` rows name and 0 is not, for the reason
    // the region-say run gives: `llRegionSay` refuses 0 as a `ShoutError` before
    // it builds any line, and the frame answers that refusal with a shout and no
    // chat.
    let channel = recording
        .heard
        .iter()
        .map(|row| row.channel)
        .find(|heard| *heard != 0)
        .expect(
            "every channel the file's listen rows name is 0, and the run needs one that is not",
        );

    // The file's own speaker, at its own key and position, under a name that
    // sits between the two bounds. Asserted on the numbers so a bound moving
    // onto either side of it reddens here and not only at the delivery below.
    let long_named = ListensPrim {
        name: "N".repeat(LISTENS_LONG_NAME_BYTES),
        key: speaking.key,
        at: speaking.at,
    };
    assert_eq!(
        long_named.name.len(),
        LISTENS_LONG_NAME_BYTES,
        "the name the run stages is not the number of bytes it claims"
    );
    assert!(
        long_named.name.len() > ferroan_scripting::POST_NAME_BYTES,
        "the staged name is inside the viewer's name field and witnesses nothing: \
         {} against {}",
        long_named.name.len(),
        ferroan_scripting::POST_NAME_BYTES
    );
    assert!(
        long_named.name.len() <= ferroan_scripting::LISTEN_TEXT_BYTES,
        "the staged name is past the store's delivered-text bound, which refuses it \
         before the match and witnesses nothing of the post: {} against {}",
        long_named.name.len(),
        ferroan_scripting::LISTEN_TEXT_BYTES
    );

    let frame = listens_frame(
        &listens_ini(&recording),
        vec![
            listens_scripted_group(listener, Some(LISTENS_LISTENER_SCRIPT)),
            listens_scripted_group(&long_named, Some(LISTENS_SPEAKING_SCRIPT)),
        ],
    );

    // The listener registers on that channel alone and reports what it hears, as
    // the other runs' scripts do. Its start is answered before the speaker's
    // opens, so the registration is in the store when the line is spoken.
    let rx = listens_start(
        &frame,
        &format!(
            r#"default
{{
    state_entry()
    {{
        llListen({channel}, "", NULL_KEY, "");
    }}
    listen(integer channel, string name, key id, string message)
    {{
        llSay(0, (string)channel + "|" + name + "|" + (string)id + "|" + message);
    }}
}}
"#
        ),
        listener.key,
        LISTENS_LISTENER_SCRIPT,
    );

    listens_start(
        &frame,
        &format!(
            r#"default
{{
    state_entry()
    {{
        llRegionSay({channel}, "the region spoke");
    }}
}}
"#
        ),
        long_named.key,
        LISTENS_SPEAKING_SCRIPT,
    );

    let notes = listens_notes(&rx);
    assert_eq!(
        listens_reports(&notes),
        vec![ListensHeard {
            channel,
            name: long_named.name.clone(),
            key: speaking.key.to_string(),
            message: "the region spoke".to_owned(),
        }],
        "the long-named speaker's region say did not reach the listen whole, which \
         is the post refusing a name the match admitted, out of the {} notes the \
         run made",
        notes.len()
    );
}
