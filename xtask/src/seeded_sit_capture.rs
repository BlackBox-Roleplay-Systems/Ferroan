// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

//! The seeded sit-target capture on one Pin10 region (Q198b). The published
//! fixture keeps the rider's viewer stream of the explicit-target sit
//! exchange: the seeded prim's full update, the `AgentRequestSit`, the
//! `AvatarSitResponse` C# answered with the prim's own sit target rather than
//! the request's offset (`ScenePresence.cs` 3503-3507), the seated block
//! broadcast (3561, 4455-4472) and the rider's `AgentSit` confirmation the
//! pin's `IsSitting` guard ignores (3800-3801).
//!
//! The seeded prim is `fixtures/seeded-sit/sit.sql`; every literal this file
//! checks against the capture comes from that store, so the capture is the
//! pinned C#'s answer to a known input. Each decoded datagram re-encodes byte
//! for byte before it is filtered or redacted, as the seated-cross extractor
//! does.

use super::{MAX_CAPTURE, Message, bounded};
use crate::live::{ESTATE_OWNER, REGION_UUID};
use ferroan_capture::{Kind, Record, read_capture, write_capture};
use ferroan_protocol::msgs::{
    AgentMovementComplete, AgentRequestSit, AgentSit, AvatarSitResponse, ImprovedTerseObjectUpdate,
    KillObject, ObjectUpdate, UseCircuitCode,
};
use ferroan_protocol::{Msg, parse_packet};
use serde_json::Value;
use std::{collections::BTreeSet, fs, path::Path};
use uuid::Uuid;

/// The seeded sit-target prim of `fixtures/seeded-sit/sit.sql`.
const SIT_PRIM: Uuid = Uuid::from_u128(0x65000000_0000_4000_8000_00000000000d);
/// The rider's published alias, the same alias the seated-cross fixture uses
/// for the harness owner.
const RIDER: Uuid = Uuid::from_u128(100);

/// The seeded sit target offset, `sit.sql`'s `SitTargetOffsetX/Y/Z`.
const SEEDED_SIT_POSITION: [f32; 3] = [0.75, -1.5, 2.25];
/// The seeded sit target rotation's stored x, y and z, `sit.sql`. The wire
/// carries the three and reconstructs w, which for this unit quaternion is
/// also 0.5.
const SEEDED_SIT_ROTATION: [f32; 3] = [0.5, 0.5, 0.5];
/// The seeded camera offsets, `sit.sql`. Opposite between eye and at on every
/// axis, so an eye/at swap reddens the capture.
const SEEDED_CAMERA_EYE: [f32; 3] = [0.125, 0.25, -0.5];
const SEEDED_CAMERA_AT: [f32; 3] = [-0.125, -0.25, 0.5];
/// The request offset the bot sends, distinct from the seeded sit target on
/// every axis (`tools/bot/src/seeded_sit.rs`). The answered response must
/// carry the target instead, which is what makes the capture prove the
/// explicit-target branch.
const REQUEST_OFFSET: [f32; 3] = [1.5, -2.25, 3.125];
/// The seeded prim's stored group position, `sit.sql`.
const SEEDED_GROUP_POSITION: [f32; 3] = [142.0, 128.0, 40.0];
/// The group-relative seat pose `HandleAgentSit`'s legacy branch (3835-3866)
/// writes for the seeded target: the target (0.75, -1.5, 2.25) minus its up
/// axis (1, 0, 0) times the empirical 0.05, plus `SIT_TARGET_ADJUSTMENT`
/// (0, 0, 0.4). The capture's seated block carries it, which is what ties the
/// seat to the pinned C# and not only to the arithmetic.
const SEEDED_SEAT_POSE: [f32; 3] = [0.70, -1.5, 2.65];
/// `world::PCODE_AVATAR` in ferroan-bot; the agent's part code.
const PCODE_AVATAR: u8 = 47;

fn read(path: &Path) -> Result<Vec<Record>, String> {
    read_capture(&bounded(path, MAX_CAPTURE)?).map_err(|e| e.to_string())
}

fn write(path: &Path, data: &[u8]) -> Result<(), String> {
    fs::write(path, data).map_err(|e| format!("{}: {e}", path.display()))
}

fn same(value: [f32; 3], expected: [f32; 3]) -> bool {
    value
        .iter()
        .zip(expected)
        .all(|(a, b)| (a - b).abs() < 1.0e-6)
}

/// The rider's viewer stream, redacted and filtered to the exchange.
fn viewer(records: Vec<Record>) -> Result<Vec<Record>, String> {
    let mut selected = Vec::new();
    let mut locals = BTreeSet::new();
    let mut session: Option<Uuid> = None;
    let mut pinned = false;
    let mut prim_local: Option<u32> = None;
    let mut saw_request = false;
    let mut saw_response = false;
    let mut saw_confirm = false;
    let mut saw_seated = false;
    let agent: Uuid = ESTATE_OWNER.parse().map_err(|_| "bad harness owner")?;
    let original_owner = agent;
    let version = format!("+{} ", &ferroan_http::REFERENCE_TRANQUILLITY_REVISION[..10]);
    for record in records {
        let packet = parse_packet(&record.bytes).map_err(|e| e.to_string())?;
        let bytes = match (record.kind, packet.id) {
            (Kind::UdpIn, UseCircuitCode::ID) => {
                let circuit = packet
                    .decode::<UseCircuitCode>()
                    .map_err(|e| e.to_string())?
                    .circuit_code;
                if circuit.id != agent {
                    continue;
                }
                if circuit.session_id.is_nil() || session.is_some_and(|id| id != circuit.session_id)
                {
                    return Err("the capture has another viewer circuit".into());
                }
                session = Some(circuit.session_id);
                continue;
            }
            (Kind::UdpOut, AgentMovementComplete::ID) => {
                let arrival = packet
                    .decode::<AgentMovementComplete>()
                    .map_err(|e| e.to_string())?;
                if arrival.agent_data.agent_id != agent {
                    continue;
                }
                let channel = std::str::from_utf8(&arrival.sim_data.channel_version)
                    .map_err(|_| "invalid arrival channel")?;
                if Some(arrival.agent_data.session_id) != session
                    || !channel.starts_with("OpenSim-NGC Tranquillity ")
                    || !channel.contains(&version)
                {
                    return Err(
                        "arrival does not identify this viewer and the pinned C# build".into(),
                    );
                }
                pinned = true;
                continue;
            }
            (Kind::UdpOut, ObjectUpdate::ID) => {
                let mut update =
                    super::object_cross::decode_original::<ObjectUpdate>(&packet, &record.bytes)?;
                update.object_data.retain(|block| {
                    // The seeded prim and the rider's own avatar. Every other
                    // block in the region's broadcasts is not this exchange.
                    block.full_id == SIT_PRIM || block.full_id == agent
                });
                if update.object_data.is_empty() {
                    continue;
                }
                let mut seated_parent = None;
                for block in &mut update.object_data {
                    locals.insert(block.id);
                    if block.full_id == SIT_PRIM {
                        if block.parent_id != 0 {
                            return Err("the seeded prim arrived parented".into());
                        }
                        prim_local = Some(block.id);
                    } else if block.full_id == agent {
                        if block.p_code == PCODE_AVATAR && block.parent_id != 0 {
                            seated_parent = Some(block.parent_id);
                        }
                        block.full_id = RIDER;
                    }
                    if block.owner_id == original_owner {
                        block.owner_id = RIDER;
                    } else if !block.owner_id.is_nil() && block.owner_id != agent {
                        return Err("unexpected owner in viewer capture".into());
                    }
                }
                if let Some(parent) = seated_parent {
                    if prim_local.is_none() || prim_local != Some(parent) {
                        return Err("the seated block's parent is not the seeded prim".into());
                    }
                    if !saw_response {
                        return Err("the seated block arrived before the sit response".into());
                    }
                    saw_seated = true;
                }
                super::object_cross::project(&packet, &update)
            }
            (Kind::UdpIn, AgentRequestSit::ID) => {
                let mut sit = super::object_cross::decode_original::<AgentRequestSit>(
                    &packet,
                    &record.bytes,
                )?;
                if sit.agent_data.agent_id != agent {
                    continue;
                }
                if Some(sit.agent_data.session_id) != session
                    || sit.target_object.target_id != SIT_PRIM
                {
                    return Err("the sit request is not the rider on the seeded prim".into());
                }
                if saw_request {
                    return Err("more than one sit request in the capture".into());
                }
                if !same(sit.target_object.offset.to_array(), REQUEST_OFFSET) {
                    return Err("the sit request does not carry the bot's distinct offset".into());
                }
                saw_request = true;
                sit.agent_data.agent_id = RIDER;
                sit.agent_data.session_id = Uuid::nil();
                super::object_cross::project(&packet, &sit)
            }
            (Kind::UdpOut, AvatarSitResponse::ID) => {
                let response = super::object_cross::decode_original::<AvatarSitResponse>(
                    &packet,
                    &record.bytes,
                )?;
                if response.sit_object.id != SIT_PRIM {
                    continue;
                }
                if !saw_request {
                    return Err("the sit response arrived before the request".into());
                }
                if saw_response {
                    return Err("more than one sit response in the capture".into());
                }
                let transform = &response.sit_transform;
                if !transform.auto_pilot {
                    return Err("the sit response's autopilot is not true".into());
                }
                // The explicit-target branch (3503-3507): the response
                // carries the prim's sit target, not the request's offset.
                if !same(transform.sit_position.to_array(), SEEDED_SIT_POSITION) {
                    return Err(format!(
                        "the sit response carries {:?}, not the seeded sit target {SEEDED_SIT_POSITION:?}",
                        transform.sit_position.to_array()
                    ));
                }
                if !same(
                    [
                        transform.sit_rotation.to_array()[0],
                        transform.sit_rotation.to_array()[1],
                        transform.sit_rotation.to_array()[2],
                    ],
                    SEEDED_SIT_ROTATION,
                ) {
                    return Err("the sit response's rotation is not the seeded rotation".into());
                }
                if !same(transform.camera_eye_offset.to_array(), SEEDED_CAMERA_EYE) {
                    return Err("the sit response's eye offset is not the seeded one".into());
                }
                if !same(transform.camera_at_offset.to_array(), SEEDED_CAMERA_AT) {
                    return Err("the sit response's at offset is not the seeded one".into());
                }
                if !transform.force_mouselook {
                    return Err("the sit response's mouselook flag is not true".into());
                }
                saw_response = true;
                super::object_cross::project(&packet, &response)
            }
            (Kind::UdpIn, AgentSit::ID) => {
                let mut sit =
                    super::object_cross::decode_original::<AgentSit>(&packet, &record.bytes)?;
                if sit.agent_data.agent_id != agent {
                    continue;
                }
                if Some(sit.agent_data.session_id) != session {
                    return Err("AgentSit is not the rider".into());
                }
                if !saw_request {
                    return Err("the confirmation arrived before the request".into());
                }
                saw_confirm = true;
                sit.agent_data.agent_id = RIDER;
                sit.agent_data.session_id = Uuid::nil();
                super::object_cross::project(&packet, &sit)
            }
            (Kind::UdpOut, ImprovedTerseObjectUpdate::ID) => {
                let mut terse = super::object_cross::decode_original::<ImprovedTerseObjectUpdate>(
                    &packet,
                    &record.bytes,
                )?;
                let mut parts = Vec::new();
                for part in terse.object_data {
                    let id = ferroan_protocol::Reader::new(&part.data)
                        .u32()
                        .map_err(|e| e.to_string())?;
                    if locals.contains(&id) {
                        parts.push(part);
                    }
                }
                if parts.is_empty() {
                    continue;
                }
                terse.object_data = parts;
                super::object_cross::project(&packet, &terse)
            }
            (Kind::UdpOut, KillObject::ID) => {
                let mut kills =
                    super::object_cross::decode_original::<KillObject>(&packet, &record.bytes)?;
                kills.object_data.retain(|block| locals.contains(&block.id));
                if kills.object_data.is_empty() {
                    continue;
                }
                super::object_cross::project(&packet, &kills)
            }
            _ => continue,
        };
        selected.push(Record { bytes, ..record });
    }
    if session.is_none() || !pinned {
        return Err("viewer capture is missing its circuit or pinned arrival".into());
    }
    if !(saw_request && saw_response && saw_confirm && saw_seated) {
        return Err(format!(
            "the capture is missing part of the exchange (request {saw_request}, response {saw_response}, confirmation {saw_confirm}, seated {saw_seated})"
        ));
    }
    Ok(selected)
}

/// The rider's login access query on the home region, through the proxy.
fn login_query(records: &[Record], viewer: &str, region: &str) -> Result<(), String> {
    let path = format!("/agent/{viewer}/{region}/");
    let mut seen = 0u32;
    for record in records.iter().filter(|r| r.kind == Kind::HttpRequest) {
        let request = Message::parse(&record.bytes)?;
        if request.method != "QUERYACCESS" {
            continue;
        }
        let got = request.path.split('?').next().unwrap_or_default();
        if got != path {
            continue;
        }
        let fields: Value = serde_json::from_str(&request.text()?)
            .map_err(|_| "the access query is not JSON".to_string())?;
        if fields["viaTeleport"] != true {
            continue;
        }
        seen += 1;
    }
    if seen == 1 {
        Ok(())
    } else {
        Err(format!(
            "expected one login access query for {viewer}, saw {seen}"
        ))
    }
}

pub(in crate::grid) fn extract(run: &Path) -> Result<String, String> {
    let dir = run.join("seeded-sit");
    fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let udp = read(&run.join("capture-udp.cap"))?;
    let home_http = read(&run.join("proxy-home.cap"))?;
    login_query(&home_http, ESTATE_OWNER, REGION_UUID)?;
    let rider = viewer(udp)?;
    write(
        &dir.join("rider-sit.cap"),
        &write_capture(&rider).map_err(|e| e.to_string())?,
    )?;
    replay(&dir)?;
    Ok(format!(
        "seeded sit: the explicit-target exchange on the rider's circuit; fixture in {}",
        dir.display()
    ))
}

/// Re-read the published fixture and check the exchange it keeps: the seeded
/// prim's own update, the request with the bot's distinct offset, the
/// response with the seeded sit target, the seated block on the seeded prim
/// and the confirmation, all under the rider's alias and a nil session.
fn replay(dir: &Path) -> Result<(), String> {
    let records = read(&dir.join("rider-sit.cap"))?;
    let mut saw_request = false;
    let mut saw_response = false;
    let mut saw_confirm = false;
    let mut saw_seated = false;
    let mut prim_local: Option<u32> = None;
    for record in records {
        let packet = parse_packet(&record.bytes).map_err(|e| e.to_string())?;
        match (record.kind, packet.id) {
            (Kind::UdpOut, ObjectUpdate::ID) => {
                let update = packet.decode::<ObjectUpdate>().map_err(|e| e.to_string())?;
                for block in update.object_data {
                    if block.full_id == SIT_PRIM {
                        // The ObjectUpdate OwnerID is the looped-sound muting
                        // hack (message_template.msg ObjectData): it carries the
                        // owner only for a non-null sound. This prim's sound is
                        // the nil UUID, so the C# sends a nil owner and the
                        // fixture holds no owner UUID for it.
                        if block.parent_id != 0 || !block.owner_id.is_nil() {
                            return Err(format!(
                                "the seeded prim's update differs (parent {:08}, owner {})",
                                block.parent_id, block.owner_id
                            ));
                        }
                        let position = full_prim_position(&block.object_data)?;
                        if !same(position, SEEDED_GROUP_POSITION) {
                            return Err(format!(
                                "the seeded prim arrived at {position:?}, not the stored site"
                            ));
                        }
                        prim_local = Some(block.id);
                    } else if block.full_id == RIDER {
                        if block.owner_id != RIDER && !block.owner_id.is_nil() {
                            return Err("unexpected owner on the rider's block".into());
                        }
                        if block.p_code == PCODE_AVATAR && block.parent_id != 0 {
                            if prim_local != Some(block.parent_id) {
                                return Err(
                                    "the seated block's parent is not the seeded prim".into()
                                );
                            }
                            // The seated block rests at the legacy seat pose
                            // for the seeded target, not only on the prim: the
                            // pose ties the capture to the seed arithmetic.
                            let seat = avatar_seat_position(&block.object_data)?;
                            if !seat
                                .iter()
                                .zip(SEEDED_SEAT_POSE)
                                .all(|(value, expected)| (value - expected).abs() < 1.0e-4)
                            {
                                return Err(format!(
                                    "the seated block rests at {seat:?}, not the legacy pose {SEEDED_SEAT_POSE:?}"
                                ));
                            }
                            saw_seated = true;
                        }
                    } else {
                        return Err("unexpected object in the viewer capture".into());
                    }
                }
            }
            (Kind::UdpIn, AgentRequestSit::ID) => {
                let sit = packet
                    .decode::<AgentRequestSit>()
                    .map_err(|e| e.to_string())?;
                if sit.agent_data.agent_id != RIDER
                    || sit.agent_data.session_id != Uuid::nil()
                    || sit.target_object.target_id != SIT_PRIM
                    || !same(sit.target_object.offset.to_array(), REQUEST_OFFSET)
                {
                    return Err("the sit request differs".into());
                }
                saw_request = true;
            }
            (Kind::UdpOut, AvatarSitResponse::ID) => {
                let response = packet
                    .decode::<AvatarSitResponse>()
                    .map_err(|e| e.to_string())?;
                let transform = &response.sit_transform;
                if response.sit_object.id != SIT_PRIM
                    || !transform.auto_pilot
                    || !same(transform.sit_position.to_array(), SEEDED_SIT_POSITION)
                    || !transform.force_mouselook
                    || !same(transform.camera_eye_offset.to_array(), SEEDED_CAMERA_EYE)
                    || !same(transform.camera_at_offset.to_array(), SEEDED_CAMERA_AT)
                {
                    return Err("the sit response differs".into());
                }
                let rotation = transform.sit_rotation.to_array();
                if !same([rotation[0], rotation[1], rotation[2]], SEEDED_SIT_ROTATION) {
                    return Err("the sit response's rotation differs".into());
                }
                if !saw_request {
                    return Err("the response precedes the request".into());
                }
                saw_response = true;
            }
            (Kind::UdpIn, AgentSit::ID) => {
                let sit = packet.decode::<AgentSit>().map_err(|e| e.to_string())?;
                if sit.agent_data.agent_id != RIDER || sit.agent_data.session_id != Uuid::nil() {
                    return Err("the confirmation differs".into());
                }
                if !saw_response {
                    return Err("the confirmation precedes the response".into());
                }
                saw_confirm = true;
            }
            (Kind::UdpOut, ImprovedTerseObjectUpdate::ID) | (Kind::UdpOut, KillObject::ID) => {}
            _ => return Err("unexpected viewer capture record".into()),
        }
    }
    if !(saw_request && saw_response && saw_confirm && saw_seated) || prim_local.is_none() {
        return Err(format!(
            "the fixture is missing part of the exchange (request {saw_request}, response {saw_response}, confirmation {saw_confirm}, seated {saw_seated})"
        ));
    }
    Ok(())
}

/// Full prim updates store an uncompressed position in the first twelve bytes.
fn full_prim_position(data: &[u8]) -> Result<[f32; 3], String> {
    if data.len() != 60 {
        return Err("expected full prim motion data".into());
    }
    ferroan_protocol::Reader::new(data)
        .vec3()
        .map(|position| position.to_array())
        .map_err(|e| e.to_string())
}

/// The seated avatar block's group-relative seat offset: the 76-byte avatar
/// `ObjectData`'s `OffsetPosition`, the three f32s at byte 16, after the foot
/// plane (`CreateAvatarUpdateBlock`, `LLClientView.cs` 7507).
fn avatar_seat_position(data: &[u8]) -> Result<[f32; 3], String> {
    if data.len() != 76 {
        return Err("expected the 76-byte avatar object data".into());
    }
    ferroan_protocol::Reader::new(&data[16..28])
        .vec3()
        .map(|position| position.to_array())
        .map_err(|e| e.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;
    use sha2::{Digest, Sha256};

    const FILES: &[&str] = &["rider-sit.cap"];

    #[test]
    fn replay_pin10_seeded_sit_target_exchange() {
        let dir = crate::repo_root().join("fixtures/seeded-sit");
        replay(&dir).expect("seeded sit replay");
        let mut hashes = String::new();
        for name in FILES {
            let bytes = bounded(&dir.join(name), MAX_CAPTURE).unwrap();
            hashes.push_str(&format!("{:x}  {name}\n", Sha256::digest(&bytes)));
        }
        let expected = fs::read_to_string(dir.join("SHA256SUMS")).unwrap();
        assert_eq!(hashes, expected.replace("\r\n", "\n"));
    }

    #[test]
    fn one_byte_in_the_sit_datagram_fails_reencode() {
        let records = read(&crate::repo_root().join("fixtures/seeded-sit/rider-sit.cap")).unwrap();
        let mut record = records
            .iter()
            .find(|r| parse_packet(&r.bytes).unwrap().id == AgentRequestSit::ID)
            .unwrap()
            .clone();
        // The extra-header length grows by one and a byte joins the extra
        // header, so the payload still parses but the rebuilt datagram —
        // which frames no extra header — cannot match the mutated bytes.
        record.bytes[5] = record.bytes[5].wrapping_add(1);
        record.bytes.insert(6, 42);
        let error = viewer(vec![record]).unwrap_err();
        assert!(
            error.contains("does not re-encode byte for byte"),
            "{error}"
        );
    }

    /// The LLUDP wire order of a uuid: the first three groups little-endian
    /// and the last eight big-endian, the order the protocol's LLUUID codec
    /// writes.
    fn wire_order(uuid: Uuid) -> [u8; 16] {
        let b = uuid.as_bytes();
        let mut wire = [0u8; 16];
        wire[0] = b[3];
        wire[1] = b[2];
        wire[2] = b[1];
        wire[3] = b[0];
        wire[4] = b[5];
        wire[5] = b[4];
        wire[6] = b[7];
        wire[7] = b[6];
        wire[8..].copy_from_slice(&b[8..]);
        wire
    }

    /// Whether `bytes` carries `uuid` in either the wire or the big-endian
    /// order. The kept terse and kill payloads pass through the extractor
    /// byte-for-byte, so the published fixture is scanned whole and not only
    /// on the decoded fields.
    fn carries(bytes: &[u8], uuid: Uuid) -> bool {
        let big: &[u8] = uuid.as_bytes();
        let wire = wire_order(uuid);
        let wire: &[u8] = &wire;
        bytes
            .windows(16)
            .any(|window| window == big || window == wire)
    }

    #[test]
    fn the_published_fixture_carries_no_real_identifier() {
        let owner: Uuid = ESTATE_OWNER.parse().unwrap();
        // The scan is not vacuous: it finds the owner's uuid in either order
        // when a buffer carries it. The seeded prim's own uuid is not a raw
        // anchor — its long zero runs are zero-coded out of the datagram — so
        // the proof is a buffer the test fills itself.
        let mut big = vec![0xa5u8; 20];
        big[2..18].copy_from_slice(owner.as_bytes());
        assert!(carries(&big, owner), "the scan misses the big-endian owner");
        let mut wire = vec![0xa5u8; 20];
        wire[2..18].copy_from_slice(&wire_order(owner));
        assert!(
            carries(&wire, owner),
            "the scan misses the wire-order owner"
        );

        // The published fixture carries the owner's uuid in no record's raw
        // bytes, the terse and kill payloads the extractor passes through
        // included. The owner has no zero byte, so zero-coding leaves it whole
        // and a leak would show up here.
        let records = read(&crate::repo_root().join("fixtures/seeded-sit/rider-sit.cap")).unwrap();
        assert!(!records.is_empty(), "the fixture is empty");
        for record in &records {
            assert!(
                !carries(&record.bytes, owner),
                "the estate owner's uuid survives in the published fixture"
            );
        }
    }
}
