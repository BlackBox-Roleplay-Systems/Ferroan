// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

//! Extract the riderless linkset edits from the two region proxies and UDP
//! captures. Raw grid traffic stays in scratch; only this object's data leaves it.
//!
//! With a Ferroan home (Q77, `--region ferroan`), [`compare_ferroan`] checks
//! both legs: the eastbound object POST the C# neighbour's proxy recorded
//! against the Pin8 capture, the neighbour viewer's arrival, and the home
//! viewer's silence after the edit (Q77); the return POST the home-facing
//! proxy recorded against the riderless westbound capture, the home viewer's
//! arrival at (248, 128, 40) with the child linked to it, and the two
//! stores' fate of the source (Q78).

use super::{MAX_CAPTURE, Message, bounded, paired};
use crate::grid::{HOME_NAME, NEIGHBOUR_NAME};
use crate::live::{CHAT_USER, ESTATE_OWNER};
use ferroan_capture::{Kind, Record, read_capture, write_capture};
use ferroan_protocol::msgs::{
    AgentMovementComplete, ImprovedTerseObjectUpdate, KillObject, MultipleObjectUpdate,
    ObjectUpdate, UseCircuitCode,
};
use ferroan_protocol::{IncomingPacket, Msg, PacketFlags, Writer, packet::build_raw, parse_packet};
use std::{collections::BTreeSet, fs, path::Path};
use uuid::Uuid;

const ROOT: Uuid = Uuid::from_u128(0x65000000_0000_4000_8000_000000000001);
const CHILD: Uuid = Uuid::from_u128(ROOT.as_u128() + 1);
const OWNER: Uuid = Uuid::from_u128(100);

fn read(path: &Path) -> Result<Vec<Record>, String> {
    read_capture(&bounded(path, MAX_CAPTURE)?).map_err(|e| e.to_string())
}

fn write(path: &Path, data: &[u8]) -> Result<(), String> {
    fs::write(path, data).map_err(|e| format!("{}: {e}", path.display()))
}

fn exchange(records: &[Record], dest: &str) -> Result<(String, String), String> {
    let (viewer, region) = if dest == HOME_NAME {
        (ESTATE_OWNER, crate::live::REGION_UUID)
    } else {
        (CHAT_USER, crate::grid::NEIGHBOUR_UUID)
    };
    let login_path = format!("/agent/{viewer}/{region}/");
    let mut login_seen = false;
    let object_path = format!("/object/{ROOT}/");
    let mut exchange = None;
    for (index, r) in records
        .iter()
        .enumerate()
        .filter(|(_, r)| r.kind == Kind::HttpRequest)
    {
        let req = Message::parse(&r.bytes)?;
        let path = req.path.split('?').next().unwrap_or_default();
        if req.method == "QUERYACCESS" {
            if path != login_path || exchange.is_some() || login_seen {
                return Err("unexpected access query outside the viewer's login".into());
            }
            let request = super::json_body(&req, "login access query")?;
            if request["viaTeleport"] != true {
                return Err("access query did not belong to a login".into());
            }
            login_seen = true;
        }
        if !path.starts_with("/object/") {
            continue;
        }
        if exchange.is_some() || req.method != "POST" || path != object_path || path != req.path {
            return Err("expected one unadorned object POST per destination".into());
        }
        if !login_seen {
            return Err("missing viewer access evidence before the object transfer".into());
        }
        let res = paired(records, index)?;
        let body = req.text()?;
        let fields: serde_json::Value = serde_json::from_str(&body).map_err(|e| e.to_string())?;
        if fields["destination_name"] != dest || res.status != Some(200) || res.text()? != "True" {
            return Err("wrong destination or unsuccessful object POST".into());
        }
        let body = body.replace(ESTATE_OWNER, &OWNER.to_string());
        let request = format!(
            "POST {path} HTTP/1.1\r\nContent-Type: {}\r\n\r\n{body}",
            req.content_type
        );
        let response = format!(
            "HTTP/1.1 200 OK\r\nContent-Type: {}\r\n\r\n{}",
            res.content_type,
            res.text()?
        );
        exchange = Some((request, response));
    }
    exchange.ok_or_else(|| format!("{dest} received no object POST"))
}

pub(in crate::grid) fn project<M: Msg>(packet: &IncomingPacket, msg: &M) -> Vec<u8> {
    let mut body = Writer::new();
    M::ID.encode(&mut body.buf);
    msg.encode_body(&mut body);
    let mut bytes = Vec::new();
    build_raw(
        &body.buf,
        packet.flags & PacketFlags::ZEROCODED != 0,
        packet.sequence,
        packet.reliable(),
        packet.resent(),
        &packet.acks,
        &mut bytes,
    );
    bytes
}

pub(in crate::grid) fn decode_original<M: Msg>(
    packet: &IncomingPacket,
    bytes: &[u8],
) -> Result<M, String> {
    let decoded = packet.decode::<M>().map_err(|e| e.to_string())?;
    if project(packet, &decoded) != bytes {
        return Err(format!(
            "captured {:?} sequence {} does not re-encode byte for byte",
            packet.id, packet.sequence
        ));
    }
    Ok(decoded)
}

fn viewer(records: Vec<Record>, agent: Uuid, alias: Uuid) -> Result<Vec<Record>, String> {
    let mut selected = Vec::new();
    let mut locals = BTreeSet::new();
    let original_owner: Uuid = ESTATE_OWNER.parse().map_err(|_| "bad harness owner")?;
    let mut session = None;
    let mut pinned_arrival = false;
    let version = format!("+{} ", &ferroan_http::REFERENCE_TRANQUILLITY_REVISION[..10]);
    for record in records {
        let packet = parse_packet(&record.bytes).map_err(|e| e.to_string())?;
        let bytes = match (record.kind, packet.id) {
            (Kind::UdpIn, UseCircuitCode::ID) => {
                let circuit = packet
                    .decode::<UseCircuitCode>()
                    .map_err(|e| e.to_string())?
                    .circuit_code;
                if circuit.id != agent
                    || circuit.session_id.is_nil()
                    || session.is_some_and(|id| id != circuit.session_id)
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
                let channel = std::str::from_utf8(&arrival.sim_data.channel_version)
                    .map_err(|_| "invalid arrival channel")?;
                if arrival.agent_data.agent_id != agent
                    || Some(arrival.agent_data.session_id) != session
                    || !channel.starts_with("OpenSim-NGC Tranquillity ")
                    || !channel.contains(&version)
                {
                    return Err(
                        "arrival does not identify this viewer and the pinned C# build".into(),
                    );
                }
                pinned_arrival = true;
                continue;
            }
            (Kind::UdpOut, ObjectUpdate::ID) => {
                let mut update = decode_original::<ObjectUpdate>(&packet, &record.bytes)?;
                update
                    .object_data
                    .retain(|b| matches!(b.full_id, ROOT | CHILD));
                if update.object_data.is_empty() {
                    continue;
                }
                for b in &mut update.object_data {
                    locals.insert(b.id);
                    if b.owner_id == original_owner {
                        b.owner_id = OWNER;
                    } else if !b.owner_id.is_nil() {
                        return Err("unexpected owner in viewer capture".into());
                    }
                }
                project(&packet, &update)
            }
            (Kind::UdpIn, MultipleObjectUpdate::ID) => {
                let mut edit = decode_original::<MultipleObjectUpdate>(&packet, &record.bytes)?;
                if !pinned_arrival
                    || Some(edit.agent_data.session_id) != session
                    || edit.agent_data.agent_id != agent
                    || edit.object_data.len() != 1
                    || !locals.contains(&edit.object_data[0].object_local_id)
                {
                    return Err(
                        "edit did not come from the expected viewer for the captured linkset"
                            .into(),
                    );
                }
                edit.agent_data.agent_id = alias;
                edit.agent_data.session_id = Uuid::nil();
                project(&packet, &edit)
            }
            (Kind::UdpOut, ImprovedTerseObjectUpdate::ID) => {
                let mut terse =
                    decode_original::<ImprovedTerseObjectUpdate>(&packet, &record.bytes)?;
                let mut parts = Vec::new();
                for part in terse.object_data {
                    let id = ferroan_protocol::Reader::new(&part.data)
                        .u32()
                        .map_err(|e| e.to_string())?;
                    if locals.contains(&id) && part.data.get(5) == Some(&0) {
                        parts.push(part);
                    }
                }
                if parts.is_empty() {
                    continue;
                }
                terse.object_data = parts;
                project(&packet, &terse)
            }
            (Kind::UdpOut, KillObject::ID) => {
                let mut kills = decode_original::<KillObject>(&packet, &record.bytes)?;
                kills.object_data.retain(|b| locals.contains(&b.id));
                if kills.object_data.is_empty() {
                    continue;
                }
                project(&packet, &kills)
            }
            _ => continue,
        };
        selected.push(Record { bytes, ..record });
    }
    Ok(selected)
}

pub(in crate::grid) fn extract(run: &Path) -> Result<String, String> {
    let dir = run.join("object-cross");
    fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    for (side, name, direction, agent, alias, udp) in [
        (
            "home",
            HOME_NAME,
            "westbound",
            ESTATE_OWNER,
            OWNER,
            "capture-udp.cap",
        ),
        (
            "neighbour",
            NEIGHBOUR_NAME,
            "eastbound",
            CHAT_USER,
            Uuid::from_u128(101),
            "capture-udp-neighbour.cap",
        ),
    ] {
        let http = read(&run.join(format!("proxy-{side}.cap")))?;
        let (req, res) = exchange(&http, name)?;
        let events = viewer(
            read(&run.join(udp))?,
            agent.parse().map_err(|_| "bad harness account")?,
            alias,
        )?;
        write(
            &dir.join(format!("{direction}.request.http")),
            req.as_bytes(),
        )?;
        write(
            &dir.join(format!("{direction}.response.http")),
            res.as_bytes(),
        )?;
        write(
            &dir.join(format!("{side}.cap")),
            &write_capture(&events).map_err(|e| e.to_string())?,
        )?;
    }
    replay(&dir)?;
    Ok(format!(
        "object cross: two object POSTs, no object access query; fixture in {}",
        dir.display()
    ))
}

/// One leg's POST, with each run's local ids replaced by names: the root's
/// and child's `LocalId`, and the child's `ParentID`. Everything else must
/// match the capture byte for byte, the sample-age keys included: the
/// exemption [`strip_sample_age_keys`] carries belongs to one leg's sender
/// alone and [`compare_leg`] applies it, so a key turning up in a POST whose
/// sender does not write it fails the comparison rather than being dropped
/// from both sides.
fn normalized_post(request: &str) -> Result<String, String> {
    let message = Message::parse(request.as_bytes())?;
    let body: serde_json::Value =
        serde_json::from_str(&message.text()?).map_err(|e| e.to_string())?;
    let xml = body["sog"].as_str().ok_or("object POST lacks sog")?;
    let link = source_link(xml)?;
    Ok(request
        .replace(
            &format!("<LocalId>{}</LocalId>", link.root),
            "<LocalId>ROOT</LocalId>",
        )
        .replace(
            &format!("<LocalId>{}</LocalId>", link.child),
            "<LocalId>CHILD</LocalId>",
        )
        .replace(
            &format!("<ParentID>{}</ParentID>", link.root),
            "<ParentID>ROOT</ParentID>",
        ))
}

/// The Pin10 sender's sample-age keys, dropped from the westbound leg's
/// comparison alone. `AddSampleAge` (`SimulationServiceConnector.cs`
/// 548–561 at Pin10, called last from `CreateObject` 524) writes
/// `sample_age_ms` as a real whenever the sending region's measured age is
/// finite, plus `sample_cut_offset` as a three-real array and
/// `sample_avatars_aboard` as a boolean when the engine cut the position
/// back. The Pin8 captures carry none of the keys, and the age is a
/// measurement that changes every run — the 2026-12-10 live run measured
/// 13.089… on the riderless westbound POST, whose receiver side is inert
/// here (`docs/found/Q78.md` records both) — so that leg drops each key and
/// its value and keeps every other byte. The leg is the westbound one
/// alone because its POST is the C# neighbour's Pin10 sender's, while the
/// eastbound POST is Ferroan's own: `pack_object`
/// (`crates/ferroan-region/src/simulation_client.rs` 1399–1424) writes nine
/// keys and none of these, its own doc saying no sample age is sent, so the
/// eastbound comparison stays byte-exact and a key appearing there fails it
/// instead of being dropped from both sides.
fn strip_sample_age_keys(post: &str) -> String {
    let mut out = String::with_capacity(post.len());
    let mut rest = post;
    for key in [
        "sample_age_ms",
        "sample_cut_offset",
        "sample_avatars_aboard",
    ] {
        let needle = format!(",\"{key}\":");
        while let Some(at) = rest.find(&needle) {
            out.push_str(&rest[..at]);
            rest = &rest[skip_json_value(rest, at + needle.len())..];
        }
    }
    out.push_str(rest);
    out
}

/// The end of one JSON value starting at `from`: a bracketed array or object
/// counted to its matching close with the strings inside it skipped, a quoted
/// string to its escape-aware close, and anything else — a number, `true`,
/// `false`, `null` — up to the next structural byte.
fn skip_json_value(s: &str, from: usize) -> usize {
    let bytes = s.as_bytes();
    let mut i = from;
    while i < bytes.len() && bytes[i].is_ascii_whitespace() {
        i += 1;
    }
    if i >= bytes.len() {
        return i;
    }
    match bytes[i] {
        b'[' | b'{' => {
            let (open, close) = if bytes[i] == b'[' {
                (b'[', b']')
            } else {
                (b'{', b'}')
            };
            let mut depth = 0;
            let mut in_string = false;
            let mut escaped = false;
            while i < bytes.len() {
                let c = bytes[i];
                if in_string {
                    if escaped {
                        escaped = false;
                    } else if c == b'\\' {
                        escaped = true;
                    } else if c == b'"' {
                        in_string = false;
                    }
                } else if c == b'"' {
                    in_string = true;
                } else if c == open {
                    depth += 1;
                } else if c == close {
                    depth -= 1;
                    if depth == 0 {
                        return i + 1;
                    }
                }
                i += 1;
            }
            i
        }
        b'"' => {
            let mut j = i + 1;
            let mut escaped = false;
            while j < bytes.len() {
                let c = bytes[j];
                if escaped {
                    escaped = false;
                } else if c == b'\\' {
                    escaped = true;
                } else if c == b'"' {
                    return j + 1;
                }
                j += 1;
            }
            j
        }
        _ => {
            while i < bytes.len()
                && !matches!(bytes[i], b',' | b'}' | b']' | b' ' | b'\n' | b'\r' | b'\t')
            {
                i += 1;
            }
            i
        }
    }
}

/// The C# neighbour's viewer saw the root at (8, 128, 40) with the child
/// linked to it. Returns the root's local id there.
fn neighbour_arrival(records: &[Record]) -> Result<u32, String> {
    let mut root = None;
    let mut children = Vec::new();
    for record in records.iter().filter(|r| r.kind == Kind::UdpOut) {
        let packet = parse_packet(&record.bytes).map_err(|e| e.to_string())?;
        if packet.id != ObjectUpdate::ID {
            continue;
        }
        let update = packet.decode::<ObjectUpdate>().map_err(|e| e.to_string())?;
        for b in update.object_data {
            if b.object_data.len() != 60 {
                continue;
            }
            let pos = ferroan_protocol::Reader::new(&b.object_data)
                .vec3()
                .map_err(|e| e.to_string())?
                .to_array();
            if b.full_id == ROOT && b.parent_id == 0 && pos == [8., 128., 40.] {
                root = Some(b.id);
            } else if b.full_id == CHILD && pos == [1., 2., 0.5] {
                children.push(b.parent_id);
            }
        }
    }
    let root = root.ok_or("the C# neighbour's viewer never saw the root at (8, 128, 40)")?;
    if !children.contains(&root) {
        return Err("the C# neighbour's viewer did not see the child linked to the root".into());
    }
    Ok(root)
}

/// The Ferroan home viewer, both legs (Q78): the linkset arrived at
/// (130, 128, 40), the owner sent one group-position edit to (264, 128, 40),
/// and while the object was in transit no kill, terse or full update named it
/// (`DeleteSceneObject` is silent and an in-transit group sends nothing, as
/// in the Pin8 home stream). The return arrival then came back as full
/// updates — the root at (248, 128, 40) unparented, the child carrying its
/// (1, 2, 0.5) offset and linked to the root's new local id. A ROOT/CHILD
/// full block of any size but 60 — the one shape both streams carry — is
/// refused in either window rather than skipped.
fn ferroan_home(records: &[Record]) -> Result<(), String> {
    let mut locals = BTreeSet::new();
    let mut edited = false;
    let mut returned_root: Option<u32> = None;
    let mut returned_children: Vec<u32> = Vec::new();
    let target = [264.0f32, 128., 40.].map(f32::to_le_bytes).concat();
    for record in records {
        let packet = parse_packet(&record.bytes).map_err(|e| e.to_string())?;
        match (record.kind, packet.id) {
            (Kind::UdpOut, ObjectUpdate::ID) => {
                let update = packet.decode::<ObjectUpdate>().map_err(|e| e.to_string())?;
                for b in update.object_data {
                    if !matches!(b.full_id, ROOT | CHILD) {
                        continue;
                    }
                    if b.object_data.len() != 60 {
                        // The comparison reads a full-update block's position
                        // from its first twelve bytes, and every ROOT/CHILD
                        // block in the pin's home capture and in the live runs
                        // is 60 bytes. A block of any other size is an update
                        // the comparison cannot read; skipping it would let
                        // the home send the linkset again unnoticed.
                        return Err(format!(
                            "the Ferroan home sent the linkset {} in a {}-byte block the crossing comparison cannot read",
                            short(b.full_id),
                            b.object_data.len()
                        ));
                    }
                    let pos = ferroan_protocol::Reader::new(&b.object_data)
                        .vec3()
                        .map_err(|e| e.to_string())?
                        .to_array();
                    if !edited {
                        locals.insert(b.id);
                    } else if (b.full_id == ROOT && pos == [248., 128., 40.])
                        || (b.full_id == CHILD && pos == [1., 2., 0.5])
                    {
                        // The return arrival: the root at the entry position,
                        // the child carrying its offset, as every full-update
                        // block does.
                        if b.full_id == ROOT {
                            if b.parent_id != 0 {
                                return Err("the returned root carries a parent".into());
                            }
                            returned_root = Some(b.id);
                        } else {
                            returned_children.push(b.parent_id);
                        }
                    } else {
                        return Err(format!(
                            "the Ferroan home sent the linkset {} again after the crossing at {pos:?}",
                            short(b.full_id)
                        ));
                    }
                }
            }
            (Kind::UdpIn, MultipleObjectUpdate::ID) => {
                let edit = packet
                    .decode::<MultipleObjectUpdate>()
                    .map_err(|e| e.to_string())?;
                if let [b] = edit.object_data.as_slice()
                    && locals.contains(&b.object_local_id)
                    && b.type_ == 9
                    && b.data == target
                {
                    edited = true;
                }
            }
            (Kind::UdpOut, ImprovedTerseObjectUpdate::ID) if edited => {
                let terse = packet
                    .decode::<ImprovedTerseObjectUpdate>()
                    .map_err(|e| e.to_string())?;
                for part in terse.object_data {
                    let id = ferroan_protocol::Reader::new(&part.data)
                        .u32()
                        .map_err(|e| e.to_string())?;
                    if locals.contains(&id) {
                        return Err(
                            "the Ferroan home sent a terse update for the crossing linkset".into(),
                        );
                    }
                }
            }
            (Kind::UdpOut, KillObject::ID) if edited => {
                let kills = packet.decode::<KillObject>().map_err(|e| e.to_string())?;
                if kills.object_data.iter().any(|b| locals.contains(&b.id)) {
                    return Err(
                        "the Ferroan home killed the linkset; the crossing delete is silent".into(),
                    );
                }
            }
            _ => {}
        }
    }
    if locals.len() != 2 || !edited {
        return Err("the Ferroan home viewer did not see the linkset and send the edit".into());
    }
    let Some(returned_root) = returned_root else {
        return Err("the home viewer never saw the linkset return at (248, 128, 40)".into());
    };
    if !returned_children.contains(&returned_root) {
        return Err(
            "the home viewer did not see the returned child linked to the returned root".into(),
        );
    }
    Ok(())
}

/// The first byte two normalized exchanges differ at, or the shorter one's
/// length when one is a prefix of the other.
fn differs_at(got: &str, want: &str) -> usize {
    got.bytes()
        .zip(want.bytes())
        .position(|(a, b)| a != b)
        .unwrap_or(got.len().min(want.len()))
}

/// One leg's exchange against the Pin8 capture, with the normalized request
/// and the raw answer written beside the run's other evidence.
///
/// `drop_sender_keys` says whether this leg's POST comes from the C#
/// neighbour's Pin10 sender, which appends the three sample-age keys the
/// Pin8 captures cannot carry and whose values are measured per run. It is a
/// parameter and not a property of the leg's name so that a third leg has to
/// decide for itself, and so the exemption cannot reach a leg whose sender
/// writes none of the keys: the eastbound POST is Ferroan's own and is
/// compared byte for byte.
fn compare_leg(
    dir: &Path,
    leg: &str,
    request: &str,
    response: &str,
    fixture: &Path,
    answer: &str,
    drop_sender_keys: bool,
) -> Result<(), String> {
    let expected_request = String::from_utf8(bounded(
        &fixture.join(format!("{leg}.request.http")),
        super::MAX_BODY,
    )?)
    .map_err(|e| e.to_string())?;
    let expected_response = String::from_utf8(bounded(
        &fixture.join(format!("{leg}.response.http")),
        4096,
    )?)
    .map_err(|e| e.to_string())?;
    // Both sides go through the same exemption, so a capture regenerated at
    // Pin10 — which would carry the key with a measured value of its own —
    // still compares against a sender that writes one.
    let leg_post = |post: &str| -> String {
        if drop_sender_keys {
            strip_sample_age_keys(post)
        } else {
            post.to_string()
        }
    };
    let got = normalized_post(&leg_post(request))?;
    let want = normalized_post(&leg_post(&expected_request))?;
    write(
        &dir.join(format!("ferroan-{leg}.request.http")),
        got.as_bytes(),
    )?;
    write(
        &dir.join(format!("ferroan-{leg}.response.http")),
        response.as_bytes(),
    )?;
    if got != want {
        return Err(format!(
            "the Ferroan {leg} object POST differs from the Pin8 capture at byte {}; see {}",
            differs_at(&got, &want),
            dir.display()
        ));
    }
    if response != expected_response {
        return Err(format!("{answer} differs from the Pin8 capture"));
    }
    Ok(())
}

/// The two stores after the run (Q78): the Ferroan home's store holds the
/// arrived linkset where it stands — the commit leaves the root the dirty
/// mark `ForceInventoryPersistence` leaves, and the shutdown backup writes
/// the group at its placed position — and the C# neighbour's store no longer
/// holds the source: a successful create deletes it
/// (`EntityTransferModule.cs` 2978–2988, the local delete runs only after
/// the call succeeds).
fn stores(run: &Path) -> Result<(), String> {
    let home = prim_rows(&run.join("home").join("OpenSim.db"))?;
    for (uuid, placed) in [(ROOT, [248.0f32, 128., 40.]), (CHILD, [248.0, 128., 40.])] {
        let rows: Vec<_> = home.iter().filter(|(found, _)| *found == uuid).collect();
        let [(_, position)] = rows.as_slice() else {
            return Err(format!(
                "the home store holds {} rows for {} after the return arrival",
                rows.len(),
                short(uuid)
            ));
        };
        if position
            .iter()
            .zip(placed)
            .any(|(got, want)| (got - want).abs() > 0.01)
        {
            return Err(format!(
                "the home store holds {} at {position:?}, not the placed {placed:?}",
                short(uuid)
            ));
        }
    }
    let neighbour = prim_rows(&run.join("neighbour").join("OpenSim.db"))?;
    if neighbour
        .iter()
        .any(|(uuid, _)| *uuid == ROOT || *uuid == CHILD)
    {
        return Err(
            "the neighbour store still holds the crossing source; a successful create deletes it"
                .into(),
        );
    }
    Ok(())
}

fn short(uuid: Uuid) -> String {
    format!("{}..{}", &uuid.to_string()[..8], &uuid.to_string()[32..])
}

/// Every prim's uuid and group position in one region store.
fn prim_rows(db: &Path) -> Result<Vec<(Uuid, [f32; 3])>, String> {
    use sqlx::{Connection, Row, SqliteConnection, sqlite::SqliteConnectOptions};
    tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .map_err(|error| error.to_string())?
        .block_on(async {
            let mut conn =
                SqliteConnection::connect_with(&SqliteConnectOptions::new().filename(db))
                    .await
                    .map_err(|error| format!("{}: {error}", db.display()))?;
            let rows = sqlx::query(
                "SELECT UUID, GroupPositionX, GroupPositionY, GroupPositionZ FROM prims",
            )
            .fetch_all(&mut conn)
            .await
            .map_err(|error| format!("{}: {error}", db.display()))?;
            let mut out = Vec::new();
            for row in rows {
                let uuid: String = row.try_get("UUID").map_err(|e| e.to_string())?;
                let x: f32 = row.try_get("GroupPositionX").map_err(|e| e.to_string())?;
                let y: f32 = row.try_get("GroupPositionY").map_err(|e| e.to_string())?;
                let z: f32 = row.try_get("GroupPositionZ").map_err(|e| e.to_string())?;
                out.push((
                    uuid.parse()
                        .map_err(|error| format!("UUID {uuid}: {error}"))?,
                    [x, y, z],
                ));
            }
            conn.close().await.map_err(|error| error.to_string())?;
            Ok(out)
        })
}

/// `live run object-cross grid --region ferroan --physics basicphysics`.
pub(in crate::grid) fn compare_ferroan(run: &Path) -> Result<String, String> {
    let http = read(&run.join("proxy-neighbour.cap"))?;
    let (request, response) = exchange(&http, NEIGHBOUR_NAME)?;
    let fixture = crate::repo_root().join("fixtures/object-cross");
    let dir = run.join("object-cross");
    fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    compare_leg(
        &dir,
        "eastbound",
        &request,
        &response,
        &fixture,
        "the C# neighbour's answer",
        // Ferroan's own sender writes none of the three keys, so this leg is
        // byte-exact against the Pin8 capture.
        false,
    )?;

    // The return leg (Q78): the C# neighbour's POST to the Ferroan home,
    // from the home-facing proxy, against the riderless P2.10a capture. That
    // sender is Pin10's, so it appends the three sample-age keys the Pin8
    // capture cannot carry and this leg drops them.
    let home_http = read(&run.join("proxy-home.cap"))?;
    let (request, response) = exchange(&home_http, HOME_NAME)?;
    compare_leg(
        &dir,
        "westbound",
        &request,
        &response,
        &fixture,
        "the Ferroan home's answer",
        true,
    )?;

    neighbour_arrival(&read(&run.join("capture-udp-neighbour.cap"))?)?;
    ferroan_home(&read(&run.join("capture-udp.cap"))?)?;
    stores(run)?;
    Ok(format!(
        "object cross: pass both ways — the Ferroan eastbound POST matches the Pin8 capture apart from local ids, the C# neighbour answered True and showed the linkset at (8, 128, 40); the westbound POST matches the riderless capture apart from local ids and the Pin10 sender's sample-age keys, the Ferroan home answered True, its viewer saw the linkset return at (248, 128, 40) with the child linked to it, and the home store holds the arrived group at 248 while the neighbour store no longer holds the source; evidence in {}",
        dir.display()
    ))
}

struct SourceLink {
    root: u32,
    child: u32,
    x: f32,
}

fn field(part: &ferroan_llsd::xml::Element, path: &str) -> Result<String, String> {
    let el = path
        .split('/')
        .try_fold(part, |node, name| node.child(name))
        .ok_or_else(|| format!("missing XML2 field {path}"))?;
    Ok(el.text())
}

fn source_link(xml: &str) -> Result<SourceLink, String> {
    let group = ferroan_llsd::xml::parse(xml.as_bytes()).map_err(|e| e.to_string())?;
    let mut top = group.elements();
    let root = top.next().ok_or("no XML2 root part")?;
    let others = top.next().ok_or("missing OtherParts")?;
    let mut children = others.elements();
    let child = children.next().ok_or("no XML2 child")?;
    if group.name != "SceneObjectGroup"
        || root.name != "SceneObjectPart"
        || others.name != "OtherParts"
        || child.name != "SceneObjectPart"
        || top.next().is_some()
        || children.next().is_some()
    {
        return Err("crossing XML2 must contain exactly one root and one child".into());
    }
    let root_id: u32 = field(root, "LocalId")?
        .parse()
        .map_err(|_| "bad root local ID")?;
    let child_id: u32 = field(child, "LocalId")?
        .parse()
        .map_err(|_| "bad child local ID")?;
    let owner = OWNER.to_string();
    if field(root, "UUID/UUID")? != ROOT.to_string()
        || field(child, "UUID/UUID")? != CHILD.to_string()
        || root_id == 0
        || child_id == 0
        || root_id == child_id
        || field(root, "ParentID")? != "0"
        || field(child, "ParentID")? != root_id.to_string()
        || field(child, "OffsetPosition/X")? != "1"
        || field(child, "OffsetPosition/Y")? != "2"
        || field(child, "OffsetPosition/Z")? != "0.5"
        || field(root, "OwnerID/UUID")? != owner
        || field(child, "OwnerID/UUID")? != owner
        || field(root, "EveryoneMask")? != "524288"
    {
        return Err("crossing XML2 identity, relative transform or permissions differ".into());
    }
    Ok(SourceLink {
        root: root_id,
        child: child_id,
        x: field(root, "GroupPosition/X")?
            .parse()
            .map_err(|_| "bad source position")?,
    })
}

fn replay_post(
    dir: &Path,
    direction: &str,
    dest: &str,
    x: u32,
    position: &str,
) -> Result<SourceLink, String> {
    let req = Message::parse(&bounded(
        &dir.join(format!("{direction}.request.http")),
        super::MAX_BODY,
    )?)?;
    let res = Message::parse(&bounded(
        &dir.join(format!("{direction}.response.http")),
        4096,
    )?)?;
    let msg: serde_json::Value = serde_json::from_str(&req.text()?).map_err(|e| e.to_string())?;
    let xml = msg["sog"].as_str().ok_or("object POST lacks sog")?;
    if req.method != "POST"
        || req.path != format!("/object/{ROOT}/")
        || res.status != Some(200)
        || res.text()? != "True"
    {
        return Err("wrong object POST path, method or reply".into());
    }
    let region_id = if dest == HOME_NAME {
        crate::live::REGION_UUID
    } else {
        crate::grid::NEIGHBOUR_UUID
    };
    let meters_x = x.to_string();
    let meters_y = (crate::grid::HOME_Y * 256).to_string();
    if msg["destination_name"] != dest
        || msg["destination_uuid"] != region_id
        || msg["destination_x"] != meters_x
        || msg["destination_y"] != meters_y
        || msg["new_position"] != position
        || msg["extra"] != "<ExtraFromItemID>00000000-0000-0000-0000-000000000000</ExtraFromItemID>"
        || msg.get("state").is_some()
        || msg.get("hold_riders").is_some()
        || msg["modified"] != true
    {
        return Err(format!(
            "{direction} object POST has incorrect destination, extra, modified or script state"
        ));
    }
    source_link(xml)
}

fn replay_viewer(
    dir: &Path,
    side: &str,
    source: SourceLink,
    target: f32,
    after: Option<f32>,
    viewer: Uuid,
) -> Result<(), String> {
    let region_x = if side == "home" {
        crate::grid::HOME_X
    } else {
        crate::grid::NEIGHBOUR_X
    };
    let handle = ferroan_bot::scenario::region_handle(region_x, crate::grid::HOME_Y);
    let mut roots = BTreeSet::new();
    let mut edits = 0;
    let mut return_roots = BTreeSet::new();
    let mut return_parents = BTreeSet::new();
    let mut saw_source_child = false;
    for record in read(&dir.join(format!("{side}.cap")))? {
        let packet = parse_packet(&record.bytes).map_err(|e| e.to_string())?;
        match (record.kind, packet.id) {
            (Kind::UdpOut, ObjectUpdate::ID) => {
                let update = packet.decode::<ObjectUpdate>().map_err(|e| e.to_string())?;
                if update.region_data.region_handle != handle
                    || !packet.reliable()
                    || packet.flags & PacketFlags::ZEROCODED == 0
                {
                    return Err(
                        "full prim update came from the wrong region or has incorrect wire flags"
                            .into(),
                    );
                }
                for b in update.object_data {
                    if b.object_data.len() != 60 {
                        return Err("expected full prim motion data".into());
                    }
                    let pos = ferroan_protocol::Reader::new(&b.object_data)
                        .vec3()
                        .map_err(|e| e.to_string())?;
                    if b.full_id == ROOT && b.parent_id == 0 && b.id != 0 {
                        if edits == 0
                            && b.id == source.root
                            && pos.to_array() == [source.x, 128., 40.]
                        {
                            roots.insert(b.id);
                        }
                        if after.is_some_and(|x| pos.to_array() == [x, 128., 40.]) && edits > 0 {
                            return_roots.insert(b.id);
                        }
                    } else if b.full_id == CHILD
                        && b.id != 0
                        && b.parent_id != 0
                        && b.parent_id != b.id
                        && pos.to_array() == [1., 2., 0.5]
                    {
                        if edits == 0 && b.id == source.child && b.parent_id == source.root {
                            saw_source_child = true;
                        }
                        if edits > 0 {
                            return_parents.insert(b.parent_id);
                        }
                    } else {
                        return Err(format!(
                            "{side}: unexpected linkset identity or child transform"
                        ));
                    }
                }
            }
            (Kind::UdpIn, MultipleObjectUpdate::ID) => {
                let edit = packet
                    .decode::<MultipleObjectUpdate>()
                    .map_err(|e| e.to_string())?;
                let [b] = edit.object_data.as_slice() else {
                    return Err("expected one root edit".into());
                };
                let position = [target, 128., 40.].map(f32::to_le_bytes).concat();
                if !packet.reliable()
                    || b.type_ != 9
                    || b.data != position
                    || !roots.contains(&b.object_local_id)
                    || edit.agent_data.agent_id != viewer
                    || !edit.agent_data.session_id.is_nil()
                    || (edits != 0 && !packet.resent())
                {
                    return Err(format!("{side}: group-position edit differs"));
                }
                edits += 1;
            }
            (Kind::UdpOut, ImprovedTerseObjectUpdate::ID) => {
                packet
                    .decode::<ImprovedTerseObjectUpdate>()
                    .map_err(|e| e.to_string())?;
            }
            (Kind::UdpOut, KillObject::ID) => {
                packet.decode::<KillObject>().map_err(|e| e.to_string())?;
            }
            _ => return Err("unexpected viewer capture record".into()),
        }
    }
    if edits == 0
        || !saw_source_child
        || (after.is_some() && return_roots.is_disjoint(&return_parents))
    {
        return Err(format!(
            "{side}: missing edit, linked child or return arrival"
        ));
    }
    Ok(())
}

fn replay(dir: &Path) -> Result<(), String> {
    let home = replay_post(
        dir,
        "eastbound",
        NEIGHBOUR_NAME,
        crate::grid::NEIGHBOUR_X * 256,
        "<8, 128, 40>",
    )?;
    let neighbour = replay_post(
        dir,
        "westbound",
        HOME_NAME,
        crate::grid::HOME_X * 256,
        "<248, 128, 40>",
    )?;
    if home.x != 130. || neighbour.x != 8. {
        return Err("source position in XML2 differs".into());
    }
    replay_viewer(dir, "home", home, 264., Some(248.), OWNER)?;
    replay_viewer(dir, "neighbour", neighbour, -8., None, Uuid::from_u128(101))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn replay_pin8_riderless_crossing_both_ways() {
        use sha2::{Digest, Sha256};
        let dir = crate::repo_root().join("fixtures/object-cross");
        replay(&dir).expect("crossing replay");
        let mut hashes = String::new();
        for name in [
            "eastbound.request.http",
            "eastbound.response.http",
            "home.cap",
            "neighbour.cap",
            "westbound.request.http",
            "westbound.response.http",
        ] {
            let bytes = bounded(&dir.join(name), MAX_CAPTURE).unwrap();
            hashes.push_str(&format!("{:x}  {name}\n", Sha256::digest(&bytes)));
        }
        let expected = fs::read_to_string(dir.join("SHA256SUMS")).unwrap();
        assert_eq!(
            hashes,
            expected.replace("\r\n", "\n"),
            "crossing capture bytes changed"
        );
    }

    #[test]
    fn extraction_rejects_a_viewer_datagram_that_cannot_be_rebuilt_exactly() {
        let records = read(&crate::repo_root().join("fixtures/object-cross/home.cap")).unwrap();
        for id in [ObjectUpdate::ID, MultipleObjectUpdate::ID] {
            let mut record = records
                .iter()
                .find(|r| parse_packet(&r.bytes).unwrap().id == id)
                .unwrap()
                .clone();
            // An extra header byte leaves the decoded message intact but is
            // absent from the rebuilt datagram.
            record.bytes[5] = 1;
            record.bytes.insert(6, 42);
            let error = viewer(vec![record], OWNER, OWNER).unwrap_err();
            assert!(
                error.contains("does not re-encode byte for byte"),
                "{error}"
            );
        }
    }

    #[test]
    fn the_ferroan_compare_accepts_the_capture_and_names_local_ids() {
        let dir = crate::repo_root().join("fixtures/object-cross");
        let request =
            String::from_utf8(bounded(&dir.join("eastbound.request.http"), MAX_CAPTURE).unwrap())
                .unwrap();
        let normalized = normalized_post(&request).unwrap();
        assert!(normalized.contains("<LocalId>ROOT</LocalId>"));
        assert!(normalized.contains("<LocalId>CHILD</LocalId>"));
        assert!(normalized.contains("<ParentID>ROOT</ParentID>"));
        // Other local ids give the same text.
        let link = source_link(
            serde_json::from_str::<serde_json::Value>(request.split_once("\r\n\r\n").unwrap().1)
                .unwrap()["sog"]
                .as_str()
                .unwrap(),
        )
        .unwrap();
        let moved = request
            .replace(&link.root.to_string(), "7001")
            .replace(&link.child.to_string(), "7002");
        assert_eq!(normalized_post(&moved).unwrap(), normalized);
        // The westbound capture normalizes the same way: it is what the live
        // run's return POST compares against (Q78).
        let westbound =
            String::from_utf8(bounded(&dir.join("westbound.request.http"), MAX_CAPTURE).unwrap())
                .unwrap();
        let west_normalized = normalized_post(&westbound).unwrap();
        assert!(west_normalized.contains("<LocalId>ROOT</LocalId>"));
        assert!(west_normalized.contains("<LocalId>CHILD</LocalId>"));
        assert!(west_normalized.contains("<ParentID>ROOT</ParentID>"));
        // The neighbour's viewer saw the arrival in the Pin8 capture.
        let neighbour = read(&dir.join("neighbour.cap")).unwrap();
        assert!(neighbour_arrival(&neighbour).is_ok());
        // The Pin8 home stream sends the linkset back on the return trip, and
        // the Ferroan home now takes that arrival in (Q78): the full capture
        // passes, and the prefix that stops at the edit — no arrival yet — is
        // refused for exactly that absence.
        let home = read(&dir.join("home.cap")).unwrap();
        ferroan_home(&home).expect("the Pin8 return arrival is the one Q78 takes in");
        let edit_at = home
            .iter()
            .position(|r| parse_packet(&r.bytes).unwrap().id == MultipleObjectUpdate::ID)
            .unwrap();
        let error = ferroan_home(&home[..=edit_at]).unwrap_err();
        assert!(error.contains("never saw the linkset return"), "{error}");
    }

    /// Every ROOT/CHILD full-update block in the pin's home capture and in
    /// the live runs is 60 bytes — the shape the comparison reads a position
    /// from. A block of any other size is an update the comparison cannot
    /// read, and it must be refused rather than skipped, so the home cannot
    /// send the linkset again unnoticed. The mutation shrinks the first
    /// post-edit ROOT block by one byte; the unmutated capture passes above
    /// and in the sibling test, so only the refusal can fail this one.
    #[test]
    fn a_full_block_of_an_unreadable_size_is_refused_not_skipped() {
        let dir = crate::repo_root().join("fixtures/object-cross");
        let home = read(&dir.join("home.cap")).unwrap();
        let edit_at = home
            .iter()
            .position(|r| parse_packet(&r.bytes).unwrap().id == MultipleObjectUpdate::ID)
            .unwrap();
        let mut mutated = home.clone();
        let mut touched = false;
        for record in mutated.iter_mut().skip(edit_at) {
            let packet = parse_packet(&record.bytes).unwrap();
            if packet.id != ObjectUpdate::ID {
                continue;
            }
            let mut update = packet.decode::<ObjectUpdate>().unwrap();
            for b in update.object_data.iter_mut() {
                if b.full_id == ROOT && b.object_data.len() == 60 {
                    b.object_data.pop();
                    touched = true;
                    break;
                }
            }
            record.bytes = project(&packet, &update);
            if touched {
                break;
            }
        }
        assert!(touched, "no 60-byte ROOT block found after the edit");
        let error = ferroan_home(&mutated).unwrap_err();
        assert!(error.contains("cannot read"), "{error}");
    }

    /// The live Pin10 sender appends its measured `sample_age_ms` key — the
    /// 2026-12-10 run measured 13.089… on the riderless westbound POST, and
    /// the Pin8 fixture carries none of the three keys
    /// (`SimulationServiceConnector.cs` 548–561 at Pin10). The stripper
    /// drops each key with its value — a real, a three-real array, a
    /// boolean, a string — and leaves a POST without them untouched.
    #[test]
    fn the_sample_age_strip_drops_the_pins_sender_keys() {
        let base = r#"{"sog":"x","destination_uuid":"u"}"#;
        assert_eq!(strip_sample_age_keys(base), base);
        assert_eq!(
            strip_sample_age_keys(r#"{"a":1,"sample_age_ms":13.089048981666565}"#),
            r#"{"a":1}"#
        );
        assert_eq!(
            strip_sample_age_keys(
                r#"{"a":1,"sample_cut_offset":[1.5,-2,0.25],"sample_avatars_aboard":true}"#
            ),
            r#"{"a":1}"#
        );
        assert_eq!(
            strip_sample_age_keys(r#"{"a":1,"sample_age_ms":"12","b":2}"#),
            r#"{"a":1,"b":2}"#
        );
        assert_eq!(
            strip_sample_age_keys(r#"{"a":1,"sample_age_ms":1.5e3,"sample_age_ms":2.5}"#),
            r#"{"a":1}"#
        );
    }

    /// The keyed westbound POST, once the leg's own exemption is applied,
    /// must normalize to exactly the fixture's text: the comparison the live
    /// run makes, against the bytes the live run measured. The exemption is
    /// applied here rather than inside `normalized_post` so the test says
    /// which leg it stands for.
    #[test]
    fn the_westbound_post_with_the_pins_sample_age_key_normalizes_to_the_fixture() {
        let dir = crate::repo_root().join("fixtures/object-cross");
        let westbound =
            String::from_utf8(bounded(&dir.join("westbound.request.http"), MAX_CAPTURE).unwrap())
                .unwrap();
        let keyed = westbound.replace(
            "\"destination_uuid\":\"6d1a7f4e-0c3b-4f53-9a1e-5f0e3c2a9b01\"}",
            concat!(
                "\"destination_uuid\":\"6d1a7f4e-0c3b-4f53-9a1e-5f0e3c2a9b01\",",
                "\"sample_age_ms\":13.089048981666565}",
            ),
        );
        assert_ne!(
            keyed, westbound,
            "the keyed body must differ from the fixture"
        );
        let keyed_text = normalized_post(&keyed).expect("the keyed POST normalizes");
        let fixture_text = normalized_post(&westbound).expect("the fixture normalizes");
        assert_eq!(strip_sample_age_keys(&keyed_text), fixture_text);
        // Without the exemption the two differ, and the key is the only
        // difference: the capture carries none of the three.
        assert_ne!(keyed_text, fixture_text);
    }

    /// The exemption belongs to one leg, and this is the only test that can
    /// tell the two apart: both legs read the same two fixture files, both
    /// carry none of the three keys, and the normalization they share is
    /// identical, so the scoping shows only in what `compare_leg` does with a
    /// key. The eastbound POST is Ferroan home's own sender's, which writes
    /// none of them (`pack_object`'s nine keys), so a key there must fail the
    /// byte comparison against the Pin8 capture; the westbound POST is the C#
    /// neighbour's Pin10 sender's, which writes them, so the same key must
    /// pass. Scoped to "always drop" the eastbound arm goes red, and to "never
    /// drop" the westbound arm does.
    #[test]
    fn the_sender_key_exemption_belongs_to_the_westbound_leg_alone() {
        let fixture = crate::repo_root().join("fixtures/object-cross");
        let out = ferroan_testkit::TempDir::new("ferroan-object-cross-leg");
        for (leg, drop_sender_keys) in [("eastbound", false), ("westbound", true)] {
            let post = String::from_utf8(
                bounded(&fixture.join(format!("{leg}.request.http")), MAX_CAPTURE).unwrap(),
            )
            .unwrap();
            let response = String::from_utf8(
                bounded(&fixture.join(format!("{leg}.response.http")), MAX_CAPTURE).unwrap(),
            )
            .unwrap();
            // `AddSampleAge` runs last from `CreateObject` 524, so the key
            // goes before the body's close, where the live run's was.
            let (head, body) = post.split_once("\r\n\r\n").expect("the POST has a body");
            let close = body.rfind('}').expect("the body is a JSON object");
            let keyed = format!(
                "{head}\r\n\r\n{},\"sample_age_ms\":13.089048981666565{}",
                &body[..close],
                &body[close..]
            );
            assert_ne!(keyed, post, "the keyed POST must differ from the capture");
            let result = compare_leg(
                out.path(),
                leg,
                &keyed,
                &response,
                &fixture,
                "the answer",
                drop_sender_keys,
            );
            if drop_sender_keys {
                result.unwrap_or_else(|e| panic!("the westbound leg drops the sender's key: {e}"));
            } else {
                let e =
                    result.expect_err("the eastbound leg is byte-exact, so the key must fail it");
                assert!(e.contains("differs from the Pin8 capture"), "{e}");
            }
        }
    }

    #[test]
    fn an_object_access_query_fails_even_if_the_post_would_follow() {
        for path in [
            format!("/object/{ROOT}/"),
            format!("/agent/{ROOT}/destination/"),
        ] {
            let record = Record {
                kind: Kind::HttpRequest,
                time_ms: 0,
                bytes: format!("QUERYACCESS {path} HTTP/1.1\r\n\r\n").into_bytes(),
            };
            assert!(
                exchange(&[record], HOME_NAME)
                    .unwrap_err()
                    .contains("access query")
            );
        }
    }
}
