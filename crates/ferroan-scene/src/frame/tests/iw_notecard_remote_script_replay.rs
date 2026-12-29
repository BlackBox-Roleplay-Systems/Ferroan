// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

//! Q561's P4.G27.5 recording against the pin:
//! `fixtures/script-oracle/iw-notecard-remote-script.txt`, written by
//! `tools/script-oracle` from a real Phlox engine on the Tranquillity pin in
//! twenty sections — the eight `iwMakeNotecard` sections (the join's
//! newline between the items, the parity list, the name already used three
//! times, the empty name, the near-cap body — the largest list the pin's
//! engine charges a script to hold, the cap's own 65,536-unit edge being
//! unreachable from a pin script and held here as a direct witness below —
//! the units-not-bytes edge, the empty list, and the pin's own storage
//! failure) and the twelve
//! `iwRemoteLoadScriptPin` sections (the passing load, the pin's refusals in
//! the pin's order, and the stopped copy) — replayed here on the Ferroan
//! frame through the region-start path and the frame's own scene-call
//! channel (D39: the frame owns the scene state, and the script thread
//! blocks for the answer while the frame thread answers its own request
//! loop), on the script thread's frozen clock.
//!
//! The frozen clock is the pin's harness seam ported: the oracle froze the
//! engine's clock (`Clock.SetSourceForTesting`) and moved it by hand, and
//! `ScriptThread::set_region_clock` freezes the region sessions' clock and
//! pumps the scheduler at the reading (P4.6's verification seam). Every
//! park reads at the frozen clock — the notecard sections' five seconds
//! (`LSLSystemAPI.cs` 5766, the body's `finally`, on every path past the
//! pre-try null-host return) and the load sections' three (3073 and the
//! early refusals' own) — and the handler's statement after the call is
//! suspended in the pause the way the pin's scheduler suspends it: the
//! engine yields the handler at the next safepoint once the sleep is set
//! (Q375's readings — the suspended handler said nothing before its wake),
//! so the done and return says arrive on the wake's drive and not inside
//! the call's. The pin's own readings of the same parks are the recording's
//! `sleep` and `state` lines, and each is tied here before the run.
//!
//! The load sections' recorded wake reads the call's 3000: the pin's inline
//! shim (SyscallShim.cs 6091-6102) runs the body on the script thread, the
//! direct `ScriptSleep` write (241-250) puts the caller to sleep, and the
//! scheduler takes the now-sleeping caller off the run queue at the opcode
//! boundary after the call (`DoTimeslices` over `CheckRunstateChange`,
//! PhloxExecutionScheduler.cs 1434-1441) — the return's say is deferred to
//! the wake, and the say leaves a throttled `ChatSleep` 15 of its own behind
//! it before the caller reaches Waiting. Ferroan stops the handler the same
//! way (the engine yields at the next safepoint once the sleep is set) but
//! models no say throttle (the strings recording's note, cited at
//! `executor.cpp`'s shout): the trampoline's three seconds are the park the
//! frozen clock reads on both sides, and `docs/found/Q561.md` records the
//! mechanism with Q452's sleep bullet and its 2026-12-19 addendum.
//!
//! # What the replay compares
//!
//! Every notecard section: the run's says against the recording's, byte for
//! byte, channel and all — the immediate ones the call spoke inside the
//! drive and the deferred ones the wake's drive delivered — then the
//! inventory the run left, read back the way the pin's own test reads it:
//! the item's name, description (`Script Generated Notecard`, the pin's
//! capitalized one), type, inventory type and the five permission masks
//! against the recorded figures — base, current **and** next at
//! `PermissionMask.All`, 581632, Export in none of them (5748-5751) — the
//! owner/creator/parent/creation-date relations the pin's assertions
//! establish recomputed here, the item ids distinct and non-zero, and each
//! item's asset against the job the frame queued for it: the type, the
//! requested name, the description, the owner as its creator, and the
//! **whole Linden document's length and SHA-256** — the notecard text read
//! back, over the header, the body's byte count, the body and the closing
//! brace **and newline** the os document does not carry. The digests are the
//! pin's bytes, not Ferroan's rule applied to itself: a join one newline off,
//! a trailing newline, a cut at the cap, a byte cap instead of the units one
//! and a float spelled in Rust's shortest form all read as different
//! digests, and the named sections' bodies are asserted byte for byte
//! beside them.
//!
//! Every load section: the recorded call arguments, the caller's chat lines
//! (the refusal texts the trampoline spoke inside the call, and the return's
//! say the wake's drive delivered — `1`, `0`, `-2` and `-1` as the script's
//! own text, the row's subject), and — the two copy sections — every field
//! of the item the pin's copy lands on the destination, the posted start the
//! region's remote-load worker takes, and the start parameter the engine
//! holds for the copy. The two pin-gate sections carry **no denial shout**:
//! a strict count of the recording's lines is the proof that a port which
//! shouted them (the `ll` form's behaviour) fails here.
//!
//! # The rules the recording cannot carry
//!
//! The pin's store failure — its own test's `DispatchProxy` answering the
//! store null (`HalcyonChecksTests.cs` 617-636) — has no Ferroan
//! counterpart: the frame thread does no I/O (D6), the asset goes over the
//! bounded notecard channel, and the hand-off stands in for the store. The
//! `store-failed` section replays through the hand-off's closed refusal (the
//! region holding no asset worker), which answers the pin's storage-failure
//! outcome — the shout, no item, the five seconds; the filled queue's
//! refusal is the named witness below, and `docs/found/Q561.md` records the
//! admitted-then-worker-fails window the split leaves. Beside the replay:
//! the notecard hand-off's two refusals and their limit readouts, the
//! task-inventory cap at admission, the gone part's void with no sleep (the
//! pin's pre-try return, 5704), the two internal mismatches, the units cap's
//! own boundary — 65,536 units admitted, 65,537 refused — which no pin
//! script can reach (the engine charges a string 4 + 2×Length bytes
//! against 131,072, so a list past 65,534 characters of members refuses to
//! build; `docs/found/Q561.md` records the wall), the load
//! forms' parity code for code, and the two Ferroan-only load codes
//! (10, 11) heard as real caller scripts through the region-start path, so
//! the trampoline's arms ride the production path and not only the frame's
//! answer code.
//!
//! What the replay does NOT compare, and why: the stopped section's
//! recorded `start` — the pin rez's a running-off copy loaded-held with its
//! instance kept, and Ferroan holds no loaded script, so no start is posted
//! for it and nothing reads the parameter (`docs/found/Q452.md`'s stopped
//! bullet, Q561's file records the same for this row).

use super::*;
use crate::InventoryItem;
use ferroan_scripting::{DEBUG_CHANNEL, RegionNote, RunState, SceneArgs, SessionId, SessionState};
use std::time::{Duration, Instant};

/// The pin the recording is of (REFERENCES.md, `OpenSim-Tranquillity`).
const IW_NOTECARD_PIN: &str = "7dbaf74dd6d4c520d31875b7e37a31fade29323a";

/// The frozen clock's first reading, as the timer and wallclock replays keep
/// theirs: milliseconds, the unit the sleep heap and the wake read in.
const IW_ROW_T0: u64 = 5_000;

/// The longest the replay waits for a direct frame answer.
const IW_WAIT: Duration = Duration::from_secs(30);

/// The notecard sections' part and item, on this row's own id block. The
/// oracle rezzes each section with the item id its own harness draws, which
/// the recording does not carry; the part's UUID is what the region start's
/// owner resolves to, and the item carries the recorded asset key.
const IW_NOTECARD_PART: u128 = 0x5610_0021;
const IW_NOTECARD_ITEM: u128 = 0x5610_0022;

/// The gone calling part of the pre-try mirror's witness: no live part
/// carries it.
const IW_GONE_PART: u128 = 0x5610_0041;

/// The asset keys the oracle rezzed the notecard sections with, one per
/// section and not one per set for the loader's bytecode cache (the file
/// keys on the asset id), all carrying this set's block.
const IW_ASSET_PREFIX: &str = "00000000-0000-0000-0000-00000561";

/// The scene's fixed uuids, as texts and as the recording names them: the
/// source and owner are the tool's own `Source` and `Owner` constants, the
/// destination, the other owner and the gone target are this set's
/// (`IwNotecardRemoteScript.cs`).
const IW_SRC_TEXT: &str = "00000000-0000-0000-0000-000000001111";
const IW_OWNER_TEXT: &str = "00000000-0000-0000-0000-000000002222";
const IW_DEST_TEXT: &str = "00000000-0000-0000-0000-000005610101";
const IW_OTHER_TEXT: &str = "00000000-0000-0000-0000-000005610102";
const IW_MISSING_TEXT: &str = "00000000-0000-0000-0000-000005610103";

/// The source item's creator as the recording carries it: the pin's
/// `TaskInventoryItem` leaves `CreatorID` at the zero key (`AddScript` never
/// sets it), and Ferroan holds the creator as the stored text.
const IW_CREATOR_TEXT: &str = "00000000-0000-0000-0000-000000000000";

/// The guard scale of the caller template, exact on every axis (Q432c's
/// distinctive scale): the copy, running on the destination part, takes the
/// "copied" branch, and the caller on the source part takes the call.
const IW_GUARD_SCALE: [f32; 3] = [2.0, 0.5, 1.25];

/// `AssetType.LSLText`: the asset type the pin's source scan matches and the
/// replay's script items carry.
const IW_ASSET_TYPE_LSL: i32 = 10;

/// A non-script asset type for the noscript section's notecard item. The
/// scan matches 10 and nothing else, so any other type answers the same —
/// the pin's own `AssetType.Notecard` rides in a NuGet package whose exact
/// value no reference here carries.
const IW_ASSET_TYPE_OTHER: i32 = 4;

/// The replay's fixed item and asset ids, where the pin's rig used random
/// ones (its bytecode cache keys on the asset id): nothing here compares
/// them to the recording, and the copy's fresh id is proved by shape.
const IW_LOADER_ITEM: u128 = 0x5610_0011;
const IW_LOADER_ASSET: u128 = 0x5610_0012;
const IW_CALLER_ITEM: u128 = 0x5610_0013;
const IW_NOTECARD_LOADER_ITEM: u128 = 0x5610_0014;

/// The Linden document's header, the pin's own literal (`LSLSystemAPI.cs`
/// 5720-5721): written out here and not read from `crate::notecard::HEADER`
/// or the handler's constant, so the replay compares the pin's bytes and not
/// Ferroan's copies of them. The os document's header is the same 74 bytes;
/// the two documents' closings differ (this row's carries the trailing
/// newline, `}\n`).
const IW_NOTECARD_HEADER: &[u8] =
    b"Linden text version 2\n{\nLLEmbeddedItems version 1\n{\ncount 0\n}\nText length ";

/// The item's and the asset's description alike (5724, 5743): the Halcyon
/// port's capitalized `Script Generated Notecard` — not the os path's
/// lowercase-g one (`OSSL_Api.cs` 2242) — as bytes.
const IW_DESCRIPTION: &[u8] = b"Script Generated Notecard";

/// One recorded `card` line's twenty-two words, in the order the oracle
/// writes them — the same shape `make-notecard.txt` carries: the index, the
/// name and description as bytes, the type and inventory type, the five
/// permission masks and the flags, the nine verdicts the pin's assertions
/// establish and the replay recomputes, and the asset data's length and
/// SHA-256.
struct IwCard {
    index: usize,
    name: Vec<u8>,
    description: Vec<u8>,
    kind: i64,
    inv_type: i64,
    base: u32,
    current: u32,
    next: u32,
    everyone: u32,
    group: u32,
    flags: u32,
    verdicts: Vec<String>,
    data_len: usize,
    data_sha: String,
}

/// One section's recorded call arguments: the two texts as bytes and the
/// three ints (pin, running, start) — the `iw` form carries all three on
/// every section.
struct IwArgs {
    target: Vec<u8>,
    name: Vec<u8>,
    ints: Vec<i32>,
}

/// The copy's fields as the two copy sections record them, the tool requiring
/// every mapping against the parts and the source item before it writes them
/// (`Scene.Inventory.cs` 2753-2856 at Pin10). The `status` line is the
/// engine's own text: the replay checks its `GeneralEnable` bit against the
/// recorded running flag and compares nothing else (no Ferroan counterpart —
/// `docs/found/Q452.md`). The `start` line is compared only through the job
/// and the probe: the stopped section's copy posts no start, and the pin's
/// loaded-held instance keeps the parameter pin-side.
struct IwCopy {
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

/// One recorded section. Every field but the name, the engine, the sleep,
/// the state and the lines is `Option` or empty because the two families
/// carry different lines: the notecard sections the asset key, the card
/// count, the requested name, the item-ids verdict and the cards; the load
/// sections the arguments and the copy block.
struct IwSection {
    name: String,
    engine: String,
    sleep: String,
    state: String,
    lines: Vec<(i32, Vec<u8>)>,
    asset: Option<String>,
    notecards: Option<usize>,
    notecard_name: Option<Vec<u8>>,
    item_ids_ok: Option<String>,
    cards: Vec<IwCard>,
    args: Option<IwArgs>,
    copy_lines: Vec<String>,
    copy: Option<IwCopy>,
}

/// The recording and its input file, every tie checked in the parse: the
/// digest over the recording, the pin, the head's twenty `script` hashes
/// against the marker sources of `iw-notecard-remote-script.lsl`, and the
/// twenty sections in the oracle's order — the eight notecard sections
/// and the twelve load sections.
struct IwRecording {
    sections: Vec<IwSection>,
    sources: Vec<(String, String)>,
}

impl IwRecording {
    fn section(&self, name: &str) -> &IwSection {
        self.sections
            .iter()
            .find(|section| section.name == name)
            .unwrap_or_else(|| panic!("the recording holds no {name} section"))
    }

    fn source(&self, name: &str) -> &str {
        self.sources
            .iter()
            .find(|(source, _)| source == name)
            .unwrap_or_else(|| panic!("iw-notecard-remote-script.lsl holds no {name} source"))
            .1
            .as_str()
    }

    /// The mirror's own arguments against the recording's: a section whose
    /// recorded call drifted from the mirror fails here, by name, before the
    /// replay drives anything.
    fn assert_args(&self, name: &str, target: &str, item: &str, ints: &[i32]) {
        let section = self.section(name);
        let args = section
            .args
            .as_ref()
            .unwrap_or_else(|| panic!("the {name} section records no args"));
        assert_eq!(
            args.target,
            target.as_bytes(),
            "the {name} section's recorded target is not the mirror's"
        );
        assert_eq!(
            args.name,
            item.as_bytes(),
            "the {name} section's recorded item name is not the mirror's"
        );
        assert_eq!(
            args.ints, ints,
            "the {name} section's recorded ints are not the mirror's"
        );
    }
}

/// One word of a line, or a failure naming the line's field.
fn iw_word<'a>(words: &mut impl Iterator<Item = &'a str>, what: &str) -> &'a str {
    words
        .next()
        .unwrap_or_else(|| panic!("the {what} is missing its word"))
}

/// A number word, or a failure naming it.
fn iw_number<T: std::str::FromStr>(word: &str, what: &str) -> T
where
    T::Err: std::fmt::Display,
{
    word.parse()
        .unwrap_or_else(|error| panic!("a {what} is not a number: {word}: {error}"))
}

/// A dashed uuid word, or a failure naming it.
fn iw_uuid_word(word: &str, what: &str) -> Uuid {
    Uuid::parse_str(word).unwrap_or_else(|error| panic!("a {what} is not a uuid: {word}: {error}"))
}

/// A uuid from its text, or a failure naming it.
fn iw_uuid(text: &str) -> Uuid {
    Uuid::parse_str(text).unwrap_or_else(|error| panic!("{text} is not a uuid: {error}"))
}

/// One copy line's collected field: the key and the rest of the line.
fn iw_copy_fields(line: &str) -> (&str, String) {
    let mut words = line.split(' ');
    let key = iw_word(&mut words, "copy line");
    let rest = words.collect::<Vec<_>>().join(" ");
    (key, rest)
}

/// The copy block's lines into the section's copy, every field required: the
/// recording writes them together, and the tool required every mapping before
/// it wrote any.
fn iw_build_copy(lines: &[String]) -> IwCopy {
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
        let (key, rest) = iw_copy_fields(line);
        let mut words = rest.split(' ').filter(|word| !word.is_empty());
        match key {
            "name" => name = Some(iw_word_hex(&mut words, "copy name line")),
            "running" => {
                running = Some(match iw_word(&mut words, "copy running line") {
                    "yes" => true,
                    "no" => false,
                    other => panic!("a copy running line is {other}, not yes or no"),
                })
            }
            "owner" => {
                owner = Some(iw_uuid_word(
                    iw_word(&mut words, "copy owner line"),
                    "copy owner",
                ))
            }
            "group" => {
                group = Some(iw_uuid_word(
                    iw_word(&mut words, "copy group line"),
                    "copy group",
                ))
            }
            "parent-id" => {
                parent_id = Some(iw_uuid_word(
                    iw_word(&mut words, "copy parent-id line"),
                    "copy parent-id",
                ))
            }
            "parent-part-id" => {
                parent_part_id = Some(iw_uuid_word(
                    iw_word(&mut words, "copy parent-part-id line"),
                    "copy parent-part-id",
                ))
            }
            "creator" => {
                creator = Some(iw_uuid_word(
                    iw_word(&mut words, "copy creator line"),
                    "copy creator",
                ))
            }
            // The pin's loader item carries the constructor's empty
            // CreatorData and an empty Description, and the tool writes an
            // empty text as the bare key — the missing word is the empty
            // bytes, as in the creation and format-strings recordings.
            "creator-data" => {
                creator_data = Some(match words.next() {
                    Some(word) => iw_hex(word),
                    None => Vec::new(),
                })
            }
            "description" => {
                description = Some(match words.next() {
                    Some(word) => iw_hex(word),
                    None => Vec::new(),
                })
            }
            "type" => {
                type_ = Some(iw_number(
                    iw_word(&mut words, "copy type line"),
                    "copy type",
                ))
            }
            "inv-type" => {
                inv_type = Some(iw_number(
                    iw_word(&mut words, "copy inv-type line"),
                    "copy inv-type",
                ))
            }
            "flags" => {
                flags = Some(iw_number(
                    iw_word(&mut words, "copy flags line"),
                    "copy flags",
                ))
            }
            "perms" => {
                let mut five = [0u32; 5];
                for slot in five.iter_mut() {
                    *slot = iw_number(iw_word(&mut words, "copy perms line"), "copy perms word");
                }
                perms = Some(five);
            }
            "perms-mask" => {
                perms_mask = Some(iw_number(
                    iw_word(&mut words, "copy perms-mask line"),
                    "copy perms-mask",
                ))
            }
            "perms-granter" => {
                perms_granter = Some(iw_uuid_word(
                    iw_word(&mut words, "copy perms-granter line"),
                    "copy perms granter",
                ))
            }
            "experience" => {
                experience = Some(iw_uuid_word(
                    iw_word(&mut words, "copy experience line"),
                    "copy experience",
                ))
            }
            "last-owner" => {
                last_owner = Some(iw_uuid_word(
                    iw_word(&mut words, "copy last-owner line"),
                    "copy last owner",
                ))
            }
            "item-shape" => {
                item_shape = Some(match iw_word(&mut words, "copy item-shape line") {
                    "yes" => true,
                    other => panic!("a copy item-shape line is {other}, not yes"),
                })
            }
            "asset" => {
                assert_eq!(
                    iw_word(&mut words, "copy asset line"),
                    "same",
                    "a copy asset line is not the asset-same line"
                );
                asset_same = Some(match iw_word(&mut words, "copy asset line") {
                    "yes" => true,
                    other => panic!("a copy asset-same line is {other}, not yes"),
                });
            }
            "status" => status = Some(rest.to_owned()),
            other => panic!("unknown copy field {other} in iw-notecard-remote-script.txt"),
        }
        if key != "status" {
            assert!(
                words.next().is_none(),
                "a copy line has extra words: {line}"
            );
        }
    }
    IwCopy {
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

/// A hex word as bytes, or a failure naming the line.
fn iw_word_hex<'a>(words: &mut impl Iterator<Item = &'a str>, what: &str) -> Vec<u8> {
    iw_hex(iw_word(words, what))
}
/// The hex in the recording as bytes, a half byte failing the tie.
fn iw_hex(text: &str) -> Vec<u8> {
    assert!(
        text.len().is_multiple_of(2),
        "the hex in the recording has a half byte"
    );
    (0..text.len() / 2)
        .map(|i| u8::from_str_radix(&text[2 * i..2 * i + 2], 16).expect("the hex is hex"))
        .collect()
}

/// The recording's digests: SHA-256 over bytes, as the tool's `Hex(SHA256.
/// HashData(...))` writes them.
fn iw_sha256(bytes: &[u8]) -> String {
    use sha2::{Digest, Sha256};
    Sha256::digest(bytes)
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect()
}

/// Unix seconds, the unit the pin's `TaskInventoryItem.CreationDate`
/// initializer stamps (`(uint)((DateTimeOffset)DateTime.UtcNow).
/// ToUnixTimeSeconds()`, 5741) and Ferroan's handler stamps the same way —
/// off the system clock and not the frozen one, as the pin's reads.
fn iw_unix_secs() -> u32 {
    let since = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_else(|error| panic!("the host clock is before the epoch: {error}"));
    u32::try_from(since.as_secs())
        .unwrap_or_else(|error| panic!("the host clock's seconds do not fit a u32: {error}"))
}

/// The section the lines after a `section` line belong to.
fn iw_current_section(sections: &mut [IwSection]) -> &mut IwSection {
    sections
        .last_mut()
        .expect("an iw-notecard-remote-script.txt line before any section")
}

/// The recording and its input file, every tie checked: the digest over the
/// recording, the pin, the head's twenty `script` hashes against the
/// marker sources, and the twenty sections in the oracle's order.
fn iw_notecard_recording() -> IwRecording {
    let text = include_str!("../../../../../fixtures/script-oracle/iw-notecard-remote-script.txt");
    let digest =
        include_str!("../../../../../fixtures/script-oracle/iw-notecard-remote-script.sha256");
    assert_eq!(
        iw_sha256(text.as_bytes()),
        digest.trim(),
        "the digest does not cover the recording"
    );
    let sources = iw_lsl_sources();

    let mut sections: Vec<IwSection> = Vec::new();
    let mut hashes: Vec<(String, String)> = Vec::new();
    for line in text.lines() {
        let mut words = line.split(' ');
        match words.next() {
            Some("pin") => {
                assert_eq!(
                    words.next(),
                    Some(IW_NOTECARD_PIN),
                    "iw-notecard-remote-script.txt is not the recording at the pin"
                );
                assert!(words.next().is_none(), "a pin line has extra words");
            }
            Some("script") => {
                assert!(
                    sections.is_empty(),
                    "a script line follows the sections: {line}"
                );
                let name = iw_word(&mut words, "script line").to_owned();
                let hash = iw_word(&mut words, "script line").to_owned();
                assert!(words.next().is_none(), "a script line has extra words");
                hashes.push((name, hash));
            }
            Some("section") => {
                let name = iw_word(&mut words, "section line").to_owned();
                assert!(words.next().is_none(), "a section line has extra words");
                sections.push(IwSection {
                    name,
                    engine: String::new(),
                    sleep: String::new(),
                    state: String::new(),
                    lines: Vec::new(),
                    asset: None,
                    notecards: None,
                    notecard_name: None,
                    item_ids_ok: None,
                    cards: Vec::new(),
                    args: None,
                    copy_lines: Vec::new(),
                    copy: None,
                });
            }
            Some("engine") => {
                let engine = iw_word(&mut words, "engine line").to_owned();
                assert!(words.next().is_none(), "an engine line has extra words");
                iw_current_section(&mut sections).engine = engine;
            }
            Some("asset") => {
                let asset = iw_word(&mut words, "asset line").to_owned();
                assert!(words.next().is_none(), "an asset line has extra words");
                iw_current_section(&mut sections).asset = Some(asset);
            }
            Some("said") => {
                let channel = iw_number(iw_word(&mut words, "said line"), "said channel");
                let bytes = iw_hex(iw_word(&mut words, "said line"));
                assert!(words.next().is_none(), "a said line has extra words");
                iw_current_section(&mut sections)
                    .lines
                    .push((channel, bytes));
            }
            Some("error") => {
                let bytes = iw_hex(iw_word(&mut words, "error line"));
                assert!(words.next().is_none(), "an error line has extra words");
                iw_current_section(&mut sections)
                    .lines
                    .push((DEBUG_CHANNEL, bytes));
            }
            Some("sleep") => {
                let sleep = iw_word(&mut words, "sleep line").to_owned();
                assert!(words.next().is_none(), "a sleep line has extra words");
                iw_current_section(&mut sections).sleep = sleep;
            }
            Some("state") => {
                let state = iw_word(&mut words, "state line").to_owned();
                assert!(words.next().is_none(), "a state line has extra words");
                iw_current_section(&mut sections).state = state;
            }
            Some("notecards") => {
                let count = iw_number(iw_word(&mut words, "notecards line"), "notecard count");
                assert!(words.next().is_none(), "a notecards line has extra words");
                iw_current_section(&mut sections).notecards = Some(count);
            }
            Some("notecard-name") => {
                let name = iw_hex(iw_word(&mut words, "notecard-name line"));
                assert!(
                    words.next().is_none(),
                    "a notecard-name line has extra words"
                );
                iw_current_section(&mut sections).notecard_name = Some(name);
            }
            Some("item-ids-ok") => {
                let ok = iw_word(&mut words, "item-ids-ok line").to_owned();
                assert!(
                    words.next().is_none(),
                    "an item-ids-ok line has extra words"
                );
                iw_current_section(&mut sections).item_ids_ok = Some(ok);
            }
            Some("card") => {
                let rest = words.collect::<Vec<_>>().join(" ");
                iw_current_section(&mut sections)
                    .cards
                    .push(iw_parse_card(line, &rest));
            }
            Some("args") => {
                let section = iw_current_section(&mut sections);
                let mut args = IwArgs {
                    target: iw_hex(iw_word(&mut words, "args line")),
                    name: iw_hex(iw_word(&mut words, "args line")),
                    ints: Vec::new(),
                };
                for word in words.by_ref() {
                    args.ints.push(iw_number(word, "args int"));
                }
                assert_eq!(
                    args.ints.len(),
                    3,
                    "an args line carries {} ints, not the iw form's three",
                    args.ints.len()
                );
                section.args = Some(args);
            }
            Some("copy") => {
                let rest = words.collect::<Vec<_>>().join(" ");
                iw_current_section(&mut sections).copy_lines.push(rest);
            }
            Some("copy-status") => {
                // The engine-side status of the copy, carried into the copy
                // block as its `status` field: the recording writes the line
                // beside the block it describes, and the build reads every
                // field together.
                let rest = words.collect::<Vec<_>>().join(" ");
                iw_current_section(&mut sections)
                    .copy_lines
                    .push(format!("status {rest}"));
            }
            Some("start") => {
                let section = iw_current_section(&mut sections);
                let start = iw_number(iw_word(&mut words, "start line"), "start");
                assert!(words.next().is_none(), "a start line has extra words");
                let mut copy = iw_build_copy(&section.copy_lines);
                copy.start = start;
                section.copy = Some(copy);
            }
            _ => panic!("unknown line in iw-notecard-remote-script.txt: {line}"),
        }
    }

    let names: Vec<&str> = sections.iter().map(|s| s.name.as_str()).collect();
    assert_eq!(
        names,
        [
            // The eight notecard sections, the oracle's order.
            "list",
            "mixed",
            "name-used",
            "empty-name",
            "near-cap",
            "two-byte",
            "empty-list",
            "store-failed",
            // The twelve load sections, the pin's order of refusals with the
            // passing path first and the stopped copy last.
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
        ],
        "the recording's sections are not the row's twenty"
    );

    // The head's hashes against the marker sources: the eight notecard
    // sections' sources and the twelve callers, in run order.
    assert_eq!(
        hashes.len(),
        names.len(),
        "the recording's head hashes {} sources, the input holds {}",
        hashes.len(),
        names.len()
    );
    for (index, (name, hash)) in hashes.iter().enumerate() {
        assert_eq!(
            name,
            names[index],
            "the head's script {} is not {}",
            index + 1,
            names[index]
        );
        let source = sources
            .iter()
            .find(|(source, _)| source == name)
            .unwrap_or_else(|| panic!("iw-notecard-remote-script.lsl holds no {name} source"));
        assert_eq!(
            iw_sha256(source.1.as_bytes()),
            hash.as_str(),
            "the head's {name} hash is not the source's"
        );
    }

    for section in &sections {
        assert!(
            !section.engine.is_empty(),
            "the {} section records no engine",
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
        assert!(
            !section.lines.is_empty(),
            "the {} section records no chat lines",
            section.name
        );
    }

    IwRecording { sections, sources }
}

/// `iw-notecard-remote-script.lsl`: the twenty sources, each behind its
/// `// == <name> ==` marker line, in the head's order.
fn iw_lsl_sources() -> Vec<(String, String)> {
    let text = include_str!("../../../../../fixtures/script-oracle/iw-notecard-remote-script.lsl");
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
    assert_eq!(
        out.len(),
        20,
        "the input holds {} marker sources, not the twenty the head hashes",
        out.len()
    );
    out
}

/// One `card` line's twenty-two words, each in the shape the oracle writes
/// it in — the same reading `make_notecard_replay.rs` carries.
fn iw_parse_card(line: &str, rest: &str) -> IwCard {
    let words: Vec<&str> = rest.split(' ').collect();
    assert_eq!(
        words.len(),
        22,
        "a card line carries {} words, not twenty-two: {line}",
        words.len()
    );
    let number = |word: &str, what: &str| -> u32 {
        word.parse()
            .unwrap_or_else(|error| panic!("the card's {what} [{word}] is not a number: {error}"))
    };
    IwCard {
        index: words[0]
            .parse()
            .unwrap_or_else(|error| panic!("the card index is not a number: {error}")),
        name: iw_hex(words[1]),
        description: iw_hex(words[2]),
        kind: words[3]
            .parse()
            .unwrap_or_else(|error| panic!("the card type is not a number: {error}")),
        inv_type: words[4]
            .parse()
            .unwrap_or_else(|error| panic!("the card's inventory type is not a number: {error}")),
        base: number(words[5], "base mask"),
        current: number(words[6], "current mask"),
        next: number(words[7], "next mask"),
        everyone: number(words[8], "everyone mask"),
        group: number(words[9], "group mask"),
        flags: number(words[10], "flags"),
        verdicts: words[11..20]
            .iter()
            .map(|word| (*word).to_owned())
            .collect(),
        data_len: words[20]
            .parse()
            .unwrap_or_else(|error| panic!("the card's data length is not a number: {error}")),
        data_sha: words[21].to_owned(),
    }
}

// ── The frozen-clock run ─────────────────────────────────────────────────────

/// One session's drive, as the timer and wallclock replays keep it: the
/// thread's frozen clock, the sink's notes, and what the session has said so
/// far. The pin's harness moved its frozen clock by hand between the parks;
/// `step_to` moves this one the same and pumps the scheduler at the reading.
struct IwRun {
    thread: Arc<ScriptThread>,
    notes: mpsc::Receiver<RegionNote>,
    item: Uuid,
    says: Vec<(i32, Vec<u8>)>,
}

impl IwRun {
    /// The thread and the sink's ends, the clock frozen at [`IW_ROW_T0`].
    fn open(
        frame: &TerrainFrame,
    ) -> (
        Arc<ScriptThread>,
        mpsc::Receiver<RegionNote>,
        mpsc::Sender<RegionNote>,
    ) {
        let thread = frame
            .script_thread_handle()
            .expect("the frame is running")
            .blocking_wait()
            .expect("the frame answers")
            .expect("the frame started a script thread");
        let (tx, rx) = mpsc::channel();
        thread
            .set_region_clock(Some(IW_ROW_T0))
            .expect("the clock freezes");
        (thread, rx, tx)
    }

    /// The start of one session: the sink's other end goes in, and the
    /// outcome comes back as the frame answers it.
    fn start(
        &self,
        frame: &TerrainFrame,
        item: RegionScriptItem,
        source: &str,
        tx: mpsc::Sender<RegionNote>,
    ) -> RegionScriptOutcome {
        let sink: RegionSink = Box::new(move |note| {
            let _ = tx.send(note);
        });
        frame
            .start_region_script(item, source.as_bytes(), true, sink, shipped_layout())
            .expect("the frame is running")
            .blocking_wait()
            .expect("the frame answered")
    }

    /// The frozen clock to `now`, and the pump at it: the scheduler's passes
    /// run the sleepers whose time has come and the drives they owe, inside
    /// the command, so the notes the drives hand over are in the channel when
    /// it returns.
    fn step_to(&mut self, now: u64) {
        let report = self
            .thread
            .set_region_clock(Some(now))
            .expect("the pump runs");
        assert!(!report.capped, "the drain hit a cap");
    }

    /// The session's state, as the thread reads it: the run state, the
    /// sleep-heap wake and the posted queue — the pin's `RunStateOf` and
    /// `RemoteLoadSleepRead` readings' counterparts.
    fn state(&self) -> SessionState {
        self.thread
            .session_state(self.item)
            .expect("the state reads")
            .expect("the session is held")
    }

    /// The notes the sink was handed so far, collected in arrival order. A
    /// fault or a kill fails the test: no recorded section ends in either.
    fn drain(&mut self) {
        while let Ok(note) = self.notes.try_recv() {
            match note {
                RegionNote::Says(says) => {
                    for say in says {
                        self.says.push((say.channel, say.message));
                    }
                }
                RegionNote::Ran(_) => {}
                RegionNote::Fault(fault) => panic!("the session faulted: {fault}"),
                RegionNote::Killed { message } => panic!("the session was killed: {message}"),
            }
        }
    }

    /// Nothing more reaches the sink: every say was handed over once, and the
    /// session rests waiting with an empty queue and no wake — the pin's
    /// `PumpUntil(Waiting)` and queue reading's counterpart, with a short
    /// real-time tail for the scheduler loop's own passes.
    fn assert_quiet(&mut self) {
        let deadline = Instant::now() + Duration::from_millis(300);
        loop {
            self.drain();
            match self.notes.recv_timeout(Duration::from_millis(50)) {
                Ok(note) => panic!("a late note reached the sink: {note:?}"),
                Err(_) if Instant::now() > deadline => break,
                Err(_) => {}
            }
        }
        let state = self.state();
        assert_eq!(
            state.runstate,
            RunState::Waiting,
            "the session did not rest: it is {}",
            state.runstate.name()
        );
        assert_eq!(state.wake, None, "the resting session left a wake");
        assert!(
            state.queue.is_empty(),
            "the resting session left events queued: {:?}",
            state.queue
        );
    }
}

/// The says as channel-and-byte pairs, for the recording's compares.
fn iw_say_pairs(says: &[HostSay]) -> Vec<(i32, Vec<u8>)> {
    says.iter()
        .map(|say| (say.channel, say.message.clone()))
        .collect()
}

/// Every recorded chat line against the run's says, byte for byte: the
/// channel and the order are all the pin's, and the shout's "Script error: "
/// prefix rides the recorded text (ShoutError 657-662 at Pin10).
fn iw_assert_say_lines(what: &str, recorded: &[(i32, Vec<u8>)], got: &[(i32, Vec<u8>)]) {
    assert_eq!(
        got.len(),
        recorded.len(),
        "the {what} section said {} lines, the pin recorded {}",
        got.len(),
        recorded.len()
    );
    for (index, (want, say)) in recorded.iter().zip(got).enumerate() {
        assert_eq!(
            say.0, want.0,
            "the {what} section's line {index} is on channel {}, the pin recorded {}",
            say.0, want.0
        );
        assert_eq!(
            &say.1,
            &want.1,
            "the {what} section's line {index}: Ferroan says {:?}, the pin recorded {:?}",
            String::from_utf8_lossy(&say.1),
            String::from_utf8_lossy(&want.1)
        );
    }
}

/// The Linden document's parts: the header's decimal length and the body
/// between it and the closing brace **and newline** (`LSLSystemAPI.cs`
/// 5720-5725, 5725 — the `"}\n"` the os document's `"}"` does not carry).
/// The header's own number is asserted to count the body's bytes, so a
/// document whose length line and body disagree fails here before any
/// spelling compare.
fn iw_document_parts(data: &[u8]) -> (usize, &[u8]) {
    assert!(
        data.starts_with(IW_NOTECARD_HEADER),
        "the document has no Linden header"
    );
    let rest = &data[IW_NOTECARD_HEADER.len()..];
    let newline = rest
        .iter()
        .position(|byte| *byte == b'\n')
        .expect("the document has no length line");
    let len: usize = std::str::from_utf8(&rest[..newline])
        .expect("the length is text")
        .parse()
        .expect("the length is a number");
    assert!(
        rest.ends_with(b"}\n"),
        "the document has no closing brace and newline"
    );
    let body = &rest[newline + 1..rest.len() - 2];
    assert_eq!(
        len,
        body.len(),
        "the header counts {len} bytes, the body carries {}",
        body.len()
    );
    (len, body)
}

/// The pin's fresh-key shape for the copy's item id (`Scene.Inventory.cs`
/// 2805 at Pin10, `UUID.Random`): the dashed text, and the version and
/// variant nibbles a version-4 key carries.
fn iw_is_uuid_v4(id: Uuid) -> bool {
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

// ── The notecard family ──────────────────────────────────────────────────────

/// The replay's one notecard part, holding one stored running LSL item.
fn iw_notecard_part() -> ObjectPart {
    let mut part = crate::xml::blank_part();
    part.uuid = Uuid::from_u128(IW_NOTECARD_PART);
    let mut row = crate::xml::blank_item(1);
    row.item_id = Uuid::from_u128(IW_NOTECARD_ITEM);
    row.inv_type = INV_TYPE_LSL;
    row.running = true;
    part.items.push(row);
    part
}

/// A frame holding that part. The row's two calls carry no gate — the plan's
/// table names no `Allow_` line and the pin's bodies run no `OsslCheck` — so
/// the default frame opens for every section, with no `[OSSL]` keys at all.
fn iw_notecard_frame() -> TerrainFrame {
    TerrainFrame::with_objects(
        None,
        Arc::new(vec![ObjectGroup {
            from_item_id: Uuid::nil(),
            rez_parameter: None,
            parts: vec![iw_notecard_part()],
        }]),
        None,
    )
    .expect("the frame opens")
}

/// A frame whose part already sits at the task-inventory bound: the replay's
/// part plus enough items to reach [`crate::objects::MAX_TASK_ITEMS`], the
/// number a store load refuses past (`object.task-items`,
/// `docs/limits/object.task-items.md`).
/// The pin grows a part's task inventory without bound; Ferroan's bound is
/// checked at notecard admission, so the frame opens with the part full.
fn iw_notecard_full_frame() -> TerrainFrame {
    let mut part = iw_notecard_part();
    for _ in 1..crate::objects::MAX_TASK_ITEMS {
        part.items.push(crate::xml::blank_item(1));
    }
    assert_eq!(
        part.items.len() as u64,
        crate::objects::MAX_TASK_ITEMS,
        "the full frame's part does not sit at the bound"
    );
    TerrainFrame::with_objects(
        None,
        Arc::new(vec![ObjectGroup {
            from_item_id: Uuid::nil(),
            rez_parameter: None,
            parts: vec![part],
        }]),
        None,
    )
    .expect("the frame opens")
}

/// The stored part's notecard count, read the way the pin's own test reads
/// it (filtered by the type).
fn iw_card_count(frame: &TerrainFrame) -> usize {
    let local = frame
        .objects
        .local_id_of_uuid(Uuid::from_u128(IW_NOTECARD_PART))
        .unwrap_or_else(|| panic!("no live part carries the replay's part"));
    let part = frame
        .objects
        .script_part(local)
        .expect("the replay's part is live");
    part.items
        .iter()
        .filter(|item| item.inv_type == crate::notecard::INV_TYPE_NOTECARD)
        .count()
}

/// One notecard section's replay: the frozen-clock run of the recorded
/// source, the park read at the call's five seconds on every call, the
/// cards off the stored part and the documents off the jobs the frame queued
/// for its region worker, and the says against the recording — the
/// immediate ones and the deferred ones. The `store-failed` section's hand-
/// off is closed before the run (the region holding no asset worker), the
/// refusal standing in for the pin's failing store.
///
/// The jobs come back for the named sections' body compares: the digests the
/// generic compare holds are the pin's bytes over the whole document, and a
/// spelling failure reads as a digest mismatch without them.
fn replay_notecard_section(name: &str) -> Vec<crate::notecard::NotecardAsset> {
    let recording = iw_notecard_recording();
    let section = recording.section(name);
    assert_eq!(
        section.engine, "InWorldz.Phlox",
        "the {name} section was not recorded on the pinned Phlox engine"
    );
    assert_eq!(
        section.sleep, "5000",
        "the {name} section's park reads {} ms, not the pin's five seconds",
        section.sleep
    );
    assert_eq!(
        section.state, "Waiting",
        "the {name} section's final state is {}, not the pin's Waiting",
        section.state
    );
    let wants = section
        .notecards
        .expect("the section records no notecard count");
    assert_eq!(
        section.cards.len(),
        wants,
        "the {name} section holds {} card lines for {wants} cards",
        section.cards.len()
    );
    // The calls the source makes: one per card where cards land, and the
    // single refusal call where none does — the pin's park predicate read the
    // card count as the parks' proof on the same shape.
    let calls = wants.max(1);
    let closed = name == "store-failed";
    if closed {
        assert_eq!(wants, 0, "the store-failed section lands no card");
        assert_eq!(
            section.lines.len(),
            2,
            "the store-failed section carries {} chat lines, not the shout and the done",
            section.lines.len()
        );
    } else if wants == 0 {
        assert!(
            section.notecard_name.is_none() && section.item_ids_ok.is_none(),
            "the refused {name} section carries an allowed section's inventory lines"
        );
    } else {
        assert!(
            section.notecard_name.is_some() && section.item_ids_ok.is_some(),
            "the {name} section omits an inventory line it owes"
        );
    }
    let source = recording.source(name);

    let frame = iw_notecard_frame();
    let (thread, notes, tx) = IwRun::open(&frame);
    let mut run = IwRun {
        thread,
        notes,
        item: Uuid::from_u128(IW_NOTECARD_ITEM),
        says: Vec::new(),
    };
    let held = frame
        .notecard_asset_inbox()
        .expect("the frame holds the notecard asset queue");
    let mut inbox = if closed {
        // The closed stand-in: no asset worker holds the receiver, the
        // region having no asset URI — the hand-off the store would have
        // been is refused closed, and the handler answers the pin's
        // storage-failure outcome behind its own log line.
        drop(held);
        None
    } else {
        Some(held)
    };

    let before = iw_unix_secs();
    let outcome = run.start(
        &frame,
        RegionScriptItem {
            item_id: Uuid::from_u128(IW_NOTECARD_ITEM),
            part_id: Uuid::from_u128(IW_NOTECARD_PART),
            asset_id: Uuid::parse_str(
                section
                    .asset
                    .as_deref()
                    .unwrap_or_else(|| panic!("the {name} section records no asset key")),
            )
            .expect("the recorded asset is a key"),
        },
        source,
        tx,
    );

    // The first drive's record: the call's five seconds park the handler
    // before its next statement — the pin's `finally` leaves them and the
    // engine suspends the handler in the pause (Q375's readings).
    let immediate = match &outcome {
        RegionScriptOutcome::Started {
            says,
            sleep,
            says_truncated,
            finished,
            ran_state_entry,
            ..
        } => {
            assert!(!says_truncated, "the {name} section's says were truncated");
            assert!(
                !finished,
                "the {name} section's caller finished its start, and the call's five seconds park it"
            );
            assert!(
                !ran_state_entry,
                "the {name} section's state_entry completed inside the call's pause: the pin suspends the handler in it"
            );
            assert_eq!(
                *sleep, 5.0,
                "the {name} section's call did not sleep the pin's five seconds: {sleep}"
            );
            iw_say_pairs(says)
        }
        other => panic!("the {name} section did not start: {other:?}"),
    };

    // The immediate says: everything the call spoke inside the drive — the
    // recording's lines minus the deferred done say the last line carries.
    let immediate_want = &section.lines[..section.lines.len() - 1];
    iw_assert_say_lines(&format!("{name} immediate"), immediate_want, &immediate);

    // The parks: each call's five seconds read at the frozen clock, the card
    // count telling them apart as the pin's own park predicate read it — the
    // body lands its card before its return parks the script.
    let mut park = IW_ROW_T0;
    for call in 1..=calls {
        let state = run.state();
        assert_eq!(
            state.runstate,
            RunState::Sleeping,
            "the {name} section's call {call} is {} at its park, not Sleeping",
            state.runstate.name()
        );
        assert_eq!(
            state.wake,
            Some(park + 5_000),
            "the {name} section's call {call} left wake {:?}, not the five seconds past {}",
            state.wake,
            park
        );
        assert_eq!(
            iw_card_count(&frame),
            wants.min(call),
            "the {name} section's call {call} left {} cards at its park",
            iw_card_count(&frame)
        );
        park += 5_000;
        run.step_to(park);
    }

    // The last step served the final park: the deferred statement ran — the
    // section's done say — and the session rests.
    let after = iw_unix_secs();
    run.drain();
    iw_assert_say_lines(name, &section.lines, &run.says);
    run.assert_quiet();

    // The jobs the frame queued for its region worker: one per admitted
    // hand-off, in call order.
    let mut jobs = Vec::new();
    if let Some(inbox) = inbox.as_mut() {
        while let Ok(job) = inbox.try_recv() {
            jobs.push(job);
        }
    }
    if !closed {
        assert_eq!(
            jobs.len(),
            wants,
            "the {name} section queued {} asset jobs for {wants} cards",
            jobs.len()
        );
    }

    if wants == 0 {
        // The refusal and the storage failure both leave the prim without a
        // card, the pin's own assertions reading exactly this
        // (`NotecardReadRulesTests.MakeNotecardWaitsOnEveryPath`,
        // `HalcyonChecksTests.IwMakeNotecardSaysWhenStorageFailsAndMakesNoItem`).
        assert_eq!(
            iw_card_count(&frame),
            0,
            "the {name} section left a card the pin refuses to make"
        );
        let local = frame
            .objects
            .local_id_of_uuid(Uuid::from_u128(IW_NOTECARD_PART))
            .expect("no live part carries the replay's part");
        let part = frame
            .objects
            .script_part(local)
            .expect("the replay's part is live");
        assert_eq!(
            part.items
                .iter()
                .filter(|item| item.inv_type == INV_TYPE_LSL)
                .count(),
            1,
            "the {name} section's run took the script's own item"
        );
        return jobs;
    }

    // The inventory the run left, against the recording's cards and the
    // jobs — the pin's own read: filtered by the notecard type and sorted by
    // name ordinal (`OsMakeNotecardTests.cs` `Notecards`).
    let local = frame
        .objects
        .local_id_of_uuid(Uuid::from_u128(IW_NOTECARD_PART))
        .unwrap_or_else(|| panic!("no live part carries the replay's part"));
    let part = frame
        .objects
        .script_part(local)
        .expect("the replay's part is live");
    let mut items: Vec<&crate::objects::InventoryItem> = part
        .items
        .iter()
        .filter(|item| item.inv_type == crate::notecard::INV_TYPE_NOTECARD)
        .collect();
    items.sort_by(|left, right| left.name.cmp(&right.name));
    assert_eq!(
        items.len(),
        wants,
        "the {name} section left {} notecards in the prim, the pin recorded {wants}",
        items.len()
    );
    assert_eq!(
        part.items
            .iter()
            .filter(|item| item.inv_type == INV_TYPE_LSL)
            .count(),
        1,
        "the {name} section's run took the script's own item"
    );
    // The item ids distinct and non-zero, the verdict the recording carries.
    assert_eq!(
        section.item_ids_ok.as_deref(),
        Some("true"),
        "the {name} section does not record the item-ids verdict"
    );
    let mut ids = HashSet::new();
    for item in &items {
        assert!(!item.item_id.is_nil(), "a card carries the nil item id");
        assert!(
            ids.insert(item.item_id),
            "two cards carry one item id in the {name} section"
        );
    }

    let requested = section
        .notecard_name
        .as_deref()
        .unwrap_or_else(|| panic!("the {name} section records no requested name"));
    for (index, (card, item)) in section.cards.iter().zip(items.iter()).enumerate() {
        let what = format!("{name} card {index}");
        assert_eq!(card.index, index, "{what} is out of order");
        assert_eq!(
            item.name.as_bytes(),
            card.name.as_slice(),
            "{what}'s item name is not the pin's"
        );
        assert_eq!(
            item.description.as_bytes(),
            card.description.as_slice(),
            "{what}'s description is not the pin's"
        );
        // The pin's capitalized description, 5724 and 5743, as the recording
        // carries it — not the os path's lowercase-g one.
        assert_eq!(
            card.description.as_slice(),
            IW_DESCRIPTION,
            "{what}'s recorded description is not the pin's capitalized one"
        );
        assert_eq!(
            card.kind,
            i64::from(crate::notecard::ASSET_TYPE_NOTECARD),
            "{what}'s type is not the notecard's"
        );
        assert_eq!(
            card.inv_type,
            i64::from(crate::notecard::INV_TYPE_NOTECARD),
            "{what}'s inventory type is not the notecard's"
        );
        // The pin's own mask assertions (5748-5751) as the figures the
        // recording carries: base, current **and** next at `PermissionMask.
        // All` — 581632, Export in none of them — and Ferroan's item carries
        // the same figures, not merely the same verdicts. The os item's
        // All|Export base and current (Q537) would read as different figures
        // here.
        assert_eq!(
            card.base,
            ferroan_types::PERM_ALL,
            "{what}'s recorded base mask is not All"
        );
        assert_eq!(
            card.current,
            ferroan_types::PERM_ALL,
            "{what}'s recorded current mask is not All"
        );
        assert_eq!(
            card.next,
            ferroan_types::PERM_ALL,
            "{what}'s recorded next mask is not All"
        );
        assert_eq!(card.everyone, 0, "{what} carries a non-zero everyone mask");
        assert_eq!(card.group, 0, "{what} carries a non-zero group mask");
        assert_eq!(card.flags, 0, "{what} carries non-zero flags");
        assert_eq!(item.base_permissions, card.base, "{what}'s base mask moved");
        assert_eq!(
            item.current_permissions, card.current,
            "{what}'s current mask moved"
        );
        assert_eq!(item.next_permissions, card.next, "{what}'s next mask moved");
        assert_eq!(item.everyone_permissions, 0, "{what}'s everyone mask moved");
        assert_eq!(item.group_permissions, 0, "{what}'s group mask moved");
        assert_eq!(item.flags, 0, "{what}'s flags moved");
        for verdict in &card.verdicts {
            assert_eq!(verdict, "true", "{what} carries a false verdict: {verdict}");
        }
        // The relations the pin's assertions establish, recomputed here: the
        // owner is the prim's, the creator the owner, the parent part the
        // prim, the creation date inside the run, the asset id non-zero.
        assert_eq!(
            item.owner_id, part.owner_id,
            "{what}'s owner is not the prim's"
        );
        assert_eq!(
            item.creator_id,
            part.owner_id.to_string(),
            "{what}'s creator is not the owner"
        );
        assert_eq!(
            item.parent_part_id, part.uuid,
            "{what}'s parent part is not the prim"
        );
        assert_eq!(item.parent_id, part.uuid, "{what}'s parent is not the prim");
        assert!(
            item.creation_date >= before && item.creation_date <= after,
            "{what} was created at {}, outside the run's {before}..{after}",
            item.creation_date
        );
        assert!(!item.asset_id.is_nil(), "{what} carries no asset id");
        // The asset the frame queued for this item: the job's id is the
        // item's, and the job carries the pin's asset facts and the whole
        // document's digest — the text read back.
        let job = jobs
            .iter()
            .find(|job| job.id == item.asset_id)
            .unwrap_or_else(|| panic!("{what}: no queued asset carries the item's id"));
        assert_eq!(
            job.type_code,
            crate::notecard::ASSET_TYPE_NOTECARD as i8,
            "{what}'s asset is not of the notecard type"
        );
        assert_eq!(
            job.name.as_bytes(),
            requested,
            "{what}'s asset is not named as the call asked"
        );
        assert_eq!(
            job.description.as_bytes(),
            card.description.as_slice(),
            "{what}'s asset description is not the pin's"
        );
        assert_eq!(
            job.creator_id,
            part.owner_id.to_string(),
            "{what}'s asset creator is not the prim owner"
        );
        assert_eq!(
            job.data.len(),
            card.data_len,
            "{what}'s asset data is {} bytes, the pin stored {}",
            job.data.len(),
            card.data_len
        );
        assert_eq!(
            iw_sha256(&job.data),
            card.data_sha,
            "{what}'s asset data is not the pin's bytes"
        );
        // The document's own structure: the header, the length line counting
        // the body's bytes, and the closing brace and newline.
        iw_document_parts(&job.data);
    }
    jobs
}

// ── The notecard sections ────────────────────────────────────────────────────

/// The list form: the join puts the newline *between* the items (5711-5717)
/// and none after the last, so `["first", "second line", ""]` stores
/// `first\nsecond line\n` — the empty third item's separator the join's own
/// shape — over "Text length 18", where the os list form's body ends every
/// item with a newline and its document carries no trailing one (Q537). The
/// recorded digest is the pin's bytes for the document whole.
#[test]
fn the_list_section_matches_the_phlox_recording() {
    let jobs = replay_notecard_section("list");
    assert_eq!(jobs.len(), 1);
    let (len, body) = iw_document_parts(&jobs[0].data);
    assert_eq!(len, 18);
    assert_eq!(body, b"first\nsecond line\n");
}

/// The parity list: a string, two integers, a float, a vector, a rotation and
/// a key. The integers spell in decimal (`iconst` boxes an `int`, so
/// `GetLSLStringItem`'s else branch writes `ToString()`), the float at six
/// fixed decimals, the tuples with their spaces and six decimals
/// (`Encoding.cs` 128-133's `Fixed`), the key as its text — and the body
/// carries **no trailing newline**, the join's between-items rule's own
/// reading. An implementation that spelled a float in Rust's shortest form,
/// or joined the tuple with a comma and no space, fails here and at the
/// digest.
#[test]
fn the_mixed_section_matches_the_phlox_recording() {
    let jobs = replay_notecard_section("mixed");
    assert_eq!(jobs.len(), 1);
    let (_, body) = iw_document_parts(&jobs[0].data);
    assert_eq!(
        body,
        b"a\n1\n-2\n2.500000\n<1.000000, 2.000000, 3.000000>\n\
          <0.000000, 0.000000, 0.000000, 1.000000>\n\
          00000000-0000-4000-8000-000000000001",
        "the list's items do not spell the way the pin's GetLSLStringItem spells them"
    );
}

/// The name already used, three times over: the prim keeps the first card's
/// name and the next two take the next free suffixes — `"made"`, `"made 1"`,
/// `"made 2"` (`SceneObjectPartInventory.cs` 1011-1024) — while every asset
/// keeps the name the call asked for. The three jobs are the three calls in
/// order, each tied to its own card's asset id, and each call read its own
/// five seconds' park (the generic replay's park loop).
#[test]
fn the_name_used_section_takes_the_next_free_names() {
    let jobs = replay_notecard_section("name-used");
    assert_eq!(jobs.len(), 3);
    let names: Vec<&str> = jobs.iter().map(|job| job.name.as_str()).collect();
    assert_eq!(
        names,
        ["made", "made", "made"],
        "an asset took a name the call did not ask for"
    );
    let bodies: Vec<&[u8]> = jobs
        .iter()
        .map(|job| iw_document_parts(&job.data).1)
        .collect();
    assert_eq!(
        bodies,
        [
            b"already here".as_slice(),
            b"one".as_slice(),
            b"two".as_slice()
        ],
        "the three calls' bodies are not their own, in call order"
    );
}

/// The empty name (`string.IsNullOrEmpty`, 5710): the silent refusal the
/// pin's own test reads at the park with no item
/// (`NotecardReadRulesTests.MakeNotecardWaitsOnEveryPath`) — the five
/// seconds, no card and no asset, the done say after the park.
#[test]
fn the_empty_name_section_refuses_without_a_word() {
    let jobs = replay_notecard_section("empty-name");
    assert!(
        jobs.is_empty(),
        "the empty name queued an asset the pin's refusal never stores"
    );
}

/// The largest body the pin's engine charges a script to hold: one
/// 60,000-character ASCII item, inside the cap, stored whole — the document
/// 60,082 bytes over "Text length 60000". The cap's own 65,536-unit edge is
/// unreachable from a pin script — the engine charges every string
/// 4 + 2×Length bytes against its 131,072 budget (`MemoryCalc.CalcSizeOf`'s
/// String case, `VM/MemoryInfo.cs` 26), so a list past 65,534 characters of
/// members refuses to build and the script dies before the call — and the
/// boundary lives here as the direct witnesses below, over the frame handler
/// with no engine and no charge (`docs/found/Q561.md` records the wall).
/// A port that cut or refused below this size records no card here at all,
/// and the digest carries the whole uncut body.
#[test]
fn the_near_cap_section_stores_the_largest_held_body() {
    let jobs = replay_notecard_section("near-cap");
    assert_eq!(jobs.len(), 1);
    assert_eq!(
        jobs[0].data.len(),
        60_082,
        "the document is not the pin's length"
    );
    let (len, body) = iw_document_parts(&jobs[0].data);
    assert_eq!(
        len, 60_000,
        "the body is not the near-cap length the pin stores"
    );
    assert!(
        body.iter().all(|byte| *byte == b'a'),
        "the near-cap body is not 60,000 whole 'a' bytes"
    );
}

/// The units-not-bytes edge: 32,769 two-byte characters are 32,769 UTF-16
/// units — inside the cap, which counts the pin's .NET string's units
/// (`StringBuilder.Length`, 5706) — and 65,538 bytes, past a byte cap. The
/// pin counts units and stores; the document is 65,620 bytes over "Text
/// length 65538". An implementation that capped bytes refuses here.
#[test]
fn the_two_byte_section_counts_units_not_bytes() {
    let jobs = replay_notecard_section("two-byte");
    assert_eq!(jobs.len(), 1);
    assert_eq!(
        jobs[0].data.len(),
        65_620,
        "the document is not the pin's length"
    );
    let (len, body) = iw_document_parts(&jobs[0].data);
    assert_eq!(
        len, 65_538,
        "the body is not the 65,538 bytes the pin stores"
    );
    let mut want = Vec::with_capacity(65_538);
    for _ in 0..32_769 {
        want.extend_from_slice(&[0xC3, 0xA9]);
    }
    assert_eq!(
        body,
        want.as_slice(),
        "the body is not 32,769 two-byte characters"
    );
}

/// The empty list: the loop runs zero times, the body is the empty text, and
/// the document is the 78 bytes whose length line reads 0 and whose closing
/// brace and newline the os document does not carry.
#[test]
fn the_empty_list_section_stores_the_seventy_eight_byte_document() {
    let jobs = replay_notecard_section("empty-list");
    assert_eq!(jobs.len(), 1);
    assert_eq!(
        jobs[0].data.len(),
        78,
        "the empty-list document is not the pin's 78 bytes"
    );
    let (len, body) = iw_document_parts(&jobs[0].data);
    assert_eq!(len, 0);
    assert!(body.is_empty());
}

/// The storage failure, end to end through the real path: the pin's failing
/// store (its own test's `DispatchProxy` answering the store null,
/// `HalcyonChecksTests.cs` 617-636) has no Ferroan counterpart — the frame
/// thread does no I/O (D6), the asset goes over the bounded notecard channel,
/// and the hand-off stands in for the store — so the replay closes the queue
/// (the region holding no asset worker) and the hand-off's refusal answers
/// the pin's storage-failure outcome: the shout on DEBUG_CHANNEL with its
/// `Script error: ` prefix, **no item**, the five seconds behind the shout,
/// and the done say after the park. The filled queue's refusal — the same
/// answer behind the bound's own readout — is the named witness below, and
/// `docs/found/Q561.md` records the admitted-then-worker-fails window the
/// split leaves.
#[test]
fn the_store_failed_section_answers_the_storage_failure() {
    let jobs = replay_notecard_section("store-failed");
    assert!(
        jobs.is_empty(),
        "the closed hand-off queued an asset it refused to admit"
    );
}

// ── The notecard calls at the frame's own channel ────────────────────────────

/// One `iwMakeNotecard` call on the frame's request channel — the bridge's
/// own shape — and the answer the frame's loop gave.
fn iw_notecard_call(
    frame: &TerrainFrame,
    owner: Uuid,
    texts: Vec<Vec<u8>>,
    lists: Vec<Vec<ListValue>>,
) -> SceneAnswer {
    let (tx, rx) = mpsc::channel();
    frame
        .request(Request::ScriptScene {
            call: SceneCall {
                func: SCENE_MAKE_NOTECARD_IW,
                owner: SceneOwner::Part(owner),
                session: SessionId::Item(Uuid::nil()),
                item: None,
                args: SceneArgs {
                    texts,
                    lists,
                    ..SceneArgs::default()
                },
            },
            reply: tx,
        })
        .expect("the frame is running");
    rx.recv_timeout(IW_WAIT).expect("the frame did not answer")
}

/// The admitted call's answer and its two lands: the five seconds the pin's
/// `finally` leaves — the pause the answer carries, the shim speaking no
/// shout and the engine suspending the handler in it — the job the hand-off
/// admitted, and the card with the pin's masks. The whole 83-byte document
/// is asserted here, the header over "Text length 5", the body and `}\n` —
/// the closing newline the os document does not carry is the row's own.
#[test]
fn an_admitted_iw_notecard_call_answers_the_pause_and_lands_the_pin_card() {
    let _limits = crate::parcels::limits_lock();
    let frame = iw_notecard_frame();
    let mut inbox = frame
        .notecard_asset_inbox()
        .expect("the frame holds the notecard asset queue");
    let answer = iw_notecard_call(
        &frame,
        Uuid::from_u128(IW_NOTECARD_PART),
        vec![b"made".to_vec()],
        vec![vec![ListValue::Text(b"hello".to_vec())]],
    );
    assert_eq!(
        answer,
        SceneAnswer::ValueDelayed {
            value: SceneValue::Void,
            sleep_ms: 5000,
            shout: None,
        },
        "the admitted call did not answer the pin's five seconds"
    );
    let job = inbox.try_recv().expect("no asset job was queued");
    assert_eq!(job.name, "made");
    assert_eq!(job.description.as_bytes(), IW_DESCRIPTION);
    assert_eq!(job.type_code, crate::notecard::ASSET_TYPE_NOTECARD as i8);
    let local = frame
        .objects
        .local_id_of_uuid(Uuid::from_u128(IW_NOTECARD_PART))
        .expect("no live part carries the replay's part");
    let part = frame.objects.script_part(local).expect("the part is live");
    assert_eq!(job.creator_id, part.owner_id.to_string());
    assert_eq!(
        job.data,
        b"Linden text version 2\n{\nLLEmbeddedItems version 1\n{\ncount 0\n}\nText length 5\nhello}\n",
        "the stored document is not the pin's bytes"
    );
    let item = part
        .items
        .iter()
        .find(|item| item.inv_type == crate::notecard::INV_TYPE_NOTECARD)
        .expect("no notecard landed on the part");
    assert_eq!(item.asset_id, job.id, "the landed item is not the job's");
    assert_eq!(item.name, "made");
    assert_eq!(item.description.as_bytes(), IW_DESCRIPTION);
    assert_eq!(
        item.base_permissions,
        ferroan_types::PERM_ALL,
        "the landed item's base mask is not All"
    );
    assert_eq!(
        item.current_permissions,
        ferroan_types::PERM_ALL,
        "the landed item's current mask is not All"
    );
    assert_eq!(
        item.next_permissions,
        ferroan_types::PERM_ALL,
        "the landed item's next mask is not All"
    );
    assert_eq!(item.everyone_permissions, 0);
    assert_eq!(item.group_permissions, 0);
    assert_eq!(item.flags, 0);
}

/// The pin's pre-try null-host return (5704, `m_host == null || World ==
/// null`): the gone part answers the bare void — **no sleep**, the one path
/// past which the pin's `finally` does not run — and leaves neither the job
/// nor the card. The mutation that ran the refusal chain against a gone part
/// reddens here: the five seconds' pause answers instead.
#[test]
fn the_gone_part_answers_the_void_with_no_sleep() {
    let _limits = crate::parcels::limits_lock();
    let frame = iw_notecard_frame();
    let mut inbox = frame
        .notecard_asset_inbox()
        .expect("the frame holds the notecard asset queue");
    let answer = iw_notecard_call(
        &frame,
        Uuid::from_u128(IW_GONE_PART),
        vec![b"made".to_vec()],
        vec![vec![ListValue::Text(b"hello".to_vec())]],
    );
    assert_eq!(
        answer,
        SceneAnswer::Value(SceneValue::Void),
        "the gone part did not answer the pre-try void"
    );
    assert!(
        inbox.try_recv().is_err(),
        "the gone part queued an asset job"
    );
    assert_eq!(iw_card_count(&frame), 0, "the gone part landed a card");
}

/// The empty name at the frame's own channel: the pin's first refusal inside
/// the try (5710) answers the five seconds with no shout, and leaves neither
/// the job nor the card.
#[test]
fn the_empty_name_answers_the_pause_at_the_frame() {
    let _limits = crate::parcels::limits_lock();
    let frame = iw_notecard_frame();
    let mut inbox = frame
        .notecard_asset_inbox()
        .expect("the frame holds the notecard asset queue");
    let answer = iw_notecard_call(
        &frame,
        Uuid::from_u128(IW_NOTECARD_PART),
        vec![Vec::new()],
        vec![vec![ListValue::Text(b"text".to_vec())]],
    );
    assert_eq!(
        answer,
        SceneAnswer::ValueDelayed {
            value: SceneValue::Void,
            sleep_ms: 5000,
            shout: None,
        },
        "the empty name did not answer the five seconds"
    );
    assert!(
        inbox.try_recv().is_err(),
        "the empty name queued an asset job"
    );
    assert_eq!(iw_card_count(&frame), 0, "the empty name landed a card");
}

/// The cap's boundary at the frame's own channel, both sides in one frame:
/// 65,536 units — the cap's `>` false — is admitted and stores the 65,618-
/// byte document, and 65,537 refuses without a word, without a second job
/// and without a second card, the refusal reporting `object.notecard-text-
/// units` and the at-cap admission not. The mutation that flipped `>` to
/// `>=` reddens on the first call; the one that cut instead of refusing
/// reddens on the digest the section replay carries; the one that dropped
/// the report reddens on the readout. No pin script reaches this boundary —
/// the pin's engine charges a string 4 + 2×Length bytes against its 131,072
/// budget, so a list past 65,534 characters of members refuses to build and
/// the script dies before the call (`docs/found/Q561.md` records the wall) —
/// and this frame-level witness, over the handler with no engine and no
/// charge, is where the boundary lives on the Ferroan side.
#[test]
fn the_units_cap_admits_at_the_cap_and_refuses_one_past() {
    let _limits = crate::parcels::limits_lock();
    let frame = iw_notecard_frame();
    let mut inbox = frame
        .notecard_asset_inbox()
        .expect("the frame holds the notecard asset queue");
    let before = crate::parcels::limit_hits("object.notecard-text-units", "refuse");
    let at = vec![b'a'; 65_536];
    let answer = iw_notecard_call(
        &frame,
        Uuid::from_u128(IW_NOTECARD_PART),
        vec![b"made".to_vec()],
        vec![vec![ListValue::Text(at)]],
    );
    assert_eq!(
        answer,
        SceneAnswer::ValueDelayed {
            value: SceneValue::Void,
            sleep_ms: 5000,
            shout: None,
        },
        "the at-cap call did not answer the five seconds"
    );
    assert_eq!(
        crate::parcels::limit_hits("object.notecard-text-units", "refuse"),
        before,
        "the at-cap call reported the bound it is not"
    );
    let job = inbox.try_recv().expect("the at-cap call queued no job");
    assert_eq!(
        job.data.len(),
        65_618,
        "the at-cap document is not the pin's"
    );
    let over = vec![b'a'; 65_537];
    let answer = iw_notecard_call(
        &frame,
        Uuid::from_u128(IW_NOTECARD_PART),
        vec![b"made".to_vec()],
        vec![vec![ListValue::Text(over)]],
    );
    assert_eq!(
        answer,
        SceneAnswer::ValueDelayed {
            value: SceneValue::Void,
            sleep_ms: 5000,
            shout: None,
        },
        "the over-cap call did not answer the five seconds"
    );
    assert!(
        crate::parcels::limit_hits("object.notecard-text-units", "refuse") > before,
        "the over-cap call did not report the bound"
    );
    assert!(
        inbox.try_recv().is_err(),
        "the over-cap call queued a job the pin's refusal never stores"
    );
    assert_eq!(
        iw_card_count(&frame),
        1,
        "the over-cap call landed a card the pin refuses"
    );
}

/// The two internal mismatches, where the generated dispatch admitted an
/// answer the marker's counts do not carry: no name text and no list. The
/// handler's own texts, as the row's file states them; a script cannot reach
/// either (the engine's table declares the arity), and the pin's boundary
/// types make both arguments always present.
#[test]
fn a_missing_iw_notecard_argument_is_the_internal_mismatch() {
    let _limits = crate::parcels::limits_lock();
    let frame = iw_notecard_frame();
    let answer = iw_notecard_call(
        &frame,
        Uuid::from_u128(IW_NOTECARD_PART),
        vec![],
        vec![vec![]],
    );
    assert_eq!(
        answer,
        SceneAnswer::Failed("iwMakeNotecard arrived without its name".into()),
        "the missing name was not refused"
    );
    let answer = iw_notecard_call(
        &frame,
        Uuid::from_u128(IW_NOTECARD_PART),
        vec![b"made".to_vec()],
        vec![],
    );
    assert_eq!(
        answer,
        SceneAnswer::Failed("iwMakeNotecard arrived without its list".into()),
        "the missing list was not refused"
    );
}

/// The bound this row's hand-off shares with the os path: the frame hands
/// each admitted notecard to the region's worker over a channel of
/// [`NOTECARD_ASSET_JOBS`], and a full queue refuses the hand-off — reports
/// the bound through ferroan-diag and drops the job. Where the os handler's
/// refused call still lands its item (the pin ignoring its store's answer,
/// Q537), this pin's store failure makes **no item** (5731-5735): the
/// refused hand-off answers the storage-failure outcome — the shout, no
/// item, the five seconds — which is the split `docs/found/Q561.md` records.
/// Sixteen calls fill the channel and the seventeenth answers it; the
/// mutation that landed the item on the refusal, or dropped the shout,
/// reddens here.
#[test]
fn a_full_notecard_queue_answers_the_storage_failure_and_lands_no_item() {
    let _limits = crate::parcels::limits_lock();
    let frame = iw_notecard_frame();
    let mut inbox = frame
        .notecard_asset_inbox()
        .expect("the frame holds the notecard asset queue");
    let before = crate::parcels::limit_hits("region.notecard-assets", "refuse");
    let admitted = SceneAnswer::ValueDelayed {
        value: SceneValue::Void,
        sleep_ms: 5000,
        shout: None,
    };
    for call in 0..NOTECARD_ASSET_JOBS {
        assert_eq!(
            iw_notecard_call(
                &frame,
                Uuid::from_u128(IW_NOTECARD_PART),
                vec![b"made".to_vec()],
                vec![vec![ListValue::Text(b"hello".to_vec())]],
            ),
            admitted,
            "admitted call {call} did not answer the pause"
        );
    }
    assert_eq!(
        iw_notecard_call(
            &frame,
            Uuid::from_u128(IW_NOTECARD_PART),
            vec![b"made".to_vec()],
            vec![vec![ListValue::Text(b"hello".to_vec())]],
        ),
        SceneAnswer::ValueDelayed {
            value: SceneValue::Void,
            sleep_ms: 5000,
            shout: Some("Script error: Notecard asset storage failed!".to_string()),
        },
        "the refused call did not answer the storage failure"
    );
    assert!(
        crate::parcels::limit_hits("region.notecard-assets", "refuse") > before,
        "the full queue did not report the bound"
    );
    let mut queued = 0;
    while inbox.try_recv().is_ok() {
        queued += 1;
    }
    assert_eq!(
        queued, NOTECARD_ASSET_JOBS,
        "the channel does not hold exactly the admitted jobs"
    );
    assert_eq!(
        iw_card_count(&frame),
        NOTECARD_ASSET_JOBS,
        "the refused call's item landed: the pin's store failure makes none"
    );
}

/// A closed queue is not the bound: with no asset worker holding the
/// receiver — the region having no asset URI — the hand-off is refused
/// closed, and the call answers the same storage failure behind the handler's
/// own log line, with no limit reported. The mutation that turned this drop
/// into the os path's land-anyway, or reported the bound on it, reddens here.
#[test]
fn a_closed_notecard_queue_answers_the_storage_failure_and_reports_no_bound() {
    let _limits = crate::parcels::limits_lock();
    let frame = iw_notecard_frame();
    let inbox = frame
        .notecard_asset_inbox()
        .expect("the frame holds the notecard asset queue");
    drop(inbox);
    let before = crate::parcels::limit_hits("region.notecard-assets", "refuse");
    assert_eq!(
        iw_notecard_call(
            &frame,
            Uuid::from_u128(IW_NOTECARD_PART),
            vec![b"made".to_vec()],
            vec![vec![ListValue::Text(b"hello".to_vec())]],
        ),
        SceneAnswer::ValueDelayed {
            value: SceneValue::Void,
            sleep_ms: 5000,
            shout: Some("Script error: Notecard asset storage failed!".to_string()),
        },
        "the call against a closed queue did not answer the storage failure"
    );
    assert_eq!(
        crate::parcels::limit_hits("region.notecard-assets", "refuse"),
        before,
        "a closed queue reported the bound it is not"
    );
    assert_eq!(
        iw_card_count(&frame),
        0,
        "the closed hand-off landed an item the pin's store failure refuses"
    );
}

/// Ferroan's own bound, where the pin's `AddInventoryItem` grows the part's
/// task inventory without bound: `object.task-items`, checked here at
/// admission **before** the asset job queues as the os handler's is, so a
/// call against a full part leaves neither the item nor an orphaned asset —
/// and answers the five seconds the pin's `finally` would, the refusal being
/// one of the paths the pin survives. The mutation that checked after the
/// queue reddens on the empty inbox; the one that dropped the check grows
/// the part past the bound.
#[test]
fn a_part_at_the_item_cap_refuses_the_iw_notecard_and_reports_the_bound() {
    let _limits = crate::parcels::limits_lock();
    let frame = iw_notecard_full_frame();
    let mut inbox = frame
        .notecard_asset_inbox()
        .expect("the frame holds the notecard asset queue");
    let before = crate::parcels::limit_hits("object.task-items", "refuse");
    assert_eq!(
        iw_notecard_call(
            &frame,
            Uuid::from_u128(IW_NOTECARD_PART),
            vec![b"made".to_vec()],
            vec![vec![ListValue::Text(b"hello".to_vec())]],
        ),
        SceneAnswer::ValueDelayed {
            value: SceneValue::Void,
            sleep_ms: 5000,
            shout: None,
        },
        "the capped call did not answer the five seconds"
    );
    assert!(
        crate::parcels::limit_hits("object.task-items", "refuse") > before,
        "the capped call did not report the bound"
    );
    let local = frame
        .objects
        .local_id_of_uuid(Uuid::from_u128(IW_NOTECARD_PART))
        .expect("no live part carries the replay's part");
    let part = frame.objects.script_part(local).expect("the part is live");
    assert_eq!(
        part.items.len() as u64,
        crate::objects::MAX_TASK_ITEMS,
        "the capped call landed an item past the bound"
    );
    assert_eq!(
        part.inventory_serial, None,
        "the refused call stepped the inventory serial"
    );
    assert!(
        inbox.try_recv().is_err(),
        "the refused call queued an asset job past the bound"
    );
}

// ── The remote-load family ───────────────────────────────────────────────────

/// The source's item of the recording's loader role: the script the scan
/// finds, a notecard of the name the scan skips, or nothing (the self section
/// carries no item of the name at all). Copy so the scene build and the
/// start-item match below read one value without cloning it.
#[derive(Clone, Copy)]
enum IwLoader {
    Script,
    Notecard,
    Caller,
}

/// One section's destination: the owner, the pin and the Modify bit the
/// section's mirror names.
struct IwDest {
    owner: Uuid,
    pin: i32,
    modify: bool,
}

/// One section's scene shape, as the recording's run builds it.
struct IwMirror {
    dest: Option<IwDest>,
    loader: IwLoader,
    /// A copy lands on the destination.
    copy: bool,
    /// A start posts for it (the running copy; the stopped copy posts none —
    /// Ferroan holds no loaded script, `docs/found/Q452.md`).
    job: bool,
}

/// The stored scene the replay builds: the frame, and the source part's items
/// exactly as built, for the untouched-source compare.
struct IwScene {
    frame: TerrainFrame,
    src_items: Vec<InventoryItem>,
}

/// One stored part: a blank part with the given uuid, owner, scale, name and
/// pin, holding the Modify bit when the section grants it.
fn iw_remote_part(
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
/// else, which the stored row's blank carries at the pin's own values.
fn iw_remote_loader_item() -> InventoryItem {
    let mut item = crate::xml::blank_item(1);
    item.item_id = Uuid::from_u128(IW_LOADER_ITEM);
    item.asset_id = Uuid::from_u128(IW_LOADER_ASSET);
    item.name = "loader".to_owned();
    item.creator_id = IW_CREATOR_TEXT.to_owned();
    item.inv_type = INV_TYPE_LSL;
    item.asset_type = IW_ASSET_TYPE_LSL;
    item
}

/// The caller item of the sections whose loader role is not the script of the
/// name: stored and started under its own name, so the scan's compare does
/// not meet it.
fn iw_remote_caller_item() -> InventoryItem {
    let mut item = crate::xml::blank_item(1);
    item.item_id = Uuid::from_u128(IW_CALLER_ITEM);
    item.name = "caller".to_owned();
    item.inv_type = INV_TYPE_LSL;
    item.asset_type = IW_ASSET_TYPE_LSL;
    item
}

/// The noscript section's notecard: the name the call asks for, on an asset
/// type that is not the script's, which the pin's scan skips (3023).
fn iw_remote_notecard_item() -> InventoryItem {
    let mut item = crate::xml::blank_item(1);
    item.item_id = Uuid::from_u128(IW_NOTECARD_LOADER_ITEM);
    item.name = "loader".to_owned();
    item.asset_type = IW_ASSET_TYPE_OTHER;
    item
}

/// The destination the passing sections build: the tool's owner, the pin 99
/// and the Modify bit, at the guard scale and the recording's fixed uuid.
fn iw_passing_dest() -> IwDest {
    IwDest {
        owner: iw_uuid(IW_OWNER_TEXT),
        pin: 99,
        modify: true,
    }
}

/// The section's scene: the source part at the default scale holding the
/// loader role's items, and — when the mirror carries one — the destination
/// part at the guard scale in its own root, as the pin's scene builds both
/// parts.
fn iw_remote_scene(loader: IwLoader, dest: Option<IwDest>) -> IwScene {
    let mut src = iw_remote_part(
        iw_uuid(IW_SRC_TEXT),
        iw_uuid(IW_OWNER_TEXT),
        [1.0, 1.0, 1.0],
        "Prim",
        0,
        true,
    );
    let mut src_items: Vec<InventoryItem> = Vec::new();
    match loader {
        IwLoader::Script => {
            let item = iw_remote_loader_item();
            src_items.push(item.clone());
            src.items.push(item);
        }
        IwLoader::Notecard => {
            let caller = iw_remote_caller_item();
            let notecard = iw_remote_notecard_item();
            src_items.push(caller.clone());
            src_items.push(notecard.clone());
            src.items.push(caller);
            src.items.push(notecard);
        }
        IwLoader::Caller => {
            let caller = iw_remote_caller_item();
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
        let dest_part = iw_remote_part(
            iw_uuid(IW_DEST_TEXT),
            dest.owner,
            IW_GUARD_SCALE,
            "Target",
            dest.pin,
            dest.modify,
        );
        groups.push(ObjectGroup {
            from_item_id: Uuid::nil(),
            rez_parameter: None,
            parts: vec![dest_part],
        });
    }
    let frame = TerrainFrame::with_objects(None, Arc::new(groups), None)
        .expect("the frame builds the section's scene");
    IwScene { frame, src_items }
}

/// One scene call on the frame's request channel — the bridge's own shape —
/// and the answer the frame's loop gave.
fn iw_remote_call(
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
                owner: SceneOwner::Part(owner),
                session: SessionId::Item(Uuid::nil()),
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
    rx.recv_timeout(IW_WAIT).expect("the frame did not answer")
}

/// The twelve sections' mirrors and arguments, in the recording's order: the
/// scene shape the pin's run built and the call's own arguments as the
/// recording's args line carries them — Q452's case table over the `iw` name,
/// without the deprecated call and the setter round trip (this row's names
/// carry neither).
fn iw_section_table() -> Vec<(&'static str, IwMirror, String, &'static [i32; 3])> {
    let compact = IW_MISSING_TEXT.replace('-', "");
    vec![
        (
            "match",
            IwMirror {
                dest: Some(iw_passing_dest()),
                loader: IwLoader::Script,
                copy: true,
                job: true,
            },
            IW_DEST_TEXT.to_string(),
            &[99, 1, 424242],
        ),
        (
            "zeropin",
            IwMirror {
                dest: Some(iw_passing_dest()),
                loader: IwLoader::Script,
                copy: false,
                job: false,
            },
            IW_DEST_TEXT.to_string(),
            &[0, 1, 424242],
        ),
        (
            "badkey",
            IwMirror {
                dest: None,
                loader: IwLoader::Script,
                copy: false,
                job: false,
            },
            "not a key".to_string(),
            &[99, 1, 424242],
        ),
        (
            "missing",
            IwMirror {
                dest: None,
                loader: IwLoader::Script,
                copy: false,
                job: false,
            },
            IW_MISSING_TEXT.to_string(),
            &[99, 1, 424242],
        ),
        (
            "missingcompact",
            IwMirror {
                dest: None,
                loader: IwLoader::Script,
                copy: false,
                job: false,
            },
            compact,
            &[99, 1, 424242],
        ),
        (
            "otherowner",
            IwMirror {
                dest: Some(IwDest {
                    owner: iw_uuid(IW_OTHER_TEXT),
                    pin: 99,
                    modify: true,
                }),
                loader: IwLoader::Script,
                copy: false,
                job: false,
            },
            IW_DEST_TEXT.to_string(),
            &[99, 1, 424242],
        ),
        (
            "self",
            IwMirror {
                dest: None,
                loader: IwLoader::Caller,
                copy: false,
                job: false,
            },
            IW_SRC_TEXT.to_string(),
            &[99, 1, 424242],
        ),
        (
            "noscript",
            IwMirror {
                dest: Some(iw_passing_dest()),
                loader: IwLoader::Notecard,
                copy: false,
                job: false,
            },
            IW_DEST_TEXT.to_string(),
            &[99, 1, 424242],
        ),
        (
            "nomodify",
            IwMirror {
                dest: Some(IwDest {
                    owner: iw_uuid(IW_OWNER_TEXT),
                    pin: 99,
                    modify: false,
                }),
                loader: IwLoader::Script,
                copy: false,
                job: false,
            },
            IW_DEST_TEXT.to_string(),
            &[99, 1, 424242],
        ),
        (
            "nopin",
            IwMirror {
                dest: Some(IwDest {
                    owner: iw_uuid(IW_OWNER_TEXT),
                    pin: 0,
                    modify: true,
                }),
                loader: IwLoader::Script,
                copy: false,
                job: false,
            },
            IW_DEST_TEXT.to_string(),
            &[99, 1, 424242],
        ),
        (
            "mismatch",
            IwMirror {
                dest: Some(IwDest {
                    owner: iw_uuid(IW_OWNER_TEXT),
                    pin: 1234,
                    modify: true,
                }),
                loader: IwLoader::Script,
                copy: false,
                job: false,
            },
            IW_DEST_TEXT.to_string(),
            &[99, 1, 424242],
        ),
        (
            "stopped",
            IwMirror {
                dest: Some(iw_passing_dest()),
                loader: IwLoader::Script,
                copy: true,
                job: false,
            },
            IW_DEST_TEXT.to_string(),
            &[99, 0, 31337],
        ),
    ]
}

/// Every recorded copy field against the landed item and the source it copied
/// from — Q452's block over the same `RezScriptFromPrim` core
/// (`Scene.Inventory.cs` 2753-2856). The `start` line is not here: the job
/// section compares it through the job and the thread's probe at the call
/// site, and the stopped section's recording carries a start the pin's
/// loaded-held instance holds and Ferroan never posts (`docs/found/Q452.md`).
fn assert_iw_copy(what: &str, recorded: &IwCopy, copy: &InventoryItem, src_item: &InventoryItem) {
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
        iw_is_uuid_v4(copy.item_id),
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

/// The copy's start through the door the region's remote-load worker posts
/// (Q275's third ruling): the held `StartRegionScript` the worker's job names
/// — the destination part's uuid, the copied item's id, the fetched asset and
/// the call's parameter — with a sink standing in for the region's chat route
/// and the parcel gate as `docs/found/Q452.md` records it. The one-shot
/// `rez_remote_load_script` this replaced kept no session, so the copy's
/// `state_entry` was answered at its eight-window bound rather than parked and
/// driven on; the held door keeps the instance the pin keeps.
fn iw_copy_start(
    frame: &TerrainFrame,
    item_id: Uuid,
    part: Uuid,
    asset_id: Uuid,
    start_param: i32,
    source: &str,
) -> RegionScriptOutcome {
    let (tx, _rx) = mpsc::channel();
    let sink: RegionSink = Box::new(move |note| {
        let _ = tx.send(note);
    });
    frame
        .start_remote_load_script(
            RegionScriptItem {
                item_id,
                part_id: part,
                asset_id,
            },
            source.as_bytes(),
            true,
            sink,
            shipped_layout(),
            start_param,
        )
        .expect("the frame is running")
        .blocking_wait()
        .expect("the frame answered")
}

/// One load section's replay: the scene the recording built, the caller's
/// region start with its recorded chat and its three seconds' park read at
/// the frozen clock, the posted start the worker takes (or its absence), the
/// copy's every field, the copy's run through the held door the worker posts,
/// the deferred return's say — the recording's `said 0` line the `iw` form's
/// integer answer becomes — and the source part untouched.
fn replay_remote_section(name: &str) {
    let recording = iw_notecard_recording();
    let (_, mirror, target, ints) = iw_section_table()
        .into_iter()
        .find(|(entry, _, _, _)| *entry == name)
        .unwrap_or_else(|| panic!("the section table holds no {name} section"));
    recording.assert_args(name, &target, "loader", ints);
    let section = recording.section(name);
    assert_eq!(
        section.engine, "InWorldz.Phlox",
        "the {name} section was not recorded on the pinned Phlox engine"
    );
    assert_eq!(
        section.sleep, "3000",
        "the {name} section's recorded wake reads {} ms, not the call's \
         ScriptSleep(3000) — the pin's scheduler parks the caller at the \
         opcode boundary after the sleep write, the return's say deferred \
         to the wake (docs/found/Q561.md; Ferroan's park reads the \
         trampoline's three seconds below)",
        section.sleep
    );
    assert_eq!(
        section.state, "Sleeping",
        "the {name} section's caller is in state {}, not Sleeping",
        section.state
    );
    let source = recording.source(name);

    let scene = iw_remote_scene(mirror.loader, mirror.dest);
    let frame = &scene.frame;
    let (thread, notes, tx) = IwRun::open(frame);
    let mut inbox = frame
        .remote_load_inbox()
        .expect("the frame holds the remote-load inbox");

    // The caller's own start: the section's loader item when the mirror's
    // source part holds one, the caller item and no asset otherwise.
    let (start_item, start_asset) = match mirror.loader {
        IwLoader::Script => (
            Uuid::from_u128(IW_LOADER_ITEM),
            Uuid::from_u128(IW_LOADER_ASSET),
        ),
        IwLoader::Notecard | IwLoader::Caller => (Uuid::from_u128(IW_CALLER_ITEM), Uuid::nil()),
    };
    let mut run = IwRun {
        thread,
        notes,
        item: start_item,
        says: Vec::new(),
    };
    let outcome = run.start(
        frame,
        RegionScriptItem {
            item_id: start_item,
            part_id: iw_uuid(IW_SRC_TEXT),
            asset_id: start_asset,
        },
        source,
        tx,
    );

    // The first drive's record: the call's three seconds park the handler
    // before the return's say — the pin stops it the same way, its
    // scheduler taking the sleeping caller off the run queue at the opcode
    // boundary after the sleep write (`DoTimeslices` over
    // `CheckRunstateChange`, PhloxExecutionScheduler.cs 1434-1441);
    // Ferroan's engine suspends it in the pause (Q375's readings), and the
    // frozen clock's park below reads the trampoline's own sleep.
    let immediate = match &outcome {
        RegionScriptOutcome::Started {
            says,
            sleep,
            says_truncated,
            finished,
            ran_state_entry,
            ..
        } => {
            assert!(!says_truncated, "the {name} section's says were truncated");
            assert!(
                !finished,
                "the {name} section's caller finished its start, and the call's three seconds park it"
            );
            assert!(
                !ran_state_entry,
                "the {name} section's state_entry completed inside the call's pause: \
                 the return's say is the handler's next statement"
            );
            assert_eq!(
                *sleep, 3.0,
                "the {name} section's call did not sleep the pin's three seconds: {sleep}"
            );
            iw_say_pairs(says)
        }
        other => panic!("the {name} section did not start: {other:?}"),
    };

    // The park read at the frozen clock: the trampoline's three seconds,
    // marked (Q630a), served as the session's park. The pin's reading of the
    // same handler end was the call's own 3000 — its scheduler parks the
    // caller at the opcode boundary after the sleep write, the return's say
    // waiting for the wake — and the recording's `sleep 3000` line ties that
    // reading; docs/found/Q561.md records the mechanism.
    let state = run.state();
    assert_eq!(
        state.runstate,
        RunState::Sleeping,
        "the {name} section's caller is {} at its park, not Sleeping",
        state.runstate.name()
    );
    assert_eq!(
        state.wake,
        Some(IW_ROW_T0 + 3_000),
        "the {name} section's caller left wake {:?}, not the three seconds \
         past the frozen clock",
        state.wake
    );

    // The caller's lines: the recording's, minus the copy's say where the
    // copy runs and says — the running copy section's `copied`, recorded
    // first: the copy runs while the caller is parked, and the caller's
    // deferred return say is the last line.
    let caller_lines: &[(i32, Vec<u8>)] = if mirror.copy && mirror.job {
        assert_eq!(
            section.lines[0].1, b"copied",
            "the {name} section's first recorded line is not the copy's"
        );
        &section.lines[1..]
    } else {
        &section.lines
    };
    let immediate_want = &caller_lines[..caller_lines.len() - 1];
    iw_assert_say_lines(&format!("{name} immediate"), immediate_want, &immediate);

    let src_loader = scene
        .src_items
        .iter()
        .find(|item| item.name == "loader")
        .cloned();

    // The posted start, as the region's remote-load worker takes it. The
    // handler posts inside the call, before its answer, so the job is here
    // when the start answered; a refusal posts nothing and pays nothing.
    if mirror.job {
        let job = inbox
            .try_recv()
            .expect("the section posted no start for its copy");
        let dest_local = frame
            .objects
            .local_id_of_uuid(iw_uuid(IW_DEST_TEXT))
            .expect("the frame holds the destination");
        assert_eq!(
            job.part,
            iw_uuid(IW_DEST_TEXT),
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
            Uuid::from_u128(IW_LOADER_ASSET),
            "the posted start fetches another asset"
        );
        // The routing is not a field of the job any more (Q275's third
        // ruling): the held door re-reads the copy's flags from the stored
        // item at the admission, and `assert_iw_copy` below compares those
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
        // held door the worker posts, and the first drive's say is the line
        // recorded first — the guard branch's, on the destination's scale,
        // spoken while the caller is parked.
        let outcome = iw_copy_start(
            frame,
            job.item_id,
            job.part,
            job.asset_id,
            job.start_param,
            source,
        );
        let recorded_copy_say = &section.lines[0];
        match outcome {
            RegionScriptOutcome::Started { says, .. } => {
                assert!(
                    !says.is_empty(),
                    "the copy's run said nothing, and the pin recorded {:?}",
                    String::from_utf8_lossy(&recorded_copy_say.1)
                );
                assert_eq!(
                    (says[0].channel, &says[0].message),
                    (recorded_copy_say.0, &recorded_copy_say.1),
                    "the copy's run did not say the pin's recorded line"
                );
            }
            other => panic!("the copy did not start: {other:?}"),
        }

        // The engine's start parameter, through the held session's probe: the
        // pin's registry read (`m_AllScripts[interp.ItemId]`), which is what
        // the item id keys.
        assert_eq!(
            run.thread
                .region_start_param(job.item_id)
                .expect("the thread answers the probe"),
            Some(recorded_copy.start),
            "the held start does not keep the recording's parameter"
        );

        // Every recorded copy field.
        assert_iw_copy(
            name,
            recorded_copy,
            copy,
            &src_loader.expect("the section's source held the loader item"),
        );
    } else {
        assert!(
            inbox.try_recv().is_err(),
            "the {name} section posted a start it must not"
        );
        let dest_local = frame.objects.local_id_of_uuid(iw_uuid(IW_DEST_TEXT));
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
            assert_iw_copy(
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

    // The wake serves the parked handler: the deferred return's say runs —
    // the `iw` form's integer answer as the script's own text — and the
    // session rests.
    run.step_to(IW_ROW_T0 + 3_000);
    run.drain();
    iw_assert_say_lines(name, caller_lines, &run.says);
    run.assert_quiet();

    // The source part untouched: the scan reads the stored items and the
    // copy builds from them without writing back.
    let src_local = frame
        .objects
        .local_id_of_uuid(iw_uuid(IW_SRC_TEXT))
        .expect("the frame holds the source");
    let src_part = frame
        .objects
        .script_part(src_local)
        .expect("the source part is stored");
    assert_eq!(
        src_part.items, scene.src_items,
        "the {name} section's run touched the source's inventory"
    );
}

// ── The load sections ────────────────────────────────────────────────────────

/// The passing load: the pin's copy lands on the destination carrying every
/// recorded field, the start posts with the recorded parameter, the copy's
/// run says the recorded line under the destination's guard scale, the probe
/// keeps the parameter, and the caller's own chat carries its return — the
/// passing path's `1`, the row's subject.
#[test]
fn the_match_section_matches_the_phlox_recording() {
    replay_remote_section("match");
}

/// The zero pin: the pin's first refusal (2981-2986), before the parse —
/// the shout, the return's `0`, and nothing on the destination.
#[test]
fn the_zeropin_section_matches_the_phlox_recording() {
    replay_remote_section("zeropin");
}

/// The unparseable target: the pin's llSay (2988-2993) — channel 0, not a
/// shout — carries the key's own text, and the return's `0`.
#[test]
fn the_badkey_section_matches_the_phlox_recording() {
    replay_remote_section("badkey");
}

/// The gone target in the dashed spelling: the pin's lookup (2996-3002)
/// shouts it in the `destId.ToString()` respelling, and the return's `0`.
#[test]
fn the_missing_section_matches_the_phlox_recording() {
    replay_remote_section("missing");
}

/// The gone target in the compact spelling: the shout carries the dashed
/// canonical text — the pin's `destId.ToString()` (2999) — not the compact
/// spelling the call carried, and the return's `0`.
#[test]
fn the_missingcompact_section_matches_the_phlox_recording() {
    replay_remote_section("missingcompact");
}

/// The differing owner: the pin's strict equality (3003-3008) refuses before
/// the copy, the destination owned by a key the scene holds no part for.
#[test]
fn the_otherowner_section_matches_the_phlox_recording() {
    replay_remote_section("otherowner");
}

/// The script's own part: the pin's UUID comparison (3009-3014) — and the
/// section carries no item of the name at all, so the self check's place
/// before the scan is a recorded fact.
#[test]
fn the_self_section_matches_the_phlox_recording() {
    replay_remote_section("self");
}

/// The name the source's inventory does not hold: the pin's llSay
/// (3032-3037); the source holds a notecard of the name, and the scan's
/// type filter skips it.
#[test]
fn the_noscript_section_matches_the_phlox_recording() {
    replay_remote_section("noscript");
}

/// The destination without Modify: the one refusal the `iw` form still
/// shouts — `doShout` gates only the two pin-gate denials (3049-3058), and
/// the pin's own test reads this shout as the denial that is not the PIN
/// (`RemoteLoadPinTests.cs` 50-56).
#[test]
fn the_nomodify_section_matches_the_phlox_recording() {
    replay_remote_section("nomodify");
}

/// The destination with no pin set: the pin's `-2` gate (3049-3053) in
/// silence — the shout at 3051 is behind `doShout`, which the `iw` call
/// passes false (2971). The section's strict one-line count is the proof a
/// port that shouted it fails here.
#[test]
fn the_nopin_section_matches_the_phlox_recording() {
    replay_remote_section("nopin");
}

/// The destination whose pin differs: the pin's `-1` gate (3054-3058), the
/// same gated shout, silent here.
#[test]
fn the_mismatch_section_matches_the_phlox_recording() {
    replay_remote_section("mismatch");
}

/// The running flag off: the copy lands stopped (`copy running no`, the
/// status line's `GeneralEnable=False`) and posts no start — Ferroan holds
/// no loaded script, so the pin's loaded-held instance and the start
/// parameter it keeps stay pin-side evidence (`docs/found/Q452.md`'s stopped
/// bullet). The caller's return is still the passing path's `1`.
#[test]
fn the_stopped_section_matches_the_phlox_recording() {
    replay_remote_section("stopped");
}

// ── The rules the recording cannot carry ─────────────────────────────────────

/// The queue-full refusal as a real caller script hears it, the review's
/// remedy for the two Ferroan-only shouts having no script-level witness
/// (`docs/found/Q452.md`, Q561's file records the same for this row): the
/// scene the frame's own test fills — [`REMOTE_LOAD_JOBS`] admitted loads on
/// the queue, through the `iw` form's own calls — and the recording's match
/// source run through the region-start path, so the script's call is the
/// seventeenth, the trampoline's case-10 arm (`iw_remote_load_script_pin.cpp`)
/// speaks the refusal, and the start's says carry it — the immediate line
/// inside the call and the return's `0` the wake's drive delivers. The
/// channel and the `Script error: ` prefix are the pin's (ShoutError speaks
/// on DEBUG_CHANNEL, `LSLSystemAPI.cs` 657-662); the detail is Ferroan's own
/// — the binding is the line's only writer, and the test compares the text
/// the production path delivers against it.
#[test]
fn the_caller_script_hears_the_queue_full_refusal() {
    let scene = iw_remote_scene(IwLoader::Script, Some(iw_passing_dest()));
    let frame = &scene.frame;
    let (thread, notes, tx) = IwRun::open(frame);
    let mut inbox = frame
        .remote_load_inbox()
        .expect("the frame holds the remote-load inbox");
    // Fill the queue through the frame's own channel, as the named test's
    // fill does, with the iw form's own calls.
    for load in 0..REMOTE_LOAD_JOBS {
        assert_eq!(
            iw_remote_call(
                frame,
                SCENE_REMOTE_LOAD_SCRIPT_PIN_IW,
                iw_uuid(IW_SRC_TEXT),
                vec![IW_DEST_TEXT.as_bytes().to_vec(), b"loader".to_vec()],
                vec![99, 1, 424242],
            ),
            SceneAnswer::Value(SceneValue::Int(0)),
            "load {load} was not admitted"
        );
    }
    let recording = iw_notecard_recording();
    let mut run = IwRun {
        thread,
        notes,
        item: Uuid::from_u128(IW_LOADER_ITEM),
        says: Vec::new(),
    };
    let outcome = run.start(
        frame,
        RegionScriptItem {
            item_id: Uuid::from_u128(IW_LOADER_ITEM),
            part_id: iw_uuid(IW_SRC_TEXT),
            asset_id: Uuid::from_u128(IW_LOADER_ASSET),
        },
        recording.source("match"),
        tx,
    );
    let refusal =
        b"Script error: llRemoteLoadScriptPin: the remote-load start queue is full".to_vec();
    let immediate = match &outcome {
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
            assert_eq!(*sleep, 3.0, "the refusal did not sleep the three seconds");
            iw_say_pairs(says)
        }
        other => panic!("the caller did not start: {other:?}"),
    };
    iw_assert_say_lines(
        "queue-full immediate",
        &[(DEBUG_CHANNEL, refusal.clone())],
        &immediate,
    );
    let state = run.state();
    assert_eq!(
        state.runstate,
        RunState::Sleeping,
        "the refused caller is {} at its park, not Sleeping",
        state.runstate.name()
    );
    assert_eq!(
        state.wake,
        Some(IW_ROW_T0 + 3_000),
        "the refused caller left wake {:?}",
        state.wake
    );
    run.step_to(IW_ROW_T0 + 3_000);
    run.drain();
    iw_assert_say_lines(
        "queue-full",
        &[(DEBUG_CHANNEL, refusal), (0, b"0".to_vec())],
        &run.says,
    );
    run.assert_quiet();
    // The queue still holds the admitted loads' starts, one per load, and
    // the refused call posted none of its own: the handler answers the
    // code-10 refusal — the line the caller just heard — only from the
    // `try_send` failure that sends nothing.
    let mut jobs = Vec::new();
    while let Ok(job) = inbox.try_recv() {
        jobs.push(job);
    }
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
    let dest_part = frame
        .objects
        .script_part(
            frame
                .objects
                .local_id_of_uuid(iw_uuid(IW_DEST_TEXT))
                .expect("the frame holds the destination"),
        )
        .expect("the destination part is stored");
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
/// frame's own cap witness builds — the destination at
/// [`crate::objects::MAX_TASK_ITEMS`] — and the recording's match source run
/// through the region-start path, so the trampoline's case-11 arm speaks the
/// refusal and the start's says carry it, the return's `0` behind it. The
/// channel and prefix are the pin's as above; the detail is Ferroan's own,
/// the binding the line's only writer.
#[test]
fn the_caller_script_hears_the_task_cap_refusal() {
    let mut src = iw_remote_part(
        iw_uuid(IW_SRC_TEXT),
        iw_uuid(IW_OWNER_TEXT),
        [1.0, 1.0, 1.0],
        "Prim",
        0,
        true,
    );
    src.items.push(iw_remote_loader_item());
    let mut dest = iw_remote_part(
        iw_uuid(IW_DEST_TEXT),
        iw_uuid(IW_OWNER_TEXT),
        IW_GUARD_SCALE,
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
    let (thread, notes, tx) = IwRun::open(&frame);
    let mut inbox = frame
        .remote_load_inbox()
        .expect("the frame holds the remote-load inbox");
    let recording = iw_notecard_recording();
    let mut run = IwRun {
        thread,
        notes,
        item: Uuid::from_u128(IW_LOADER_ITEM),
        says: Vec::new(),
    };
    let outcome = run.start(
        &frame,
        RegionScriptItem {
            item_id: Uuid::from_u128(IW_LOADER_ITEM),
            part_id: iw_uuid(IW_SRC_TEXT),
            asset_id: Uuid::from_u128(IW_LOADER_ASSET),
        },
        recording.source("match"),
        tx,
    );
    let refusal =
        b"Script error: llRemoteLoadScriptPin: the part holds no room for another task item"
            .to_vec();
    let immediate = match &outcome {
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
            assert_eq!(*sleep, 3.0, "the refusal did not sleep the three seconds");
            iw_say_pairs(says)
        }
        other => panic!("the caller did not start: {other:?}"),
    };
    iw_assert_say_lines(
        "task-cap immediate",
        &[(DEBUG_CHANNEL, refusal.clone())],
        &immediate,
    );
    run.step_to(IW_ROW_T0 + 3_000);
    run.drain();
    iw_assert_say_lines(
        "task-cap",
        &[(DEBUG_CHANNEL, refusal), (0, b"0".to_vec())],
        &run.says,
    );
    run.assert_quiet();
    assert!(inbox.try_recv().is_err(), "the refused load posted a start");
    let dest_part = frame
        .objects
        .script_part(
            frame
                .objects
                .local_id_of_uuid(iw_uuid(IW_DEST_TEXT))
                .expect("the frame holds the destination"),
        )
        .expect("the destination part is stored");
    assert!(
        dest_part.items.iter().all(|item| item.name != "loader"),
        "the refused load landed a copy"
    );
}

/// The two forms' parity, code for code: the `iw` handler delegates to
/// Q452's core, and this drives both functions' scene ids over every
/// section's own arguments on its own scene and holds their answers equal.
/// The section replays pin each code end to end — the chat the code speaks
/// and the return the code answers are the recording's — and this holds the
/// delegation itself: a port that answered the `iw` name from its own copy
/// of the chain, drifted by one gate, reddens here and in the section that
/// names the drift.
#[test]
fn the_iw_load_answers_what_the_ll_form_answers() {
    let recording = iw_notecard_recording();
    for (name, mirror, target, ints) in iw_section_table() {
        recording.assert_args(name, &target, "loader", ints);
        let scene = iw_remote_scene(mirror.loader, mirror.dest);
        let texts = vec![target.as_bytes().to_vec(), b"loader".to_vec()];
        let ll = iw_remote_call(
            &scene.frame,
            SCENE_REMOTE_LOAD_SCRIPT_PIN,
            iw_uuid(IW_SRC_TEXT),
            texts.clone(),
            ints.to_vec(),
        );
        let iw = iw_remote_call(
            &scene.frame,
            SCENE_REMOTE_LOAD_SCRIPT_PIN_IW,
            iw_uuid(IW_SRC_TEXT),
            texts,
            ints.to_vec(),
        );
        assert_eq!(
            iw, ll,
            "the {name} section's two forms answered differently"
        );
    }
}

/// The load's internal mismatches at the `iw` name: the shared handler's own
/// argument guards, which name the `ll` form — the `iw` handler delegates to
/// Q452's core and its guards precede any `iw`-specific text. No script
/// reaches them (the engine's table declares the `iw` form's arity, and the
/// trampoline marshals two texts and three ints on every call), and the pin's
/// boundary types make every argument always present.
#[test]
fn a_missing_iw_load_argument_is_the_internal_mismatch() {
    let scene = iw_remote_scene(IwLoader::Script, Some(iw_passing_dest()));
    // No ints at all: the first slot the chain reads is missing.
    let answer = iw_remote_call(
        &scene.frame,
        SCENE_REMOTE_LOAD_SCRIPT_PIN_IW,
        iw_uuid(IW_SRC_TEXT),
        vec![IW_DEST_TEXT.as_bytes().to_vec(), b"loader".to_vec()],
        vec![],
    );
    assert_eq!(
        answer,
        SceneAnswer::Failed("llRemoteLoadScriptPin arrived without its pin".into()),
        "the missing pin was not refused"
    );
    // No texts: the target slot is missing.
    let answer = iw_remote_call(
        &scene.frame,
        SCENE_REMOTE_LOAD_SCRIPT_PIN_IW,
        iw_uuid(IW_SRC_TEXT),
        vec![],
        vec![99, 1, 424242],
    );
    assert_eq!(
        answer,
        SceneAnswer::Failed("llRemoteLoadScriptPin arrived without its target".into()),
        "the missing target was not refused"
    );
    // The gone calling part: the owner names no live part.
    let answer = iw_remote_call(
        &scene.frame,
        SCENE_REMOTE_LOAD_SCRIPT_PIN_IW,
        Uuid::from_u128(IW_GONE_PART),
        vec![IW_DEST_TEXT.as_bytes().to_vec(), b"loader".to_vec()],
        vec![99, 1, 424242],
    );
    assert_eq!(
        answer,
        SceneAnswer::Failed("llRemoteLoadScriptPin arrived without its source part".into()),
        "the gone source part was not refused"
    );
}

// ── The recording's own shape ────────────────────────────────────────────────

/// What the row names, on the recording's side: the eight notecard sections'
/// asset keys, one per section and all distinct, each tied to its source by
/// the head's hash (the parse holds the tie); both families' park and state
/// lines; the notecard sections' card counts, requested names and verdicts;
/// and the row's own cases made explicit — the storage failure's shout and
/// no item, the two pin-gate sections' silent `-2` and `-1` (a port that
/// shouted them carries a line the strict count refuses), the copy's
/// `copied` before the passing path's deferred `1`, the stopped copy's `1`,
/// and the compact target's shout carrying the dashed canonical text the
/// dashed section carries.
#[test]
fn the_iw_notecard_recording_is_what_the_row_names() {
    let recording = iw_notecard_recording();

    // One asset key per notecard section, in the oracle's order and all
    // distinct, so the loader's bytecode cache (keyed on the asset id) never
    // runs one section's script under the other.
    let mut assets = Vec::new();
    for (index, name) in [
        "list",
        "mixed",
        "name-used",
        "empty-name",
        "near-cap",
        "two-byte",
        "empty-list",
        "store-failed",
    ]
    .iter()
    .enumerate()
    {
        let section = recording.section(name);
        let want = format!("{IW_ASSET_PREFIX}{:04}", index + 1);
        assert_eq!(
            section.asset.as_deref(),
            Some(want.as_str()),
            "the {name} section's asset is not the key the oracle gives section {}",
            index + 1
        );
        assets.push(section.asset.clone().expect("the asset is above"));
    }
    for (index, asset) in assets.iter().enumerate() {
        for other in &assets[index + 1..] {
            assert_ne!(
                asset, other,
                "two sections carry one asset key, so the oracle's bytecode cache would run one section's script under the other"
            );
        }
    }

    // The notecard family's ties: the engine, the park, the resting state,
    // the card counts and the requested names the row's cases carry.
    for (name, cards, requested) in [
        ("list", 1usize, Some("made")),
        ("mixed", 1, Some("mixed")),
        ("name-used", 3, Some("made")),
        ("empty-name", 0, None),
        ("near-cap", 1, Some("made")),
        ("two-byte", 1, Some("made")),
        ("empty-list", 1, Some("made")),
        ("store-failed", 0, None),
    ] {
        let section = recording.section(name);
        assert_eq!(
            section.engine, "InWorldz.Phlox",
            "the {name} section was not recorded on the pinned Phlox engine"
        );
        assert_eq!(
            section.sleep, "5000",
            "the {name} section's park reads {}, not the pin's five seconds",
            section.sleep
        );
        assert_eq!(
            section.state, "Waiting",
            "the {name} section's final state is {}, not the pin's Waiting",
            section.state
        );
        assert_eq!(
            section.notecards,
            Some(cards),
            "the {name} section left {} notecards, the row's case leaves {cards}",
            section.notecards.unwrap_or(usize::MAX)
        );
        assert_eq!(
            section.cards.len(),
            cards,
            "the {name} section holds {} card lines for {cards} cards",
            section.cards.len()
        );
        assert_eq!(
            section.lines.len(),
            if name == "store-failed" { 2 } else { 1 },
            "the {name} section's chat lines are not the done (and the shout)"
        );
        if cards == 0 {
            assert!(
                section.notecard_name.is_none() && section.item_ids_ok.is_none(),
                "the refused {name} section carries an allowed section's inventory lines"
            );
        } else {
            assert_eq!(
                section.notecard_name.as_deref(),
                requested.map(|name| name.as_bytes()),
                "the {name} section's requested name is not the row's"
            );
            assert_eq!(
                section.item_ids_ok.as_deref(),
                Some("true"),
                "the {name} section does not carry the item-ids verdict"
            );
            for card in &section.cards {
                for verdict in &card.verdicts {
                    assert_eq!(
                        verdict, "true",
                        "the {} section's card {} carries a false verdict: {verdict}",
                        name, card.index
                    );
                }
            }
        }
    }

    // The storage failure's exact lines: the shout on DEBUG_CHANNEL with its
    // `Script error: ` prefix, and the done say after the park.
    let failed = recording.section("store-failed");
    assert_eq!(
        failed.lines,
        vec![
            (
                DEBUG_CHANNEL,
                b"Script error: Notecard asset storage failed!".to_vec()
            ),
            (0, b"done".to_vec()),
        ],
        "the store-failed section's lines are not the pin's shout and done"
    );

    // The name-used section's three cards are the pin's own three names, in
    // the order the pin's test sorts them.
    let used = recording.section("name-used");
    let card_names: Vec<Vec<u8>> = used.cards.iter().map(|card| card.name.clone()).collect();
    assert_eq!(
        card_names,
        [b"made".to_vec(), b"made 1".to_vec(), b"made 2".to_vec()],
        "the name-used section's cards are not the pin's three names"
    );

    // The load family's ties: the engine, the call's 3000 wake, the
    // resting-in-handler state, no asset lines, and the last line the
    // return's say — `1`, `0`, `-1` or `-2` as the script's own text.
    for name in [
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
    ] {
        let section = recording.section(name);
        assert_eq!(
            section.engine, "InWorldz.Phlox",
            "the {name} section was not recorded on the pinned Phlox engine"
        );
        assert_eq!(
            section.sleep, "3000",
            "the {name} section's wake reads {}, not the call's ScriptSleep(3000) — the pin's scheduler parks the caller at the opcode boundary after the sleep write",
            section.sleep
        );
        assert_eq!(
            section.state, "Sleeping",
            "the {name} section's caller is in state {}, not Sleeping",
            section.state
        );
        assert!(
            section.asset.is_none() && section.notecards.is_none() && section.cards.is_empty(),
            "the {name} section carries notecard lines"
        );
        // The return's say is every section's last line — the template's
        // guarantee — the running copy section's carrying the copy's
        // "copied" recorded before it.
        let returns = &section.lines[section.lines.len() - 1..];
        let (channel, text) = &returns[0];
        assert_eq!(
            *channel, 0,
            "the {name} section's return is not on channel 0"
        );
        let text = std::str::from_utf8(text).expect("the return is text");
        assert!(
            matches!(text, "1" | "0" | "-1" | "-2"),
            "the {name} section's return is {text}, not the pin's integer answer"
        );
    }

    // The row's own cases, explicit: the copy's `copied` before the passing
    // path's deferred return `1`; the stopped copy's `1` alone; and the two
    // pin-gate sections' silent returns — a port that shouted the denials
    // (the `ll` form's behaviour) carries a line these strict counts refuse.
    assert_eq!(
        recording.section("match").lines,
        vec![(0, b"copied".to_vec()), (0, b"1".to_vec())],
        "the match section's lines are not the copy's and the deferred return"
    );
    assert_eq!(
        recording.section("stopped").lines,
        vec![(0, b"1".to_vec())],
        "the stopped section's lines are not the return alone"
    );
    assert_eq!(
        recording.section("nopin").lines,
        vec![(0, b"-2".to_vec())],
        "the nopin section carries a denial shout the iw form suppresses"
    );
    assert_eq!(
        recording.section("mismatch").lines,
        vec![(0, b"-1".to_vec())],
        "the mismatch section carries a denial shout the iw form suppresses"
    );

    // The gone target's two spellings carry the same canonical shout — the
    // pin's `destId.ToString()` respelling, 2999.
    assert_eq!(
        recording.section("missing").lines,
        recording.section("missingcompact").lines,
        "the compact section's shout is not the dashed canonical text"
    );

    // The copy sections and their starts: exactly the two, the running copy
    // keeping 424242 and the stopped one the pin's loaded-held instance keeps
    // at 31337.
    let copy_names: Vec<&str> = recording
        .sections
        .iter()
        .filter(|section| section.copy.is_some())
        .map(|section| section.name.as_str())
        .collect();
    assert_eq!(
        copy_names,
        ["match", "stopped"],
        "the sections that record a copy are not the two the design lands"
    );
    assert_eq!(
        recording
            .section("match")
            .copy
            .as_ref()
            .expect("the match copy")
            .start,
        424242
    );
    assert_eq!(
        recording
            .section("stopped")
            .copy
            .as_ref()
            .expect("the stopped copy")
            .start,
        31337
    );

    // The copy blocks' own figures: the running flags the row names, the
    // status lines' engine-side bits, and the zero-valued fields the pin's
    // copy leaves at the constructor's.
    for (name, running) in [("match", true), ("stopped", false)] {
        let copy = recording
            .section(name)
            .copy
            .as_ref()
            .expect("the section records a copy");
        assert_eq!(copy.running, running, "the {name} copy's running flag");
        assert!(
            copy.status.contains(if running {
                "GeneralEnable=True"
            } else {
                "GeneralEnable=False"
            }),
            "the {name} copy's status is not the running flag's effect: {}",
            copy.status
        );
        assert_eq!(copy.last_owner, Uuid::nil(), "the {name} copy's last owner");
        assert_eq!(copy.perms_mask, 0, "the {name} copy's perms mask");
        assert_eq!(
            copy.perms_granter,
            Uuid::nil(),
            "the {name} copy's perms granter"
        );
        assert!(copy.item_shape, "the {name} copy's item shape");
        assert!(copy.asset_same, "the {name} copy's asset sameness");
        assert_eq!(
            copy.type_, IW_ASSET_TYPE_LSL,
            "the {name} copy's type is not the script's"
        );
        assert_eq!(
            copy.description,
            Vec::<u8>::new(),
            "the {name} copy's description is not the source's empty one"
        );
        assert_eq!(
            copy.creator,
            Uuid::nil(),
            "the {name} copy's creator is not the zero key the constructor leaves"
        );
    }
}
