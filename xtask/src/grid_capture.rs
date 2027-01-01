// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

//! Extract the four Q6 control-plane exchanges from a local test-grid capture.
//! Only generated identities and test endpoint addresses are substituted. The
//! compared form/JSON fields, methods, statuses and content types remain.

use std::collections::{BTreeMap, BTreeSet};
use std::fs::{self, File};
use std::io::Read;
use std::path::Path;

use super::avatars_capture::SETTLE_BOUND;
use ferroan_capture::{Kind, Record, read_complete_prefix};
use ferroan_http::{Field, FieldMap, build_query_string, parse_query_string};
use serde_json::{Map, Value, json};

#[path = "object_cross_capture.rs"]
pub(super) mod object_cross;
#[path = "script_teleport_capture.rs"]
pub(super) mod script_teleport;
#[path = "seated_cross_capture.rs"]
pub(super) mod seated_cross;
#[path = "seeded_sit_capture.rs"]
pub(super) mod seeded_sit;

const MAX_CAPTURE: u64 = 64 * 1024 * 1024;
const MAX_BODY: u64 = 1024 * 1024;
const AGENT: &str = "00000000-0000-4000-8000-000000000001";
const REGION: &str = "00000000-0000-4000-8000-000000000002";
const SECRET: &str = "00000000-0000-4000-8000-000000000003";
const SESSION: &str = "00000000-0000-4000-8000-000000000004";
const SECURE_SESSION: &str = "00000000-0000-4000-8000-000000000005";
const CAPS: &str = "00000000000040008000000000000006";

pub fn generate(directory: &Path) -> Result<String, String> {
    let udp = records(&directory.join("capture-udp.cap"))?;
    let login = crate::arrival_fixtures::prove(&udp)?;
    let exchanges = extract(
        directory,
        true,
        Some((login.circuit_code, login.session_id)),
        true,
    )?;
    let provenance = login.value;
    let target = crate::repo_root().join("fixtures/region-login");
    fs::create_dir_all(&target).map_err(|error| error.to_string())?;
    for name in ["register", "deregister", "query-access", "create-agent"] {
        let exchange = &exchanges[name];
        for direction in ["request", "response"] {
            let (extension, body) = if name == "register" || name == "deregister" {
                (
                    "txt",
                    exchange[direction]
                        .as_str()
                        .ok_or("form exchange is not text")?
                        .to_owned(),
                )
            } else {
                (
                    "json",
                    serde_json::to_string(&exchange[direction])
                        .map_err(|error| error.to_string())?,
                )
            };
            fs::write(target.join(format!("{name}.{direction}.{extension}")), body)
                .map_err(|error| error.to_string())?;
        }
    }
    fs::write(
        target.join("exchanges.json"),
        format!(
            "{}\n",
            serde_json::to_string_pretty(&exchanges).map_err(|error| error.to_string())?
        ),
    )
    .map_err(|error| error.to_string())?;
    let manifest = json!({
        "revision":crate::arrival_fixtures::PIN,
        "source":"cargo xtask live run login grid",
        "exchanges":["register","deregister","query-access","create-agent"],
        "normalization":"Test identity and endpoint folding described in README.md; form ordering, status, content type and decoded bodies retained.",
        "provenance":provenance,
    });
    fs::write(
        target.join("manifest.json"),
        format!(
            "{}\n",
            serde_json::to_string_pretty(&manifest).map_err(|error| error.to_string())?
        ),
    )
    .map_err(|error| error.to_string())?;
    Ok("login fixtures: four C# request/reply exchanges scrubbed".to_string())
}

/// The login fixture comparison. `region_exchange` says whether the home
/// region's register and deregister exchanges are expected in the Robust
/// private capture: a `--rust grid` run's regions post both to the Rust
/// service instead (Q29f), and that surface's equality with C# is
/// `live compare grid`'s, so those two names drop out and the
/// bot-to-region exchanges still compare against the fixture.
pub fn compare(directory: &Path, region_exchange: bool) -> Result<String, String> {
    let actual = extract(directory, false, None, region_exchange)?;
    let path = crate::repo_root().join("fixtures/region-login/exchanges.json");
    let expected: Value = serde_json::from_slice(&bounded(&path, MAX_BODY)?)
        .map_err(|error| format!("invalid login fixture: {error}"))?;
    let names: &[&str] = if region_exchange {
        &["register", "deregister", "query-access", "create-agent"]
    } else {
        &["query-access", "create-agent"]
    };
    for name in names.iter().copied() {
        if actual[name] != expected[name] {
            return Err(format!(
                "grid login HTTP differs for {name}; inspect the private captures under .scratch/live/grid"
            ));
        }
    }
    Ok(if region_exchange {
        "grid login http: register, QueryAccess, CreateAgent, deregister match C#".to_string()
    } else {
        "grid login http: QueryAccess, CreateAgent match C#; the regions registered with ferroan-robust, whose /grid `live compare grid` compares with C#".to_string()
    })
}

/// Both harness accounts admitted. Responses match the committed C# fixtures.
/// Request bodies are not compared: the second account is not the fixture user.
pub fn compare_two_roots(directory: &Path) -> Result<String, String> {
    let home = records(&directory.join("proxy-home.cap"))?;
    let query_path = crate::repo_root().join("fixtures/region-login/query-access.response.json");
    let create_path = crate::repo_root().join("fixtures/region-login/create-agent.response.json");
    let query_fixture: Value = serde_json::from_slice(&bounded(&query_path, MAX_BODY)?)
        .map_err(|error| format!("invalid query-access fixture: {error}"))?;
    let create_fixture: Value = serde_json::from_slice(&bounded(&create_path, MAX_BODY)?)
        .map_err(|error| format!("invalid create-agent fixture: {error}"))?;
    let mut normalizer = Normalizer {
        home_port: String::new(),
        item_ids: BTreeMap::new(),
        rewrites: crate::ports::load_rewrites(directory)?,
    };
    let mut queries = BTreeSet::new();
    let mut creates = BTreeSet::new();
    for (index, record) in home.iter().enumerate() {
        if record.kind != Kind::HttpRequest {
            continue;
        }
        let request = Message::parse(&record.bytes)?;
        if request.probe {
            continue;
        }
        let kind = match request.method.as_str() {
            "QUERYACCESS" if request.path.starts_with("/agent/") => "query-access",
            "POST" if request.path.starts_with("/agent/") => "create-agent",
            _ => continue,
        };
        let agent = agent_on_path(&request.path)?;
        let reply = paired(&home, index)?;
        let mut response: Value = serde_json::from_str(&reply.text()?)
            .map_err(|_| format!("{kind} response is not JSON"))?;
        if response.get("success") != Some(&Value::Bool(true)) {
            continue;
        }
        normalizer
            .json(&mut response, "")
            .map_err(|_| format!("{kind} response could not be normalized"))?;
        let fixture = if kind == "query-access" {
            &query_fixture
        } else {
            &create_fixture
        };
        if &response != fixture {
            return Err(format!("{kind} response differs from the C# fixture"));
        }
        if kind == "query-access" {
            queries.insert(agent);
        } else {
            creates.insert(agent);
        }
    }
    expect_both_accounts(&queries, "QueryAccess")?;
    expect_both_accounts(&creates, "CreateAgent")?;
    Ok(
        "two roots: QueryAccess and CreateAgent for both harness accounts match the C# fixtures"
            .to_string(),
    )
}

fn agent_on_path(path: &str) -> Result<String, String> {
    let mut parts = path.trim_matches('/').split('/');
    if parts.next() != Some("agent") {
        return Err("agent path is missing".to_string());
    }
    let text = parts.next().unwrap_or("");
    let id = uuid::Uuid::parse_str(text).map_err(|_| "agent path is not a uuid".to_string())?;
    Ok(id.to_string())
}

fn expect_both_accounts(ids: &BTreeSet<String>, exchange: &str) -> Result<(), String> {
    let mut expected = BTreeSet::new();
    expected.insert(crate::live::ESTATE_OWNER.to_string());
    expected.insert(crate::live::CHAT_USER.to_string());
    if ids == &expected {
        return Ok(());
    }
    Err(format!(
        "{exchange} admitted {} account(s); both harness accounts are required",
        ids.len()
    ))
}

/// Q10f service exchanges selected from the real C# login/logout and probes.
pub(super) fn service_exchanges(directory: &Path) -> Result<Value, String> {
    service_exchanges_selected(directory, false)
}

/// The two root-arrival exchanges this run's captures hold.
///
/// `presence_capture` is `Some` for a `--region ferroan --rust login` run,
/// whose home region posts its Presence `report` to the Rust presence
/// listener behind a capturing proxy (Q36g2), so that one exchange is read
/// from the capture the proxy wrote and not from the private one. The
/// GridUser `setposition` went to the same listener with no proxy in front of
/// it, so it is not in this map and the comparison's own name list says which
/// exchange it compared; the settle probe witnesses that one. Every other
/// Ferroan run has both exchanges in the private capture, and this returns
/// both and requires them as it always did.
pub(super) fn root_arrival_exchanges(
    directory: &Path,
    presence_capture: Option<&Path>,
) -> Result<Value, String> {
    let Some(path) = presence_capture else {
        return service_exchanges_selected(directory, true);
    };
    let selected = service_exchanges_in(path, directory, true)?;
    let mut output = Map::new();
    match selected.get("presence-report") {
        Some(report) => {
            output.insert("presence-report".to_string(), report.clone());
            Ok(Value::Object(output))
        }
        None => Err("the presence capture has no unambiguous presence-report exchange".to_string()),
    }
}

/// The C# login scenario uses one fresh circuit and one GridUser report. Only
/// its request is needed to verify what Robust stored, even if replies overlap.
pub(super) fn verify_login_set_position(
    records: &[Record],
    stored: [f32; 3],
) -> Result<(), String> {
    let mut position = None;
    for record in records.iter().filter(|r| r.kind == Kind::HttpRequest) {
        let request = Message::parse(&record.bytes)?;
        if request.probe || request.method != "POST" || request.path != "/griduser" {
            continue;
        }
        let fields = parse_query_string(&request.text()?).map_err(|error| error.to_string())?;
        if text_field(&fields, "METHOD")? != "setposition"
            || text_field(&fields, "UserID")? != crate::live::ESTATE_OWNER
            || text_field(&fields, "RegionID")? != crate::live::REGION_UUID
        {
            continue;
        }
        let sent = super::login_probe::vector(&text_field(&fields, "Position")?)
            .ok_or("invalid C# login setposition coordinates")?;
        if position.replace(sent).is_some() {
            return Err("ambiguous C# login setposition reports".into());
        }
    }
    let sent = position.ok_or("missing C# login setposition report")?;
    if sent != stored {
        return Err(format!(
            "GridUser LastPosition {stored:?} differs from C# setposition {sent:?}"
        ));
    }
    Ok(())
}

/// The pinned C# arrival marker of one login's `AgentMovementComplete`.
///
/// `arrival_index` picks which outgoing arrival of the run it reads. A C#
/// login run logs in twice since Q833, so the UDP capture holds one arrival
/// per login and each leg's observation is matched against its own rather
/// than both against the first.
pub(super) fn root_arrival_marker(
    directory: &Path,
    revision: &str,
    arrival_index: usize,
) -> Result<Value, String> {
    use ferroan_protocol::{Msg, msgs::AgentMovementComplete, parse_packet};
    let mut seen = 0;
    for record in records(&directory.join("capture-udp.cap"))? {
        if record.kind != Kind::UdpOut {
            continue;
        }
        let packet =
            parse_packet(&record.bytes).map_err(|_| "invalid root-arrival capture datagram")?;
        if packet.id != AgentMovementComplete::ID {
            continue;
        }
        let arrival = packet
            .decode::<AgentMovementComplete>()
            .map_err(|_| "invalid captured root arrival")?;
        let channel =
            crate::arrival_fixtures::pinned_channel(&arrival.sim_data.channel_version, revision)?;
        let marker = json!({"channel_version":channel, "arrival_position":arrival.data.position.to_array(), "arrival_look_at":arrival.data.look_at.to_array(), "arrival_handle":arrival.data.region_handle});
        if seen == arrival_index {
            return Ok(marker);
        }
        seen += 1;
    }
    Err(format!(
        "root-arrival capture holds {seen} outgoing arrival(s), none of them number {arrival_index}"
    ))
}

/// The root-arrival wire comparison against `fixtures/root-arrival/`.
///
/// `presence_capture` is the capture this run's home region posted its
/// Presence to: `Some` for a `--region ferroan --rust login` run, whose
/// `PresenceServerURI` is the capturing proxy `grid.rs::run_linux` binds in
/// front of the Rust presence listener (Q36g2), and `None` for every other
/// Ferroan run, which posts to C# Robust's private port.
///
/// The login moved the GridUser `setposition` to that listener too, and no
/// capturing proxy sits in front of that half, so under `Some` the Presence
/// report is compared here and the setposition is not. The line names the one
/// thing that witnessed it in this run — the settle probe, which read the
/// `LastPosition` the region stored from that listener, compared its XY axes
/// with the C# baseline and the row with the arrival the same observation
/// recorded over UDP — and beside it names `cargo xtask live compare griduser`
/// as the command that compares the `setposition` forms themselves with C#,
/// saying in the same breath that this run does not invoke it. The settle
/// probe makes that comparison exact on this path — its ferroan arm requires
/// the stored row to equal the observed arrival (`grid_probe.rs`'s
/// `online_matches`) — so the one witness is a real one and not a restatement
/// of the login. A report line is the run's own statement of what it checked,
/// so a command the run does not run is not a witness of the run. The same
/// rule is why the C# run's `verify_rust_login_position` is not named at all:
/// that one this run cannot reach, its only production call site sitting
/// inside `run_linux`'s `if compare == Compare::Login && !ferroan` post-check,
/// whereas `live compare griduser` does run, as a later step of the same
/// `live.yml` job, and is named as where the form comparison lives rather than
/// as a witness of this run.
/// This is the shape `compare` already carries for `--rust grid`'s
/// register and deregister exchanges (Q29f), and a reader must not take the
/// fixture comparison for having covered both. The condition is the capture
/// and not the two service flags beside it, and the two flags do not behave
/// alike. `--rust presence` on SQLite leaves presence in the C# process, so a
/// `--region ferroan` run with it alone keeps both exchanges in the private
/// capture and still gets both compared here. `--rust griduser` alone does
/// not: `region_service_rewrites` sends `GridUserServerURI` to the Rust
/// listener — which `start_region_with` applies and `run_linux` reads to build
/// the home URI — and `presence_uri` follows the login only, so this is handed
/// `None`, reads the private capture and refuses on the missing
/// `griduser-setposition` — which is what a name that went missing there
/// should do.
pub(super) fn compare_root_arrival(
    directory: &Path,
    presence_capture: Option<&Path>,
) -> Result<String, String> {
    let mut actual = root_arrival_exchanges(directory, presence_capture)?;
    let baseline: Value = serde_json::from_slice(&bounded(
        &crate::repo_root().join("fixtures/root-arrival/exchanges.json"),
        MAX_BODY,
    )?)
    .map_err(|error| error.to_string())?;
    let mut expected = baseline["services"].clone();
    // Which exchanges this run's captures hold. The login's setposition is
    // the one exchange a `--region ferroan --rust login` run cannot put in a
    // capture, so it is the one this comparison skips and its line names.
    let names: &[&str] = if presence_capture.is_some() {
        &["presence-report"]
    } else {
        &["presence-report", "griduser-setposition"]
    };
    for &name in names {
        actual[name]
            .as_object_mut()
            .ok_or("missing root-arrival actual exchange")?
            .remove("record_index");
        expected[name]
            .as_object_mut()
            .ok_or("missing root-arrival baseline exchange")?
            .remove("record_index");
        if name == "griduser-setposition" {
            let mut fields = parse_query_string(
                actual[name]["request"]
                    .as_str()
                    .ok_or("root-arrival form is not text")?,
            )
            .map_err(|error| error.to_string())?;
            let expected_fields = parse_query_string(
                expected[name]["request"]
                    .as_str()
                    .ok_or("root-arrival fixture form is not text")?,
            )
            .map_err(|error| error.to_string())?;
            // The online observer checked this run's exact position against its
            // UDP arrival. Terrain-adjusted C# Z is pending P2.0e; retain every
            // other field and the exact field ordering in this wire comparison.
            let actual_position = super::login_probe::vector(&text_field(&fields, "Position")?)
                .ok_or("invalid root-arrival position")?;
            let expected_position =
                super::login_probe::vector(&text_field(&expected_fields, "Position")?)
                    .ok_or("invalid root-arrival fixture position")?;
            if actual_position[..2] != expected_position[..2] {
                return Err("root-arrival form XY differs from C#".into());
            }
            fields.insert(
                "Position".into(),
                expected_fields
                    .get("Position")
                    .ok_or("missing fixture position")?
                    .clone(),
            );
            actual[name]["request"] =
                json!(build_query_string(&fields).map_err(|error| error.to_string())?);
        }
        if actual[name] != expected[name] {
            return Err(format!(
                "root-arrival HTTP differs for {name}; inspect private grid captures"
            ));
        }
    }
    if presence_capture.is_some() {
        return Ok("root arrival http: the Presence report matches C# (terrain Z pending), read from the capture in front of the Rust presence listener; of the two exchanges the fixture holds, the GridUser setposition is the one with no capturing proxy in front of it, and this run has one witness for it: the settle probe read the `LastPosition` the region stored from that listener, compared its XY axes with the C# baseline and the row with the arrival the same observation recorded over UDP; the form itself is compared with C# by `cargo xtask live compare griduser`, which this run does not invoke".to_string());
    }
    Ok(
        "root arrival http: Presence report and GridUser setposition match C# (terrain Z pending)"
            .into(),
    )
}

const HARNESS_CHAT: &str = "ferroan harness chat";
const HARNESS_DEBUG: &str = "ferroan harness debug";
struct HarnessSay {
    /// Its index in the record list it was decoded from. A chat carries the
    /// speaker's position, and a capture's only witness for where that speaker
    /// was is the `AgentMovementComplete` the region wrote for it, so a say's
    /// position is read against the arrivals at or before this index and never
    /// against the capture as a whole.
    at: usize,
    reliable: bool,
    zerocoded: bool,
    name: String,
    source_id: uuid::Uuid,
    owner_id: uuid::Uuid,
    source_type: u8,
    chat_type: u8,
    audible: u8,
    position: [f32; 3],
    message: Vec<u8>,
}

fn harness_says(records: &[Record], message: &str) -> Result<Vec<HarnessSay>, String> {
    use ferroan_protocol::{Msg, PacketFlags, field_str, msgs::ChatFromSimulator, parse_packet};
    let mut says = Vec::new();
    for (at, record) in records.iter().enumerate() {
        if record.kind != Kind::UdpOut {
            continue;
        }
        let Ok(packet) = parse_packet(&record.bytes) else {
            continue;
        };
        if packet.id != ChatFromSimulator::ID {
            continue;
        }
        let decoded = packet
            .decode::<ChatFromSimulator>()
            .map_err(|_| "captured ChatFromSimulator did not decode".to_string())?;
        if field_str(&decoded.chat_data.message) != message {
            continue;
        }
        says.push(HarnessSay {
            at,
            reliable: packet.reliable(),
            zerocoded: packet.flags & PacketFlags::ZEROCODED != 0,
            name: field_str(&decoded.chat_data.from_name),
            source_id: decoded.chat_data.source_id,
            owner_id: decoded.chat_data.owner_id,
            source_type: decoded.chat_data.source_type,
            chat_type: decoded.chat_data.chat_type,
            audible: decoded.chat_data.audible,
            position: decoded.chat_data.position.to_array(),
            message: decoded.chat_data.message,
        });
    }
    Ok(says)
}

/// One `AgentMovementComplete` the region sent, and where in the capture it sat.
struct Arrival {
    /// The record's index in the list [`arrivals`] read.
    at: usize,
    agent: uuid::Uuid,
    position: [f32; 3],
}

/// Every `AgentMovementComplete` in capture order.
///
/// A capture holds one of these per viewer per arrival, so the first in the file
/// belongs to whichever bot the region placed first and not to the agent any
/// later packet is about. Q924 measured both sides of [`compare_local_chat`] and
/// each is the other bot's: C# wrote the second bot's (128, 128,
/// 25.96000099182129) ahead of the speaker's 27.96000099182129, and Ferroan
/// wrote (128, 128, 26.059999465942383) ahead of 28.167736053466797. The 2.0 m
/// the landing ray stacks a newcomer at differs by engine, so no component of
/// the first arrival is the speaker's, and a rule that reads it refuses runs
/// that are right.
fn arrivals(records: &[Record]) -> Result<Vec<Arrival>, String> {
    use ferroan_protocol::{Msg, msgs::AgentMovementComplete, parse_packet};
    let mut found = Vec::new();
    for (at, record) in records.iter().enumerate() {
        if record.kind != Kind::UdpOut {
            continue;
        }
        let Ok(packet) = parse_packet(&record.bytes) else {
            continue;
        };
        if packet.id != AgentMovementComplete::ID {
            continue;
        }
        let arrival = packet
            .decode::<AgentMovementComplete>()
            .map_err(|_| "captured arrival did not decode".to_string())?;
        found.push(Arrival {
            at,
            agent: arrival.agent_data.agent_id,
            position: arrival.data.position.to_array(),
        });
    }
    Ok(found)
}

/// The position the run last recorded for `agent` at or before record `at`.
///
/// This is the pin's own rule read off a capture. `ChatFromSimulator.Position`
/// is the speaker's position and nothing else: `ChatModule.cs` 206 and 227 take
/// `avatar.AbsolutePosition`, `LLClientView.cs` 9066-9083 writes it into the
/// packet, and `ScenePresence.AbsolutePosition` is the live physics actor
/// position once one exists (`ScenePresence.cs` 783-790 over 5548-5560). The
/// arrival is the region's own record of that number, so the one that answers
/// for a chat is the latest at or before it.
///
/// `fixtures/captures/session.cap` is the C# witness that "latest" and "first"
/// are not the same word. Its two `ferroan harness chat` packets both carry
/// (129.3102264404297, 128.05540466308594, 26.01715850830078); the file holds
/// four arrivals before them, the first three at (128, 128, 25.96000099182129)
/// and the fourth at the position the speaker walked to. The `chat` scenario's
/// own run holds one arrival per agent and its speaker does not move, so there
/// the two readings coincide; the fixture is what says they need not.
fn position_before(arrivals: &[Arrival], agent: uuid::Uuid, at: usize) -> Option<[f32; 3]> {
    arrivals
        .iter()
        .filter(|arrival| arrival.agent == agent && arrival.at <= at)
        .map(|arrival| arrival.position)
        .next_back()
}

/// A chat packet's position against the arrival the run last recorded for its
/// speaker: each of the three components within [`SETTLE_BOUND`] of it.
///
/// The bound is the one `avatars`'s settled X and Y carry and for the same
/// reason, stated there: the Jolt character is still creeping when the packet
/// that carries its position goes out. The arrival is the region's own record
/// of the number at one instant and `ChatFromSimulator`'s is `AbsolutePosition`
/// read later, so the two need not be the same bits. A chat run kept during this
/// repair round, `.scratch/live/runs/26400-3212363`, is the measurement: arrival
/// (128.0, 128.0, 28.167736), chat packet (127.99999, 127.99999, 28.189846),
/// 22.11 mm on Z and 7.6 micrometres on each horizontal axis, which an exact
/// comparison refuses and this one admits. It is the only one of the nine chat
/// runs this host keeps whose components differ — the other eight carry 0.0 mm on
/// all three — and the exact comparison passed the rest of the time too, eight
/// further runs of the scenario during the repair round all passing with it still
/// in place. That is the shape of the failure: not a rule the region breaks but a
/// number it never promised to hold still, reddening some runs and passing the
/// rest, so a queue blocked by it could not tell a regression from luck.
///
/// The bound is not a loosening of what is compared. The selection stays
/// [`position_before`]'s — the speaker's own latest arrival at or before the
/// packet, never the capture's first and never another agent's — and every other
/// check in [`compare_local_chat`] is untouched: both viewers must still speak,
/// every field must still match the C# fixture, the name and source must still be
/// the speaking harness account, an arrival must still precede the packet, and
/// the run's own packets must still carry one position between them, byte for
/// byte.
fn judge_chat_position(message: &str, position: [f32; 3], arrived: [f32; 3]) -> Result<(), String> {
    for (axis, value, recorded) in [
        ("X", position[0], arrived[0]),
        ("Y", position[1], arrived[1]),
        ("Z", position[2], arrived[2]),
    ] {
        let drift = value - recorded;
        if drift.abs() > SETTLE_BOUND {
            return Err(format!(
                "{message} position {position:?} is not the {arrived:?} the run last recorded \
                 for its own speaker at that point: {axis} differs by {drift:+}, outside the \
                 {SETTLE_BOUND} m bound on each component, whose reason is the 26 mm the worst \
                 horizontal settle crept and the 22.11 mm on Z this run's character crept \
                 between its arrival and its chat packet"
            ));
        }
    }
    Ok(())
}

/// Both C# fixtures redact the name and owner. Check those on the live
/// packets before comparing their wire fields. Positions belong to this run.
pub(super) fn compare_local_chat(directory: &Path) -> Result<String, String> {
    let live = records(&directory.join("capture-udp.cap"))?;
    let captures = crate::repo_root().join("fixtures/captures");
    let owner = uuid::Uuid::parse_str(crate::live::ESTATE_OWNER)
        .map_err(|_| "estate owner is not a uuid".to_string())?;
    let arrivals = arrivals(&live)?;
    let mut lines = Vec::new();
    for (message, fixture, description) in [
        (
            HARNESS_CHAT,
            "session.cap",
            "says match the C# session capture",
        ),
        (
            HARNESS_DEBUG,
            "chat-debug.cap",
            "debug lines match the Pin8 C# DEBUG_CHANNEL capture",
        ),
    ] {
        let csharp = harness_says(&records(&captures.join(fixture))?, message)?;
        let reference = csharp
            .first()
            .ok_or_else(|| format!("{fixture} has no {message}"))?;
        // The raw C# owner was the harness speaker in both captures.
        let recorded_owner = if reference.owner_id == uuid::Uuid::from_u128(1) {
            owner
        } else {
            reference.owner_id
        };
        let ferroan = harness_says(&live, message)?;
        if ferroan.len() < 2 {
            return Err(format!(
                "expected {message} for both viewers, captured {}",
                ferroan.len()
            ));
        }
        for say in &ferroan {
            if say.message != reference.message
                || say.source_type != reference.source_type
                || say.chat_type != reference.chat_type
                || say.audible != reference.audible
                || say.reliable != reference.reliable
                || say.zerocoded != reference.zerocoded
                || say.source_id != reference.source_id
                || say.owner_id != recorded_owner
            {
                return Err(format!("{message} fields differ from {fixture}"));
            }
            if say.name != "Test User" || say.source_id != owner {
                return Err(format!(
                    "{message} name or source differs from the speaking harness account"
                ));
            }
            let Some(arrived) = position_before(&arrivals, say.source_id, say.at) else {
                return Err(format!(
                    "{message} at record {} has no arrival before it for the speaking harness \
                     account {}",
                    say.at, say.source_id
                ));
            };
            judge_chat_position(message, say.position, arrived)?;
            if say.position != ferroan[0].position {
                return Err(format!(
                    "{message} position differs between the run's own packets: {:?} and {:?}",
                    ferroan[0].position, say.position
                ));
            }
        }
        lines.push(format!(
            "chat bytes: {} ChatFromSimulator {description} (agent, fully audible, reliable, not zero-coded); name Test User; source and owner are the speaker; position is {:?} on all three components, each within the {SETTLE_BOUND} m settle bound of what this run last recorded for the speaker at that packet, and every packet carries the same position byte for byte (the pin reads AbsolutePosition, ChatModule.cs 206 and 227; a two-bot run's first arrival is the other bot's and is not what a chat position is; the bound is the one avatars' settled X and Y carry, its reason the 26 mm the worst horizontal settle crept and the 22.11 mm on Z the kept run 26400-3212363 crept between its arrival and its chat packet)",
            ferroan.len(),
            ferroan[0].position,
        ));
    }
    Ok(lines.join("\n"))
}

/// `TeleportStart` then `TeleportLocal` against the committed C# session.
/// The fixture agent id is redacted. The live agent must be the harness owner.
/// The two packets do not have to be adjacent.
pub(super) fn compare_local_teleport(directory: &Path) -> Result<String, String> {
    let live = records(&directory.join("capture-udp.cap"))?;
    let fixture = records(&crate::repo_root().join("fixtures/captures/session.cap"))?;
    let csharp = teleport_pair(&fixture)?;
    let ferroan = teleport_pair(&live)?;
    expect_teleport_pair("C# session capture", &csharp)?;
    expect_teleport_pair("Ferroan capture", &ferroan)?;
    let owner = uuid::Uuid::parse_str(crate::live::ESTATE_OWNER)
        .map_err(|_| "estate owner is not a uuid".to_string())?;
    if ferroan.1.agent_id != owner {
        return Err("TeleportLocal agent is not the harness owner".into());
    }
    Ok(
        "teleport bytes: TeleportStart flags 16, then TeleportLocal location 2 at (40.0,200.0,30.0) look (1.0,0.0,0.0) flags 16, reliable, not zero-coded; the live agent is the harness owner\nknown differences: a different region gets TeleportFailed and no map block (P2.0i); Godlike is not set on this path"
            .to_string(),
    )
}

const TELEPORT_FLAGS: u32 = 16;
const TELEPORT_LOCATION: u32 = 2;
const TELEPORT_POSITION: [f32; 3] = [40.0, 200.0, 30.0];
const TELEPORT_LOOK: [f32; 3] = [1.0, 0.0, 0.0];

struct TeleportStartHit {
    index: usize,
    reliable: bool,
    zerocoded: bool,
    flags: u32,
}

struct TeleportLocalHit {
    index: usize,
    reliable: bool,
    zerocoded: bool,
    agent_id: uuid::Uuid,
    location_id: u32,
    position: [f32; 3],
    look_at: [f32; 3],
    flags: u32,
}

fn teleport_pair(records: &[Record]) -> Result<(TeleportStartHit, TeleportLocalHit), String> {
    use ferroan_protocol::msgs::{TeleportLocal, TeleportStart};
    use ferroan_protocol::{Msg, PacketFlags, parse_packet};
    let mut start = None;
    for (index, record) in records.iter().enumerate() {
        if record.kind != Kind::UdpOut {
            continue;
        }
        let Ok(packet) = parse_packet(&record.bytes) else {
            continue;
        };
        if start.is_none() && packet.id == TeleportStart::ID {
            let decoded = packet
                .decode::<TeleportStart>()
                .map_err(|_| "captured TeleportStart did not decode".to_string())?;
            start = Some(TeleportStartHit {
                index,
                reliable: packet.reliable(),
                zerocoded: packet.flags & PacketFlags::ZEROCODED != 0,
                flags: decoded.info.teleport_flags,
            });
        } else if start.is_some() && packet.id == TeleportLocal::ID {
            let decoded = packet
                .decode::<TeleportLocal>()
                .map_err(|_| "captured TeleportLocal did not decode".to_string())?;
            let Some(found) = start else {
                return Err("capture has no TeleportStart".into());
            };
            return Ok((
                found,
                TeleportLocalHit {
                    index,
                    reliable: packet.reliable(),
                    zerocoded: packet.flags & PacketFlags::ZEROCODED != 0,
                    agent_id: decoded.info.agent_id,
                    location_id: decoded.info.location_id,
                    position: decoded.info.position.to_array(),
                    look_at: decoded.info.look_at.to_array(),
                    flags: decoded.info.teleport_flags,
                },
            ));
        }
    }
    Err("capture has no TeleportStart followed by TeleportLocal".into())
}

fn expect_teleport_pair(
    label: &str,
    pair: &(TeleportStartHit, TeleportLocalHit),
) -> Result<(), String> {
    let (start, local) = pair;
    if !start.reliable || start.zerocoded || start.flags != TELEPORT_FLAGS {
        return Err(format!(
            "{label} TeleportStart is not reliable, unencoded, flags {TELEPORT_FLAGS}"
        ));
    }
    if local.index <= start.index
        || !local.reliable
        || local.zerocoded
        || local.location_id != TELEPORT_LOCATION
        || local.flags != TELEPORT_FLAGS
        || local.position != TELEPORT_POSITION
        || local.look_at != TELEPORT_LOOK
    {
        return Err(format!(
            "{label} TeleportLocal does not match location {TELEPORT_LOCATION} at (40.0,200.0,30.0)"
        ));
    }
    Ok(())
}

const LANDING: [f32; 3] = [128.0, 128.0, 30.0];
const LANDING_LOOK: [f32; 3] = [1.0, 0.0, 0.0];
const LANDING_POS: &str = "<128, 128, 30>";
const SERVICE_08: f64 = 0.8;
const SERVICE_03: f64 = 0.3;

/// Visual height of the captured neighbour avatar (`packed_appearance.height`).
///
/// Pin8 `AvatarAppearance.SetSize` (`AvatarAppearance.cs` 488–514 at
/// `c401bceecd`) copies this into the physics box and then adds `AVBOXAJUST`
/// (0.2, line 44) to Z only. `AddToPhysicalScene` passes that box to ubODE
/// (`ScenePresence.cs` 5530–5542). `OdeCharacter` stores half of it as the
/// capsule half-height and puts the capsule centre at the requested position
/// (`ODECharacter.cs` 194–204). The feet-offset argument is not applied there,
/// so a 1.9 m avatar extends about 1.05 m below the landing.
pub(super) const NEIGHBOUR_AVATAR_HEIGHT: f32 = 1.9;

/// `AvatarAppearance.AVBOXAJUST` at Pin8. Added to the physics box Z only.
pub(super) const NEIGHBOUR_PHYSICS_BOX_ADJUST: f32 = 0.2;

/// Air under the capsule when it is created, in metres.
///
/// The resting centre is this far below `LANDING`. A C# arrival may fall
/// (`CSHARP_LANDING_FALL`) and may not rise, so the seed must not start the
/// capsule inside the terrain: that contact push lifts Z through the landing.
/// Five centimetres does not reach the FALLDOWN gate (faster than 3 m/s for
/// longer than 800 ms) before the return transfer's standing-animation check.
pub(super) const NEIGHBOUR_FOOT_CLEARANCE: f32 = 0.05;

/// Flat terrain that leaves `NEIGHBOUR_FOOT_CLEARANCE` under the capsule of a
/// `visual_height` avatar spawned at `LANDING`.
pub(super) fn neighbour_landing_floor(visual_height: f32) -> f32 {
    let half_box = (visual_height + NEIGHBOUR_PHYSICS_BOX_ADJUST) * 0.5_f32;
    LANDING[2] - half_box - NEIGHBOUR_FOOT_CLEARANCE
}

/// Which server runs a region whose captures a check reads.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum RegionServer {
    /// Tranquillity at the pin.
    CSharp,
    /// `ferroan-region`.
    Ferroan,
}

/// How far below `LANDING` a C# region's arrival may report the avatar, in metres.
///
/// At Pin8 `c401bceecd`, `ScenePresence.CompleteMovement` calls `MakeRootAgent`,
/// which adds the avatar's physics actor (`AddToPhysicalScene`, ScenePresence.cs
/// lines 1619 and 1623) before `MoveAgentIntoRegion` samples `AbsolutePosition`
/// (line 2441). In between, `TriggerOnMakeRootAgent` (line 1649) makes two
/// synchronous Robust calls on a teleport arrival: Presence `ReportAgent`
/// (PresenceDetector.cs line 86) and GridUser `SetLastPosition`
/// (ActivityDetector.cs line 89). The avatar falls under ubODE's 9.8 m/s²
/// (`gravityz`, ODEScene.cs line 210) for that wall time, which grows on a slow
/// runner. PR #242's run 45556306815 sent Z 29.9676: 0.032 m, about 81 ms of
/// free fall from rest. One metre is about 0.45 s, five times that, and still
/// catches a landing at ground height (about 25 m). A Ferroan region holds its
/// actor until the arrival samples the pose (QR29), so its arrivals get no
/// window.
const CSHARP_LANDING_FALL: f32 = 1.0;

struct NeighbourSide {
    label: &'static str,
    /// The server that runs this side's region and sends its viewer packets.
    server: RegionServer,
    udp_file: &'static str,
    http_file: &'static str,
    region_id: &'static str,
    region_name: &'static str,
    x: u32,
    y: u32,
    /// `AgentMovementComplete` handle for this region.
    here: u64,
    /// `TeleportFinish` names the region being entered.
    entering: u64,
    /// `AgentData.region_id` is the region the avatar is leaving.
    source_region_id: &'static str,
    movement_complete: usize,
    negotiated: usize,
    enable_simulator: usize,
    establish: usize,
    close_agent: usize,
}

/// Both directions of `cargo xtask live run neighbour grid` at pin `1d7abb8337`.
///
/// The same checks run on the committed redacted files and on a fresh capture.
/// Ports, capability paths and session ids are not compared. `home` is the
/// server that ran the home region (`--region ferroan` makes it Ferroan); the
/// neighbour region is always C#.
pub(super) fn compare_neighbour_teleport(
    directory: &Path,
    home: RegionServer,
) -> Result<String, String> {
    let home = side_home(home);
    let neighbour = side_neighbour();
    let home_udp = check_udp_side(directory, &home)?;
    let neighbour_udp = check_udp_side(directory, &neighbour)?;
    let home_http = check_http_side(directory, &home)?;
    let neighbour_http = check_http_side(directory, &neighbour)?;
    Ok(format!(
        "teleport neighbour bytes: simulation service 0.8 both ways (TransferAgent_V2); QueryAccess viaTeleport at (128, 128, 30) x{}; CreateAgent child flags 16 x{}; UpdateAgent AgentData wait_for_root x{}; ReleaseAgent {}; CloseAgent {} on the neighbour; TeleportStart flags 16 x{}; event-queue TeleportFinish location 4 sim access 13 flags 16 size 256 x{}; AgentMovementComplete (128, 128, 30) look (1, 0, 0) x{}; UseCircuitCode {}; CrossedRegion {}; EnableSimulator {}; no UDP TeleportFinish; circuit HomeURI and standing animation both ways",
        home_http.queries + neighbour_http.queries,
        home_http.creates + neighbour_http.creates,
        home_http.updates + neighbour_http.updates,
        home_http.releases + neighbour_http.releases,
        neighbour_http.closes,
        home_udp.starts + neighbour_udp.starts,
        home_http.finishes + neighbour_http.finishes,
        home_udp.landings + neighbour_udp.landings,
        home_udp.circuits + neighbour_udp.circuits,
        home_http.crossed + neighbour_http.crossed,
        home_http.enables + neighbour_http.enables,
    ))
}

fn side_home(server: RegionServer) -> NeighbourSide {
    NeighbourSide {
        label: "home",
        server,
        udp_file: "capture-udp.cap",
        http_file: "proxy-home.cap",
        region_id: crate::live::REGION_UUID,
        region_name: super::HOME_NAME,
        x: super::HOME_X,
        y: super::HOME_Y,
        here: region_handle(super::HOME_X, super::HOME_Y),
        entering: region_handle(super::NEIGHBOUR_X, super::NEIGHBOUR_Y),
        source_region_id: super::NEIGHBOUR_UUID,
        movement_complete: 2,
        negotiated: 2,
        enable_simulator: 0,
        establish: 0,
        close_agent: 0,
    }
}

fn side_neighbour() -> NeighbourSide {
    NeighbourSide {
        label: "neighbour",
        server: RegionServer::CSharp,
        udp_file: "capture-udp-neighbour.cap",
        http_file: "proxy-neighbour.cap",
        region_id: super::NEIGHBOUR_UUID,
        region_name: super::NEIGHBOUR_NAME,
        x: super::NEIGHBOUR_X,
        y: super::NEIGHBOUR_Y,
        here: region_handle(super::NEIGHBOUR_X, super::NEIGHBOUR_Y),
        entering: region_handle(super::HOME_X, super::HOME_Y),
        source_region_id: crate::live::REGION_UUID,
        movement_complete: 1,
        negotiated: 1,
        enable_simulator: 1,
        establish: 1,
        close_agent: 1,
    }
}

fn region_handle(x: u32, y: u32) -> u64 {
    (u64::from(x) << 40) | (u64::from(y) << 8)
}

struct UdpCounts {
    circuits: usize,
    starts: usize,
    landings: usize,
}

fn check_udp_side(directory: &Path, side: &NeighbourSide) -> Result<UdpCounts, String> {
    use ferroan_protocol::msgs::{
        AgentMovementComplete, TeleportFinish, TeleportStart, UseCircuitCode,
    };
    use ferroan_protocol::{Msg, PacketFlags, parse_packet};
    let captured = records(&directory.join(side.udp_file))?;
    let mut circuits = 0usize;
    let mut starts = 0usize;
    let mut udp_finish = 0usize;
    let mut landings = 0usize;
    let mut movement = 0usize;
    // Each arrival's position and look, so a failed run names what it sent.
    let mut arrivals = Vec::new();
    for (index, record) in captured.iter().enumerate() {
        if !matches!(record.kind, Kind::UdpIn | Kind::UdpOut) {
            return Err(format!(
                "{} UDP capture record {index} has kind {:?}",
                side.label, record.kind
            ));
        }
        let packet = parse_packet(&record.bytes).map_err(|error| {
            format!(
                "{} UDP record {index} ({:?}) does not parse: {error}",
                side.label, record.kind
            )
        })?;
        if packet.resent() {
            continue;
        }
        let reliable = packet.reliable();
        let zerocoded = packet.flags & PacketFlags::ZEROCODED != 0;
        if record.kind == Kind::UdpIn && packet.id == UseCircuitCode::ID {
            packet
                .decode::<UseCircuitCode>()
                .map_err(|_| format!("{} UseCircuitCode did not decode", side.label))?;
            if !reliable || zerocoded {
                return Err(format!(
                    "{} UseCircuitCode is not reliable and unencoded",
                    side.label
                ));
            }
            circuits += 1;
        }
        if record.kind == Kind::UdpOut && packet.id == TeleportStart::ID {
            let decoded = packet
                .decode::<TeleportStart>()
                .map_err(|_| format!("{} TeleportStart did not decode", side.label))?;
            if !reliable || zerocoded || decoded.info.teleport_flags != TELEPORT_FLAGS {
                return Err(format!(
                    "{} TeleportStart is not reliable, unencoded, flags {TELEPORT_FLAGS}",
                    side.label
                ));
            }
            starts += 1;
        }
        if packet.id == TeleportFinish::ID {
            udp_finish += 1;
        }
        if record.kind == Kind::UdpOut && packet.id == AgentMovementComplete::ID {
            let decoded = packet
                .decode::<AgentMovementComplete>()
                .map_err(|_| format!("{} AgentMovementComplete did not decode", side.label))?;
            if !reliable || zerocoded || decoded.data.region_handle != side.here {
                return Err(format!(
                    "{} AgentMovementComplete is not reliable, unencoded, on this region",
                    side.label
                ));
            }
            if !known_agent(decoded.agent_data.agent_id) {
                return Err(format!(
                    "{} AgentMovementComplete agent is not the harness owner",
                    side.label
                ));
            }
            movement += 1;
            let position = decoded.data.position.to_array();
            let look_at = decoded.data.look_at.to_array();
            arrivals.push(format!("{position:?} look {look_at:?}"));
            if is_landing(position, look_at, side.server) {
                landings += 1;
            }
        }
    }
    if circuits != 1
        || starts != 1
        || udp_finish != 0
        || landings != 1
        || movement != side.movement_complete
    {
        return Err(format!(
            "{} viewer sequence: UseCircuitCode {circuits}, TeleportStart {starts}, UDP TeleportFinish {udp_finish}, landing {landings}, AgentMovementComplete {movement} (at {})",
            side.label,
            arrivals.join("; ")
        ));
    }
    Ok(UdpCounts {
        circuits,
        starts,
        landings,
    })
}

struct HttpCounts {
    queries: usize,
    creates: usize,
    updates: usize,
    releases: usize,
    closes: usize,
    finishes: usize,
    crossed: usize,
    enables: usize,
}

fn check_http_side(directory: &Path, side: &NeighbourSide) -> Result<HttpCounts, String> {
    let captured = records(&directory.join(side.http_file))?;
    let mut queries = 0usize;
    let mut creates = 0usize;
    let mut updates = 0usize;
    let mut releases = 0usize;
    let mut closes = 0usize;
    let mut negotiated = 0usize;
    let mut trues = 0usize;
    let mut close_replies = 0usize;
    let meters_x = (side.x * 256).to_string();
    let meters_y = (side.y * 256).to_string();
    for record in &captured {
        if record.kind != Kind::HttpRequest {
            continue;
        }
        let request = Message::parse(&record.bytes)?;
        let path = if let Some((path, _)) = request.path.split_once('?') {
            path
        } else {
            request.path.as_str()
        };
        if request.method == "QUERYACCESS" && path.starts_with("/agent/") {
            let body = json_body(&request, side.label)?;
            if body.get("position").and_then(Value::as_str) != Some(LANDING_POS) {
                continue;
            }
            if body.get("viaTeleport").and_then(Value::as_bool) != Some(true) {
                return Err(format!(
                    "{} QueryAccess viaTeleport is not true",
                    side.label
                ));
            }
            if body.get("agent_home_uri").and_then(Value::as_str) != Some("/") {
                return Err(format!(
                    "{} QueryAccess did not carry the fixture account's HomeURI",
                    side.label
                ));
            }
            if !path.contains(side.region_id) {
                return Err(format!(
                    "{} QueryAccess path is not this region",
                    side.label
                ));
            }
            if body.get("my_version").and_then(Value::as_str) != Some("SIMULATION/0.3") {
                return Err(format!(
                    "{} QueryAccess my_version is not SIMULATION/0.3",
                    side.label
                ));
            }
            require_version(
                &body,
                "simulation_service_supported_min",
                SERVICE_03,
                side.label,
            )?;
            require_version(
                &body,
                "simulation_service_supported_max",
                SERVICE_08,
                side.label,
            )?;
            require_version(
                &body,
                "simulation_service_accepted_min",
                SERVICE_03,
                side.label,
            )?;
            require_version(
                &body,
                "simulation_service_accepted_max",
                SERVICE_08,
                side.label,
            )?;
            context_versions(&body, side.label)?;
            queries += 1;
        } else if request.method == "POST" && path.starts_with("/agent/") {
            let body = json_body(&request, side.label)?;
            if body.get("teleport_flags").and_then(Value::as_str) != Some("16")
                || body.get("start_pos").and_then(Value::as_str) != Some(LANDING_POS)
            {
                continue;
            }
            if body.get("child").and_then(Value::as_bool) != Some(true) {
                return Err(format!("{} CreateAgent child is not true", side.label));
            }
            for key in ["viewer", "channel", "mac", "id0"] {
                if body
                    .get(key)
                    .and_then(Value::as_str)
                    .is_none_or(|text| text.is_empty())
                {
                    return Err(format!("{} CreateAgent {key} is empty", side.label));
                }
            }
            if body.get("packed_appearance").is_none() {
                return Err(format!(
                    "{} CreateAgent has no packed appearance",
                    side.label
                ));
            }
            require_destination(&body, side, &meters_x, &meters_y)?;
            context_versions(&body, side.label)?;
            creates += 1;
        } else if request.method == "PUT" && path.starts_with("/agent/") {
            let body = json_body(&request, side.label)?;
            if body.get("message_type").and_then(Value::as_str) != Some("AgentData") {
                continue;
            }
            if body.get("wait_for_root").and_then(Value::as_bool) != Some(true) {
                return Err(format!(
                    "{} UpdateAgent wait_for_root is not true",
                    side.label
                ));
            }
            if body.get("position").and_then(Value::as_str) != Some(LANDING_POS) {
                return Err(format!(
                    "{} UpdateAgent position is not {LANDING_POS}",
                    side.label
                ));
            }
            let stand = json!({"animation": "2408fe9e-df1d-1d7d-f4ff-1384fa7b350f", "seq_num": 1});
            if body["default_animation"] != stand
                || body["animation_state"] != stand
                || body["motion_state"] != 6
            {
                return Err(format!(
                    "{} UpdateAgent differs from the Q18a standing animation",
                    side.label
                ));
            }
            if body.get("region_id").and_then(Value::as_str) != Some(side.source_region_id) {
                return Err(format!(
                    "{} UpdateAgent region_id is not the source region",
                    side.label
                ));
            }
            require_destination(&body, side, &meters_x, &meters_y)?;
            context_versions(&body, side.label)?;
            updates += 1;
        } else if request.method == "DELETE" && path.starts_with("/agent/") {
            if path.contains("release") {
                releases += 1;
            } else if path.contains(side.region_id) {
                closes += 1;
            } else {
                return Err(format!("{} CloseAgent path is not this region", side.label));
            }
        }
    }
    for record in &captured {
        if record.kind != Kind::HttpResponse {
            continue;
        }
        let reply = Message::parse(&record.bytes)?;
        let Ok(text) = reply.text() else {
            continue;
        };
        let trimmed = text.trim();
        if trimmed == "True" {
            trues += 1;
        }
        if let Some(rest) = trimmed.strip_prefix("OpenSim agent ") {
            let id = uuid::Uuid::parse_str(rest.trim())
                .map_err(|_| format!("{} CloseAgent reply is not an agent id", side.label))?;
            if !known_agent(id) {
                return Err(format!(
                    "{} CloseAgent reply agent is not the harness owner",
                    side.label
                ));
            }
            close_replies += 1;
        }
        if let Some(value) = trimmed.strip_prefix('{').map(|_| trimmed) {
            let Ok(body) = serde_json::from_str::<Value>(value) else {
                continue;
            };
            if body.get("negotiated_outbound_version").is_some() {
                if body.get("success") != Some(&Value::Bool(true))
                    || body.get("version").and_then(Value::as_str) != Some("SIMULATION/0")
                {
                    return Err(format!(
                        "{} QueryAccess response is not success at legacy SIMULATION/0",
                        side.label
                    ));
                }
                require_version(&body, "negotiated_inbound_version", SERVICE_08, side.label)?;
                require_version(&body, "negotiated_outbound_version", SERVICE_08, side.label)?;
                negotiated += 1;
            }
        }
    }
    let events = check_events(&captured, side)?;
    if queries != 1
        || creates != 1
        || updates != 1
        || releases != 0
        || closes != side.close_agent
        || close_replies != side.close_agent
        || negotiated != side.negotiated
        || trues == 0
    {
        return Err(format!(
            "{} HTTP: QueryAccess {queries}, CreateAgent {creates}, UpdateAgent {updates}, ReleaseAgent {releases}, CloseAgent {closes} replies {close_replies}, negotiated {negotiated}, True {trues}",
            side.label
        ));
    }
    Ok(HttpCounts {
        queries,
        creates,
        updates,
        releases,
        closes,
        finishes: events.finishes,
        crossed: events.crossed,
        enables: events.enables,
    })
}

struct EventCounts {
    finishes: usize,
    crossed: usize,
    enables: usize,
}

fn check_events(records: &[Record], side: &NeighbourSide) -> Result<EventCounts, String> {
    let mut finishes = 0usize;
    let mut crossed = 0usize;
    let mut enables = 0usize;
    let mut establish = 0usize;
    for record in records {
        if record.kind != Kind::HttpResponse {
            continue;
        }
        let reply = Message::parse(&record.bytes)?;
        if !reply.content_type.contains("xml") && !reply.content_type.contains("llsd") {
            continue;
        }
        let Ok(text) = reply.text() else {
            continue;
        };
        if !text.contains("<llsd") && !text.contains("<LLSD") {
            continue;
        }
        let value = ferroan_llsd::from_xml(text.as_bytes())
            .map_err(|error| format!("{} event queue: {error}", side.label))?;
        if !value.has("events") {
            continue;
        }
        for event in value.get("events").as_array() {
            match event.get("message").as_str() {
                "CrossedRegion" => crossed += 1,
                "EnableSimulator" => enables += 1,
                "EstablishAgentCommunication" => establish += 1,
                "TeleportFinish" => {
                    check_teleport_finish(event, side)?;
                    finishes += 1;
                }
                _ => {}
            }
        }
    }
    if finishes != 1
        || crossed != 0
        || enables != side.enable_simulator
        || establish != side.establish
    {
        return Err(format!(
            "{} events: TeleportFinish {finishes}, CrossedRegion {crossed}, EnableSimulator {enables}, EstablishAgentCommunication {establish}",
            side.label
        ));
    }
    Ok(EventCounts {
        finishes,
        crossed,
        enables,
    })
}

fn require_be_u32(
    value: &ferroan_llsd::Llsd,
    expected: u32,
    label: &str,
    key: &str,
) -> Result<(), String> {
    match value {
        ferroan_llsd::Llsd::Binary(bytes) if bytes.len() == 4 => {
            let got = u32::from_be_bytes([bytes[0], bytes[1], bytes[2], bytes[3]]);
            if got == expected {
                Ok(())
            } else {
                Err(format!("{label} TeleportFinish {key} is not {expected}"))
            }
        }
        _ => Err(format!(
            "{label} TeleportFinish {key} is not a 4-byte binary integer"
        )),
    }
}

fn check_teleport_finish(event: &ferroan_llsd::Llsd, side: &NeighbourSide) -> Result<(), String> {
    let info = event.get("body").get("Info").at(0);
    // EventQueueGetHandlers.TeleportFinishEvent stores LocationID 4.
    // The caller passes 0. The viewer sees 4. The capture stores those
    // four counts as 4-byte big-endian binary. An integer reads as zero.
    require_be_u32(info.get("LocationID"), 4, side.label, "LocationID")?;
    require_be_u32(
        info.get("TeleportFlags"),
        TELEPORT_FLAGS,
        side.label,
        "TeleportFlags",
    )?;
    require_be_u32(info.get("RegionSizeX"), 256, side.label, "RegionSizeX")?;
    require_be_u32(info.get("RegionSizeY"), 256, side.label, "RegionSizeY")?;
    if !matches!(info.get("SimAccess"), ferroan_llsd::Llsd::Integer(13))
        || !matches!(info.get("SimPort"), ferroan_llsd::Llsd::Integer(_))
        || info.get("RegionHandle").as_u64() != side.entering
    {
        return Err(format!(
            "{} TeleportFinish fields are not location 4, access 13, flags 16, size 256, destination handle",
            side.label
        ));
    }
    let port = info.get("SimPort").as_i32();
    let seed = info.get("SeedCapability").as_str();
    if !(1..=65535).contains(&port) || info.get("SimIP").as_binary() != [127, 0, 0, 1] {
        return Err(format!(
            "{} TeleportFinish endpoint is not loopback with a port",
            side.label
        ));
    }
    if !seed.starts_with("http://") || !seed.contains("/CAPS/") {
        return Err(format!("{} TeleportFinish has no caps seed", side.label));
    }
    if !known_agent(info.get("AgentID").as_uuid()) {
        return Err(format!(
            "{} TeleportFinish agent is not the harness owner",
            side.label
        ));
    }
    Ok(())
}

fn json_body(message: &Message, label: &str) -> Result<Value, String> {
    if !message.content_type.contains("json") {
        return Err(format!("{label} agent body is not JSON"));
    }
    serde_json::from_str(&message.text()?).map_err(|_| format!("{label} agent body is not JSON"))
}

fn require_version(body: &Value, key: &str, expected: f64, label: &str) -> Result<(), String> {
    let Some(got) = body.get(key).and_then(Value::as_f64) else {
        return Err(format!("{label} is missing {key}"));
    };
    if (got - expected).abs() < 1.0e-5 {
        Ok(())
    } else {
        Err(format!("{label} {key} is not {expected}"))
    }
}

fn context_versions(body: &Value, label: &str) -> Result<(), String> {
    let Some(context) = body.get("context") else {
        return Err(format!("{label} is missing context"));
    };
    require_version(context, "InboundVersion", SERVICE_08, label)?;
    require_version(context, "OutboundVersion", SERVICE_08, label)
}

fn require_destination(
    body: &Value,
    side: &NeighbourSide,
    meters_x: &str,
    meters_y: &str,
) -> Result<(), String> {
    if body.get("destination_uuid").and_then(Value::as_str) != Some(side.region_id)
        || body.get("destination_name").and_then(Value::as_str) != Some(side.region_name)
        || body.get("destination_x").and_then(Value::as_str) != Some(meters_x)
        || body.get("destination_y").and_then(Value::as_str) != Some(meters_y)
    {
        return Err(format!(
            "{} destination is not {} at {},{}",
            side.label, side.region_name, side.x, side.y
        ));
    }
    Ok(())
}

fn known_agent(id: uuid::Uuid) -> bool {
    id == uuid::Uuid::from_u128(1) || id.to_string() == crate::live::ESTATE_OWNER
}

/// Whether an arrival's `AgentMovementComplete` is the landing at `LANDING`
/// facing `LANDING_LOOK`.
///
/// X, Y and the look are exact to 0.001 on every region, and so is Z on a
/// Ferroan region. On a C# region Z may lie up to `CSHARP_LANDING_FALL` below
/// the landing point, never above it.
fn is_landing(position: [f32; 3], look_at: [f32; 3], server: RegionServer) -> bool {
    let [x, y, z] = position;
    let [landing_x, landing_y, landing_z] = LANDING;
    let z_ok = match server {
        RegionServer::Ferroan => (z - landing_z).abs() < NEAR,
        RegionServer::CSharp => z < landing_z + NEAR && z > landing_z - CSHARP_LANDING_FALL,
    };
    near_vec([x, y, 0.0], [landing_x, landing_y, 0.0]) && z_ok && near_vec(look_at, LANDING_LOOK)
}

const NEAR: f32 = 0.001;

fn near_vec(got: [f32; 3], expected: [f32; 3]) -> bool {
    got.iter()
        .zip(expected)
        .all(|(got, expected)| (got - expected).abs() < NEAR)
}

/// Presence `logoutregion` at Ferroan region start and stop.
///
/// `presence_capture` is the capture this run's home region posted its
/// presence to: `Some` for a `--region ferroan --rust login` run, whose
/// `PresenceServerURI` is the capturing proxy `grid.rs::run_linux` binds in
/// front of the Rust presence listener for the region's whole lifetime
/// (Q36g2), and `None` for every other Ferroan run, which posts to C# Robust's
/// private port and is read there. Both paths require the two calls and
/// compare each form with the pin's own recording, so no configuration
/// answers `not compared`: a run that witnesses neither refuses, and the
/// line it answers names which capture it read.
pub(super) fn compare_logout_region(
    directory: &Path,
    presence_capture: Option<&Path>,
) -> Result<String, String> {
    let fixture: Value = serde_json::from_slice(&bounded(
        &crate::repo_root().join("fixtures/pin3/login-robustness.json"),
        MAX_BODY,
    )?)
    .map_err(|error| error.to_string())?;
    let fixture_region = fixture["logout_region"]["region"]
        .as_str()
        .ok_or("logoutregion fixture has no region")?;
    let expected = fixture["logout_region"]["calls"][0]["request"]
        .as_str()
        .ok_or("logoutregion fixture has no request")?
        .replace(fixture_region, crate::live::REGION_UUID);
    let (capture, witness) = match presence_capture {
        Some(path) => (
            path.to_path_buf(),
            ", through the capture in front of the Rust presence listener",
        ),
        None => (directory.join("proxy-robust-private.cap"), ""),
    };
    let records = records(&capture)?;
    let mut found = 0usize;
    for record in &records {
        if record.kind != Kind::HttpRequest {
            continue;
        }
        let request = Message::parse(&record.bytes)?;
        if request.method != "POST" || request.path != "/presence" {
            continue;
        }
        let fields = parse_query_string(&request.text()?).map_err(|error| error.to_string())?;
        if text_field(&fields, "METHOD").unwrap_or_default() != "logoutregion" {
            continue;
        }
        if text_field(&fields, "RegionID")? != crate::live::REGION_UUID {
            continue;
        }
        if fields.contains_key("SessionID") {
            return Err("logoutregion capture includes SessionID".into());
        }
        let body = request.text()?;
        if body != expected {
            return Err("logoutregion form differs from the C# fixture".into());
        }
        found += 1;
    }
    if found != 2 {
        return Err(format!(
            "expected two Presence logoutregion calls for the Ferroan region, found {found}"
        ));
    }
    Ok(format!(
        "presence logoutregion: start and stop match the C# form{witness}"
    ))
}

/// How many entries of one run's presence call log a settle error lists
/// (Q974, `probe.presence-call-log`). The rest are counted and named as a
/// count. An entry is one call, or one run of consecutive calls that posted
/// the same form.
const PRESENCE_CALL_LOG_ENTRIES: usize = 32;

/// How many characters of one call's `METHOD` the line prints (Q974,
/// `probe.presence-call-log`).
///
/// `METHOD` is outside input and nothing above this line bounds its width:
/// `parse_query_string` bounds the whole form to `ferroan_http`'s
/// `MAX_QUERY_BYTES` (1 MiB) and its field count to `MAX_FIELDS` (4096), and not
/// one field's value, so a capture holding thirty-two calls each posting a
/// megabyte-long method would otherwise put thirty-two megabytes into a settle
/// error. Twenty-four is the width of every method the pin's handler names --
/// `PresenceServerPostHandler.cs` 73-91 takes `login`, `logout`, `logoutregion`,
/// `report`, `getagent` and `getagents`, the longest of them twelve characters --
/// with room for the ones a viewer or a tool invents, and past it the entry is
/// marked as truncated rather than silently shortened, because a method the pin
/// does not name is itself worth seeing and the pin logs it as unknown
/// (`PresenceServerPostHandler.cs` 94).
const PRESENCE_METHOD_CHARS: usize = 24;

/// One run of consecutive presence calls that posted the same form, as the
/// capture holds it (Q974).
///
/// A run is what keeps the bound affordable once a read is listed beside a
/// write: the settle's own `getagents` poll posts every 100 milliseconds for
/// the whole `SERVICE_DEADLINE` window, and four hundred of those are one fact
/// -- when they started, when they stopped and how many there were -- not four
/// hundred lines that push the region's two logouts out of the bound.
struct PresenceRun {
    /// The form the run's calls posted. Held to tell two calls apart that print
    /// the same way, `uuids[]=` against `uuids`, and never printed: a session
    /// id inside a form is a credential, so the line carries only
    /// [`call_identities`]' 8-character prefixes.
    form: String,
    /// The call's method as [`call_method`] holds it for the line: bounded in
    /// width, and marked when the capture posted more than that.
    method: String,
    /// The call's identities as the line prints them, and the `settling=` mark
    /// beside them when the batch holds the settling user (Q974). Taken once at
    /// the push rather than per call, because every call in a run posted the
    /// form the run is keyed on and so carries the same mark.
    identities: String,
    /// When the run started and stopped, both relative to the first presence
    /// call the capture holds.
    first: u64,
    last: u64,
    count: usize,
}

impl PresenceRun {
    fn line(&self) -> String {
        if self.count == 1 {
            format!("+{}ms {}{}", self.first, self.method, self.identities)
        } else {
            format!(
                "+{}ms..+{}ms {}{} ×{}",
                self.first, self.last, self.method, self.identities, self.count
            )
        }
    }
}

/// The presence calls one run's proxies saw, in the order they arrived (Q974).
///
/// A settle that fails says GridUser and Presence were not both at rest when
/// its window closed. That is the state and not the cause, and the cause is an
/// order: the pinned service writes both of its static caches from a row it
/// read (`PresenceService.cs` 167-168 for a `report`, 193-194 for a `getagent`,
/// 212-213 and 227-228 for a `getagents`) and `LogoutAgent` deletes the row and
/// removes both caches at 113-118, so a read or a report whose store access
/// precedes that delete and whose cache writes follow its removes leaves the
/// session reported after a logout that answered `Success`. Only the order
/// tells that apart from a logout that never arrived, so the line lists the
/// calls with the time each arrived -- and a read among them, because a read
/// writes the caches too (193-194, 212-213 and 227-228) and a `getagents` that
/// lands across the logout is one of the two orders that leaves the row. A read
/// that is part of the settle's own poll is listed as a run: when it started,
/// when it stopped and how many there were.
///
/// The capture is the one this run's presence calls went through:
/// `proxy-presence.cap` under `--rust login` (Q36g2), and
/// `proxy-robust-private.cap` for every other shape — the same file
/// [`compare_logout_region`] reads the two `logoutregion` calls from, because a
/// Ferroan run's `PresenceServerURI` resolves to the private proxy
/// (`GridCommon.ini.example` 156 against `grid.rs` 354-360). An empty string
/// means the run bound no presence capture and there is nothing to say.
///
/// `settling` is the user the settle was waiting for, and the one identity the
/// line marks (Q974). A viewer's online-notification request can name several
/// users at once (`PresenceModule.cs` 116, 124), the handler passes every id on
/// (`PresenceServerPostHandler.cs` 218-226) and the service visits each
/// (`PresenceService.cs` 208), so one `getagents` reads the settling user beside
/// another. [`call_identities`] prints the first element of such a batch alone,
/// so two orders that differ only in which side of a logout read the settling
/// user print one history between them, and the operator cannot tell which side
/// a read landed on -- which is the whole of what this line exists to say. Every
/// batch that holds the user at any position therefore carries a `settling=`
/// mark, and it is the mark and not the printed identities that carries the
/// difference. `None` is a caller with no user of its own to settle, and the
/// mark is then never printed.
pub(super) fn presence_call_readout(directory: &Path, settling: Option<&str>) -> String {
    let Some(path) = presence_capture(directory) else {
        return String::new();
    };
    let name = path
        .file_name()
        .map(|name| name.to_string_lossy().into_owned())
        .unwrap_or_else(|| path.display().to_string());
    let records = match records(&path) {
        Ok(records) => records,
        Err(error) => return format!("the presence capture {name} could not be read: {error}"),
    };
    let mut base: Option<u64> = None;
    let mut runs: Vec<PresenceRun> = Vec::new();
    let mut writes = 0usize;
    let mut total = 0usize;
    let mut dropped = 0usize;
    let mut unreadable = 0usize;
    // Whether the call before this one extended the last listed run, which is
    // what makes "consecutive" mean consecutive past the bound.
    let mut contiguous = false;
    for record in &records {
        if record.kind != Kind::HttpRequest {
            continue;
        }
        let Ok(request) = Message::parse(&record.bytes) else {
            continue;
        };
        if request.method != "POST" || request.path != "/presence" {
            continue;
        }
        // A presence call this could not read is counted and not skipped in
        // silence. "Holds no presence call" has to mean exactly that, so a
        // capture holding calls whose body is not text or whose form does not
        // parse says so instead of reporting a quiet run.
        //
        // It also ends the run listed before it, for the reason the bound does:
        // a poll, a presence POST the line could not read and the same poll
        // again are two calls and not one consecutive pair, and folding the
        // second into the first would print a span across a call the line does
        // not name. The two branches below are the ones a call *known* to be a
        // presence POST reaches -- its method and path matched above -- and not
        // the `Message::parse` one before them, where a record that is not a
        // parseable HTTP message is not known to be a presence call at all.
        let Ok(text) = request.text() else {
            unreadable += 1;
            contiguous = false;
            continue;
        };
        let Ok(fields) = parse_query_string(&text) else {
            unreadable += 1;
            contiguous = false;
            continue;
        };
        total += 1;
        // Relative to the first presence call the capture holds, read or write:
        // the line names the order the calls arrived in, and a read that lands
        // first is part of that order.
        let at = *base.get_or_insert(record.time_ms);
        let elapsed = record.time_ms.saturating_sub(at);
        let method = call_field(&fields, "METHOD").unwrap_or_default();
        if PRESENCE_WRITES
            .iter()
            .any(|write| method.eq_ignore_ascii_case(write))
        {
            writes += 1;
        }
        // Consecutive calls that posted the same form are one run, so the
        // settle's poll is one entry and the region's two logouts stay inside
        // the bound. The form is the key and not the printed half of the entry,
        // because `uuids[]=` and `uuids=` print the same identities and are two
        // different requests.
        //
        // `contiguous` is what makes "consecutive" mean consecutive once the
        // bound is reached. After it, every call that matches no listed run is
        // dropped and the last listed run stops being the run the next call
        // arrived after; without the flag a capture holding thirty-two distinct
        // calls and then a poll would fold that poll into whichever listed
        // entry happened to post the same form, and print a span and a count
        // straddling calls the line does not name.
        if contiguous
            && let Some(run) = runs.last_mut()
            && run.form == text
        {
            run.last = elapsed;
            run.count += 1;
            continue;
        }
        if runs.len() == PRESENCE_CALL_LOG_ENTRIES {
            dropped += 1;
            contiguous = false;
            continue;
        }
        runs.push(PresenceRun {
            form: text.clone(),
            // The line's method and the writes test above read the call's method
            // from different places on purpose: what the call posted decides
            // whether it changed state, and what the line prints is bounded
            // whatever the call posted.
            method: call_method(&fields),
            identities: call_identities(&fields, settling),
            first: elapsed,
            last: elapsed,
            count: 1,
        });
        contiguous = true;
    }
    if total == 0 {
        return if unreadable == 0 {
            format!("the presence capture {name} holds no presence call")
        } else {
            format!(
                "the presence capture {name} holds no readable presence call; \
                 {unreadable} could not be parsed"
            )
        };
    }
    let entries: Vec<String> = runs.iter().map(PresenceRun::line).collect();
    let mut readout = format!(
        "presence calls the proxy saw in {name}, in the order they arrived: \
         {} of {total} changed state — {}",
        writes,
        entries.join("; ")
    );
    if dropped > 0 {
        // The bound reports through its own id, once per readout and not once
        // per dropped call. `observed` is every call the capture held rather
        // than the position the first drop landed at, because the figure a
        // reader needs is how much of the order the line is missing; each listed
        // run stands for every call inside it, so the sum is the whole.
        let seen: u64 = runs
            .iter()
            .map(|run| run.count as u64)
            .sum::<u64>()
            .saturating_add(dropped as u64);
        ferroan_diag::drop_bound(
            ferroan_diag::PROBE_PRESENCE_CALL_LOG,
            ferroan_diag::Kind::Hard,
            PRESENCE_CALL_LOG_ENTRIES as u64,
            seen,
            "settle presence call log",
        );
        readout.push_str(&format!(
            "; {dropped} more past the {PRESENCE_CALL_LOG_ENTRIES} listed"
        ));
    }
    if unreadable > 0 {
        readout.push_str(&format!("; {unreadable} could not be parsed"));
    }
    readout
}

/// The presence methods that write, and so the ones a leftover row can come
/// from. A read is listed beside them, because a read writes both caches too
/// and which side of a logout it landed on is half of the order -- but the
/// settle's own `getagents` poll runs every 100 milliseconds for the whole
/// 40-second window, so a run of consecutive calls that posted the same form is
/// one entry carrying its span and its count rather than four hundred lines.
const PRESENCE_WRITES: &[&str] = &["report", "logout", "logoutregion", "login", "verify"];

/// The presence capture this run bound in front of its presence endpoint, if
/// any. `proxy-presence.cap` exists only under `--rust login` (Q36g2); every
/// other shape posts to the private proxy, whose capture is
/// `proxy-robust-private.cap`.
fn presence_capture(directory: &Path) -> Option<std::path::PathBuf> {
    ["proxy-presence.cap", "proxy-robust-private.cap"]
        .iter()
        .map(|name| directory.join(name))
        .find(|path| path.is_file())
}

/// One field of a captured presence form, as text. `getagents` carries its ids
/// as a repeated parameter, which the query parser holds as a list.
fn call_field<'a>(fields: &'a FieldMap, key: &str) -> Option<&'a str> {
    match fields.get(key) {
        Some(Field::Str(value)) => Some(value.as_str()),
        Some(Field::List(values)) => values.first().map(String::as_str),
        _ => None,
    }
}

/// One call's method as the line prints it, at most
/// [`PRESENCE_METHOD_CHARS`] characters and marked with an ellipsis when the
/// capture posted more. A method is the one part of an entry that is not an id,
/// so it is not one of the 8-character prefixes [`call_identities`] takes; it is
/// outside input all the same, and the ellipsis is what tells a reader that the
/// method they are looking at is not the whole of it.
fn call_method(fields: &FieldMap) -> String {
    let method = call_field(fields, "METHOD").unwrap_or_default();
    let total = method.chars().count();
    let short: String = method.chars().take(PRESENCE_METHOD_CHARS).collect();
    if total > PRESENCE_METHOD_CHARS {
        format!("{short}…")
    } else {
        short
    }
}

/// The fields of a presence form that name an identity, each with the name the
/// line prints it under (Q974). `uuids[]` is listed beside `uuids` because a map
/// built by hand can hold either, though `parse_query` strips the suffix from a
/// capture's key and so only ever produces the bare one.
const PRESENCE_IDENTITIES: &[(&str, &str)] = &[
    ("SessionID", "session"),
    ("UserID", "user"),
    ("uuids[]", "user"),
    ("uuids", "user"),
    ("RegionID", "region"),
];

/// The identities one presence call named, each as an 8-character prefix, and
/// beside them a `settling=` mark when the call's batch holds the settling user
/// at any position (Q974).
///
/// A session id is a credential, so the settle error carries a prefix of it and
/// no more, as `cleared_line` in `grid_probe.rs` does for a recovered row. The
/// mark's own prefix is taken to the same eight characters although the settling
/// user is not outside input -- it is the caller's own principal -- because every
/// other id in the line is a prefix, and a line whose shape depends on the
/// arguments its caller passed is not the shape `probe.presence-call-log`
/// records.
fn call_identities(fields: &FieldMap, settling: Option<&str>) -> String {
    let mut text = String::new();
    for (key, name) in PRESENCE_IDENTITIES {
        if let Some(value) = call_field(fields, key) {
            text.push_str(&format!(
                " {name}={}",
                value.chars().take(8).collect::<String>()
            ));
        }
    }
    if let Some(settling) = settling.filter(|settling| identities_hold(fields, settling)) {
        text.push_str(&format!(
            " settling={}",
            settling.chars().take(8).collect::<String>()
        ));
    }
    text
}

/// Whether any of [`PRESENCE_IDENTITIES`]' fields holds `value` at any of its
/// positions, and not only the first (Q974).
///
/// [`call_field`] takes the first element of a list, which is right for the
/// `user=` the line prints and wrong for the question this asks. A batch
/// `uuids[]=A&uuids[]=B` asks about both users and prints A alone, so a read of
/// the settling user beside another and a read of that other beside the settling
/// user print the same `user=` prefix whichever position each is in.
///
/// The walk is bounded by the parse that produced the map and not by the
/// capture: `parse_query` holds at most `MAX_FIELDS` (4096) fields and
/// `http.list-items` (4096) items in one list, over five fixed keys. The
/// comparison is case-insensitive because a GUID's text is -- the pin's own
/// `UUID.ToString()` and a viewer's are not the same case by rule, and a mark
/// lost to a case is the mark this exists to print. Scanning all five keys rather
/// than the two that name a user costs nothing, because the settling user's id
/// is a user id and not a session id or a region id; it also means a `logout`
/// whose session belongs to the settling user carries no mark, a session id not
/// being a user id and the ledger that knows which session is whose not being
/// here.
fn identities_hold(fields: &FieldMap, value: &str) -> bool {
    PRESENCE_IDENTITIES
        .iter()
        .any(|&(key, _)| match fields.get(key) {
            Some(Field::Str(text)) => text.eq_ignore_ascii_case(value),
            Some(Field::List(items)) => items.iter().any(|item| item.eq_ignore_ascii_case(value)),
            _ => false,
        })
}

fn service_exchanges_selected(directory: &Path, root_arrival: bool) -> Result<Value, String> {
    let output = service_exchanges_in(
        &directory.join("proxy-robust-private.cap"),
        directory,
        root_arrival,
    )?;
    let required: &[&str] = if root_arrival {
        &["presence-report", "griduser-setposition"]
    } else {
        &[
            "presence-get",
            "presence-missing",
            "presence-logout",
            "griduser-loggedout",
        ]
    };
    for name in required {
        if !output.contains_key(*name) {
            return Err(format!("C# capture has no unambiguous {name} exchange"));
        }
    }
    Ok(Value::Object(output))
}

/// The named exchanges one capture holds, normalised the way this run's own
/// rewrites say.
///
/// `capture` is the file the records are read from and `directory` the run's,
/// which carries the port rewrites and, for the four names, the isolated
/// missing-session probe's capture. Since Q36g2 the two are not always the
/// same file: a `--region ferroan --rust login` run's home region posts its
/// Presence `report` to the Rust presence listener behind a capturing proxy,
/// so that exchange is in `proxy-presence.cap` and not in the private one.
/// The required-names check lives in the caller, because which names a run's
/// captures hold is the caller's question and not this function's.
fn service_exchanges_in(
    capture: &Path,
    directory: &Path,
    root_arrival: bool,
) -> Result<Map<String, Value>, String> {
    let records = records(capture)?;
    let normalizer = Normalizer {
        home_port: String::new(),
        item_ids: BTreeMap::new(),
        rewrites: crate::ports::load_rewrites(directory)?,
    };
    let mut output = Map::new();
    for (index, record) in records.iter().enumerate() {
        if record.kind != Kind::HttpRequest {
            continue;
        }
        let request = Message::parse(&record.bytes)?;
        if request.probe || !matches!(request.path.as_str(), "/presence" | "/griduser") {
            continue;
        }
        let mut fields = parse_query_string(&request.text()?).map_err(|error| error.to_string())?;
        let method = text_field(&fields, "METHOD")?;
        if !matches!(
            method.as_str(),
            "getagent" | "logout" | "loggedout" | "report" | "setposition"
        ) {
            continue;
        }
        // Never infer pairing through concurrent requests. Later unambiguous
        // exchanges may provide the same case; all four cases are required.
        let Ok(reply) = paired(&records, index) else {
            continue;
        };
        let response = reply.text()?;
        let decoded =
            ferroan_http::parse_xml_response(&response).map_err(|error| error.to_string())?;
        let name = match (
            request.path.as_str(),
            method.as_str(),
            decoded.get("result"),
        ) {
            ("/presence", "getagent", Some(Field::Map(info))) if matches!(info.get("UserID"), Some(Field::Str(user)) if user == crate::live::ESTATE_OWNER) => {
                "presence-get"
            }
            ("/presence", "getagent", Some(Field::Str(value))) if value == "null" => {
                "presence-missing"
            }
            ("/presence", "logout", _) => "presence-logout",
            ("/griduser", "loggedout", _)
                if text_field(&fields, "UserID")? == crate::live::ESTATE_OWNER =>
            {
                "griduser-loggedout"
            }
            ("/presence", "report", _)
                if text_field(&fields, "RegionID")? == crate::live::REGION_UUID =>
            {
                "presence-report"
            }
            ("/griduser", "setposition", _)
                if text_field(&fields, "UserID")? == crate::live::ESTATE_OWNER
                    && text_field(&fields, "RegionID")? == crate::live::REGION_UUID =>
            {
                "griduser-setposition"
            }
            _ => continue,
        };
        if root_arrival != matches!(name, "presence-report" | "griduser-setposition") {
            continue;
        }
        if output.contains_key(name) {
            continue;
        }
        for (key, field) in &mut fields {
            let Field::Str(value) = field else {
                return Err("service capture has a non-string field".into());
            };
            *value = if key == "SessionID" {
                non_nil_uuid(value, SESSION)?
            } else {
                normalizer.text(value)
            };
        }
        let mut captured = exchange(
            &request,
            &reply,
            Value::String(build_query_string(&fields).map_err(|error| error.to_string())?),
            Value::String(normalizer.text(&response)),
            &normalizer,
        );
        if root_arrival {
            captured["record_index"] = json!(index);
        }
        output.insert(name.into(), captured);
    }
    if !root_arrival && directory.join("proxy-presence-missing.cap").exists() {
        let isolated = self::records(&directory.join("proxy-presence-missing.cap"))?;
        if isolated.len() != 2 || isolated[0].kind != Kind::HttpRequest {
            return Err("isolated Presence capture must contain exactly one exchange".into());
        }
        let request = Message::parse(&isolated[0].bytes)?;
        let reply = paired(&isolated, 0)?;
        let fields = parse_query_string(&request.text()?).map_err(|error| error.to_string())?;
        let response = reply.text()?;
        let decoded =
            ferroan_http::parse_xml_response(&response).map_err(|error| error.to_string())?;
        if request.method != "POST"
            || request.path != "/presence"
            || text_field(&fields, "METHOD")? != "getagent"
            || text_field(&fields, "SessionID")? != SESSION
            || !matches!(decoded.get("result"), Some(Field::Str(value)) if value == "null")
        {
            return Err("isolated capture is not the missing test-session Presence query".into());
        }
        let mut captured = exchange(
            &request,
            &reply,
            json!(build_query_string(&fields).map_err(|error| error.to_string())?),
            json!(normalizer.text(&response)),
            &normalizer,
        );
        captured["capture_source"] = json!(
            "Explicit missing-session query through an isolated one-exchange proxy to the same live C# Robust backend; not inferred from overlapping CreateAgent inventory traffic."
        );
        output.insert("presence-missing".into(), captured);
    }
    Ok(output)
}

pub(super) fn bounded(path: &Path, limit: u64) -> Result<Vec<u8>, String> {
    let mut bytes = Vec::new();
    File::open(path)
        .and_then(|file| file.take(limit + 1).read_to_end(&mut bytes))
        .map_err(|error| format!("could not read {}: {error}", path.display()))?;
    if bytes.len() as u64 > limit {
        return Err(format!("{} exceeds its size limit", path.display()));
    }
    Ok(bytes)
}

pub(super) fn records(path: &Path) -> Result<Vec<Record>, String> {
    read_complete_prefix(&bounded(path, MAX_CAPTURE)?).map_err(|error| error.to_string())
}

/// One leg's GridUser observation, copied out of the live online file under a
/// name that says which leg it is (Q833).
///
/// A login run logs in twice and `root-arrival-online.json` holds only the last
/// leg to write it, so a leg whose observation is not copied out here is gone by
/// the end of the run and no record of it survives. Both arms copy both legs:
/// the C# arm through [`snapshot_first_login`], which cuts the private capture
/// as well, and the Ferroan arm directly, because a Ferroan run's proxy carries
/// no private capture of its own to cut. Without the Ferroan arm's copy there is
/// no capture anywhere that witnesses what its stand-in answered on the first
/// login, and the gate's held pair on that leg rests on a number no committed
/// file records.
pub(super) fn snapshot_online_leg(directory: &Path, leg: &str) -> Result<(), String> {
    let online = bounded(&directory.join("root-arrival-online.json"), MAX_BODY)?;
    let target = directory.join(format!("root-arrival-online-{leg}.json"));
    fs::write(&target, &online)
        .map_err(|error| format!("could not write {}: {error}", target.display()))?;
    Ok(())
}

/// The first login's GridUser observation. A later login appends another
/// `setposition` and rewrites the online file, so the position check and the
/// fixture generator both read this snapshot and not the live file.
pub(super) fn snapshot_first_login(directory: &Path) -> Result<(), String> {
    snapshot_online_leg(directory, "first")?;
    let capture = bounded(&directory.join("proxy-robust-private.cap"), MAX_CAPTURE)?;
    let end = super::avatars_capture::complete_end(&capture)?;
    fs::write(
        directory.join("proxy-robust-private-first.cap"),
        &capture[..end],
    )
    .map_err(|error| {
        format!(
            "could not write {}: {error}",
            directory.join("proxy-robust-private-first.cap").display()
        )
    })?;
    Ok(())
}

/// The second login's GridUser observation (Q833).
///
/// Only the online file is snapshotted. The private capture keeps appending,
/// so after the relog it holds both legs' `setposition` and
/// [`verify_login_set_position`] refuses that as ambiguous; the first leg's
/// snapshot beside it is what the form check reads. The second leg's arrival
/// is witnessed by the second `AgentMovementComplete` of the UDP capture,
/// which [`root_arrival_marker`] reads by index.
pub(super) fn snapshot_second_login(directory: &Path) -> Result<(), String> {
    snapshot_online_leg(directory, "second")
}

fn extract(
    directory: &Path,
    allow_neighbour_deregister: bool,
    circuit: Option<(u32, uuid::Uuid)>,
    region_exchange: bool,
) -> Result<Value, String> {
    let private = records(&directory.join("proxy-robust-private.cap"))?;
    let home = records(&directory.join("proxy-home.cap"))?;
    let mut output = Map::new();
    let mut mismatched_circuit = false;
    let mut normalizer = Normalizer {
        home_port: String::new(),
        item_ids: BTreeMap::new(),
        rewrites: crate::ports::load_rewrites(directory)?,
    };
    for (index, record) in private.iter().enumerate() {
        if record.kind != Kind::HttpRequest {
            continue;
        }
        let request = Message::parse(&record.bytes)?;
        if request.probe || request.path != "/grid" {
            continue;
        }
        let mut fields = parse_query_string(&request.text()?).map_err(|error| error.to_string())?;
        let method = text_field(&fields, "METHOD")?;
        if method != "register" && method != "deregister" {
            continue;
        }
        let id_key = if method == "register" {
            "uuid"
        } else {
            "REGIONID"
        };
        let region_id = text_field(&fields, id_key)?;
        if region_id != crate::live::REGION_UUID
            && !(allow_neighbour_deregister
                && method == "deregister"
                && region_id == super::NEIGHBOUR_UUID)
        {
            continue;
        }
        if output.contains_key(&method) {
            continue;
        }
        if method == "register" {
            normalizer.home_port = text_field(&fields, "serverHttpPort")?;
            for key in ["regionMapTexture", "parcelMapTexture"] {
                if text_field(&fields, key)? != uuid::Uuid::nil().to_string() {
                    return Err("login fixtures require [Map] GenerateMaptiles=false with a nil static map UUID".to_string());
                }
            }
        }
        let reply = match paired(&private, index) {
            Ok(reply) => reply,
            // Shutdown may overlap another HTTP request. A neighbouring test
            // region has the same deregister schema and only a different UUID;
            // select its unambiguous pair instead of guessing correlations.
            Err(_) if allow_neighbour_deregister && method == "deregister" => continue,
            Err(error) => return Err(error),
        };
        normalizer.form(&mut fields)?;
        output.insert(
            method,
            exchange(
                &request,
                &reply,
                Value::String(build_query_string(&fields).map_err(|error| error.to_string())?),
                Value::String(reply.text()?),
                &normalizer,
            ),
        );
    }
    // A `--rust grid` run's regions post their register and deregister forms
    // to the Rust service, so the private capture holds neither (Q29f); the
    // loop above simply finds nothing and the two requirements below drop
    // out. The bot-to-region exchanges carry on unchanged.
    if region_exchange && normalizer.home_port.is_empty() {
        return Err("capture has no home-region register exchange".to_string());
    }
    for (index, record) in home.iter().enumerate() {
        if record.kind != Kind::HttpRequest {
            continue;
        }
        let request = Message::parse(&record.bytes)?;
        if request.probe {
            continue;
        }
        let name = match request.method.as_str() {
            "QUERYACCESS" if request.path.starts_with("/agent/") => "query-access",
            "POST" if request.path.starts_with("/agent/") => "create-agent",
            _ => continue,
        };
        if output.contains_key(name) {
            continue;
        }
        let reply = paired(&home, index)?;
        let mut body: Value = serde_json::from_str(&request.text()?)
            .map_err(|error| format!("invalid {name} JSON: {error}"))?;
        let mut response: Value = serde_json::from_str(&reply.text()?)
            .map_err(|error| format!("invalid {name} response JSON: {error}"))?;
        validate_json(name, &body, &response)?;
        if name == "create-agent"
            && let Some((code, session)) = circuit
        {
            let wire = crate::caps_fixtures::json_circuit(body.get("circuit_code"))?;
            let wire_session = body.get("session_id").and_then(Value::as_str).unwrap_or("");
            if wire != code || wire_session != session.to_string() {
                mismatched_circuit = true;
                continue;
            }
        }
        normalizer.json(&mut body, "")?;
        normalizer.json(&mut response, "")?;
        output.insert(
            name.to_string(),
            exchange(&request, &reply, body, response, &normalizer),
        );
    }
    if circuit.is_some() && mismatched_circuit && !output.contains_key("create-agent") {
        return Err("create-agent does not match the C# login circuit".to_string());
    }
    let required: &[&str] = if region_exchange {
        &["register", "deregister", "query-access", "create-agent"]
    } else {
        &["query-access", "create-agent"]
    };
    for name in required.iter().copied() {
        if !output.contains_key(name) {
            return Err(format!("capture has no {name} exchange"));
        }
    }
    Ok(Value::Object(output))
}

fn validate_json(name: &str, body: &Value, response: &Value) -> Result<(), String> {
    let required = if name == "query-access" {
        &[
            "viaTeleport",
            "position",
            "my_version",
            "context",
            "features",
        ][..]
    } else {
        &[
            "agent_id",
            "caps_path",
            "circuit_code",
            "session_id",
            "secure_session_id",
            "packed_appearance",
            "destination_uuid",
        ][..]
    };
    if !body.is_object() || required.iter().any(|key| body.get(*key).is_none()) {
        return Err(format!(
            "captured {name} is missing required request fields"
        ));
    }
    if response.get("success") != Some(&Value::Bool(true)) || !response["reason"].is_string() {
        return Err(format!("captured {name} is not a successful response"));
    }
    Ok(())
}

pub(super) fn paired(records: &[Record], index: usize) -> Result<Message, String> {
    let mut outstanding = 0usize;
    for record in &records[..index] {
        match record.kind {
            Kind::HttpRequest => outstanding += 1,
            Kind::HttpResponse => {
                outstanding = outstanding
                    .checked_sub(1)
                    .ok_or("HTTP response has no preceding request")?
            }
            _ => {}
        }
    }
    if outstanding != 0 {
        return Err(
            "selected control-plane request overlaps another request; recapture an isolated login"
                .to_string(),
        );
    }
    let response = records
        .get(index + 1)
        .filter(|record| record.kind == Kind::HttpResponse)
        .ok_or("selected control-plane request has no unambiguous adjacent response")?;
    Message::parse(&response.bytes)
}

pub(super) struct Message {
    pub(super) method: String,
    pub(super) path: String,
    pub(super) status: Option<u16>,
    content_type: String,
    encoding: String,
    x_encoding: String,
    probe: bool,
    body: Vec<u8>,
}

impl Message {
    pub(super) fn parse(bytes: &[u8]) -> Result<Self, String> {
        let split = bytes
            .windows(4)
            .position(|part| part == b"\r\n\r\n")
            .ok_or("HTTP capture has no header terminator")?;
        let header =
            std::str::from_utf8(&bytes[..split]).map_err(|_| "HTTP header is not UTF-8")?;
        let mut lines = header.lines();
        let start: Vec<_> = lines
            .next()
            .ok_or("HTTP capture has no start line")?
            .split_whitespace()
            .collect();
        if start.len() < 3 {
            return Err("HTTP start line is incomplete".to_string());
        }
        let response = start[0].starts_with("HTTP/");
        let mut message = Self {
            method: if response {
                String::new()
            } else {
                start[0].to_string()
            },
            path: if response {
                String::new()
            } else {
                start[1].to_string()
            },
            status: if response {
                Some(start[1].parse().map_err(|_| "HTTP status is invalid")?)
            } else {
                None
            },
            content_type: String::new(),
            encoding: String::new(),
            x_encoding: String::new(),
            probe: false,
            body: bytes[split + 4..].to_vec(),
        };
        for line in lines {
            if let Some((key, value)) = line.split_once(':') {
                if key.eq_ignore_ascii_case("content-type") {
                    message.content_type = value.trim().to_ascii_lowercase();
                }
                if key.eq_ignore_ascii_case("content-encoding") {
                    message.encoding = value.trim().to_ascii_lowercase();
                }
                if key.eq_ignore_ascii_case("x-content-encoding") {
                    message.x_encoding = value.trim().to_ascii_lowercase();
                }
                if key.eq_ignore_ascii_case("x-ferroan-probe") && !value.trim().is_empty() {
                    message.probe = true;
                }
            }
        }
        Ok(message)
    }

    /// The body as captured, before any content encoding is undone.
    pub(super) fn body(&self) -> &[u8] {
        &self.body
    }

    /// The `Content-Type` header, lower case, or empty.
    pub(super) fn content_type(&self) -> &str {
        &self.content_type
    }

    pub(super) fn text(&self) -> Result<String, String> {
        if self.body.len() as u64 > MAX_BODY {
            return Err("encoded control-plane body exceeds size limit".to_string());
        }
        let bytes = if self.encoding == "gzip"
            || self.x_encoding == "gzip"
            || self.content_type == "application/x-gzip"
        {
            let mut out = Vec::new();
            flate2::read::GzDecoder::new(self.body.as_slice())
                .take(MAX_BODY + 1)
                .read_to_end(&mut out)
                .map_err(|_| "captured gzip body is invalid")?;
            out
        } else if self.encoding.is_empty() && self.x_encoding.is_empty() {
            self.body.clone()
        } else {
            return Err("unsupported captured content encoding".to_string());
        };
        if bytes.len() as u64 > MAX_BODY {
            return Err("decoded control-plane body exceeds size limit".to_string());
        }
        String::from_utf8(bytes).map_err(|_| "control-plane body is not UTF-8".to_string())
    }
}

fn exchange(
    request: &Message,
    reply: &Message,
    body: Value,
    response: Value,
    normalizer: &Normalizer,
) -> Value {
    json!({
        "method": request.method, "path": normalizer.text(&request.path),
        "request_content_type": request.content_type, "request_content_encoding": request.encoding,
        "request_x_content_encoding": request.x_encoding,
        "request": body, "status": reply.status, "response_content_type": reply.content_type,
        "response_content_encoding": reply.encoding,
        "response_x_content_encoding": reply.x_encoding,
        "response": response,
    })
}

fn text_field(fields: &FieldMap, key: &str) -> Result<String, String> {
    match fields.get(key) {
        Some(Field::Str(value)) => Ok(value.clone()),
        _ => Err(format!("captured form has no string {key}")),
    }
}

struct Normalizer {
    home_port: String,
    item_ids: BTreeMap<String, String>,
    rewrites: Vec<(String, String)>,
}

impl Normalizer {
    fn form(&self, fields: &mut FieldMap) -> Result<(), String> {
        for (key, value) in fields {
            let Field::Str(text) = value else {
                return Err("grid form contains a non-string value".to_string());
            };
            *text = match key.as_str() {
                "uuid" | "REGIONID" => REGION.to_string(),
                "owner_uuid" if text == crate::live::ESTATE_OWNER => AGENT.to_string(),
                "regionSecret" => non_nil_uuid(text, SECRET)?,
                "regionName" if text == super::HOME_NAME => "Fixture Region".to_string(),
                "serverHttpPort" | "serverPort" => self.canonical_port(text),
                _ => self.text(text),
            };
        }
        Ok(())
    }

    fn canonical_port(&self, text: &str) -> String {
        if let Some((_, canonical)) = self.rewrites.iter().find(|(actual, _)| actual == text) {
            return canonical.clone();
        }
        if !self.home_port.is_empty() && text == self.home_port {
            return "9000".to_string();
        }
        self.text(text)
    }

    fn port_pairs(&self) -> Vec<(String, String)> {
        let mut pairs = self.rewrites.clone();
        if !self.home_port.is_empty() {
            pairs.push((self.home_port.clone(), "9000".to_string()));
        }
        pairs
    }

    fn text(&self, text: &str) -> String {
        let out = text
            .replace(crate::live::ESTATE_OWNER, AGENT)
            .replace(crate::live::REGION_UUID, REGION)
            .replace("127.0.0.1", "192.0.2.1")
            .replace("127.0.0.2", "192.0.2.2")
            .replace("127.0.0.4", "192.0.2.4");
        crate::ports::rewrite_ports(&out, &self.port_pairs())
    }

    fn json(&mut self, value: &mut Value, key: &str) -> Result<(), String> {
        match value {
            Value::Object(map) => {
                for (key, value) in map {
                    self.json(value, key)?;
                }
            }
            Value::Array(values) => {
                for value in values {
                    self.json(value, key)?;
                }
            }
            Value::String(text) => {
                *text = match key {
                    "session_id" => non_nil_uuid(text, SESSION)?,
                    "secure_session_id" => non_nil_uuid(text, SECURE_SESSION)?,
                    "caps_path" => non_nil_uuid(text, CAPS)?,
                    "item" => {
                        non_nil_uuid(text, text)?;
                        let next =
                            format!("00000000-0000-4000-8000-{:012x}", 16 + self.item_ids.len());
                        self.item_ids.entry(text.clone()).or_insert(next).clone()
                    }
                    "circuit_code" => {
                        text.parse::<u32>()
                            .map_err(|_| "circuit_code is not a u32")?;
                        "1".to_string()
                    }
                    "first_name" | "firstname" if text == "Test" => "Fixture".to_string(),
                    "last_name" | "lastname" if text == "User" => "Resident".to_string(),
                    "destination_name" if text == super::HOME_NAME => "Fixture Region".to_string(),
                    _ => self.text(text),
                };
            }
            _ => {}
        }
        Ok(())
    }
}

fn non_nil_uuid(text: &str, placeholder: &str) -> Result<String, String> {
    let id = uuid::Uuid::parse_str(text).map_err(|_| "captured identity is not a UUID")?;
    if id.is_nil() {
        return Err("captured generated identity is nil".to_string());
    }
    Ok(placeholder.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;
    use ferroan_capture::write_capture;
    use std::io::Write;

    fn normalizer() -> Normalizer {
        Normalizer {
            home_port: "12345".to_string(),
            item_ids: BTreeMap::new(),
            rewrites: Vec::new(),
        }
    }

    #[test]
    fn griduser_must_store_the_exact_csharp_login_report() {
        let fixture: Value =
            serde_json::from_slice(include_bytes!("../../fixtures/root-arrival/exchanges.json"))
                .unwrap();
        let form = fixture["services"]["griduser-setposition"]["request"]
            .as_str()
            .unwrap()
            .replace(AGENT, crate::live::ESTATE_OWNER)
            .replace(REGION, crate::live::REGION_UUID);
        let request = |form: &str| Record {
            kind: Kind::HttpRequest,
            time_ms: 0,
            bytes: format!(
                "POST /griduser HTTP/1.1\r\nContent-Length: {}\r\n\r\n{form}",
                form.len()
            )
            .into_bytes(),
        };
        // The fixture's own `Position`, the Pin10 Jolt capture's `26.06`. The
        // refused value is a centimetre below it, inside the vertical step the
        // C# arm allows and far outside what an exact read of the form gives.
        let sent = [128.0, 128.0, 26.06];
        let report = request(&form);
        assert!(verify_login_set_position(std::slice::from_ref(&report), sent).is_ok());
        assert!(
            verify_login_set_position(std::slice::from_ref(&report), [128.0, 128.0, 26.05])
                .is_err()
        );
        assert!(
            verify_login_set_position(
                &[request(&form.replace(crate::live::ESTATE_OWNER, "other"))],
                sent
            )
            .is_err()
        );
        assert!(verify_login_set_position(&[report.clone(), report], sent).is_err());
    }

    #[test]
    fn generated_ids_normalize_without_hiding_semantic_fields() {
        let mut input = json!({
            "session_id": "11223344-5566-7788-99aa-bbccddeeff00",
            "item": "11223344-5566-7788-99aa-bbccddeeff01",
            "asset": "11223344-5566-7788-99aa-bbccddeeff02",
            "destination_x": "256256", "your_ip": "127.0.0.2",
            "teleport_flags": "4224", "reason": "different reason"
        });
        normalizer().json(&mut input, "").unwrap();
        assert_eq!(input["session_id"], SESSION);
        assert_eq!(input["item"], "00000000-0000-4000-8000-000000000010");
        assert_eq!(input["asset"], "11223344-5566-7788-99aa-bbccddeeff02");
        assert_eq!(input["destination_x"], "256256");
        assert_eq!(input["your_ip"], "192.0.2.2");
        assert_eq!(input["reason"], "different reason");
        let mut recorded = normalizer();
        recorded.rewrites = vec![("25004".to_string(), "9000".to_string())];
        recorded.home_port.clear();
        let moved = recorded.text("http://127.0.0.1:25004/CAPS http://127.0.0.1:12345/stay");
        assert_eq!(
            moved,
            "http://192.0.2.1:9000/CAPS http://192.0.2.1:12345/stay"
        );
        assert!(moved.contains(":12345"));
        let mut invalid = json!({"session_id": uuid::Uuid::nil().to_string()});
        assert!(normalizer().json(&mut invalid, "").is_err());
        let mut invalid = json!({"caps_path": "not-a-uuid"});
        assert!(normalizer().json(&mut invalid, "").is_err());
    }

    #[test]
    fn the_committed_session_say_matches_channel_zero_chat() {
        let records = records(&crate::repo_root().join("fixtures/captures/session.cap")).unwrap();
        let says = harness_says(&records, HARNESS_CHAT).unwrap();
        assert!(says.len() >= 2);
        let owner = uuid::Uuid::parse_str(crate::live::ESTATE_OWNER).unwrap();
        for say in &says {
            assert!(say.reliable);
            assert!(!say.zerocoded);
            assert_eq!(say.source_type, 1);
            assert_eq!(say.chat_type, 1);
            assert_eq!(say.audible, 1);
            assert_eq!(say.message, b"ferroan harness chat\0");
            assert_eq!(say.source_id, owner);
        }
    }

    #[test]
    fn the_pin8_debug_capture_contains_both_redacted_type_six_deliveries() {
        let records =
            records(&crate::repo_root().join("fixtures/captures/chat-debug.cap")).unwrap();
        let says = harness_says(&records, HARNESS_DEBUG).unwrap();
        assert_eq!(records.len(), 2);
        assert_eq!(says.len(), 2);
        let speaker = uuid::Uuid::parse_str(crate::live::ESTATE_OWNER).unwrap();
        for say in says {
            assert!(say.reliable);
            assert!(!say.zerocoded);
            assert_eq!((say.source_type, say.chat_type, say.audible), (1, 6, 1));
            assert_eq!(say.message, b"ferroan harness debug\0");
            assert_eq!(say.source_id, speaker);
            assert_eq!(say.owner_id, uuid::Uuid::from_u128(1));
            assert_eq!(say.name, "Redacted");
        }
    }

    /// [`position_before`] reads an arrival at its own index and not after it,
    /// and it will not answer for an agent the run never placed.
    #[test]
    fn the_chat_position_is_read_at_the_packet_and_not_at_the_start() {
        let speaker = uuid::Uuid::from_u128(7);
        let other = uuid::Uuid::from_u128(8);
        let arrivals = vec![
            Arrival {
                at: 2,
                agent: other,
                position: [128.0, 128.0, 25.96],
            },
            Arrival {
                at: 5,
                agent: speaker,
                position: [128.0, 128.0, 27.96],
            },
            Arrival {
                at: 9,
                agent: speaker,
                position: [129.3, 128.0, 28.1],
            },
        ];
        assert_eq!(
            position_before(&arrivals, other, 100),
            Some([128.0, 128.0, 25.96])
        );
        assert_eq!(position_before(&arrivals, speaker, 4), None);
        assert_eq!(
            position_before(&arrivals, speaker, 5),
            Some([128.0, 128.0, 27.96])
        );
        assert_eq!(
            position_before(&arrivals, speaker, 8),
            Some([128.0, 128.0, 27.96])
        );
        assert_eq!(
            position_before(&arrivals, speaker, 9),
            Some([129.3, 128.0, 28.1])
        );
        assert_eq!(
            position_before(&arrivals, uuid::Uuid::from_u128(9), 9),
            None
        );
        // A say at an index no arrival reached reads nothing rather than the
        // capture's first one.
        assert_eq!(position_before(&[], speaker, 0), None);
    }

    /// [`judge_chat_position`] admits the measured creep and refuses a position
    /// outside [`SETTLE_BOUND`] on each of the three components in turn.
    ///
    /// The admitting case is the measurement and not a round number: 0.022 m on
    /// Z is what the kept run `26400-3212363` crept between its speaker's
    /// arrival at (128.0, 128.0, 28.167736) and its `ferroan harness chat`
    /// packet, which also carried 127.99999 on X and Y — 7.6 micrometres, the
    /// rounding of that literal against 128.0 and not a creep. The refusing
    /// case is 0.06 m on one axis at a time, outside the bound, and each axis
    /// alone refuses on its own name, so a comparator that read one component,
    /// that summed the three, or that had no bound at all would not pass this:
    /// with no bound the 0.06 m cases are admitted and `expect_err` panics.
    #[test]
    fn the_chat_position_is_judged_within_the_settle_bound_on_each_axis() {
        let arrived = [128.0, 128.0, 28.167736];
        let measured = [127.99999, 127.99999, arrived[2] + 0.022];
        judge_chat_position("chat bytes", measured, arrived)
            .expect("the measured 22 mm on Z is inside the bound");
        for (axis, position) in [
            ("X", [arrived[0] + 0.06, arrived[1], arrived[2]]),
            ("Y", [arrived[0], arrived[1] + 0.06, arrived[2]]),
            ("Z", [arrived[0], arrived[1], arrived[2] + 0.06]),
        ] {
            let error = judge_chat_position("chat bytes", position, arrived)
                .expect_err("0.06 m on one axis is outside the bound");
            assert!(
                error.contains(&format!("{axis} differs by")),
                "the refusal names the axis that broke it: {error}"
            );
        }
    }

    /// Q924: the committed C# chat carries the position its speaker had at the
    /// packet, which is the fourth arrival in the file and not the first three.
    ///
    /// This is the witness that [`position_before`] reads the latest arrival and
    /// not the first. `fixtures/captures/session.cap` was recorded on C# with the
    /// speaker walking between its arrivals, so the two readings disagree and the
    /// packet settles which one the pin means. A rule that compares against the
    /// capture's first arrival, or against any agent's, refuses this capture.
    #[test]
    fn the_csharp_chat_carries_the_position_its_speaker_had() {
        let records = records(&crate::repo_root().join("fixtures/captures/session.cap")).unwrap();
        let says = harness_says(&records, HARNESS_CHAT).unwrap();
        let found = arrivals(&records).unwrap();
        assert!(!says.is_empty(), "the fixture holds a harness chat");
        // The fixture redacts the arrival's agent id and holds one agent's
        // arrivals, so the selection here is by index alone.
        let agent = found.first().unwrap().agent;
        assert!(found.iter().all(|arrival| arrival.agent == agent));
        let first = found.first().unwrap().position;
        for say in &says {
            let arrived = position_before(&found, agent, say.at).expect("an arrival before it");
            assert_eq!(
                arrived, say.position,
                "the chat position is the speaker's own"
            );
            assert_ne!(first, say.position, "and not the capture's first arrival");
        }
    }

    #[test]
    fn the_committed_session_has_the_local_teleport() {
        let records = records(&crate::repo_root().join("fixtures/captures/session.cap")).unwrap();
        let pair = teleport_pair(&records).unwrap();
        expect_teleport_pair("C# session capture", &pair).unwrap();
        // The capture redacts the agent to the protocol placeholder, not the harness owner.
        assert_eq!(pair.1.agent_id, uuid::Uuid::from_u128(1));
    }

    #[test]
    fn overlapping_http_pairs_are_rejected() {
        let record = |kind, bytes: &[u8]| Record {
            kind,
            time_ms: 0,
            bytes: bytes.to_vec(),
        };
        let request = record(Kind::HttpRequest, b"POST /grid HTTP/1.1\r\n\r\n");
        let response = record(Kind::HttpResponse, b"HTTP/1.1 200 OK\r\n\r\n");
        let records = [request.clone(), request, response.clone(), response];
        assert!(paired(&records, 0).is_err());
        assert!(paired(&records, 1).is_err());
        assert!(paired(&records[1..3], 0).is_ok());
    }

    #[test]
    fn the_settle_error_names_the_presence_calls_in_the_order_they_arrived() {
        // Q974: the leftover row is an order, so the readout has to carry the
        // times. A report at +0 and a logout at +412 is the order the pinned
        // service clears; the same two the other way round, or a read landing
        // across the logout, is what leaves the row.
        let session = crate::live::CHAT_USER;
        let region = crate::live::REGION_UUID;
        let dir = ferroan_testkit::TempDir::new("presence-call-log");
        std::fs::write(
            dir.path().join("proxy-robust-private.cap"),
            write_capture(&[
                presence_request(
                    1_000,
                    &format!("METHOD=report&SessionID={session}&RegionID={region}"),
                ),
                presence_request(1_412, &format!("METHOD=logout&SessionID={session}")),
                presence_request(1_500, &format!("METHOD=getagents&uuids[]={session}")),
                presence_request(1_600, &format!("METHOD=getagents&uuids={session}")),
                Record {
                    kind: Kind::HttpRequest,
                    time_ms: 1_700,
                    bytes: b"POST /griduser HTTP/1.1\r\n\r\nMETHOD=getgriduserinfo".to_vec(),
                },
                Record {
                    kind: Kind::UdpIn,
                    time_ms: 1_800,
                    bytes: vec![0; 8],
                },
            ])
            .unwrap(),
        )
        .unwrap();
        let readout = presence_call_readout(dir.path(), None);
        assert!(
            readout.contains(
                "presence calls the proxy saw in proxy-robust-private.cap, in the order they arrived: 2 of 4 changed state"
            ),
            "{readout}"
        );
        assert!(readout.contains("+0ms report"), "{readout}");
        assert!(
            readout.contains(&format!("+412ms logout session={}", &session[..8])),
            "{readout}"
        );
        // The reads are in the same list, with the time each arrived: a read
        // writes both caches at Pin10, so which side of the logout it landed on
        // is half of the order that leaves the row, and a count cannot say.
        assert!(
            readout.contains(&format!("+500ms getagents user={}", &session[..8])),
            "{readout}"
        );
        assert!(
            readout.contains(&format!("+600ms getagents user={}", &session[..8])),
            "{readout}"
        );
        // `uuids[]=` and `uuids=` print the same identities and are two
        // different requests, so they are two entries and not one run.
        assert_eq!(readout.matches("getagents").count(), 2, "{readout}");
        // The times are relative to the first call the capture holds, so the
        // line does not carry a wall-clock instant nobody can compare.
        assert!(!readout.contains("1000"), "{readout}");
        // A session id is a credential: the line carries a prefix of it and
        // never the whole id, on every field that names one.
        assert!(!readout.contains(session), "{readout}");
        assert!(!readout.contains(region), "{readout}");
        assert!(
            readout.contains(&format!("region={}", &region[..8])),
            "{readout}"
        );
    }

    #[test]
    fn the_presence_capture_of_a_rust_login_run_is_the_one_read() {
        // Q36g2: under `--rust login` the region posts to the listener behind
        // `proxy-presence.cap` and the settle probes read the listener itself,
        // so the private capture holds neither and would say the run made no
        // presence call.
        let session = crate::live::CHAT_USER;
        let dir = ferroan_testkit::TempDir::new("presence-capture-choice");
        std::fs::write(
            dir.path().join("proxy-robust-private.cap"),
            write_capture(&[presence_request(0, "METHOD=getagents&uuids[]=x")]).unwrap(),
        )
        .unwrap();
        std::fs::write(
            dir.path().join("proxy-presence.cap"),
            write_capture(&[
                presence_request(0, "METHOD=getagents&uuids[]=x"),
                presence_request(7, &format!("METHOD=logout&SessionID={session}")),
            ])
            .unwrap(),
        )
        .unwrap();
        let readout = presence_call_readout(dir.path(), None);
        assert!(readout.contains("in proxy-presence.cap"), "{readout}");
        assert!(readout.contains("1 of 2 changed state"), "{readout}");
        assert!(readout.contains("+7ms logout"), "{readout}");
        // The read is listed beside the write it landed next to, which is the
        // whole point of listing reads: a `getagents` seven milliseconds before
        // a logout and one seven after are two different orders.
        assert!(readout.contains("+0ms getagents user=x"), "{readout}");
    }

    #[test]
    fn a_run_with_no_presence_capture_says_nothing() {
        let dir = ferroan_testkit::TempDir::new("presence-capture-absent");
        assert_eq!(presence_call_readout(dir.path(), None), "");
    }

    #[test]
    fn a_presence_call_too_large_to_parse_is_counted_and_not_called_quiet() {
        // `parse_query_string` refuses a form past `ferroan_http::MAX_FIELDS`,
        // and this readout's "holds no presence call" has to mean exactly that.
        // A capture holding presence calls too large to parse would otherwise
        // report a run that made none, which is the one thing it must never say
        // about a capture that holds some: a leftover row is precisely the case
        // where the calls that matter are the ones nobody has explained yet.
        let dir = ferroan_testkit::TempDir::new("presence-call-unparsable");
        let mut form = String::from("METHOD=logout&SessionID=00000000");
        // Distinct keys: `parse_query` ignores a repeated key when it counts, so
        // one term repeated would parse and this would test nothing.
        for index in 0..ferroan_http::MAX_FIELDS {
            form.push_str(&format!("&p{index}="));
        }
        std::fs::write(
            dir.path().join("proxy-robust-private.cap"),
            write_capture(&[presence_request(0, &form)]).unwrap(),
        )
        .unwrap();
        let readout = presence_call_readout(dir.path(), None);
        assert!(readout.contains("no readable presence call"), "{readout}");
        assert!(readout.contains("1 could not be parsed"), "{readout}");
    }

    #[test]
    fn a_call_past_the_field_bound_is_counted_beside_a_write_that_parses() {
        // The same call as the test above, posted beside a readable write rather
        // than alone, and the reason the two are different tests is that alone it
        // leaves `total` at zero: the readout then takes the other branch, whose
        // sentence also names the unparseable call. The clause a *populated*
        // readout ends on -- the one that says a call went unexplained beside the
        // calls it does list -- was reached by no test. A capture holding a logout
        // and a form past `MAX_FIELDS` has to say both halves: the logout is
        // listed and is the whole of what changed state, and one call is named
        // beside it rather than instead of it.
        let dir = ferroan_testkit::TempDir::new("presence-call-unparsable-beside");
        let session = "00000000-1111-4222-8333-444455556666";
        let mut form = String::from("METHOD=logout&SessionID=00000000");
        // Distinct keys, for the reason the test above names: a repeated key is
        // not counted, so one term repeated would parse and this would test
        // nothing.
        for index in 0..ferroan_http::MAX_FIELDS {
            form.push_str(&format!("&p{index}="));
        }
        std::fs::write(
            dir.path().join("proxy-robust-private.cap"),
            write_capture(&[
                presence_request(0, &format!("METHOD=logout&SessionID={session}")),
                presence_request(31, &form),
            ])
            .unwrap(),
        )
        .unwrap();
        let readout = presence_call_readout(dir.path(), None);
        // The whole line and not a fragment of it, because the two halves this is
        // about are a position as much as a phrase: the write comes first, the
        // count above it is the readable calls alone, and the clause is the last
        // thing on the line however many calls came before it.
        assert_eq!(
            readout,
            "presence calls the proxy saw in proxy-robust-private.cap, in the order they \
             arrived: 1 of 1 changed state — +0ms logout session=00000000; 1 could not \
             be parsed",
            "the write is listed and the call past the field bound is counted beside it"
        );
    }

    #[test]
    fn the_presence_call_log_is_bounded_by_count_and_by_width() {
        // `probe.presence-call-log`: the listed entries are a count, and every
        // id in the line is an 8-character prefix, so the longest line this can
        // produce is bounded whatever the capture holds. Every form here is
        // distinct, so no two consecutive calls collapse into one run and the
        // bound is the only thing that keeps the line short.
        let dir = ferroan_testkit::TempDir::new("presence-call-log-bound");
        let id = |index: u64| format!("{index:08x}-0000-4000-8000-000000000000");
        let mut records: Vec<Record> = Vec::new();
        for index in 0..40u64 {
            records.push(presence_request(
                index * 2,
                &format!("METHOD=logout&SessionID={}", id(index)),
            ));
            records.push(presence_request(
                index * 2 + 1,
                &format!("METHOD=getagents&uuids[]={}", id(index)),
            ));
        }
        std::fs::write(
            dir.path().join("proxy-robust-private.cap"),
            write_capture(&records).unwrap(),
        )
        .unwrap();
        let readout = presence_call_readout(dir.path(), None);
        assert!(readout.contains("40 of 80 changed state"), "{readout}");
        assert!(readout.contains("48 more past the 32 listed"), "{readout}");
        for index in 0..40u64 {
            assert!(!readout.contains(&id(index)), "{readout}");
        }
        assert!(readout.len() < 16 * 1024, "{} bytes", readout.len());
    }

    #[test]
    fn the_method_of_a_call_is_printed_within_its_width() {
        // `METHOD` is the one part of an entry that is not an id, so the
        // 8-character prefixes do not bound it, and `parse_query_string` bounds
        // the whole form and its field count but not one field's value. A capture
        // holding a wide method would otherwise print that method into the settle
        // error thirty-two times over, and the line the limit row calls a fixed
        // shape would not be one. The twenty-four here is the width the row
        // records, written out rather than read from the constant so that changing
        // the constant fails this test and the row together.
        let dir = ferroan_testkit::TempDir::new("presence-call-method-width");
        let wide = "w".repeat(1024);
        let records = vec![
            presence_request(
                0,
                &format!("METHOD={wide}&SessionID=deadbeef-0000-4000-8000-000000000000"),
            ),
            presence_request(
                1,
                "METHOD=logoutregion&RegionID=cafe0000-0000-4000-8000-000000000000",
            ),
        ];
        std::fs::write(
            dir.path().join("proxy-robust-private.cap"),
            write_capture(&records).unwrap(),
        )
        .unwrap();
        let readout = presence_call_readout(dir.path(), None);
        assert!(
            readout.contains(&format!("{}…", "w".repeat(24))),
            "the wide method was not printed to the width and marked: {readout}"
        );
        assert!(
            !readout.contains(&"w".repeat(25)),
            "the wide method was printed whole: {readout}"
        );
        assert!(
            readout.contains("logoutregion region=cafe0000"),
            "a method inside the width was marked as truncated: {readout}"
        );
        assert!(readout.len() < 1024, "{} bytes", readout.len());
    }

    #[test]
    fn a_call_past_the_bound_never_extends_a_run_it_does_not_follow() {
        // Thirty-two distinct calls fill the bound, the thirty-third is dropped,
        // and the thirty-fourth posts the form the thirty-second did. It is not
        // consecutive with that run -- the thirty-third arrived between them and
        // was dropped -- so extending it would print a span and a count straddling
        // a call the line does not name, and the drop would be counted one short.
        let dir = ferroan_testkit::TempDir::new("presence-call-log-past-bound");
        let mut forms: Vec<String> = (0..32u64)
            .map(|index| {
                format!("METHOD=getagents&uuids[]={index:08x}-0000-4000-8000-000000000000")
            })
            .collect();
        forms.push("METHOD=logout&SessionID=deadbeef-0000-4000-8000-000000000000".to_string());
        forms.push(forms[31].clone());
        let records: Vec<Record> = forms
            .iter()
            .enumerate()
            .map(|(index, form)| presence_request(index as u64, form))
            .collect();
        std::fs::write(
            dir.path().join("proxy-robust-private.cap"),
            write_capture(&records).unwrap(),
        )
        .unwrap();
        let readout = presence_call_readout(dir.path(), None);
        assert!(readout.contains("1 of 34 changed state"), "{readout}");
        assert!(readout.contains("2 more past the 32 listed"), "{readout}");
        assert!(
            !readout.contains("×2"),
            "the run the thirty-fourth call posted was extended across the dropped \
             thirty-third: {readout}"
        );
    }

    #[test]
    fn a_run_of_identical_presence_calls_is_one_entry_with_its_span_and_count() {
        // The settle's own poll posts `getagents` every 100 milliseconds for the
        // whole window, and a read is listed beside a write now, so four hundred
        // of them are one entry carrying when they started, when they stopped and
        // how many there were. Listed one per entry the poll would push the
        // region's logout out of the bound, and the one call the order turns on
        // is the one the line would lose.
        let session = crate::live::CHAT_USER;
        let dir = ferroan_testkit::TempDir::new("presence-call-log-run");
        let mut records: Vec<Record> = (0..400u64)
            .map(|index| {
                presence_request(index * 100, &format!("METHOD=getagents&uuids[]={session}"))
            })
            .collect();
        records.push(presence_request(
            40_100,
            &format!("METHOD=logout&SessionID={session}"),
        ));
        std::fs::write(
            dir.path().join("proxy-robust-private.cap"),
            write_capture(&records).unwrap(),
        )
        .unwrap();
        let readout = presence_call_readout(dir.path(), None);
        assert!(
            readout.contains(&format!(
                "+0ms..+39900ms getagents user={} ×400",
                &session[..8]
            )),
            "{readout}"
        );
        assert!(
            readout.contains(&format!("+40100ms logout session={}", &session[..8])),
            "{readout}"
        );
        assert_eq!(readout.matches("getagents").count(), 1, "{readout}");
        assert!(readout.contains("1 of 401 changed state"), "{readout}");
        assert!(!readout.contains(session), "{readout}");
    }

    #[test]
    fn a_batch_that_holds_the_settling_user_is_marked_so_two_orders_are_not_one_line() {
        // Q974's second finding, which the review compared by hand on exactly
        // these two captures. A batch is not a shape this side invented: a
        // viewer's online-notification request hands every id it was given to
        // `GetAgents` (`PresenceModule.cs` 116, 124), the handler passes the
        // list on (`PresenceServerPostHandler.cs` 218-226) and the service
        // visits each id (`PresenceService.cs` 208), and
        // `fixtures/presence/service.json` records the form at Pin10
        // `7dbaf74dd6` -- step 23, "requested order and repeats", posts four
        // terms and the pin answers the ones it has a row for in the order they
        // were asked, while steps 6 and 7 are the same lookup spelled `uuids=`
        // and `uuids[]=` and answered `Failure` and `null`, which is the
        // spelling the list rule lives on (`ServerUtils.cs` 315-337 against
        // 342). Both reads here are two terms and the first term is the same in
        // each, and `call_field` prints the first element of the list: the two
        // orders printed one history between them, so the operator could not
        // tell which side of the logout read B -- which is the only thing this
        // line exists to say.
        let a = "aaaaaaaa-0000-4000-8000-000000000001";
        let b = "bbbbbbbb-0000-4000-8000-000000000002";
        let c = "cccccccc-0000-4000-8000-000000000003";
        // B's session, which is not B's user id, so the `logout` between the two
        // reads carries no mark and the two orders differ in their reads alone.
        let session_b = "dddddddd-0000-4000-8000-000000000004";
        let batch = |first: &str, second: &str| {
            format!("METHOD=getagents&uuids[]={first}&uuids[]={second}")
        };
        let first_dir = ferroan_testkit::TempDir::new("presence-batch-one");
        std::fs::write(
            first_dir.path().join("proxy-robust-private.cap"),
            write_capture(&[
                presence_request(0, &batch(a, b)),
                presence_request(10, &format!("METHOD=logout&SessionID={session_b}")),
                presence_request(20, &batch(a, c)),
            ])
            .unwrap(),
        )
        .unwrap();
        let second_dir = ferroan_testkit::TempDir::new("presence-batch-two");
        std::fs::write(
            second_dir.path().join("proxy-robust-private.cap"),
            write_capture(&[
                presence_request(0, &batch(a, c)),
                presence_request(10, &format!("METHOD=logout&SessionID={session_b}")),
                presence_request(20, &batch(a, b)),
            ])
            .unwrap(),
        )
        .unwrap();
        // The reproduction, measured inside the test rather than described: with
        // no settling user named the two captures print one history, which is
        // what the review saw and what this test failed on at `b2c9c8a5b8`,
        // before the mark existed.
        assert_eq!(
            presence_call_readout(first_dir.path(), None),
            presence_call_readout(second_dir.path(), None),
            "the two orders printed one history with no settling user named"
        );
        let one = presence_call_readout(first_dir.path(), Some(b));
        let two = presence_call_readout(second_dir.path(), Some(b));
        assert_ne!(one, two, "the two orders still print one history: {one}");
        // Both whole lines rather than a fragment of either, because the
        // position of the mark inside the entry is the finding.
        assert_eq!(
            one,
            "presence calls the proxy saw in proxy-robust-private.cap, in the \
             order they arrived: 1 of 3 changed state — +0ms getagents \
             user=aaaaaaaa settling=bbbbbbbb; +10ms logout session=dddddddd; \
             +20ms getagents user=aaaaaaaa",
            "the read that held B before the logout is the marked one"
        );
        assert_eq!(
            two,
            "presence calls the proxy saw in proxy-robust-private.cap, in the \
             order they arrived: 1 of 3 changed state — +0ms getagents \
             user=aaaaaaaa; +10ms logout session=dddddddd; +20ms getagents \
             user=aaaaaaaa settling=bbbbbbbb",
            "the same three calls with the two reads swapped mark the other half"
        );
    }

    #[test]
    fn the_mark_is_on_every_batch_holding_the_settling_user_and_the_line_stays_bounded() {
        // The scan is a claim of its own and not half of the mark above, and
        // this is the test that holds it: the settling user is **last** in all
        // forty batches, so the `user=` the line prints is another user in every
        // entry and `call_field`'s first element never holds the settling user
        // at all. A scan that read only the first element would mark nothing
        // here and the line would say the settle asked about forty strangers.
        // Forty distinct forms collapse into no run, so the bound is the only
        // thing keeping the line short, and the mark adds its own width to all
        // thirty-two entries that survive it.
        let dir = ferroan_testkit::TempDir::new("presence-batch-mark-bound");
        let settling = "bbbbbbbb-0000-4000-8000-000000000002";
        let other = |index: u64| format!("{index:08x}-0000-4000-8000-000000000000");
        let records: Vec<Record> = (0..40u64)
            .map(|index| {
                presence_request(
                    index * 2,
                    &format!(
                        "METHOD=getagents&uuids[]={}&uuids[]={settling}",
                        other(index)
                    ),
                )
            })
            .collect();
        std::fs::write(
            dir.path().join("proxy-robust-private.cap"),
            write_capture(&records).unwrap(),
        )
        .unwrap();
        let readout = presence_call_readout(dir.path(), Some(settling));
        assert!(readout.contains("0 of 40 changed state"), "{readout}");
        assert!(readout.contains("8 more past the 32 listed"), "{readout}");
        // Thirty-two written out rather than read from the constant, for the
        // reason the method-width test does the same: changing the constant has
        // to redden this and the limit row together.
        assert_eq!(
            readout
                .matches(&format!("settling={}", &settling[..8]))
                .count(),
            32,
            "every listed entry holds the settling user and carries the mark: \
             {readout}"
        );
        // The printed `user=` is the batch's first element and never the
        // settling user, which is what makes the mark the whole of the evidence
        // here and not a restatement of it.
        assert!(
            !readout.contains(&format!("user={}", &settling[..8])),
            "{readout}"
        );
        assert!(!readout.contains(settling), "{readout}");
        assert!(readout.len() < 16 * 1024, "{} bytes", readout.len());
    }

    #[test]
    fn an_unreadable_presence_call_between_two_identical_polls_ends_the_run() {
        // The NIT. A poll, a presence POST the line could not read, then the
        // same poll again: the two polls post the same form, so without the run
        // ending at the parse failure they fold into one entry spanning
        // `+0ms..+2ms` with a count of two, and that span straddles a call the
        // line does not name -- the fault the dropped call at the bound already
        // had, and the same rule for it. The whole line rather than a fragment,
        // for the reason the ninth test gives: the position of the two entries
        // is half of what the NIT changes.
        let dir = ferroan_testkit::TempDir::new("presence-call-unreadable-between");
        let poll = "METHOD=getagents&uuids[]=aaaaaaaa-0000-4000-8000-000000000001";
        let mut form = String::from(poll);
        // Distinct keys, for the reason the parse tests give: a repeated key is
        // not counted, so one term repeated would parse and this would test
        // nothing.
        for index in 0..ferroan_http::MAX_FIELDS {
            form.push_str(&format!("&p{index}="));
        }
        std::fs::write(
            dir.path().join("proxy-robust-private.cap"),
            write_capture(&[
                presence_request(0, poll),
                presence_request(1, &form),
                presence_request(2, poll),
                presence_request(
                    3,
                    "METHOD=logout&SessionID=deadbeef-0000-4000-8000-000000000000",
                ),
            ])
            .unwrap(),
        )
        .unwrap();
        let readout = presence_call_readout(dir.path(), None);
        assert_eq!(
            readout,
            "presence calls the proxy saw in proxy-robust-private.cap, in the \
             order they arrived: 1 of 3 changed state — +0ms getagents \
             user=aaaaaaaa; +2ms getagents user=aaaaaaaa; +3ms logout \
             session=deadbeef; 1 could not be parsed",
            "the unreadable call ended the run, so the two polls are two entries"
        );
    }

    #[test]
    fn the_mark_is_on_the_first_element_and_on_the_bare_spelling_alike() {
        // `identities_hold` has two arms, and the two tests above leave one arm
        // and one position untested between them. The bound test puts the
        // settling user **last** in every batch, so the printed `user=` is
        // another user and the mark is the only evidence -- which is the point
        // of it, but it means a scan that read only the first element would pass
        // nothing here and this test would pass only a scan that reads every
        // position. And both of them spell the list `uuids[]`, so the
        // `Field::Str` arm has no witness: one term under the bare `uuids`
        // spelling is a string and not a list, because the pin's
        // `ParseQueryString` holds the `[]` spelling as a list (315-337) and a
        // bare key as its first term alone (342), which is the rule
        // `ferroan_http`'s `parse_query` follows at
        // `crates/ferroan-http/src/query.rs` 255-311. Both are marked here, and
        // the first entry's mark repeats what its `user=` already says -- which
        // is the redundant case and not a second one, because a batch is marked
        // on what it holds and not on what the line happened to print.
        //
        // The third call is a `getagent`, which names a session and not a user
        // (`PresenceServerPostHandler.cs` 183-193) and so carries no mark: none
        // of the five identity keys holds one, and `PRESENCE_IDENTITIES` is
        // those five.
        let dir = ferroan_testkit::TempDir::new("presence-batch-first-element");
        let settling = "bbbbbbbb-0000-4000-8000-000000000002";
        let other = "aaaaaaaa-0000-4000-8000-000000000001";
        std::fs::write(
            dir.path().join("proxy-robust-private.cap"),
            write_capture(&[
                presence_request(
                    0,
                    &format!("METHOD=getagents&uuids[]={settling}&uuids[]={other}"),
                ),
                presence_request(10, &format!("METHOD=getagents&uuids={settling}")),
                presence_request(
                    20,
                    "METHOD=getagent&SessionID=dddddddd-0000-4000-8000-000000000004",
                ),
            ])
            .unwrap(),
        )
        .unwrap();
        let readout = presence_call_readout(dir.path(), Some(settling));
        assert_eq!(
            readout,
            "presence calls the proxy saw in proxy-robust-private.cap, in the \
             order they arrived: 0 of 3 changed state — +0ms getagents \
             user=bbbbbbbb settling=bbbbbbbb; +10ms getagents user=bbbbbbbb \
             settling=bbbbbbbb; +20ms getagent session=dddddddd",
            "the first element is marked and the bare spelling is marked, while \
             a `getagent` names a session and carries no mark"
        );
    }

    fn presence_request(time_ms: u64, form: &str) -> Record {
        Record {
            kind: Kind::HttpRequest,
            time_ms,
            bytes: format!(
                "POST /presence HTTP/1.1\r\nContent-Length: {}\r\n\r\n{form}",
                form.len()
            )
            .into_bytes(),
        }
    }

    #[test]
    fn csharp_gzip_header_decodes_with_a_bound() {
        let mut gzip = flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::fast());
        gzip.write_all(b"{\"success\":true}").unwrap();
        let mut bytes = b"POST /agent/ HTTP/1.1\r\nContent-Type: application/json\r\nX-Content-Encoding: gzip\r\n\r\n".to_vec();
        bytes.extend(gzip.finish().unwrap());
        assert_eq!(
            Message::parse(&bytes).unwrap().text().unwrap(),
            "{\"success\":true}"
        );
        let mut gzip = flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::fast());
        gzip.write_all(&vec![b' '; MAX_BODY as usize + 1]).unwrap();
        let mut message = Message::parse(&bytes).unwrap();
        message.body = gzip.finish().unwrap();
        assert!(message.text().is_err());
    }

    #[test]
    fn the_region_exchange_gate_moves_with_the_run_kind() {
        // Empty captures: neither side holds an exchange. A run whose regions
        // register with Robust (no `--rust grid`) must be told the home-region
        // register is missing; a `--rust grid` run, whose regions post that
        // form to the Rust service instead (Q29f), must be told about the
        // first bot-to-region exchange the fixture still requires.
        let dir = ferroan_testkit::TempDir::new("region-exchange");
        for name in ["proxy-robust-private.cap", "proxy-home.cap"] {
            std::fs::write(
                dir.path().join(name),
                ferroan_capture::write_capture(&[]).unwrap(),
            )
            .unwrap();
        }
        let err = compare(dir.path(), true).expect_err("empty captures");
        assert!(
            err.contains("capture has no home-region register exchange"),
            "{err}"
        );
        let err = compare(dir.path(), false).expect_err("empty captures");
        assert!(
            err.contains("capture has no query-access exchange"),
            "{err}"
        );
        assert!(!err.contains("home-region register"), "{err}");
    }

    /// Q833: a login run logs in twice and the one live online file holds only the
    /// last leg to write it, so each leg's observation is copied out under a name
    /// that says which leg it is. The Ferroan arm copies both legs this way and
    /// has no private capture to cut, so this copy is the whole of what witnesses
    /// what its stand-in answered on the first login: without it that leg's row is
    /// gone by the end of the run and the gate's held pair rests on a number no
    /// file records.
    #[test]
    fn both_login_legs_survive_the_next_login_rewriting_the_live_file() {
        let dir = ferroan_testkit::TempDir::new("online-legs");
        let live = dir.path().join("root-arrival-online.json");
        let rows = [
            (
                "first",
                json!({"source": "ferroan", "last_position": [128.0, 128.0, 25.809999465942383]}),
            ),
            (
                "second",
                json!({"source": "ferroan", "last_position": [128.0, 128.0, 27.100000381469727]}),
            ),
        ];
        for (leg, observation) in &rows {
            // Each login rewrites the one live file, so the copy has to be made
            // between the two writes: taken only at the end, it witnesses the
            // second leg twice and the first never.
            std::fs::write(&live, serde_json::to_vec_pretty(observation).unwrap()).unwrap();
            super::snapshot_online_leg(dir.path(), leg).unwrap();
        }
        for (leg, observation) in &rows {
            let path = dir.path().join(format!("root-arrival-online-{leg}.json"));
            let copied: Value = serde_json::from_slice(&std::fs::read(&path).unwrap()).unwrap();
            assert_eq!(&copied, observation, "the {leg} login's own row");
        }
        // The live file is the last leg's and not either copy, so a reader that
        // took it for the first leg's would read the wrong row.
        let live_row: Value = serde_json::from_slice(&std::fs::read(&live).unwrap()).unwrap();
        assert_eq!(live_row, rows[1].1);
        assert_ne!(rows[0].1, rows[1].1);
    }

    /// A leg whose live file is not there is refused by name, and no snapshot is
    /// written beside the refusal for the gate to read as an empty observation.
    #[test]
    fn a_leg_with_no_live_observation_writes_no_snapshot() {
        let dir = ferroan_testkit::TempDir::new("online-legs-missing");
        let error = super::snapshot_online_leg(dir.path(), "first").unwrap_err();
        assert!(error.contains("root-arrival-online.json"), "{error}");
        assert!(!dir.path().join("root-arrival-online-first.json").exists());
    }

    fn http_pair(request: &str, response: &str) -> [Record; 2] {
        [
            Record {
                kind: Kind::HttpRequest,
                time_ms: 0,
                bytes: request.as_bytes().to_vec(),
            },
            Record {
                kind: Kind::HttpResponse,
                time_ms: 1,
                bytes: response.as_bytes().to_vec(),
            },
        ]
    }

    #[test]
    fn login_fixtures_refuse_a_ferroan_channel_and_a_different_circuit() {
        let directory = crate::repo_root()
            .join(".scratch")
            .join(format!("login-fixtures-{}", uuid::Uuid::new_v4()));
        fs::create_dir_all(&directory).unwrap();
        let mut udp = crate::arrival_fixtures::tests::source_records();
        let login = crate::arrival_fixtures::prove(&udp).unwrap();
        let last = udp.last_mut().unwrap();
        let packet = ferroan_protocol::parse_packet(&last.bytes).unwrap();
        let mut arrival = packet
            .decode::<ferroan_protocol::msgs::AgentMovementComplete>()
            .unwrap();
        arrival.sim_data.channel_version = b"Ferroan 0.1.0\0".to_vec();
        ferroan_protocol::build_packet(
            &arrival,
            packet.sequence,
            packet.reliable(),
            false,
            &[],
            &mut last.bytes,
        )
        .unwrap();
        fs::write(
            directory.join("capture-udp.cap"),
            ferroan_capture::write_capture(&udp).unwrap(),
        )
        .unwrap();
        let refused = generate(&directory).unwrap_err();
        assert!(refused.contains("pinned C# channel/version"), "{refused}");

        fs::write(
            directory.join("capture-udp.cap"),
            ferroan_capture::write_capture(&crate::arrival_fixtures::tests::source_records())
                .unwrap(),
        )
        .unwrap();
        let owner = crate::live::ESTATE_OWNER;
        let region = crate::live::REGION_UUID;
        let nil = "00000000-0000-0000-0000-000000000000";
        let register = format!(
            "POST /grid HTTP/1.1\r\nContent-Type: application/x-www-form-urlencoded\r\n\r\nMETHOD=register&uuid={region}&serverHttpPort=9000&regionMapTexture={nil}&parcelMapTexture={nil}&regionName=Ferroan%20Test"
        );
        fs::write(
            directory.join("proxy-robust-private.cap"),
            ferroan_capture::write_capture(&http_pair(
                &register,
                "HTTP/1.1 200 OK\r\nContent-Type: text/plain\r\n\r\nok",
            ))
            .unwrap(),
        )
        .unwrap();
        let body = format!(
            "{{\"agent_id\":\"{owner}\",\"caps_path\":\"11223344-5566-7788-99aa-bbccddeeff00\",\"circuit_code\":\"{}\",\"session_id\":\"{}\",\"secure_session_id\":\"00000000-0000-4000-8000-000000000005\",\"destination_uuid\":\"{region}\",\"packed_appearance\":{{}}}}",
            login.circuit_code.wrapping_add(1),
            login.session_id
        );
        let request = format!(
            "POST /agent/{owner}/ HTTP/1.1\r\nContent-Type: application/json\r\n\r\n{body}"
        );
        fs::write(
            directory.join("proxy-home.cap"),
            ferroan_capture::write_capture(&http_pair(
                &request,
                "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\n\r\n{\"success\":true,\"reason\":\"ok\"}",
            ))
            .unwrap(),
        )
        .unwrap();
        let mismatched = generate(&directory).unwrap_err();
        fs::remove_dir_all(&directory).unwrap();
        assert!(
            mismatched.contains("does not match the C# login circuit"),
            "{mismatched}"
        );
    }

    #[test]
    fn probe_getagent_never_becomes_the_presence_fixture() {
        let directory = crate::repo_root()
            .join(".scratch")
            .join(format!("probe-presence-{}", uuid::Uuid::new_v4()));
        fs::create_dir_all(&directory).unwrap();
        let owner = crate::live::ESTATE_OWNER;
        let region = crate::live::REGION_UUID;
        let present = format!(
            "<?xml version=\"1.0\"?><ServerResponse><result type=\"List\"><UserID>{owner}</UserID><RegionID>{region}</RegionID></result></ServerResponse>"
        );
        let form =
            |method: &str, extra: &str| format!("VERSIONMIN=1&VERSIONMAX=1&METHOD={method}{extra}");
        let request = |path: &str, body: &str, probe: bool| {
            format!(
                "POST {path} HTTP/1.1\r\nContent-Type: application/x-www-form-urlencoded\r\n{}Content-Length: {}\r\n\r\n{body}",
                if probe {
                    "X-Ferroan-Probe: harness\r\n"
                } else {
                    ""
                },
                body.len()
            )
        };
        let response = |body: &str| {
            format!(
                "HTTP/1.1 200 OK\r\nContent-Type: application/xml\r\nContent-Length: {}\r\n\r\n{body}",
                body.len()
            )
        };
        let probe_body = form(
            "getagent",
            "&SessionID=00000000-0000-4000-8000-000000000099&Note=from-probe",
        );
        let real_body = form(
            "getagent",
            "&SessionID=00000000-0000-4000-8000-000000000004",
        );
        let missing_body = form(
            "getagent",
            "&SessionID=00000000-0000-4000-8000-000000000004",
        );
        let logout_body = form("logout", "&SessionID=00000000-0000-4000-8000-000000000004");
        let logged_body = form("loggedout", &format!("&UserID={owner}&RegionID={region}"));
        let success =
            "<?xml version=\"1.0\"?><ServerResponse><result>Success</result></ServerResponse>";
        let missing =
            "<?xml version=\"1.0\"?><ServerResponse><result>null</result></ServerResponse>";
        let mut records = Vec::new();
        records.extend(http_pair(
            &request("/presence", &probe_body, true),
            &response(&present),
        ));
        records.extend(http_pair(
            &request("/presence", &real_body, false),
            &response(&present),
        ));
        records.extend(http_pair(
            &request("/presence", &missing_body, false),
            &response(missing),
        ));
        records.extend(http_pair(
            &request("/presence", &logout_body, false),
            &response(success),
        ));
        records.extend(http_pair(
            &request("/griduser", &logged_body, false),
            &response(success),
        ));
        fs::write(
            directory.join("proxy-robust-private.cap"),
            ferroan_capture::write_capture(&records).unwrap(),
        )
        .unwrap();
        let selected = service_exchanges_selected(&directory, false).unwrap();
        assert!(
            !selected["presence-get"]["request"]
                .as_str()
                .unwrap()
                .contains("from-probe"),
            "{}",
            selected["presence-get"]["request"]
        );
        let probe_only = [
            http_pair(
                &request("/presence", &probe_body, true),
                &response(&present),
            ),
            http_pair(
                &request("/presence", &missing_body, false),
                &response(missing),
            ),
            http_pair(
                &request("/presence", &logout_body, false),
                &response(success),
            ),
            http_pair(
                &request("/griduser", &logged_body, false),
                &response(success),
            ),
        ]
        .into_iter()
        .flatten()
        .collect::<Vec<_>>();
        fs::write(
            directory.join("proxy-robust-private.cap"),
            ferroan_capture::write_capture(&probe_only).unwrap(),
        )
        .unwrap();
        let error = service_exchanges_selected(&directory, false).unwrap_err();
        fs::remove_dir_all(&directory).unwrap();
        assert!(error.contains("presence-get"), "{error}");
    }

    #[test]
    fn root_arrival_marker_checks_the_captured_commit() {
        const PIN8: &str = "c401bceecd1684832ae8ba86a31b5ee01a4ded7b";
        let directory = crate::repo_root()
            .join(".scratch")
            .join(uuid::Uuid::new_v4().to_string());
        fs::create_dir_all(&directory).unwrap();
        fs::copy(
            crate::repo_root().join("fixtures/walk/walk.cap"),
            directory.join("capture-udp.cap"),
        )
        .unwrap();
        let marker = root_arrival_marker(&directory, PIN8, 0).unwrap();
        assert_eq!(
            marker["channel_version"],
            "OpenSim-NGC Tranquillity Release 1.3.34-alpha+c401bceecd (X64/Unix/DotNet)"
        );
        let error = root_arrival_marker(&directory, crate::arrival_fixtures::PIN, 0).unwrap_err();
        assert!(error.contains("pinned C# channel/version"), "{error}");
        // The walk capture holds one login's arrival, so the second leg's
        // index has nothing to read: a marker that ignored its index would
        // hand the relog's observation to the first login and pass.
        let error = root_arrival_marker(&directory, PIN8, 1).unwrap_err();
        assert!(error.contains("none of them number 1"), "{error}");
        fs::remove_dir_all(directory).unwrap();
    }

    #[test]
    fn the_missing_captures_refuse_rather_than_answer() {
        let directory = crate::repo_root()
            .join(".scratch")
            .join(format!("missing-captures-{}", uuid::Uuid::new_v4()));
        fs::create_dir_all(&directory).unwrap();
        let private = directory.join("proxy-robust-private.cap");
        let presence = directory.join("proxy-presence.cap");

        // Neither comparison answers over a directory holding no capture: a
        // branch that answered without reading would print a line for a
        // comparison that never ran.
        assert!(compare_root_arrival(&directory, None).is_err());
        assert!(compare_logout_region(&directory, None).is_err());

        // A zero-byte capture gets each past the open and into the capture
        // reader, which refuses it by its own minimum: that error is the proof
        // the path really reads the file, and a branch that stopped reading
        // could not produce it.
        fs::write(&private, []).unwrap();
        for result in [
            compare_root_arrival(&directory, None),
            compare_logout_region(&directory, None),
        ] {
            let error = result.unwrap_err();
            assert!(error.contains("capture file is too short"), "{error}");
        }
        fs::remove_file(&private).unwrap();

        // The `Some` path reads the capture it is given and not the private
        // one, proved in both directions by which file is missing: with the
        // presence capture zero-byte and the private one absent, the refusal is
        // the reader's own minimum, and with the presence capture absent and
        // the private one zero-byte, it is the open's error naming the file the
        // call was given. A branch reading the private capture on this path
        // answers the other error in each direction.
        fs::write(&presence, []).unwrap();
        let error = compare_root_arrival(&directory, Some(&presence)).unwrap_err();
        assert!(error.contains("capture file is too short"), "{error}");
        let error = compare_logout_region(&directory, Some(&presence)).unwrap_err();
        assert!(error.contains("capture file is too short"), "{error}");
        fs::remove_file(&presence).unwrap();
        fs::write(&private, []).unwrap();
        let error = compare_root_arrival(&directory, Some(&presence)).unwrap_err();
        assert!(error.contains(&presence.display().to_string()), "{error}");
        let error = compare_logout_region(&directory, Some(&presence)).unwrap_err();
        assert!(error.contains(&presence.display().to_string()), "{error}");

        fs::remove_dir_all(directory).unwrap();
    }

    /// Q36g2: the Presence report a `--region ferroan --rust login` run's home
    /// region posts is in the capture in front of the Rust presence listener,
    /// so the root-arrival comparison reads it from there and still compares it
    /// with the C# baseline, while the GridUser setposition — the one exchange
    /// no proxy of that run sits in front of — is named as witnessed elsewhere
    /// instead of claimed. Written over the baseline's own request and response
    /// bytes, so the passing case is the fixture and not a transcription of it,
    /// and every refusal below is a difference the comparison has to see.
    #[test]
    fn the_root_arrival_comparison_reads_the_presence_capture_it_is_given() {
        let directory = crate::repo_root()
            .join(".scratch")
            .join(format!("root-arrival-{}", uuid::Uuid::new_v4()));
        fs::create_dir_all(&directory).unwrap();
        let presence = directory.join("proxy-presence.cap");
        let baseline: Value = serde_json::from_slice(
            &bounded(
                &crate::repo_root().join("fixtures/root-arrival/exchanges.json"),
                MAX_BODY,
            )
            .unwrap(),
        )
        .unwrap();
        let report = &baseline["services"]["presence-report"];
        // The baseline carries the fixture's own region constant, because the
        // run's region UUID is folded to it on the way in; a capture holds the
        // run's UUID and is folded the same way, so the request below carries
        // `REGION_UUID` where the fixture carries `REGION`.
        let request = report["request"]
            .as_str()
            .unwrap()
            .replace(REGION, crate::live::REGION_UUID);
        let response = report["response"].as_str().unwrap().to_string();
        // One posted exchange over the baseline's own bytes.
        let posted = |body: &str, time_ms: u64| {
            write_capture(&[
                request_over(
                    "/presence",
                    "application/x-www-form-urlencoded",
                    body.as_bytes(),
                    time_ms,
                ),
                reply(200, "application/xml", response.as_bytes(), time_ms + 1),
            ])
            .unwrap()
        };

        fs::write(&presence, posted(&request, 1)).unwrap();
        let line = compare_root_arrival(&directory, Some(&presence)).unwrap();
        assert!(line.contains("the Presence report matches C#"), "{line}");
        assert!(
            line.contains("read from the capture in front of the Rust presence listener"),
            "{line}"
        );
        // The one witness the line names for the exchange it skips, under the
        // name a reader would look up, and the words that keep the command
        // named beside it from reading as a witness of this run: a report line
        // is the run's own statement of what it checked, so `live compare
        // griduser` is named as where the form comparison lives and the line
        // says in so many words that this run does not invoke it. The C# run's
        // position check is not named at all, because this run cannot reach
        // it, and the claim this line used to make about two witnesses is
        // refused so that putting it back reddens here.
        assert!(line.contains("the settle probe"), "{line}");
        assert!(line.contains("this run has one witness"), "{line}");
        assert!(line.contains("live compare griduser"), "{line}");
        assert!(line.contains("which this run does not invoke"), "{line}");
        assert!(
            line.contains("the row with the arrival the same observation recorded over UDP"),
            "{line}"
        );
        assert!(!line.contains("two things witnessed"), "{line}");
        assert!(!line.contains("verify_rust_login_position"), "{line}");
        // The line the substitution answered before claimed no proxy of the run
        // sat in front of the listener at all; this one does not, and the
        // setposition it skips is named with its own witness.
        assert!(!line.contains("no proxy of this run"), "{line}");
        assert!(line.contains("the GridUser setposition"), "{line}");

        // The private capture is not read on this path: a zero-byte file there
        // beside a good one here passes.
        fs::write(directory.join("proxy-robust-private.cap"), []).unwrap();
        fs::write(&presence, posted(&request, 1)).unwrap();
        assert!(compare_root_arrival(&directory, Some(&presence)).is_ok());

        // A request the baseline does not carry refuses, so the comparison is
        // the bytes and not the presence of an exchange alone.
        let moved = request.replace("VERSIONMIN=1", "VERSIONMIN=2");
        fs::write(&presence, posted(&moved, 1)).unwrap();
        let error = compare_root_arrival(&directory, Some(&presence)).unwrap_err();
        assert!(
            error.contains("root-arrival HTTP differs for presence-report"),
            "{error}"
        );

        // A capture holding the region's `logoutregion` calls and no report for
        // this region refuses on its own message, not on a missing name further
        // along.
        let calls = pin_logoutregion_request();
        fs::write(
            &presence,
            write_capture(&[
                request_over("/presence", "application/x-www-form-urlencoded", &calls, 1),
                reply(200, "application/xml", response.as_bytes(), 2),
                request_over("/presence", "application/x-www-form-urlencoded", &calls, 3),
                reply(200, "application/xml", response.as_bytes(), 4),
            ])
            .unwrap(),
        )
        .unwrap();
        let error = compare_root_arrival(&directory, Some(&presence)).unwrap_err();
        assert!(
            error.contains("no unambiguous presence-report exchange"),
            "{error}"
        );

        fs::remove_dir_all(directory).unwrap();
    }

    /// Q36g2: the `logoutregion` comparison reads the capture it is given and
    /// compares the pin's own form. Written over records the comparison's own
    /// fixture supplies, so every case below is a capture a wrong
    /// implementation would answer differently: the two calls pass and name
    /// their witness, one or three refuse with their own count, a form the
    /// fixture does not carry refuses, a `SessionID` the pin's form does not
    /// carry refuses, another region's call is not this region's, and the
    /// private capture is read on neither path by mistake — a good capture
    /// named here passes over a zero-byte private one, and the converse
    /// refuses.
    #[test]
    fn the_logout_region_comparison_reads_the_capture_it_is_given() {
        let directory = crate::repo_root()
            .join(".scratch")
            .join(format!("logout-region-{}", uuid::Uuid::new_v4()));
        fs::create_dir_all(&directory).unwrap();
        let private = directory.join("proxy-robust-private.cap");
        let presence = directory.join("proxy-presence.cap");
        let request = pin_logoutregion_request();

        // The two calls the region makes at start and stop.
        let two = write_capture(&[http_request(&request, 1), http_request(&request, 2)]).unwrap();
        fs::write(&presence, &two).unwrap();
        let line = compare_logout_region(&directory, Some(&presence)).unwrap();
        assert!(line.contains("start and stop match the C# form"), "{line}");
        assert!(
            line.contains("in front of the Rust presence listener"),
            "{line}"
        );

        // One call is a start without a stop, and three is a region that made
        // the call twice over; neither passes.
        fs::write(
            &presence,
            write_capture(&[http_request(&request, 1)]).unwrap(),
        )
        .unwrap();
        let error = compare_logout_region(&directory, Some(&presence)).unwrap_err();
        assert!(error.contains("found 1"), "{error}");
        fs::write(
            &presence,
            write_capture(&[
                http_request(&request, 1),
                http_request(&request, 2),
                http_request(&request, 3),
            ])
            .unwrap(),
        )
        .unwrap();
        let error = compare_logout_region(&directory, Some(&presence)).unwrap_err();
        assert!(error.contains("found 3"), "{error}");

        // The bytes are the comparison and not the count alone: a version the
        // pin's form does not carry, and a `SessionID` it does not carry,
        // each refuse with their own message.
        let version = request_method_swapped(&request, "VERSIONMIN=1", "VERSIONMIN=2");
        fs::write(
            &presence,
            write_capture(&[http_request(&version, 1), http_request(&version, 2)]).unwrap(),
        )
        .unwrap();
        let error = compare_logout_region(&directory, Some(&presence)).unwrap_err();
        assert!(
            error.contains("logoutregion form differs from the C# fixture"),
            "{error}"
        );
        let session = request_method_swapped(&request, "RegionID=", "SessionID=x&RegionID=");
        fs::write(
            &presence,
            write_capture(&[http_request(&session, 1), http_request(&session, 2)]).unwrap(),
        )
        .unwrap();
        let error = compare_logout_region(&directory, Some(&presence)).unwrap_err();
        assert!(error.contains("includes SessionID"), "{error}");

        // Another region's calls are not this region's: filtered out, so the
        // count refuses rather than the form.
        let elsewhere = request_method_swapped(
            &request,
            crate::live::REGION_UUID,
            "00000000-0000-4000-8000-000000000009",
        );
        fs::write(
            &presence,
            write_capture(&[http_request(&elsewhere, 1), http_request(&elsewhere, 2)]).unwrap(),
        )
        .unwrap();
        let error = compare_logout_region(&directory, Some(&presence)).unwrap_err();
        assert!(error.contains("found 0"), "{error}");

        // The named capture is the one read, and not the private one: a good
        // capture here over a zero-byte private capture passes, which a
        // branch reading the private capture could not do, and the converse
        // refuses.
        fs::write(&private, []).unwrap();
        fs::write(&presence, &two).unwrap();
        assert!(compare_logout_region(&directory, Some(&presence)).is_ok());
        fs::write(&private, &two).unwrap();
        fs::write(
            &presence,
            write_capture(&[http_request(&request, 1)]).unwrap(),
        )
        .unwrap();
        let error = compare_logout_region(&directory, Some(&presence)).unwrap_err();
        assert!(error.contains("found 1"), "{error}");

        // The `None` path is the private capture, unchanged: the same two
        // records there pass, and the line names no witness.
        fs::remove_file(&presence).unwrap();
        fs::write(&private, &two).unwrap();
        let line = compare_logout_region(&directory, None).unwrap();
        assert!(
            line == "presence logoutregion: start and stop match the C# form",
            "{line}"
        );

        fs::remove_dir_all(directory).unwrap();
    }

    /// One captured presence request carrying `form` as its body, over the
    /// path and content type the pin's recording names.
    fn http_request(form: &[u8], time_ms: u64) -> Record {
        request_over(
            "/presence",
            "application/x-www-form-urlencoded",
            form,
            time_ms,
        )
    }

    /// One captured request over `path` with `content_type` and `body`.
    fn request_over(path: &str, content_type: &str, body: &[u8], time_ms: u64) -> Record {
        let mut bytes = format!("POST {path} HTTP/1.1\r\n").into_bytes();
        bytes.extend_from_slice(format!("Content-Type: {content_type}\r\n").as_bytes());
        bytes.extend_from_slice(format!("Content-Length: {}\r\n\r\n", body.len()).as_bytes());
        bytes.extend_from_slice(body);
        Record {
            kind: Kind::HttpRequest,
            time_ms,
            bytes,
        }
    }

    /// One captured reply over `content_type` and `body`.
    fn reply(status: u16, content_type: &str, body: &[u8], time_ms: u64) -> Record {
        let mut bytes = format!("HTTP/1.1 {status} OK\r\n").into_bytes();
        bytes.extend_from_slice(format!("Content-Type: {content_type}\r\n\r\n").as_bytes());
        bytes.extend_from_slice(body);
        Record {
            kind: Kind::HttpResponse,
            time_ms,
            bytes,
        }
    }

    /// The pin's own `logoutregion` form over this run's region, read from the
    /// fixture the comparison reads rather than transcribed, so the records
    /// below carry the bytes the C# capture carried.
    fn pin_logoutregion_request() -> Vec<u8> {
        let bytes = bounded(
            &crate::repo_root().join("fixtures/pin3/login-robustness.json"),
            MAX_BODY,
        )
        .unwrap();
        let fixture: Value = serde_json::from_slice(&bytes).unwrap();
        let region = fixture["logout_region"]["region"]
            .as_str()
            .unwrap()
            .to_string();
        let form = fixture["logout_region"]["calls"][0]["request"]
            .as_str()
            .unwrap()
            .replace(&region, crate::live::REGION_UUID);
        form.into_bytes()
    }

    /// The same request with one substring replaced, which is how the cases
    /// above differ from the pin's form.
    fn request_method_swapped(request: &[u8], from: &str, to: &str) -> Vec<u8> {
        let text = String::from_utf8(request.to_vec()).unwrap();
        assert!(text.contains(from), "{from} is not in the pin's form");
        text.replace(from, to).into_bytes()
    }

    #[test]
    fn a_bad_neighbour_udp_record_reports_its_side_index_and_parse_error() {
        let side = side_neighbour();
        let mut captured = records(
            &crate::repo_root()
                .join("fixtures/neighbour-teleport")
                .join(side.udp_file),
        )
        .unwrap();
        let index = captured.len();
        captured.push(Record {
            kind: Kind::UdpOut,
            time_ms: 0,
            bytes: vec![0],
        });
        let directory = crate::repo_root()
            .join(".scratch")
            .join(uuid::Uuid::new_v4().to_string());
        fs::create_dir_all(&directory).unwrap();
        fs::write(
            directory.join(side.udp_file),
            ferroan_capture::write_capture(&captured).unwrap(),
        )
        .unwrap();
        let error = check_udp_side(&directory, &side)
            .err()
            .expect("bad datagram");
        fs::remove_dir_all(directory).unwrap();
        assert!(
            error.contains(&format!("neighbour UDP record {index} (UdpOut)")),
            "{error}"
        );
        assert!(error.contains("packet too short"), "{error}");
    }

    #[test]
    fn neighbour_teleport_fixture_replays_and_compares() {
        let directory = crate::repo_root().join("fixtures/neighbour-teleport");
        let auth = format!("auth={SECRET}");
        for name in [
            "capture-udp.cap",
            "capture-udp-neighbour.cap",
            "proxy-home.cap",
            "proxy-neighbour.cap",
        ] {
            let bytes = fs::read(directory.join(name)).unwrap();
            let captured = read_complete_prefix(&bytes).unwrap();
            ferroan_capture::check_udp(&captured).unwrap();
            let text = String::from_utf8_lossy(&bytes);
            let auth_values = text.matches("auth=").count();
            let auth_placeholders = text.matches(auth.as_str()).count();
            assert_eq!(auth_values, auth_placeholders, "{name} CloseAgent auth");
        }
        let line = compare_neighbour_teleport(&directory, RegionServer::CSharp).unwrap();
        assert!(line.contains("ReleaseAgent 0"), "{line}");
        assert!(line.contains("CloseAgent 1"), "{line}");
        assert!(line.contains("CrossedRegion 0"), "{line}");
        assert!(line.contains("UseCircuitCode 2"), "{line}");
        assert!(line.contains("no UDP TeleportFinish"), "{line}");
    }

    #[cfg(target_os = "linux")]
    #[tokio::test]
    async fn neighbour_round_trip_supports_the_q18a_standing_avatar_at_landing() {
        let fixture = crate::repo_root().join("fixtures/neighbour-teleport/proxy-neighbour.cap");
        let create = records(&fixture)
            .unwrap()
            .into_iter()
            .filter(|r| r.kind == Kind::HttpRequest)
            .map(|r| Message::parse(&r.bytes).unwrap())
            .find(|r| r.method == "POST" && r.path.starts_with("/agent/"))
            .unwrap();
        let body = json_body(&create, "neighbour").unwrap();
        assert_eq!(body["start_pos"], LANDING_POS);
        let height = body["packed_appearance"]["height"].as_f64().unwrap() as f32;
        assert_eq!(height, NEIGHBOUR_AVATAR_HEIGHT);
        let half_box = (height + NEIGHBOUR_PHYSICS_BOX_ADJUST) * 0.5_f32;

        let dir = ferroan_testkit::TempDir::new("neighbour-landing");
        super::super::prepare_neighbour_landing("child-view", dir.path())
            .await
            .unwrap();
        // The guard owns the folder, so a child-view pass must leave it empty
        // rather than seed the neighbour store.
        assert!(!dir.path().join("OpenSim.db").exists());
        super::super::prepare_neighbour_landing("neighbour", dir.path())
            .await
            .unwrap();
        let map = ferroan_scene::open_terrain(
            &format!("Data Source={}", dir.path().join("OpenSim.db").display()),
            super::super::NEIGHBOUR_UUID.parse().unwrap(),
            256,
            256,
            ferroan_scene::ObjectStoreKind::Sqlite,
        )
        .await
        .unwrap()
        .unwrap();
        let [x, y, z] = LANDING;
        let seeded = map.height_at(x, y);
        assert_eq!(seeded, neighbour_landing_floor(height));
        let clearance = z - half_box - seeded;
        assert!(
            (0.01..0.1).contains(&clearance),
            "capsule clearance at the Q18a landing: {clearance} m"
        );
    }

    #[test]
    fn neighbour_landing_floor_clears_the_physics_capsule() {
        let half_box = (NEIGHBOUR_AVATAR_HEIGHT + NEIGHBOUR_PHYSICS_BOX_ADJUST) * 0.5_f32;
        let bottom = LANDING[2] - half_box;
        // The 29 m seed sat above this bottom. ubODE's contact push then
        // raised the centre through the landing (run 45801235266, Z 30.021477).
        assert!(29.0_f32 > bottom, "old seed penetrates: bottom {bottom}");
        let floor = neighbour_landing_floor(NEIGHBOUR_AVATAR_HEIGHT);
        let clearance = bottom - floor;
        assert!(
            (clearance - NEIGHBOUR_FOOT_CLEARANCE).abs() < 1.0e-6,
            "clearance {clearance}"
        );
        assert!((0.01..0.1).contains(&clearance), "{clearance}");
        let resting = floor + half_box;
        assert!(
            resting < LANDING[2],
            "resting {resting} is above the landing"
        );
        assert!(
            resting > LANDING[2] - CSHARP_LANDING_FALL,
            "resting {resting} is outside the arrival window"
        );
        assert!(
            29.0_f32 + half_box > LANDING[2],
            "old resting height would not cross the landing"
        );
    }

    #[test]
    fn landing_allows_a_short_fall_on_csharp_regions_only() {
        let look = LANDING_LOOK;
        // PR #242's run 45556306815: the C# neighbour's arrival.
        let fallen = [128.0, 128.0, 29.967_642];
        for server in [RegionServer::CSharp, RegionServer::Ferroan] {
            assert!(is_landing(LANDING, look, server), "{server:?} exact");
            assert!(
                !is_landing([128.0, 128.0, 30.1], look, server),
                "{server:?} above"
            );
            assert!(
                !is_landing([128.0, 128.0, 30.002], look, server),
                "{server:?} above"
            );
            // PR #330 run 45801235266: the contact push through a 29 m seed.
            assert!(
                !is_landing([128.0, 128.0, 30.021477], look, server),
                "{server:?} contact push"
            );
            assert!(
                !is_landing([128.01, 128.0, 30.0], look, server),
                "{server:?} x"
            );
            assert!(
                !is_landing([128.0, 127.99, 30.0], look, server),
                "{server:?} y"
            );
            assert!(
                !is_landing(LANDING, [0.0, 1.0, 0.0], server),
                "{server:?} look"
            );
            assert!(
                !is_landing([128.0, 128.0, 28.9], look, server),
                "{server:?} far"
            );
            assert!(
                !is_landing([128.0, 128.0, 25.0], look, server),
                "{server:?} ground"
            );
        }
        assert!(is_landing(fallen, look, RegionServer::CSharp));
        assert!(is_landing(
            [128.0, 128.0, 29.01],
            look,
            RegionServer::CSharp
        ));
        assert!(!is_landing(
            [128.0, 128.0, 29.4],
            look,
            RegionServer::Ferroan
        ));
        assert!(!is_landing(fallen, look, RegionServer::Ferroan));
        assert!(!is_landing(
            [128.0, 128.0, 29.998],
            look,
            RegionServer::Ferroan
        ));
        assert!(!is_landing(
            [128.01, 128.0, 29.97],
            look,
            RegionServer::CSharp
        ));
    }

    #[test]
    fn teleport_finish_integer_location_is_not_the_capture_type() {
        let mut info = ferroan_llsd::Llsd::new_map();
        info.insert("LocationID", ferroan_llsd::Llsd::Integer(4));
        info.insert(
            "TeleportFlags",
            ferroan_llsd::Llsd::Binary(16u32.to_be_bytes().to_vec()),
        );
        info.insert(
            "RegionSizeX",
            ferroan_llsd::Llsd::Binary(256u32.to_be_bytes().to_vec()),
        );
        info.insert(
            "RegionSizeY",
            ferroan_llsd::Llsd::Binary(256u32.to_be_bytes().to_vec()),
        );
        info.insert("SimAccess", ferroan_llsd::Llsd::Integer(13));
        info.insert("SimPort", ferroan_llsd::Llsd::Integer(9100));
        info.insert(
            "AgentID",
            ferroan_llsd::Llsd::Uuid(uuid::Uuid::from_u128(1)),
        );
        info.insert("SimIP", ferroan_llsd::Llsd::Binary(vec![127, 0, 0, 1]));
        info.insert(
            "RegionHandle",
            ferroan_llsd::Llsd::Binary(
                side_home(RegionServer::CSharp)
                    .entering
                    .to_be_bytes()
                    .to_vec(),
            ),
        );
        info.insert(
            "SeedCapability",
            ferroan_llsd::Llsd::String("http://127.0.0.1/CAPS/seed/".to_string()),
        );
        let mut events = ferroan_llsd::Llsd::new_array();
        let mut body = ferroan_llsd::Llsd::new_map();
        let mut info_list = ferroan_llsd::Llsd::new_array();
        info_list.push(info);
        body.insert("Info", info_list);
        let mut event = ferroan_llsd::Llsd::new_map();
        event.insert("body", body);
        events.push(event);
        let mut root = ferroan_llsd::Llsd::new_map();
        root.insert("events", events);
        let error =
            check_teleport_finish(root.get("events").at(0), &side_home(RegionServer::CSharp))
                .unwrap_err();
        assert!(
            error.contains("LocationID is not a 4-byte binary integer"),
            "{error}"
        );
    }
}
