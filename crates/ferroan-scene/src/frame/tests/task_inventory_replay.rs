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
//! Every expectation in this file is the fixture's and nothing here predicts an
//! answer. The replay cases drive [`request_inventory_file`] — the builder with
//! the part, the client and the download engine taken out of it — and compare
//! the serial, the name, the registered bytes and the five cache fields against
//! what the pin's own object left behind.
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
//! same recording.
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
//! recorded pair: the stored scene's bypass starts on (`stored_scene.rs` 2733),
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
/// it. Seven of the eight tests read it: the cached-answer test, the post's reply
/// test, the second-post test, the unknown-local-id test, the cache-retire test
/// and the name-table test all take `task_inventory_notecard`, the prim the
/// recording asks about twice, and the refusal test reads that case and
/// `task_inventory_deny_assets` beside it to compare the two asset-id arms. The
/// eighth walks `fixture.inventory_cases` itself rather than one case of it.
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

/// A stored code the two name tables do not reach answers the empty string, and
/// not the name of a code its low byte happens to match. The pin casts
/// `item.Type`, an `int` at `TaskInventoryItem.cs` 105, to the package's
/// `AssetType` at 1643 and indexes the package's own array with it, so a code
/// past the table's end throws there; Ferroan answers empty for both halves
/// rather than throw, as the module note and the crate entry both say. That claim
/// only holds if the match is on the whole `i32`: 263's low byte is the notecard's
/// 7, so a match on the low byte answers `notecard` for a code the package never
/// names, and the note is false while the test above it is green. Both tables are
/// read here on the recording's own notecard item with 263 put in each of its two
/// type fields, which is one item and so one `type` line and one `inv_type` line.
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
