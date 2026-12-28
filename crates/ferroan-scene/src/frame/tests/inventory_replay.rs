// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

//! Q447's eight inventory getters against the pin:
//! `fixtures/script-oracle/inventory.txt`, written by `tools/script-oracle`
//! from a real Phlox engine on the Tranquillity pin, replayed here on the
//! Ferroan frame through the region-start path — the entry the production
//! region start runs and the entry the bridge's part owner serves (D39: the
//! frame owns the scene state, and the script thread blocks for the answer
//! while this frame thread answers its own request loop).
//!
//! The recording holds one section over one prim: the seven scrambled texture
//! names, the notecard, the sound whose current permissions drop the copy bit,
//! the animation, the landmark, the five-word permission mask object and the
//! running script — thirteen items, seven asset types. Every one of the row's
//! eight functions is read there, and the cases the row's pass criterion names
//! are the ones that would not match a wrong implementation:
//!
//! - `num_all` against the ten `num_*` counts read the `INVENTORY_ALL` (-1)
//!   arm and six type arms, so a handler that dropped the `-1` arm, counted
//!   `InvType` instead of `Type`, or answered the item count for every type
//!   fails by case name;
//! - the fourteen `name_*` lines read the seven texture names back by index
//!   out of their scrambled insertion order, then the index rules (the count,
//!   past it, negative), then `INVENTORY_ALL`'s first and last of the thirteen
//!   and a type with no items. The order is Halcyon's `InvNameComparer`, which
//!   `crates/ferroan-scene/src/inventory_order.rs` ports: an insertion-order
//!   answer, a plain ordinal one, or an ASCII-only case fold each record a
//!   different line, and `name_all_last` is `éaccent` — the one name whose
//!   first character the table does not hold, which sorts after every
//!   in-table name;
//! - the nine `type_*` lines read one item of each type, the script's own, a
//!   miss and the exact-case rule (`llGetInventoryType("A")` against the item
//!   named `a`, which the pin's ordinal `==` does not match);
//! - the five `key_*` lines read the calling script's own item
//!   (`IsMyScript`), a full-perm item, the sound the owner cannot copy
//!   (`AssetKeyIfFullPerm` against `CurrentPermissions`), the mask object —
//!   whose current word is not full perm, so it answers NULL_KEY too — and a
//!   miss;
//! - the three `creator_*`, four `desc_*` and three `acquire_*` lines read
//!   each field, including the script item's own null description and the
//!   pinned creation date the oracle rewrites onto the rez'd item;
//! - the eight `mask_*` lines read the mask object's five different permission
//!   words at every index, an index above them, a negative one and a missing
//!   item.
//!
//! The three misses shout: `creator_missing` runs the pin's `ScriptShoutError`
//! (the DEBUG_CHANNEL shout and then the 15 ms `ChatSleep` under the chat
//! throttle) and `desc_missing` and `acquire_missing` the plain `ShoutError`
//! with no pause, each answering the empty string. The recording carries those
//! three as `said` lines on DEBUG_CHANNEL beside the fifty-six on channel 0,
//! so a handler that shouted nothing, shouted the wrong text, or paused where
//! the pin does not is refused; `the_three_misses_shout_and_the_other_fifty_six_do_not`
//! holds the two channels apart and the count of each.
//!
//! The pin's null host — `m_host == null`, the gone part — is not reachable
//! from the harness, which always rez's into a live part, so the eight
//! null-host answers are held by `the_gone_part_answers_the_pins_null_host`
//! over the frame's own request channel, the bridge's shape, and not by the
//! recording. Everything the recording can reach is reached end to end.
//!
//! `inventory.lsl` is the script and `inventory-cases.txt` the name and
//! expression of every case; the recording's own `script` line ties the run to
//! that source and `inventory.sha256` covers the recording.

use super::*;
use crate::objects::InventoryItem;
use crate::region_start::INV_TYPE_LSL;
use ferroan_scripting::scene_ids::{
    SCENE_GET_INVENTORY_ACQUIRE_TIME, SCENE_GET_INVENTORY_CREATOR, SCENE_GET_INVENTORY_DESC,
    SCENE_GET_INVENTORY_KEY, SCENE_GET_INVENTORY_NAME, SCENE_GET_INVENTORY_NUMBER,
    SCENE_GET_INVENTORY_PERM_MASK, SCENE_GET_INVENTORY_TYPE,
};
use ferroan_scripting::{DEBUG_CHANNEL, RegionNote, SceneArgs, SessionId};

/// The pin the recording is of (REFERENCES.md, `OpenSim-Tranquillity`).
const INV_PIN: &str = "7dbaf74dd6d4c520d31875b7e37a31fade29323a";

/// The longest the replay waits for the frame's answer and its last note.
const INV_WAIT: Duration = Duration::from_secs(60);

/// The recording's part and owner, read off its `prim` line and checked
/// against these (Inventory `.cs`'s `InvPart` and the harness's `Owner`).
const INV_PART: u128 = 0x4470_0001;
const INV_OWNER: u128 = 0x2222;

/// The item id of the running script. The oracle pins its own to the same
/// value (`Inventory.cs`'s `InvScriptItem`, which it passes to
/// `TaskInventoryHelpers.AddScript` instead of the `UUID.Random()` the
/// harness's `RezScriptInto` draws), and no recorded line carries one:
/// `IsMyScript` reads the drive's, and the region-start drive carries the item
/// it was told to start. Both sides building the script item at this id is what
/// makes the recording's five by-name script cases and this replay's
/// `IsMyScript` arm the same item.
const INV_SCRIPT_ITEM: u128 = 0x4470_00b1;

/// The script item's asset id: the one the region-start drive hands the engine
/// and the one the recording's `key_script` case answers, the `IsMyScript`
/// branch's own value. `INV_ROWS`'s script row carries it too.
const INV_SCRIPT_ASSET: u128 = 0x4470_00a1;

/// `TaskInventoryItem`'s default for all five permission words
/// (`FULL_MASK_PERMISSIONS_GENERAL`, TaskInventoryItem.cs 40 and 118-122).
const INV_FULL_PERMS: u32 = 0x7fff_ffff;

/// The sound item's `CurrentPermissions`: every bit but copy
/// (`PermissionMask.Copy` is `1 << 15`, OpenSim.Framework/Util.cs 78-80), so `IsFullPerm` is
/// false and `llGetInventoryKey` answers NULL_KEY for it.
const INV_NO_COPY: u32 = INV_FULL_PERMS & !0x8000;

/// One recorded item row as the oracle's `AddInventoryItems` writes it.
struct InvRow {
    name: &'static str,
    asset: u128,
    item: u128,
    /// `TaskInventoryItem.Type`, the asset type `llGetInventoryType` answers
    /// and `llGetInventoryNumber` counts.
    asset_type: i32,
    /// `TaskInventoryItem.InvType`. No getter of the row reads it — the pin's
    /// eight bodies read `Type`, never `InvType` — and the recording does not
    /// carry it; it is set so the stored row is the one the oracle built.
    inv_type: i32,
    creator: u128,
    date: u32,
    description: &'static str,
    /// Base, current, group, everyone and next: the pin's `switch` order at
    /// 5506-5510, which `llGetInventoryPermMask`'s mask index names.
    perms: [u32; 5],
}

/// The thirteen items of the recording's prim, in the order the oracle adds
/// them: the seven scrambled texture names, the card, the sound, the
/// animation, the landmark, the mask object and the script.
const INV_ROWS: &[InvRow] = &[
    InvRow {
        name: "a",
        asset: 0x4470_00c3,
        item: 0x4470_00d3,
        asset_type: 0,
        inv_type: 0,
        creator: 0x4470_0e06,
        date: 1_700_000_006,
        description: "sort",
        perms: [INV_FULL_PERMS; 5],
    },
    InvRow {
        name: "!bang",
        asset: 0x4470_00c1,
        item: 0x4470_00d1,
        asset_type: 0,
        inv_type: 0,
        creator: 0x4470_0e06,
        date: 1_700_000_006,
        description: "sort",
        perms: [INV_FULL_PERMS; 5],
    },
    InvRow {
        name: "A2",
        asset: 0x4470_00c4,
        item: 0x4470_00d4,
        asset_type: 0,
        inv_type: 0,
        creator: 0x4470_0e06,
        date: 1_700_000_006,
        description: "sort",
        perms: [INV_FULL_PERMS; 5],
    },
    InvRow {
        name: "1st",
        asset: 0x4470_00c2,
        item: 0x4470_00d2,
        asset_type: 0,
        inv_type: 0,
        creator: 0x4470_0e06,
        date: 1_700_000_006,
        description: "sort",
        perms: [INV_FULL_PERMS; 5],
    },
    InvRow {
        name: "~tilde",
        asset: 0x4470_00c6,
        item: 0x4470_00d6,
        asset_type: 0,
        inv_type: 0,
        creator: 0x4470_0e06,
        date: 1_700_000_006,
        description: "sort",
        perms: [INV_FULL_PERMS; 5],
    },
    InvRow {
        name: "zz",
        asset: 0x4470_00c5,
        item: 0x4470_00d5,
        asset_type: 0,
        inv_type: 0,
        creator: 0x4470_0e06,
        date: 1_700_000_006,
        description: "sort",
        perms: [INV_FULL_PERMS; 5],
    },
    InvRow {
        name: "éaccent",
        asset: 0x4470_00c7,
        item: 0x4470_00d7,
        asset_type: 0,
        inv_type: 0,
        creator: 0x4470_0e06,
        date: 1_700_000_006,
        description: "sort",
        perms: [INV_FULL_PERMS; 5],
    },
    InvRow {
        name: "Q447Card",
        asset: 0x4470_00a2,
        item: 0x4470_00b2,
        asset_type: 7,
        inv_type: 7,
        creator: 0x4470_0e01,
        date: 1_700_000_001,
        description: "card desc",
        perms: [INV_FULL_PERMS; 5],
    },
    InvRow {
        name: "Q447Snd",
        asset: 0x4470_00a3,
        item: 0x4470_00b3,
        asset_type: 1,
        inv_type: 1,
        creator: 0x4470_0e01,
        date: 1_700_000_001,
        description: "snd desc",
        perms: [
            INV_FULL_PERMS,
            INV_NO_COPY,
            INV_FULL_PERMS,
            INV_FULL_PERMS,
            INV_FULL_PERMS,
        ],
    },
    InvRow {
        name: "Q447Anim",
        asset: 0x4470_00a4,
        item: 0x4470_00b4,
        asset_type: 20,
        inv_type: 19,
        creator: 0x4470_0e01,
        date: 1_700_000_001,
        description: "anim desc",
        perms: [INV_FULL_PERMS; 5],
    },
    InvRow {
        name: "Q447Land",
        asset: 0x4470_00a5,
        item: 0x4470_00b5,
        asset_type: 3,
        inv_type: 3,
        creator: 0x4470_0e01,
        date: 1_700_000_001,
        description: "land desc",
        perms: [INV_FULL_PERMS; 5],
    },
    InvRow {
        name: "Q447Mask",
        asset: 0x4470_00a6,
        item: 0x4470_00b6,
        asset_type: 6,
        inv_type: 6,
        creator: 0x4470_0e01,
        date: 1_700_000_001,
        description: "mask desc",
        perms: [
            0x1111_1111,
            0x2222_2222,
            0x3333_3333,
            0x4444_4444,
            0x5555_5555,
        ],
    },
    InvRow {
        name: "script1",
        asset: 0x4470_00a1,
        item: INV_SCRIPT_ITEM,
        // `AssetType.LSLText`, the one `IsMyScript` (5443-5444) matches and
        // the number the LSL `INVENTORY_SCRIPT` constant carries.
        asset_type: 10,
        inv_type: INV_TYPE_LSL,
        // The creator the added item carries: `AddScript` does not set one and
        // `TaskInventoryItem`'s field initialiser is `UUID.Zero` (46-51).
        creator: 0,
        // The pinned date the oracle puts on the item before it hands it to the
        // engine, whose own would be the wall clock's seconds at the add.
        date: 1_700_000_010,
        // `AddScript` does not set one, so the pin's `Description` is null and
        // its `?? string.Empty` answers the empty string with no shout.
        description: "",
        perms: [INV_FULL_PERMS; 5],
    },
];

/// One recorded `said` line: the channel and the message bytes.
struct InvSaid {
    channel: i32,
    message: Vec<u8>,
}

/// The recording: its four input files and every line it holds, each tie
/// checked — the digest over the recording, the pin, the engine, the script
/// hash against `inventory.lsl`, the part and owner against the pinned ids,
/// one said line per case on channel 0 and the three misses on DEBUG_CHANNEL,
/// and an empty queue.
struct InvRecording {
    script: &'static str,
    cases: Vec<(String, String)>,
    part: Uuid,
    owner: Uuid,
    says: Vec<InvSaid>,
    queue: usize,
}

impl InvRecording {
    /// The recorded lines on one channel, in the order the run made them.
    fn said_on(&self, channel: i32) -> Vec<&InvSaid> {
        self.says
            .iter()
            .filter(|say| say.channel == channel)
            .collect()
    }
}

fn inv_sha256(bytes: &[u8]) -> String {
    use sha2::{Digest, Sha256};
    Sha256::digest(bytes)
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect()
}

fn inv_hex(text: &str) -> Vec<u8> {
    assert!(
        text.len().is_multiple_of(2),
        "the hex in the recording has a half byte"
    );
    (0..text.len() / 2)
        .map(|i| u8::from_str_radix(&text[2 * i..2 * i + 2], 16).expect("the hex is hex"))
        .collect()
}

fn inv_uuid(text: &str) -> Uuid {
    text.parse()
        .unwrap_or_else(|error| panic!("the recording's uuid {text} does not parse: {error}"))
}

fn inv_recording() -> InvRecording {
    let text = include_str!("../../../../../fixtures/script-oracle/inventory.txt");
    let digest = include_str!("../../../../../fixtures/script-oracle/inventory.sha256");
    assert_eq!(
        inv_sha256(text.as_bytes()),
        digest.trim(),
        "inventory.txt is not the file its digest records"
    );
    let script = include_str!("../../../../../fixtures/script-oracle/inventory.lsl");
    let cases: Vec<(String, String)> =
        include_str!("../../../../../fixtures/script-oracle/inventory-cases.txt")
            .lines()
            .map(|line| {
                let (name, expr) = line
                    .split_once('\t')
                    .unwrap_or_else(|| panic!("a case line has no tab: {line}"));
                (name.to_owned(), expr.to_owned())
            })
            .collect();
    assert!(!cases.is_empty(), "the case list is empty");

    let mut says: Vec<InvSaid> = Vec::new();
    let mut script_hash: Option<&str> = None;
    let mut part: Option<Uuid> = None;
    let mut owner: Option<Uuid> = None;
    let mut queue: Option<usize> = None;
    let mut sections: Vec<&str> = Vec::new();
    for line in text.lines() {
        let mut words = line.split(' ');
        match words.next() {
            Some("pin") => {
                assert_eq!(
                    words.next(),
                    Some(INV_PIN),
                    "inventory.txt is not the recording at the pin"
                );
                assert!(words.next().is_none(), "a pin line has extra words");
            }
            Some("section") => {
                let name = words
                    .next()
                    .unwrap_or_else(|| panic!("a section line has no name"));
                assert_eq!(
                    name, "inventory",
                    "the recording holds a section it should not"
                );
                assert!(words.next().is_none(), "a section line has extra words");
                sections.push(name);
            }
            Some("engine") => {
                assert_eq!(
                    words.next(),
                    Some("InWorldz.Phlox"),
                    "inventory.txt was not recorded on the pinned Phlox engine"
                );
                assert!(words.next().is_none(), "an engine line has extra words");
            }
            Some("script") => {
                script_hash = Some(
                    words
                        .next()
                        .unwrap_or_else(|| panic!("a script line has no hash")),
                );
                assert!(words.next().is_none(), "a script line has extra words");
            }
            Some("prim") => {
                let mut rest = line.strip_prefix("prim ").expect("a prim line").split(' ');
                let part_word = rest
                    .next()
                    .unwrap_or_else(|| panic!("a prim line has no part"));
                assert_eq!(
                    rest.next(),
                    Some("owner"),
                    "a prim line does not name its owner"
                );
                let owner_word = rest
                    .next()
                    .unwrap_or_else(|| panic!("a prim line has no owner uuid"));
                assert!(rest.next().is_none(), "a prim line has extra words");
                part = Some(inv_uuid(part_word));
                owner = Some(inv_uuid(owner_word));
            }
            Some("said") => {
                let channel = words
                    .next()
                    .unwrap_or_else(|| panic!("a said line has no channel"))
                    .parse::<i32>()
                    .unwrap_or_else(|error| panic!("a said channel is not a number: {error}"));
                let message = words
                    .next()
                    .unwrap_or_else(|| panic!("a said line has no hex"));
                assert!(words.next().is_none(), "a said line has extra words");
                says.push(InvSaid {
                    channel,
                    message: inv_hex(message),
                });
            }
            Some("queue") => {
                let count = words
                    .next()
                    .unwrap_or_else(|| panic!("a queue line has no count"))
                    .parse::<usize>()
                    .unwrap_or_else(|error| panic!("a queue count is not a number: {error}"));
                assert!(words.next().is_none(), "a queue line has extra words");
                queue = Some(count);
            }
            other => panic!("an inventory.txt line the set does not write: {other:?}"),
        }
    }
    assert_eq!(
        sections,
        vec!["inventory"],
        "the recording's sections are not the one"
    );
    assert_eq!(
        inv_sha256(script.as_bytes()),
        script_hash.expect("the recording declares no script hash"),
        "inventory.lsl does not hash to the script line the recording carries"
    );
    let queue = queue.unwrap_or_else(|| panic!("the recording holds no queue line"));
    InvRecording {
        script,
        cases,
        part: part.expect("the recording holds no prim line"),
        owner: owner.expect("the recording holds no owner"),
        says,
        queue,
    }
}

/// One stored part carrying the thirteen recorded items.
fn inv_part(uuid: Uuid, owner: Uuid) -> crate::objects::ObjectPart {
    let mut part = crate::xml::blank_part();
    part.uuid = uuid;
    part.link_num = 1;
    part.name = "Prim".to_owned();
    part.owner_id = owner;
    part.items = INV_ROWS.iter().map(inv_row_item).collect();
    part
}

/// A frame holding the recording's one group.
///
/// Built through [`TerrainFrame::with_object_settings`] rather than
/// `with_objects`, which takes no config, because this section witnesses the
/// park: `start_inv_script` below asserts the creator miss's `ChatSleep` left
/// the start parked. [`TerrainFrame::with_objects`] hands the scene
/// `default_jolt_config` (`crates/ferroan-scene/src/frame.rs` 14931-14936),
/// which is the workspace's one shared test config and carries
/// `[InWorldz.Phlox] ChatThrottle = false` — right for the replays, whose
/// recordings were taken by the pin's own harness, wrong for the handful of
/// tests that are about the pause. This carries the pin's default `true`
/// (`PhloxEngine.cs` 185, 304) instead.
fn inv_frame(part: crate::objects::ObjectPart) -> TerrainFrame {
    TerrainFrame::with_object_settings(
        None,
        None,
        Arc::new(vec![ObjectGroup {
            from_item_id: Uuid::nil(),
            rez_parameter: None,
            parts: vec![part],
        }]),
        None,
        crate::PhysicsScaleLimits::default(),
        true,
        true,
        String::new(),
        ferroan_config::Config::parse(
            "[Startup]\nphysics = Jolt\n\n[InWorldz.Phlox]\nChatThrottle = true\n",
        )
        .expect("the region ini parses"),
    )
    .expect("the frame builds")
}

/// The region start of the recording's script in the recording's prim, and
/// every line the section said in order on both channels: the first drive's
/// says and the whole run the sink collected.
///
/// The sink carries the run and the outcome's `says` are only its first drive,
/// because the pin's `ScriptShoutError` runs `ChatSleep` (258-261) on the
/// creator miss and the frame answers that call with the pause a
/// `SceneAnswer::ValueDelayed` carries (the Q375 notecard row's shape), so the
/// start parks part-way through `state_entry`. The pin parks too, for the same
/// 15 ms, and a recording carries no pause to show it; the script thread drives
/// the rest on and the sink is handed every later drive's says, so draining it
/// to `want` lines is the section's whole run. The first drive's own says must
/// be that stream's prefix, which the drain checks, and the pause must be the
/// row's own, which the outcome's `sleep` says.
fn start_inv_script(
    frame: &TerrainFrame,
    part: Uuid,
    source: &str,
    want: usize,
) -> (Vec<HostSay>, Vec<HostSay>) {
    let item = crate::region_start::RegionScriptItem {
        item_id: Uuid::from_u128(INV_SCRIPT_ITEM),
        part_id: part,
        // The script item's asset id, the one the recording's `key_script`
        // case answers: `INV_ROWS`'s script row and the oracle's
        // `InvScriptAsset`.
        asset_id: Uuid::from_u128(INV_SCRIPT_ASSET),
    };
    let (tx, rx) = mpsc::channel();
    let sink: RegionSink = Box::new(move |note| {
        let _ = tx.send(note);
    });
    let outcome = frame
        .start_region_script(item, source.as_bytes(), true, sink, shipped_layout())
        .expect("the frame is running")
        .blocking_wait()
        .expect("the region start answered");
    let (first, paused) = match outcome {
        RegionScriptOutcome::Started { says, sleep, .. } => (says, sleep),
        other => panic!("the section did not start: {other:?}"),
    };
    assert!(
        paused > 0.0,
        "the creator miss's ChatSleep left the start unparked: {paused}"
    );
    let deadline = std::time::Instant::now() + INV_WAIT;
    let mut all: Vec<HostSay> = Vec::new();
    while all.len() < want {
        let left = deadline.saturating_duration_since(std::time::Instant::now());
        match rx.recv_timeout(left) {
            Ok(RegionNote::Says(says)) => all.extend(says),
            Ok(other) => panic!("the sink got {other:?}"),
            Err(error) => panic!(
                "the section said {} of {want} lines and went quiet: {error}",
                all.len()
            ),
        }
    }
    for (got, drove) in all.iter().zip(&first) {
        assert_eq!(
            got.channel, drove.channel,
            "the sink's channel order is not the first drive's"
        );
        assert_eq!(
            got.message, drove.message,
            "the sink's stream is not the first drive's"
        );
    }
    (first, all)
}

/// One scene call on the frame's request channel — the bridge's own shape —
/// and the answer the frame's loop gave.
fn inv_call(frame: &TerrainFrame, call: SceneCall) -> SceneAnswer {
    let (tx, rx) = mpsc::channel();
    frame
        .request(Request::ScriptScene { call, reply: tx })
        .expect("the frame is running");
    rx.recv_timeout(INV_WAIT).expect("the frame did not answer")
}

/// One read of the recording's prim, with the script's own item id the drive
/// carries. `part` is the part's own UUID, the `SceneOwner::Part` the bridge
/// sends for a part owner — not the prim's agent, which the scene does not
/// resolve to a part and so answers the null host.
fn call_on_part(frame: &TerrainFrame, func: i32, part: Uuid, args: SceneArgs) -> SceneAnswer {
    inv_call(
        frame,
        SceneCall {
            func,
            session: SessionId::Item(Uuid::nil()),
            owner: SceneOwner::Part(part),
            item: Some(Uuid::from_u128(INV_SCRIPT_ITEM)),
            args,
        },
    )
}

/// The pin's `UUID.Zero.ToString()`, the null host's and a miss's key answer.
fn inv_nil_key() -> SceneAnswer {
    SceneAnswer::Value(SceneValue::Key(Uuid::nil().to_string().into_bytes()))
}

/// One recorded row as the stored item the frame reads.
fn inv_row_item(row: &InvRow) -> InventoryItem {
    let mut item = crate::xml::blank_item(row.date);
    item.item_id = Uuid::from_u128(row.item);
    item.asset_id = Uuid::from_u128(row.asset);
    item.inv_type = row.inv_type;
    item.asset_type = row.asset_type;
    item.name = row.name.to_owned();
    item.description = row.description.to_owned();
    item.creation_date = row.date;
    item.creator_id = Uuid::from_u128(row.creator).to_string();
    item.base_permissions = row.perms[0];
    item.current_permissions = row.perms[1];
    item.group_permissions = row.perms[2];
    item.everyone_permissions = row.perms[3];
    item.next_permissions = row.perms[4];
    item
}

/// A text argument block.
fn text_args(text: &str) -> SceneArgs {
    SceneArgs {
        texts: vec![text.as_bytes().to_vec()],
        ..SceneArgs::default()
    }
}

/// An integer argument block.
fn int_args(ints: &[i32]) -> SceneArgs {
    SceneArgs {
        ints: ints.to_vec(),
        ..SceneArgs::default()
    }
}

/// A text and an integer argument block, in that order.
fn text_int_args(text: &str, int: i32) -> SceneArgs {
    SceneArgs {
        texts: vec![text.as_bytes().to_vec()],
        ints: vec![int],
        ..SceneArgs::default()
    }
}

/// Every recorded said line against the run's, byte for byte, channel and all,
/// each channel-0 line named by its case (the object-animation replay's own
/// compare, widened to the two channels the run produces).
fn assert_says(what: &str, recording: &InvRecording, got: &[HostSay]) {
    let recorded: Vec<&InvSaid> = recording.says.iter().collect();
    assert_eq!(
        got.len(),
        recorded.len(),
        "the {what} said {} lines, the pin recorded {}",
        got.len(),
        recorded.len()
    );
    let on_zero = got
        .iter()
        .filter(|say| say.channel == 0)
        .collect::<Vec<_>>();
    assert_eq!(
        on_zero.len(),
        recording.cases.len(),
        "the {what} section's channel-0 says do not line up with the case list"
    );
    let recorded_zero = recording.said_on(0);
    for (((name, _expr), say), want) in recording.cases.iter().zip(&on_zero).zip(&recorded_zero) {
        assert!(
            say.message.starts_with(format!("{name} ").as_bytes()),
            "the case {name} is not the line the run said first: {:?}",
            String::from_utf8_lossy(&say.message)
        );
        assert_eq!(
            &say.message,
            &want.message,
            "case {name}: Ferroan says {:?}, the pin recorded {:?}",
            String::from_utf8_lossy(&say.message),
            String::from_utf8_lossy(&want.message)
        );
    }
    let recorded_debug = recording.said_on(DEBUG_CHANNEL);
    let got_debug: Vec<&HostSay> = got
        .iter()
        .filter(|say| say.channel == DEBUG_CHANNEL)
        .collect();
    assert_eq!(
        got_debug.len(),
        recorded_debug.len(),
        "the {what} section shouted {} times, the pin recorded {}",
        got_debug.len(),
        recorded_debug.len()
    );
    for (say, want) in got_debug.iter().zip(&recorded_debug) {
        assert_eq!(
            &say.message,
            &want.message,
            "the {what} section's shout is not the pin's: {:?} against {:?}",
            String::from_utf8_lossy(&say.message),
            String::from_utf8_lossy(&want.message)
        );
    }
    // The combined stream's order, which the two per-channel compares above
    // cannot hold: the three shouts are one text three times, so a handler
    // that moved one to another point in the run still matches each
    // channel's subsequence and the total. The recording's DEBUG_CHANNEL
    // lines sit at these indices among all fifty-nine says, and the run's
    // must sit at the same ones — this is the witness for docs/found/Q447.md's
    // "the recording holds their positions in the run".
    let recorded_debug_at: Vec<usize> = recording
        .says
        .iter()
        .enumerate()
        .filter(|(_, say)| say.channel == DEBUG_CHANNEL)
        .map(|(index, _)| index)
        .collect();
    let got_debug_at: Vec<usize> = got
        .iter()
        .enumerate()
        .filter(|(_, say)| say.channel == DEBUG_CHANNEL)
        .map(|(index, _)| index)
        .collect();
    assert_eq!(
        got_debug_at, recorded_debug_at,
        "the {what}'s shouts sit at different points in the run than the pin recorded them: {:?} against {:?}",
        got_debug_at, recorded_debug_at
    );
}

// ── The recording's own shape ────────────────────────────────────────────────

/// The recording is the file its digest names, at the pin, on the pin's
/// engine, over the script `inventory.lsl` carries, in the one section the set
/// writes, with the prim and owner the set pins, one case per channel-0 line,
/// the three misses and nothing else on DEBUG_CHANNEL, and an empty queue.
#[test]
fn the_inventory_recording_is_the_file_its_digest_names() {
    let recording = inv_recording();
    assert_eq!(
        recording.part,
        Uuid::from_u128(INV_PART),
        "the recording's prim is not the set's pinned part"
    );
    assert_eq!(
        recording.owner,
        Uuid::from_u128(INV_OWNER),
        "the recording's owner is not the harness's"
    );
    assert_eq!(
        recording.cases.len(),
        56,
        "the case list is not the row's fifty-six cases"
    );
    let on_zero = recording.said_on(0);
    assert_eq!(
        on_zero.len(),
        recording.cases.len(),
        "the recording's channel-0 lines are not one per case"
    );
    for (case, say) in recording.cases.iter().zip(&on_zero) {
        assert!(
            say.message.starts_with(format!("{} ", case.0).as_bytes()),
            "the recording's line for case {} is not its own: {:?}",
            case.0,
            String::from_utf8_lossy(&say.message)
        );
    }
    let debug = recording.said_on(DEBUG_CHANNEL);
    assert_eq!(
        debug.len(),
        3,
        "the recording holds {} DEBUG_CHANNEL lines, not the three the misses make",
        debug.len()
    );
    assert_eq!(
        recording.queue, 0,
        "the recording's run left events in the queue"
    );
}

/// The eight functions the row names are all in the recording, by case name:
/// a recording that dropped one of them — or one that answered every case from
/// a single function — would not hold these fifty-six names.
#[test]
fn the_recording_reads_all_eight_functions() {
    let recording = inv_recording();
    let names: Vec<&str> = recording
        .cases
        .iter()
        .map(|(name, _)| name.as_str())
        .collect();
    for prefix in [
        "num_", "name_", "type_", "key_", "creator_", "desc_", "acquire_", "mask_",
    ] {
        let held = names.iter().filter(|name| name.starts_with(prefix)).count();
        assert!(held > 0, "the recording holds no {prefix}* case");
    }
    // The row's pass criterion, named case by case.
    for required in [
        "num_all",       // INVENTORY_ALL
        "name_tex_past", // an index past the end
        "name_tex_neg",  // and below it
        "key_nocopy",    // the key of an item the owner cannot copy
        "mask_base",     // and each mask
        "mask_current",
        "mask_group",
        "mask_everyone",
        "mask_next",
    ] {
        assert!(
            names.contains(&required),
            "the recording holds no {required} case, which the row's pass criterion names"
        );
    }
}

// ── The replay ───────────────────────────────────────────────────────────────

/// The section end to end: the recording's prim, its thirteen items and its
/// script, run through the region start on the Ferroan frame, every said line
/// against the pin's. A handler that counted `InvType`, dropped the `-1` arm,
/// sorted the names in insertion or ordinal order, folded case, answered the
/// asset key without the permission rule, read the wrong permission word, or
/// rendered the acquire time in another shape fails here by case name.
#[test]
fn the_inventory_section_matches_the_phlox_recording() {
    let recording = inv_recording();
    let frame = inv_frame(inv_part(recording.part, recording.owner));
    let (first, all) = start_inv_script(
        &frame,
        recording.part,
        recording.script,
        recording.says.len(),
    );
    assert_says("inventory section", &recording, &all);
    // The park stopped the first drive short of the run, so the two halves the
    // frame reports are one stream and not two: a handler that answered the
    // creator miss without the pin's pause would say every line in one drive
    // and fail here.
    assert!(
        first.len() < all.len(),
        "the start's first drive said all {} lines, so the creator miss left no pause",
        all.len()
    );
}

/// The three misses shout and nothing else does: the creator's through
/// `ScriptShoutError` (269-273) and the desc's and the acquire-time's through
/// the plain `ShoutError` (658-662), each the pin's
/// `"Script error: No item named '<name>'"` on DEBUG_CHANNEL and nothing on
/// channel 0 but the fifty-six case answers. A handler that stayed silent,
/// shouted on channel 0, shouted another text, or shouted for a name the prim
/// holds fails here.
#[test]
fn the_three_misses_shout_and_the_other_fifty_six_do_not() {
    let recording = inv_recording();
    let frame = inv_frame(inv_part(recording.part, recording.owner));
    let (_first, says) = start_inv_script(
        &frame,
        recording.part,
        recording.script,
        recording.says.len(),
    );
    let debug: Vec<&InvSaid> = recording.said_on(DEBUG_CHANNEL);
    let got_debug: Vec<&HostSay> = says
        .iter()
        .filter(|say| say.channel == DEBUG_CHANNEL)
        .collect();
    assert_eq!(got_debug.len(), 3, "the run did not shout three times");
    for (say, want) in got_debug.iter().zip(&debug) {
        assert_eq!(&say.message, &want.message, "a miss shout is not the pin's");
        let text = String::from_utf8_lossy(&say.message);
        assert!(
            text.starts_with("Script error: No item named '"),
            "the shout is not the pin's ShoutError text: {text}"
        );
        // The name in the shout is the one the call missed, so a handler that
        // shouted the part's own name fails. The three are one text three times
        // because all three cases ask for the same name, which is what the pin
        // records; what they differ on the recording cannot carry is below.
        let name = text
            .strip_prefix("Script error: No item named '")
            .and_then(|rest| rest.strip_suffix('\''))
            .unwrap_or_else(|| panic!("a shout carries no missed name: {text}"));
        assert!(
            !INV_ROWS.iter().any(|row| row.name == name),
            "the shout names {name}, an item the prim holds"
        );
    }
    // What the recording cannot carry: each getter shouts the name *it* was
    // given, and the creator's shout pauses where the other two do not —
    // `ScriptShoutError` (269-273) is `ShoutError` and then `ChatSleep`'s 15 ms
    // (258-261) under the throttle, and `llGetInventoryDesc`'s and
    // `llGetInventoryAcquireTime`'s are the plain `ShoutError` (658-662). The
    // three direct calls below ask for three different names, so a handler that
    // shouted a fixed text, or paused on all three, fails here.
    let misses: [(i32, &str, u32); 3] = [
        (SCENE_GET_INVENTORY_CREATOR, "Q447NopeCreator", 15),
        (SCENE_GET_INVENTORY_DESC, "Q447NopeDesc", 0),
        (SCENE_GET_INVENTORY_ACQUIRE_TIME, "Q447NopeAcquire", 0),
    ];
    for (func, name, pause) in misses {
        let answer = call_on_part(&frame, func, recording.part, text_args(name));
        let SceneAnswer::ValueDelayed {
            value,
            sleep_ms,
            shout,
        } = &answer
        else {
            panic!("the miss on {name} did not answer with a pause: {answer:?}");
        };
        assert_eq!(
            *sleep_ms, pause,
            "the miss on {name} carries the wrong ChatSleep"
        );
        let shout = shout
            .as_deref()
            .unwrap_or_else(|| panic!("the miss on {name} shouted nothing"));
        assert_eq!(
            shout,
            format!("Script error: No item named '{name}'"),
            "the miss on {name} did not shout the name it was given"
        );
        let empty = match value {
            SceneValue::Key(bytes) | SceneValue::Text(bytes) => bytes.is_empty(),
            other => panic!("the miss on {name} answered {other:?}, not an empty value"),
        };
        assert!(
            empty,
            "the miss on {name} answered a value, not the empty one"
        );
    }
    assert_eq!(
        says.iter().filter(|say| say.channel == 0).count(),
        recording.cases.len(),
        "a case other than the three misses shouted on channel 0"
    );
}

/// The pin's null host, which the harness cannot reach: a part the scene no
/// longer resolves answers each body's own value before any read — 0, the
/// empty string, -1, NULL_KEY, NULL_KEY, the empty string, the empty string
/// and -1, in the order the eight bindings carry. Every one of the eight has
/// that branch (`LSLSystemAPI.cs` 5366, 5375, 5433, 5448, 5463, 5474, 5484
/// and 5497), and the two UUID answers are the key's at 5448 and the
/// creator's at 5463: the desc's and the acquire-time's null host is
/// `string.Empty` (5474 and 5484), and none of the eight shouts.
#[test]
fn the_gone_part_answers_the_pins_null_host() {
    let gone = Uuid::from_u128(0x4470_0fff);
    let frame = inv_frame(inv_part(
        Uuid::from_u128(INV_PART),
        Uuid::from_u128(INV_OWNER),
    ));
    let cases: [(i32, SceneArgs, SceneAnswer); 8] = [
        (
            SCENE_GET_INVENTORY_NUMBER,
            int_args(&[-1]),
            SceneAnswer::Value(SceneValue::Int(0)),
        ),
        (
            SCENE_GET_INVENTORY_NAME,
            int_args(&[-1, 0]),
            SceneAnswer::Value(SceneValue::Text(Vec::new())),
        ),
        (
            SCENE_GET_INVENTORY_TYPE,
            text_args("a"),
            SceneAnswer::Value(SceneValue::Int(-1)),
        ),
        (SCENE_GET_INVENTORY_KEY, text_args("a"), inv_nil_key()),
        (SCENE_GET_INVENTORY_CREATOR, text_args("a"), inv_nil_key()),
        (
            SCENE_GET_INVENTORY_DESC,
            text_args("a"),
            SceneAnswer::Value(SceneValue::Text(Vec::new())),
        ),
        (
            SCENE_GET_INVENTORY_ACQUIRE_TIME,
            text_args("a"),
            SceneAnswer::Value(SceneValue::Text(Vec::new())),
        ),
        (
            SCENE_GET_INVENTORY_PERM_MASK,
            text_int_args("a", 1),
            SceneAnswer::Value(SceneValue::Int(-1)),
        ),
    ];
    for (func, args, want) in cases {
        let answer = inv_call(
            &frame,
            SceneCall {
                func,
                session: SessionId::Item(Uuid::nil()),
                owner: SceneOwner::Part(gone),
                item: Some(Uuid::from_u128(INV_SCRIPT_ITEM)),
                args,
            },
        );
        assert_eq!(
            answer, want,
            "the gone part's answer to scene call {func} is not the pin's null host"
        );
    }
}

/// The live part, read through the bridge's own request channel rather than
/// through a run: the calling script's own item gives its asset key whatever
/// its permissions (`IsMyScript`), the item the owner cannot copy gives
/// NULL_KEY, and the mask object's five words answer at their own index. The
/// recording holds all three; this holds them where a wrong `IsMyScript` item
/// id, a dropped permission rule or a permuted mask switch fails on the answer
/// and not on a chat line.
#[test]
fn the_live_part_answers_the_key_and_mask_rules() {
    let owner = Uuid::from_u128(INV_OWNER);
    let part = Uuid::from_u128(INV_PART);
    let frame = inv_frame(inv_part(part, owner));

    // IsMyScript: the script's own item, at the pinned asset, whatever its
    // permissions would say.
    assert_eq!(
        inv_call(
            &frame,
            SceneCall {
                func: SCENE_GET_INVENTORY_KEY,
                session: SessionId::Item(Uuid::nil()),
                owner: SceneOwner::Part(part),
                item: Some(Uuid::from_u128(INV_SCRIPT_ITEM)),
                args: text_args("script1"),
            },
        ),
        SceneAnswer::Value(SceneValue::Key(
            Uuid::from_u128(0x4470_00a1).to_string().into_bytes()
        )),
        "the calling script's own key is not its asset id"
    );
    // The same call without the item id the drive carries: the item-id clause
    // cannot fire, so the permission rule answers. The script item is full
    // perm, so the key still shows — the divergence docs/found/Q447.md records
    // for a rezzed script's drive.
    assert_eq!(
        inv_call(
            &frame,
            SceneCall {
                func: SCENE_GET_INVENTORY_KEY,
                session: SessionId::Item(Uuid::nil()),
                owner: SceneOwner::Part(part),
                item: None,
                args: text_args("script1"),
            },
        ),
        SceneAnswer::Value(SceneValue::Key(
            Uuid::from_u128(0x4470_00a1).to_string().into_bytes()
        )),
        "the full-perm script item's key did not answer without an item id"
    );
    // The item the owner cannot copy: every bit but Copy.
    assert_eq!(
        inv_call(
            &frame,
            SceneCall {
                func: SCENE_GET_INVENTORY_KEY,
                session: SessionId::Item(Uuid::nil()),
                owner: SceneOwner::Part(part),
                item: Some(Uuid::from_u128(INV_SCRIPT_ITEM)),
                args: text_args("Q447Snd"),
            },
        ),
        SceneAnswer::Value(SceneValue::Key(Uuid::nil().to_string().into_bytes())),
        "the item the owner cannot copy gave its asset key"
    );
    // Each mask index answers its own word, and an index outside 0..4 answers
    // the body's -1.
    for (index, word) in [
        (0, 0x1111_1111u32),
        (1, 0x2222_2222),
        (2, 0x3333_3333),
        (3, 0x4444_4444),
        (4, 0x5555_5555),
    ] {
        assert_eq!(
            call_on_part(
                &frame,
                SCENE_GET_INVENTORY_PERM_MASK,
                part,
                text_int_args("Q447Mask", index)
            ),
            SceneAnswer::Value(SceneValue::Int(word as i32)),
            "mask index {index} is not the item's own word"
        );
    }
    for index in [-1, 5, 99] {
        assert_eq!(
            call_on_part(
                &frame,
                SCENE_GET_INVENTORY_PERM_MASK,
                part,
                text_int_args("Q447Mask", index)
            ),
            SceneAnswer::Value(SceneValue::Int(-1)),
            "mask index {index} is not the body's -1"
        );
    }
}

/// The name order the port claims: the recording's seven texture names read
/// back by index, and `INVENTORY_ALL`'s first and last of the thirteen. This
/// is the recording's own lines read again through the frame's request channel,
/// so a sort that is not Halcyon's `InvNameComparer` fails here as well as in
/// the section — the index rule and the order are one comparison, not two.
#[test]
fn the_name_order_is_halcyons_and_the_index_rule_is_the_pins() {
    let owner = Uuid::from_u128(INV_OWNER);
    let part = Uuid::from_u128(INV_PART);
    let frame = inv_frame(inv_part(part, owner));
    // The LSL order of the seven texture names: "!"(1), "1st"(16), then the
    // two letters at the A place with the shorter first, then zz, ~tilde and
    // the one out-of-table name last.
    let textures = ["!bang", "1st", "a", "A2", "zz", "~tilde", "éaccent"];
    for (index, want) in textures.iter().enumerate() {
        assert_eq!(
            call_on_part(
                &frame,
                SCENE_GET_INVENTORY_NAME,
                part,
                int_args(&[0, index as i32])
            ),
            SceneAnswer::Value(SceneValue::Text(want.as_bytes().to_vec())),
            "texture name {index} is not the LSL order's"
        );
    }
    // Past the end, and negative: the empty string (5426-5430).
    for index in [7, 99, -1] {
        assert_eq!(
            call_on_part(
                &frame,
                SCENE_GET_INVENTORY_NAME,
                part,
                int_args(&[0, index])
            ),
            SceneAnswer::Value(SceneValue::Text(Vec::new())),
            "the index {index} is not the pin's empty answer"
        );
    }
    // INVENTORY_ALL's first and last of the thirteen: "!" and "éaccent".
    assert_eq!(
        call_on_part(&frame, SCENE_GET_INVENTORY_NAME, part, int_args(&[-1, 0])),
        SceneAnswer::Value(SceneValue::Text("!bang".as_bytes().to_vec())),
        "INVENTORY_ALL's first name is not the LSL order's"
    );
    assert_eq!(
        call_on_part(&frame, SCENE_GET_INVENTORY_NAME, part, int_args(&[-1, 12])),
        SceneAnswer::Value(SceneValue::Text("éaccent".as_bytes().to_vec())),
        "INVENTORY_ALL's last name is not the out-of-table one"
    );
    // A type with no items answers the empty string at every index.
    assert_eq!(
        call_on_part(&frame, SCENE_GET_INVENTORY_NAME, part, int_args(&[5, 0])),
        SceneAnswer::Value(SceneValue::Text(Vec::new())),
        "a type with no items answered a name"
    );
}
