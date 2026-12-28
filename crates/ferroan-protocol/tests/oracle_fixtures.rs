// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

//! Every packet fixture from the OpenMetaverse oracle round-trips through the
//! typed message structs and the Tranquillity framing rules, and every
//! recorded split datagram re-encodes to the bytes `Packet.ToBytesMultiple`
//! wrote for it.

// Integration tests are a test crate; the production lints stay on the library.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::collections::BTreeMap;
use std::fs;
use std::path::PathBuf;

use ferroan_protocol::msgs::{
    AlertMessage, BulkUpdateInventory, EstateOwnerMessage, OfflineNotification, OnlineNotification,
    alert_message::{AlertData, AlertInfo},
    bulk_update_inventory::{AgentData as BulkAgentData, FolderData, ItemData},
    estate_owner_message::{AgentData as EstateAgentData, MethodData, ParamList},
    offline_notification::AgentBlock as OfflineAgentBlock,
    online_notification::AgentBlock as OnlineAgentBlock,
};
use ferroan_protocol::packet::build_raw;
use ferroan_protocol::{Msg, parse_packet, reencode_datagram};
use serde_json::Value;
use uuid::Uuid;

fn fixtures() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../fixtures/oracle")
}

#[test]
fn the_estate_block_extension_preserves_the_openmetaverse_prefix() {
    let root = fixtures();
    let manifest: Value =
        serde_json::from_str(&fs::read_to_string(root.join("manifest.json")).unwrap()).unwrap();
    let mut seen = 0;
    for case in manifest["cases"].as_array().unwrap() {
        if case["family"].as_str() != Some("packet-extension") {
            continue;
        }
        seen += 1;
        let id = case["id"].as_str().unwrap();
        let bytes = fs::read(root.join(case["file"].as_str().unwrap())).unwrap();
        assert_eq!(reencode_datagram(&bytes).unwrap(), bytes, "{id}");
        let name = id.strip_prefix("packet-extension/").unwrap();
        let old_bytes = fs::read(root.join(format!("packet/{name}.bin"))).unwrap();
        let old = parse_packet(&old_bytes).unwrap();
        let extended = parse_packet(&bytes).unwrap();
        assert_eq!(extended.id, old.id, "{id}");
        assert!(extended.body.len() > old.body.len(), "{id}");
        assert_eq!(&extended.body[..old.body.len()], old.body, "{id}");
    }
    assert_eq!(seen, 1);
}

/// The sample id the oracle fills every Single-block UUID field with.
const SAMPLE_ID: &str = "00112233-4455-6677-8899-aabbccddeeff";

/// The Variable payload a Single block carries.
const STANDARD_DATA: [u8; 3] = [0x11, 0x22, 0x33];

fn sample_id() -> Uuid {
    Uuid::parse_str(SAMPLE_ID).unwrap()
}

/// The sample id with the block index in its last two bytes: the UUID fields
/// of the Variable blocks, so that no two blocks in one section are equal.
fn indexed_id(index: usize) -> Uuid {
    let mut bytes = *sample_id().as_bytes();
    bytes[14..].copy_from_slice(&(index as u16).to_be_bytes());
    Uuid::from_bytes(bytes)
}

/// A Variable 1 or Variable 2 payload carrying the block index, as the oracle
/// fills the Variable fields of the Variable blocks.
fn indexed_data(index: usize) -> Vec<u8> {
    vec![(index >> 8) as u8, index as u8, 0x22, 0x33]
}

/// The estate reply `LLClientView.SendEstateExperiences` (LLClientView.cs
/// 6567-6619 at Pin10) writes, rebuilt from the values
/// `SplitCases.cs`'s `SenderParms` recorded it from: the terminated method 6574
/// puts through the one-argument `Utils.StringToBytes`, the five parameters 6589
/// to 6594 fill itself, and the three stored lists 6598, 6604 and 6610 write in
/// that order, each `UUID.GetBytes()` — 16 bytes (`UUID.cs` 512-518). 251 ids
/// are 256 blocks, and at 17 bytes a block the reply is far past the wire
/// trigger, so `Packet.ToBytesMultiple` shares it over four datagrams.
fn sender_shaped_estate_reply() -> EstateOwnerMessage {
    let terminated = |text: &str| ParamList {
        parameter: ferroan_protocol::string_to_bytes_uncapped(text),
    };
    let stored = |value: u128| ParamList {
        parameter: Uuid::from_u128(value).as_bytes().to_vec(),
    };
    let mut param_list = vec![
        terminated("1234"),
        terminated("0"),
        terminated("3"),
        terminated("4"),
        terminated("244"),
    ];
    param_list.extend((1000..1003).map(stored));
    param_list.extend((2000..2004).map(stored));
    param_list.extend((3000..3244).map(stored));
    assert_eq!(param_list.len(), 256, "the sender's 5 + 251 blocks");
    EstateOwnerMessage {
        agent_data: EstateAgentData {
            agent_id: Uuid::from_u128(0x51),
            session_id: Uuid::nil(),
            transaction_id: Uuid::from_u128(9),
        },
        method_data: MethodData {
            method: ferroan_protocol::string_to_bytes_uncapped("setexperience"),
            invoice: Uuid::from_u128(0x4d),
        },
        param_list,
        omitted_trailing_blocks: 0,
    }
}

/// One recorded split case rebuilt from its name, block count and shape: the
/// datagrams [`Msg::split_datagrams`] answers for it, and whether the message
/// is a zerocoded one. The fill mirrors `PacketCases.FillSplitBlock` in the
/// oracle — Single blocks take the standard values, the Variable blocks vary
/// with their index — so a reordered, duplicated or dropped block changes the
/// bytes this test compares. `shape` is the one case where the sender's own
/// layout replaces that fill.
fn split_message(name: &str, blocks: usize, shape: Option<&str>) -> (Vec<Vec<u8>>, bool) {
    match name {
        "OnlineNotification" => {
            let msg = OnlineNotification {
                agent_block: (0..blocks)
                    .map(|i| OnlineAgentBlock {
                        agent_id: indexed_id(i),
                    })
                    .collect(),
                omitted_trailing_blocks: 0,
            };
            (
                msg.split_datagrams().unwrap(),
                OnlineNotification::ZEROCODED,
            )
        }
        "OfflineNotification" => {
            let msg = OfflineNotification {
                agent_block: (0..blocks)
                    .map(|i| OfflineAgentBlock {
                        agent_id: indexed_id(i),
                    })
                    .collect(),
                omitted_trailing_blocks: 0,
            };
            (
                msg.split_datagrams().unwrap(),
                OfflineNotification::ZEROCODED,
            )
        }
        "EstateOwnerMessage" => {
            let msg = match shape {
                Some("SendEstateExperiences") => {
                    assert_eq!(blocks, 256, "the sender's reply is one shape");
                    sender_shaped_estate_reply()
                }
                None => EstateOwnerMessage {
                    agent_data: EstateAgentData {
                        agent_id: sample_id(),
                        session_id: sample_id(),
                        transaction_id: sample_id(),
                    },
                    method_data: MethodData {
                        method: b"setexperience".to_vec(),
                        invoice: sample_id(),
                    },
                    param_list: (0..blocks)
                        .map(|i| ParamList {
                            parameter: indexed_data(i),
                        })
                        .collect(),
                    omitted_trailing_blocks: 0,
                },
                Some(other) => panic!("no split case for the {other} shape"),
            };
            (
                msg.split_datagrams().unwrap(),
                EstateOwnerMessage::ZEROCODED,
            )
        }
        "AlertMessage" => {
            let msg = AlertMessage {
                alert_data: AlertData {
                    message: STANDARD_DATA.to_vec(),
                },
                alert_info: (0..blocks)
                    .map(|i| AlertInfo {
                        message: indexed_data(i),
                        extra_params: indexed_data(i),
                    })
                    .collect(),
                omitted_trailing_blocks: 0,
            };
            (msg.split_datagrams().unwrap(), AlertMessage::ZEROCODED)
        }
        "BulkUpdateInventory" => {
            // The folders take the odd block, as the oracle splits them.
            let folders = blocks.div_ceil(2);
            let items = blocks / 2;
            let msg = BulkUpdateInventory {
                agent_data: BulkAgentData {
                    agent_id: sample_id(),
                    transaction_id: sample_id(),
                },
                folder_data: (0..folders)
                    .map(|i| FolderData {
                        folder_id: indexed_id(i),
                        parent_id: indexed_id(i),
                        type_: 0x2A,
                        name: indexed_data(i),
                    })
                    .collect(),
                item_data: (0..items)
                    .map(|i| ItemData {
                        item_id: indexed_id(i),
                        callback_id: 0x01020304,
                        folder_id: indexed_id(i),
                        creator_id: indexed_id(i),
                        owner_id: indexed_id(i),
                        group_id: indexed_id(i),
                        base_mask: 0x01020304,
                        owner_mask: 0x01020304,
                        group_mask: 0x01020304,
                        everyone_mask: 0x01020304,
                        next_owner_mask: 0x01020304,
                        group_owned: true,
                        asset_id: indexed_id(i),
                        type_: 0x2A,
                        inv_type: 0x2A,
                        flags: 0x01020304,
                        sale_type: 0x2A,
                        sale_price: 0x01020304,
                        name: indexed_data(i),
                        description: indexed_data(i),
                        creation_date: 0x01020304,
                        crc: 0x01020304,
                    })
                    .collect(),
                omitted_trailing_blocks: 0,
            };
            (
                msg.split_datagrams().unwrap(),
                BulkUpdateInventory::ZEROCODED,
            )
        }
        other => panic!("no split case for {other}"),
    }
}

/// Every recorded split datagram, rebuilt from its message and re-encoded
/// byte for byte: the message the oracle filled, [`Msg::split_datagrams`]'s
/// datagram for its index, framed by [`build_raw`] with the flags the pin
/// sends it under (`LLUDPServer.SendPacket` then `SendPacketData`). A datagram
/// the packing reaches differently — a different budget, a section order, a
/// count byte, a block dropped or repeated — does not compare equal.
#[test]
fn every_split_datagram_matches_openmetaverse() {
    let root = fixtures();
    let manifest: Value =
        serde_json::from_str(&fs::read_to_string(root.join("manifest.json")).unwrap()).unwrap();
    let mut seen = 0u32;
    let mut per_name: BTreeMap<&str, u32> = BTreeMap::new();
    let mut per_case: BTreeMap<(&str, usize), Vec<usize>> = BTreeMap::new();
    for case in manifest["cases"].as_array().unwrap() {
        if case["family"].as_str() != Some("split") {
            continue;
        }
        seen += 1;
        let id = case["id"].as_str().unwrap();
        let params = &case["params"];
        let name = params["name"].as_str().unwrap();
        let blocks = params["blocks"].as_u64().unwrap() as usize;
        let index = params["index"].as_u64().unwrap() as usize;
        let datagrams = params["datagrams"].as_u64().unwrap() as usize;
        let zerocoded = params["zerocoded"].as_bool().unwrap();
        let bytes = fs::read(root.join(case["file"].as_str().unwrap())).unwrap();

        let (split, coded) = split_message(name, blocks, params["shape"].as_str());
        assert_eq!(coded, zerocoded, "{id}: the message's zerocoded flag");
        assert_eq!(split.len(), datagrams, "{id}: the datagram count");
        assert!(
            index < split.len(),
            "{id}: datagram {index} of {}",
            split.len()
        );
        assert!(
            (7..=1400).contains(&bytes.len()),
            "{id}: {} bytes",
            bytes.len()
        );

        let parsed = parse_packet(&bytes).unwrap_or_else(|error| panic!("{id}: {error}"));
        assert!(parsed.extra.is_empty(), "{id}: the extra header");
        assert_eq!(parsed.sequence, 0, "{id}: the sequence");
        assert!(parsed.acks.is_empty(), "{id}: the appended acks");
        assert!(parsed.reliable(), "{id}: the reliable flag");

        let mut out = Vec::new();
        build_raw(
            &split[index],
            zerocoded,
            parsed.sequence,
            true,
            false,
            &parsed.acks,
            &mut out,
        );
        assert_eq!(out, bytes, "{id}");

        *per_name.entry(name).or_insert(0) += 1;
        per_case.entry((name, blocks)).or_default().push(index);
    }

    assert_eq!(seen, 93, "saw {seen} split fixtures");
    let expected: BTreeMap<&str, u32> = [
        ("AlertMessage", 8),
        ("BulkUpdateInventory", 33),
        ("EstateOwnerMessage", 12),
        ("OfflineNotification", 20),
        ("OnlineNotification", 20),
    ]
    .into_iter()
    .collect();
    assert_eq!(per_name, expected, "the datagrams per message");
    for ((name, blocks), mut indices) in per_case {
        indices.sort_unstable();
        let whole: Vec<usize> = (0..indices.len()).collect();
        assert_eq!(
            indices, whole,
            "{name} with {blocks} blocks: the datagram indices"
        );
    }
}

#[test]
fn every_packet_matches_openmetaverse() {
    let root = fixtures();
    let manifest: Value =
        serde_json::from_str(&fs::read_to_string(root.join("manifest.json")).unwrap()).unwrap();
    let mut seen = 0u32;
    for case in manifest["cases"].as_array().unwrap() {
        if case["family"].as_str() != Some("packet") {
            continue;
        }
        seen += 1;
        let id = case["id"].as_str().unwrap();
        let file = root.join(case["file"].as_str().unwrap());
        let bytes = fs::read(&file).unwrap();
        let again = reencode_datagram(&bytes).unwrap_or_else(|error| panic!("{id}: {error}"));
        assert_eq!(again, bytes, "{id}");
    }
    assert_eq!(seen, 478, "saw {seen} packet fixtures");
}
