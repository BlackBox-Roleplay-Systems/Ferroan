// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

//! Q536's link inventory recording against the pin:
//! `fixtures/script-oracle/linkinventory.txt`, written by
//! `tools/script-oracle` from a real Phlox engine on the Tranquillity pin,
//! replayed here on the Ferroan frame through the region-start path — the entry
//! the production region start runs and the entry the bridge's part owner
//! serves (D39: the frame owns the scene state, and the script thread blocks
//! for the answer while this frame thread answers its own request loop).
//!
//! The recording holds three sections, one per part state and gate state.
//! "read" asks all seven getters of a two-prim linkset — the root at link 1,
//! the child at link 2, the script in the child — of every link number the
//! resolver answers, of both a name and an id form, of a matching and a
//! mismatching type, of the gesture under both of its type numbers, of a
//! full-permission and a locked item, and of a name that is not there; "remove" removes one card and reads the lists after it; and
//! "disabled" runs the row's one gated call with the master switch off. Every
//! case's answer is the pin's exact text, said with `llSay` on channel 0, so a
//! wrong prim, a wrong item, a filter taken loose or tight, a key where a nil id
//! belongs and a list in the wrong order all fail the compare byte for byte.
//!
//! Every id the replay builds comes from the recording itself — the part ids,
//! the item ids, the asset ids, the two type numbers, the permissions and the
//! descriptions the `prim`, `item` and `child-items` lines carry — so the replay
//! cannot drift from what the pin answered, and the set's own constants
//! (`tools/script-oracle/Sets/OsslLinkInventory.cs`) are checked against it by
//! the digest the recording carries.
//!
//! The three scripts are `link-inventory-read.lsl`, `link-inventory-remove.lsl`
//! and `link-inventory-disabled.lsl`; the recording's `script` line ties each
//! section to the source it was recorded from, and `linkinventory.sha256` covers
//! the recording.

use super::*;
use ferroan_scripting::RegionNote;

/// The pin the recording is of (REFERENCES.md, `OpenSim-Tranquillity`).
const LINK_INV_PIN: &str = "7dbaf74dd6d4c520d31875b7e37a31fade29323a";

/// The longest the replay waits for the frame's say note. The start answer
/// itself is the region start's own wait; the note rides the same channel.
const LINK_INV_WAIT: Duration = Duration::from_secs(60);

/// The quiet window the disabled section's sink is drained over: the kill is
/// the last note, so the drain ends when none arrives inside it.
const LINK_INV_SETTLE: Duration = Duration::from_secs(5);

/// The engine the recording ran on: the pin's Phlox, not YEngine.
const LINK_INV_ENGINE: &str = "InWorldz.Phlox";

/// One recorded item: the facts the replay builds Ferroan's item from. `child`
/// says which part of the linkset holds it, which the recording carries by tag
/// and the set fixes (`tools/script-oracle/Sets/OsslLinkInventory.cs` puts "cfg",
/// "locked", "gesture" and the script in the child and "rootnote" in the root).
#[derive(Debug, PartialEq)]
struct RecordedItem {
    tag: String,
    child: bool,
    name: String,
    item_id: Uuid,
    asset_id: Uuid,
    /// `TaskInventoryItem.Type`, the asset type — the number the pin's four type
    /// filters read (`LSLSystemAPI.cs` 14281, 14291, 14307, 14317) and the one
    /// Ferroan's filters read, off `asset_type`.
    kind: i32,
    /// `TaskInventoryItem.InvType`, the inventory type, recorded beside it and
    /// built into Ferroan's `inv_type` as a column of its own: the two agree for
    /// the four items the harness's helpers add and differ for the gesture, which
    /// is what makes the recording a witness to the column and not to a guess.
    inv_type: i32,
    perms: u32,
    description: String,
}

/// One recorded section.
struct LinkInvSection {
    name: String,
    /// The SHA-256 of the section's script, in hex.
    script: String,
    /// Every say the run made, channel and bytes, in order — the pin's own
    /// `SaidOn`, the stop's shout on DEBUG_CHANNEL included.
    says: Vec<(i32, Vec<u8>)>,
    queue: Option<usize>,
    /// The inventories the parts held after the run, in the order the pin
    /// enumerated them, or `None` when the section recorded no line for that
    /// part. The two have to stay apart: the remove section's root line is
    /// present and empty, because the run took its only item, and a parser that
    /// dropped the line altogether would otherwise compare the frame's root
    /// against nothing and pass.
    child_items: Option<Vec<String>>,
    root_items: Option<Vec<String>>,
    status: Option<String>,
}

impl LinkInvSection {
    /// The section's channel-0 says, the lines the script's own cases are.
    fn public_says(&self) -> Vec<&(i32, Vec<u8>)> {
        self.says
            .iter()
            .filter(|(channel, _)| *channel == 0)
            .collect()
    }

    /// The text the section's status line carries after `terminated=`, which is
    /// the message the pin's scheduler caught and shouted
    /// (`PhloxExecutionScheduler.cs` 3452-3476, read out of the recording the
    /// way Q418's test reads `fixtures/script-oracle/ossl.txt`). `None` is a
    /// section that stopped at nothing.
    fn terminated(&self) -> Option<&str> {
        self.status
            .as_deref()?
            .split_once(" terminated=")
            .map(|(_, text)| text)
    }
}

/// The whole recording: the linkset's parts, the items every section shares and
/// the sections in the order they were recorded. The part count is asserted in
/// the parser and not carried, because the fixture builder below builds the two
/// parts it records and nothing reads a number back.
struct LinkInvRecording {
    root_uuid: Uuid,
    child_uuid: Uuid,
    root_link: i32,
    child_link: i32,
    items: Vec<RecordedItem>,
    sections: Vec<LinkInvSection>,
}

impl LinkInvRecording {
    fn section(&self, name: &str) -> &LinkInvSection {
        self.sections
            .iter()
            .find(|section| section.name == name)
            .unwrap_or_else(|| panic!("the recording holds no {name} section"))
    }

    /// The rezzed script's item, as the child's inventory holds it.
    fn script_item(&self) -> &RecordedItem {
        self.items
            .iter()
            .find(|item| item.tag == "script")
            .expect("the recording holds no script item")
    }
}

/// One word-delimited field of a recording line, and the rest of the line after
/// it. The descriptions and the status text carry spaces, so they are the rest.
fn rest_of<'a>(words: &mut impl Iterator<Item = &'a str>, what: &str) -> String {
    words
        .next()
        .unwrap_or_else(|| panic!("a {what} line has no value"))
        .to_owned()
}

/// Every section stands the same linkset up and records it, so a fact the
/// sections share repeats once per section. The repeat is checked rather than
/// rejected: a section that recorded a different linkset is a recording this
/// replay cannot follow, and saying so by name beats "two … lines".
fn agree<T: PartialEq + std::fmt::Debug>(slot: &mut Option<T>, value: T, what: &str) {
    // `take` ends the borrow before the arm writes, so the empty and the
    // repeated cases are one statement.
    match slot.take() {
        None => *slot = Some(value),
        Some(seen) => assert_eq!(seen, value, "the sections' {what} disagree"),
    }
}

fn link_inv_recording() -> LinkInvRecording {
    let text = include_str!("../../../../../fixtures/script-oracle/linkinventory.txt");
    let digest = include_str!("../../../../../fixtures/script-oracle/linkinventory.sha256");
    assert_eq!(
        link_inv_sha256(text.as_bytes()),
        digest.trim(),
        "the digest does not cover the recording"
    );

    let read = include_str!("../../../../../fixtures/script-oracle/link-inventory-read.lsl");
    let remove = include_str!("../../../../../fixtures/script-oracle/link-inventory-remove.lsl");
    let disabled =
        include_str!("../../../../../fixtures/script-oracle/link-inventory-disabled.lsl");
    let hashes = [
        ("read", link_inv_sha256(read.as_bytes())),
        ("remove", link_inv_sha256(remove.as_bytes())),
        ("disabled", link_inv_sha256(disabled.as_bytes())),
    ];

    let mut root_uuid: Option<Uuid> = None;
    let mut child_uuid: Option<Uuid> = None;
    let mut root_link: Option<i32> = None;
    let mut child_link: Option<i32> = None;
    let mut prim_count: Option<usize> = None;
    let mut items: Vec<RecordedItem> = Vec::new();
    let mut item_lines = 0usize;
    let mut sections: Vec<LinkInvSection> = Vec::new();
    let mut engine_seen = false;
    let mut pin_seen = false;

    for line in text.lines() {
        let mut words = line.split(' ');
        match words.next() {
            Some("pin") => {
                assert_eq!(
                    words.next(),
                    Some(LINK_INV_PIN),
                    "linkinventory.txt is not the recording at the pin"
                );
                assert!(words.next().is_none(), "a pin line has extra words");
                pin_seen = true;
            }
            Some("engine") => {
                assert_eq!(
                    words.next(),
                    Some(LINK_INV_ENGINE),
                    "linkinventory.txt was not recorded on the pinned Phlox engine"
                );
                assert!(words.next().is_none(), "an engine line has extra words");
                engine_seen = true;
            }
            Some("section") => {
                let name = rest_of(&mut words, "section");
                assert!(words.next().is_none(), "a section line has extra words");
                sections.push(LinkInvSection {
                    name,
                    script: String::new(),
                    says: Vec::new(),
                    queue: None,
                    child_items: None,
                    root_items: None,
                    status: None,
                });
            }
            Some("script") => {
                let tag = rest_of(&mut words, "script");
                let hash = rest_of(&mut words, "script");
                assert!(words.next().is_none(), "a script line has extra words");
                let want = hashes
                    .iter()
                    .find(|(name, _)| *name == tag)
                    .unwrap_or_else(|| panic!("a script line names an unknown section {tag}"))
                    .1
                    .clone();
                assert_eq!(
                    hash, want,
                    "the {tag} section is not the recording of link-inventory-{tag}.lsl"
                );
                let section = sections
                    .last_mut()
                    .expect("a script line before any section");
                assert!(
                    section.script.is_empty(),
                    "the {} section names two scripts",
                    section.name
                );
                section.script = hash;
            }
            Some("prim") => {
                let which = rest_of(&mut words, "prim");
                if which == "count" {
                    let count: usize = rest_of(&mut words, "count")
                        .parse()
                        .expect("the prim count is a number");
                    assert!(words.next().is_none(), "a prim count line has extra words");
                    agree(&mut prim_count, count, "prim count");
                    continue;
                }
                let uuid = Uuid::parse_str(&rest_of(&mut words, "prim"))
                    .unwrap_or_else(|_| panic!("a prim line's uuid is not one"));
                assert_eq!(
                    rest_of(&mut words, "prim"),
                    "owner",
                    "a prim line has no owner key"
                );
                let _owner = Uuid::parse_str(&rest_of(&mut words, "prim"))
                    .unwrap_or_else(|_| panic!("a prim line's owner is not one"));
                assert_eq!(
                    rest_of(&mut words, "prim"),
                    "at",
                    "a prim line has no position"
                );
                for _ in 0..3 {
                    rest_of(&mut words, "prim");
                }
                assert_eq!(
                    rest_of(&mut words, "prim"),
                    "link",
                    "a prim line has no link key"
                );
                let link: i32 = rest_of(&mut words, "prim")
                    .parse()
                    .expect("a prim line's link is a number");
                assert!(words.next().is_none(), "a prim line has extra words");
                match which.as_str() {
                    "root" => {
                        agree(&mut root_uuid, uuid, "root");
                        agree(&mut root_link, link, "root link");
                    }
                    "child" => {
                        agree(&mut child_uuid, uuid, "child");
                        agree(&mut child_link, link, "child link");
                    }
                    other => panic!("a prim line names {other}"),
                }
            }
            Some("item") => {
                let tag = rest_of(&mut words, "item");
                assert_eq!(
                    rest_of(&mut words, "item"),
                    "name",
                    "an item line has no name key"
                );
                let name = rest_of(&mut words, "item");
                assert_eq!(
                    rest_of(&mut words, "item"),
                    "id",
                    "an item line has no id key"
                );
                let item_id = Uuid::parse_str(&rest_of(&mut words, "item"))
                    .unwrap_or_else(|_| panic!("an item line's id is not one"));
                assert_eq!(
                    rest_of(&mut words, "item"),
                    "asset",
                    "an item line has no asset key"
                );
                let asset_id = Uuid::parse_str(&rest_of(&mut words, "item"))
                    .unwrap_or_else(|_| panic!("an item line's asset is not one"));
                let number = |words: &mut _, key: &str| -> i32 {
                    assert_eq!(rest_of(words, "item"), key, "an item line has no {key} key");
                    rest_of(words, "item")
                        .parse()
                        .expect("an item line's number")
                };
                let kind = number(&mut words, "type");
                let inv_type = number(&mut words, "invtype");
                let perms = number(&mut words, "perms") as u32;
                assert_eq!(
                    rest_of(&mut words, "item"),
                    "desc",
                    "an item line has no desc key"
                );
                let description = {
                    let mut tail = String::new();
                    for word in words.by_ref() {
                        if !tail.is_empty() {
                            tail.push(' ');
                        }
                        tail.push_str(word);
                    }
                    tail
                };
                let child = matches!(tag.as_str(), "cfg" | "locked" | "gesture" | "script");
                item_lines += 1;
                let recorded = RecordedItem {
                    tag: tag.clone(),
                    child,
                    name,
                    item_id,
                    asset_id,
                    kind,
                    inv_type,
                    perms,
                    description,
                };
                // The read and remove sections stand the same four items up and
                // record them, so every tag repeats. One item per tag is what the
                // replay builds its parts from; a second recording of the tag has
                // to carry the same facts, or the two sections disagree about the
                // linkset they ran on.
                match items.iter().position(|item| item.tag == recorded.tag) {
                    None => items.push(recorded),
                    Some(at) => assert_eq!(
                        items[at], recorded,
                        "the sections record item {} twice with different facts",
                        recorded.tag
                    ),
                }
            }
            Some("said") => {
                let channel: i32 = rest_of(&mut words, "said")
                    .parse()
                    .expect("a said line's channel is a number");
                let bytes = hex_decode(&rest_of(&mut words, "said"));
                assert!(words.next().is_none(), "a said line has extra words");
                sections
                    .last_mut()
                    .expect("a said line before any section")
                    .says
                    .push((channel, bytes));
            }
            Some("queue") => {
                let count: usize = rest_of(&mut words, "queue")
                    .parse()
                    .expect("a queue line's count is a number");
                assert!(words.next().is_none(), "a queue line has extra words");
                sections
                    .last_mut()
                    .expect("a queue line before any section")
                    .queue
                    .replace(count);
            }
            Some("child-items") | Some("root-items") => {
                // The key said which part. The value is the names, and a part
                // the run emptied is recorded as the key and no names after it,
                // so the line's presence and the names it carries are two
                // separate facts: `Some(vec![])` is a part the run emptied and
                // `None` is a section that recorded no line for it.
                let child = line.starts_with("child-items");
                let names = words.next().unwrap_or_default();
                assert!(words.next().is_none(), "an items line has extra words");
                let section = sections
                    .last_mut()
                    .expect("an items line before any section");
                let into = if child {
                    &mut section.child_items
                } else {
                    &mut section.root_items
                };
                assert!(into.is_none(), "two items lines for one part");
                let mut held = Vec::new();
                if !names.is_empty() {
                    held.extend(names.split(',').map(str::to_owned));
                }
                into.replace(held);
            }
            Some("status") => {
                let status = {
                    let mut tail = String::new();
                    for word in words.by_ref() {
                        if !tail.is_empty() {
                            tail.push(' ');
                        }
                        tail.push_str(word);
                    }
                    tail
                };
                sections
                    .last_mut()
                    .expect("a status line before any section")
                    .status
                    .replace(status);
            }
            other => panic!("an unknown linkinventory.txt line: {other:?}"),
        }
    }

    assert!(pin_seen, "the recording holds no pin line");
    assert!(engine_seen, "the recording holds no engine line");
    assert_eq!(
        sections.len(),
        3,
        "the recording holds {} sections",
        sections.len()
    );
    assert_eq!(prim_count, Some(2), "the linkset is not two prims");
    assert_eq!(root_link, Some(1), "the root is not at link 1");
    assert_eq!(child_link, Some(2), "the child is not at link 2");
    assert_ne!(root_uuid, child_uuid, "the root and the child are one uuid");
    // The two columns are stored apart and the pin's filters read one of them.
    // `TaskInventoryItem.Type` and `InvType` are two fields
    // (`TaskInventoryItem.cs` 105-106 at Pin10), the four bodies compare `Type`
    // (`LSLSystemAPI.cs` 14281, 14291, 14307, 14317), and Ferroan keeps both
    // columns the object XML spells: `xml_read.rs` 508 writes `InvType` into
    // `inv_type` and 517 writes `Type` into `asset_type`. The recording carries
    // both numbers per item and the replay builds both, so the item whose two
    // differ is what tells the columns apart — the gesture is that item, and the
    // four items the harness's helpers add carry one number twice.
    let divergent: Vec<&str> = items
        .iter()
        .filter(|item| item.kind != item.inv_type)
        .map(|item| item.tag.as_str())
        .collect();
    assert_eq!(
        divergent,
        vec!["gesture"],
        "the recording's items whose Type and InvType differ are {divergent:?}; \
         the type filter's column is proved by that item and by no other"
    );
    assert_eq!(
        item_lines, 10,
        "the recording holds {item_lines} item lines, not the two sections' five each"
    );
    assert_eq!(
        items.len(),
        5,
        "the recording holds {} distinct items",
        items.len()
    );
    LinkInvRecording {
        root_uuid: root_uuid.expect("the recording holds no root prim"),
        child_uuid: child_uuid.expect("the recording holds no child prim"),
        root_link: root_link.expect("the recording holds no root link"),
        child_link: child_link.expect("the recording holds no child link"),
        items,
        sections,
    }
}

/// One stored part for the replay: a blank part with the recorded uuid and link
/// number, holding the recorded items of its part in the recorded order.
fn link_inv_part(uuid: Uuid, link: i32, items: &[RecordedItem], child: bool) -> ObjectPart {
    let mut part = crate::xml::blank_part();
    part.uuid = uuid;
    part.link_num = link;
    for item in items.iter().filter(|item| item.child == child) {
        let mut row = crate::xml::blank_item(1);
        row.item_id = item.item_id;
        row.asset_id = item.asset_id;
        row.name = item.name.clone();
        row.description = item.description.clone();
        // Both columns, as the object XML spells them: the pin's filters read
        // `Type` and Ferroan's read `asset_type`, and `inv_type` carries the
        // recording's other number.
        row.asset_type = item.kind;
        row.inv_type = item.inv_type;
        row.current_permissions = item.perms;
        row.running = true;
        part.items.push(row);
    }
    part
}

/// A frame holding the recorded linkset: one group, the root at its recorded
/// link number and the child at its own, each with the recorded items.
fn link_inv_frame(recording: &LinkInvRecording) -> TerrainFrame {
    let root = link_inv_part(
        recording.root_uuid,
        recording.root_link,
        &recording.items,
        false,
    );
    let child = link_inv_part(
        recording.child_uuid,
        recording.child_link,
        &recording.items,
        true,
    );
    TerrainFrame::with_objects(
        None,
        Arc::new(vec![ObjectGroup {
            from_item_id: Uuid::nil(),
            rez_parameter: None,
            parts: vec![root, child],
        }]),
        None,
    )
    .unwrap()
}

/// The recorded linkset with the child's stored inventory serial seeded. The
/// seed is the one fact the recording does not carry: its `item` lines hold the
/// id, the asset id, the name, both type columns, the permissions and the
/// description, and no serial, so the wrap case has to be built rather than
/// read.
fn link_inv_frame_seeded(recording: &LinkInvRecording, child_serial: Option<u32>) -> TerrainFrame {
    let root = link_inv_part(
        recording.root_uuid,
        recording.root_link,
        &recording.items,
        false,
    );
    let mut child = link_inv_part(
        recording.child_uuid,
        recording.child_link,
        &recording.items,
        true,
    );
    child.inventory_serial = child_serial;
    TerrainFrame::with_objects(
        None,
        Arc::new(vec![ObjectGroup {
            from_item_id: Uuid::nil(),
            rez_parameter: None,
            parts: vec![root, child],
        }]),
        None,
    )
    .unwrap()
}

/// A frame whose OSSL master switch is off, for the disabled section.
fn link_inv_frame_disabled(recording: &LinkInvRecording) -> TerrainFrame {
    let config = ferroan_config::Config::parse(
        "[Startup]\nphysics = Jolt\n[OSSL]\nAllowOSFunctions = false\n\n\n[InWorldz.Phlox]\nChatThrottle = false\n",
    )
    .unwrap();
    let root = link_inv_part(
        recording.root_uuid,
        recording.root_link,
        &recording.items,
        false,
    );
    let child = link_inv_part(
        recording.child_uuid,
        recording.child_link,
        &recording.items,
        true,
    );
    TerrainFrame::with_object_settings(
        None,
        None,
        Arc::new(vec![ObjectGroup {
            from_item_id: Uuid::nil(),
            rez_parameter: None,
            parts: vec![root, child],
        }]),
        None,
        crate::PhysicsScaleLimits::default(),
        true,
        true,
        String::new(),
        config,
    )
    .unwrap()
}

/// The region start of the recorded script in the recorded part: the answer's
/// says and the sink's notes. The start is the production path's — the frame's
/// `StartRegionScript` handler, the script thread's region-start command with
/// the part's owner as the scene context, and the scene calls answered here, on
/// the frame thread, in frame order (D39).
fn start_link_inv_script(
    frame: &TerrainFrame,
    recording: &LinkInvRecording,
    source: &str,
) -> (Vec<HostSay>, Vec<HostSay>) {
    let script = recording.script_item();
    let item = RegionScriptItem {
        item_id: script.item_id,
        part_id: recording.child_uuid,
        asset_id: script.asset_id,
    };
    let (tx, rx) = mpsc::channel();
    let sink: RegionSink = Box::new(move |note| {
        let _ = tx.send(note);
    });
    let outcome = frame
        .start_region_script(item, source.as_bytes(), true, sink, shipped_layout())
        .unwrap()
        .blocking_wait()
        .unwrap();
    let says = match outcome {
        RegionScriptOutcome::Started {
            says,
            ran_state_entry,
            finished,
            ..
        } => {
            assert!(ran_state_entry, "state_entry did not run");
            assert!(finished, "the region start did not finish");
            says
        }
        other => panic!("the section did not start: {other:?}"),
    };
    let notes = match rx.recv_timeout(LINK_INV_WAIT) {
        Ok(RegionNote::Says(says)) => says,
        Ok(other) => panic!("the sink got {other:?}"),
        Err(error) => panic!("no say note arrived: {error}"),
    };
    (says, notes)
}

/// The inventories the frame's parts hold after a run, in the order the stored
/// scene enumerates them.
fn frame_items(frame: &TerrainFrame, uuid: Uuid) -> Vec<String> {
    let local = frame
        .objects
        .local_id_of_uuid(uuid)
        .unwrap_or_else(|| panic!("no live part carries {uuid}"));
    frame
        .objects
        .view(local)
        .unwrap_or_else(|| panic!("the part {uuid} is not live"))
        .part
        .items
        .iter()
        .map(|item| item.name.clone())
        .collect()
}

/// One part of the linkset's stored inventory serial, read back off the stored
/// part after a run. This is the row's one persisted effect and the only number
/// a viewer is ever told about the removal, and no recorded line carries it, so
/// nothing else in this file can see the write.
fn link_inv_serial(frame: &TerrainFrame, uuid: Uuid) -> Option<u32> {
    let local = frame
        .objects
        .local_id_of_uuid(uuid)
        .unwrap_or_else(|| panic!("no live part carries {uuid}"));
    frame
        .objects
        .view(local)
        .unwrap_or_else(|| panic!("the part {uuid} is not live"))
        .part
        .inventory_serial
}

/// Every said line against the recording, byte for byte, each one named by its
/// position in the section: the answer, the channel and the order are all the
/// pin's. The position is the only identifier the recording carries — a `said`
/// line is a channel and a payload and no case name — so the index is what
/// locates a mismatch among a section's sixty-five. Both assertions used to
/// report one that could not be located: the message's first argument was the
/// payload a second time, printing the same text twice under a placeholder meant
/// for the case, and the channel's named no line and no numbers.
fn assert_says(what: &str, got: &[HostSay], recorded: &[(i32, Vec<u8>)]) {
    assert_eq!(
        got.len(),
        recorded.len(),
        "the {what} section said {} lines, the pin recorded {}",
        got.len(),
        recorded.len()
    );
    for (index, (say, (channel, want))) in got.iter().zip(recorded).enumerate() {
        assert_eq!(
            say.channel, *channel,
            "the {what} section's line {index} says channel {} and the pin recorded {}",
            say.channel, channel
        );
        assert_eq!(
            &say.message,
            want,
            "the {what} section's line {index} says {:?}, the pin recorded {:?}",
            String::from_utf8_lossy(&say.message),
            String::from_utf8_lossy(want)
        );
    }
}

/// The read section: the seven getters of every link number, said in the case
/// order the script writes them.
#[test]
fn the_read_section_matches_the_phlox_recording() {
    let recording = link_inv_recording();
    let section = recording.section("read");
    let source = include_str!("../../../../../fixtures/script-oracle/link-inventory-read.lsl");
    let frame = link_inv_frame(&recording);

    let (says, notes) = start_link_inv_script(&frame, &recording, source);
    let recorded: Vec<(i32, Vec<u8>)> = section.public_says().into_iter().cloned().collect();
    assert_says("read", &says, &recorded);
    assert_says("read sink", &notes, &recorded);
    assert_eq!(
        section.queue,
        Some(0),
        "the read section left {} on the queue",
        section.queue.map(|n| n.to_string()).unwrap_or_default()
    );
}

/// The remove section: the removal and the lists after it, then the inventories
/// the parts hold — what the removal left is a fact about the scene, not only
/// about what the script said.
#[test]
fn the_remove_section_matches_the_phlox_recording() {
    let recording = link_inv_recording();
    let section = recording.section("remove");
    let source = include_str!("../../../../../fixtures/script-oracle/link-inventory-remove.lsl");
    let frame = link_inv_frame(&recording);

    let (says, notes) = start_link_inv_script(&frame, &recording, source);
    let recorded: Vec<(i32, Vec<u8>)> = section.public_says().into_iter().cloned().collect();
    assert_says("remove", &says, &recorded);
    assert_says("remove sink", &notes, &recorded);

    // The pin's queue depth after the run, which its harness reads from the
    // engine and not from the script. Zero says the run drained, so the two
    // comparisons above are the whole of what the script said and not a prefix
    // of it. This pins the recording rather than Ferroan: Ferroan's own
    // equivalent, that the start ran to its end, is the `finished` assertion
    // inside `start_link_inv_script`, which every section goes through.
    assert_eq!(
        section.queue,
        Some(0),
        "the remove section left {} on the queue",
        section.queue.map(|n| n.to_string()).unwrap_or_default()
    );

    let want_child = section
        .child_items
        .clone()
        .expect("the remove section records no child inventory");
    assert!(
        !want_child.is_empty(),
        "the remove section's child line carries no names, so it compares nothing"
    );
    assert_eq!(
        frame_items(&frame, recording.child_uuid),
        want_child,
        "the child's inventory after the run is not what the pin holds"
    );
    // The root's line is present and empty: the run took `rootnote`, the root's
    // only item. An empty expectation is the fact under test and not a missing
    // line, which is why the parser keeps the two apart.
    let want_root = section
        .root_items
        .clone()
        .expect("the remove section records no root inventory");
    assert_eq!(
        frame_items(&frame, recording.root_uuid),
        want_root,
        "the root's inventory after the run is not what the pin holds"
    );
}

/// The removal's serial step, read back off the stored part. The pin's
/// `RemoveInventoryItem` bumps `m_inventorySerial` inside the branch that removed
/// an item and unconditionally within it (`SceneObjectPartInventory.cs` 1477-1490),
/// so an emptied part still steps, and the step is the only persisted effect this
/// row's one write has: the recording's `item` lines carry no serial column and
/// Ferroan sends no task-inventory block to a viewer, so no recorded line and no
/// wire block can see it. The arithmetic is `link.rs`'s, which tests it on the
/// link and owner paths, and this is the row's own copy of the expression — the
/// line a mutation deletes without reddening anything else here.
///
/// The expected numbers come from the pin's script, not from this code: the
/// remove section lands one removal on the child (`secret`), one on the root
/// (`rootnote`), asks for a name that is not there and tries the multi-prim
/// selector and a number past the count, the last three of which leave both
/// inventories alone, so each part steps exactly once. The second frame seeds
/// the child at the type's maximum because the pin's `++` on a `uint` is
/// unchecked and a saturating step, a checked one or a plain `+ 1` all answer
/// differently there.
#[test]
fn the_removal_steps_the_inventory_serial_the_pins_increment_does() {
    let recording = link_inv_recording();
    let source = include_str!("../../../../../fixtures/script-oracle/link-inventory-remove.lsl");

    let frame = link_inv_frame(&recording);
    assert_eq!(
        link_inv_serial(&frame, recording.child_uuid),
        None,
        "the recorded linkset does not start with an unset serial, so the step \
         below compares a number against nothing"
    );
    start_link_inv_script(&frame, &recording, source);
    assert_eq!(
        link_inv_serial(&frame, recording.child_uuid),
        Some(1),
        "the child lost `secret` and its stored serial did not step"
    );
    assert_eq!(
        link_inv_serial(&frame, recording.root_uuid),
        Some(1),
        "the root lost `rootnote` and its stored serial did not step"
    );

    let wrapping = link_inv_frame_seeded(&recording, Some(u32::MAX));
    start_link_inv_script(&wrapping, &recording, source);
    assert_eq!(
        link_inv_serial(&wrapping, recording.child_uuid),
        Some(0),
        "the pin's `m_inventorySerial++` is unchecked, so a step at the type's \
         maximum wraps to zero and does not saturate or panic"
    );
}

/// The disabled section: the getters still answer and the gated removal stops
/// the script, so the line after it is never said.
#[test]
fn the_disabled_section_stops_at_the_gate() {
    let recording = link_inv_recording();
    let section = recording.section("disabled");
    let source = include_str!("../../../../../fixtures/script-oracle/link-inventory-disabled.lsl");
    let frame = link_inv_frame_disabled(&recording);

    let script = recording.script_item();
    let item = RegionScriptItem {
        item_id: script.item_id,
        part_id: recording.child_uuid,
        asset_id: script.asset_id,
    };
    let (tx, rx) = mpsc::channel();
    let sink: RegionSink = Box::new(move |note| {
        let _ = tx.send(note);
    });
    let outcome = frame
        .start_region_script(item, source.as_bytes(), true, sink, shipped_layout())
        .unwrap()
        .blocking_wait()
        .unwrap();
    // The three getter answers the pin recorded before the stop. The pin gates
    // no getter, so they are the same three its enabled run would say.
    let recorded: Vec<(i32, Vec<u8>)> = section.public_says().into_iter().cloned().collect();
    assert_eq!(
        recorded.len(),
        3,
        "the disabled section records {} channel-0 says",
        recorded.len()
    );
    // The stop the pin recorded: its status line's `terminated=` text, the
    // master switch's own message with the pin's typo in it.
    let stop = section
        .terminated()
        .expect("the disabled section records no stop");
    assert_eq!(
        stop, "OSSL Permission Error: All unsafe OSSL funtions disabled",
        "the recording's stop is not the master switch's text"
    );
    match &outcome {
        // The start's answer is the fault's text, and the fault is the kill the
        // shim marked it as (`t_scene_kill` in executor.cpp): without that
        // marking the engine keeps only its generic short string for a
        // `luaL_error`, and this reads "runtime error" instead of the pin's.
        RegionScriptOutcome::Refused(text) => {
            assert_eq!(text, stop, "the start's answer is not the pin's stop")
        }
        other => panic!("the disabled start answered {other:?}"),
    }

    // The stop: the pin's script is Killed with the master switch's text, and
    // Ferroan's counterpart is the kill note carrying it. The says come first,
    // on the sink, in the order the script made them.
    let mut saw_says = Vec::new();
    let mut killed: Option<String> = None;
    // A timeout ends the drain: the sink's notes all arrive with the start's
    // answer, and a disconnected receiver ends it the same way.
    while let Ok(note) = rx.recv_timeout(LINK_INV_SETTLE) {
        match note {
            RegionNote::Says(says) => saw_says.extend(says),
            RegionNote::Killed { message } => {
                assert!(killed.is_none(), "two kill notes arrived");
                killed.replace(message);
            }
            other => panic!("the disabled run's note is not a say or the kill: {other:?}"),
        }
    }
    // The pin's stop shout rides the debug channel, not channel 0, so the
    // public lines are the channel-0 ones and the shout is compared through the
    // recording's own status line instead.
    let public: Vec<HostSay> = saw_says
        .into_iter()
        .filter(|say| say.channel == 0)
        .collect();
    assert_says("disabled", &public, &recorded);
    let message = killed.expect("the disabled script was not killed");
    assert_eq!(message, stop, "the kill's text is not the pin's stop");
    let status = section
        .status
        .as_deref()
        .expect("the disabled section records no status");
    assert!(
        status.contains("RunState=Killed") && status.contains("GeneralEnable=False"),
        "the pin's stopped script is not recorded as killed and disabled: {status}"
    );
    // The removal stopped the script, so the locked card is still there.
    let want_child = section
        .child_items
        .clone()
        .expect("the disabled section records no inventory");
    assert!(
        !want_child.is_empty(),
        "the disabled section's inventory line carries no names"
    );
    assert_eq!(
        frame_items(&frame, recording.child_uuid),
        want_child,
        "the gate stopped the removal, but the child's inventory moved"
    );
}

fn hex_decode(text: &str) -> Vec<u8> {
    assert!(
        text.len().is_multiple_of(2),
        "the hex in the recording has a half byte"
    );
    (0..text.len() / 2)
        .map(|i| u8::from_str_radix(&text[2 * i..2 * i + 2], 16).unwrap())
        .collect()
}

fn link_inv_sha256(bytes: &[u8]) -> String {
    use sha2::{Digest, Sha256};
    Sha256::digest(bytes)
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect()
}
