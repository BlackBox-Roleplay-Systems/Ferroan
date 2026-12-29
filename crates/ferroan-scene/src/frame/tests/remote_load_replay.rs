// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

//! Q452's remote-script-load recording against the pin:
//! `fixtures/script-oracle/remote-load.txt`, written by `tools/script-oracle`
//! from a real Phlox engine on the Tranquillity pin in fourteen sections —
//! the passing load, the pin's refusals in the pin's order, the running-off
//! load, the deprecated call's shout and the setter round trip — replayed
//! here on the Ferroan frame through the region-start path and the frame's
//! own scene-call channel (the bridge's shape, D39: the frame owns the scene
//! state, and the script thread blocks for the answer while this frame
//! thread answers its own request loop).
//!
//! Each section drives the recorded call's exact arguments and compares what
//! the pin recorded: the caller's chat lines byte for byte, the three-second
//! sleep every path of the pin's shared implementation leaves, and — the
//! copy sections — every field of the item the pin's copy lands on the
//! destination, the posted start the region's remote-load worker takes, and
//! the start parameter the engine holds for the copy. The copy sections'
//! "copied" say rides the worker's start: the test consumes the posted job and
//! starts the fixture source itself through the held door the worker posts, as
//! the worker does (Q275's third ruling), and the first drive answers the say.
//!
//! `remote-load.lsl` carries the fifteen sources — the fourteen callers and
//! the setpin section's setter — each behind its `// == <name> ==` marker,
//! and the recording's head hashes every one against them;
//! `remote-load.sha256` covers the recording.
//!
//! The rules the recording cannot carry are tested beside the replay: the
//! refusal order's discriminating swaps (the zero pin before the parse, the
//! self check before the scan, the scan before the Modify gate, the Modify
//! gate before the pin gates), the compact and zero target spellings, the
//! copy's distinctive-field mapping from both sides, the exclusive
//! replacement of a same-name item with the serial it steps twice, the
//! removals the pin's abort paths leave committed (the exhausted name, the
//! free empty name, the cap, the taken item id), Ferroan's own queue-full
//! and task-cap refusals (codes 10 and 11, `docs/found/Q452.md`), each
//! refusal's heard line proved on a real caller script run through the
//! region-start path, so the trampoline's `host_shout` arms ride the
//! production path and not only the frame's answer code, the setter's
//! write-lands-on-the-calling-part, and the internal mismatch answers.
//!
//! What the replay does NOT compare, and why (`docs/found/Q452.md` carries
//! the full list): the stopped section's `start` line and `copy-status` —
//! the pin rez's a running-off copy loaded-held with its instance kept, and
//! Ferroan holds no loaded script, so no start is posted for it; the copy's
//! CreationDate and OldItemID — the recording does not carry them; the
//! engine's `StatusOf` text — no Ferroan counterpart; and the worker's own
//! chat route — the region's chat delivery to the viewer is a later row's, so
//! the replay hands the copy's start a sink of its own and compares the says
//! the drive answers with, which is what the recording carries.

use super::*;
use crate::InventoryItem;
use crate::remote_load::RemoteLoadRez;
use ferroan_scripting::{RegionNote, RegionStart, RunState, SceneArgs, SessionId};

/// The pin the recording is of (REFERENCES.md, `OpenSim-Tranquillity`).
const REMOTE_LOAD_PIN: &str = "7dbaf74dd6d4c520d31875b7e37a31fade29323a";

/// The longest the replay waits for a frame answer.
const REMOTE_LOAD_WAIT: Duration = Duration::from_secs(30);

/// The window the replay gives the remote-load inbox to carry a posted start.
/// A start is posted inside the handler, before the call's own answer, so the
/// window covers thread scheduling only; a refusal pays it and nothing more.
const REMOTE_LOAD_JOB_WAIT: Duration = Duration::from_millis(500);

/// The DEBUG_CHANNEL the pin's shouts ride (the tool's own constant,
/// `Program.cs`): a recorded `error` line is one of these.
const REMOTE_LOAD_DEBUG_CHANNEL: i32 = 2147483647;

/// The scene's fixed uuids, as texts and as the recording names them: the
/// source and owner are the tool's own `Source` and `Owner` constants, the
/// destination, the other owner and the gone target are this set's.
const REMOTE_LOAD_SRC_TEXT: &str = "00000000-0000-0000-0000-000000001111";
const REMOTE_LOAD_OWNER_TEXT: &str = "00000000-0000-0000-0000-000000002222";
const REMOTE_LOAD_DEST_TEXT: &str = "00000000-0000-0000-0000-000004520001";
const REMOTE_LOAD_OTHER_TEXT: &str = "00000000-0000-0000-0000-000004520002";
const REMOTE_LOAD_MISSING_TEXT: &str = "00000000-0000-0000-0000-000004520003";
const REMOTE_LOAD_ZERO_TEXT: &str = "00000000-0000-0000-0000-000000000000";

/// The source item's creator as the recording carries it: the pin's
/// `TaskInventoryItem` leaves `CreatorID` at the zero key (`AddScript` never
/// sets it), and Ferroan holds the creator as the stored text.
const REMOTE_LOAD_CREATOR_TEXT: &str = "00000000-0000-0000-0000-000000000000";

/// The guard scale of the caller template, exact on every axis (Q432c's
/// distinctive scale): the copy, running on the destination part, takes the
/// "copied" branch, and the caller on the source part takes the call.
const REMOTE_LOAD_GUARD_SCALE: [f32; 3] = [2.0, 0.5, 1.25];

/// `AssetType.LSLText`: the asset type the pin's source scan matches and the
/// replay's script items carry.
const REMOTE_LOAD_ASSET_TYPE_LSL: i32 = 10;

/// A non-script asset type for the noscript section's notecard item. The
/// scan matches 10 and nothing else, so any other type answers the same —
/// the pin's own `AssetType.Notecard` rides in a NuGet package whose exact
/// value no reference here carries.
const REMOTE_LOAD_ASSET_TYPE_OTHER: i32 = 4;

/// The replay's fixed item and asset ids, where the pin's rig used random
/// ones (its bytecode cache keys on the asset id): nothing here compares
/// them to the recording, and the copy's fresh id is proved by shape.
const REMOTE_LOAD_LOADER_ITEM: u128 = 0x4520_0011;
const REMOTE_LOAD_LOADER_ASSET: u128 = 0x4520_0012;
const REMOTE_LOAD_CALLER_ITEM: u128 = 0x4520_0013;
const REMOTE_LOAD_NOTECARD_ITEM: u128 = 0x4520_0014;
const REMOTE_LOAD_SETTER_ITEM: u128 = 0x4520_0015;

/// The section the parse is filling: every line but `pin` and the head's
/// `script` lines belongs to the section above it, and a line before any
/// section fails the test.
fn remote_load_current_section(sections: &mut [RemoteLoadSection]) -> &mut RemoteLoadSection {
    sections
        .last_mut()
        .expect("a remote-load.txt line before any section")
}

/// One recorded section: the call's arguments, the caller's wake and state,
/// the section's chat lines in order, the setpin section's two pin readbacks
/// and — the copy sections — every field of the landed copy.
struct RemoteLoadSection {
    name: String,
    engine: String,
    args: RemoteLoadArgs,
    sleep: String,
    state: String,
    lines: Vec<(i32, Vec<u8>)>,
    setpin_part: Option<i32>,
    setpin_other: Option<i32>,
    copy_lines: Vec<String>,
    copy: Option<RemoteLoadCopy>,
}

/// One section's recorded call arguments: the two texts as bytes and the
/// ints — the pin form carries three (pin, running, start), the deprecated
/// form two (running, start).
struct RemoteLoadArgs {
    target: Vec<u8>,
    name: Vec<u8>,
    ints: Vec<i32>,
}

/// The copy's fields as the three copy sections record them, the tool
/// requiring every mapping against the parts and the source item before it
/// writes them (`Scene.Inventory.cs` 2803-2845 at Pin10). The `status` line
/// is the engine's own text: the replay checks its `GeneralEnable` bit
/// against the recorded running flag and compares nothing else (no Ferroan
/// counterpart — `docs/found/Q452.md`).
struct RemoteLoadCopy {
    name: Vec<u8>,
    running: bool,
    owner: Uuid,
    group: Uuid,
    parent_id: Uuid,
    parent_part_id: Uuid,
    creator: Uuid,
    creator_data: Vec<u8>,
    description: Vec<u8>,
    type_: i32,
    inv_type: i32,
    flags: u32,
    perms: [u32; 5],
    perms_mask: i32,
    perms_granter: Uuid,
    experience: Uuid,
    last_owner: Uuid,
    item_shape: bool,
    asset_same: bool,
    status: String,
    start: i32,
}

/// The recording and its two input files, every tie checked: the digest over
/// the recording, the pin, the engine, and each head `script` line's hash
/// against the marker source it names in `remote-load.lsl`.
struct RemoteLoadRecording {
    sections: Vec<RemoteLoadSection>,
    sources: Vec<(String, String)>,
}

impl RemoteLoadRecording {
    fn section(&self, name: &str) -> &RemoteLoadSection {
        self.sections
            .iter()
            .find(|section| section.name == name)
            .unwrap_or_else(|| panic!("the recording holds no {name} section"))
    }

    fn source(&self, name: &str) -> &str {
        self.sources
            .iter()
            .find(|(source, _)| source == name)
            .unwrap_or_else(|| panic!("remote-load.lsl holds no {name} source"))
            .1
            .as_str()
    }

    /// The mirror's own arguments against the recording's: a section whose
    /// recorded call drifted from the mirror fails here, by name, before the
    /// replay drives anything.
    fn assert_args(&self, name: &str, target: &str, item: &str, ints: &[i32]) {
        let section = self.section(name);
        assert_eq!(
            section.args.target,
            target.as_bytes(),
            "the {name} section's recorded target is not the mirror's"
        );
        assert_eq!(
            section.args.name,
            item.as_bytes(),
            "the {name} section's recorded item name is not the mirror's"
        );
        assert_eq!(
            section.args.ints, ints,
            "the {name} section's recorded ints are not the mirror's"
        );
    }
}
/// One word of a line, or a failure naming the line's field.
fn remote_load_word<'a>(words: &mut impl Iterator<Item = &'a str>, what: &str) -> &'a str {
    words
        .next()
        .unwrap_or_else(|| panic!("the {what} is missing its word"))
}

/// A number word, or a failure naming it.
fn remote_load_number<T: std::str::FromStr>(word: &str, what: &str) -> T
where
    T::Err: std::fmt::Display,
{
    word.parse()
        .unwrap_or_else(|error| panic!("a {what} is not a number: {word}: {error}"))
}

/// A dashed uuid word, or a failure naming it.
fn remote_load_uuid_word(word: &str, what: &str) -> Uuid {
    Uuid::parse_str(word).unwrap_or_else(|error| panic!("a {what} is not a uuid: {word}: {error}"))
}

/// One copy line's collected field: the key and the rest of the line.
fn remote_load_copy_fields(line: &str) -> (&str, String) {
    let mut words = line.split(' ');
    let key = remote_load_word(&mut words, "copy line");
    let rest = words.collect::<Vec<_>>().join(" ");
    (key, rest)
}

/// The copy block's lines into the section's copy, every field required: the
/// recording writes them together, and the tool required every mapping
/// before it wrote any.
fn remote_load_build_copy(lines: &[String]) -> RemoteLoadCopy {
    let mut name = None;
    let mut running = None;
    let mut owner = None;
    let mut group = None;
    let mut parent_id = None;
    let mut parent_part_id = None;
    let mut creator = None;
    let mut creator_data = None;
    let mut description = None;
    let mut type_ = None;
    let mut inv_type = None;
    let mut flags = None;
    let mut perms = None;
    let mut perms_mask = None;
    let mut perms_granter = None;
    let mut experience = None;
    let mut last_owner = None;
    let mut item_shape = None;
    let mut asset_same = None;
    let mut status = None;
    for line in lines {
        let (key, rest) = remote_load_copy_fields(line);
        let mut words = rest.split(' ').filter(|word| !word.is_empty());
        match key {
            "name" => name = Some(hex_decode(remote_load_word(&mut words, "copy name line"))),
            "running" => {
                running = Some(match remote_load_word(&mut words, "copy running line") {
                    "yes" => true,
                    "no" => false,
                    other => panic!("a copy running line is {other}, not yes or no"),
                })
            }
            "owner" => {
                owner = Some(remote_load_uuid_word(
                    remote_load_word(&mut words, "copy owner line"),
                    "copy owner",
                ))
            }
            "group" => {
                group = Some(remote_load_uuid_word(
                    remote_load_word(&mut words, "copy group line"),
                    "copy group",
                ))
            }
            "parent-id" => {
                parent_id = Some(remote_load_uuid_word(
                    remote_load_word(&mut words, "copy parent-id line"),
                    "copy parent-id",
                ))
            }
            "parent-part-id" => {
                parent_part_id = Some(remote_load_uuid_word(
                    remote_load_word(&mut words, "copy parent-part-id line"),
                    "copy parent-part-id",
                ))
            }
            "creator" => {
                creator = Some(remote_load_uuid_word(
                    remote_load_word(&mut words, "copy creator line"),
                    "copy creator",
                ))
            }
            // The pin's loader item carries the constructor's empty
            // CreatorData and an empty Description, and the tool writes an
            // empty text as the bare key — the missing word is the empty
            // bytes, as in the creation and format-strings recordings.
            "creator-data" => {
                creator_data = Some(match words.next() {
                    Some(word) => hex_decode(word),
                    None => Vec::new(),
                })
            }
            "description" => {
                description = Some(match words.next() {
                    Some(word) => hex_decode(word),
                    None => Vec::new(),
                })
            }
            "type" => {
                type_ = Some(remote_load_number(
                    remote_load_word(&mut words, "copy type line"),
                    "copy type",
                ))
            }
            "inv-type" => {
                inv_type = Some(remote_load_number(
                    remote_load_word(&mut words, "copy inv-type line"),
                    "copy inv-type",
                ))
            }
            "flags" => {
                flags = Some(remote_load_number(
                    remote_load_word(&mut words, "copy flags line"),
                    "copy flags",
                ))
            }
            "perms" => {
                let mut five = [0u32; 5];
                for slot in five.iter_mut() {
                    *slot = remote_load_number(
                        remote_load_word(&mut words, "copy perms line"),
                        "copy perms word",
                    );
                }
                perms = Some(five);
            }
            "perms-mask" => {
                perms_mask = Some(remote_load_number(
                    remote_load_word(&mut words, "copy perms-mask line"),
                    "copy perms-mask",
                ))
            }
            "perms-granter" => {
                perms_granter = Some(remote_load_uuid_word(
                    remote_load_word(&mut words, "copy perms-granter line"),
                    "copy perms-granter",
                ))
            }
            "experience" => {
                experience = Some(remote_load_uuid_word(
                    remote_load_word(&mut words, "copy experience line"),
                    "copy experience",
                ))
            }
            "last-owner" => {
                last_owner = Some(remote_load_uuid_word(
                    remote_load_word(&mut words, "copy last-owner line"),
                    "copy last-owner",
                ))
            }
            "item-shape" => {
                item_shape = Some(match remote_load_word(&mut words, "copy item-shape line") {
                    "yes" => true,
                    other => panic!("a copy item-shape line is {other}, not yes"),
                })
            }
            "asset" => {
                assert_eq!(
                    remote_load_word(&mut words, "copy asset line"),
                    "same",
                    "a copy asset line is not the asset-same line"
                );
                asset_same = Some(match remote_load_word(&mut words, "copy asset line") {
                    "yes" => true,
                    other => panic!("a copy asset-same line is {other}, not yes"),
                });
            }
            "status" => status = Some(rest.to_owned()),
            other => panic!("unknown copy field {other} in remote-load.txt"),
        }
        if key != "status" {
            assert!(
                words.next().is_none(),
                "a copy line has extra words: {line}"
            );
        }
    }
    RemoteLoadCopy {
        name: name.expect("the copy section records no name"),
        running: running.expect("the copy section records no running flag"),
        owner: owner.expect("the copy section records no owner"),
        group: group.expect("the copy section records no group"),
        parent_id: parent_id.expect("the copy section records no parent id"),
        parent_part_id: parent_part_id.expect("the copy section records no parent-part id"),
        creator: creator.expect("the copy section records no creator"),
        creator_data: creator_data.expect("the copy section records no creator data"),
        description: description.expect("the copy section records no description"),
        type_: type_.expect("the copy section records no type"),
        inv_type: inv_type.expect("the copy section records no inv type"),
        flags: flags.expect("the copy section records no flags"),
        perms: perms.expect("the copy section records no permission words"),
        perms_mask: perms_mask.expect("the copy section records no perms mask"),
        perms_granter: perms_granter.expect("the copy section records no perms granter"),
        experience: experience.expect("the copy section records no experience"),
        last_owner: last_owner.expect("the copy section records no last owner"),
        item_shape: item_shape.expect("the copy section records no item shape"),
        asset_same: asset_same.expect("the copy section records no asset-same line"),
        status: status.expect("the copy section records no status"),
        start: 0,
    }
}

/// The recording and its two input files, every tie checked: the digest over
/// the recording, the pin, the head's fifteen `script` hashes against the
/// marker sources of `remote-load.lsl`, and the fourteen sections in the
/// pin's order of refusals.
fn remote_load_recording() -> RemoteLoadRecording {
    let text = include_str!("../../../../../fixtures/script-oracle/remote-load.txt");
    let digest = include_str!("../../../../../fixtures/script-oracle/remote-load.sha256");
    assert_eq!(
        remote_load_sha256(text.as_bytes()),
        digest.trim(),
        "the digest does not cover the recording"
    );
    let sources = remote_load_lsl_sources();

    let mut sections: Vec<RemoteLoadSection> = Vec::new();
    let mut hashes: Vec<(String, String)> = Vec::new();
    for line in text.lines() {
        let mut words = line.split(' ');
        match words.next() {
            Some("pin") => {
                assert_eq!(
                    words.next(),
                    Some(REMOTE_LOAD_PIN),
                    "remote-load.txt is not the recording at the pin"
                );
                assert!(words.next().is_none(), "a pin line has extra words");
            }
            Some("script") => {
                assert!(
                    sections.is_empty(),
                    "a script line follows the sections: {line}"
                );
                let name = remote_load_word(&mut words, "script line").to_owned();
                let hash = remote_load_word(&mut words, "script line").to_owned();
                assert!(words.next().is_none(), "a script line has extra words");
                hashes.push((name, hash));
            }
            Some("section") => {
                let name = remote_load_word(&mut words, "section line").to_owned();
                assert!(words.next().is_none(), "a section line has extra words");
                sections.push(RemoteLoadSection {
                    name,
                    engine: String::new(),
                    args: RemoteLoadArgs {
                        target: Vec::new(),
                        name: Vec::new(),
                        ints: Vec::new(),
                    },
                    sleep: String::new(),
                    state: String::new(),
                    lines: Vec::new(),
                    setpin_part: None,
                    setpin_other: None,
                    copy_lines: Vec::new(),
                    copy: None,
                });
            }
            Some("engine") => {
                let engine = remote_load_word(&mut words, "engine line").to_owned();
                assert!(words.next().is_none(), "an engine line has extra words");
                remote_load_current_section(&mut sections).engine = engine;
            }
            Some("args") => {
                let section = remote_load_current_section(&mut sections);
                section.args.target = hex_decode(remote_load_word(&mut words, "args line"));
                section.args.name = hex_decode(remote_load_word(&mut words, "args line"));
                for word in words.by_ref() {
                    section.args.ints.push(remote_load_number(word, "args int"));
                }
                assert!(
                    matches!(section.args.ints.len(), 2 | 3),
                    "an args line carries {} ints, not the pin form's three or the deprecated form's two",
                    section.args.ints.len()
                );
            }
            Some("sleep") => {
                let sleep = remote_load_word(&mut words, "sleep line").to_owned();
                assert!(words.next().is_none(), "a sleep line has extra words");
                remote_load_current_section(&mut sections).sleep = sleep;
            }
            Some("state") => {
                let state = remote_load_word(&mut words, "state line").to_owned();
                assert!(words.next().is_none(), "a state line has extra words");
                remote_load_current_section(&mut sections).state = state;
            }
            Some("setpin-part") => {
                let pin = remote_load_number(
                    remote_load_word(&mut words, "setpin-part line"),
                    "setpin pin",
                );
                assert!(words.next().is_none(), "a setpin-part line has extra words");
                remote_load_current_section(&mut sections).setpin_part = Some(pin);
            }
            Some("setpin-other") => {
                let pin = remote_load_number(
                    remote_load_word(&mut words, "setpin-other line"),
                    "setpin pin",
                );
                assert!(
                    words.next().is_none(),
                    "a setpin-other line has extra words"
                );
                remote_load_current_section(&mut sections).setpin_other = Some(pin);
            }
            Some("said") => {
                let channel =
                    remote_load_number(remote_load_word(&mut words, "said line"), "said channel");
                let bytes = hex_decode(remote_load_word(&mut words, "said line"));
                assert!(words.next().is_none(), "a said line has extra words");
                remote_load_current_section(&mut sections)
                    .lines
                    .push((channel, bytes));
            }
            Some("error") => {
                let bytes = hex_decode(remote_load_word(&mut words, "error line"));
                assert!(words.next().is_none(), "an error line has extra words");
                remote_load_current_section(&mut sections)
                    .lines
                    .push((REMOTE_LOAD_DEBUG_CHANNEL, bytes));
            }
            Some("copy") => {
                let rest = words.collect::<Vec<_>>().join(" ");
                remote_load_current_section(&mut sections)
                    .copy_lines
                    .push(rest);
            }
            Some("copy-status") => {
                // The engine-side status of the copy, carried into the copy
                // block as its `status` field: the recording writes the line
                // beside the block it describes, and the build reads every
                // field together.
                let rest = words.collect::<Vec<_>>().join(" ");
                remote_load_current_section(&mut sections)
                    .copy_lines
                    .push(format!("status {rest}"));
            }
            Some("start") => {
                let section = remote_load_current_section(&mut sections);
                let start = remote_load_number(remote_load_word(&mut words, "start line"), "start");
                assert!(words.next().is_none(), "a start line has extra words");
                let mut copy = remote_load_build_copy(&section.copy_lines);
                copy.start = start;
                section.copy = Some(copy);
            }
            _ => panic!("unknown line in remote-load.txt: {line}"),
        }
    }

    let names: Vec<&str> = sections.iter().map(|s| s.name.as_str()).collect();
    assert_eq!(
        names,
        [
            "match",
            "zeropin",
            "badkey",
            "missing",
            "missingcompact",
            "otherowner",
            "self",
            "noscript",
            "nomodify",
            "nopin",
            "mismatch",
            "stopped",
            "deprecated",
            "setpin"
        ],
        "the recording's sections are not the fourteen in the pin's order"
    );

    // The head's hashes against the marker sources: every section's caller,
    // and the setpin section's setter after it.
    let mut expected: Vec<String> = names.iter().map(|name| (*name).to_owned()).collect();
    expected.push("setpin-set".to_owned());
    assert_eq!(
        hashes.len(),
        expected.len(),
        "the recording's head hashes {} sources, the input holds {}",
        hashes.len(),
        expected.len()
    );
    for (index, (name, hash)) in hashes.iter().enumerate() {
        assert_eq!(
            name,
            &expected[index],
            "the head's script {} is not {}",
            index + 1,
            expected[index]
        );
        let source = sources
            .iter()
            .find(|(source, _)| source == name)
            .unwrap_or_else(|| panic!("remote-load.lsl holds no {name} source"));
        assert_eq!(
            remote_load_sha256(source.1.as_bytes()),
            hash.as_str(),
            "the head's {name} hash is not the source's"
        );
    }

    // The copy sections and their recorded copies: exactly the three.
    let copy_names: Vec<&str> = sections
        .iter()
        .filter(|section| section.copy.is_some())
        .map(|section| section.name.as_str())
        .collect();
    assert_eq!(
        copy_names,
        ["match", "stopped", "setpin"],
        "the sections that record a copy are not the three the design lands"
    );
    for section in &sections {
        assert!(
            !section.engine.is_empty(),
            "the {} section records no engine",
            section.name
        );
        assert!(
            !section.args.target.is_empty(),
            "the {} section records no target",
            section.name
        );
        assert!(
            !section.sleep.is_empty(),
            "the {} section records no sleep",
            section.name
        );
        assert!(
            !section.state.is_empty(),
            "the {} section records no state",
            section.name
        );
    }
    let setpin = sections
        .iter()
        .find(|s| s.name == "setpin")
        .expect("the setpin section");
    assert!(
        setpin.setpin_part.is_some() && setpin.setpin_other.is_some(),
        "the setpin section records no pin readbacks"
    );
    for section in &sections {
        if section.name == "setpin" {
            // The one section the readbacks belong to, asserted above.
            continue;
        }
        assert!(
            section.setpin_part.is_none() && section.setpin_other.is_none(),
            "a pin readback is recorded outside the setpin section"
        );
    }

    RemoteLoadRecording { sections, sources }
}

/// `remote-load.lsl`: the fifteen sources, each behind its
/// `// == <name> ==` marker line, in the head's order.
fn remote_load_lsl_sources() -> Vec<(String, String)> {
    let text = include_str!("../../../../../fixtures/script-oracle/remote-load.lsl");
    let mut out: Vec<(String, String)> = Vec::new();
    let mut name: Option<String> = None;
    let mut body = String::new();
    for line in text.lines() {
        if let Some(rest) = line.strip_prefix("// == ")
            && let Some(marker) = rest.strip_suffix(" ==")
        {
            if let Some(previous) = name.take() {
                out.push((previous, std::mem::take(&mut body)));
            }
            name = Some(marker.to_owned());
            continue;
        }
        body.push_str(line);
        body.push('\n');
    }
    if let Some(previous) = name {
        out.push((previous, body));
    }
    assert!(!out.is_empty(), "remote-load.lsl holds no marker");
    out
}

/// A uuid from its text, or a failure naming it.
fn remote_load_uuid(text: &str) -> Uuid {
    Uuid::parse_str(text).unwrap_or_else(|error| panic!("{text} is not a uuid: {error}"))
}

/// The destination the passing sections build: the owner, the pin and the
/// Modify bit the section's mirror names, at the guard scale (Q432c's
/// distinctive scale, exact on every axis) and the recording's fixed uuid.
struct RemoteLoadDest {
    owner: Uuid,
    pin: i32,
    modify: bool,
}

fn remote_load_passing_dest() -> RemoteLoadDest {
    RemoteLoadDest {
        owner: remote_load_uuid(REMOTE_LOAD_OWNER_TEXT),
        pin: 99,
        modify: true,
    }
}

/// The source's item of the recording's loader role: the script the scan
/// finds, a notecard of the name the scan skips, a caller under another name
/// (the self section carries no item of the name at all), or nothing.
enum RemoteLoadLoader {
    Script,
    Notecard,
    Caller,
}

/// One section's scene shape, as the recording's run builds it.
struct RemoteLoadMirror {
    dest: Option<RemoteLoadDest>,
    loader: RemoteLoadLoader,
    setter: bool,
    copy: bool,
    job: bool,
}

/// The stored scene the replay builds: the frame, and the source part's
/// items exactly as built, for the untouched-source compare.
struct RemoteLoadScene {
    frame: TerrainFrame,
    src_items: Vec<InventoryItem>,
}

/// One stored part: a blank part with the given uuid, owner, scale, name and
/// pin, holding the Modify bit when the section grants it.
fn remote_load_part(
    uuid: Uuid,
    owner: Uuid,
    scale: [f32; 3],
    name: &str,
    pin: i32,
    modify: bool,
) -> ObjectPart {
    let mut part = crate::xml::blank_part();
    part.uuid = uuid;
    part.owner_id = owner;
    part.shape.scale = scale;
    part.name = name.to_owned();
    part.script_access_pin = pin;
    if modify {
        part.owner_mask |= ferroan_types::PERM_MODIFY;
    }
    part
}

/// The source's script item: the pin's `AddScript` shape — the name, the
/// script's two type words, and the constructor's defaults for everything
/// else, which the stored row's blank carries at the pin's own values (the
/// five permission words at the full mask, the flags, the granter and the
/// mask at zero, the running flag true, the creator at the zero key).
fn remote_load_loader_item() -> InventoryItem {
    let mut item = crate::xml::blank_item(1);
    item.item_id = Uuid::from_u128(REMOTE_LOAD_LOADER_ITEM);
    item.asset_id = Uuid::from_u128(REMOTE_LOAD_LOADER_ASSET);
    item.name = "loader".to_owned();
    item.creator_id = REMOTE_LOAD_CREATOR_TEXT.to_owned();
    item.inv_type = INV_TYPE_LSL;
    item.asset_type = REMOTE_LOAD_ASSET_TYPE_LSL;
    item
}

/// The caller item of the sections whose loader role is not the script of
/// the name: stored and started under its own name, so the scan's compare
/// does not meet it.
fn remote_load_caller_item() -> InventoryItem {
    let mut item = crate::xml::blank_item(1);
    item.item_id = Uuid::from_u128(REMOTE_LOAD_CALLER_ITEM);
    item.name = "caller".to_owned();
    item.inv_type = INV_TYPE_LSL;
    item.asset_type = REMOTE_LOAD_ASSET_TYPE_LSL;
    item
}

/// The noscript section's notecard: the name the call asks for, on an asset
/// type that is not the script's, which the pin's scan skips (3023).
fn remote_load_notecard_item() -> InventoryItem {
    let mut item = crate::xml::blank_item(1);
    item.item_id = Uuid::from_u128(REMOTE_LOAD_NOTECARD_ITEM);
    item.name = "loader".to_owned();
    item.asset_type = REMOTE_LOAD_ASSET_TYPE_OTHER;
    item
}

/// The setpin section's setter item on the destination part: stored and
/// running, the region start's own preconditions.
fn remote_load_setter_item() -> InventoryItem {
    let mut item = crate::xml::blank_item(1);
    item.item_id = Uuid::from_u128(REMOTE_LOAD_SETTER_ITEM);
    item.name = "setter".to_owned();
    item.inv_type = INV_TYPE_LSL;
    item.asset_type = REMOTE_LOAD_ASSET_TYPE_LSL;
    item
}

/// The section's stored scene: the source part at the default scale holding
/// the loader role's items, and — when the mirror carries one — the
/// destination part at the guard scale in its own root, as the pin's scene
/// builds both parts. Returned with the groups and the source part's items
/// exactly as built, so the two frame doors below hand the same store to the
/// two configs that differ only in the engine's chat switch.
fn remote_load_stored(
    loader: RemoteLoadLoader,
    dest: Option<RemoteLoadDest>,
    setter: bool,
) -> (Vec<ObjectGroup>, Vec<InventoryItem>) {
    let mut src = remote_load_part(
        remote_load_uuid(REMOTE_LOAD_SRC_TEXT),
        remote_load_uuid(REMOTE_LOAD_OWNER_TEXT),
        [1.0, 1.0, 1.0],
        "Prim",
        0,
        true,
    );
    let mut src_items: Vec<InventoryItem> = Vec::new();
    match loader {
        RemoteLoadLoader::Script => {
            let item = remote_load_loader_item();
            src_items.push(item.clone());
            src.items.push(item);
        }
        RemoteLoadLoader::Notecard => {
            let caller = remote_load_caller_item();
            let notecard = remote_load_notecard_item();
            src_items.push(caller.clone());
            src_items.push(notecard.clone());
            src.items.push(caller);
            src.items.push(notecard);
        }
        RemoteLoadLoader::Caller => {
            let caller = remote_load_caller_item();
            src_items.push(caller.clone());
            src.items.push(caller);
        }
    }
    let mut groups = vec![ObjectGroup {
        from_item_id: Uuid::nil(),
        rez_parameter: None,
        parts: vec![src],
    }];
    if let Some(dest) = dest {
        let mut dest_part = remote_load_part(
            remote_load_uuid(REMOTE_LOAD_DEST_TEXT),
            dest.owner,
            REMOTE_LOAD_GUARD_SCALE,
            "Target",
            dest.pin,
            dest.modify,
        );
        if setter {
            dest_part.items.push(remote_load_setter_item());
        }
        groups.push(ObjectGroup {
            from_item_id: Uuid::nil(),
            rez_parameter: None,
            parts: vec![dest_part],
        });
    }
    (groups, src_items)
}

/// The section's scene: [`remote_load_stored`] on a frame built the way the
/// fourteen replays build one. `with_objects` takes no config and hands the
/// scene `default_jolt_config`, which carries `[InWorldz.Phlox]
/// ChatThrottle = false` (`crates/ferroan-scene/src/frame.rs` 15999-16002).
/// That is **not** the switch the recordings were taken under: the pin's own
/// engine ran with `ChatThrottle` at its declared default `true`
/// (`PhloxEngine.cs` 184-185 and 303-304, whose comment reads "Halcyon's
/// anti-abuse slowdowns, on by default"), and the figure all fourteen
/// sections of `remote-load.txt` carry — `sleep 3000` beside `state
/// Sleeping`, fourteen of fourteen — is the pin's direct `ScriptSleep(3000)`
/// at `LSLSystemAPI.cs` 3073, under its own comment that the delay happens
/// "even if the script pin or permissions were wrong" (3072), which no
/// throttle switch governs. So the rig's setting cannot move the number this
/// file asserts (1294) or reads at 1363, and the pause is measured with the
/// switch **on** in [`remote_load_throttled_scene`] below. The span this doc
/// used to cite for the pin's harness, `frame.rs` 15445-15448, resolved to
/// terrain-height code at `827095fcc22388f12d6c86a3b208aba4481ddecb` and to
/// interest-list culling at the merge and on `origin/main`, and is dropped
/// rather than re-pointed at a line guessed from the shift.
fn remote_load_scene(
    loader: RemoteLoadLoader,
    dest: Option<RemoteLoadDest>,
    setter: bool,
) -> RemoteLoadScene {
    let (groups, src_items) = remote_load_stored(loader, dest, setter);
    let frame = TerrainFrame::with_objects(None, Arc::new(groups), None)
        .expect("the frame builds the section's scene");
    RemoteLoadScene { frame, src_items }
}

/// The same stored scene on a frame whose engine chat switch is **on** (Q275's
/// third ruling): `with_object_settings` and the ini that turns `ChatThrottle`
/// on, which is what installs `EngineThrottles`' chat switch at the frame's
/// open (`scene_open.rs` 213) and so makes every chat call park its handler on
/// the pin's `ChatSleep`. A copy this frame starts speaks one line per pause
/// and no more, which is what the three runs below measure.
fn remote_load_throttled_scene(
    loader: RemoteLoadLoader,
    dest: Option<RemoteLoadDest>,
    setter: bool,
) -> RemoteLoadScene {
    let (groups, src_items) = remote_load_stored(loader, dest, setter);
    let config =
        Config::parse("[Startup]\nphysics = Jolt\n\n[InWorldz.Phlox]\nChatThrottle = true\n")
            .expect("the region config parses");
    let frame = TerrainFrame::with_object_settings(
        None,
        None,
        Arc::new(groups),
        None,
        PhysicsScaleLimits::default(),
        true,
        true,
        String::new(),
        config,
    )
    .expect("the frame builds the section's scene");
    RemoteLoadScene { frame, src_items }
}

/// The region start of one stored item through the frame: the production
/// path's — the frame's `StartRegionScript` handler, the script thread's
/// region-start command with the part's owner as the scene context, and the
/// scene calls answered on the frame thread, in frame order (D39).
fn remote_load_start(
    frame: &TerrainFrame,
    part: Uuid,
    item: Uuid,
    asset: Uuid,
    source: &str,
) -> RegionScriptOutcome {
    let (tx, _rx) = mpsc::channel();
    let sink: RegionSink = Box::new(move |note| {
        let _ = tx.send(note);
    });
    frame
        .start_region_script(
            RegionScriptItem {
                item_id: item,
                part_id: part,
                asset_id: asset,
            },
            source.as_bytes(),
            true,
            sink,
            shipped_layout(),
        )
        .expect("the frame is running")
        .blocking_wait()
        .expect("the frame answers the start")
}

/// The copy's start through the door the region's remote-load worker posts
/// (Q275's third ruling): the held `StartRegionScript` the worker's job names
/// — the destination part's uuid, the copied item's id, the fetched asset and
/// the call's parameter — with a sink standing in for the region's chat route
/// and the parcel gate as `docs/found/Q452.md` records it. The one-shot
/// `rez_remote_load_script` this replaced kept no session, so a `state_entry`
/// that speaks more than a few times was answered unfinished; the held door
/// parks on the script's own sleep and the scheduler drives it on.
///
/// The sink's notes channel comes back with the outcome: the replay's
/// sections read the first drive's says off the outcome alone, and the pause
/// runs below read the outbox's later lines — the ones the drives after the
/// first park and resume write — off the notes.
fn remote_load_copy_start(
    frame: &TerrainFrame,
    job: &RemoteLoadRez,
    source: &str,
) -> (RegionScriptOutcome, Receiver<RegionNote>) {
    let (tx, notes) = mpsc::channel();
    let sink: RegionSink = Box::new(move |note| {
        let _ = tx.send(note);
    });
    let outcome = frame
        .start_remote_load_script(
            RegionScriptItem {
                item_id: job.item_id,
                part_id: job.part,
                asset_id: job.asset_id,
            },
            source.as_bytes(),
            true,
            sink,
            shipped_layout(),
            job.start_param,
        )
        .expect("the frame is running")
        .blocking_wait()
        .expect("the frame answers the start");
    (outcome, notes)
}

/// The starts the inbox carries within the window, up to `count`: the
/// posted job the section's replay consumes as the worker does. A start is
/// posted inside the handler before the call's own answer, so the window
/// covers scheduling only; an empty answer is the section's negative proof.
/// The waiter gives up at the window's end and its thread ends with it: a
/// waiter left blocked on the inbox would outlive the call that stopped
/// waiting on it, holding the receiver for the life of the process.
fn jobs_n(
    mut inbox: tokio::sync::mpsc::Receiver<RemoteLoadRez>,
    count: usize,
    window: Duration,
) -> Vec<RemoteLoadRez> {
    let (tx, out) = mpsc::channel();
    std::thread::spawn(move || {
        let mut jobs = Vec::new();
        let deadline = std::time::Instant::now() + window;
        while jobs.len() < count {
            match inbox.try_recv() {
                Ok(job) => jobs.push(job),
                Err(tokio::sync::mpsc::error::TryRecvError::Empty) => {
                    if std::time::Instant::now() >= deadline {
                        break;
                    }
                    std::thread::sleep(Duration::from_millis(1));
                }
                Err(tokio::sync::mpsc::error::TryRecvError::Disconnected) => break,
            }
        }
        let _ = tx.send(jobs);
    });
    out.recv_timeout(window).unwrap_or_default()
}

/// One scene call on the frame's request channel — the bridge's own shape —
/// and the answer the frame's loop gave.
fn remote_load_call(
    frame: &TerrainFrame,
    func: i32,
    owner: Uuid,
    texts: Vec<Vec<u8>>,
    ints: Vec<i32>,
) -> SceneAnswer {
    let (tx, rx) = mpsc::channel();
    frame
        .request(Request::ScriptScene {
            call: SceneCall {
                func,
                session: SessionId::Item(Uuid::nil()),
                owner: SceneOwner::Part(owner),
                item: None,
                args: SceneArgs {
                    texts,
                    ints,
                    ..SceneArgs::default()
                },
            },
            reply: tx,
        })
        .expect("the frame is running");
    rx.recv_timeout(REMOTE_LOAD_WAIT)
        .expect("the frame did not answer")
}

/// Every recorded chat line against the run's says, byte for byte: the
/// channel and the order are all the pin's, and the shout's "Script error: "
/// prefix rides the recorded text (ShoutError 658-663 at Pin10).
fn assert_say_lines(what: &str, recorded: &[(i32, Vec<u8>)], got: &[HostSay]) {
    assert_eq!(
        got.len(),
        recorded.len(),
        "the {what} section said {} lines, the pin recorded {}",
        got.len(),
        recorded.len()
    );
    for ((channel, want), say) in recorded.iter().zip(got) {
        assert_eq!(
            say.channel, *channel,
            "the {what} section said on channel {}, the pin recorded {}",
            say.channel, channel
        );
        assert_eq!(
            &say.message,
            want,
            "the {what} section: Ferroan says {:?}, the pin recorded {:?}",
            String::from_utf8_lossy(&say.message),
            String::from_utf8_lossy(want)
        );
    }
}

/// Every recorded copy field against the landed item and the source it
/// copied from. The `start` line is not here: the job sections compare it
/// through the thread's probe at the call site, and the stopped section's
/// recording carries a start the pin's loaded-held instance holds and
/// Ferroan never posts (`docs/found/Q452.md`).
fn assert_copy(
    what: &str,
    recorded: &RemoteLoadCopy,
    copy: &InventoryItem,
    src_item: &InventoryItem,
) {
    assert!(
        recorded.item_shape,
        "the recording's copy shape is not the pin's fresh random key"
    );
    assert!(
        recorded.asset_same,
        "the recording's copy asset is not the source item's"
    );
    assert_eq!(
        copy.name.as_bytes(),
        recorded.name.as_slice(),
        "the {what} copy's name is not the recording's"
    );
    assert_eq!(
        copy.running, recorded.running,
        "the {what} copy's running flag is not the recording's"
    );
    assert_eq!(
        copy.owner_id, recorded.owner,
        "the {what} copy's owner is not the recording's"
    );
    assert_eq!(
        copy.group_id, recorded.group,
        "the {what} copy's group is not the recording's"
    );
    assert_eq!(
        copy.parent_id, recorded.parent_id,
        "the {what} copy's parent id is not the recording's"
    );
    assert_eq!(
        copy.parent_part_id, recorded.parent_part_id,
        "the {what} copy's parent-part id is not the recording's"
    );
    assert_eq!(
        copy.creator_id, src_item.creator_id,
        "the {what} copy's creator is not the source item's"
    );
    assert_eq!(
        copy.creator_id,
        recorded.creator.to_string(),
        "the {what} copy's creator is not the recording's"
    );
    let creator_data: &[u8] = copy
        .xml_creator_data
        .as_deref()
        .map(str::as_bytes)
        .unwrap_or(b"");
    assert_eq!(
        creator_data,
        recorded.creator_data.as_slice(),
        "the {what} copy's creator data is not the recording's"
    );
    assert_eq!(
        copy.description.as_bytes(),
        recorded.description.as_slice(),
        "the {what} copy's description is not the recording's"
    );
    assert_eq!(
        copy.asset_type, recorded.type_,
        "the {what} copy's asset type is not the recording's"
    );
    assert_eq!(
        copy.inv_type, recorded.inv_type,
        "the {what} copy's inventory type is not the recording's"
    );
    assert_eq!(
        copy.flags, recorded.flags,
        "the {what} copy's flags are not the recording's"
    );
    assert_eq!(
        [
            copy.base_permissions,
            copy.current_permissions,
            copy.next_permissions,
            copy.everyone_permissions,
            copy.group_permissions
        ],
        recorded.perms,
        "the {what} copy's permission words are not the recording's"
    );
    assert_eq!(
        copy.perms_mask, recorded.perms_mask,
        "the {what} copy's perms mask is not the recording's"
    );
    assert_eq!(
        copy.perms_granter, recorded.perms_granter,
        "the {what} copy's perms granter is not the recording's"
    );
    assert_eq!(
        copy.experience_id, recorded.experience,
        "the {what} copy's experience is not the recording's"
    );
    assert_eq!(
        copy.last_owner_id, recorded.last_owner,
        "the {what} copy's last owner is not the recording's"
    );
    assert_eq!(
        copy.asset_id, src_item.asset_id,
        "the {what} copy's asset is not the source item's"
    );
    assert_ne!(
        copy.item_id, src_item.item_id,
        "the {what} copy kept the source item's id"
    );
    assert!(
        remote_load_is_uuid_v4(copy.item_id),
        "the {what} copy's item id is not the pin's fresh random key's shape"
    );
    assert!(
        recorded.status.contains(if recorded.running {
            "GeneralEnable=True"
        } else {
            "GeneralEnable=False"
        }),
        "the recording's copy status is not the running flag's engine-side effect: {}",
        recorded.status
    );
}

/// The pin's fresh-key shape for the copy's item id (`Scene.Inventory.cs`
/// 2805 at Pin10, `UUID.Random`): the dashed text, and the version and
/// variant nibbles a version-4 key carries.
fn remote_load_is_uuid_v4(id: Uuid) -> bool {
    let text = id.to_string();
    if text.len() != 36 {
        return false;
    }
    for (index, ch) in text.chars().enumerate() {
        if matches!(index, 8 | 13 | 18 | 23) {
            if ch != '-' {
                return false;
            }
        } else if !ch.is_ascii_hexdigit() {
            return false;
        }
    }
    let bytes = text.as_bytes();
    bytes[14] == b'4' && matches!(bytes[19], b'8' | b'9' | b'a' | b'b')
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

fn remote_load_sha256(bytes: &[u8]) -> String {
    use sha2::{Digest, Sha256};
    Sha256::digest(bytes)
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect()
}

/// One section's replay: the scene the recording built, the caller's
/// region start with its recorded chat and sleep, the posted start the
/// worker takes (or its absence), the copy's every field, the copy's run
/// under the destination's routing, and the source part untouched.
fn replay_section(name: &str, mirror: RemoteLoadMirror) {
    let recording = remote_load_recording();
    let section = recording.section(name);
    assert_eq!(
        section.engine, "InWorldz.Phlox",
        "the {name} section was not recorded on the pinned Phlox engine"
    );
    assert_eq!(
        section.sleep, "3000",
        "the {name} section's call slept {} ms, not the pin's 3000",
        section.sleep
    );
    assert_eq!(
        section.state, "Sleeping",
        "the {name} section's caller is in state {}, not Sleeping",
        section.state
    );
    let source = recording.source(name);

    // The caller's own start: the section's loader item when the mirror's
    // source part holds one, the caller item and no asset otherwise. Read
    // before the scene takes the loader.
    let (start_item, start_asset) = match mirror.loader {
        RemoteLoadLoader::Script => (
            Uuid::from_u128(REMOTE_LOAD_LOADER_ITEM),
            Uuid::from_u128(REMOTE_LOAD_LOADER_ASSET),
        ),
        RemoteLoadLoader::Notecard | RemoteLoadLoader::Caller => {
            (Uuid::from_u128(REMOTE_LOAD_CALLER_ITEM), Uuid::nil())
        }
    };

    let scene = remote_load_scene(mirror.loader, mirror.dest, mirror.setter);
    let frame = &scene.frame;
    let inbox = frame
        .remote_load_inbox()
        .expect("the frame holds the remote-load inbox");

    // The setpin section's setter first: the pin write on the part that
    // runs it, before the caller's load reads the gate (2961-2964).
    if mirror.setter {
        let setter = remote_load_start(
            frame,
            remote_load_uuid(REMOTE_LOAD_DEST_TEXT),
            Uuid::from_u128(REMOTE_LOAD_SETTER_ITEM),
            Uuid::nil(),
            recording.source("setpin-set"),
        );
        match setter {
            RegionScriptOutcome::Started {
                says,
                ran_state_entry,
                ..
            } => {
                assert!(ran_state_entry, "the setter's state_entry did not run");
                assert!(
                    says.is_empty(),
                    "the setter said {:?}, and the pin's setter speaks nothing",
                    says.iter()
                        .map(|say| String::from_utf8_lossy(&say.message))
                        .collect::<Vec<_>>()
                );
            }
            other => panic!("the setter did not start: {other:?}"),
        }
    }

    // The caller: its state_entry makes the section's call, and the call's
    // own three seconds park the drive the region start answers.
    let started = remote_load_start(
        frame,
        remote_load_uuid(REMOTE_LOAD_SRC_TEXT),
        start_item,
        start_asset,
        source,
    );
    // The caller's own call carries the section's sleep: every path of the
    // pin's shared implementation ends in `ScriptSleep(3000)` (3073, and the
    // early refusals' own), the engine yields a handler in flight once sleep
    // is set (the engine's `interruptHandler`, Script.cpp 923), and
    // the drive parks on the sleep at its next slice's top — so the first
    // drive's record answers the pin's `Sleeping` state (the sleep asserted
    // below, and the start left unfinished for the scheduler loop to drive
    // on, as [`RegionScriptOutcome::Started`] documents), not a completed
    // `state_entry`. `ran_state_entry` stays true only when the window
    // outlasted the scene round trip, so the call's own execution is proven
    // by the section's side effects and says below, not by that flag.
    let (says, sleep) = match started {
        RegionScriptOutcome::Started {
            says,
            sleep,
            says_truncated,
            finished,
            ..
        } => {
            assert!(!says_truncated, "the {name} section's says were truncated");
            assert!(
                !finished,
                "the {name} section's caller finished its start, and the pin's caller sleeps its three seconds"
            );
            (says, sleep)
        }
        other => panic!("the {name} section did not start: {other:?}"),
    };
    assert_eq!(
        sleep, 3.0,
        "the {name} section's call did not sleep the pin's three seconds"
    );
    let copy_says = mirror.copy && mirror.job;
    if copy_says {
        // The recorded line is the copy's, not the caller's: the copy runs
        // through the posted start below, and the caller's own branch says
        // nothing.
        assert_eq!(
            section.lines.len(),
            1,
            "the {name} section records {} chat lines for its copy",
            section.lines.len()
        );
        assert!(
            says.is_empty(),
            "the {name} section's caller said {:?} — the recorded line is the copy's",
            says.iter()
                .map(|say| String::from_utf8_lossy(&say.message))
                .collect::<Vec<_>>()
        );
    } else {
        assert_say_lines(name, &section.lines, &says);
    }

    let src_loader = scene
        .src_items
        .iter()
        .find(|item| item.name == "loader")
        .cloned();

    // The posted start, as the region's remote-load worker takes it.
    let jobs = jobs_n(inbox, 1, REMOTE_LOAD_JOB_WAIT);
    if mirror.job {
        assert_eq!(
            jobs.len(),
            1,
            "the {name} section posted no start for its copy"
        );
        let job = jobs.into_iter().next().expect("one posted start");
        let dest_local = frame
            .objects
            .local_id_of_uuid(remote_load_uuid(REMOTE_LOAD_DEST_TEXT))
            .expect("the frame holds the destination");
        assert_eq!(
            job.part,
            remote_load_uuid(REMOTE_LOAD_DEST_TEXT),
            "the posted start names another part"
        );
        let dest_part = frame
            .objects
            .script_part(dest_local)
            .expect("the destination part is stored");
        let copy = dest_part
            .items
            .iter()
            .find(|item| item.name == "loader")
            .unwrap_or_else(|| panic!("the destination holds no copy of loader"));
        assert_eq!(
            job.item_id, copy.item_id,
            "the posted start names another item"
        );
        assert_eq!(
            job.asset_id,
            Uuid::from_u128(REMOTE_LOAD_LOADER_ASSET),
            "the posted start fetches another asset"
        );
        // The routing is not a field of the job any more (Q275's third
        // ruling): the held door re-reads the copy's flags from the stored
        // item at the admission, and `assert_copy` below compares those
        // flags against the recording.
        let recorded_copy = section
            .copy
            .as_ref()
            .expect("the section lands a copy and records none");
        assert_eq!(
            job.start_param, recorded_copy.start,
            "the posted start carries another parameter"
        );

        // The worker's half: the copy runs the section's source through the
        // held door the worker posts, and the first drive's say is the
        // recorded line. The section's source speaks one line and then sleeps
        // its three seconds, so no later drive's outbox line is read here.
        let (outcome, _notes) = remote_load_copy_start(frame, &job, source);
        match outcome {
            RegionScriptOutcome::Started { says, .. } => {
                assert!(
                    !says.is_empty(),
                    "the copy's run said nothing, and the pin recorded {:?}",
                    String::from_utf8_lossy(&section.lines[0].1)
                );
                assert_eq!(
                    says[0].channel, section.lines[0].0,
                    "the copy's run did not say the pin's recorded channel"
                );
                assert_eq!(
                    says[0].message, section.lines[0].1,
                    "the copy's run did not say the pin's recorded line"
                );
            }
            other => panic!("the copy did not start: {other:?}"),
        }

        // The engine's start parameter, through the held session's probe: the
        // pin's registry read (`m_AllScripts[interp.ItemId]`), which is what
        // the item id keys.
        let thread = frame
            .script_thread_handle()
            .expect("the frame is running")
            .blocking_wait()
            .expect("the frame answers")
            .expect("the frame has a script thread");
        assert_eq!(
            thread
                .region_start_param(job.item_id)
                .expect("the thread answers the probe"),
            Some(recorded_copy.start),
            "the held start does not keep the recording's parameter"
        );

        // Every recorded copy field.
        assert_copy(
            name,
            recorded_copy,
            copy,
            &src_loader.expect("the section's source held the loader item"),
        );
    } else {
        assert!(
            jobs.is_empty(),
            "the {name} section posted a start it must not"
        );
        let dest_local = frame
            .objects
            .local_id_of_uuid(remote_load_uuid(REMOTE_LOAD_DEST_TEXT));
        if mirror.copy {
            let dest_local = dest_local.expect("the section builds its destination part");
            let dest_part = frame
                .objects
                .script_part(dest_local)
                .expect("the destination part is stored");
            let copy = dest_part
                .items
                .iter()
                .find(|item| item.name == "loader")
                .unwrap_or_else(|| panic!("the destination holds no stopped copy"));
            assert_copy(
                name,
                section
                    .copy
                    .as_ref()
                    .expect("the stopped section records no copy"),
                copy,
                &src_loader.expect("the section's source held the loader item"),
            );
        } else if let Some(dest_local) = dest_local {
            let dest_part = frame
                .objects
                .script_part(dest_local)
                .expect("the destination part is stored");
            assert!(
                dest_part.items.iter().all(|item| item.name != "loader"),
                "the {name} section landed a copy it must not"
            );
        }
    }

    // The source part untouched: the scan reads the stored items and the
    // copy builds from them without writing back.
    let src_local = frame
        .objects
        .local_id_of_uuid(remote_load_uuid(REMOTE_LOAD_SRC_TEXT))
        .expect("the frame holds the source");
    let src_part = frame
        .objects
        .script_part(src_local)
        .expect("the source part is stored");
    assert_eq!(
        src_part.items, scene.src_items,
        "the {name} section's run touched the source's inventory"
    );

    // The setpin section's readbacks: the write landed on the part that ran
    // the setter, and the source part's pin is untouched.
    if mirror.setter {
        let dest_local = frame
            .objects
            .local_id_of_uuid(remote_load_uuid(REMOTE_LOAD_DEST_TEXT))
            .expect("the frame holds the destination");
        let dest_part = frame
            .objects
            .script_part(dest_local)
            .expect("the destination part is stored");
        assert_eq!(
            dest_part.script_access_pin,
            section
                .setpin_part
                .expect("the setpin section records the destination's pin"),
            "the setter's write did not land on the destination part"
        );
        assert_eq!(
            src_part.script_access_pin,
            section
                .setpin_other
                .expect("the setpin section records the source's pin"),
            "the setter's write touched the source part"
        );
    }
}

/// The passing load: the pin's copy lands on the destination carrying every
/// recorded field, the start posts with the recorded parameter, the copy's
/// run says the recorded line under the destination's guard scale, and the
/// probe keeps the parameter.
#[test]
fn the_match_section_matches_the_phlox_recording() {
    let recording = remote_load_recording();
    recording.assert_args("match", REMOTE_LOAD_DEST_TEXT, "loader", &[99, 1, 424242]);
    replay_section(
        "match",
        RemoteLoadMirror {
            dest: Some(remote_load_passing_dest()),
            loader: RemoteLoadLoader::Script,
            setter: false,
            copy: true,
            job: true,
        },
    );
}

/// The zero pin: the pin's first refusal (2981-2986), before the parse —
/// the shout, the three seconds, and nothing on the destination.
#[test]
fn the_zeropin_section_matches_the_phlox_recording() {
    let recording = remote_load_recording();
    recording.assert_args("zeropin", REMOTE_LOAD_DEST_TEXT, "loader", &[0, 1, 424242]);
    replay_section(
        "zeropin",
        RemoteLoadMirror {
            dest: Some(remote_load_passing_dest()),
            loader: RemoteLoadLoader::Script,
            setter: false,
            copy: false,
            job: false,
        },
    );
}

/// The unparseable target: the pin's llSay (2988-2993) — channel 0, not a
/// shout — carries the key's own text.
#[test]
fn the_badkey_section_matches_the_phlox_recording() {
    let recording = remote_load_recording();
    recording.assert_args("badkey", "not a key", "loader", &[99, 1, 424242]);
    replay_section(
        "badkey",
        RemoteLoadMirror {
            dest: None,
            loader: RemoteLoadLoader::Script,
            setter: false,
            copy: false,
            job: false,
        },
    );
}

/// The gone target in the dashed spelling: the pin's lookup (2996-3002).
#[test]
fn the_missing_section_matches_the_phlox_recording() {
    let recording = remote_load_recording();
    recording.assert_args(
        "missing",
        REMOTE_LOAD_MISSING_TEXT,
        "loader",
        &[99, 1, 424242],
    );
    replay_section(
        "missing",
        RemoteLoadMirror {
            dest: None,
            loader: RemoteLoadLoader::Script,
            setter: false,
            copy: false,
            job: false,
        },
    );
}

/// The gone target in the compact spelling: the shout carries the dashed
/// canonical text — the pin's `destId.ToString()` (2999) — not the compact
/// spelling the call carried.
#[test]
fn the_missingcompact_section_matches_the_phlox_recording() {
    let recording = remote_load_recording();
    let compact = REMOTE_LOAD_MISSING_TEXT.replace('-', "");
    recording.assert_args("missingcompact", &compact, "loader", &[99, 1, 424242]);
    replay_section(
        "missingcompact",
        RemoteLoadMirror {
            dest: None,
            loader: RemoteLoadLoader::Script,
            setter: false,
            copy: false,
            job: false,
        },
    );
}

/// The differing owner: the pin's strict equality (3003-3008) refuses
/// before the copy, the destination owned by a key the scene holds no part
/// for.
#[test]
fn the_otherowner_section_matches_the_phlox_recording() {
    let recording = remote_load_recording();
    recording.assert_args(
        "otherowner",
        REMOTE_LOAD_DEST_TEXT,
        "loader",
        &[99, 1, 424242],
    );
    replay_section(
        "otherowner",
        RemoteLoadMirror {
            dest: Some(RemoteLoadDest {
                owner: remote_load_uuid(REMOTE_LOAD_OTHER_TEXT),
                pin: 99,
                modify: true,
            }),
            loader: RemoteLoadLoader::Script,
            setter: false,
            copy: false,
            job: false,
        },
    );
}

/// The script's own part: the pin's UUID comparison (3009-3014) — and the
/// section carries no item of the name at all, so the self check's place
/// before the scan is a recorded fact.
#[test]
fn the_self_section_matches_the_phlox_recording() {
    let recording = remote_load_recording();
    recording.assert_args("self", REMOTE_LOAD_SRC_TEXT, "loader", &[99, 1, 424242]);
    replay_section(
        "self",
        RemoteLoadMirror {
            dest: None,
            loader: RemoteLoadLoader::Caller,
            setter: false,
            copy: false,
            job: false,
        },
    );
}

/// The name the source's inventory does not hold: the pin's llSay
/// (3032-3037); the source holds a notecard of the name, and the scan's
/// type filter skips it.
#[test]
fn the_noscript_section_matches_the_phlox_recording() {
    let recording = remote_load_recording();
    recording.assert_args(
        "noscript",
        REMOTE_LOAD_DEST_TEXT,
        "loader",
        &[99, 1, 424242],
    );
    replay_section(
        "noscript",
        RemoteLoadMirror {
            dest: Some(remote_load_passing_dest()),
            loader: RemoteLoadLoader::Notecard,
            setter: false,
            copy: false,
            job: false,
        },
    );
}

/// The destination without Modify: the pin's owner-mask gate (3044-3048).
#[test]
fn the_nomodify_section_matches_the_phlox_recording() {
    let recording = remote_load_recording();
    recording.assert_args(
        "nomodify",
        REMOTE_LOAD_DEST_TEXT,
        "loader",
        &[99, 1, 424242],
    );
    replay_section(
        "nomodify",
        RemoteLoadMirror {
            dest: Some(RemoteLoadDest {
                owner: remote_load_uuid(REMOTE_LOAD_OWNER_TEXT),
                pin: 99,
                modify: false,
            }),
            loader: RemoteLoadLoader::Script,
            setter: false,
            copy: false,
            job: false,
        },
    );
}

/// The destination with no pin set: the pin's `-2` gate (3049-3053).
#[test]
fn the_nopin_section_matches_the_phlox_recording() {
    let recording = remote_load_recording();
    recording.assert_args("nopin", REMOTE_LOAD_DEST_TEXT, "loader", &[99, 1, 424242]);
    replay_section(
        "nopin",
        RemoteLoadMirror {
            dest: Some(RemoteLoadDest {
                owner: remote_load_uuid(REMOTE_LOAD_OWNER_TEXT),
                pin: 0,
                modify: true,
            }),
            loader: RemoteLoadLoader::Script,
            setter: false,
            copy: false,
            job: false,
        },
    );
}

/// The destination whose pin differs: the pin's `-1` gate (3054-3058).
#[test]
fn the_mismatch_section_matches_the_phlox_recording() {
    let recording = remote_load_recording();
    recording.assert_args(
        "mismatch",
        REMOTE_LOAD_DEST_TEXT,
        "loader",
        &[99, 1, 424242],
    );
    replay_section(
        "mismatch",
        RemoteLoadMirror {
            dest: Some(RemoteLoadDest {
                owner: remote_load_uuid(REMOTE_LOAD_OWNER_TEXT),
                pin: 1234,
                modify: true,
            }),
            loader: RemoteLoadLoader::Script,
            setter: false,
            copy: false,
            job: false,
        },
    );
}

/// The running flag off: the copy lands stopped (2845 overwrites the
/// constructor's true) and posts no start — Ferroan holds no loaded script,
/// so the pin's loaded-held instance and the start parameter it keeps stay
/// pin-side evidence (docs/found/Q452.md).
#[test]
fn the_stopped_section_matches_the_phlox_recording() {
    let recording = remote_load_recording();
    recording.assert_args("stopped", REMOTE_LOAD_DEST_TEXT, "loader", &[99, 0, 31337]);
    replay_section(
        "stopped",
        RemoteLoadMirror {
            dest: Some(remote_load_passing_dest()),
            loader: RemoteLoadLoader::Script,
            setter: false,
            copy: true,
            job: false,
        },
    );
}

/// The deprecated call: the pin's body (10520-10524) parses nothing and
/// loads nothing — the shout and the three seconds are all of it — beside a
/// fully passing destination.
#[test]
fn the_deprecated_section_matches_the_phlox_recording() {
    let recording = remote_load_recording();
    recording.assert_args("deprecated", REMOTE_LOAD_DEST_TEXT, "loader", &[1, 424242]);
    replay_section(
        "deprecated",
        RemoteLoadMirror {
            dest: Some(remote_load_passing_dest()),
            loader: RemoteLoadLoader::Script,
            setter: false,
            copy: false,
            job: false,
        },
    );
}

/// The setter round trip: the setter script lands the pin on the part that
/// runs it, and the caller's load is gated by that one field — the LSL
/// write and the load's pin gate are the one field (2961-2964), and the
/// source part's pin is untouched.
#[test]
fn the_setpin_section_matches_the_phlox_recording() {
    let recording = remote_load_recording();
    recording.assert_args(
        "setpin",
        REMOTE_LOAD_DEST_TEXT,
        "loader",
        &[4242, 1, 424242],
    );
    replay_section(
        "setpin",
        RemoteLoadMirror {
            dest: Some(RemoteLoadDest {
                owner: remote_load_uuid(REMOTE_LOAD_OWNER_TEXT),
                pin: 0,
                modify: true,
            }),
            loader: RemoteLoadLoader::Script,
            setter: true,
            copy: true,
            job: true,
        },
    );
}

/// One stored part by its uuid text, for the extra tests' readbacks.
fn remote_load_read(frame: &TerrainFrame, uuid_text: &str) -> ObjectPart {
    let local = frame
        .objects
        .local_id_of_uuid(remote_load_uuid(uuid_text))
        .unwrap_or_else(|| panic!("the frame holds no part for {uuid_text}"));
    frame
        .objects
        .script_part(local)
        .unwrap_or_else(|| panic!("the part {uuid_text} is not stored"))
}

/// The destination's stored inventory serial and its wire block's CRC — the
/// two numbers the pin's removal and add step. The serial rides the
/// `SelectedObject` packet (`LLClientView.cs` 6463, `zc.AddInt16((short)
/// sop.InventorySerial)`); Ferroan's object block carries it the same way
/// (`object_properties.rs`'s `inventory_serial`, the unset reading the store's
/// own 0-with-no-items / 1-with-items). The block's CRC steps once per
/// scheduled full update, and the removal schedules one (`SceneObjectPart-
/// Inventory.cs` 1494) while the add schedules nothing.
fn remote_load_serial_and_crc(frame: &TerrainFrame, uuid_text: &str) -> (Option<u32>, u32) {
    let local = frame
        .objects
        .local_id_of_uuid(remote_load_uuid(uuid_text))
        .unwrap_or_else(|| panic!("the frame holds no part for {uuid_text}"));
    let view = frame
        .objects
        .view(local)
        .unwrap_or_else(|| panic!("the part {uuid_text} is not stored"));
    let crc = match view.update.as_ref() {
        Ok(stored) => stored.crc(),
        Err(_) => panic!("the part {uuid_text} has no revision"),
    };
    (view.part.inventory_serial, crc)
}

/// The pin's order, first swap: the zero pin answers before the target's
/// parse (2981 before 2988). A port that parsed first would answer the
/// parse's refusal for the unparseable target instead. The target rides
/// unparseable on purpose: with a parseable one — the recording's own
/// `zeropin` section drives one, and the replay carries it — a parse-first
/// port parses cleanly, meets the zero-pin gate and answers the same code
/// 1, so the swap would be invisible and this test could not fail on the
/// reordering it names.
#[test]
fn the_zero_pin_answers_before_the_parse() {
    let scene = remote_load_scene(
        RemoteLoadLoader::Script,
        Some(remote_load_passing_dest()),
        false,
    );
    let answer = remote_load_call(
        &scene.frame,
        SCENE_REMOTE_LOAD_SCRIPT_PIN,
        remote_load_uuid(REMOTE_LOAD_SRC_TEXT),
        vec![b"not a key".to_vec(), b"loader".to_vec()],
        vec![0, 1, 424242],
    );
    assert_eq!(
        answer,
        SceneAnswer::Value(SceneValue::Int(1)),
        "the zero pin with an unparseable target did not answer the pin's first refusal"
    );
}

/// The pin's order, second swap: the self check answers before the scan
/// (3009 before 3017). The recorded self section carries no item of the
/// name; a port that scanned first would answer the scan's refusal.
#[test]
fn the_self_check_answers_before_the_scan() {
    let scene = remote_load_scene(
        RemoteLoadLoader::Caller,
        Some(remote_load_passing_dest()),
        false,
    );
    let answer = remote_load_call(
        &scene.frame,
        SCENE_REMOTE_LOAD_SCRIPT_PIN,
        remote_load_uuid(REMOTE_LOAD_SRC_TEXT),
        vec![REMOTE_LOAD_SRC_TEXT.as_bytes().to_vec(), b"loader".to_vec()],
        vec![99, 1, 424242],
    );
    assert_eq!(
        answer,
        SceneAnswer::Value(SceneValue::Int(5)),
        "the source part as target without a scan candidate did not answer the self refusal"
    );
}

/// The pin's order, third swap: the scan answers before the Modify gate
/// (3017 before 3044). The destination lacks Modify and the source holds no
/// script of the name; a port that gated Modify first would answer 7.
#[test]
fn the_scan_answers_before_the_modify_gate() {
    let scene = remote_load_scene(
        RemoteLoadLoader::Caller,
        Some(RemoteLoadDest {
            owner: remote_load_uuid(REMOTE_LOAD_OWNER_TEXT),
            pin: 99,
            modify: false,
        }),
        false,
    );
    let answer = remote_load_call(
        &scene.frame,
        SCENE_REMOTE_LOAD_SCRIPT_PIN,
        remote_load_uuid(REMOTE_LOAD_SRC_TEXT),
        vec![
            REMOTE_LOAD_DEST_TEXT.as_bytes().to_vec(),
            b"loader".to_vec(),
        ],
        vec![99, 1, 424242],
    );
    assert_eq!(
        answer,
        SceneAnswer::Value(SceneValue::Int(6)),
        "the missing scan on an unmodifiable destination did not answer the scan's refusal"
    );
}

/// The pin's order, fourth swap: the Modify gate answers before the two pin
/// gates (3044 before 3049 and 3054). The destination lacks Modify and
/// carries no pin; a port that read the pin first would answer 8.
#[test]
fn the_modify_gate_answers_before_the_pin_gates() {
    let scene = remote_load_scene(
        RemoteLoadLoader::Script,
        Some(RemoteLoadDest {
            owner: remote_load_uuid(REMOTE_LOAD_OWNER_TEXT),
            pin: 0,
            modify: false,
        }),
        false,
    );
    let answer = remote_load_call(
        &scene.frame,
        SCENE_REMOTE_LOAD_SCRIPT_PIN,
        remote_load_uuid(REMOTE_LOAD_SRC_TEXT),
        vec![
            REMOTE_LOAD_DEST_TEXT.as_bytes().to_vec(),
            b"loader".to_vec(),
        ],
        vec![99, 1, 424242],
    );
    assert_eq!(
        answer,
        SceneAnswer::Value(SceneValue::Int(7)),
        "the unmodifiable, unpinned destination did not answer the Modify refusal"
    );
}

/// The compact spelling the recording's missingcompact section refuses on a
/// gone target loads on a live one: the parse admits the 32-hex-digit text
/// (2988, `UUID.TryParse` as [`crate::omv_uuid_parsed`] mirrors it), and
/// the passing path posts the start.
#[test]
fn a_compact_target_loads_the_script() {
    let scene = remote_load_scene(
        RemoteLoadLoader::Script,
        Some(remote_load_passing_dest()),
        false,
    );
    let inbox = scene
        .frame
        .remote_load_inbox()
        .expect("the frame holds the remote-load inbox");
    let compact = REMOTE_LOAD_DEST_TEXT.replace('-', "");
    let answer = remote_load_call(
        &scene.frame,
        SCENE_REMOTE_LOAD_SCRIPT_PIN,
        remote_load_uuid(REMOTE_LOAD_SRC_TEXT),
        vec![compact.into_bytes(), b"loader".to_vec()],
        vec![99, 1, 424242],
    );
    assert_eq!(
        answer,
        SceneAnswer::Value(SceneValue::Int(0)),
        "the compact target did not load"
    );
    let jobs = jobs_n(inbox, 1, REMOTE_LOAD_JOB_WAIT);
    assert_eq!(jobs.len(), 1, "the compact target's load posted no start");
    assert_eq!(jobs[0].start_param, 424242);
}

// ---- Q275's third ruling: the remotely loaded copy on the held door ----

/// The frozen clock's reading at the copy's first drive. A number the runs
/// depend on nothing about, as `THROTTLE_T0` is for the throttle runs in
/// `ferroan-scripting/tests/format_strings.rs`.
const REMOTE_LOAD_T0: u64 = 4_000;

/// The pause one throttled chat call costs, in milliseconds: the pin's
/// `ChatSleep` (`LSLSystemAPI.cs` 257-261 at Pin10 `7dbaf74dd6`), the figure
/// `crate::sleeps::CHAT_SLEEP_MS` carries. A literal and not that constant
/// read back, because the runs below are the witness for the figure: a run
/// that asked the constant what the engine wrote would stay green at any
/// retune, and the literal is what reddens one. `docs/found/Q275.md`'s
/// self-review bullet names the runs that already take their sleep figures
/// this way.
const REMOTE_LOAD_CHAT_PAUSE_MS: u64 = 15;

/// The whispers the review's regression case makes before its `llSay`.
const REMOTE_LOAD_WHISPERS: usize = 10;

/// The parameter the caller's `llRemoteLoadScriptPin` carries, and the one the
/// copy has to keep.
const REMOTE_LOAD_CALL_PARAM: i32 = 777001;

/// The timer interval the copy arms after its `state_entry`, in seconds. The
/// engine floors a request at `MIN_TIMER_INTERVAL_SECONDS` 0.1
/// (`ferroan-scripting/src/thread.rs` 2456-2468), so 1.0 is applied as written
/// and the later event's wake is one second past the arming drive.
const REMOTE_LOAD_TIMER_SECONDS: u64 = 1;

/// The most clock moves the pause runs give the copy's `state_entry` to run to
/// its end: eleven pauses and the drive that ends the sequence is twelve. The
/// bound is four times that, so a run that serves nothing fails on the bound
/// and names the move it stopped at rather than hanging.
const REMOTE_LOAD_PAUSE_STEPS: usize = 48;

/// How long a run waits for a count to come up to the figure it asserts. The
/// scene-chat delivery runs on the frame thread inside the scene call
/// (`chat.rs` 176-179) and the outbox's notes ride the session's own sink, so
/// neither is late in practice; the wait is what makes an exact count a
/// measurement and not a race against the machine.
const REMOTE_LOAD_HEARD_WAIT: Duration = Duration::from_millis(500);

/// The scene-chat sink the pause runs collect into: every line the frame hands
/// over, in call order, as the Q364 sink test beside `frame.rs`'s region-start
/// entry collects its own.
struct RemoteLoadCollect(Arc<Mutex<Vec<ScriptChat>>>);

impl ScriptChatSink for RemoteLoadCollect {
    fn deliver(&self, chat: ScriptChat) {
        self.0
            .lock()
            .unwrap_or_else(|poison| poison.into_inner())
            .push(chat);
    }
}

/// Q275's third ruling's rig: the throttled two-part scene, a caller script
/// whose `state_entry` makes `llRemoteLoadScriptPin` on the destination, the
/// job the pin posts for its copy, and the copy's held start with both channels
/// its lines ride — the scene-chat sink for the whispers, which are scene
/// calls, and the outbox's notes for the `llSay`s, which ride the drive
/// (`frame.rs` 41974-41979: the sink never sees an `llSay`).
struct RemoteLoadPauseRig {
    /// Held for its lifetime and read by nothing: the frame's thread owns the
    /// copy's held session, but the scene owns the frame, and a scene dropped
    /// while a run below drives the thread would take the stored destination
    /// part with it. The underscore is the lint's own answer to a field kept
    /// for a drop order rather than a read.
    _scene: RemoteLoadScene,
    item: Uuid,
    thread: Arc<ScriptThread>,
    heard: Arc<Mutex<Vec<ScriptChat>>>,
    notes: Receiver<RegionNote>,
    clock: u64,
    steps: usize,
}

impl RemoteLoadPauseRig {
    /// Build the throttled scene, freeze the clock, seat the sink, run the
    /// caller and take the job the pin posted for its copy. The copy is then
    /// started through the held door the region's worker posts
    /// ([`remote_load_copy_start`]), and its first drive has run by the time
    /// this answers: the handler is parked on the pause its first whisper
    /// wrote, which is the state the runs below measure from.
    fn new(copy: &str) -> RemoteLoadPauseRig {
        let scene = remote_load_throttled_scene(
            RemoteLoadLoader::Script,
            Some(remote_load_passing_dest()),
            false,
        );
        let frame = &scene.frame;
        let thread = frame
            .script_thread_handle()
            .expect("the frame is running")
            .blocking_wait()
            .expect("the handle answers")
            .expect("the frame started a script thread");
        // Frozen before anything starts, so the caller's own three seconds park
        // far past every move these runs make and no real time enters a
        // figure below.
        thread
            .set_region_clock(Some(REMOTE_LOAD_T0))
            .expect("the clock freezes");
        let heard = Arc::new(Mutex::new(Vec::new()));
        frame
            .set_chat_sink(Some(Arc::new(RemoteLoadCollect(Arc::clone(&heard)))))
            .expect("the frame is running")
            .blocking_wait()
            .expect("the frame answers the sink");

        // The caller: a real script on the source part whose `state_entry`
        // makes the pin's call, as the recording's own callers do, so the LSL
        // binding, the scene call and the posted job are the production path's
        // up to the hand-off. The call's own three seconds park the drive the
        // region start answers, and the job is posted inside the handler before
        // it, so the window below covers scheduling only.
        let caller = format!(
            "default {{ state_entry() {{ llRemoteLoadScriptPin(\"{REMOTE_LOAD_DEST_TEXT}\", \"loader\", 99, 1, {REMOTE_LOAD_CALL_PARAM}); }} }}"
        );
        let started = remote_load_start(
            frame,
            remote_load_uuid(REMOTE_LOAD_SRC_TEXT),
            Uuid::from_u128(REMOTE_LOAD_LOADER_ITEM),
            Uuid::from_u128(REMOTE_LOAD_LOADER_ASSET),
            &caller,
        );
        assert!(
            matches!(started, RegionScriptOutcome::Started { .. }),
            "the caller did not start: {started:?}"
        );
        let jobs = jobs_n(
            frame
                .remote_load_inbox()
                .expect("the frame holds the remote-load inbox"),
            1,
            REMOTE_LOAD_JOB_WAIT,
        );
        assert_eq!(jobs.len(), 1, "the pin's call posted no start for its copy");
        let job = jobs.into_iter().next().expect("one posted start");
        assert_eq!(
            job.part,
            remote_load_uuid(REMOTE_LOAD_DEST_TEXT),
            "the posted start names another part"
        );
        assert_eq!(
            job.start_param, REMOTE_LOAD_CALL_PARAM,
            "the posted start lost the call's parameter"
        );

        let item = job.item_id;
        let (outcome, notes) = remote_load_copy_start(frame, &job, copy);
        match &outcome {
            RegionScriptOutcome::Started {
                finished: false, ..
            } => {}
            other => {
                panic!("the copy's first drive ran past its pause or did not start: {other:?}")
            }
        }
        RemoteLoadPauseRig {
            _scene: scene,
            item,
            thread,
            heard,
            notes,
            clock: REMOTE_LOAD_T0,
            steps: 0,
        }
    }

    /// How many whispers the sink has handed over.
    fn heard_count(&self) -> usize {
        self.heard
            .lock()
            .unwrap_or_else(|poison| poison.into_inner())
            .len()
    }

    /// Step the frozen clock one chat pause at a time until the copy's start
    /// sequence runs to its end, and answer the clock reading its last drive
    /// ran at.
    ///
    /// Each move may hand over at most one more whisper. That is the witness
    /// for "the pauses were served and not dropped": a run that zeroed them —
    /// the one-shot door's shape, where `run_asset` zeroes what a handler
    /// writes before each of its eight windows — would carry all ten in the
    /// first drive, read `Waiting` before the first move and fail here on the
    /// bound below, having served no pause at all.
    fn run_state_entry(&mut self) -> u64 {
        let mut before = self.heard_count();
        let mut steps = 0usize;
        let ended = loop {
            if remote_load_last_drive(&self.thread, self.item).finished {
                break self.clock;
            }
            assert!(
                steps < REMOTE_LOAD_PAUSE_STEPS,
                "the copy's state_entry took {steps} clock moves and never finished"
            );
            steps += 1;
            self.clock += REMOTE_LOAD_CHAT_PAUSE_MS;
            remote_load_step(&self.thread, self.clock);
            let heard = self.heard_count();
            assert!(
                heard <= before + 1,
                "the clock move to {} handed over {heard} whispers at once and not the one its pause serves",
                self.clock
            );
            before = heard;
        };
        self.steps = steps;
        ended
    }
}

/// The copy's source for the review's regression case: `whispers` whispers,
/// then the `llSay` the case ends on, then the timer whose event proves the
/// copy is still alive after its `state_entry`. The `on_rez` handler says a
/// line of its own, so a copy the door arrived with `post_on_rez` set would
/// put that line in the outbox and the runs below would hear it.
fn remote_load_pause_copy(whispers: usize) -> String {
    let mut source = String::from("default {\n    state_entry() {\n");
    for index in 1..=whispers {
        source.push_str(&format!("        llWhisper(0, \"w{index}\");\n"));
    }
    source.push_str("        llSay(0, \"done\");\n");
    source.push_str(&format!(
        "        llSetTimerEvent({REMOTE_LOAD_TIMER_SECONDS}.0);\n    }}\n"
    ));
    source.push_str("    on_rez(integer parameter) {\n        llSay(0, \"onrez\");\n    }\n");
    source.push_str("    timer() {\n        llSay(0, \"later\");\n    }\n}\n");
    source
}

/// Move the frozen clock to `now` and drain the scheduler there, as
/// `format_strings.rs`'s `step_clock` does: the pump is the only thing that
/// moves a parked session on, so no drive boundary below rests on how busy the
/// machine is, and a capped drain would leave the session runnable and the
/// next readout stale.
fn remote_load_step(thread: &ScriptThread, now: u64) {
    let report = thread
        .set_region_clock(Some(now))
        .unwrap_or_else(|error| panic!("the clock move to {now} failed: {error}"));
    assert!(
        !report.capped,
        "the drain at {now} stopped at a cap after {} passes and {} drives",
        report.passes, report.drives
    );
}

/// The held session's run state and its sleep-heap wake: the two figures the
/// pin's own `run-state` and `wake` lines carry, and the proof that a park is
/// the chat pause's and not the engine's slowness.
fn remote_load_parked(thread: &ScriptThread, item: Uuid) -> (RunState, Option<u64>) {
    let state = thread
        .session_state(item)
        .unwrap_or_else(|error| panic!("the session state read failed: {error}"))
        .unwrap_or_else(|| panic!("the item {item} is not held"));
    (state.runstate, state.wake)
}

/// The record of the copy's last drive, failing when the session is gone
/// rather than reading a stale one.
fn remote_load_last_drive(thread: &ScriptThread, item: Uuid) -> RegionStart {
    thread
        .region_state(item)
        .unwrap_or_else(|error| panic!("the region state read failed: {error}"))
        .unwrap_or_else(|| panic!("the item {item} is not held"))
}

/// The whispers the sink has handed over, in call order.
fn remote_load_whispers(heard: &Mutex<Vec<ScriptChat>>) -> Vec<ScriptChat> {
    heard
        .lock()
        .unwrap_or_else(|poison| poison.into_inner())
        .clone()
}

/// The outbox's say lines the copy has handed over, in order: the `llSay`s the
/// drives wrote, which is what the region's chat route would deliver.
/// `RegionNote::Ran` is the drive's event trace and not a line, and a fault or
/// a kill closes the session, so either fails here rather than as a count that
/// cannot say why.
fn remote_load_outbox(notes: &mut Receiver<RegionNote>) -> Vec<(i32, Vec<u8>)> {
    let mut out = Vec::new();
    while let Ok(note) = notes.try_recv() {
        match note {
            RegionNote::Says(says) => {
                out.extend(says.into_iter().map(|say| (say.channel, say.message)))
            }
            RegionNote::Ran(_) => {}
            other => panic!("the copy's session handed {other:?}"),
        }
    }
    out
}

/// Wait until `count` answers at least `wanted`, or `window` runs out, and
/// return what it answered.
fn remote_load_wait_until(
    wanted: usize,
    window: Duration,
    mut count: impl FnMut() -> usize,
) -> usize {
    let deadline = Instant::now() + window;
    loop {
        let got = count();
        if got >= wanted || Instant::now() >= deadline {
            return got;
        }
        std::thread::sleep(Duration::from_millis(1));
    }
}

/// Q275's third ruling's regression case, through the pin's own call: ten
/// whispers and then `llSay(0, "done")` with the engine's chat throttle on, run
/// on a remotely loaded copy and heard in order.
///
/// This is the case that would not survive the one-shot door this replaces.
/// Eleven statements that each write a chat sleep need twelve of the eight
/// windows `run_asset`'s loop opens, so that door answers
/// `Exec(Engine("state_entry did not finish"))` — the refusal at
/// `executor.cpp` 11209 — and the copy is refused before it says anything. The
/// held door the pin's job is posted to keeps a session, parks on each pause
/// and has its drives run on by the scheduler, so every pause is served.
#[test]
fn the_pin_loaded_copy_serves_every_pause_on_the_clock() {
    let mut rig = RemoteLoadPauseRig::new(&remote_load_pause_copy(REMOTE_LOAD_WHISPERS));

    // The first drive: the first whisper and nothing after it, the handler
    // parked on the pause that whisper wrote. The whisper is a scene call, so
    // the drive's own outbox is empty and the line is on the sink.
    assert_eq!(
        rig.heard_count(),
        1,
        "the copy's first drive handed over {} whispers",
        rig.heard_count()
    );
    assert!(
        remote_load_last_drive(&rig.thread, rig.item)
            .says
            .is_empty(),
        "an `llWhisper` rode the drive outbox, and the sink never sees an `llSay`"
    );
    assert_eq!(
        remote_load_parked(&rig.thread, rig.item),
        (
            RunState::Sleeping,
            Some(REMOTE_LOAD_T0 + REMOTE_LOAD_CHAT_PAUSE_MS)
        ),
        "the first park is not the chat pause's wake"
    );

    // Eleven pauses and the drive that ends the sequence: ten for the whispers
    // and one for the `llSay`, which is a chat call and parks like the rest.
    let ended = rig.run_state_entry();
    assert_eq!(
        rig.steps,
        REMOTE_LOAD_WHISPERS + 1,
        "the copy's state_entry served {} pauses, and eleven chat calls serve eleven",
        rig.steps
    );
    assert_eq!(
        ended,
        REMOTE_LOAD_T0
            + u64::try_from(REMOTE_LOAD_WHISPERS + 1).expect("the count fits a u64")
                * REMOTE_LOAD_CHAT_PAUSE_MS,
        "the sequence did not end on the far side of the last pause"
    );

    // All ten whispers heard, in order, each on the whisper kind and the
    // channel the script spoke, from the part the copy landed on.
    let heard = remote_load_wait_until(REMOTE_LOAD_WHISPERS, REMOTE_LOAD_HEARD_WAIT, || {
        rig.heard_count()
    });
    assert_eq!(
        heard, REMOTE_LOAD_WHISPERS,
        "the copy said {} whispers and the case makes {}",
        heard, REMOTE_LOAD_WHISPERS
    );
    let chats = remote_load_whispers(&rig.heard);
    for (index, chat) in chats.iter().enumerate() {
        assert_eq!(
            chat.kind,
            ferroan_scripting::CHAT_WHISPER,
            "whisper {index} was not a whisper"
        );
        assert_eq!(chat.channel, 0, "whisper {index} was not on channel 0");
        assert_eq!(
            chat.message,
            format!("w{}", index + 1),
            "whisper {index} is out of order"
        );
        assert_eq!(
            chat.speaker,
            remote_load_uuid(REMOTE_LOAD_DEST_TEXT),
            "whisper {index} was not spoken from the destination part"
        );
        assert_eq!(
            chat.name, "Target",
            "whisper {index} carried another part's name"
        );
    }

    // The eleventh line: the `llSay`, on the outbox the region's chat route
    // sits on and never on the sink.
    let said = remote_load_outbox(&mut rig.notes);
    assert_eq!(
        said,
        vec![(0, b"done".to_vec())],
        "the copy's `llSay(0, \"done\")` is not the only outbox line"
    );
}

/// The copy is still alive after its `state_entry`: the timer it arms fires and
/// the handler answers, on the session the held door keeps. A one-shot run has
/// nothing to answer with — the door that replaces this one kept no session, so
/// the instance was gone when its windows ran out.
#[test]
fn the_pin_loaded_copy_answers_a_later_event_after_its_state_entry() {
    let mut rig = RemoteLoadPauseRig::new(&remote_load_pause_copy(REMOTE_LOAD_WHISPERS));
    let ended = rig.run_state_entry();

    // The arming drive is the sequence's last, so the timer is applied there
    // and fires one second past it (`MIN_TIMER_INTERVAL_SECONDS` floors the
    // request at 0.1, so 1.0 is applied as written).
    let later = b"later".to_vec();
    remote_load_step(&rig.thread, ended + REMOTE_LOAD_TIMER_SECONDS * 1_000);
    let said = remote_load_outbox(&mut rig.notes);
    assert!(
        said.iter().any(|(_, message)| *message == later),
        "the copy's timer said {:?} and not \"later\"",
        said.iter()
            .map(|(_, message)| String::from_utf8_lossy(message))
            .collect::<Vec<_>>()
    );

    // The session is still the copy's, and still held: the item id is the key
    // the held record and the engine's parameter are read by, and a run that
    // retired the session with its `state_entry` would answer neither.
    assert!(
        rig.thread
            .region_start_param(rig.item)
            .expect("the parameter reads")
            .is_some(),
        "the copy's session was retired with its state_entry"
    );
    assert!(
        remote_load_last_drive(&rig.thread, rig.item)
            .says
            .iter()
            .any(|say| say.message == later),
        "the timer's drive recorded no line, and the event never reached the copy"
    );
}

/// The copy keeps the parameter its `llRemoteLoadScriptPin` carried, and its
/// `on_rez` does not run: the pin's fresh instance takes `req.StartParam`
/// (`Scene.Inventory.cs` 2849 at Pin10) with state source 1 `NewRez`
/// (`IScriptInstance.cs` 37-46), whose `ArrivalChange` answers 0
/// (`PhloxExecutionScheduler.cs` 619-638), so the arrival is
/// [`crate::region_start::remote_load_arrival`] and posts no `on_rez`.
///
/// The reader is the held session's probe and not `llGetStartParameter`, which
/// is Q508's and no row has landed: the parameter rides the session's record
/// (`executor.cpp` 16243) exactly where the pin's registry holds it beside the
/// item (`PhloxExecutionScheduler.cs` 368, 371-372), and this is the reader
/// that answers from it.
#[test]
fn the_pin_loaded_copy_keeps_its_parameter_and_runs_no_on_rez() {
    let mut rig = RemoteLoadPauseRig::new(&remote_load_pause_copy(REMOTE_LOAD_WHISPERS));
    rig.run_state_entry();

    assert_eq!(
        rig.thread
            .region_start_param(rig.item)
            .expect("the parameter reads"),
        Some(REMOTE_LOAD_CALL_PARAM),
        "the copy does not keep the parameter its call carried"
    );
    assert!(
        !remote_load_last_drive(&rig.thread, rig.item).ran_on_rez,
        "the copy ran an on_rez its arrival does not post"
    );
    // The `on_rez` handler's own line, which is the witness that the flag
    // above is not merely unread: the copy's source says it on any arrival
    // that posts one, and the outbox carries no such line.
    let onrez = b"onrez".to_vec();
    let said = remote_load_outbox(&mut rig.notes);
    assert!(
        !said.iter().any(|(_, message)| *message == onrez),
        "the copy's on_rez ran and said {:?}, on an arrival that posts none",
        said.iter()
            .map(|(_, message)| String::from_utf8_lossy(message))
            .collect::<Vec<_>>()
    );
}

/// The explicit zero target parses — the parse's refusal is not its answer
/// — and the lookup finds no part for it: the gone target's refusal (2996).
#[test]
fn a_zero_target_is_the_gone_part() {
    let scene = remote_load_scene(
        RemoteLoadLoader::Script,
        Some(remote_load_passing_dest()),
        false,
    );
    let answer = remote_load_call(
        &scene.frame,
        SCENE_REMOTE_LOAD_SCRIPT_PIN,
        remote_load_uuid(REMOTE_LOAD_SRC_TEXT),
        vec![
            REMOTE_LOAD_ZERO_TEXT.as_bytes().to_vec(),
            b"loader".to_vec(),
        ],
        vec![99, 1, 424242],
    );
    assert_eq!(
        answer,
        SceneAnswer::Value(SceneValue::Int(3)),
        "the zero target did not answer the gone part's refusal"
    );
}

/// The copy's mapping with distinctive values on both sides: the recording's
/// scene carries the constructor's defaults on every field (the pin's own
/// test rig adds the loader item without touching it), so a word swapped
/// between the five permission slots, a field read from the wrong part, or a
/// value taken from the destination instead of the source would still match
/// the defaults. Here every source-side field differs from every other and
/// from the destination's, and the copy must carry each one to its own slot.
/// The owner is not one of the distinguishing fields: the pin's owner gate
/// (3003-3008) runs before the copy and answers the refusal, so every passing
/// load carries one owner on both sides and the copy's owner reads alike from
/// either part — the destination's distinguishing fields are its group and
/// the two part ids.
#[test]
fn the_copy_takes_distinctive_fields_from_both_sides() {
    let mut src_item = remote_load_loader_item();
    src_item.base_permissions = 1;
    src_item.current_permissions = 2;
    src_item.next_permissions = 4;
    src_item.everyone_permissions = 8;
    src_item.group_permissions = 16;
    src_item.flags = 32;
    src_item.creator_id = "the-creator".to_owned();
    src_item.xml_creator_data = Some("the data".to_owned());
    src_item.description = "the description".to_owned();
    src_item.experience_id = Uuid::from_u128(0x4520_0021);
    let mut src = remote_load_part(
        remote_load_uuid(REMOTE_LOAD_SRC_TEXT),
        remote_load_uuid(REMOTE_LOAD_OWNER_TEXT),
        [1.0, 1.0, 1.0],
        "Prim",
        0,
        true,
    );
    src.items.push(src_item.clone());
    let dest_owner = remote_load_uuid(REMOTE_LOAD_OWNER_TEXT);
    let dest_group = Uuid::from_u128(0x4520_0022);
    let mut dest = remote_load_part(
        remote_load_uuid(REMOTE_LOAD_DEST_TEXT),
        dest_owner,
        REMOTE_LOAD_GUARD_SCALE,
        "Target",
        99,
        true,
    );
    dest.group_id = dest_group;
    let frame = TerrainFrame::with_objects(
        None,
        Arc::new(vec![
            ObjectGroup {
                from_item_id: Uuid::nil(),
                rez_parameter: None,
                parts: vec![src],
            },
            ObjectGroup {
                from_item_id: Uuid::nil(),
                rez_parameter: None,
                parts: vec![dest],
            },
        ]),
        None,
    )
    .expect("the frame builds the scene");
    let inbox = frame
        .remote_load_inbox()
        .expect("the frame holds the remote-load inbox");
    let answer = remote_load_call(
        &frame,
        SCENE_REMOTE_LOAD_SCRIPT_PIN,
        remote_load_uuid(REMOTE_LOAD_SRC_TEXT),
        vec![
            REMOTE_LOAD_DEST_TEXT.as_bytes().to_vec(),
            b"loader".to_vec(),
        ],
        vec![99, 1, 424242],
    );
    assert_eq!(
        answer,
        SceneAnswer::Value(SceneValue::Int(0)),
        "the load was refused"
    );
    let dest_part = remote_load_read(&frame, REMOTE_LOAD_DEST_TEXT);
    let copy = dest_part
        .items
        .iter()
        .find(|item| item.name == "loader")
        .expect("the copy landed");
    // The five words keep their places, each distinct.
    assert_eq!(copy.base_permissions, 1);
    assert_eq!(copy.current_permissions, 2);
    assert_eq!(copy.next_permissions, 4);
    assert_eq!(copy.everyone_permissions, 8);
    assert_eq!(copy.group_permissions, 16);
    // The source's side.
    assert_eq!(copy.flags, 32);
    assert_eq!(copy.creator_id, "the-creator");
    assert_eq!(copy.xml_creator_data.as_deref(), Some("the data"));
    assert_eq!(copy.description, "the description");
    assert_eq!(copy.experience_id, Uuid::from_u128(0x4520_0021));
    assert_eq!(copy.asset_id, src_item.asset_id);
    assert_eq!(copy.name, "loader");
    assert_eq!(copy.asset_type, REMOTE_LOAD_ASSET_TYPE_LSL);
    assert_eq!(copy.inv_type, INV_TYPE_LSL);
    assert!(copy.running);
    // The destination's side.
    assert_eq!(copy.owner_id, dest_owner);
    assert_eq!(copy.group_id, dest_group);
    assert_eq!(copy.parent_id, remote_load_uuid(REMOTE_LOAD_DEST_TEXT));
    assert_eq!(copy.parent_part_id, remote_load_uuid(REMOTE_LOAD_DEST_TEXT));
    // The fresh item's own.
    assert_ne!(copy.item_id, src_item.item_id);
    assert!(remote_load_is_uuid_v4(copy.item_id));
    assert_eq!(copy.last_owner_id, Uuid::nil());
    assert_eq!(copy.perms_granter, Uuid::nil());
    assert_eq!(copy.perms_mask, 0);
    // The source's asset id, read before the untouched-source comparison
    // below moves `src_item` into its own vector.
    let src_asset = src_item.asset_id;
    // The source untouched.
    assert_eq!(
        remote_load_read(&frame, REMOTE_LOAD_SRC_TEXT).items,
        vec![src_item]
    );
    // The posted start carries the copy's fields.
    let jobs = jobs_n(inbox, 1, REMOTE_LOAD_JOB_WAIT);
    assert_eq!(jobs.len(), 1, "the load posted no start");
    assert_eq!(jobs[0].item_id, copy.item_id);
    assert_eq!(jobs[0].asset_id, src_asset);
    assert_eq!(jobs[0].start_param, 424242);
    // The routing is not a field of the job any more (Q275's third ruling took
    // it with the one-shot door): the held door re-reads the copy's own flags
    // from the stored item at the admission, and `copy.flags` above is the
    // figure the pin's routing carries. The destination rides the job as its
    // uuid, which is what the held session is keyed by beside the item, and is
    // the stronger of the two the local id used to witness.
    assert_eq!(
        jobs[0].part,
        remote_load_uuid(REMOTE_LOAD_DEST_TEXT),
        "the posted start names another part"
    );
}

/// The pin's exclusive replacement (`SceneObjectPartInventory.cs`
/// 1011-1108 at Pin10, which `RezScriptFromPrim`'s add rides): a
/// destination that already holds an item of the name loses it, and exactly
/// the new copy stands.
#[test]
fn a_second_load_replaces_the_first_same_name_item() {
    let mut src = remote_load_part(
        remote_load_uuid(REMOTE_LOAD_SRC_TEXT),
        remote_load_uuid(REMOTE_LOAD_OWNER_TEXT),
        [1.0, 1.0, 1.0],
        "Prim",
        0,
        true,
    );
    let src_item = remote_load_loader_item();
    src.items.push(src_item.clone());
    let mut dest = remote_load_part(
        remote_load_uuid(REMOTE_LOAD_DEST_TEXT),
        remote_load_uuid(REMOTE_LOAD_OWNER_TEXT),
        REMOTE_LOAD_GUARD_SCALE,
        "Target",
        99,
        true,
    );
    let mut stale = crate::xml::blank_item(1);
    stale.item_id = Uuid::from_u128(0x4520_0031);
    stale.asset_id = Uuid::from_u128(0x4520_0032);
    stale.name = "loader".to_owned();
    stale.description = "stale".to_owned();
    dest.items.push(stale);
    let frame = TerrainFrame::with_objects(
        None,
        Arc::new(vec![
            ObjectGroup {
                from_item_id: Uuid::nil(),
                rez_parameter: None,
                parts: vec![src],
            },
            ObjectGroup {
                from_item_id: Uuid::nil(),
                rez_parameter: None,
                parts: vec![dest],
            },
        ]),
        None,
    )
    .expect("the frame builds the scene");
    let answer = remote_load_call(
        &frame,
        SCENE_REMOTE_LOAD_SCRIPT_PIN,
        remote_load_uuid(REMOTE_LOAD_SRC_TEXT),
        vec![
            REMOTE_LOAD_DEST_TEXT.as_bytes().to_vec(),
            b"loader".to_vec(),
        ],
        vec![99, 1, 424242],
    );
    assert_eq!(
        answer,
        SceneAnswer::Value(SceneValue::Int(0)),
        "the load was refused"
    );
    let dest_part = remote_load_read(&frame, REMOTE_LOAD_DEST_TEXT);
    let loaders: Vec<&InventoryItem> = dest_part
        .items
        .iter()
        .filter(|item| item.name == "loader")
        .collect();
    assert_eq!(
        loaders.len(),
        1,
        "the destination holds {} items of the name, not the one the replacement leaves",
        loaders.len()
    );
    assert_ne!(
        loaders[0].item_id,
        Uuid::from_u128(0x4520_0031),
        "the stale item stood where the copy landed"
    );
    assert_eq!(loaders[0].asset_id, src_item.asset_id);
    assert_eq!(loaders[0].description, String::new());
}

/// The serial a same-name replacement steps: the pin's removal steps it once
/// (`SceneObjectPartInventory.cs` 1490, `m_inventorySerial++` inside
/// `RemoveInventoryItem`) and the add steps it again (1093), so the wire's
/// `SelectedObject` carries two steps past the part's unset start for the
/// replacement (`LLClientView.cs` 6463 reads `sop.InventorySerial`), while a
/// fresh part's add carries one. The block's CRC takes the one step the
/// removal's scheduled full update (1494) takes; the add schedules nothing.
#[test]
fn the_replacement_steps_the_inventory_serial_twice() {
    let mut src = remote_load_part(
        remote_load_uuid(REMOTE_LOAD_SRC_TEXT),
        remote_load_uuid(REMOTE_LOAD_OWNER_TEXT),
        [1.0, 1.0, 1.0],
        "Prim",
        0,
        true,
    );
    let src_item = remote_load_loader_item();
    src.items.push(src_item.clone());
    let mut dest = remote_load_part(
        remote_load_uuid(REMOTE_LOAD_DEST_TEXT),
        remote_load_uuid(REMOTE_LOAD_OWNER_TEXT),
        REMOTE_LOAD_GUARD_SCALE,
        "Target",
        99,
        true,
    );
    let mut stale = crate::xml::blank_item(1);
    stale.item_id = Uuid::from_u128(0x4520_0031);
    stale.name = "loader".to_owned();
    dest.items.push(stale);
    let frame = TerrainFrame::with_objects(
        None,
        Arc::new(vec![
            ObjectGroup {
                from_item_id: Uuid::nil(),
                rez_parameter: None,
                parts: vec![src],
            },
            ObjectGroup {
                from_item_id: Uuid::nil(),
                rez_parameter: None,
                parts: vec![dest],
            },
        ]),
        None,
    )
    .expect("the frame builds the scene");
    let (serial_before, crc_before) = remote_load_serial_and_crc(&frame, REMOTE_LOAD_DEST_TEXT);
    let answer = remote_load_call(
        &frame,
        SCENE_REMOTE_LOAD_SCRIPT_PIN,
        remote_load_uuid(REMOTE_LOAD_SRC_TEXT),
        vec![
            REMOTE_LOAD_DEST_TEXT.as_bytes().to_vec(),
            b"loader".to_vec(),
        ],
        vec![99, 1, 424242],
    );
    assert_eq!(
        answer,
        SceneAnswer::Value(SceneValue::Int(0)),
        "the load was refused"
    );
    let (serial, crc) = remote_load_serial_and_crc(&frame, REMOTE_LOAD_DEST_TEXT);
    assert_eq!(
        serial,
        Some(serial_before.unwrap_or(0).wrapping_add(2)),
        "the replacement did not step the inventory serial the pin's two steps step it (the removal's 1490 and the add's 1093)"
    );
    assert_eq!(
        crc,
        crc_before.wrapping_add(1),
        "the replacement's wire block did not take the one CRC step the removal's scheduled full update (1494) takes"
    );
    let dest_part = remote_load_read(&frame, REMOTE_LOAD_DEST_TEXT);
    let loaders: Vec<&InventoryItem> = dest_part
        .items
        .iter()
        .filter(|item| item.name == "loader")
        .collect();
    assert_eq!(
        loaders.len(),
        1,
        "the replacement did not leave the one item it leaves"
    );
    assert_eq!(
        loaders[0].asset_id, src_item.asset_id,
        "the landed item is not the copy"
    );
    // The `Scripted` bit rides the script copy's landing: the pin sets it in
    // `CreateScriptInstance` (`SceneObjectPartInventory.cs` 492), which the
    // frame defers to its worker and the worker cannot write part state, so
    // `add_task_item` sets it with the item — the row's recorded shape, and
    // the landing's one reader in this file.
    assert_ne!(
        dest_part.flags & 0x40,
        0,
        "the landed script copy did not set the part's Scripted bit"
    );
}

/// The pin's abort paths leave the exclusive removal standing: the removal
/// commits before `AddInventoryItem` runs (`AddInventoryItemExclusive`
/// 1046-1058 — `RemoveInventoryItem` at 1053, the add at 1058), so the empty
/// name (1074-1076) answers with the gap in the inventory — the item gone, the
/// serial stepped once (1490), the block revised at the removal's one CRC step
/// (1494) — and the frame still answers the pin's success code over no posted
/// start. The exhaustion needs the name still taken after the removal: a
/// second item of the name, which the pin's id-keyed dictionary allows, plus
/// all 255 suffixes taken (1016-1024).
#[test]
fn the_exhausted_name_leaves_the_removal_committed() {
    let mut src = remote_load_part(
        remote_load_uuid(REMOTE_LOAD_SRC_TEXT),
        remote_load_uuid(REMOTE_LOAD_OWNER_TEXT),
        [1.0, 1.0, 1.0],
        "Prim",
        0,
        true,
    );
    src.items.push(remote_load_loader_item());
    let mut dest = remote_load_part(
        remote_load_uuid(REMOTE_LOAD_DEST_TEXT),
        remote_load_uuid(REMOTE_LOAD_OWNER_TEXT),
        REMOTE_LOAD_GUARD_SCALE,
        "Target",
        99,
        true,
    );
    // The first item of the name: the removal takes it.
    let mut stale = crate::xml::blank_item(1);
    stale.item_id = Uuid::from_u128(0x4520_0031);
    stale.name = "loader".to_owned();
    stale.inv_type = INV_TYPE_LSL;
    stale.asset_type = REMOTE_LOAD_ASSET_TYPE_LSL;
    dest.items.push(stale);
    // The second item of the name: the name stays taken after the removal.
    let mut duplicate = crate::xml::blank_item(1);
    duplicate.item_id = Uuid::from_u128(0x4520_0032);
    duplicate.name = "loader".to_owned();
    duplicate.asset_type = REMOTE_LOAD_ASSET_TYPE_OTHER;
    dest.items.push(duplicate);
    // All 255 suffixes taken: `FindAvailableInventoryName` finds nothing.
    for suffix in 1..256 {
        let mut filler = crate::xml::blank_item(1);
        filler.name = format!("loader {suffix}");
        dest.items.push(filler);
    }
    let frame = TerrainFrame::with_objects(
        None,
        Arc::new(vec![
            ObjectGroup {
                from_item_id: Uuid::nil(),
                rez_parameter: None,
                parts: vec![src],
            },
            ObjectGroup {
                from_item_id: Uuid::nil(),
                rez_parameter: None,
                parts: vec![dest],
            },
        ]),
        None,
    )
    .expect("the frame builds the scene");
    let inbox = frame
        .remote_load_inbox()
        .expect("the frame holds the remote-load inbox");
    let (serial_before, crc_before) = remote_load_serial_and_crc(&frame, REMOTE_LOAD_DEST_TEXT);
    let answer = remote_load_call(
        &frame,
        SCENE_REMOTE_LOAD_SCRIPT_PIN,
        remote_load_uuid(REMOTE_LOAD_SRC_TEXT),
        vec![
            REMOTE_LOAD_DEST_TEXT.as_bytes().to_vec(),
            b"loader".to_vec(),
        ],
        vec![99, 1, 424242],
    );
    assert_eq!(
        answer,
        SceneAnswer::Value(SceneValue::Int(0)),
        "the silent no-add did not answer the pin's success code"
    );
    assert!(
        jobs_n(inbox, 1, REMOTE_LOAD_JOB_WAIT).is_empty(),
        "the silent no-add posted a start"
    );
    let dest_part = remote_load_read(&frame, REMOTE_LOAD_DEST_TEXT);
    assert!(
        dest_part
            .items
            .iter()
            .all(|item| item.item_id != Uuid::from_u128(0x4520_0031)),
        "the exhausted add dropped the removal instead of committing it"
    );
    assert_eq!(
        dest_part.items.len(),
        256,
        "the destination does not hold the 256 items the committed removal leaves"
    );
    let (serial, crc) = remote_load_serial_and_crc(&frame, REMOTE_LOAD_DEST_TEXT);
    assert_eq!(
        serial,
        Some(serial_before.unwrap_or(0).wrapping_add(1)),
        "the committed removal did not step the inventory serial (1490)"
    );
    assert_eq!(
        crc,
        crc_before.wrapping_add(1),
        "the committed removal did not take the one CRC step the scheduled full update (1494) takes"
    );
}

/// A free `""` original takes the pin's same silent no-add, with the removal
/// left standing when one ran: `FindAvailableInventoryName` returns a free
/// name unchanged (`SceneObjectPartInventory.cs` 1012-1013), so the `""` the
/// removal just freed reaches `AddInventoryItem`'s length gate (1075-1076) as
/// `""` and the add returns before `TryAdd`. The gap stays — the item gone,
/// the serial stepped once (1490), the block revised at the removal's one CRC
/// step (1494) — no start is posted and the call answers the pin's success
/// code. The empty name is reachable at the pin on both ends: the serializer
/// writes the name as given, `<Name />` for an empty `WriteElementString`
/// (`SceneObjectSerializer.cs` 1931), the restore assigns the element text
/// with no empty rejection (`xml_read.rs` 508), and the source scan matches
/// `Name == name && Type == 10` (`LSLSystemAPI.cs` 3023), so a call whose
/// script name is `""` selects an empty-named script item. Against the
/// pre-fix code — the free `""` fell through the search and the copy landed —
/// the posted start, the serial's second step and the item's return are the
/// three assertions the fix turns.
#[test]
fn the_free_empty_name_leaves_the_removal_committed() {
    let mut src = remote_load_part(
        remote_load_uuid(REMOTE_LOAD_SRC_TEXT),
        remote_load_uuid(REMOTE_LOAD_OWNER_TEXT),
        [1.0, 1.0, 1.0],
        "Prim",
        0,
        true,
    );
    // The source's script of the empty name: the scan's match.
    let mut loader = crate::xml::blank_item(1);
    loader.item_id = Uuid::from_u128(0x4520_0041);
    loader.asset_id = Uuid::from_u128(0x4520_0042);
    loader.name = String::new();
    loader.inv_type = INV_TYPE_LSL;
    loader.asset_type = REMOTE_LOAD_ASSET_TYPE_LSL;
    src.items.push(loader);
    let mut dest = remote_load_part(
        remote_load_uuid(REMOTE_LOAD_DEST_TEXT),
        remote_load_uuid(REMOTE_LOAD_OWNER_TEXT),
        REMOTE_LOAD_GUARD_SCALE,
        "Target",
        99,
        true,
    );
    // The first item of the empty name: the removal takes it.
    let mut stale = crate::xml::blank_item(1);
    stale.item_id = Uuid::from_u128(0x4520_0043);
    stale.name = String::new();
    stale.inv_type = INV_TYPE_LSL;
    stale.asset_type = REMOTE_LOAD_ASSET_TYPE_LSL;
    dest.items.push(stale);
    // A keeper under another name: the removal matches names only (1046-1051),
    // and the count below proves it stays.
    let mut keeper = crate::xml::blank_item(1);
    keeper.item_id = Uuid::from_u128(0x4520_0044);
    keeper.name = "keeper".to_owned();
    keeper.asset_type = REMOTE_LOAD_ASSET_TYPE_OTHER;
    dest.items.push(keeper);
    let frame = TerrainFrame::with_objects(
        None,
        Arc::new(vec![
            ObjectGroup {
                from_item_id: Uuid::nil(),
                rez_parameter: None,
                parts: vec![src],
            },
            ObjectGroup {
                from_item_id: Uuid::nil(),
                rez_parameter: None,
                parts: vec![dest],
            },
        ]),
        None,
    )
    .expect("the frame builds the scene");
    let inbox = frame
        .remote_load_inbox()
        .expect("the frame holds the remote-load inbox");
    let (serial_before, crc_before) = remote_load_serial_and_crc(&frame, REMOTE_LOAD_DEST_TEXT);
    let answer = remote_load_call(
        &frame,
        SCENE_REMOTE_LOAD_SCRIPT_PIN,
        remote_load_uuid(REMOTE_LOAD_SRC_TEXT),
        vec![REMOTE_LOAD_DEST_TEXT.as_bytes().to_vec(), b"".to_vec()],
        vec![99, 1, 424242],
    );
    assert_eq!(
        answer,
        SceneAnswer::Value(SceneValue::Int(0)),
        "the silent no-add did not answer the pin's success code"
    );
    assert!(
        jobs_n(inbox, 1, REMOTE_LOAD_JOB_WAIT).is_empty(),
        "the silent no-add posted a start"
    );
    let dest_part = remote_load_read(&frame, REMOTE_LOAD_DEST_TEXT);
    assert!(
        dest_part
            .items
            .iter()
            .all(|item| item.item_id != Uuid::from_u128(0x4520_0043)),
        "the free-empty add dropped the removal instead of committing it"
    );
    assert_eq!(
        dest_part.items.len(),
        1,
        "the destination does not hold the keeper alone the committed removal leaves"
    );
    let (serial, crc) = remote_load_serial_and_crc(&frame, REMOTE_LOAD_DEST_TEXT);
    assert_eq!(
        serial,
        Some(serial_before.unwrap_or(0).wrapping_add(1)),
        "the committed removal did not step the inventory serial (1490)"
    );
    assert_eq!(
        crc,
        crc_before.wrapping_add(1),
        "the committed removal did not take the one CRC step the scheduled full update (1494) takes"
    );
}

/// The same silent no-add with no removal to leave standing: the destination
/// holds no `""` item, the free original still reaches `AddInventoryItem`'s
/// length gate (1075-1076) unchanged, and nothing moves — no item, no serial
/// step, no CRC step, no posted start, the pin's success code. Against the
/// pre-fix code the free `""` landed as an item and posted a start.
#[test]
fn the_free_empty_name_adds_nothing_when_no_removal_ran() {
    let mut src = remote_load_part(
        remote_load_uuid(REMOTE_LOAD_SRC_TEXT),
        remote_load_uuid(REMOTE_LOAD_OWNER_TEXT),
        [1.0, 1.0, 1.0],
        "Prim",
        0,
        true,
    );
    let mut loader = crate::xml::blank_item(1);
    loader.item_id = Uuid::from_u128(0x4520_0045);
    loader.asset_id = Uuid::from_u128(0x4520_0046);
    loader.name = String::new();
    loader.inv_type = INV_TYPE_LSL;
    loader.asset_type = REMOTE_LOAD_ASSET_TYPE_LSL;
    src.items.push(loader);
    let mut dest = remote_load_part(
        remote_load_uuid(REMOTE_LOAD_DEST_TEXT),
        remote_load_uuid(REMOTE_LOAD_OWNER_TEXT),
        REMOTE_LOAD_GUARD_SCALE,
        "Target",
        99,
        true,
    );
    // No item of the empty name: the removal finds nothing, and the keeper
    // shows the inventory untouched.
    let mut keeper = crate::xml::blank_item(1);
    keeper.item_id = Uuid::from_u128(0x4520_0047);
    keeper.name = "keeper".to_owned();
    keeper.asset_type = REMOTE_LOAD_ASSET_TYPE_OTHER;
    dest.items.push(keeper);
    let frame = TerrainFrame::with_objects(
        None,
        Arc::new(vec![
            ObjectGroup {
                from_item_id: Uuid::nil(),
                rez_parameter: None,
                parts: vec![src],
            },
            ObjectGroup {
                from_item_id: Uuid::nil(),
                rez_parameter: None,
                parts: vec![dest],
            },
        ]),
        None,
    )
    .expect("the frame builds the scene");
    let inbox = frame
        .remote_load_inbox()
        .expect("the frame holds the remote-load inbox");
    let (serial_before, crc_before) = remote_load_serial_and_crc(&frame, REMOTE_LOAD_DEST_TEXT);
    let answer = remote_load_call(
        &frame,
        SCENE_REMOTE_LOAD_SCRIPT_PIN,
        remote_load_uuid(REMOTE_LOAD_SRC_TEXT),
        vec![REMOTE_LOAD_DEST_TEXT.as_bytes().to_vec(), b"".to_vec()],
        vec![99, 1, 424242],
    );
    assert_eq!(
        answer,
        SceneAnswer::Value(SceneValue::Int(0)),
        "the silent no-add did not answer the pin's success code"
    );
    assert!(
        jobs_n(inbox, 1, REMOTE_LOAD_JOB_WAIT).is_empty(),
        "the silent no-add posted a start"
    );
    let dest_part = remote_load_read(&frame, REMOTE_LOAD_DEST_TEXT);
    assert_eq!(
        dest_part.items.len(),
        1,
        "the free-empty add landed an item the pin's length gate drops"
    );
    let (serial, crc) = remote_load_serial_and_crc(&frame, REMOTE_LOAD_DEST_TEXT);
    assert_eq!(
        serial, serial_before,
        "the silent no-add stepped the inventory serial; 1490 is the removal's"
    );
    assert_eq!(
        crc, crc_before,
        "the silent no-add took a CRC step; 1494 is the removal's"
    );
}

/// The cap is Ferroan's own gate and it sits between the pin's name search and
/// `TryAdd` — so the removal that ran before both still commits when the cap
/// refuses: the count the add would make is past the cap (`object.task-items`,
/// read the post-removal length as the store load's own count reads it,
/// `objects.rs` 507-524), the answer is the code 11, and the destination keeps
/// the gap the committed removal leaves. The scene needs the cap-plus-one
/// shape: the removal brings the count to the cap and the add's own step past
/// it.
#[test]
fn the_cap_leaves_the_removal_committed() {
    let mut src = remote_load_part(
        remote_load_uuid(REMOTE_LOAD_SRC_TEXT),
        remote_load_uuid(REMOTE_LOAD_OWNER_TEXT),
        [1.0, 1.0, 1.0],
        "Prim",
        0,
        true,
    );
    src.items.push(remote_load_loader_item());
    let mut dest = remote_load_part(
        remote_load_uuid(REMOTE_LOAD_DEST_TEXT),
        remote_load_uuid(REMOTE_LOAD_OWNER_TEXT),
        REMOTE_LOAD_GUARD_SCALE,
        "Target",
        99,
        true,
    );
    let mut stale = crate::xml::blank_item(1);
    stale.item_id = Uuid::from_u128(0x4520_0031);
    stale.name = "loader".to_owned();
    stale.inv_type = INV_TYPE_LSL;
    stale.asset_type = REMOTE_LOAD_ASSET_TYPE_LSL;
    dest.items.push(stale);
    for index in 0..crate::objects::MAX_TASK_ITEMS {
        let mut filler = crate::xml::blank_item(1);
        filler.name = format!("filler {index}");
        dest.items.push(filler);
    }
    let frame = TerrainFrame::with_objects(
        None,
        Arc::new(vec![
            ObjectGroup {
                from_item_id: Uuid::nil(),
                rez_parameter: None,
                parts: vec![src],
            },
            ObjectGroup {
                from_item_id: Uuid::nil(),
                rez_parameter: None,
                parts: vec![dest],
            },
        ]),
        None,
    )
    .expect("the frame builds the scene");
    let inbox = frame
        .remote_load_inbox()
        .expect("the frame holds the remote-load inbox");
    let (serial_before, crc_before) = remote_load_serial_and_crc(&frame, REMOTE_LOAD_DEST_TEXT);
    let answer = remote_load_call(
        &frame,
        SCENE_REMOTE_LOAD_SCRIPT_PIN,
        remote_load_uuid(REMOTE_LOAD_SRC_TEXT),
        vec![
            REMOTE_LOAD_DEST_TEXT.as_bytes().to_vec(),
            b"loader".to_vec(),
        ],
        vec![99, 1, 424242],
    );
    assert_eq!(
        answer,
        SceneAnswer::Value(SceneValue::Int(11)),
        "the load over the task cap did not answer the cap's refusal"
    );
    assert!(
        jobs_n(inbox, 1, REMOTE_LOAD_JOB_WAIT).is_empty(),
        "the refused load posted a start"
    );
    let dest_part = remote_load_read(&frame, REMOTE_LOAD_DEST_TEXT);
    assert!(
        dest_part
            .items
            .iter()
            .all(|item| item.item_id != Uuid::from_u128(0x4520_0031)),
        "the cap's refusal dropped the removal instead of committing it"
    );
    assert_eq!(
        dest_part.items.len(),
        crate::objects::MAX_TASK_ITEMS as usize,
        "the destination does not hold the cap-count items the committed removal leaves"
    );
    let (serial, crc) = remote_load_serial_and_crc(&frame, REMOTE_LOAD_DEST_TEXT);
    assert_eq!(
        serial,
        Some(serial_before.unwrap_or(0).wrapping_add(1)),
        "the committed removal did not step the inventory serial (1490)"
    );
    assert_eq!(
        crc,
        crc_before.wrapping_add(1),
        "the committed removal did not take the one CRC step the scheduled full update (1494) takes"
    );
}

/// The `TryAdd` refusal (1085, 1098-1099) is the third abort under which the
/// removal commits: the random item id the copy carries (`UUID.Random()`,
/// `Scene.Inventory.cs` 2805) makes it unreachable from the handler, so the
/// shape runs through `add_task_item` directly — an item whose id an existing
/// item already holds, the blank's nil id standing in for the random one — and
/// the removal that ran before the add still stands committed, its serial and
/// CRC stepping as the other two aborts step them.
#[test]
fn the_taken_item_id_leaves_the_removal_committed() {
    let mut dest = remote_load_part(
        remote_load_uuid(REMOTE_LOAD_DEST_TEXT),
        remote_load_uuid(REMOTE_LOAD_OWNER_TEXT),
        REMOTE_LOAD_GUARD_SCALE,
        "Target",
        99,
        true,
    );
    // The first item of the name: the removal takes it.
    let mut held = crate::xml::blank_item(1);
    held.item_id = Uuid::from_u128(0x4520_0031);
    held.name = "loader".to_owned();
    held.inv_type = INV_TYPE_LSL;
    held.asset_type = REMOTE_LOAD_ASSET_TYPE_LSL;
    dest.items.push(held);
    // The taken id's holder: `TryAdd`'s refusal.
    let mut other = crate::xml::blank_item(1);
    other.name = "notecard".to_owned();
    other.asset_type = REMOTE_LOAD_ASSET_TYPE_OTHER;
    dest.items.push(other);
    let frame = TerrainFrame::with_objects(
        None,
        Arc::new(vec![ObjectGroup {
            from_item_id: Uuid::nil(),
            rez_parameter: None,
            parts: vec![dest],
        }]),
        None,
    )
    .expect("the frame builds the scene");
    let (serial_before, crc_before) = remote_load_serial_and_crc(&frame, REMOTE_LOAD_DEST_TEXT);
    let local = frame
        .objects
        .local_id_of_uuid(remote_load_uuid(REMOTE_LOAD_DEST_TEXT))
        .expect("the frame holds the destination");
    let mut incoming = crate::xml::blank_item(1);
    incoming.name = "loader".to_owned();
    incoming.inv_type = INV_TYPE_LSL;
    incoming.asset_type = REMOTE_LOAD_ASSET_TYPE_LSL;
    let result = frame.objects.add_task_item(local, incoming);
    assert!(
        matches!(
            result,
            crate::stored_scene::TaskItemAdd::Silent(Some(id))
                if id == Uuid::from_u128(0x4520_0031)
        ),
        "the taken id did not answer the pin's silent no-add carrying the id the exclusive removal took (Q799)"
    );
    let dest_part = remote_load_read(&frame, REMOTE_LOAD_DEST_TEXT);
    assert!(
        dest_part
            .items
            .iter()
            .all(|item| item.item_id != Uuid::from_u128(0x4520_0031)),
        "the silent no-add dropped the removal instead of committing it"
    );
    assert_eq!(
        dest_part.items.len(),
        1,
        "the destination does not hold the one item the committed removal leaves"
    );
    let (serial, crc) = remote_load_serial_and_crc(&frame, REMOTE_LOAD_DEST_TEXT);
    assert_eq!(
        serial,
        Some(serial_before.unwrap_or(0).wrapping_add(1)),
        "the committed removal did not step the inventory serial (1490)"
    );
    assert_eq!(
        crc,
        crc_before.wrapping_add(1),
        "the committed removal did not take the one CRC step the scheduled full update (1494) takes"
    );
    // The bit-setting's guard: a successful add whose item is not a script
    // leaves the `Scripted` bit unset — the pin's other setter is
    // `CreateScriptInstance` (492), which this row defers to its worker, so
    // `add_task_item`'s `is_script` is the landing's only writer and a
    // non-script item must not move the part's flags.
    let mut texture = crate::xml::blank_item(1);
    texture.item_id = Uuid::from_u128(0x4520_0033);
    texture.name = "texture".to_owned();
    texture.asset_type = REMOTE_LOAD_ASSET_TYPE_OTHER;
    let landed = frame.objects.add_task_item(local, texture);
    assert!(
        matches!(landed, crate::stored_scene::TaskItemAdd::Added(None)),
        "the non-script add did not land, and it carried no removal: the destination held no item of its name"
    );
    let after = remote_load_read(&frame, REMOTE_LOAD_DEST_TEXT);
    assert_eq!(
        after.items.len(),
        2,
        "the destination does not hold the non-script add beside the kept item"
    );
    assert_eq!(
        after.flags & 0x40,
        0,
        "the non-script add set the part's Scripted bit"
    );
}

/// Ferroan's bound the recording cannot carry: the start queue holds
/// `REMOTE_LOAD_JOBS` starts; the seventeenth's refusal answers the
/// queue-full code (10) while the copied item stays, and every admitted
/// start is held under its own item id (docs/found/Q452.md).
#[test]
fn the_queue_refuses_a_seventeenth_start() {
    let scene = remote_load_scene(
        RemoteLoadLoader::Script,
        Some(remote_load_passing_dest()),
        false,
    );
    let inbox = scene
        .frame
        .remote_load_inbox()
        .expect("the frame holds the remote-load inbox");
    for load in 0..REMOTE_LOAD_JOBS {
        let answer = remote_load_call(
            &scene.frame,
            SCENE_REMOTE_LOAD_SCRIPT_PIN,
            remote_load_uuid(REMOTE_LOAD_SRC_TEXT),
            vec![
                REMOTE_LOAD_DEST_TEXT.as_bytes().to_vec(),
                b"loader".to_vec(),
            ],
            vec![99, 1, 424242],
        );
        assert_eq!(
            answer,
            SceneAnswer::Value(SceneValue::Int(0)),
            "load {load} was not admitted"
        );
    }
    let answer = remote_load_call(
        &scene.frame,
        SCENE_REMOTE_LOAD_SCRIPT_PIN,
        remote_load_uuid(REMOTE_LOAD_SRC_TEXT),
        vec![
            REMOTE_LOAD_DEST_TEXT.as_bytes().to_vec(),
            b"loader".to_vec(),
        ],
        vec![99, 1, 424242],
    );
    assert_eq!(
        answer,
        SceneAnswer::Value(SceneValue::Int(10)),
        "the start over the queue's bound did not answer the refusal"
    );
    let jobs = jobs_n(inbox, REMOTE_LOAD_JOBS, REMOTE_LOAD_JOB_WAIT);
    assert_eq!(
        jobs.len(),
        REMOTE_LOAD_JOBS,
        "the queue holds {} starts, not the bound's {}",
        jobs.len(),
        REMOTE_LOAD_JOBS
    );
    // The item id is what the held session is keyed by (Q275's third ruling
    // took the surrogate id with the one-shot door), so two loads sharing one
    // would evict one another's session rather than merely share a log line.
    let mut item_ids: Vec<Uuid> = jobs.iter().map(|job| job.item_id).collect();
    item_ids.sort_unstable();
    item_ids.dedup();
    assert_eq!(
        item_ids.len(),
        REMOTE_LOAD_JOBS,
        "two posted starts share an item id"
    );
    assert!(
        jobs.iter().all(|job| job.start_param == 424242),
        "a posted start lost the call's parameter"
    );
    // The exclusive replacement leaves the last copy alone on the
    // destination, and the refused start's copy stays with it.
    let dest_part = remote_load_read(&scene.frame, REMOTE_LOAD_DEST_TEXT);
    assert_eq!(
        dest_part
            .items
            .iter()
            .filter(|item| item.name == "loader")
            .count(),
        1,
        "the destination does not hold exactly one copy after the loads"
    );
}

/// Ferroan's bound the recording cannot carry: the part's task inventory
/// holds `MAX_TASK_ITEMS` items; a load over the cap answers the cap's code
/// (11), posts no start, and lands nothing (docs/found/Q452.md).
#[test]
fn the_task_cap_refuses_a_start_over_a_full_inventory() {
    let mut src = remote_load_part(
        remote_load_uuid(REMOTE_LOAD_SRC_TEXT),
        remote_load_uuid(REMOTE_LOAD_OWNER_TEXT),
        [1.0, 1.0, 1.0],
        "Prim",
        0,
        true,
    );
    src.items.push(remote_load_loader_item());
    let mut dest = remote_load_part(
        remote_load_uuid(REMOTE_LOAD_DEST_TEXT),
        remote_load_uuid(REMOTE_LOAD_OWNER_TEXT),
        REMOTE_LOAD_GUARD_SCALE,
        "Target",
        99,
        true,
    );
    for index in 0..crate::objects::MAX_TASK_ITEMS {
        let mut filler = crate::xml::blank_item(1);
        filler.name = format!("filler {index}");
        dest.items.push(filler);
    }
    let frame = TerrainFrame::with_objects(
        None,
        Arc::new(vec![
            ObjectGroup {
                from_item_id: Uuid::nil(),
                rez_parameter: None,
                parts: vec![src],
            },
            ObjectGroup {
                from_item_id: Uuid::nil(),
                rez_parameter: None,
                parts: vec![dest],
            },
        ]),
        None,
    )
    .expect("the frame builds the scene");
    let inbox = frame
        .remote_load_inbox()
        .expect("the frame holds the remote-load inbox");
    let answer = remote_load_call(
        &frame,
        SCENE_REMOTE_LOAD_SCRIPT_PIN,
        remote_load_uuid(REMOTE_LOAD_SRC_TEXT),
        vec![
            REMOTE_LOAD_DEST_TEXT.as_bytes().to_vec(),
            b"loader".to_vec(),
        ],
        vec![99, 1, 424242],
    );
    assert_eq!(
        answer,
        SceneAnswer::Value(SceneValue::Int(11)),
        "the load over the task cap did not answer the cap's refusal"
    );
    assert!(
        jobs_n(inbox, 1, REMOTE_LOAD_JOB_WAIT).is_empty(),
        "the refused load posted a start"
    );
    let dest_part = remote_load_read(&frame, REMOTE_LOAD_DEST_TEXT);
    assert!(
        dest_part.items.iter().all(|item| item.name != "loader"),
        "the refused load landed a copy"
    );
}

/// The queue-full refusal as a real caller script hears it, the review's
/// remedy for the two Ferroan-only shouts having no script-level witness
/// (`docs/found/Q452.md`): the scene the frame's own test fills —
/// `REMOTE_LOAD_JOBS` admitted loads on the queue — and the recording's
/// match source run through the region-start path, so the script's call is
/// the seventeenth, the trampoline's case-10 arm
/// (`remote_load_script_pin.cpp` 167-174) speaks the refusal, and the
/// start's says carry the line. The channel and the `Script error: ` prefix
/// are the pin's (ShoutError speaks on DEBUG_CHANNEL, LSLSystemAPI.cs
/// 658-662; the prefix rides every shout, as the recorded sections carry
/// them); the detail is Ferroan's own — the binding is the line's only
/// writer, and the test compares the text the production path delivers
/// against it.
#[test]
fn the_caller_script_hears_the_queue_full_refusal() {
    let scene = remote_load_scene(
        RemoteLoadLoader::Script,
        Some(remote_load_passing_dest()),
        false,
    );
    let frame = &scene.frame;
    let inbox = frame
        .remote_load_inbox()
        .expect("the frame holds the remote-load inbox");
    // Fill the queue through the frame's own channel, as the named test does.
    for load in 0..REMOTE_LOAD_JOBS {
        let answer = remote_load_call(
            frame,
            SCENE_REMOTE_LOAD_SCRIPT_PIN,
            remote_load_uuid(REMOTE_LOAD_SRC_TEXT),
            vec![
                REMOTE_LOAD_DEST_TEXT.as_bytes().to_vec(),
                b"loader".to_vec(),
            ],
            vec![99, 1, 424242],
        );
        assert_eq!(
            answer,
            SceneAnswer::Value(SceneValue::Int(0)),
            "load {load} was not admitted"
        );
    }
    // The real caller: the recording's match source, whose state_entry makes
    // the section's call on the source part's own scale, under the loader
    // item the section's scene stores.
    let recording = remote_load_recording();
    let started = remote_load_start(
        frame,
        remote_load_uuid(REMOTE_LOAD_SRC_TEXT),
        Uuid::from_u128(REMOTE_LOAD_LOADER_ITEM),
        Uuid::from_u128(REMOTE_LOAD_LOADER_ASSET),
        recording.source("match"),
    );
    match started {
        RegionScriptOutcome::Started {
            says,
            sleep,
            says_truncated,
            finished,
            ..
        } => {
            assert!(!says_truncated, "the refusal's says were truncated");
            assert!(
                !finished,
                "the caller finished its start, and the refusal's three seconds park it"
            );
            assert_eq!(
                sleep, 3.0,
                "the refusal did not sleep the pin's three seconds"
            );
            assert_say_lines(
                "queue-full refusal",
                &[(
                    REMOTE_LOAD_DEBUG_CHANNEL,
                    b"Script error: llRemoteLoadScriptPin: the remote-load start queue is full"
                        .to_vec(),
                )],
                &says,
            );
        }
        other => panic!("the caller did not start: {other:?}"),
    }
    // The queue still holds the admitted loads' starts, one per load, and the
    // refused call posted none of its own: the handler answers the code-10
    // refusal — the line the caller just heard — only from the `try_send`
    // failure that sends nothing. (The wait count is the bound's, not one
    // past it: a count no load can post would pay the window and race the
    // waiter's answer, the flake the first run of this test hit.)
    let jobs = jobs_n(inbox, REMOTE_LOAD_JOBS, REMOTE_LOAD_JOB_WAIT);
    assert_eq!(
        jobs.len(),
        REMOTE_LOAD_JOBS,
        "the queue does not hold the admitted loads' starts"
    );
    // The item id is what the held session is keyed by (Q275's third ruling
    // took the surrogate id with the one-shot door), so two loads sharing one
    // would evict one another's session rather than merely share a log line.
    let mut item_ids: Vec<Uuid> = jobs.iter().map(|job| job.item_id).collect();
    item_ids.sort_unstable();
    item_ids.dedup();
    assert_eq!(
        item_ids.len(),
        REMOTE_LOAD_JOBS,
        "two posted starts share an item id"
    );
    assert!(
        jobs.iter().all(|job| job.start_param == 424242),
        "an admitted start lost the call's parameter"
    );
    // The refused start's copy stays with the destination, as the pin's item
    // stays when its rez throws (the binding's case-10 comment).
    let dest_part = remote_load_read(frame, REMOTE_LOAD_DEST_TEXT);
    assert_eq!(
        dest_part
            .items
            .iter()
            .filter(|item| item.name == "loader")
            .count(),
        1,
        "the destination does not hold exactly one copy after the refusal"
    );
}

/// The task-cap refusal as a real caller script hears it: the scene the
/// frame's own cap test builds — the destination at `MAX_TASK_ITEMS` — and
/// the recording's match source run through the region-start path, so the
/// trampoline's case-11 arm (`remote_load_script_pin.cpp` 175-180) speaks
/// the refusal and the start's says carry the line. The channel and prefix
/// are the pin's as above; the detail is Ferroan's own, the binding the
/// line's only writer.
#[test]
fn the_caller_script_hears_the_task_cap_refusal() {
    let mut src = remote_load_part(
        remote_load_uuid(REMOTE_LOAD_SRC_TEXT),
        remote_load_uuid(REMOTE_LOAD_OWNER_TEXT),
        [1.0, 1.0, 1.0],
        "Prim",
        0,
        true,
    );
    src.items.push(remote_load_loader_item());
    let mut dest = remote_load_part(
        remote_load_uuid(REMOTE_LOAD_DEST_TEXT),
        remote_load_uuid(REMOTE_LOAD_OWNER_TEXT),
        REMOTE_LOAD_GUARD_SCALE,
        "Target",
        99,
        true,
    );
    for index in 0..crate::objects::MAX_TASK_ITEMS {
        let mut filler = crate::xml::blank_item(1);
        filler.name = format!("filler {index}");
        dest.items.push(filler);
    }
    let frame = TerrainFrame::with_objects(
        None,
        Arc::new(vec![
            ObjectGroup {
                from_item_id: Uuid::nil(),
                rez_parameter: None,
                parts: vec![src],
            },
            ObjectGroup {
                from_item_id: Uuid::nil(),
                rez_parameter: None,
                parts: vec![dest],
            },
        ]),
        None,
    )
    .expect("the frame builds the scene");
    let inbox = frame
        .remote_load_inbox()
        .expect("the frame holds the remote-load inbox");
    let recording = remote_load_recording();
    let started = remote_load_start(
        &frame,
        remote_load_uuid(REMOTE_LOAD_SRC_TEXT),
        Uuid::from_u128(REMOTE_LOAD_LOADER_ITEM),
        Uuid::from_u128(REMOTE_LOAD_LOADER_ASSET),
        recording.source("match"),
    );
    match started {
        RegionScriptOutcome::Started {
            says,
            sleep,
            says_truncated,
            finished,
            ..
        } => {
            assert!(!says_truncated, "the refusal's says were truncated");
            assert!(
                !finished,
                "the caller finished its start, and the refusal's three seconds park it"
            );
            assert_eq!(
                sleep, 3.0,
                "the refusal did not sleep the pin's three seconds"
            );
            assert_say_lines(
                "task-cap refusal",
                &[(
                    REMOTE_LOAD_DEBUG_CHANNEL,
                    b"Script error: llRemoteLoadScriptPin: the part holds no room for another task item"
                        .to_vec(),
                )],
                &says,
            );
        }
        other => panic!("the caller did not start: {other:?}"),
    }
    // The refused load posts no start and lands no copy, as the named test
    // proves at the frame and the binding's case-11 comment states.
    assert!(
        jobs_n(inbox, 1, REMOTE_LOAD_JOB_WAIT).is_empty(),
        "the refused load posted a start"
    );
    let dest_part = remote_load_read(&frame, REMOTE_LOAD_DEST_TEXT);
    assert!(
        dest_part.items.iter().all(|item| item.name != "loader"),
        "the refused load landed a copy"
    );
}

/// The write-lands-on-the-calling-part rule through the frame's own channel:
/// the setter writes the part the call names as its owner (`m_host`,
/// 2961-2964) and nothing else; the missing pin and the gone part answer
/// what the handler answers for a broken bridge shape.
#[test]
fn the_setter_writes_the_calling_parts_pin_and_no_ones_elses() {
    let scene = remote_load_scene(
        RemoteLoadLoader::Script,
        Some(RemoteLoadDest {
            owner: remote_load_uuid(REMOTE_LOAD_OWNER_TEXT),
            pin: 0,
            modify: true,
        }),
        false,
    );
    let answer = remote_load_call(
        &scene.frame,
        SCENE_SET_REMOTE_SCRIPT_ACCESS_PIN,
        remote_load_uuid(REMOTE_LOAD_SRC_TEXT),
        vec![],
        vec![4242],
    );
    assert_eq!(
        answer,
        SceneAnswer::Value(SceneValue::Void),
        "the pin write is not the pin's no-answer"
    );
    assert_eq!(
        remote_load_read(&scene.frame, REMOTE_LOAD_SRC_TEXT).script_access_pin,
        4242,
        "the setter's write did not land on the calling part"
    );
    assert_eq!(
        remote_load_read(&scene.frame, REMOTE_LOAD_DEST_TEXT).script_access_pin,
        0,
        "the setter's write touched another part"
    );
    // The missing pin is the internal mismatch: the generated arm admitted
    // the marker's count, so a missing slot answers the mismatch.
    let answer = remote_load_call(
        &scene.frame,
        SCENE_SET_REMOTE_SCRIPT_ACCESS_PIN,
        remote_load_uuid(REMOTE_LOAD_SRC_TEXT),
        vec![],
        vec![],
    );
    assert_eq!(
        answer,
        SceneAnswer::Failed("llSetRemoteScriptAccessPin arrived without its pin".into()),
        "the missing pin was not refused"
    );
    // A gone part answers the no-write, and touches nothing.
    let gone = Uuid::from_u128(0x4520_0041);
    let answer = remote_load_call(
        &scene.frame,
        SCENE_SET_REMOTE_SCRIPT_ACCESS_PIN,
        gone,
        vec![],
        vec![7],
    );
    assert_eq!(
        answer,
        SceneAnswer::Value(SceneValue::Void),
        "the gone part's write is not the no-write"
    );
    assert_eq!(
        remote_load_read(&scene.frame, REMOTE_LOAD_SRC_TEXT).script_access_pin,
        4242,
        "the gone part's write touched the source"
    );
}

/// The deprecated call through the frame's own channel: the handler reads no
/// state and writes none — the pin's body (10520-10524) parses nothing and
/// loads nothing — and the shout the recording keeps is what the trampoline
/// speaks after this answer.
#[test]
fn the_deprecated_call_reads_and_writes_nothing() {
    let scene = remote_load_scene(
        RemoteLoadLoader::Script,
        Some(remote_load_passing_dest()),
        false,
    );
    let inbox = scene
        .frame
        .remote_load_inbox()
        .expect("the frame holds the remote-load inbox");
    let answer = remote_load_call(
        &scene.frame,
        SCENE_REMOTE_LOAD_SCRIPT,
        remote_load_uuid(REMOTE_LOAD_SRC_TEXT),
        vec![
            REMOTE_LOAD_DEST_TEXT.as_bytes().to_vec(),
            b"loader".to_vec(),
        ],
        vec![1, 424242],
    );
    assert_eq!(
        answer,
        SceneAnswer::Value(SceneValue::Void),
        "the deprecated call is not the no-op"
    );
    assert!(
        jobs_n(inbox, 1, REMOTE_LOAD_JOB_WAIT).is_empty(),
        "the deprecated call posted a start"
    );
    let dest_part = remote_load_read(&scene.frame, REMOTE_LOAD_DEST_TEXT);
    assert!(
        dest_part.items.iter().all(|item| item.name != "loader"),
        "the deprecated call landed a copy"
    );
    assert_eq!(
        dest_part.script_access_pin, 99,
        "the deprecated call touched the destination's pin"
    );
    assert_eq!(
        remote_load_read(&scene.frame, REMOTE_LOAD_SRC_TEXT).script_access_pin,
        0,
        "the deprecated call touched the source's pin"
    );
}

/// The internal mismatch's answers: the generated arm admitted the marker's
/// counts, so a missing slot — not one of the pin's refusals — is what the
/// handler answers, and the gone calling part is the bridge's null-host
/// shape's own.
#[test]
fn a_missing_argument_is_the_internal_mismatch() {
    let scene = remote_load_scene(
        RemoteLoadLoader::Script,
        Some(remote_load_passing_dest()),
        false,
    );
    // No ints at all: the first slot the chain reads is missing.
    let answer = remote_load_call(
        &scene.frame,
        SCENE_REMOTE_LOAD_SCRIPT_PIN,
        remote_load_uuid(REMOTE_LOAD_SRC_TEXT),
        vec![
            REMOTE_LOAD_DEST_TEXT.as_bytes().to_vec(),
            b"loader".to_vec(),
        ],
        vec![],
    );
    assert_eq!(
        answer,
        SceneAnswer::Failed("llRemoteLoadScriptPin arrived without its pin".into()),
        "the missing pin was not refused"
    );
    // No texts: the target slot is missing.
    let answer = remote_load_call(
        &scene.frame,
        SCENE_REMOTE_LOAD_SCRIPT_PIN,
        remote_load_uuid(REMOTE_LOAD_SRC_TEXT),
        vec![],
        vec![99, 1, 424242],
    );
    assert_eq!(
        answer,
        SceneAnswer::Failed("llRemoteLoadScriptPin arrived without its target".into()),
        "the missing target was not refused"
    );
    // The gone calling part: the owner names no live part.
    let gone = Uuid::from_u128(0x4520_0041);
    let answer = remote_load_call(
        &scene.frame,
        SCENE_REMOTE_LOAD_SCRIPT_PIN,
        gone,
        vec![
            REMOTE_LOAD_DEST_TEXT.as_bytes().to_vec(),
            b"loader".to_vec(),
        ],
        vec![99, 1, 424242],
    );
    assert_eq!(
        answer,
        SceneAnswer::Failed("llRemoteLoadScriptPin arrived without its source part".into()),
        "the gone source part was not refused"
    );
}
