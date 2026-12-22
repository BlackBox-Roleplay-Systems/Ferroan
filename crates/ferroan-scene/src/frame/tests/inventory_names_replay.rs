// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

//! Q535's inventory-name recording against the pin:
//! `fixtures/script-oracle/inventory-names.txt`, written by `tools/script-oracle`
//! from a real Phlox engine on the Tranquillity pin, replayed here on the
//! Ferroan frame through the region-start path — the entry the production
//! region start runs and the entry the bridge's part owner serves (D39: the
//! frame owns the scene state, and the script thread blocks for the answer
//! while this frame thread answers its own request loop).
//!
//! The recording holds one section: one prim, the six rows the oracle seeds
//! onto it in a fixed order, and the script's own row last. Every case's answer
//! is the pin's own text, said with `llSay` on channel 0 and bracketed so an
//! empty answer is visible, so a name lookup that folded case, a key read as a
//! name, an id lookup that fell back to a name, a type filter on the wrong
//! column, a permission filter where the pin has none and none where the pin
//! has one, and a list in any order other than the inventory's own all fail the
//! compare byte for byte.
//!
//! The rules the recording cannot carry are tested beside the replay: the gone
//! part's null-host answers, which the harness cannot drive because it cannot
//! rez into a part the scene has dropped, and which D181 gives the frame, and
//! the first-match and empty-name lookups, which the pin's own add path will
//! not seed — it renames a duplicate name and refuses an empty one.
//!
//! `inventory-names.lsl` is the script the recording is of and
//! `inventory-names-cases.txt` the name and expression of every case, from the
//! tool's one case list; the recording's own `script` line ties the two to the
//! said lines, and `inventory-names.sha256` covers the recording.

use super::*;
use crate::region_start::INV_TYPE_LSL;
use ferroan_scripting::{RegionNote, SceneArgs, SessionId};

/// The pin the recording is of (REFERENCES.md, `OpenSim-Tranquillity`).
const NAMES_PIN: &str = "7dbaf74dd6d4c520d31875b7e37a31fade29323a";

/// The longest the replay waits for the frame's say note. The start answer
/// itself is the region start's own wait; the note rides the same channel.
const NAMES_WAIT: Duration = Duration::from_secs(30);

// The fixture's ids, exactly as `tools/script-oracle/Sets/InventoryNames.cs`
// seeds them. The part and its owner are the oracle's shared `Source` and
// `Owner`; the rows and the three owners are the set's own.
const NAMES_PART: u128 = 0x1111;
const NAMES_OWNER: u128 = 0x2222;
const NAMES_SCRIPT_ITEM: u128 = 0x535010;
/// The first row's id, the one that carries hex letters so its upper-cased
/// spelling is a different text (`desc_uppercase_key` reads that row by it).
const NAMES_ZETA: u128 = 0x5350d1;
const NAMES_ALPHA: u128 = 0x535002;
const NAMES_BLANK: u128 = 0x535003;
const NAMES_SPLIT: u128 = 0x535004;
const NAMES_NAMED: u128 = 0x535005;
const NAMES_ONLY_NAME_ID: u128 = 0x535006;
/// A key spelling the sixth row carries as its *name* and no row carries as an
/// id, so neither getter that reads a key falls back to a name for it.
const NAMES_ONLY_NAME_KEY: u128 = 0x5350c7;
/// The frame test's extra row: a second item under the name `zeta`, owned by
/// the other owner, so the first-match reads tell it from a reversed search.
/// The recording cannot carry it — the pin's add path renames a duplicate
/// (SceneObjectPartInventory.cs 1011-1025).
const NAMES_DUP_ZETA: u128 = 0x5350d2;
/// The frame test's extra row: the empty name, which the item-key getter reads
/// as an ordinary name and the two name-or-id getters' guard refuses. The
/// recording cannot carry it — the pin's add path refuses the empty name
/// outright (SceneObjectPartInventory.cs 1074-1076).
const NAMES_EMPTY_NAME: u128 = 0x5350d3;
const NAMES_OTHER_OWNER: u128 = 0x5350b1;
const NAMES_LAST_OWNER: u128 = 0x5350b2;
const NAMES_NAMED_OWNER: u128 = 0x5350b3;

/// `PermissionMask.Copy | Transfer | Modify`, `OsslFullPerm`'s mask
/// (`LSLSystemAPI.cs` 13949-13950), and the Copy-alone mask the pin's own
/// inventory test gives an item whose key must not be handed out
/// (`OsslReadOnlyTests.cs` 71).
const NAMES_FULL_PERMS: u32 =
    ferroan_types::PERM_COPY | ferroan_types::PERM_TRANSFER | ferroan_types::PERM_MODIFY;
const NAMES_COPY_ONLY: u32 = ferroan_types::PERM_COPY;

/// The asset types the rows carry. The numbers are the pin's own LSL inventory
/// constants (`DefaultConstants.cs` 191-202: `INVENTORY_TEXTURE` 0,
/// `INVENTORY_SOUND` 1, `INVENTORY_OBJECT` 6, `INVENTORY_NOTECARD` 7,
/// `INVENTORY_SCRIPT` 10), and the recording proves the seeded `AssetType`
/// members carry them: `osGetInventoryNames(7)` answers exactly the three rows
/// the oracle seeds `AssetType.Notecard`, and 0, 6, 10 and the all-types `-1`
/// answer their own rows and no others. `AssetType` itself is OpenMetaverse's
/// — the `UtopiaSkye.OpenMetaverse.Types` package the pin loads, no `Enums.cs`
/// in its tree — so the numbers are cited from the pin and proved from the
/// recording rather than from a definition. The split row's `inv_type` is the
/// Texture 0 its `Type` 7 is not, which is what tells the two columns apart.
const NAMES_NOTECARD: i32 = 7;
const NAMES_TEXTURE: i32 = 0;
const NAMES_OBJECT: i32 = 6;
/// `AssetType.Sound`, the sixth row's: a type none of the typed lists below
/// asks for, so only the all-types one carries it.
const NAMES_SOUND: i32 = 1;

/// One recorded section: its said bytes, in the recording's case order. The
/// section's own name is checked while the file is parsed, in
/// `names_recording`, so it is not carried here as well.
struct NamesSection {
    says: Vec<Vec<u8>>,
}

/// One stored row, in the shape the oracle's seed builds.
///
/// The seed's nine arguments travel together rather than as nine positional
/// parameters: four of them are small integers of two kinds — the two type
/// codes beside the permission mask — and a call site that transposed two of
/// them would still compile and still seed the wrong row.
struct NamesRow {
    item_id: u128,
    asset_id: u128,
    name: String,
    asset_type: i32,
    inv_type: i32,
    description: &'static str,
    owner: Uuid,
    last_owner: Uuid,
    permissions: u32,
}

fn names_item(row: NamesRow) -> InventoryItem {
    let mut item = crate::xml::blank_item(1);
    item.item_id = Uuid::from_u128(row.item_id);
    item.asset_id = Uuid::from_u128(row.asset_id);
    item.name = row.name;
    item.asset_type = row.asset_type;
    item.inv_type = row.inv_type;
    item.description = row.description.to_owned();
    item.owner_id = row.owner;
    item.last_owner_id = row.last_owner;
    // The pin's six bodies read `CurrentPermissions` and no other column
    // (`OsslFullPerm`, `LSLSystemAPI.cs` 13949-13950), and the oracle seeds
    // the other four with the opposite decision (`Sets/InventoryNames.cs`
    // `SeededRow`), so a handler that read one of them would answer the other
    // way and the compare against the recording would fail. The four are set
    // here exactly as the oracle sets them: the column is proved, not assumed.
    let unread = if row.permissions == NAMES_FULL_PERMS {
        NAMES_COPY_ONLY
    } else {
        NAMES_FULL_PERMS
    };
    item.base_permissions = unread;
    item.current_permissions = row.permissions;
    item.next_permissions = unread;
    item.everyone_permissions = unread;
    item.group_permissions = unread;
    item
}

/// The stored prim: the six seeded rows in the oracle's seeding order, and
/// the script's own row last, named `script1` as the harness names it. The
/// order is the recording's — the pin's walk answers `m_items.Values`, and the
/// two list getters carry it.
fn names_part() -> ObjectPart {
    let mut part = crate::xml::blank_part();
    part.uuid = Uuid::from_u128(NAMES_PART);
    part.owner_id = Uuid::from_u128(NAMES_OWNER);
    let owner = Uuid::from_u128(NAMES_OWNER);
    // The fifth row's name is the first row's id, spelled out: the spelling is
    // not any item's id, so the id lookup for it lands on `zeta` and the name
    // lookup for it lands on this row.
    let key_spelling = Uuid::from_u128(NAMES_ZETA).to_string();
    part.items.push(names_item(NamesRow {
        item_id: NAMES_ZETA,
        asset_id: 0x5350a1,
        name: "zeta".to_owned(),
        asset_type: NAMES_NOTECARD,
        inv_type: NAMES_NOTECARD,
        description: "the zeta card",
        owner,
        last_owner: Uuid::nil(),
        permissions: NAMES_FULL_PERMS,
    }));
    part.items.push(names_item(NamesRow {
        item_id: NAMES_ALPHA,
        asset_id: 0x5350a2,
        name: "Alpha".to_owned(),
        asset_type: NAMES_TEXTURE,
        inv_type: NAMES_TEXTURE,
        description: "alpha texture",
        owner: Uuid::from_u128(NAMES_OTHER_OWNER),
        last_owner: Uuid::from_u128(NAMES_LAST_OWNER),
        permissions: NAMES_COPY_ONLY,
    }));
    part.items.push(names_item(NamesRow {
        item_id: NAMES_BLANK,
        asset_id: 0x5350a3,
        name: "blank".to_owned(),
        asset_type: NAMES_NOTECARD,
        inv_type: NAMES_NOTECARD,
        description: "",
        owner: Uuid::nil(),
        last_owner: Uuid::nil(),
        permissions: NAMES_FULL_PERMS,
    }));
    part.items.push(names_item(NamesRow {
        item_id: NAMES_SPLIT,
        asset_id: 0x5350a4,
        name: "split".to_owned(),
        asset_type: NAMES_NOTECARD,
        inv_type: NAMES_TEXTURE,
        description: "type seven invtype zero",
        owner,
        last_owner: Uuid::nil(),
        permissions: NAMES_FULL_PERMS,
    }));
    part.items.push(names_item(NamesRow {
        item_id: NAMES_NAMED,
        asset_id: 0x5350a5,
        name: key_spelling,
        asset_type: NAMES_OBJECT,
        inv_type: NAMES_OBJECT,
        description: "named as a key",
        owner: Uuid::from_u128(NAMES_NAMED_OWNER),
        last_owner: Uuid::nil(),
        permissions: NAMES_FULL_PERMS,
    }));
    // The sixth row: named after a key spelling no row carries as an id, so
    // neither getter that reads a key falls back to a name for it.
    part.items.push(names_item(NamesRow {
        item_id: NAMES_ONLY_NAME_ID,
        asset_id: 0x5350a6,
        name: Uuid::from_u128(NAMES_ONLY_NAME_KEY).to_string(),
        asset_type: NAMES_SOUND,
        inv_type: NAMES_SOUND,
        description: "a key that is only a name",
        owner,
        last_owner: Uuid::nil(),
        permissions: NAMES_FULL_PERMS,
    }));
    let mut script = names_item(NamesRow {
        item_id: NAMES_SCRIPT_ITEM,
        asset_id: 0,
        name: "script1".to_owned(),
        asset_type: INV_TYPE_LSL,
        inv_type: INV_TYPE_LSL,
        description: "",
        owner,
        last_owner: Uuid::nil(),
        permissions: NAMES_FULL_PERMS,
    });
    script.running = true;
    part.items.push(script);
    part
}

/// A frame holding the one stored prim.
fn names_frame() -> TerrainFrame {
    TerrainFrame::with_objects(
        None,
        Arc::new(vec![ObjectGroup {
            from_item_id: Uuid::nil(),
            rez_parameter: None,
            parts: vec![names_part()],
        }]),
        None,
    )
    .expect("the frame holds one stored prim")
}

/// The recording and its two input files, every tie checked: the digest over
/// the recording, the pin, the engine, the script hash and the shape — one
/// section, one said line per case, an empty queue.
struct NamesRecording {
    script: &'static str,
    cases: Vec<(String, String)>,
    section: NamesSection,
}

fn names_recording() -> NamesRecording {
    let text = include_str!("../../../../../fixtures/script-oracle/inventory-names.txt");
    let digest = include_str!("../../../../../fixtures/script-oracle/inventory-names.sha256");
    assert_eq!(
        names_sha256(text.as_bytes()),
        digest.trim(),
        "the digest does not cover the recording"
    );
    let script = include_str!("../../../../../fixtures/script-oracle/inventory-names.lsl");
    let script_hash = names_sha256(script.as_bytes());
    let cases_text =
        include_str!("../../../../../fixtures/script-oracle/inventory-names-cases.txt");
    let cases: Vec<(String, String)> = cases_text
        .lines()
        .map(|line| {
            let (name, expr) = line
                .split_once('\t')
                .unwrap_or_else(|| panic!("a case line has no tab: {line}"));
            (name.to_owned(), expr.to_owned())
        })
        .collect();
    assert!(!cases.is_empty(), "the case list is empty");

    let mut name: Option<String> = None;
    let mut engine: Option<&str> = None;
    let mut queue: Option<usize> = None;
    let mut says: Vec<Vec<u8>> = Vec::new();
    let mut seen_section = false;
    for line in text.lines() {
        let mut words = line.split(' ');
        match words.next() {
            Some("pin") => {
                assert_eq!(
                    words.next(),
                    Some(NAMES_PIN),
                    "inventory-names.txt is not the recording at the pin"
                );
                assert!(words.next().is_none(), "a pin line has extra words");
            }
            Some("section") => {
                let section = words
                    .next()
                    .unwrap_or_else(|| panic!("a section line has no name"));
                assert!(words.next().is_none(), "a section line has extra words");
                assert!(
                    !seen_section,
                    "the recording holds more than the one section"
                );
                seen_section = true;
                name = Some(section.to_owned());
            }
            Some("engine") => {
                let value = words
                    .next()
                    .unwrap_or_else(|| panic!("an engine line has no name"));
                assert!(words.next().is_none(), "an engine line has extra words");
                engine = Some(value);
            }
            Some("script") => {
                let hash = words
                    .next()
                    .unwrap_or_else(|| panic!("a script line has no hash"));
                assert_eq!(
                    hash, script_hash,
                    "the recording is not of inventory-names.lsl"
                );
                assert!(words.next().is_none(), "a script line has extra words");
            }
            Some("said") => {
                let channel: i32 = words
                    .next()
                    .expect("a said line has no channel")
                    .parse()
                    .expect("the said channel is a number");
                let bytes = names_hex(words.next().expect("a said line has no hex"));
                assert!(words.next().is_none(), "a said line has extra words");
                assert_eq!(channel, 0, "the recording holds a say on channel {channel}");
                says.push(bytes);
            }
            Some("queue") => {
                let count: usize = words
                    .next()
                    .expect("a queue line has no count")
                    .parse()
                    .expect("the queue count is a number");
                assert!(words.next().is_none(), "a queue line has extra words");
                queue = Some(count);
            }
            _ => panic!("unknown line in inventory-names.txt: {line}"),
        }
    }
    assert!(seen_section, "the recording holds no section");
    assert_eq!(
        name.as_deref(),
        Some("prim"),
        "the recording's section is not the prim"
    );
    assert_eq!(
        engine,
        Some("InWorldz.Phlox"),
        "the recording was not made on the pinned Phlox engine (D124)"
    );
    assert_eq!(queue, Some(0), "the run left events in the queue");
    assert_eq!(
        says.len(),
        cases.len(),
        "the recording said {} lines for {} cases",
        says.len(),
        cases.len()
    );
    NamesRecording {
        script,
        cases,
        section: NamesSection { says },
    }
}

/// The region start of the recording's script through the frame: the answer's
/// says and the sink's notes. The start is the production path's — the frame's
/// `StartRegionScript` handler, the script thread's region-start command with
/// the part's owner as the scene context, and the scene calls answered here,
/// on the frame thread, in frame order (D39).
fn start_names_script(frame: &TerrainFrame, source: &str) -> (Vec<HostSay>, Vec<HostSay>) {
    let item = RegionScriptItem {
        item_id: Uuid::from_u128(NAMES_SCRIPT_ITEM),
        part_id: Uuid::from_u128(NAMES_PART),
        asset_id: Uuid::nil(),
    };
    let (tx, rx) = mpsc::channel();
    let sink: RegionSink = Box::new(move |note| {
        let _ = tx.send(note);
    });
    let outcome = frame
        .start_region_script(item, source.as_bytes(), true, sink, shipped_layout())
        .expect("the frame is running")
        .blocking_wait()
        .expect("the start answered");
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
        other => panic!("the recording's script did not start: {other:?}"),
    };
    let notes = match rx.recv_timeout(NAMES_WAIT) {
        Ok(RegionNote::Says(says)) => says,
        Ok(other) => panic!("the sink got {other:?}"),
        Err(error) => panic!("no say note arrived: {error}"),
    };
    (says, notes)
}

/// Every said line against the recording, byte for byte, each one named by its
/// case: the answer, the channel and the order are all the pin's.
fn assert_names_says(
    what: &str,
    cases: &[(String, String)],
    got: &[HostSay],
    recorded: &[Vec<u8>],
) {
    assert_eq!(
        got.len(),
        recorded.len(),
        "the {what} run said {} lines, the pin recorded {}",
        got.len(),
        recorded.len()
    );
    assert_eq!(
        got.len(),
        cases.len(),
        "the {what} run's says do not line up with the case list"
    );
    for (((name, _expr), say), want) in cases.iter().zip(got).zip(recorded) {
        assert_eq!(say.channel, 0, "the case {name} did not say on channel 0");
        assert_eq!(
            &say.message,
            want,
            "case {name}: Ferroan says {:?}, the pin recorded {:?}",
            String::from_utf8_lossy(&say.message),
            String::from_utf8_lossy(want)
        );
    }
}

/// The replay: the pin's six getters over one prim, every case byte for byte.
#[test]
fn the_prim_section_matches_the_phlox_recording() {
    let recording = names_recording();
    let frame = names_frame();
    let (says, notes) = start_names_script(&frame, recording.script);
    assert_names_says("prim", &recording.cases, &says, &recording.section.says);
    assert_names_says(
        "prim sink",
        &recording.cases,
        &notes,
        &recording.section.says,
    );
}

/// One scene call on the frame's request channel — the bridge's own shape —
/// and the answer the frame's loop gave.
fn names_call_answer(frame: &TerrainFrame, call: SceneCall) -> SceneAnswer {
    let (tx, rx) = mpsc::channel();
    frame
        .request(Request::ScriptScene { call, reply: tx })
        .expect("the frame is running");
    rx.recv_timeout(NAMES_WAIT)
        .expect("the frame did not answer")
}

fn names_call(func: i32, args: SceneArgs) -> SceneCall {
    SceneCall {
        func,
        session: SessionId::Item(Uuid::nil()),
        owner: SceneOwner::Part(Uuid::from_u128(NAMES_GONE)),
        item: None,
        args,
    }
}

/// A part uuid no stored part carries.
const NAMES_GONE: u128 = 0xdead;

/// The pin's null-host rule (D181) for all six, which no recording can carry:
/// a scene call whose part is gone answers what the pin's null host answers —
/// the zero key for the two key getters, the empty text for the two text
/// getters and the empty list for the two list getters. The line each one
/// answers from is `LSLSystemAPI.cs` 14232 (`item == null`, reached because
/// `OsslItemByNameOrId` answers null for a null part at 13953), 14239, 14245,
/// 14248, 14253 and 14262 — the last two the explicit
/// `if (m_host == null) return ret;` of the two list getters. The harness
/// cannot drive it: a part derezzed before its script rezzes never runs the
/// script at all. The frame-level proof is the call itself, on the frame's
/// request channel, with an owner no stored part carries — and with the live
/// prim's own rows untouched beside it, so a handler that answered from the
/// wrong part fails here too.
#[test]
fn a_gone_part_answers_the_pins_null_host_for_all_six() {
    let frame = names_frame();
    let zero = SceneValue::Key(Uuid::nil().to_string().into_bytes());
    let empty_text = SceneValue::Text(Vec::new());
    let empty_list = SceneValue::List(Vec::new());

    let cases: [(i32, SceneArgs, SceneValue); 6] = [
        (
            SCENE_OS_GET_INVENTORY_LAST_OWNER,
            SceneArgs {
                texts: vec![b"zeta".to_vec()],
                ..SceneArgs::default()
            },
            zero.clone(),
        ),
        (
            SCENE_OS_GET_INVENTORY_ITEM_KEY,
            SceneArgs {
                texts: vec![b"zeta".to_vec()],
                ..SceneArgs::default()
            },
            zero.clone(),
        ),
        (
            SCENE_OS_GET_INVENTORY_NAME,
            SceneArgs {
                texts: vec![Uuid::from_u128(NAMES_ZETA).to_string().into_bytes()],
                ..SceneArgs::default()
            },
            empty_text.clone(),
        ),
        (
            SCENE_OS_GET_INVENTORY_DESC,
            SceneArgs {
                texts: vec![b"zeta".to_vec()],
                ..SceneArgs::default()
            },
            empty_text.clone(),
        ),
        (
            SCENE_OS_GET_INVENTORY_ITEM_KEYS,
            SceneArgs {
                ints: vec![-1],
                ..SceneArgs::default()
            },
            empty_list.clone(),
        ),
        (
            SCENE_OS_GET_INVENTORY_NAMES,
            SceneArgs {
                ints: vec![-1],
                ..SceneArgs::default()
            },
            empty_list,
        ),
    ];
    for (func, args, want) in cases {
        let answer = names_call_answer(&frame, names_call(func, args));
        assert_eq!(
            answer,
            SceneAnswer::Value(want),
            "the gone part's call {func} is not the pin's null host"
        );
    }

    // The same six through the other owner shape's resolution: a local id no
    // live part carries.
    for (func, args, want) in [
        (
            SCENE_OS_GET_INVENTORY_NAMES,
            SceneArgs {
                ints: vec![-1],
                ..SceneArgs::default()
            },
            SceneValue::List(Vec::new()),
        ),
        (
            SCENE_OS_GET_INVENTORY_LAST_OWNER,
            SceneArgs {
                texts: vec![b"zeta".to_vec()],
                ..SceneArgs::default()
            },
            SceneValue::Key(Uuid::nil().to_string().into_bytes()),
        ),
    ] {
        let answer = names_call_answer(
            &frame,
            SceneCall {
                func,
                session: SessionId::Item(Uuid::nil()),
                owner: SceneOwner::Local(4242),
                item: None,
                args,
            },
        );
        assert_eq!(
            answer,
            SceneAnswer::Value(want),
            "the gone local id's call {func} is not the pin's null host"
        );
    }

    // The live prim still answers its own rows: nothing above touched it.
    let live = names_call_answer(
        &frame,
        SceneCall {
            func: SCENE_OS_GET_INVENTORY_NAMES,
            session: SessionId::Item(Uuid::nil()),
            owner: SceneOwner::Part(Uuid::from_u128(NAMES_PART)),
            item: None,
            args: SceneArgs {
                ints: vec![-1],
                ..SceneArgs::default()
            },
        },
    );
    assert_eq!(
        live,
        SceneAnswer::Value(SceneValue::List(vec![
            ListValue::Text(b"zeta".to_vec()),
            ListValue::Text(b"Alpha".to_vec()),
            ListValue::Text(b"blank".to_vec()),
            ListValue::Text(b"split".to_vec()),
            ListValue::Text(Uuid::from_u128(NAMES_ZETA).to_string().into_bytes()),
            ListValue::Text(
                Uuid::from_u128(NAMES_ONLY_NAME_KEY)
                    .to_string()
                    .into_bytes()
            ),
            ListValue::Text(b"script1".to_vec()),
        ])),
        "the live prim's own name list moved; this is the recording's \
         `names_all_types` case, restated so a reordering handler fails here too"
    );
}

/// The id-beats-name rule and the name-only rule, on the frame's own reads
/// rather than through the recording: the two getters disagree about the same
/// spelling on purpose, and each is the other's wrong answer.
#[test]
fn the_id_and_name_lookups_disagree_on_one_spelling() {
    let frame = names_frame();
    let owner = SceneOwner::Part(Uuid::from_u128(NAMES_PART));
    let key_spelling = Uuid::from_u128(NAMES_ZETA).to_string().into_bytes();

    // `OsslItemByNameOrId` reads the spelling as an id: the row whose *id* it
    // is, not the row whose *name* it is.
    let desc = names_call_answer(
        &frame,
        SceneCall {
            func: SCENE_OS_GET_INVENTORY_DESC,
            session: SessionId::Item(Uuid::nil()),
            owner: SceneOwner::Part(Uuid::from_u128(NAMES_PART)),
            item: None,
            args: SceneArgs {
                texts: vec![key_spelling.clone()],
                ..SceneArgs::default()
            },
        },
    );
    assert_eq!(
        desc,
        SceneAnswer::Value(SceneValue::Text(b"the zeta card".to_vec())),
        "the id lookup did not beat the name"
    );

    // `osGetInventoryItemKey` reads the name alone: the same spelling is the
    // fifth row's name, so it answers that row's id and not zeta's.
    let key = names_call_answer(
        &frame,
        SceneCall {
            func: SCENE_OS_GET_INVENTORY_ITEM_KEY,
            session: SessionId::Item(Uuid::nil()),
            owner,
            item: None,
            args: SceneArgs {
                texts: vec![key_spelling],
                ..SceneArgs::default()
            },
        },
    );
    assert_eq!(
        key,
        SceneAnswer::Value(SceneValue::Key(
            Uuid::from_u128(NAMES_NAMED).to_string().into_bytes()
        )),
        "the name-only getter did not read the name"
    );
}

/// The two name rules the recording cannot carry, on the frame's own reads:
/// the first match wins among two rows under one name, and the empty text is
/// an ordinary name to the item-key getter while the two name-or-id getters'
/// shared guard answers nothing for it. Neither state can be seeded through
/// the pin's own add path: `FindAvailableInventoryName` renames a duplicate to
/// `zeta 1` (SceneObjectPartInventory.cs 1011-1025) and `AddInventoryItem`
/// drops the row when the resolved name is empty (1074-1076), so the generate
/// run's Require guard caught the refusal on 2026-12-14 before any fixture
/// moved. The part here is the recording's own plus the two rows the pin's
/// add path would not seed, and the battery's three mutants for these rules —
/// the reversed searches and the added guard — each redden a named assertion
/// below.
#[test]
fn the_first_match_wins_and_the_empty_name_is_a_real_lookup() {
    let mut part = names_part();
    // A second `zeta`, after the first and owned by the other owner, so the
    // three reads of that name tell the seeded first match from a reversed
    // search.
    part.items.push(names_item(NamesRow {
        item_id: NAMES_DUP_ZETA,
        asset_id: 0x5350a7,
        name: "zeta".to_owned(),
        asset_type: NAMES_SOUND,
        inv_type: NAMES_SOUND,
        description: "the second zeta card",
        owner: Uuid::from_u128(NAMES_OTHER_OWNER),
        last_owner: Uuid::nil(),
        permissions: NAMES_FULL_PERMS,
    }));
    // The empty-named row: the item-key getter's guardless lookup answers it,
    // and the two name-or-id getters' guard answers the miss.
    part.items.push(names_item(NamesRow {
        item_id: NAMES_EMPTY_NAME,
        asset_id: 0x5350a8,
        name: String::new(),
        asset_type: NAMES_SOUND,
        inv_type: NAMES_SOUND,
        description: "the row with no name",
        owner: Uuid::from_u128(NAMES_OWNER),
        last_owner: Uuid::nil(),
        permissions: NAMES_FULL_PERMS,
    }));
    let frame = TerrainFrame::with_objects(
        None,
        Arc::new(vec![ObjectGroup {
            from_item_id: Uuid::nil(),
            rez_parameter: None,
            parts: vec![part],
        }]),
        None,
    )
    .expect("the frame holds one stored prim");
    let owner = SceneOwner::Part(Uuid::from_u128(NAMES_PART));
    let call = |func: i32, text: Vec<u8>| -> SceneAnswer {
        names_call_answer(
            &frame,
            SceneCall {
                func,
                session: SessionId::Item(Uuid::nil()),
                owner,
                item: None,
                args: SceneArgs {
                    texts: vec![text],
                    ..SceneArgs::default()
                },
            },
        )
    };
    // The three reads of `zeta` answer the seeded first: its description, its
    // owner fallback and its key — not the duplicate row's.
    assert_eq!(
        call(SCENE_OS_GET_INVENTORY_DESC, b"zeta".to_vec()),
        SceneAnswer::Value(SceneValue::Text(b"the zeta card".to_vec())),
        "the name read did not answer the first match"
    );
    assert_eq!(
        call(SCENE_OS_GET_INVENTORY_LAST_OWNER, b"zeta".to_vec()),
        SceneAnswer::Value(SceneValue::Key(
            Uuid::from_u128(NAMES_OWNER).to_string().into_bytes()
        )),
        "the owner read did not answer the first match's fallback"
    );
    assert_eq!(
        call(SCENE_OS_GET_INVENTORY_ITEM_KEY, b"zeta".to_vec()),
        SceneAnswer::Value(SceneValue::Key(
            Uuid::from_u128(NAMES_ZETA).to_string().into_bytes()
        )),
        "the key read did not answer the first match"
    );
    // The empty text: the guardless item-key read answers the empty-named
    // row, and the two guarded reads answer the miss.
    assert_eq!(
        call(SCENE_OS_GET_INVENTORY_ITEM_KEY, Vec::new()),
        SceneAnswer::Value(SceneValue::Key(
            Uuid::from_u128(NAMES_EMPTY_NAME).to_string().into_bytes()
        )),
        "the guardless item-key read did not answer the empty-named row"
    );
    assert_eq!(
        call(SCENE_OS_GET_INVENTORY_DESC, Vec::new()),
        SceneAnswer::Value(SceneValue::Text(Vec::new())),
        "the guarded desc read answered the empty-named row"
    );
    assert_eq!(
        call(SCENE_OS_GET_INVENTORY_LAST_OWNER, Vec::new()),
        SceneAnswer::Value(SceneValue::Key(Uuid::nil().to_string().into_bytes())),
        "the guarded owner read answered the empty-named row"
    );
}

fn names_hex(text: &str) -> Vec<u8> {
    assert!(
        text.len().is_multiple_of(2),
        "the hex in the recording has a half byte"
    );
    (0..text.len() / 2)
        .map(|i| u8::from_str_radix(&text[2 * i..2 * i + 2], 16).expect("the hex is hex"))
        .collect()
}

fn names_sha256(bytes: &[u8]) -> String {
    use sha2::{Digest, Sha256};
    Sha256::digest(bytes)
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect()
}
