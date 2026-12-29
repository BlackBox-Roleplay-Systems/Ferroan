// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

//! Q493's detected identity recording against the pin:
//! `fixtures/script-oracle/detected-identity.txt`, written by `tools/script-oracle`
//! from a real Phlox engine on the Tranquillity pin, replayed here on the
//! Ferroan frame through the region-start path — the entry the production
//! region start runs and the entry the bridge serves (D39: the frame owns the
//! answers, and the script thread blocks for each one while this frame thread
//! answers).
//!
//! The recording holds two sections and the row's cases between them: `touch`
//! (an avatar grabs the prim through the scene's own grab path, so the engine
//! builds the detect record itself) and `collision` (two colliders the scene
//! holds, posted through the region's own collision trigger, so one post
//! carries two records). Both sections' script reads the row's eight getters
//! three times — in a `state_entry` before any event has carried a detect
//! array, at the record the event posted, and then one index past the count —
//! so the row's past-the-count case rides inside both sections, and the
//! collision's second index is a second record and not a miss. The sensor-hit
//! case the row also names needs Q242's sensors and is pending;
//! docs/found/Q493.md says so.
//!
//! Every said line is compared byte for byte, and the input is the recording's
//! own detect records: the replay posts the records the pin posted through the
//! public post seam, the script thread publishes them where a drive hands the
//! event's head to its handler (`SharedRuntime::publish_detect`), and the frame
//! answers each of the eight calls from them and, for `llDetectedGroup` and
//! `llDetectedRezzer`, from the scene beside them. So a getter that read the
//! wrong field, answered the nil key where the pin answers a rezzer, compared
//! the wrong group or refused a session that published none, fails here by
//! name.
//!
//! Two things this replay does not carry, both recorded in docs/found/Q493.md;
//! the first is recorded in docs/decisions/ as
//! D-Q493-live-compare-awaits-the-production-detect-record-builder: no Ferroan
//! code builds a detect record from a presence or a physics body yet, so the
//! records posted are the pin's, read off the file, and the record line names
//! the eight fields this row reads and leaves the pose and touch fields at
//! [`DetectRecord::default`] — none of the eight reads them; and
//! `llDetectedDamage` answers the empty list because Ferroan posts neither
//! `on_damage` nor `final_damage`, which the recording's own damage triple of
//! zeroes shows is the gate and not the data.

use super::*;
use ferroan_scripting::{
    DETECT_TYPE_AGENT, DETECT_TYPE_PASSIVE, DetectRecord, DetectVars, ObjectEvent, ObjectPost,
    RegionNote, SessionId,
};
use std::sync::mpsc;

/// The pin the recording is of (REFERENCES.md, `OpenSim-Tranquillity`).
const IDENTITY_PIN: &str = "7dbaf74dd6d4c520d31875b7e37a31fade29323a";

/// The longest the replay waits for a sink note or a frame answer.
const IDENTITY_WAIT: Duration = Duration::from_secs(60);

/// The row's eight getters, so one read block is eight says and the recording's
/// first block is the region start's.
const IDENTITY_READS: usize = 8;

/// The recording's own ids, each asserted against the file and each held here
/// rather than read back out of it, for the reason `detect.rs`'s test module
/// gives: the recording's own lines are written by the one run, so comparing a
/// value against itself pins nothing.
const IDENTITY_TOUCHER: &str = "00000000-0000-0000-0000-000000007777";
const IDENTITY_HOST_TOUCH: &str = "00000000-0000-0000-0000-000000004931";
const IDENTITY_HOST_COLLIDE: &str = "00000000-0000-0000-0000-000000004932";
const IDENTITY_COLLIDER_CHILD: &str = "00000000-0000-0000-0000-000000004934";
const IDENTITY_HOST_OWNER: &str = "00000000-0000-0000-0000-000000002222";
const IDENTITY_OTHER_ROOT: &str = "00000000-0000-0000-0000-000000004935";
const IDENTITY_GROUP: &str = "00000000-0000-0000-0000-000000009991";
const IDENTITY_OTHER_GROUP: &str = "00000000-0000-0000-0000-000000009992";
const IDENTITY_REZZER: &str = "00000000-0000-0000-0000-000000009993";
const IDENTITY_OTHER_REZZER: &str = "00000000-0000-0000-0000-000000009994";
const IDENTITY_COLLIDER_OWNER: &str = "00000000-0000-0000-0000-000000009995";
const IDENTITY_OTHER_OWNER: &str = "00000000-0000-0000-0000-000000009996";
const IDENTITY_NIL: &str = "00000000-0000-0000-0000-000000000000";

/// The first collider's child part's own rezzer, which is not its linkset's.
/// The recording carries the linkset's, because the pin's body reads
/// `ParentGroup.RezzerID`; this is the value the set's own scene gives the
/// child, so a handler answering the part the record's key found answers this
/// and not the linkset's, and the two readings cannot both match. It is not a
/// line of the file, because no recorded field carries a part's own rezzer.
const IDENTITY_COLLIDER_CHILD_REZZER: &str = "00000000-0000-0000-0000-000000009997";

/// The collider linkset's root part. The recording never names it: its two
/// collider lines carry the child and the other box, and no getter reads a
/// root's uuid. But `parts_of` answers the child's linkset's rezzer from the
/// root part, so the replay's scene must hold one. The value is the replay's
/// own, numbered to continue the recording's series; it is not a line of the
/// file.
const IDENTITY_COLLIDER_ROOT: &str = "00000000-0000-0000-0000-000000004933";

/// The replay's own part and item uuids, which are not the recording's: the
/// replay builds its own scene and the recording's prim uuid is the harness's.
const IDENTITY_ROOT_UUID: u128 = 0x493_0001;
const IDENTITY_COLLIDE_ROOT: u128 = 0x493_0002;
const IDENTITY_ITEM: u128 = 0x493_0011;
const IDENTITY_COLLIDE_ITEM: u128 = 0x493_0012;

/// The recording's script, the one source both sections run.
const IDENTITY_LSL: &str =
    include_str!("../../../../../fixtures/script-oracle/detected-identity.lsl");

// ── The recording ────────────────────────────────────────────────────────────

/// One detect record of a section: its index in the posted array, and the eight
/// fields this row's getters read.
#[derive(Debug)]
struct IdentityRecord {
    index: usize,
    key: String,
    owner: String,
    group: String,
    kind: i32,
    link_number: i32,
    name: Vec<u8>,
    /// `DetectVariables`' own three (`DetectVariables.cs` 306-310): the amount,
    /// its type and the original, which a touch and a collision both leave at
    /// zero and which is what tells the empty list `llDetectedDamage` answers
    /// from a list of three zeroes.
    damage: [String; 3],
}

/// One collider the collision section posts, in the order the post carries them,
/// with the rezzer the pin's own lookup answers for its key.
#[derive(Debug)]
struct IdentityCollider {
    key: String,
    name: String,
    owner: String,
    group: String,
    link: i32,
    rezzer: String,
}

/// One recorded section: its says in order, its records in order, the prim it
/// ran on with its owner and the group `llDetectedGroup` compares against, the
/// colliders the scene's half of the row reads, and the two counts the harness
/// reports beside them — the events it ran and the detect array each posted.
#[derive(Debug)]
struct IdentitySection {
    name: String,
    host: String,
    host_owner: String,
    host_group: String,
    colliders: Vec<IdentityCollider>,
    says: Vec<Vec<u8>>,
    records: Vec<IdentityRecord>,
    queue: Option<usize>,
    /// The harness's own trace of the events it ran, in order, each marked
    /// `ran` or `dropped`: the section's first is the region start's and the
    /// second the event the post delivers.
    events: Vec<String>,
    /// The detect array each event posted, by event name: `None` for the
    /// region start's own, which carries none, and the record count for the
    /// section's event, which is the number the replay posts and compares.
    detects: Vec<(String, Option<usize>)>,
}

/// The parsed recording: its sections, every one of its header lines asserted
/// against the replay's own constants before it is handed on.
#[derive(Debug)]
struct IdentityRecording {
    sections: Vec<IdentitySection>,
}

/// The recording, parsed; its digest, its pin, its script hash and every
/// section's shape asserted.
fn identity_recording() -> IdentityRecording {
    let bytes = include_bytes!("../../../../../fixtures/script-oracle/detected-identity.txt");
    let digest = include_str!("../../../../../fixtures/script-oracle/detected-identity.sha256");
    let want = digest
        .trim()
        .trim_start_matches("SHA-256 (")
        .trim_end_matches(')');
    assert_eq!(
        identity_sha256(bytes),
        want,
        "the recording's digest does not cover it"
    );

    let text = String::from_utf8(bytes.to_vec()).expect("the recording is UTF-8");
    let mut pin = String::new();
    let mut engine = String::new();
    let mut script = String::new();
    let mut toucher = String::new();
    let mut sections: Vec<IdentitySection> = Vec::new();
    let mut current: Option<IdentitySection> = None;
    // Lines whose head this parser has no arm for. The recording's twelve kinds
    // are all of them, and a kind added to the set without an arm here would be
    // read by nothing: the says the comparison turns on come from the file, so
    // a dropped kind would shrink both sides and the comparison would still
    // pass. The count is asserted at the end.
    let mut unhandled = 0usize;

    for line in text.lines() {
        let words: Vec<&str> = line.split_whitespace().collect();
        let Some(head) = words.first().copied() else {
            continue;
        };
        match head {
            "pin" => pin = identity_word(&words, "pin").to_owned(),
            "engine" => engine = identity_word(&words, "engine").to_owned(),
            "script" => {
                assert_eq!(words.len(), 3, "a script line has extra words: {line}");
                assert_eq!(words[1], "identity", "the recording names another script");
                script = words[2].to_owned();
            }
            "toucher" => toucher = words[1].to_owned(),
            "section" => {
                assert_eq!(words.len(), 2, "a section line has extra words: {line}");
                if let Some(finished) = current.take() {
                    sections.push(finished);
                }
                current = Some(IdentitySection {
                    name: words[1].to_owned(),
                    host: String::new(),
                    host_owner: String::new(),
                    host_group: String::new(),
                    colliders: Vec::new(),
                    says: Vec::new(),
                    records: Vec::new(),
                    queue: None,
                    events: Vec::new(),
                    detects: Vec::new(),
                });
            }
            "prim" => {
                let section = current.as_mut().expect("a prim line outside a section");
                assert_eq!(
                    section.host_group, "",
                    "the {} section names two host groups",
                    section.name
                );
                assert_eq!(
                    section.host, "",
                    "the {} section names two host prims",
                    section.name
                );
                // prim <uuid> owner <id> at <x> <y> <z> host-group <uuid>
                // The position words are shape-checked and not carried: none of
                // the row's eight getters reads a position, and the recording's
                // says are the oracle for every answer.
                assert_eq!(words.len(), 10, "a prim line has extra words: {line}");
                assert_eq!(words[2], "owner", "a prim line's owner is missing: {line}");
                assert_eq!(words[4], "at", "a prim line's position is missing: {line}");
                assert_eq!(
                    words[8], "host-group",
                    "a prim line's group is missing: {line}"
                );
                section.host = words[1].to_owned();
                section.host_owner = words[3].to_owned();
                section.host_group = words[9].to_owned();
            }
            "collider" => {
                let section = current.as_mut().expect("a collider line outside a section");
                // collider <i> <uuid> name <name> owner <id> group <uuid>
                //      link <n> rezzer <uuid>
                assert_eq!(words.len(), 13, "a collider line has extra words: {line}");
                assert_eq!(
                    words[3], "name",
                    "a collider line's name is missing: {line}"
                );
                assert_eq!(
                    words[5], "owner",
                    "a collider line's owner is missing: {line}"
                );
                assert_eq!(
                    words[7], "group",
                    "a collider line's group is missing: {line}"
                );
                assert_eq!(
                    words[9], "link",
                    "a collider line's link is missing: {line}"
                );
                assert_eq!(
                    words[11], "rezzer",
                    "a collider line's rezzer is missing: {line}"
                );
                section.colliders.push(IdentityCollider {
                    key: words[2].to_owned(),
                    name: words[4].to_owned(),
                    owner: words[6].to_owned(),
                    group: words[8].to_owned(),
                    link: words[10]
                        .parse()
                        .expect("a collider's link number is an integer"),
                    rezzer: words[12].to_owned(),
                });
            }
            "said" => {
                assert_eq!(words.len(), 3, "a said line has extra words: {line}");
                assert_eq!(words[1], "0", "the recording says on another channel");
                let section = current.as_mut().expect("a said line outside a section");
                section.says.push(identity_hex(words[2], line));
            }
            "record" => {
                let section = current.as_mut().expect("a record line outside a section");
                section.records.push(identity_record(&words, line));
            }
            "event" => {
                assert_eq!(words.len(), 3, "an event line has extra words: {line}");
                assert!(
                    words[2] == "ran" || words[2] == "dropped",
                    "the harness ran an event to neither a run nor a drop: {line}"
                );
                let section = current.as_mut().expect("an event line outside a section");
                section.events.push(words[1].to_owned());
            }
            "detect" => {
                assert_eq!(words.len(), 3, "a detect line has extra words: {line}");
                let count = if words[2] == "null" {
                    None
                } else {
                    Some(words[2].parse().expect("a detect count is an integer"))
                };
                let section = current.as_mut().expect("a detect line outside a section");
                section.detects.push((words[1].to_owned(), count));
            }
            "queue" => {
                assert_eq!(words.len(), 2, "a queue line has extra words: {line}");
                let section = current.as_mut().expect("a queue line outside a section");
                section.queue = Some(words[1].parse().expect("a queue count is an integer"));
            }
            _ => unhandled += 1,
        }
    }

    assert_eq!(
        unhandled, 0,
        "the recording carries a line kind this replay has no arm for"
    );

    assert_eq!(
        pin, IDENTITY_PIN,
        "the recording is not of the project's pin"
    );
    assert_eq!(
        engine, "InWorldz.Phlox",
        "the recording ran on another engine"
    );
    assert_eq!(
        toucher, IDENTITY_TOUCHER,
        "the recording's toucher is not the one the replay touches with"
    );
    assert_eq!(
        script,
        identity_sha256(IDENTITY_LSL.as_bytes()),
        "the recording's script hash is not the script this replay runs"
    );
    if let Some(finished) = current.take() {
        sections.push(finished);
    }
    assert_eq!(
        sections.len(),
        2,
        "the recording holds another number of sections"
    );
    assert!(current.is_none(), "the recording ends inside a section");
    for section in &sections {
        assert!(
            !section.host.is_empty(),
            "the {} section names no host prim",
            section.name
        );
        assert!(
            !section.host_group.is_empty(),
            "the {} section names no host group",
            section.name
        );
    }
    IdentityRecording { sections }
}

/// One `record` line, in the set's own field order.
fn identity_record(words: &[&str], line: &str) -> IdentityRecord {
    // record <i> key <k> owner <o> group <g> type <t> linknum <n> name <hex>
    //      damage <a> <dt> <od>
    assert_eq!(words.len(), 18, "a record line has extra words: {line}");
    let mut field = 2;
    let mut word = |key: &str| -> String {
        assert_eq!(
            words[field], key,
            "a record line's field order moved: {line}"
        );
        field += 1;
        let value = words
            .get(field)
            .unwrap_or_else(|| panic!("record line {line} has no value"));
        field += 1;
        (*value).to_owned()
    };
    let index = words[1]
        .parse::<usize>()
        .expect("a record index is an integer");
    let key = word("key");
    let owner = word("owner");
    let group = word("group");
    let kind = word("type").parse().expect("a record's type is an integer");
    let link_number = word("linknum")
        .parse()
        .expect("a link number is an integer");
    let name = identity_hex(&word("name"), line);
    assert_eq!(
        words[field], "damage",
        "a record line's damage is missing: {line}"
    );
    field += 1;
    let damage = [
        words[field].to_owned(),
        words[field + 1].to_owned(),
        words[field + 2].to_owned(),
    ];
    field += 3;
    assert_eq!(
        field,
        words.len(),
        "a record line has words after the damage: {line}"
    );
    IdentityRecord {
        index,
        key,
        owner,
        group,
        kind,
        link_number,
        name,
        damage,
    }
}

/// The one word a `key value` line holds, with the line in the message.
fn identity_word<'a>(words: &[&'a str], key: &str) -> &'a str {
    let index = words
        .iter()
        .position(|word| *word == key)
        .unwrap_or_else(|| panic!("the line has no {key} word"));
    words
        .get(index + 1)
        .copied()
        .unwrap_or_else(|| panic!("the line's {key} has no value"))
}

/// A recorded hex token, decoded; a token that is not hex says which, and a
/// three-byte character in front of it cannot land the pairing inside one.
fn identity_hex(text: &str, line: &str) -> Vec<u8> {
    let bytes = text.as_bytes();
    assert!(
        bytes.len().is_multiple_of(2),
        "the recorded hex has an odd length in {line}"
    );
    let mut out = Vec::with_capacity(bytes.len() / 2);
    let mut pair = [0u8; 2];
    for (index, chunk) in bytes.chunks(2).enumerate() {
        pair[0] = chunk[0];
        pair[1] = chunk[1];
        let text = std::str::from_utf8(&pair)
            .unwrap_or_else(|_| panic!("the recorded hex is not ASCII in {line}"));
        let value = u8::from_str_radix(text, 16)
            .unwrap_or_else(|_| panic!("the recorded hex is not a byte in {line}, pair {index}"));
        out.push(value);
    }
    out
}

/// The SHA-256 of the recording's own bytes, hex.
fn identity_sha256(bytes: &[u8]) -> String {
    use sha2::{Digest, Sha256};
    Sha256::digest(bytes)
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect()
}

/// One recorded record as the Ferroan post carries it: the eight fields this
/// row reads and the default's for the pose and touch fields none of the eight
/// reads.
fn identity_detect_record(record: &IdentityRecord) -> DetectRecord {
    DetectRecord {
        key: record.key.clone(),
        owner: record.owner.clone(),
        group: record.group.clone(),
        name: String::from_utf8(record.name.clone())
            .unwrap_or_else(|_| panic!("the recorded name is not UTF-8")),
        kind: record.kind,
        link_number: record.link_number,
        ..DetectRecord::default()
    }
}

// ── The frame, the thread and the drive ──────────────────────────────────────

/// One stored part: a blank part with the replay's uuid, its group and its
/// rezzer, and — when `item` names one — the running LSL item the script is
/// held under.
fn identity_part(
    uuid: Uuid,
    owner: Uuid,
    group: Uuid,
    rezzer: Uuid,
    link_num: i32,
    item: Option<u128>,
) -> ObjectPart {
    let mut part = crate::xml::blank_part();
    part.uuid = uuid;
    part.owner_id = owner;
    part.group_id = group;
    part.rezzer_id = rezzer;
    part.link_num = link_num;
    if let Some(item) = item {
        let mut row = crate::xml::blank_item(1);
        row.item_id = Uuid::from_u128(item);
        row.inv_type = INV_TYPE_LSL;
        row.running = true;
        part.items.push(row);
    }
    part
}

/// The region ini the frame opens on: the startup keys the probes' frames
/// carry, and no zone key — this row reads no clock.
fn identity_config() -> Config {
    Config::parse(
        "[Startup]\nphysics = Jolt\n\n[ClientStack.LindenUDP]\nSupportViewerObjectsCache = false\n\n\n[InWorldz.Phlox]\nChatThrottle = false\n",
    )
    .expect("the region ini parses")
}

/// A frame holding the replay's touch section: the host part alone, in the
/// zero group the recording's `host-group` line names.
fn identity_touch_frame() -> TerrainFrame {
    let host_owner =
        Uuid::parse_str(IDENTITY_HOST_OWNER).expect("the recording's host owner is a uuid");
    let groups = Arc::new(vec![ObjectGroup {
        from_item_id: Uuid::nil(),
        rez_parameter: None,
        parts: vec![identity_part(
            Uuid::from_u128(IDENTITY_ROOT_UUID),
            host_owner,
            Uuid::nil(),
            Uuid::nil(),
            1,
            Some(IDENTITY_ITEM),
        )],
    }]);
    identity_frame(groups)
}

/// A frame holding the replay's collision section: the host part in the
/// recording's group, the collider's two-part linkset in the same group with
/// the first rezzer on its root and the child's own on the child, and the
/// second collider on its own with the other group and the other rezzer. The
/// three are what `llDetectedRezzer`'s and `llDetectedGroup`'s scene halves
/// answer from, and the child's own rezzer differing from its linkset's is what
/// tells the pin's `ParentGroup.RezzerID` read from the part the key found:
/// `parts_of` hands back the part and its group's first part, which is the
/// root, so answering the first answers the linkset's.
///
/// A part's own link number is not an input to any of the eight: the recorded
/// link number is the post's, and the frame's parts carry the numbers the
/// replay's scene gives them.
fn identity_collision_frame() -> TerrainFrame {
    let group = Uuid::parse_str(IDENTITY_GROUP).expect("the recording's group is a uuid");
    let other_group = Uuid::parse_str(IDENTITY_OTHER_GROUP).expect("the other group is a uuid");
    let collider = Uuid::parse_str(IDENTITY_COLLIDER_CHILD).expect("the collider is a uuid");
    let other = Uuid::parse_str(IDENTITY_OTHER_ROOT).expect("the other root is a uuid");
    let rezzer = Uuid::parse_str(IDENTITY_REZZER).expect("the rezzer is a uuid");
    let other_rezzer = Uuid::parse_str(IDENTITY_OTHER_REZZER).expect("the other rezzer is a uuid");
    let child_rezzer =
        Uuid::parse_str(IDENTITY_COLLIDER_CHILD_REZZER).expect("the child's own rezzer is a uuid");
    let collider_owner = Uuid::parse_str(IDENTITY_COLLIDER_OWNER).expect("the owner is a uuid");
    let other_owner = Uuid::parse_str(IDENTITY_OTHER_OWNER).expect("the other owner is a uuid");
    let collider_root =
        Uuid::parse_str(IDENTITY_COLLIDER_ROOT).expect("the collider's root is a uuid");
    let host_owner = Uuid::parse_str(IDENTITY_HOST_OWNER).expect("the host's owner is a uuid");
    let groups = Arc::new(vec![
        ObjectGroup {
            from_item_id: Uuid::nil(),
            rez_parameter: None,
            parts: vec![identity_part(
                Uuid::from_u128(IDENTITY_COLLIDE_ROOT),
                host_owner,
                group,
                Uuid::nil(),
                1,
                Some(IDENTITY_COLLIDE_ITEM),
            )],
        },
        ObjectGroup {
            from_item_id: Uuid::nil(),
            rez_parameter: None,
            parts: vec![
                identity_part(collider_root, collider_owner, group, rezzer, 1, None),
                identity_part(collider, collider_owner, group, child_rezzer, 2, None),
            ],
        },
        ObjectGroup {
            from_item_id: Uuid::nil(),
            rez_parameter: None,
            parts: vec![identity_part(
                other,
                other_owner,
                other_group,
                other_rezzer,
                1,
                None,
            )],
        },
    ]);
    identity_frame(groups)
}

fn identity_frame(groups: Arc<Vec<ObjectGroup>>) -> TerrainFrame {
    TerrainFrame::with_object_settings(
        None,
        None,
        groups,
        None,
        PhysicsScaleLimits::default(),
        true,
        false,
        String::new(),
        identity_config(),
    )
    .expect("the frame opened")
}

/// The script thread's handle, as the replay drives it.
fn identity_thread(frame: &TerrainFrame) -> Arc<ScriptThread> {
    frame
        .script_thread_handle()
        .unwrap()
        .blocking_wait()
        .unwrap()
        .expect("the frame's worker started no script thread")
}

/// The region start of the replay item through the frame. Returns the start's
/// says and the sink's channel.
fn start_identity_script(
    frame: &TerrainFrame,
    item: u128,
) -> (Vec<HostSay>, mpsc::Receiver<RegionNote>) {
    let region_item = RegionScriptItem {
        item_id: Uuid::from_u128(item),
        part_id: Uuid::from_u128(if item == IDENTITY_ITEM {
            IDENTITY_ROOT_UUID
        } else {
            IDENTITY_COLLIDE_ROOT
        }),
        asset_id: Uuid::nil(),
    };
    let (tx, rx) = mpsc::channel();
    let sink: RegionSink = Box::new(move |note| {
        let _ = tx.send(note);
    });
    let outcome = frame
        .start_region_script(
            region_item,
            IDENTITY_LSL.as_bytes(),
            true,
            sink,
            shipped_layout(),
        )
        .expect("the region start was accepted")
        .blocking_wait()
        .expect("the region start answered");
    let says = match outcome {
        RegionScriptOutcome::Started { says, finished, .. } => {
            assert!(finished, "the region start did not finish");
            says
        }
        other => panic!("the section did not start: {other:?}"),
    };
    (says, rx)
}

/// The pump: freeze at the reading and drain.
fn identity_pump(thread: &ScriptThread, item: u128, now: u64, what: &str) {
    let report = thread
        .set_region_clock(Some(now))
        .unwrap_or_else(|error| panic!("the {what} pump failed: {error}"));
    assert!(
        !report.capped,
        "the {what} drain hit a cap after {} passes and {} drives",
        report.passes, report.drives
    );
    assert!(
        thread
            .session_state(Uuid::from_u128(item))
            .unwrap()
            .is_some(),
        "the {what} session is not held at {now}"
    );
}

/// Every say the sink hands over, up to `want` lines, in order — and then
/// nothing more. The pin recorded exactly `want` says, so a run that made
/// more than those (a duplicated event delivery, a stray say) does not match
/// the pin, and the loop's own stop hides that from `identity_compare`, whose
/// length check reads two equal lengths by construction. The drain after the
/// loop therefore reddens an excess the way the timeout above reddens a
/// deficit. A synchronous drive leaves its notes in the channel before its
/// reply (the scale replay's `drain_ready_notes` reads them the same way), so
/// what the pump ran is all that is left to find.
fn identity_collect_says(rx: &mpsc::Receiver<RegionNote>, want: usize, what: &str) -> Vec<Vec<u8>> {
    let mut got = Vec::new();
    while got.len() < want {
        match rx.recv_timeout(IDENTITY_WAIT) {
            Ok(RegionNote::Says(says)) => {
                for say in says {
                    assert_eq!(
                        say.channel, 0,
                        "the {what} drive said on channel {}",
                        say.channel
                    );
                    got.push(say.message);
                }
            }
            Ok(RegionNote::Ran(_)) => continue,
            Ok(other) => panic!("the {what} note is not a say: {other:?}"),
            Err(error) => panic!(
                "only {} of the {what} {} says arrived within {}s: {error}",
                got.len(),
                want,
                IDENTITY_WAIT.as_secs()
            ),
        }
    }
    while let Ok(note) = rx.try_recv() {
        match note {
            RegionNote::Says(says) => {
                let first = says
                    .first()
                    .map(|say| String::from_utf8_lossy(&say.message));
                panic!(
                    "the {what} run said more than the pin recorded: {} extra line(s) arrived after the {} compared, the first {:?}",
                    says.len(),
                    want,
                    first
                );
            }
            RegionNote::Ran(_) => continue,
            other => panic!("the {what} sink carried a note after the recorded says: {other:?}"),
        }
    }
    got
}

/// Post one object event through the public seam, as the pin's own paths post
/// it.
fn identity_post(thread: &ScriptThread, item: u128, post: ObjectPost, what: &str) {
    thread
        .post_object(Uuid::from_u128(item), post)
        .unwrap_or_else(|error| panic!("the {what} post was refused: {error}"));
}

/// The detect array the session's running event published, which is what the
/// frame answers the eight reads from.
fn identity_published(thread: &ScriptThread, item: u128) -> DetectVars {
    thread
        .shared_runtime()
        .detect(SessionId::Item(Uuid::from_u128(item)))
        .unwrap_or_else(|| panic!("the session published no detect array"))
        .as_ref()
        .clone()
}

/// The says the region start itself returned, as bytes: the start's own event is
/// the recording's first block, the eight reads that run before any event has
/// carried a detect array. The sink carries the section's whole stream with that
/// block first, so the replay compares the start's own answer apart and then the
/// stream whole (Q494's replay reads them the same way).
fn identity_start_says(start: Vec<HostSay>, what: &str) -> Vec<Vec<u8>> {
    let mut out = Vec::with_capacity(start.len());
    for say in start {
        assert_eq!(
            say.channel, 0,
            "the {what} start said on channel {}",
            say.channel
        );
        out.push(say.message);
    }
    out
}

/// Compare a run's says with the recording's, line for line and byte for byte.
fn identity_compare(got: &[Vec<u8>], want: &[Vec<u8>], what: &str) {
    assert_eq!(
        got.len(),
        want.len(),
        "the {what} run said {} lines, the pin recorded {}",
        got.len(),
        want.len()
    );
    for (index, (want, got)) in want.iter().zip(got).enumerate() {
        assert_eq!(
            got,
            want,
            "the {what} says line {index}: Ferroan said {:?}, the pin recorded {:?}",
            String::from_utf8_lossy(got),
            String::from_utf8_lossy(want)
        );
    }
}

/// One section's says as the script wrote them: the `state_entry` block's
/// eight lines, the event's own count line, then one eight-line block per index
/// the script read. A block's lines are in `IdentityRead`'s own order.
fn identity_blocks(says: &[Vec<u8>]) -> Vec<Vec<String>> {
    says.iter()
        .map(|say| {
            String::from_utf8(say.clone())
                .expect("the recording's says are UTF-8")
                .splitn(3, ' ')
                .map(str::to_owned)
                .collect()
        })
        .collect()
}

/// The rezzer the recording's own collider lines answer for a key, and the nil
/// key for one no part of the scene holds — which is every key of a touch, an
/// agent's key having no part under it.
fn identity_expected_rezzer(section: &IdentitySection, key: &str) -> String {
    section
        .colliders
        .iter()
        .find(|collider| collider.key == key)
        .map_or_else(
            || IDENTITY_NIL.to_owned(),
            |collider| collider.rezzer.clone(),
        )
}

// ── The tests ────────────────────────────────────────────────────────────────

/// The recording carries the row's two sections, the records each posted and
/// the eight answers the pin's script read of them. Every answer is derived
/// from the recording's own record and collider lines and not hardcoded, so a
/// section a wrong implementation would also produce is the one this row cannot
/// tell from the pin's: the group is 1 where the record's group is the host's
/// and 0 where it is not, the link number is the record's and not a constant,
/// the rezzer is the scene's answer for the key, and the damage count is 0 with
/// the record's own triple zero beside it.
#[test]
fn the_detected_identity_recording_carries_the_rows_two_sections() {
    let recording = identity_recording();
    let touch = &recording.sections[0];
    let collide = &recording.sections[1];
    assert_eq!(touch.name, "touch");
    assert_eq!(collide.name, "collision");
    assert_eq!(touch.queue, Some(0));
    assert_eq!(collide.queue, Some(0));
    // Each section ran on the prim the replay builds, under the owner both
    // prim lines name, so the replay's scene is the recording's and not a
    // second one beside it.
    assert_eq!(touch.host, IDENTITY_HOST_TOUCH);
    assert_eq!(collide.host, IDENTITY_HOST_COLLIDE);
    assert_eq!(touch.host_owner, IDENTITY_HOST_OWNER);
    assert_eq!(collide.host_owner, IDENTITY_HOST_OWNER);

    // ── The two counts the harness reports beside the says ─────────────────
    // Each section ran its region start and then the event the post delivers,
    // and each event posted the detect array its says were read from: `null`
    // for the start, which carries none, and the record count for the event,
    // which is the number of records the replay posts. The replay compares its
    // own publication against the second of these and not against a constant,
    // so a post carrying another number of records fails there by name and a
    // recording that named another event fails here.
    assert_eq!(
        touch.events,
        vec!["STATE_ENTRY", "TOUCH_START"],
        "the touch section ran another trace"
    );
    assert_eq!(
        collide.events,
        vec!["STATE_ENTRY", "COLLISION_START"],
        "the collision section ran another trace"
    );
    assert_eq!(
        touch.detects.len(),
        2,
        "the touch section posted another number of arrays"
    );
    assert_eq!(
        collide.detects.len(),
        2,
        "the collision section posted another number of arrays"
    );
    assert_eq!(
        touch.detects[0],
        ("STATE_ENTRY".to_owned(), None),
        "the touch's region start posted a detect array"
    );
    assert_eq!(
        touch.detects[1],
        ("TOUCH_START".to_owned(), Some(touch.records.len())),
        "the touch's detect count is not its record count"
    );
    assert_eq!(
        collide.detects[0],
        ("STATE_ENTRY".to_owned(), None),
        "the collision's region start posted a detect array"
    );
    assert_eq!(
        collide.detects[1],
        ("COLLISION_START".to_owned(), Some(collide.records.len())),
        "the collision's detect count is not its record count"
    );

    // ── The records the two sections posted ─────────────────────────────────
    // The touch's record is the avatar's: its key and owner are the toucher's
    // agent id, its group the harness client's active group, its name the two
    // names with a space between them, its type `AGENT` and its link number 0.
    assert_eq!(touch.host_group, IDENTITY_NIL);
    assert_eq!(touch.records.len(), 1);
    assert!(
        touch.colliders.is_empty(),
        "the touch section posts no collider"
    );
    let touched = &touch.records[0];
    assert_eq!(touched.index, 0);
    assert_eq!(touched.key, IDENTITY_TOUCHER);
    assert_eq!(touched.owner, IDENTITY_TOUCHER);
    assert_eq!(touched.group, IDENTITY_NIL);
    assert_eq!(
        touched.kind, DETECT_TYPE_AGENT,
        "a touch on an avatar types AGENT"
    );
    assert_eq!(touched.link_number, 0);
    assert_eq!(
        std::str::from_utf8(&touched.name).expect("the name is UTF-8"),
        "testfirstname testlastname",
        "the touch's name is the avatar's two names with one space between them"
    );
    assert_eq!(touched.damage, ["0", "0", "0"]);

    // The collision's two records are the two colliders, in the order the post
    // carries them: the first a child part at link 1, the second a root at
    // link 0, in two different groups against one host group and with two
    // different rezzers.
    assert_eq!(collide.host_group, IDENTITY_GROUP);
    assert_eq!(collide.records.len(), 2);
    assert_eq!(collide.colliders.len(), 2);
    let first = &collide.records[0];
    assert_eq!(first.index, 0);
    assert_eq!(first.key, IDENTITY_COLLIDER_CHILD);
    assert_eq!(first.owner, IDENTITY_COLLIDER_OWNER);
    assert_eq!(first.group, IDENTITY_GROUP);
    assert_eq!(first.link_number, 1, "the first collider is a child part");
    assert_eq!(&first.name, b"ColliderChild");
    // Both colliders' type is the engine's own and not the post's: the arguments
    // the trigger carried said 0 for each, and `Populate`'s part branch types a
    // collider whose velocity is zero PASSIVE and one that is moving ACTIVE
    // (`Helpers.cs` 298-301, in `Source/OpenSim.Region.ScriptEngine.Shared/`),
    // the scripted refinement below it (303-316) leaving it because neither
    // collider's linkset holds a script. A handler answering a constant type, or
    // the post's own 0, fails here.
    assert_eq!(
        first.kind, DETECT_TYPE_PASSIVE,
        "a non-scripted collider the scene holds types PASSIVE"
    );
    let second = &collide.records[1];
    assert_eq!(second.index, 1);
    assert_eq!(second.key, IDENTITY_OTHER_ROOT);
    assert_eq!(second.owner, IDENTITY_OTHER_OWNER);
    assert_eq!(second.group, IDENTITY_OTHER_GROUP);
    assert_eq!(second.link_number, 0);
    assert_eq!(&second.name, b"OtherBox");
    assert_eq!(
        second.kind, DETECT_TYPE_PASSIVE,
        "the second collider types too"
    );
    assert_eq!(
        collide.colliders[0].rezzer, IDENTITY_REZZER,
        "the first collider's linkset has the first rezzer"
    );
    assert_eq!(
        collide.colliders[1].rezzer, IDENTITY_OTHER_REZZER,
        "the second object has the other rezzer"
    );
    assert_ne!(IDENTITY_REZZER, IDENTITY_OTHER_REZZER);
    assert_ne!(IDENTITY_GROUP, IDENTITY_OTHER_GROUP);
    // The child's own rezzer is not its linkset's, which is what the replay's
    // scene splits and what tells the linkset's read from the found part's.
    assert_ne!(IDENTITY_REZZER, IDENTITY_COLLIDER_CHILD_REZZER);
    // The collider lines and the record lines are written from two different
    // places — the post's own arguments and the scene's lookup beside them, and
    // the record the engine built from them — so the two agreeing is the engine's
    // own copy of each field, which is what the eight getters read.
    for (collider, record) in collide.colliders.iter().zip(&collide.records) {
        assert_eq!(
            collider.key, record.key,
            "a collider line's key is not its record's"
        );
        assert_eq!(
            collider.name,
            std::str::from_utf8(&record.name).expect("the name is UTF-8"),
            "a collider line's name is not its record's"
        );
        assert_eq!(
            collider.owner, record.owner,
            "a collider line's owner is not its record's"
        );
        assert_eq!(
            collider.group, record.group,
            "a collider line's group is not its record's"
        );
        assert_eq!(
            collider.link, record.link_number,
            "a collider line's link number is not its record's"
        );
    }

    // ── The says, block by block ────────────────────────────────────────────
    for section in [touch, collide] {
        let says = identity_blocks(&section.says);
        let reads = if section.name == "touch" { 2 } else { 3 };
        assert_eq!(
            says.len(),
            8 + 1 + reads * 8,
            "the {} section's says",
            section.name
        );
        // The state_entry block: the invalid record's eight answers, which is
        // the pin's `RunningEvent` without `DetectVars` and `GetDetect`'s
        // out-of-range read together.
        let start = &says[0..8];
        assert_eq!(start[0], vec!["start", "name", ""]);
        assert_eq!(start[1], vec!["start", "key", IDENTITY_NIL]);
        assert_eq!(start[2], vec!["start", "owner", IDENTITY_NIL]);
        assert_eq!(start[3], vec!["start", "type", "0"]);
        assert_eq!(start[4], vec!["start", "group", "0"]);
        assert_eq!(start[5], vec!["start", "linknum", "0"]);
        assert_eq!(start[6], vec!["start", "rezzer", IDENTITY_NIL]);
        // The damage line is the list's length and not its contents: the script
        // says three more lines only when the length is not zero, and it is zero
        // in both sections, so eight lines is all a read makes.
        assert_eq!(start[7], vec!["start", "damage", "n 0"]);
        // The event's own count line, which is the array's length and not the
        // number of records the script then reads.
        let event = &says[8];
        assert_eq!(
            event[0],
            if section.name == "touch" {
                "touch"
            } else {
                "collide"
            }
        );
        assert_eq!(event[2], section.records.len().to_string());
        // Every in-range block answers its own record.
        for (index, record) in section.records.iter().enumerate() {
            let base = 9 + index * 8;
            let block = &says[base..base + 8];
            let tag = if section.name == "touch" {
                if index == 0 { "touch" } else { "far" }
            } else {
                ["collide", "one", "far"][index]
            };
            let want = |key: &str, value: String| vec![tag.to_owned(), key.to_owned(), value];
            assert_eq!(
                block[0],
                want("name", String::from_utf8_lossy(&record.name).into_owned()),
                "the {} record's name line",
                record.index
            );
            assert_eq!(block[1], want("key", record.key.clone()));
            assert_eq!(block[2], want("owner", record.owner.clone()));
            assert_eq!(block[3], want("type", record.kind.to_string()));
            assert_eq!(
                block[4],
                want(
                    "group",
                    if record.group == section.host_group {
                        "1"
                    } else {
                        "0"
                    }
                    .to_owned()
                ),
                "the group answer for the record whose group is {} against the host's {}",
                record.group,
                section.host_group
            );
            assert_eq!(block[5], want("linknum", record.link_number.to_string()));
            assert_eq!(
                block[6],
                want("rezzer", identity_expected_rezzer(section, &record.key)),
                "the rezzer answer for the key {}",
                record.key
            );
            assert_eq!(block[7], want("damage", "n 0".to_owned()));
            assert_eq!(record.damage, ["0", "0", "0"]);
        }
        // Every past-the-count block answers the invalid record.
        for index in section.records.len()..reads {
            let base = 9 + index * 8;
            let block = &says[base..base + 8];
            let tag = "far";
            let want = |key: &str| vec![tag.to_owned(), key.to_owned(), String::new()];
            assert_eq!(block[0], want("name"));
            assert_eq!(
                block[1],
                vec![tag.to_owned(), "key".to_owned(), IDENTITY_NIL.to_owned()]
            );
            assert_eq!(
                block[2],
                vec![tag.to_owned(), "owner".to_owned(), IDENTITY_NIL.to_owned()]
            );
            assert_eq!(
                block[3],
                vec![tag.to_owned(), "type".to_owned(), "0".to_owned()]
            );
            assert_eq!(
                block[4],
                vec![tag.to_owned(), "group".to_owned(), "0".to_owned()]
            );
            assert_eq!(
                block[5],
                vec![tag.to_owned(), "linknum".to_owned(), "0".to_owned()]
            );
            assert_eq!(
                block[6],
                vec![tag.to_owned(), "rezzer".to_owned(), IDENTITY_NIL.to_owned()]
            );
            assert_eq!(
                block[7],
                vec![tag.to_owned(), "damage".to_owned(), "n 0".to_owned()]
            );
        }
    }

    // The two group answers the row's cases turn on are both in the recording,
    // and the two rezzer answers are both non-nil where a part holds the key.
    let collide_says = identity_blocks(&collide.says);
    // The first collider's block: group 1 where its group is the host's, link
    // number 1 because it is a child part, and the first rezzer. The second's:
    // group 0 where its group is another's, link number 0 and the other rezzer.
    assert_eq!(collide_says[13], vec!["collide", "group", "1"]);
    assert_eq!(collide_says[14], vec!["collide", "linknum", "1"]);
    assert_eq!(collide_says[15], vec!["collide", "rezzer", IDENTITY_REZZER]);
    assert_eq!(collide_says[21], vec!["one", "group", "0"]);
    assert_eq!(collide_says[22], vec!["one", "linknum", "0"]);
    assert_eq!(
        collide_says[23],
        vec!["one", "rezzer", IDENTITY_OTHER_REZZER]
    );
    let touch_says = identity_blocks(&touch.says);
    assert_eq!(
        touch_says[13],
        vec!["touch", "group", "1"],
        "the touch's group answer: its record's group is the host's, which is the zero key"
    );
}

/// The touch section on Ferroan: the recording's own record posted through the
/// public seam, the eight reads answered from the published array and the
/// scene, and every say compared byte for byte with the pin's.
#[test]
fn the_touch_section_matches_the_pin() {
    let recording = identity_recording();
    let section = &recording.sections[0];
    let frame = identity_touch_frame();
    let thread = identity_thread(&frame);
    let (start_says, rx) = start_identity_script(&frame, IDENTITY_ITEM);
    identity_pump(&thread, IDENTITY_ITEM, 0, "start");

    // The start's own block first: the eight reads that run before any event has
    // carried a detect array, which is what turns a fallback into a refusal red.
    let start = identity_start_says(start_says, "touch");
    identity_compare(&start, &section.says[..IDENTITY_READS], "state_entry reads");

    let record = &section.records[0];
    identity_post(
        &thread,
        IDENTITY_ITEM,
        ObjectPost {
            event: ObjectEvent::TouchStart,
            grab_update: false,
            pos: [0.0; 3],
            detect: DetectVars::one(identity_detect_record(record)),
        },
        "touch",
    );
    identity_pump(&thread, IDENTITY_ITEM, 1_000, "touch");

    // The publication is the record that was posted, which is what ties the
    // two halves of the row together, and its length is the count the pin's own
    // `detect TOUCH_START` line reports rather than a number written here: the
    // recording test has already tied that count to the section's records, and
    // the event the post names is the one the recording's second `event` line
    // names (`ObjectEvent::TouchStart` for `TOUCH_START`).
    let published = identity_published(&thread, IDENTITY_ITEM);
    assert_eq!(
        published.len(),
        section.detects[1]
            .1
            .expect("the touch's recorded detect count is null"),
        "the touch published another number of records than the pin posted"
    );
    assert_eq!(
        published.key(0),
        record.key,
        "the published key is not the record's"
    );
    assert_eq!(
        published.name(0),
        String::from_utf8_lossy(&record.name),
        "the published name is not the record's"
    );

    // The sink carries the section's whole say stream, the region start's own
    // block first, so the collection reads the recording's length and not the
    // difference between the two (Q494's replay reads them the same way).
    let got = identity_collect_says(&rx, section.says.len(), "touch");
    identity_compare(&got, &section.says, "touch");
}

/// The collision section on Ferroan: the recording's two records posted as one
/// post, the scene holding the collider's linkset and the second object under
/// the keys the post names, and every say compared byte for byte with the
/// pin's.
#[test]
fn the_collision_section_matches_the_pin() {
    let recording = identity_recording();
    let section = &recording.sections[1];
    let frame = identity_collision_frame();
    let thread = identity_thread(&frame);
    let (start_says, rx) = start_identity_script(&frame, IDENTITY_COLLIDE_ITEM);
    identity_pump(&thread, IDENTITY_COLLIDE_ITEM, 0, "start");

    let start = identity_start_says(start_says, "collision");
    identity_compare(&start, &section.says[..IDENTITY_READS], "state_entry reads");

    let records: Vec<DetectRecord> = section.records.iter().map(identity_detect_record).collect();
    assert_eq!(records.len(), 2, "the replay posts two records");
    identity_post(
        &thread,
        IDENTITY_COLLIDE_ITEM,
        ObjectPost {
            event: ObjectEvent::CollisionStart,
            grab_update: false,
            pos: [0.0; 3],
            detect: DetectVars::many(records),
        },
        "collision",
    );
    identity_pump(&thread, IDENTITY_COLLIDE_ITEM, 1_000, "collision");

    // The posted count against the pin's own `detect COLLISION_START` line, as
    // the touch section does, and the event the post names is the one the
    // recording's second `event` line names.
    let published = identity_published(&thread, IDENTITY_COLLIDE_ITEM);
    assert_eq!(
        published.len(),
        section.detects[1]
            .1
            .expect("the collision's recorded detect count is null"),
        "the collision published another number of records than the pin posted"
    );
    assert_eq!(
        published.link_number(1),
        0,
        "the second record is a root part and answers link 0"
    );

    let got = identity_collect_says(&rx, section.says.len(), "collision");
    identity_compare(&got, &section.says, "collision");
}
