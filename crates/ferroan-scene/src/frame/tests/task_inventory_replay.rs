// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

//! Q856's (P5.103) task-inventory replay: the seven `inventory_cases`
//! `fixtures/xfer/observations.json` recorded from the pin's own
//! `SceneObjectPartInventory.RequestInventoryFile` (1521-1680) over an
//! `InventoryStringBuilder` (1711-1771), `Scene.RequestTaskInventory`
//! (`Scene.Inventory.cs` 1882-1890), `PermissionsModule.CanEditObjectInventory`
//! (1390-1403) and `LLClientView.SendTaskInventory` (2971-2988), at the
//! revision Pin10 names.
//!
//! The eight replay cases hold nothing the recording does not: they drive
//! [`request_inventory_file`] — the builder with the part, the client and the
//! download engine taken out of it — and compare the serial, the name, the
//! registered bytes and the five cache fields against what the pin's own object
//! left behind. The seven after the separator below are not fixture expectations
//! and each says so at its own head, because the recording was made from one prim
//! on the ground with a canonical creator, an explicit serial, one small item and
//! a viewer the scene's bypass already granted, and cannot carry a worn group, an
//! unset serial, a foreign creator string, an oversized stored name or a full
//! registry.
//!
//! The two `*_partial_perms` cases are the two that carry the permission masks
//! the helpers' default cannot: every other case leaves all five at
//! `FULL_MASK_PERMISSIONS_GENERAL` (`TaskInventoryItem.cs` 40, 118-122), so one
//! figure sits on the five lines 1594-1598 write and a builder that read
//! `BasePermissions` onto the `owner_mask` line would match all of them, while
//! these two give the five distinct figures permuted between the cases. They
//! part company on the one line the switch at 1624-1637 writes as well: both
//! carry `PermissionMask.Modify` (0x04000, `Util.cs`) on `CurrentPermissions`
//! and neither carries `Copy` (0x08000) with it, so the notecard's arm at 1627 —
//! either bit — exposes the asset id and the LSL arm's at 1628-1629 — both bits —
//! zeroes it under a gate that is still open, which is a reading
//! `task_inventory_deny_assets` cannot carry because there the zero comes from
//! 1641-1642 with the switch never reached.
//!
//! The door cases build the recorded prim into a hand-built scene, seat a
//! viewer, post [`Inbound::RequestTaskInventory`] the way the circuit's arm
//! reaches it, and compare the [`AvatarPacket::ReplyTaskInventory`] on the
//! viewer's feed and the file the region's download engine holds against the
//! same recording. Two of them build a group the recording cannot carry — a
//! second part beside the recorded prim, and a stored name past the file bound —
//! and each says at its own head which of the two paths it reaches: the group's
//! members read for their permission columns, and the bound charged before
//! anything is registered.
//!
//! The wire itself is not here. The reply's twenty-nine-byte header, the
//! one-byte name length and the reliable-and-not-zero-coded choice are the
//! circuit's, and `crates/ferroan-client/src/circuit_tests.rs` compares those
//! against the datagram the recording holds; the inbound 46 bytes the pin's
//! OpenMetaverse package serialised, with the local id 720001 inside them, are
//! decoded there too. So this file's [`Prim`] declares no `local_id` and its
//! [`Step`] no `request`, and what it owns is everything those bytes are built
//! from.
//!
//! Two figures the recording names are inputs rather than answers, and both are
//! recorded as inputs. `prim.inventory_serial` is `m_inventorySerial` (62), the
//! one number of the part 1529 and 1543-1547 read; `state.serial` reads the same
//! field back after the call, and the two are compared so a builder that wrote
//! the part's serial would show. The gate's two readings are recorded beside
//! them because the pin's oracle could not seat a permissions module: six of the
//! seven get `include_assets` true from the façade `Scene.Permissions.cs`
//! (512-524), which answers for everyone when no module is installed, and the
//! seventh — `task_inventory_deny_assets` — subscribes a veto that answers
//! false. Ferroan's own gate is a real check —
//! `can_edit_object_inventory`, which is `ObjectAction::EditById` — so the door
//! cases below reach the same two readings through it rather than through the
//! recorded pair: the stored scene's bypass starts on (`stored_scene.rs` 3276),
//! which is the reading the no-module façade gives, and the refusal case turns
//! it off and seats a stranger the part's zero masks refuse.
//!
//! The name is the one figure no recording can carry. 1671 builds
//! `inventory_<UUID.Random()>.tmp`, so the pin's own file has a fresh random key
//! every run and the oracle normalises it to the nil UUID, reporting
//! `name_random` for what it did. The replay checks the shape instead of the
//! value: a version 4 UUID between the prefix and the suffix, which is what
//! `name_random` says the pin's was. [docs/found/Q856.md] records what that
//! leaves open.

use super::*;

use crate::frame::scene_task_inventory_file::{InventoryFileCache, request_inventory_file};
use crate::objects::item_copies;
use ferroan_protocol::msgs;

/// The revision the recording was made at, and the only one
/// [REFERENCES.md](../../../../../REFERENCES.md) names for this row.
const PIN10: &str = "7dbaf74dd6d4c520d31875b7e37a31fade29323a";

/// The viewer the door cases seat. It collides with nothing the other frame
/// replays use.
const AGENT: Uuid = Uuid::from_u128(0x856a_0000_0000_0000_0000_0000_0000_0001);

/// The stranger the refusal case seats: not the owner, not an administrator and
/// in no group the part names, so every mask the part carries refuses it.
const STRANGER: Uuid = Uuid::from_u128(0x856a_0000_0000_0000_0000_0000_0000_0002);

/// A cull setting with the viewer cache off, as the attach scene's is: the cases
/// below read the scene's own state and not a terse update.
fn interest() -> crate::culling::CullSettings {
    crate::culling::settings(false, false, 5000.0, 32.0)
}

// The fixture types. Only the fields these runs read are declared; the rig's
// `tool`, `sources`, `agent`, `session`, `pattern`, `cases`, each case's `why`,
// `prim.local_id` and `step.request` describe the oracle's own world, the
// reasoning beside the numbers and the inbound wire, and `serde_json` skips what
// a struct does not declare.

#[derive(serde::Deserialize)]
struct Fixture {
    revision: String,
    inventory_cases: Vec<Case>,
}

#[derive(serde::Deserialize)]
struct Case {
    name: String,
    prim: Prim,
    gate: Gate,
    steps: Vec<Step>,
}

#[derive(serde::Deserialize)]
struct Prim {
    uuid: String,
    inventory_serial: u32,
    items: Vec<Item>,
}

#[derive(serde::Deserialize)]
struct Gate {
    is_vgod: bool,
    include_assets: bool,
}

#[derive(serde::Deserialize)]
struct Step {
    reply: Vec<Reply>,
    state: State,
}

#[derive(serde::Deserialize)]
struct Reply {
    task_id: String,
    task_id_is_part_uuid: bool,
    serial: i16,
    name_len: usize,
    name: String,
    name_random: bool,
    name_repeats: bool,
    head: String,
    datagram_len: usize,
}

#[derive(serde::Deserialize)]
struct State {
    /// `m_inventorySerial` read back after the call (62), the same figure
    /// `prim.inventory_serial` carries before it.
    serial: u32,
    file_name: String,
    name_random: bool,
    file_name_bytes_len: usize,
    file_name_bytes: String,
    file_name_serial: u32,
    privileged: i32,
    data_len: usize,
    files: Vec<File>,
}

#[derive(serde::Deserialize)]
struct File {
    name: String,
    name_random: bool,
    refs: u32,
    data_len: usize,
    text: String,
}

#[derive(serde::Deserialize)]
struct Item {
    item_id: String,
    asset_id: String,
    name: String,
    description: String,
    /// The `type` line's source, `TaskInventoryItem.Type` — the asset type, not
    /// the inventory type, and the two are separate columns here.
    #[serde(rename = "type")]
    asset_type: i32,
    inv_type: i32,
    flags: u32,
    base_permissions: u32,
    current_permissions: u32,
    group_permissions: u32,
    everyone_permissions: u32,
    next_permissions: u32,
    creator_id: String,
    last_owner_id: String,
    group_id: String,
    owner_id: String,
    creation_date: u32,
}

/// The recording, and the pin it was made at.
fn fixture() -> Fixture {
    let fixture: Fixture = serde_json::from_str(include_str!(
        "../../../../../fixtures/xfer/observations.json"
    ))
    .expect("the xfer fixture parses");
    assert_eq!(
        fixture.revision, PIN10,
        "the recording is from the pin docs/REFERENCES.md names"
    );
    assert!(
        !fixture.inventory_cases.is_empty(),
        "the recording carries the task-inventory cases"
    );
    fixture
}

/// The recorded case `name` picks, panicking when the recording does not carry
/// it. Fourteen of the fifteen tests read it and one does not: the recorded-file
/// test walks `fixture.inventory_cases` itself rather than one case of it. Every
/// other test takes `task_inventory_notecard`, the prim the recording asks about
/// twice, except the refusal test, which reads that case and
/// `task_inventory_deny_assets` beside it to compare the two asset-id arms. The
/// seven after the file's separator read it for its prim rather than for a
/// figure: each replaces the serial, the owner, the group, the masks, a stored
/// name, a description or a creator string, and none asserts a number the
/// recording does not carry.
fn notecard_case<'a>(fixture: &'a Fixture, name: &str) -> &'a Case {
    fixture
        .inventory_cases
        .iter()
        .find(|case| case.name == name)
        .unwrap_or_else(|| panic!("the recording carries {name}"))
}

fn uuid(text: &str) -> Uuid {
    Uuid::parse_str(text).unwrap_or_else(|err| panic!("the fixture's uuid {text} parses: {err}"))
}

fn hex(bytes: &[u8]) -> String {
    bytes
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect::<String>()
}

/// The recorded items in the order the case added them, which is the order the
/// file's blocks come out in: the pin enumerates its own
/// `Dictionary<UUID, TaskInventoryItem>` and Ferroan keeps the stored order
/// ([docs/found/Q856.md](../../../../../docs/found/Q856.md) records the
/// difference). Every field the builder reads is set from the recording; the
/// fields it does not read — the two parents, the experience id, the script's
/// running flag and Q476's grant — stay at [`crate::xml::blank_item`]'s
/// defaults, as they do on the pin's own item.
fn recorded_items(items: &[Item]) -> Vec<crate::InventoryItem> {
    items
        .iter()
        .map(|item| {
            let mut out = crate::xml::blank_item(0);
            out.item_id = uuid(&item.item_id);
            out.asset_id = uuid(&item.asset_id);
            out.name = item.name.clone();
            out.description = item.description.clone();
            out.asset_type = item.asset_type;
            out.inv_type = item.inv_type;
            out.flags = item.flags;
            out.base_permissions = item.base_permissions;
            out.current_permissions = item.current_permissions;
            out.group_permissions = item.group_permissions;
            out.everyone_permissions = item.everyone_permissions;
            out.next_permissions = item.next_permissions;
            out.creator_id = item.creator_id.clone();
            out.last_owner_id = uuid(&item.last_owner_id);
            out.group_id = uuid(&item.group_id);
            out.owner_id = uuid(&item.owner_id);
            out.creation_date = item.creation_date;
            out
        })
        .collect()
}

/// Lower-case hexadecimal back to bytes, for the two ranges the recording holds
/// as hex: the task id's sixteen and the head's twenty-nine.
fn hex_to_bytes(text: &str) -> Vec<u8> {
    assert!(
        text.len().is_multiple_of(2),
        "the recorded hex {text} is a whole number of bytes"
    );
    (0..text.len() / 2)
        .map(|index| {
            u8::from_str_radix(&text[index * 2..index * 2 + 2], 16)
                .unwrap_or_else(|err| panic!("the recorded hex {text} is hexadecimal: {err}"))
        })
        .collect()
}

/// The key 1671's `format!` puts between `inventory_` and `.tmp`, read back out
/// of the name, and whether 1672's terminator is on the end. The recording's own
/// key is random per run and the oracle normalises it to the nil UUID, so the key
/// is what [`Reply::name_random`] speaks about, the shape is what both sides can
/// be held to, and neither side's key can be compared with the other's.
fn name_key(case: &str, name: &str) -> (Uuid, bool) {
    let (rest, terminated) = match name.strip_suffix('\0') {
        Some(rest) => (rest, true),
        None => (name, false),
    };
    let middle = rest
        .strip_prefix("inventory_")
        .and_then(|rest| rest.strip_suffix(".tmp"))
        .unwrap_or_else(|| panic!("{case}: the name {name} is `inventory_<uuid>.tmp`"));
    let key = Uuid::parse_str(middle)
        .unwrap_or_else(|err| panic!("{case}: the name's key {middle} is a UUID: {err}"));
    (key, terminated)
}

/// The name's transport bytes: the string 1672 hands to `Utils.StringToBytes`
/// plus the zero that helper appends, or nothing at all for an answer that
/// carried no file. The recording's `name` field is that same string with the
/// terminator stripped and its key normalised to the nil UUID, so a name is
/// compared through this and not byte for byte.
fn transport_of(name: &str) -> Vec<u8> {
    if name.is_empty() {
        Vec::new()
    } else {
        [name.as_bytes(), &[0]].concat()
    }
}

/// The reply packets a feed holds, in queue order.
fn replies(feed: &ViewerFeed) -> Vec<msgs::ReplyTaskInventory> {
    feed.take_avatar_packets(usize::MAX)
        .into_iter()
        .filter_map(|packet| match packet {
            AvatarPacket::ReplyTaskInventory(packet) => Some(*packet),
            _ => None,
        })
        .collect()
}

/// The replay cases: every step of every recorded case, the builder driven with
/// the case's own inputs and the cache its previous step left, and the whole of
/// what the pin's object held afterwards compared.
#[test]
fn the_recorded_file_is_what_the_builder_produces() {
    let fixture = fixture();
    for case in &fixture.inventory_cases {
        let part_uuid = uuid(&case.prim.uuid);
        let items = recorded_items(&case.prim.items);

        // The cache a part that has never been asked carries: all five fields at
        // their defaults, which is what puts the first request on the rebuild
        // path at 1572.
        let mut cache: Option<InventoryFileCache> = None;
        let mut previous_name: Option<String> = None;

        for (index, step) in case.steps.iter().enumerate() {
            let at = format!("{} step {index}", case.name);
            let state = &step.state;
            let reply = step.reply.first().unwrap_or_else(|| {
                panic!("{at}: the pin's handler sent one reply and the recording holds none")
            });

            // 1529 and 1543-1547 read the part's own serial. The recording names
            // it twice, before and after, and the two agree.
            assert_eq!(
                case.prim.inventory_serial, state.serial,
                "{at}: `m_inventorySerial` is the input and the field the call leaves"
            );

            let requested = request_inventory_file(
                part_uuid,
                Some(case.prim.inventory_serial),
                &items,
                cache.as_ref(),
                case.gate.is_vgod,
                case.gate.include_assets,
            );

            // 1532, 1539, 1575, 1674 and 1678: the three arguments
            // `SendTaskInventory` takes. The reply's serial is the shadow 1543-1547
            // last set and the reply's name is `m_inventoryFileNameBytes` (1672),
            // terminator and all.
            assert_eq!(
                requested.serial, reply.serial,
                "{at}: the serial the reply carries"
            );
            assert_eq!(
                requested.file_name.len(),
                reply.name_len,
                "{at}: 2981 puts the name field's byte count in the packet"
            );
            assert_eq!(
                reply.name_len, state.file_name_bytes_len,
                "{at}: the packet's name length and the field's own byte count are one figure"
            );
            assert_eq!(
                reply.name.len(),
                reply.name_len,
                "{at}: the recorded name field is those same bytes with its key normalised"
            );
            assert_eq!(
                reply.datagram_len,
                29 + reply.name_len,
                "{at}: 2983 copies from 29, so the datagram is the header plus the name"
            );

            // The name itself cannot be compared with the recording's: 1671's key
            // is `UUID.Random()`, fresh on every run, and the oracle substitutes the
            // nil UUID and flags it with `name_random`. What both sides can be held
            // to is the length, the shape and the terminator.
            if state.file_name.is_empty() {
                assert!(
                    requested.file_name.is_empty() && reply.name.is_empty(),
                    "{at}: a case with no file carries no name on either side"
                );
                assert!(
                    !reply.name_random,
                    "{at}: a case with no file has no key to normalise"
                );
            } else {
                let ours = String::from_utf8(requested.file_name.clone())
                    .unwrap_or_else(|err| panic!("{at}: the name's bytes are UTF-8: {err}"));
                let (our_key, our_terminated) = name_key(&at, &ours);
                let (their_key, their_terminated) = name_key(&at, &reply.name);
                assert!(
                    our_terminated,
                    "{at}: 1672's `Utils.StringToBytes` appends a zero to a name it was given"
                );
                assert_eq!(
                    our_terminated, their_terminated,
                    "{at}: the terminator is on both sides or on neither"
                );
                assert_eq!(
                    our_key.get_version_num(),
                    4,
                    "{at}: the engine's key is version 4, as 1671's `UUID.Random()` makes one"
                );
                assert!(
                    reply.name_random,
                    "{at}: a case that built a file was normalised because its key was random"
                );
                assert_eq!(
                    their_key,
                    Uuid::nil(),
                    "{at}: the recording's key is the nil UUID the oracle substituted"
                );
                assert_eq!(
                    ours.len(),
                    state.file_name.len() + 1,
                    "{at}: the same string the recording holds in `m_inventoryFileName`, and the \
                     zero 1672 appended"
                );
            }

            // 2979-2981: the three figures in the packet's first twenty-nine bytes.
            // The recording holds the task id as hex rather than as a canonical
            // string, so it is compared as the bytes `uuid.ToBytes` wrote.
            assert!(
                reply.task_id_is_part_uuid,
                "{at}: the recording's own check that the sixteen bytes at 10 are the part's"
            );
            assert_eq!(
                hex(part_uuid.as_bytes()),
                reply.task_id,
                "{at}: the task id is the part in the wire order 2979's `uuid.ToBytes` wrote"
            );
            let head = hex_to_bytes(&reply.head);
            assert_eq!(
                head.len(),
                29,
                "{at}: the head is everything before the name"
            );
            assert_eq!(
                &head[10..26],
                part_uuid.as_bytes(),
                "{at}: 2979 wrote the task id at 10"
            );
            assert_eq!(
                i16::from_le_bytes([head[26], head[27]]),
                reply.serial,
                "{at}: 2980 wrote the serial at 26"
            );
            assert_eq!(
                head[28] as usize, reply.name_len,
                "{at}: 2981 wrote the name's byte count at 28"
            );

            // 1574 and 1673: `xferManager.AddNewFile`, which the pin calls on the
            // cached path and on a rebuild that produced bytes, and not at all
            // when it answered one of the two "no inventory" arms or a build that
            // came out empty.
            match (&requested.registered, state.files.first()) {
                (None, None) => {}
                (Some(_), None) => {
                    panic!(
                        "{}: a file was registered and the engine's table is empty",
                        case.name
                    )
                }
                (None, Some(_)) => panic!(
                    "{}: the engine holds a file and the builder registered none",
                    case.name
                ),
                (Some((name, data)), Some(file)) => {
                    // The registered name is the string 1671 built, before 1672
                    // turned it into transport bytes, and its key is a fresh random
                    // one — so it is compared with the recording's normalised name
                    // by length and shape and not by value.
                    let (our_key, our_terminated) = name_key(&at, name);
                    assert!(
                        !our_terminated,
                        "{at}: what `AddNewFile` was given is the name without 1672's zero"
                    );
                    assert_eq!(
                        our_key.get_version_num(),
                        4,
                        "{at}: the registered name's key is version 4"
                    );
                    assert_eq!(
                        name.len(),
                        file.name.len(),
                        "{at}: the engine's name and the recording's are the same length"
                    );
                    assert_eq!(
                        name_key(&at, &file.name).0,
                        Uuid::nil(),
                        "{at}: the engine's name is the nil key the oracle substituted"
                    );
                    // The decoded comparison comes first and the byte one second.
                    // Both say the same thing when they pass, but when one fails the
                    // decoded form is the readable of the two: a byte comparison
                    // reports 817 numbers and the line that differed has to be found
                    // by eye, where the two texts show the `owner_mask` or the
                    // `asset_id` that moved. The text the recording holds is UTF-8
                    // decoded, so a builder that wrote anything the decode would
                    // replace shows here rather than as a length mismatch.
                    assert_eq!(
                        String::from_utf8(data.clone()),
                        Ok(file.text.clone()),
                        "{at}: the registered bytes, which are the text the viewer downloads"
                    );
                    assert_eq!(
                        data.as_slice(),
                        file.text.as_bytes(),
                        "{at}: the registered bytes, byte for byte and terminator included"
                    );
                    assert_eq!(
                        data.len(),
                        file.data_len,
                        "{at}: the engine's own byte count"
                    );
                    assert_eq!(
                        data.len(),
                        state.data_len,
                        "{at}: `m_inventoryFileData` holds what was registered"
                    );
                }
            }

            // 1545, 1565-1566, 1580, 1671-1672: the five cache fields.
            let kept = &requested.cache;
            assert_eq!(
                kept.file_name.len(),
                state.file_name.len(),
                "{at}: `m_inventoryFileName`, the string the field holds"
            );
            if state.file_name.is_empty() {
                assert!(
                    kept.file_name.is_empty(),
                    "{at}: `m_inventoryFileName` holds nothing when the answer carried no file"
                );
            } else {
                let (key, terminated) = name_key(&at, &kept.file_name);
                assert!(
                    !terminated,
                    "{at}: `m_inventoryFileName` is the string, before 1672 terminated it"
                );
                assert_eq!(
                    key.get_version_num(),
                    4,
                    "{at}: the field's name carries 1671's version 4 key"
                );
            }
            assert_eq!(
                kept.file_name_serial, state.file_name_serial,
                "{at}: `m_inventoryFileNameSerial`, the shadow 1545 wrote"
            );
            assert_eq!(
                kept.privileged, state.privileged,
                "{at}: `m_inventoryPrivileged` — 3 for a viewer-god, 1 for an editor and 0 for \
                 neither"
            );
            assert_eq!(
                kept.data.len(),
                state.data_len,
                "{at}: `m_inventoryFileData`'s length"
            );
            assert_eq!(
                kept.file_name_bytes,
                transport_of(&kept.file_name),
                "{at}: `m_inventoryFileNameBytes` is the field's own string plus 1672's zero"
            );
            assert_eq!(
                kept.file_name_bytes.len(),
                state.file_name_bytes_len,
                "{at}: `m_inventoryFileNameBytes`'s length, the string's plus 1672's terminator"
            );
            assert_eq!(
                hex_to_bytes(&state.file_name_bytes),
                transport_of(&state.file_name)[..state.file_name.len()],
                "{at}: the recording's two name fields agree, its `file_name_bytes` being the hex \
                 of the string with the terminator left out"
            );
            assert_eq!(
                state.name_random,
                state.files.first().is_some_and(|file| file.name_random),
                "{at}: the field's name and the engine's were normalised the same way"
            );

            // 1572-1578: the cached path answers the same name and the same
            // bytes, which is what raises the engine's reference count rather
            // than registering a second file. The recording says so with
            // `name_repeats` and with `refs` going from 1 to 2.
            if let Some(previous) = previous_name.as_ref() {
                assert_eq!(
                    reply.name_repeats,
                    requested
                        .registered
                        .as_ref()
                        .is_some_and(|(name, _)| name == previous),
                    "{at}: `name_repeats` is whether this answer carried the name before it"
                );
            }
            previous_name = requested.registered.as_ref().map(|(name, _)| name.clone());

            cache = Some(requested.cache);
        }

        // A prim with nothing stored in it answers the empty reply and registers
        // nothing, and the recording says so on every step of it.
        if case.prim.items.is_empty() {
            assert!(
                case.steps.iter().all(|step| step.state.files.is_empty()),
                "{}: a prim with nothing stored in it registers nothing",
                case.name
            );
        }
    }
}

/// The second request of the notecard case, the only one the recording asks
/// twice: the cached path at 1572-1578, answered from the fields the first
/// request left and re-registering the *same* name, which is what the engine's
/// `AddNewFile` turns into a second reference (162) rather than a second file.
#[test]
fn the_cached_answer_carries_the_name_and_bytes_the_first_request_registered() {
    let fixture = fixture();
    let case = notecard_case(&fixture, "task_inventory_notecard");
    assert!(
        case.steps.len() > 1,
        "the recording asks the notecard prim twice"
    );

    let part_uuid = uuid(&case.prim.uuid);
    let items = recorded_items(&case.prim.items);
    let first = request_inventory_file(
        part_uuid,
        Some(case.prim.inventory_serial),
        &items,
        None,
        case.gate.is_vgod,
        case.gate.include_assets,
    );
    let second = request_inventory_file(
        part_uuid,
        Some(case.prim.inventory_serial),
        &items,
        Some(&first.cache),
        case.gate.is_vgod,
        case.gate.include_assets,
    );

    let (first_name, first_data) = first
        .registered
        .unwrap_or_else(|| panic!("the first request registered a file"));
    let (second_name, second_data) = second
        .registered
        .unwrap_or_else(|| panic!("the cached path registers too"));
    assert_eq!(
        second_name, first_name,
        "1673's `AddNewFile` on a name already registered replaces the data under it, so the \
         name is the first request's"
    );
    assert_eq!(
        second_data, first_data,
        "the cached bytes are re-registered unchanged"
    );
    assert_eq!(
        second.serial, first.serial,
        "the shadow 1545 wrote on the first request and found unchanged on the second"
    );
    assert_eq!(
        second.cache.file_name_serial, case.steps[1].state.file_name_serial,
        "the recording's second step left the same shadow"
    );
    assert_eq!(
        second.cache.data.len(),
        case.steps[1].state.data_len,
        "the recording's second step held the same bytes"
    );
    assert_eq!(
        second.cache.privileged, case.steps[1].state.privileged,
        "the recording's second step held the same privileged mask"
    );
    assert_eq!(
        case.steps[1].state.files[0].refs,
        case.steps[0].state.files[0].refs + 1,
        "the recording: a re-registration raises the reference count by one"
    );
    assert!(
        case.steps[1].reply[0].name_repeats,
        "the recording's second answer repeated the first answer's name"
    );
}

/// The recorded prim as a stored group: the part's UUID, the serial 1529 and
/// 1543-1547 read, and the items in the order the case added them. The masks and
/// the owner stay at [`crate::xml::blank_part`]'s defaults — zero and nil —
/// which is what makes the refusal case's stranger a stranger; the granting cases
/// reach their reading through the scene's bypass and not through these masks.
fn task_inventory_group(case: &Case) -> crate::ObjectGroup {
    let mut root = crate::xml::blank_part();
    root.uuid = uuid(&case.prim.uuid);
    root.name = format!(
        "{} box",
        case.name
            .strip_prefix("task_inventory_")
            .unwrap_or(&case.name)
    );
    root.inventory_serial = Some(case.prim.inventory_serial);
    root.items = recorded_items(&case.prim.items);
    crate::ObjectGroup {
        from_item_id: Uuid::nil(),
        rez_parameter: None,
        parts: vec![root],
    }
}

/// The scene the door cases open: the recorded group admitted and one viewer
/// seated, with the local id resolved through the store rather than assumed —
/// the hand-built scene's allocator names it, and the oracle's own seed named
/// 720001, so a case that guessed either would be reading the allocator.
fn task_inventory_scene(case: &Case, agent: Uuid) -> (Scene, Arc<ViewerFeed>, u32) {
    let mut scene = object_scene(vec![task_inventory_group(case)], interest());
    let local_id = scene
        .objects
        .root_of_uuid(uuid(&case.prim.uuid))
        .expect("the recorded group is admitted");
    let feed = open_stored_viewer(&mut scene, agent);
    (scene, feed, local_id)
}

/// The door, on a hand-built scene: the recorded prim admitted with its recorded
/// items and serial, a viewer seated, and [`Inbound::RequestTaskInventory`]
/// posted the way the circuit's `SceneCall::RequestTaskInventory` arm reaches it.
/// What comes back is the `ReplyTaskInventory` on the viewer's own feed and the
/// file the region's download engine holds, and both are compared against the
/// recording.
///
/// The gate is Ferroan's own here and not the recorded pair, for the reason the
/// module doc gives: the stored scene's bypass starts on, which is the reading
/// the pin's no-permissions-module façade answers, so `include_assets` comes out
/// true and the text is the recording's `task_inventory_notecard` text byte for
/// byte.
#[test]
fn the_post_answers_with_the_recorded_reply_and_registers_the_recorded_file() {
    let fixture = fixture();
    let case = notecard_case(&fixture, "task_inventory_notecard");
    let step = &case.steps[0];
    let reply = &step.reply[0];

    let (mut scene, feed, local_id) = task_inventory_scene(case, AGENT);

    apply_inbound(
        Inbound::RequestTaskInventory {
            agent: AGENT,
            local_id,
        },
        &mut scene,
        None,
    );

    let seen = replies(&feed);
    assert_eq!(
        seen.len(),
        1,
        "1532, 1539, 1575, 1674 and 1678 send exactly one answer"
    );
    let packet = &seen[0];
    assert_eq!(
        packet.inventory_data.task_id,
        uuid(&case.prim.uuid),
        "1575's task id is the part's UUID"
    );
    assert_eq!(
        packet.inventory_data.serial, reply.serial,
        "the serial the recording's reply carries"
    );
    // The name's key is random per run and the oracle normalises it to the nil
    // UUID, so the answer is held to its length, its shape and its terminator and
    // not to the recording's key.
    let transport =
        String::from_utf8(packet.inventory_data.filename.clone()).expect("the name is UTF-8");
    let (key, terminated) = name_key(&case.name, &transport);
    assert!(
        terminated,
        "1672's `Utils.StringToBytes` appended the zero the reply's byte count includes"
    );
    assert_eq!(
        key.get_version_num(),
        4,
        "1671's `UUID.Random()` makes a version 4 key"
    );
    assert_eq!(
        transport.len(),
        reply.name_len,
        "the byte count 2981 put in the packet"
    );
    assert_eq!(
        transport.len(),
        step.state.file_name.len() + 1,
        "the same length as the string the recording holds in `m_inventoryFileName`"
    );
    assert_eq!(
        name_key(&case.name, &reply.name),
        (Uuid::nil(), true),
        "the recording's name is the nil key the oracle substituted, terminator included"
    );

    // 1574 and 1673: the registration, which is what the viewer's own
    // `RequestXfer` — the one this reply prompts — finds.
    let files = scene.xfer.files_readout();
    assert_eq!(files.len(), 1, "one file registered per request");
    let file = &files[0];
    assert_eq!(
        file.name,
        transport.trim_end_matches('\0'),
        "the engine's key is the reply's name without 1672's terminator"
    );
    assert_eq!(
        file.refs, step.state.files[0].refs,
        "a new name registers with one reference"
    );
    assert_eq!(
        file.data_len, step.state.files[0].data_len,
        "the engine holds the recording's byte count"
    );
    assert_eq!(
        file.data_len, step.state.data_len,
        "the part's own cache holds what was registered"
    );

    // The cache the part keeps, which is what the next request answers from.
    let kept = scene
        .task_inventory_files
        .get(&uuid(&case.prim.uuid))
        .expect("the part's file cache is kept");
    assert_eq!(
        kept.privileged, step.state.privileged,
        "the gate's reading is kept"
    );
    assert_eq!(
        kept.file_name_serial, step.state.file_name_serial,
        "the shadow 1545 wrote is kept"
    );
    assert_eq!(kept.data.len(), step.state.data_len, "the bytes are kept");
    assert_eq!(
        kept.file_name.len(),
        step.state.file_name.len(),
        "the name is kept"
    );
    assert_eq!(
        name_key(&case.name, &kept.file_name),
        (key, false),
        "the part keeps the name it answered with, and the string rather than the bytes"
    );
    assert_eq!(
        kept.data,
        step.state.files[0].text.as_bytes(),
        "the whole text the pin's engine held, byte for byte"
    );
}

/// The same door asked twice, which is the recording's notecard case's second
/// step: the cached path at 1572-1578 re-registers the name it already holds and
/// the engine's reference count goes from 1 to 2 (162), while the answer carries
/// the same serial and the same name.
#[test]
fn a_second_post_re_registers_the_same_file_and_raises_its_references() {
    let fixture = fixture();
    let case = notecard_case(&fixture, "task_inventory_notecard");
    let second = &case.steps[1];

    let (mut scene, feed, local_id) = task_inventory_scene(case, AGENT);
    let post = |scene: &mut Scene| {
        apply_inbound(
            Inbound::RequestTaskInventory {
                agent: AGENT,
                local_id,
            },
            scene,
            None,
        );
        replies(&feed)
            .pop()
            .expect("the post answered with one reply")
    };

    let first = post(&mut scene);
    let files = scene.xfer.files_readout();
    assert_eq!(files.len(), 1, "the first registration is one file");
    assert_eq!(files[0].refs, 1, "and it holds one reference");

    let second_packet = post(&mut scene);
    assert_eq!(
        second_packet.inventory_data.serial, second.reply[0].serial,
        "the cached answer carries the serial it already sent"
    );
    assert_eq!(
        second_packet.inventory_data.filename, first.inventory_data.filename,
        "the cached answer carries the same name, which is what `name_repeats` records"
    );
    assert!(
        second.reply[0].name_repeats,
        "the recording's second answer repeated the first answer's name"
    );
    let files = scene.xfer.files_readout();
    assert_eq!(
        files.len(),
        1,
        "the second registration is not a second file"
    );
    assert_eq!(
        files[0].refs, second.state.files[0].refs,
        "162's `AddNewFile` on a held name raises its reference count"
    );
    assert_eq!(
        files[0].data_len, second.state.files[0].data_len,
        "the data under it is the first request's"
    );
}

/// The refused arm at the door: the bypass off and a viewer the object's zero
/// masks refuse, so `CanEditObjectInventory` (1390-1403) answers false and 1564
/// gives `includeAssets` false. The answer still goes out — no path in
/// 1521-1680 turns one down — and the gate's two figures are what change: the
/// privileged mask is 0 and 1641-1642 writes `UUID.ZeroString` for the asset
/// id, which is the recording's `task_inventory_deny_assets` text.
#[test]
fn a_viewer_the_gate_refuses_is_answered_with_the_asset_ids_zeroed() {
    let fixture = fixture();
    let case = notecard_case(&fixture, "task_inventory_deny_assets");
    let step = &case.steps[0];
    let granted = notecard_case(&fixture, "task_inventory_notecard");

    let (mut scene, feed, local_id) = task_inventory_scene(case, STRANGER);
    scene.objects.set_bypass_permissions(false);

    apply_inbound(
        Inbound::RequestTaskInventory {
            agent: STRANGER,
            local_id,
        },
        &mut scene,
        None,
    );

    let seen = replies(&feed);
    assert_eq!(
        seen.len(),
        1,
        "1564's answer sets the two figures the file is built from"
    );
    assert_eq!(seen[0].inventory_data.serial, step.reply[0].serial);
    let name =
        String::from_utf8(seen[0].inventory_data.filename.clone()).expect("the name is UTF-8");
    let (key, terminated) = name_key(&case.name, &name);
    assert!(
        terminated,
        "1672's terminator is on the refusal's name as on the granted one"
    );
    assert_eq!(
        key.get_version_num(),
        4,
        "the key is a fresh random one on this arm too"
    );
    assert_eq!(
        name.len(),
        step.reply[0].name_len,
        "the name is built the same way; only the text inside differs"
    );

    let files = scene.xfer.files_readout();
    assert_eq!(files.len(), 1);
    assert_eq!(files[0].data_len, step.state.data_len);

    let kept = scene
        .task_inventory_files
        .get(&uuid(&case.prim.uuid))
        .expect("the part's file cache is kept");
    assert_eq!(
        kept.privileged, step.state.privileged,
        "1565-1566: a viewer who may not edit is privileged mask 0"
    );
    // The two figures the gate set. Both arms hold the same `data_len`, so the
    // length alone would not tell them apart and the text is what does.
    assert_eq!(
        kept.data,
        step.state.files[0].text.as_bytes(),
        "1641-1642 writes `UUID.ZeroString` where the granted case writes the asset id"
    );
    assert_ne!(
        kept.data,
        granted.steps[0].state.files[0].text.as_bytes(),
        "the two arms differ in the text and not only in the mask"
    );
    assert!(
        granted.steps[0].state.files[0]
            .text
            .contains("00000000-0000-4000-8000-0000000000c2"),
        "the granted case's asset id is the one the refusal zeroes"
    );
    assert!(
        !step.state.files[0]
            .text
            .contains("00000000-0000-4000-8000-0000000000c2"),
        "the refusal's text carries no asset id at all"
    );
}

/// A local id no part answers is dropped and nothing goes out (1884-1885), which
/// is the one refusal `Scene.RequestTaskInventory` carries.
#[test]
fn a_local_id_no_part_answers_sends_nothing() {
    let fixture = fixture();
    let case = notecard_case(&fixture, "task_inventory_notecard");

    let (mut scene, feed, _local_id) = task_inventory_scene(case, AGENT);

    apply_inbound(
        Inbound::RequestTaskInventory {
            agent: AGENT,
            local_id: u32::MAX,
        },
        &mut scene,
        None,
    );

    assert!(replies(&feed).is_empty(), "1885 returns before any send");
    assert!(
        scene.xfer.files_readout().is_empty(),
        "and before any registration"
    );
    assert!(
        scene.task_inventory_files.is_empty(),
        "and the part's cache is untouched"
    );
}

/// The contents cache leaves with its part. The pin keeps its five fields on the
/// `SceneObjectPart` (`SceneObjectPartInventory.cs` 44-49 and 62), so a deleted
/// part takes its cache with it and the map is never larger than the parts the
/// region holds; Ferroan keeps the five fields beside the store in
/// `Scene::task_inventory_files` instead, and the two retain calls in
/// `Scene::delete_without_trash` and `Scene::enqueue_derez_copies` are what keep
/// them the same size. This test drops `Scene::delete_without_trash`'s retain
/// and reddens on the last line; the derez path's retain is the same two lines
/// and no test in this crate drives the copy queue that path sits behind, so
/// that half is witnessed by reading and not by running.
#[test]
fn the_contents_cache_leaves_with_its_part() {
    let fixture = fixture();
    let case = notecard_case(&fixture, "task_inventory_notecard");
    let part = uuid(&case.prim.uuid);

    let (mut scene, _feed, local_id) = task_inventory_scene(case, AGENT);

    assert!(
        scene.task_inventory_files.is_empty(),
        "a prim no viewer has asked about carries no cache entry"
    );

    apply_inbound(
        Inbound::RequestTaskInventory {
            agent: AGENT,
            local_id,
        },
        &mut scene,
        None,
    );

    assert_eq!(
        scene.task_inventory_files.len(),
        1,
        "the request registered the prim's cache"
    );
    assert!(
        scene.task_inventory_files.contains_key(&part),
        "keyed by the part's own UUID"
    );
    assert!(
        !scene.task_inventory_files[&part].data.is_empty(),
        "and holding the text the download engine was given"
    );

    assert!(
        scene.delete_without_trash(local_id),
        "the prim was live, so the delete ran"
    );

    assert!(
        scene.task_inventory_files.is_empty(),
        "the entry left with the part, as the pin's five fields do"
    );
}

/// A stored code the two name tables do not reach answers the empty string here,
/// and the pin does not. Both package enums are on `sbyte`, read by reflection
/// out of the restored `OpenMetaverse.Types.dll` 1.2.9, so the casts at 1643 and
/// 1644 of `item.Type` and `item.InvType`, an `int` each at `TaskInventoryItem.cs`
/// 105-106, truncate a stored 263 to 7, and both tables name 7 `notecard`
/// (`Utils._AssetTypeNames` carries 58 entries, `Utils._InventoryTypeNames` 27).
/// Ferroan matches on the whole `i32` and answers empty, the truncation being
/// silent loss no viewer's upload produces; `docs/found/Q856.md` carries the
/// measurement and the decision, and the module note the same. What this test
/// keeps is the match on the whole code, which is that decision and not a reading
/// of the pin: the low byte is the pin's own route to a name, so a Ferroan that
/// took it would answer `notecard` here and this test would fail. Both tables are
/// read on the recording's own notecard item with 263 put in each of its two type
/// fields, which is one item and so one `type` line and one `inv_type` line.
#[test]
fn a_code_past_the_name_tables_answers_empty_and_not_a_low_byte_match() {
    let fixture = fixture();
    let case = notecard_case(&fixture, "task_inventory_notecard");
    let part = uuid(&case.prim.uuid);

    let mut items = recorded_items(&case.prim.items);
    assert_eq!(
        items.len(),
        1,
        "the recording's notecard prim carries one item"
    );
    items[0].asset_type = 263;
    items[0].inv_type = 263;

    // A viewer-god with the assets on, so neither table's answer depends on the
    // gate's two readings and the two lines below carry nothing else's effect.
    let built = request_inventory_file(
        part,
        Some(case.prim.inventory_serial),
        &items,
        None,
        true,
        true,
    );

    let (name, data) = built.registered.unwrap_or_else(|| {
        panic!("an unnamed code is still an item, and 1673 registers the file all the same")
    });
    assert!(
        name.starts_with("inventory_"),
        "1671's own prefix, whatever the item's codes are"
    );

    let text = String::from_utf8(data)
        .unwrap_or_else(|err| panic!("the registered bytes are UTF-8: {err}"));
    let lines: Vec<&str> = text.lines().collect();

    // The object's own header writes its `type` line from the literal at
    // 1717-1722 and not from either of the item's codes, so it still reads
    // `category` beside the item's empty one: the empty value is the item's and
    // not the whole text having lost its names. `inv_type` has no header line.
    let type_lines: Vec<&str> = lines
        .iter()
        .copied()
        .filter(|line| line.starts_with("\t\ttype\t"))
        .collect();
    assert_eq!(
        type_lines,
        vec!["\t\ttype\tcategory", "\t\ttype\t"],
        "1643 writes one `type` line per item and a code the table does not name \
         leaves its value empty rather than answering the name of its low byte"
    );

    let inv_type_lines: Vec<&str> = lines
        .iter()
        .copied()
        .filter(|line| line.starts_with("\t\tinv_type\t"))
        .collect();
    assert_eq!(
        inv_type_lines,
        vec!["\t\tinv_type\t"],
        "1644 does the same for the item's own type, and 263 is past that table's end"
    );
}

// ---------------------------------------------------------------------------
// The review's findings, each with the case that reddens when its fix is
// reverted. None of them is a fixture expectation, and the split above the
// separator is why: the recording was made from one prim on the ground with a
// canonical creator, an explicit serial, one small item and a viewer the
// scene's bypass already granted, so it cannot carry a worn group, an unset
// serial, a foreign creator string, an oversized stored name or a full
// registry. Each case below drives one of the two doors the replay cases drive
// — `request_inventory_file` with the part, the client and the engine taken
// out, or `Inbound::RequestTaskInventory` at the region's own door — and each
// names the pin line it witnesses. All seven read `notecard_case` and share
// its prim, so a change to the fixture's items moves them together and none of
// them asserts a figure the recording does not carry.
// ---------------------------------------------------------------------------

/// The counter `ferroan_diag` keeps for one limit id, read from the same
/// metrics text the region's status serves. Every case below that drives a
/// refusal takes [`crate::parcels::limits_lock`] first, because the counter is
/// process-global and another crate's test binary drives the same id; this one
/// takes it with the other task-inventory refusals, which run in the same
/// process and would otherwise read each other's delta.
fn refuse_count(snapshot: &str, limit: &str) -> u64 {
    let prefix = format!("ferroan_limit_hits_total{{limit=\"{limit}\",action=\"refuse\"}} ");
    snapshot
        .lines()
        .find_map(|line| line.strip_prefix(&prefix)?.parse().ok())
        .unwrap_or(0)
}

/// The attachment point the wear cases seat at: Chest, which is what the
/// attachments report scene's worn rows carry and what `detach.rs`'s
/// `DETACH_WORN_POINT` is.
const WORN_POINT: u8 = 1;

/// An absent serial is not a zero serial, and the two answers differ. The
/// schema holds no column for the counter — `createItemsTable`
/// (`SQLiteSimulationData.cs` 1441-1473) declares twenty `createCol` calls
/// and none is a serial, and 58-62 says why: "no need for this to be part of Database
/// backup" — so every part the load admits arrives with the field's own unset
/// reading, while a part an object document named carries whatever it named.
/// Pin10 restores the rows and steps the counter: `RestoreInventoryItems`
/// (`SceneObjectPartInventory.cs` 1117-1142, called at `SQLiteSimulationData.cs`
/// 869) returns early when the items it put in are empty and otherwise ends
/// with `m_inventorySerial++` at 1140 inside the `nchanges > 0` guard at 1137,
/// which from the field's own 0 at 62 is 1, so 1529 does not refuse a loaded
/// prim and the reply carries it.
///
/// `objects.rs`'s `regionstore_load_matches_the_committed_dump` holds the load
/// half against the committed store — the populated parts come back `Some(1)`
/// and the parts with no rows `None` — and this holds the four readings and the
/// door's answer for a part that arrives in the representation the load leaves.
/// An explicit zero stays the refusal, because it is a different fact: an object
/// document's own zero or a counter that wrapped past `u32::MAX` (`link.rs`
/// 2101-2112).
#[test]
fn an_absent_serial_on_a_populated_part_answers_the_loads_one() {
    let one_item = [crate::xml::blank_item(0)];
    assert_eq!(
        crate::object_properties::stored_inventory_serial(None, &one_item),
        1,
        "a part whose rows came back answers the number `RestoreInventoryItems` stepped"
    );
    assert_eq!(
        crate::object_properties::stored_inventory_serial(None, &[]),
        0,
        "and one with none keeps the field's unset reading, which every reader spells 0"
    );
    assert_eq!(
        crate::object_properties::stored_inventory_serial(Some(0), &one_item),
        0,
        "an explicit zero is a different fact and is not overwritten by the reading"
    );
    assert_eq!(
        crate::object_properties::stored_inventory_serial(Some(7), &one_item),
        7,
        "nor is an explicit number"
    );

    let fixture = fixture();
    let case = notecard_case(&fixture, "task_inventory_notecard");
    let part = uuid(&case.prim.uuid);
    let mut group = task_inventory_group(case);
    assert!(
        !group.parts[0].items.is_empty(),
        "the recorded prim is populated, so the load's reading of it is 1 and not 0"
    );
    group.parts[0].inventory_serial = None;
    let mut scene = object_scene(vec![group], interest());
    let local_id = scene
        .objects
        .root_of_uuid(part)
        .expect("the recorded group is admitted");
    let feed = open_stored_viewer(&mut scene, AGENT);

    apply_inbound(
        Inbound::RequestTaskInventory {
            agent: AGENT,
            local_id,
        },
        &mut scene,
        None,
    );

    let seen = replies(&feed);
    assert_eq!(seen.len(), 1, "the request is answered");
    assert_eq!(
        seen[0].inventory_data.serial, 1,
        "1529 refuses a counter of zero and this part's counter is the load's 1, so the reply \
         carries it and the file comes with it"
    );
    assert!(
        !seen[0].inventory_data.filename.is_empty(),
        "1575 names the file the registration took"
    );
    assert!(
        scene.task_inventory_files.contains_key(&part),
        "and the part's entry is kept"
    );
}

/// The target the gate reads carries the group's attachment state, and the arm
/// sits where Pin10's sits: `GetObjectPermissions` (933-985) answers the
/// administrator's `AllEffective` at 944-950 and the owner's `grpEffectiveOwnerPerms`
/// at 958-959 *before* it reads `group.IsAttachment` at 961-962, and the friend
/// grant at 969 and the group powers at 973 after it. So a worn prim's contents
/// are refused to a stranger and to a group member and kept for its owner, which
/// an early return in front of the gate cannot do: it would take the owner's arm
/// with it. `ObjectAction`'s port has the arm in the same position
/// (`object_mask`, `else if obj.attachment { 0 }`), so the state belongs on the
/// `ActionTarget` — `with_target_attachment` is `with_target` with that field
/// answered by the caller, and `can_edit_object_inventory` reads
/// `StoredScene::is_attachment`, the port of `SceneObjectGroup.IsAttachment`.
///
/// The three arms need three different scenes, because the cache answers a second
/// request for an unchanged prim from the fields the first left and would carry
/// one arm's `privileged` into the next. Each prim's owner is not the recorded
/// nil, each part's group is a group nobody owns, and the member reaches Modify
/// through a membership and not through `everyone`: `client_flags.rs` 140 clears
/// `PERM_MODIFY` off `everyone` unconditionally, so only `member_powers` →
/// `group_or_everyone` at `object_mask` (`object_permissions.rs` 504-506) can
/// carry it, and that reads `root.group_mask`. Both the member's and the owner's
/// arms need `unlocked` — `owner_mask & PERM_MOVE` (`client_flags.rs` 183) —
/// because the lock at `object_permissions.rs` 511-513 strips Modify from every
/// actor but a privileged one who is not the owner, and `base_mask` bounds
/// `effective_owner` at `client_flags.rs` 170.
///
/// The administrator's arm at 944 is not reachable from here and is not claimed:
/// [`object_scene_with`] installs no parcel map, so
/// [`Scene::is_administrator`] answers false for every agent a hand-built scene
/// seats, and a case that reached it would be reading the parcel store rather
/// than the gate.
#[test]
fn a_worn_prims_contents_are_refused_to_a_group_member_and_kept_for_its_owner() {
    let fixture = fixture();
    let case = notecard_case(&fixture, "task_inventory_notecard");
    let owner = Uuid::from_u128(0x856a_0000_0000_0000_0000_0000_0000_0011);
    let group = Uuid::from_u128(0x856a_0000_0000_0000_0000_0000_0000_0012);
    let member = Uuid::from_u128(0x856a_0000_0000_0000_0000_0000_0000_0013);

    let ground = worn_gate(case, member, owner, group, false, Some((group, 0)));
    assert_eq!(
        ground, 1,
        "on the ground the membership reaches `object_mask` 355's `group_or_everyone`, which \
         carries Modify off `group_mask`, so 1565-1566 gives an editor the privileged mask 1"
    );
    let worn_member = worn_gate(case, member, owner, group, true, Some((group, 0)));
    assert_eq!(
        worn_member, 0,
        "worn, 961-962 answers zero ahead of the friend grant at 969 and the group powers at \
         973, so 1566 gives the mask 0 and 1641-1642 zeroes every asset id"
    );
    let worn_owner = worn_gate(case, owner, owner, group, true, None);
    assert_eq!(
        worn_owner, 1,
        "958-959 sits ahead of 961, so the owner still reads its own worn object's owner \
         permissions — the arm a refusal in front of the gate would have taken with it"
    );
}

/// One arm of the gate above: the prim admitted with its owner, its group and the
/// three masks, the requester seated as a viewer and as a presence, the
/// membership posted through `Inbound::DeleteRights` — the door `Scene.Permissions`
/// reads `login_groups` through — the part worn on the requester if asked, and
/// [`Inbound::RequestTaskInventory`] posted. What comes back is the `privileged`
/// mask the part's cache entry holds, which is 1565-1566's figure and the one
/// number the three arms differ in.
fn worn_gate(
    case: &Case,
    requester: Uuid,
    owner: Uuid,
    group: Uuid,
    worn: bool,
    membership: Option<(Uuid, u64)>,
) -> i32 {
    let mut admitted = task_inventory_group(case);
    let root = &mut admitted.parts[0];
    root.owner_id = owner;
    root.group_id = group;
    root.owner_mask = ferroan_types::PERM_MOVE | ferroan_types::PERM_MODIFY;
    root.base_mask = ferroan_types::PERM_ALL_EFFECTIVE;
    root.group_mask = ferroan_types::PERM_MODIFY;
    let part = uuid(&case.prim.uuid);

    let mut scene = object_scene(vec![admitted], interest());
    scene.objects.set_bypass_permissions(false);
    let local_id = scene
        .objects
        .root_of_uuid(part)
        .expect("the prim is admitted");
    let feed = open_stored_viewer(&mut scene, requester);
    seat_presence(&mut scene, requester);
    if let Some((id, powers)) = membership {
        let mut rights = crate::frame::DeleteRights::default();
        rights.groups.insert(id, powers);
        apply_inbound(
            Inbound::DeleteRights {
                agent: requester,
                rights,
            },
            &mut scene,
            None,
        );
    }
    if worn {
        scene
            .add_attachment(requester, local_id, WORN_POINT)
            .expect("the group seats on its own wearer");
    }

    apply_inbound(
        Inbound::RequestTaskInventory {
            agent: requester,
            local_id,
        },
        &mut scene,
        None,
    );

    assert_eq!(
        replies(&feed).len(),
        1,
        "the request is answered, worn = {worn}"
    );
    scene
        .task_inventory_files
        .get(&part)
        .expect("the part's entry is kept")
        .privileged
}

/// The contents door's permission lookup copies no inventory row (Q856's review
/// of 28 December 2026).
///
/// The review's mutation read each of the two field projections in
/// `Scene::with_target_attachment` off a complete copy of the part it was handed
/// — `TargetPart::from(&named_root(root).clone())`, and the same for the part —
/// and it was measured on this tree before the naming came out: all nineteen
/// Contents replay cases and both gate cases passed with it in place. The address
/// witness could not see it. `named_root` and `named_part` record the allocation
/// each projection is *handed*, and the copy is made one expression later, on the
/// way to `TargetPart::from`, so the name still points at the store's part while
/// the four words come out of the copy. A witness on a conversion's argument
/// reads that argument before the conversion reads its fields, and that hole is
/// in every such witness rather than in this one's arrangement.
///
/// So the witness is the row rather than the address. A clone of a part carries
/// its `items` with it, and `InventoryItem`'s `cfg(test)` `Clone` counts every
/// copy of one (`crate::objects::item_copies`), which a part cloned inside the
/// gate's own body cannot hide: the four words answer the same, the allocation is
/// fresh, and the rows are copied.
///
/// The request is **refused**, and the group is a root and an addressed child
/// that each carry a row. The refusal is what makes the count a bound and not a
/// measurement — a refused request has no reason to copy a row at all, so zero is
/// the whole of what the door owes — and the gate still runs, because it is the
/// thing being witnessed and its answer decides what the build exposes rather
/// than whether it happens. The child is addressed and the root carries a row of
/// its own so that either projection alone reddens: a copy of the part counts the
/// child's row and a copy of the root counts the root's, and neither carries the
/// other. The two gate cases in `stored_scene.rs` stay green under all of it —
/// they supply a callback of their own and never reach this door, which is the
/// reason this case exists.
///
/// The probe before the request is the counter's own liveness: the scene's own
/// copies are cleared out of the count first, then one row copied by hand is
/// counted, so the zero after it is the request's and not a witness that never
/// fires. The marks on the child's row are what a builder folding a member's text
/// into another part's file would carry, and `replies` and the cache entry say the
/// door answered and the gate refused rather than the request being dropped at
/// 1884-1885.
#[test]
fn a_refused_contents_request_copies_no_inventory_row() {
    let fixture = fixture();
    let case = notecard_case(&fixture, "task_inventory_notecard");
    let child_uuid = Uuid::from_u128(0x856a_0000_0000_0000_0000_0000_0000_0041);

    let mut group = task_inventory_group(case);
    assert!(
        !group.parts[0].items.is_empty(),
        "the root carries the recording's rows, so a copy of the root counts them"
    );
    let mut child = crate::xml::blank_part();
    child.uuid = child_uuid;
    child.name = "Q856COPYCHILD".to_owned();
    let mut item = crate::xml::blank_item(0);
    item.item_id = Uuid::from_u128(0x856a_0000_0000_0000_0000_0000_0000_0042);
    item.name = "Q856COPYCHILDITEM".to_owned();
    item.description = "Q856COPYCHILDITEMDESC".to_owned();
    child.items.push(item);
    group.parts.push(child);

    let mut scene = object_scene(vec![group], interest());
    scene.objects.set_bypass_permissions(false);
    let local_id = scene
        .objects
        .local_id_of_uuid(child_uuid)
        .expect("the child is admitted and not hidden");
    let feed = open_stored_viewer(&mut scene, STRANGER);

    // The counter is live. The scene above copies rows of its own — the group goes
    // into a store snapshot and the viewer opens one — so the count is cleared
    // first and one row copied by hand after it, which leaves the figure the probe
    // reads as the probe's alone.
    let probe = crate::xml::blank_item(0);
    item_copies::take();
    let copied = probe.clone();
    assert_eq!(copied, probe, "the copy is the row it was made from");
    assert_eq!(
        item_copies::take(),
        1,
        "one hand-made copy is counted, so the figure after the request is a \
         measurement"
    );

    apply_inbound(
        Inbound::RequestTaskInventory {
            agent: STRANGER,
            local_id,
        },
        &mut scene,
        None,
    );

    assert_eq!(
        replies(&feed).len(),
        1,
        "the door answered, so the gate ran and the build ran rather than the \
         request being dropped at 1884-1885"
    );
    let kept = scene
        .task_inventory_files
        .get(&child_uuid)
        .expect("the addressed part's entry is kept");
    assert_eq!(
        kept.privileged, 0,
        "1565-1566: the gate refused the stranger, which is the arm the count is \
         taken on"
    );
    assert_eq!(
        item_copies::take(),
        0,
        "a refused Contents request copied no inventory row. The gate reads four \
         scalars off each of the two parts and the mask fold reads three columns \
         by reference, so a part cloned between the store's walk and \
         `TargetPart::from` copied the child's row and the root's and left this \
         figure above zero while answering the same four words"
    );
}
/// A worn prim's contents file leaves with the prim when the wearer's attachments
/// come off. The pin's five fields ride on the `SceneObjectPart`
/// (`SceneObjectPartInventory.cs` 44-49), so `DeleteAttachmentsFromScene`'s
/// `DeleteSceneObject` (585-589) takes them with it; Ferroan's map is keyed by
/// UUID and `Scene::retire_task_inventory_files` is what keeps the two the same
/// size. This drives that path — the four attachment departures and the two
/// crossings are the same two lines, read the group's UUIDs before
/// `StoredScene::remove_group` retires the runtime maps and retain after — and
/// reddens without its retirement.
#[test]
fn a_detached_attachment_leaves_its_contents_file_behind_no_more() {
    let fixture = fixture();
    let case = notecard_case(&fixture, "task_inventory_notecard");
    let part = uuid(&case.prim.uuid);

    let (mut scene, _feed, local_id) = task_inventory_scene(case, AGENT);
    seat_presence(&mut scene, AGENT);
    assert!(
        install_attachments_module(&mut scene),
        "the module is active past its gate"
    );
    scene
        .add_attachment(AGENT, local_id, WORN_POINT)
        .expect("the group seats");
    assert!(
        scene.objects.is_attachment(local_id),
        "the prim is worn, so the gate above reads its attachment state"
    );

    apply_inbound(
        Inbound::RequestTaskInventory {
            agent: AGENT,
            local_id,
        },
        &mut scene,
        None,
    );
    assert!(
        scene.task_inventory_files.contains_key(&part),
        "the worn prim's contents were opened and the file is cached"
    );
    assert!(
        scene.task_inventory_bytes > 0,
        "and the total counts it, so a departure that left the entry behind would also leave \
         the bytes charged"
    );

    scene.delete_attachments_from_scene(AGENT);

    assert!(
        !scene.objects.is_attachment(local_id),
        "585-589's delete retired the group's attachment mark"
    );
    assert!(
        !scene.task_inventory_files.contains_key(&part),
        "the entry left with the prim, as the pin's five fields do"
    );
    assert_eq!(
        scene.task_inventory_bytes, 0,
        "and the total came down with it"
    );
}

/// A seat that refused takes the worn prim's contents file with it, on the same
/// two lines and for the same reason the case above witnesses.
/// `lift_failed_attachment` is the pin's failure cleanup at
/// `AttachmentsModule.cs` 1368-1374 — 1371's `RemoveAttachment` and 1372's
/// `DeleteSceneObject` — and it is the cheapest of the four attachment
/// departures to drive, because it opens with no module gate of its own: a group
/// whose seat refused still had a live inventory, so its entries can be in the
/// cache and the two lines that read the UUIDs before the group leaves and retain
/// after are the whole of it. This reddens without that retirement, and the other
/// five paths that carry the pair — the two crossings, the derez and the two
/// departures this leaves — have no case here driving them, as
/// [the entries file](../../../entries/task-inventory-q856.md) records.
#[test]
fn a_seat_that_refused_takes_its_contents_file_too() {
    let fixture = fixture();
    let case = notecard_case(&fixture, "task_inventory_notecard");
    let part = uuid(&case.prim.uuid);

    let (mut scene, _feed, local_id) = task_inventory_scene(case, AGENT);
    seat_presence(&mut scene, AGENT);
    assert!(
        install_attachments_module(&mut scene),
        "the module is active past its gate"
    );
    scene
        .add_attachment(AGENT, local_id, WORN_POINT)
        .expect("the group seats");
    assert!(
        scene.objects.is_attachment(local_id),
        "the prim is worn, so the failure cleanup below has a seat to lift"
    );

    apply_inbound(
        Inbound::RequestTaskInventory {
            agent: AGENT,
            local_id,
        },
        &mut scene,
        None,
    );
    assert!(
        scene.task_inventory_files.contains_key(&part),
        "the prim's contents were opened and the file is cached"
    );
    assert!(
        scene.task_inventory_bytes > 0,
        "and the total counts it, so a departure that left the entry behind would also leave \
         the bytes charged"
    );

    scene.lift_failed_attachment(AGENT, local_id);

    assert!(
        !scene.objects.is_attachment(local_id),
        "1371's RemoveAttachment and 1372's DeleteSceneObject both ran"
    );
    assert!(
        !scene.task_inventory_files.contains_key(&part),
        "the entry left with the prim, as the pin's five fields do"
    );
    assert_eq!(
        scene.task_inventory_bytes, 0,
        "and the total came down with it, so the bytes are not charged against a part the \
         region no longer holds"
    );
}

/// Seat the presence the wear cases need. A seated viewer is not a presence:
/// [`open_stored_viewer`] posts `Request::Attach`, which writes
/// [`Scene::viewers`] and not [`Scene::presences`], and `Scene::add_attachment`
/// reads the presence's own attachment list — the port of 710's write, which the
/// pin takes before the registry entry at 1152 — so it answers `None` for an agent
/// with no presence. `delete_attachments_from_scene` reads the same list at 585.
/// `detach.rs`'s `seat_detach_viewer` seats the two halves together; these cases
/// seat them apart because the viewer half is the door cases' own.
fn seat_presence(scene: &mut Scene, agent: Uuid) {
    scene.presences.insert(
        agent,
        Avatar::new(agent, pose_at([64.0, 64.0, 25.0]), false, serials()),
    );
}

/// Install the attachments module through the frame's own door, as `detach.rs`
/// and Q571b's report scene both do: `delete_attachments_from_scene` returns at
/// its `if (!Enabled) return;` (578-579) without it, and a case that skipped the
/// install would pass by driving no path at all.
fn install_attachments_module(scene: &mut Scene) -> bool {
    let (reply, done) = pending();
    assert!(answer(
        Request::AttachmentsConfig {
            config: crate::attachments::AttachmentsModuleConfig {
                enabled: true,
                wear_replaces_all: true,
            },
            inventory_access: true,
            reply,
        },
        scene,
        None,
        &[],
        0,
        no_physics(),
        None,
    ));
    done.blocking_wait().unwrap()
}

/// The text bound, charged while the builder appends and not after the whole
/// string was made. `createItemsTable` declares both variable-length fields a
/// bare `typeof(String)` with no length, so `object.task-items`' 10,000 rows say
/// nothing about the bytes they hold and `xfer.file-bytes` bounds only the
/// registration — which this builder can be asked to run long after the engine
/// would refuse the result. `task-inventory.file-bytes` is the engine's own 16
/// MiB per-file figure, so a contents file this builder admits is one the engine
/// would accept.
///
/// Both fields are driven, and the refusal is held to leave the entry exactly as
/// it was — name, bytes, the shadow 1545 wrote and the privileged mask — because
/// a build that produced nothing must not claim a mask its bytes were not built
/// for. That is also what makes the next request a rebuild rather than a second
/// build of the same refusal. The control at the end is the reason the bound is
/// not simply "refuse everything": a stored name well inside it builds and
/// registers and reports nothing.
#[test]
fn a_stored_name_past_the_file_bound_builds_no_file() {
    let fixture = fixture();
    let case = notecard_case(&fixture, "task_inventory_notecard");
    let part = uuid(&case.prim.uuid);
    let budget = crate::xfer::MAX_FILE_BYTES;

    // An entry the prim already holds, so the refusal has something to keep.
    let mut kept = InventoryFileCache::default();
    kept.file_name = "inventory_00000000-0000-4000-8000-0000000000c5.tmp".to_owned();
    kept.file_name_bytes = transport_of(&kept.file_name);
    kept.file_name_serial = 3;
    kept.privileged = 1;
    kept.data = b"held".to_vec();

    let _lock = crate::parcels::limits_lock();
    let before = refuse_count(
        &ferroan_diag::metrics(),
        ferroan_diag::TASK_INVENTORY_FILE_BYTES,
    );

    let mut by_name = recorded_items(&case.prim.items);
    by_name[0].name = "n".repeat(budget);
    let refused_name = request_inventory_file(part, Some(4), &by_name, Some(&kept), false, true);

    let mut by_description = recorded_items(&case.prim.items);
    by_description[0].description = "d".repeat(budget);
    let refused_description =
        request_inventory_file(part, Some(4), &by_description, Some(&kept), false, true);

    for (which, refused) in [
        ("name", &refused_name),
        ("description", &refused_description),
    ] {
        assert_eq!(
            refused.serial, 0,
            "the {which}: 1532 and 1539's empty shape"
        );
        assert!(
            refused.file_name.is_empty(),
            "the {which}: no name for a file that was never built"
        );
        assert!(
            refused.registered.is_none(),
            "the {which}: the engine was never asked"
        );
        assert_eq!(
            refused.cache, kept,
            "the {which}: the entry keeps the name, the bytes, the shadow and the mask it held"
        );
    }
    assert_eq!(
        refuse_count(
            &ferroan_diag::metrics(),
            ferroan_diag::TASK_INVENTORY_FILE_BYTES
        ) - before,
        2,
        "both fields report on the id and the engine's own `xfer.file-bytes` reports nothing \
         because the refusal happens before it is asked"
    );

    let mut under = recorded_items(&case.prim.items);
    under[0].name = "n".repeat(1000);
    let built = request_inventory_file(part, Some(4), &under, Some(&kept), false, true);
    assert!(
        built.registered.is_some(),
        "a stored name of 1000 bytes is well inside the bound, so the file is built and \
         registered"
    );
    assert_eq!(
        refuse_count(
            &ferroan_diag::metrics(),
            ferroan_diag::TASK_INVENTORY_FILE_BYTES
        ) - before,
        2,
        "and the control reported nothing on the id"
    );
}

/// The child of a linkset contributes no text to its root's contents file, and
/// the request still goes out the door on a group of two.
///
/// [`a_stored_name_past_the_file_bound_builds_no_file`] drives
/// [`request_inventory_file`] with the part, the client and the engine taken out
/// of it, and every other door case in this file admits a one-part group, so
/// nothing else here folds a member of a linkset or asks what a member's own
/// inventory is worth to the root's file. This does both at once: the recorded
/// prim is admitted with a child beside it carrying a marked name, a marked
/// description and a marked item of its own, and the root's contents are asked
/// for through [`Inbound::RequestTaskInventory`]. The reply is the recorded one,
/// and the registered bytes are the root's items alone.
///
/// The child's text is the waste the review measured. The permission gate this
/// request runs reads three permission columns off every inventory item of every
/// member and nothing else, and the method behind it used to hand each stored
/// member to that fold as a deep copy — name, description and inventory included
/// — so opening a two-part object's contents allocated the whole of its child's
/// inventory on the frame thread to answer a question the child's text cannot
/// reach (Q856's review of 27 December 2026). The marks are what make
/// that absence a witness rather than an assumption: a builder that folded the
/// group's parts into the file, or a handler that answered a member's own file,
/// would carry them.
#[test]
fn a_linksets_child_contributes_no_text_to_its_roots_contents_file() {
    let fixture = fixture();
    let case = notecard_case(&fixture, "task_inventory_notecard");
    let step = &case.steps[0];
    let reply = &step.reply[0];
    let root_uuid = uuid(&case.prim.uuid);

    let mut group = task_inventory_group(case);
    let mut child = crate::xml::blank_part();
    child.uuid = Uuid::from_u128(0x856a_0000_0000_0000_0000_0000_0000_0031);
    child.name = "Q856CHILDNAME".to_owned();
    child.description = "Q856CHILDDESC".repeat(256);
    let mut item = crate::xml::blank_item(0);
    item.item_id = Uuid::from_u128(0x856a_0000_0000_0000_0000_0000_0000_0032);
    item.name = "Q856CHILDITEM".to_owned();
    item.description = "Q856CHILDITEMDESC".to_owned();
    child.items.push(item);
    group.parts.push(child);

    let mut scene = object_scene(vec![group], interest());
    let local_id = scene
        .objects
        .root_of_uuid(root_uuid)
        .expect("the recorded group is admitted with its child");
    let feed = open_stored_viewer(&mut scene, AGENT);

    apply_inbound(
        Inbound::RequestTaskInventory {
            agent: AGENT,
            local_id,
        },
        &mut scene,
        None,
    );

    let seen = replies(&feed);
    assert_eq!(seen.len(), 1, "the request is answered once");
    assert_eq!(
        seen[0].inventory_data.task_id, root_uuid,
        "1575's task id is the part that was asked for, and not its child's"
    );
    assert_eq!(
        seen[0].inventory_data.serial, reply.serial,
        "the serial the recording's reply carries"
    );
    assert!(
        !seen[0].inventory_data.filename.is_empty(),
        "the file is built and named"
    );

    let built = &scene.task_inventory_files[&root_uuid].data;
    let text = std::str::from_utf8(built).expect("the contents file is text");
    for recorded in &case.prim.items {
        assert!(
            text.contains(&recorded.name),
            "the root's own item {:?} is in the file",
            recorded.name
        );
    }
    for mark in [
        "Q856CHILDNAME",
        "Q856CHILDDESC",
        "Q856CHILDITEM",
        "Q856CHILDITEMDESC",
    ] {
        assert!(
            !text.contains(mark),
            "the child's {mark} reached the root's file, so a member's text is folded into \
             another part's contents"
        );
    }
}

/// The file bound through the door rather than at the builder: a stored name past
/// [`crate::xfer::MAX_FILE_BYTES`] refuses the request, and the handler carries
/// that refusal out to the wire.
///
/// [`a_stored_name_past_the_file_bound_builds_no_file`] calls
/// [`request_inventory_file`] directly, so it witnesses the builder's bound and
/// nothing about the handler that reaches it: not that the door carries the
/// request to the builder with the part's own stored name, not that the refusal
/// comes back out as 1532 and 1539's empty shape on the viewer's feed, not that
/// the cache entry is left holding no bytes, and not that the download engine is
/// never asked. The oversized name goes on the admitted part here and
/// [`Inbound::RequestTaskInventory`] is posted, and all four are held.
#[test]
fn the_contents_door_keeps_the_file_bound() {
    let fixture = fixture();
    let case = notecard_case(&fixture, "task_inventory_notecard");
    let part = uuid(&case.prim.uuid);
    let budget = crate::xfer::MAX_FILE_BYTES;

    let mut group = task_inventory_group(case);
    group.parts[0].items[0].name = "n".repeat(budget);

    let mut scene = object_scene(vec![group], interest());
    let local_id = scene
        .objects
        .root_of_uuid(part)
        .expect("the prim is admitted with the oversized name");
    let feed = open_stored_viewer(&mut scene, AGENT);

    let _lock = crate::parcels::limits_lock();
    let before = refuse_count(
        &ferroan_diag::metrics(),
        ferroan_diag::TASK_INVENTORY_FILE_BYTES,
    );

    apply_inbound(
        Inbound::RequestTaskInventory {
            agent: AGENT,
            local_id,
        },
        &mut scene,
        None,
    );

    let seen = replies(&feed);
    assert_eq!(seen.len(), 1, "the request is answered");
    assert_eq!(
        seen[0].inventory_data.serial, 0,
        "1532 and 1539's empty shape, on the wire and not only in the builder's answer"
    );
    assert!(
        seen[0].inventory_data.filename.is_empty(),
        "no name for a file that was never built"
    );
    assert_eq!(
        refuse_count(
            &ferroan_diag::metrics(),
            ferroan_diag::TASK_INVENTORY_FILE_BYTES
        ) - before,
        1,
        "the refusal is reported once, on the id this module owns, and the engine's own \
         `xfer.file-bytes` reports nothing because the refusal happens before it is asked"
    );
    assert_eq!(scene.xfer.file_count(), 0, "and the engine was never asked");
    assert!(
        scene.task_inventory_files[&part].data.is_empty(),
        "the entry the request left holds no bytes"
    );
}

/// The map's total, charged across every part before the file is registered or
/// the entry replaced. The pin's five fields ride on the part and die with it, so
/// no total is ever counted there; a map keyed by UUID outlives the part on any
/// path that does not retire it, and `task-inventory.files-bytes` is the engine's
/// own 64 MiB total, so the cache never holds more bytes than the engine it feeds.
///
/// The neighbour's entry is put in the map and the total set to match, which is
/// the state four parts each holding the maximum file would leave, and the second
/// half frees it the way the region frees it — the entry retired with its part —
/// and asks again. The bound is strict (`total > max` at
/// [`Scene::task_inventory_fits`]), so the first request is refused at exactly
/// the total and the second is admitted at exactly one file under it.
#[test]
fn a_contents_file_past_the_cache_total_is_refused_and_a_freed_slot_lets_the_next_through() {
    let fixture = fixture();
    let case = notecard_case(&fixture, "task_inventory_notecard");
    let part = uuid(&case.prim.uuid);
    let neighbour = Uuid::from_u128(0x856a_0000_0000_0000_0000_0000_0000_0021);
    let total = crate::xfer::MAX_FILES_BYTES as u64;

    let (mut scene, feed, local_id) = task_inventory_scene(case, AGENT);
    let mut held = InventoryFileCache::default();
    held.data = vec![0u8; crate::xfer::MAX_FILES_BYTES];
    held.file_name = "inventory_00000000-0000-4000-8000-0000000000c6.tmp".to_owned();
    held.file_name_bytes = transport_of(&held.file_name);
    held.file_name_serial = 1;
    held.privileged = 1;
    scene.task_inventory_files.insert(neighbour, held);
    scene.task_inventory_bytes = total;

    let _lock = crate::parcels::limits_lock();
    let before = refuse_count(
        &ferroan_diag::metrics(),
        ferroan_diag::TASK_INVENTORY_FILES_BYTES,
    );

    apply_inbound(
        Inbound::RequestTaskInventory {
            agent: AGENT,
            local_id,
        },
        &mut scene,
        None,
    );

    let seen = replies(&feed);
    assert_eq!(seen.len(), 1, "the request is answered");
    assert_eq!(
        seen[0].inventory_data.serial, 0,
        "1532 and 1539's empty shape"
    );
    assert!(
        seen[0].inventory_data.filename.is_empty(),
        "no name for a file the total would not carry"
    );
    assert_eq!(
        refuse_count(
            &ferroan_diag::metrics(),
            ferroan_diag::TASK_INVENTORY_FILES_BYTES
        ) - before,
        1,
        "the refusal is reported on this module's id and not on the engine's, because it \
         happens before the engine is asked"
    );
    assert_eq!(
        scene.task_inventory_bytes, total,
        "the total is unchanged: nothing was stored and nothing was retired"
    );
    assert!(
        scene.task_inventory_files[&part].data.is_empty(),
        "the asking part's own entry holds no bytes"
    );
    assert!(
        scene.task_inventory_files[&neighbour].data.len() == crate::xfer::MAX_FILES_BYTES,
        "the neighbour's entry is untouched, which is what keeps the refusal a refusal and \
         not a second build of the whole cache"
    );
    assert_eq!(scene.xfer.file_count(), 0, "and the engine was never asked");

    // The slot frees the way the region frees it: the neighbour's part leaves and
    // `Scene::retire_task_inventory_files` takes its bytes with it, keeping the
    // total to the map's own.
    scene.retire_task_inventory_files(&std::collections::HashSet::from([neighbour]));
    assert_eq!(
        scene.task_inventory_bytes, 0,
        "retiring one entry took the whole total with it"
    );

    apply_inbound(
        Inbound::RequestTaskInventory {
            agent: AGENT,
            local_id,
        },
        &mut scene,
        None,
    );

    let seen = replies(&feed);
    assert_eq!(
        seen.len(),
        1,
        "the later request answered with one reply — `replies` drains the feed, so this is \
         what the second post queued after the first read"
    );
    assert_eq!(
        seen[0].inventory_data.serial, 1,
        "the part's own serial, which the refused request did not change"
    );
    assert!(
        !seen[0].inventory_data.filename.is_empty(),
        "and the file comes with it"
    );
    assert!(
        scene.task_inventory_bytes > 0,
        "the total counts the file the second request built"
    );
    assert_eq!(
        refuse_count(
            &ferroan_diag::metrics(),
            ferroan_diag::TASK_INVENTORY_FILES_BYTES
        ) - before,
        1,
        "the admitted request reported nothing further on the id"
    );
}

/// The reply names a file only once the engine holds it. The pin ignores
/// `AddNewFile`'s boolean because its own registration returns `true` at
/// `XferModule.cs` 175 whatever it was handed; Ferroan's refuses on four bounds
/// and reports the hit inside the module, so dropping the answer would send a
/// name the engine does not hold and the viewer's `RequestXfer` — which this very
/// reply prompts — would answer `NotFound` (`xfer.rs` 576-582). A refused
/// registration therefore answers the pin's empty shape at 1532 and 1539, and the
/// entry keeps the name and the bytes so a later request can retry.
///
/// The registry is filled to its 256 slots and the request is the 257th, which is
/// the count bound at `xfer.rs` 479 and the only one of the four a later request
/// can recover from: `expireFiles` (179-197) needs a reference count of zero and
/// `AddNewFile` always starts one at one, but `RequestXfer` at 281 spends the file
/// it starts and `RemoveOrDecrementFile` (213-224) drops it at that one reference.
/// The second request then takes the cached path at 1572-1578 and re-registers the
/// *same* name, which is the retry, and `add_new_file`'s `replacing` arm is what
/// lets a full-registry re-registration through.
#[test]
fn a_refused_registration_answers_no_name_and_the_next_request_retries() {
    let fixture = fixture();
    let case = notecard_case(&fixture, "task_inventory_notecard");
    let part = uuid(&case.prim.uuid);
    let (mut scene, feed, local_id) = task_inventory_scene(case, AGENT);

    for index in 0..crate::xfer::MAX_FILES {
        assert!(
            scene
                .xfer
                .add_new_file(&format!("filler_{index}.tmp"), vec![0u8; 1], 0),
            "the filler registration {index} is inside every bound"
        );
    }
    assert_eq!(
        scene.xfer.file_count(),
        crate::xfer::MAX_FILES,
        "the registry is full"
    );

    apply_inbound(
        Inbound::RequestTaskInventory {
            agent: AGENT,
            local_id,
        },
        &mut scene,
        None,
    );

    let seen = replies(&feed);
    assert_eq!(seen.len(), 1, "the request is answered");
    assert_eq!(
        seen[0].inventory_data.serial, 0,
        "1532 and 1539's empty shape"
    );
    assert!(
        seen[0].inventory_data.filename.is_empty(),
        "and no name for a file the engine refused"
    );
    assert_eq!(
        scene.xfer.file_count(),
        crate::xfer::MAX_FILES,
        "nothing was added"
    );
    let kept = scene
        .task_inventory_files
        .get(&part)
        .expect("the entry is kept");
    let kept_name = kept.file_name.clone();
    assert!(
        !kept_name.is_empty() && !kept.data.is_empty(),
        "and the entry keeps the name and the bytes, which is what makes the retry the same \
         file rather than a second one"
    );

    let filler = scene.xfer.files_readout()[0].name.clone();
    assert!(
        matches!(
            scene.xfer.request_xfer(AGENT, 1, &filler, 0, 0, 0),
            crate::xfer::RequestOutcome::Started { .. }
        ),
        "the viewer's download starts and spends the file at 281"
    );
    assert_eq!(
        scene.xfer.file_count(),
        crate::xfer::MAX_FILES - 1,
        "and the slot is free"
    );

    apply_inbound(
        Inbound::RequestTaskInventory {
            agent: AGENT,
            local_id,
        },
        &mut scene,
        None,
    );

    let seen = replies(&feed);
    assert_eq!(
        seen.len(),
        1,
        "the later request answered with one reply — `replies` drains the feed, so this is \
         what the retry queued after the first read"
    );
    assert_eq!(
        seen[0].inventory_data.serial, 1,
        "the shadow 1545 left, which the first request wrote and the retry did not change"
    );
    let name =
        String::from_utf8(seen[0].inventory_data.filename.clone()).expect("the name is UTF-8");
    assert_eq!(
        name.trim_end_matches('\0'),
        kept_name,
        "the retry re-registered the name the first request built"
    );
    assert!(
        scene.xfer.refs_of(&kept_name).is_some(),
        "and the engine holds it"
    );
}

/// A foreign item's creator is written as the UUID alone. The stored string is not
/// that UUID: the region database's round trip writes and reads
/// `CreatorIdentification`, which for a foreign item carries the id, the profile
/// endpoint and the display name semicolon separated (`objects.rs` 1647, and the
/// load test in that file asserts the two shapes the committed store holds), and
/// writing it verbatim put all three in a field the viewer reads as one uuid.
/// Pin10 writes `item.CreatorID.ToString()` at
/// `SceneObjectPartInventory.cs` 1600, and
/// [`crate::object_properties::creator_uuid`] is this crate's own `UUID.TryParse`
/// reading of the string — the conversion the property blocks and the two identity
/// getters already use.
///
/// None of the seven recorded cases can carry this, and that is worth stating
/// because it is why the recording is byte-identical across the change: every one
/// holds a canonical lowercase nil UUID, so `creator_uuid` reproduces the stored
/// string exactly on all seven and the fixture's text does not move. The case
/// below is therefore not a fixture expectation, and the control at its end is the
/// fixture's own claim: the two representations of one UUID build one file.
#[test]
fn a_foreign_creator_string_writes_the_uuid_alone() {
    let fixture = fixture();
    let case = notecard_case(&fixture, "task_inventory_notecard");
    let part = uuid(&case.prim.uuid);
    let serial = Some(case.prim.inventory_serial);

    let mut foreign = recorded_items(&case.prim.items);
    foreign[0].creator_id =
        "00000000-0000-0000-0000-0000000000c1;https://identity.example/agent/;Some User".to_owned();
    let built = request_inventory_file(part, serial, &foreign, None, true, true);
    let (_, data) = built.registered.as_ref().expect("the file is registered");
    let text = String::from_utf8(data.clone()).expect("the registered bytes are UTF-8");

    let creators: Vec<&str> = text
        .lines()
        .filter(|line| line.starts_with("\t\tcreator_id\t"))
        // The line is `\t\tcreator_id\t<value>`, so the value is the fourth
        // tab-separated field and the only one that can carry stored text.
        .map(|line| line.split('\t').nth(3).unwrap_or(""))
        .collect();
    assert_eq!(
        creators,
        vec!["00000000-0000-0000-0000-0000000000c1"],
        "1600 writes `item.CreatorID.ToString()` and nothing else, and one item is one line"
    );
    assert!(
        !text.contains("identity.example"),
        "the profile endpoint is not in a field the viewer reads as a uuid"
    );
    assert!(
        !text.contains("Some User"),
        "nor is the display name, which the semicolon-separated form would have carried"
    );

    let mut plain = recorded_items(&case.prim.items);
    plain[0].creator_id = "00000000-0000-0000-0000-0000000000c1".to_owned();
    let built_plain = request_inventory_file(part, serial, &plain, None, true, true);
    assert_eq!(
        built_plain.registered.map(|(_, data)| data),
        built.registered.map(|(_, data)| data),
        "the two representations of the same UUID build the same file, which is what makes \
         the change byte-neutral against the recording's seven canonical creators"
    );
}
