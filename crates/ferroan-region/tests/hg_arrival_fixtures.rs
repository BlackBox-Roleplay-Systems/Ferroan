// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

//! The Hypergrid arrival decision table, replayed from `tools/hg-arrival-oracle`.
//!
//! `cases.json` is the input and `digest.json` / `literals.json` are the
//! oracle's output on .NET 10.0.14 (see
//! [fixtures/hg-arrival/README.md](../../../fixtures/hg-arrival/README.md)).
//! Every case drives the region's real handler —
//! [`on_complete_movement`](ferroan_region::hg_groups::on_complete_movement),
//! the port of `GroupsServiceHGConnectorModule.OnCompleteMovementToRegion`
//! 162–179 at Pin10 `7dbaf74dd6d4c520d31875b7e37a31fade29323a` — over the
//! transfer module the arriving visitor is a root of, and the canonical line
//! each case produces is compared with the line the oracle recorded from the
//! pin's source. A gate the handler reads wrong, a forwarded message dropped
//! or reordered, or a fetch answered where a gate is closed changes a line and
//! breaks the digest.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::fs;
use std::path::PathBuf;

use ferroan_region::hg_groups::{Arrival, ArrivalCircuit, on_complete_movement, reaches_fetch};
use ferroan_region::instant_message::{GridInstantMessage, MessageTransfer, SceneAgent};
use serde_json::Value;
use sha2::{Digest, Sha256};
use uuid::Uuid;

/// The visitor every case arrives as, and the root the forwarded messages are
/// addressed to: the state a completed move leaves the region in.
const VISITOR: &str = "bbbbbbbb-bbbb-4bbb-8bbb-bbbbbbbbbbbb";

fn fixture(name: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join(format!("../../fixtures/hg-arrival/{name}"))
}

fn uuid_str(text: &str) -> Uuid {
    Uuid::parse_str(text).unwrap_or_else(|_| panic!("uuid {text}"))
}

fn yes_no(value: bool) -> &'static str {
    if value { "yes" } else { "no" }
}

/// One recorded case, read into the handler's input.
struct Case {
    id: String,
    scene_agent: bool,
    npc: bool,
    circuit: Option<ArrivalCircuit>,
    offline_im: bool,
    messaging: bool,
    /// The fetch answer (175): `None` is the interface's null answer, `Some`
    /// the set the service returned — empty for the stock service's answer for
    /// a principal with no rows.
    answer: Option<Vec<GridInstantMessage>>,
}

fn case_of(value: &Value) -> Case {
    let circuit = match value.get("circuit").unwrap() {
        Value::Null => None,
        circuit => Some(ArrivalCircuit {
            agent_id: uuid_str(circuit["agent_id"].as_str().unwrap()),
            teleport_flags: u32::try_from(circuit["teleport_flags"].as_u64().unwrap()).unwrap(),
        }),
    };
    let answer = match value.get("answer").unwrap() {
        Value::Null => None,
        answer => Some(
            answer["messages"]
                .as_array()
                .unwrap()
                .iter()
                .map(|message| {
                    let mut im = GridInstantMessage::new(
                        uuid_str(message["from"].as_str().unwrap()),
                        uuid_str(message["to"].as_str().unwrap()),
                    );
                    im.dialog = u8::try_from(message["dialog"].as_u64().unwrap()).unwrap();
                    im.offline = u8::try_from(message["offline"].as_u64().unwrap()).unwrap();
                    im.message = message["message"].as_str().unwrap().to_owned();
                    im
                })
                .collect(),
        ),
    };
    Case {
        id: value["id"].as_str().unwrap().to_owned(),
        scene_agent: value["scene_agent"].as_bool().unwrap(),
        npc: value["npc"].as_bool().unwrap(),
        circuit,
        offline_im: value["offline_im"].as_bool().unwrap(),
        messaging: value["messaging"].as_bool().unwrap(),
        answer,
    }
}

impl Case {
    fn arrival(&self) -> Arrival<'_> {
        Arrival {
            scene_agent: self.scene_agent,
            npc: self.npc,
            circuit: self.circuit.as_ref(),
            offline_im: self.offline_im,
            messaging: self.messaging,
            messages: self.answer.as_deref(),
        }
    }
}

/// The transfer module the handler forwards through: the visitor is the region's
/// only root, so a message addressed to the visitor delivers to the root and
/// one addressed elsewhere does not. The recorded line keeps every forwarded
/// message's identity and order, not the routing, which is Q331's recording.
fn transfer() -> MessageTransfer {
    MessageTransfer {
        scenes: vec![vec![SceneAgent {
            agent: uuid_str(VISITOR),
            child: false,
            deleted: false,
        }]],
        ..MessageTransfer::default()
    }
}

/// The canonical line the oracle records for one case, rebuilt from the real
/// handler's report. The format is `tools/hg-arrival-oracle/Program.cs`'s
/// `Arrive`; the two must agree word for word.
fn line_of(case: &Case) -> String {
    let arrival = case.arrival();
    let report = on_complete_movement(&arrival, &mut transfer());

    // The handler's own gates, read back so the line carries the same verdict
    // the report does: a wrong gate shows here and in `fetched` at once.
    assert_eq!(report.fetched, reaches_fetch(&arrival), "{}", case.id);

    // The fetch's contract (OfflineIMService.cs 99–117): the pin's service
    // deletes the rows exactly when it returned a set — 104–105 answers before
    // the delete when the store holds nothing — and a closed gate never reaches
    // the fetch, so it never deletes. The real delete is the pin service's,
    // recorded by tools/offlineim-oracle in fixtures/offlineim/service.json.
    let consumed = report.fetched && case.answer.as_ref().is_some_and(|rows| !rows.is_empty());

    let answer_word = match &case.answer {
        None => "null".to_owned(),
        Some(messages) if messages.is_empty() => "empty".to_owned(),
        Some(messages) => format!("set:{}", messages.len()),
    };
    let circuit = match case.circuit {
        Some(ref circuit) => circuit.teleport_flags.to_string(),
        None => "none".to_owned(),
    };

    let mut line = format!(
        "ARRIVAL {} scene={} npc={} circuit={circuit} offline={} messaging={} answer={answer_word} fetched={} consumed={} forwarded={}",
        case.id,
        yes_no(arrival.scene_agent),
        yes_no(arrival.npc),
        yes_no(arrival.offline_im),
        yes_no(arrival.messaging),
        yes_no(report.fetched),
        yes_no(consumed),
        report.forwarded.len(),
    );
    for forwarded in &report.forwarded {
        let im = &forwarded.message;
        line.push_str(&format!(
            " ({},{},{},{},{})",
            im.from_agent_id, im.to_agent_id, im.dialog, im.offline, im.message,
        ));
    }
    line
}

fn cases() -> Vec<Value> {
    serde_json::from_str(&fs::read_to_string(fixture("cases.json")).unwrap()).unwrap()
}

#[test]
fn the_arrival_table_matches_the_dotnet_digest_and_literals() {
    let document = cases();
    let digest_file: Value =
        serde_json::from_str(&fs::read_to_string(fixture("digest.json")).unwrap()).unwrap();
    let literals: Value =
        serde_json::from_str(&fs::read_to_string(fixture("literals.json")).unwrap()).unwrap();

    assert_eq!(digest_file["runtime"], "10.0.14");
    assert_eq!(
        digest_file["pin"],
        "7dbaf74dd6d4c520d31875b7e37a31fade29323a"
    );
    assert_eq!(
        digest_file["module"],
        "Addons/OpenSim.Addons.Groups/Hypergrid/GroupsServiceHGConnectorModule.cs 162-179"
    );
    assert_eq!(
        digest_file["fetch"],
        "Addons/OpenSim.Addons.OfflineIM/Service/OfflineIMService.cs 99-117"
    );
    assert_eq!(digest_file["via_hg_login"], "1073741824");
    assert_eq!(
        digest_file["cases"].as_u64().unwrap() as usize,
        document.len()
    );

    let parsed: Vec<Case> = document.iter().map(case_of).collect();

    // The recorded lines first, so a drift in a case the literals file quotes
    // is named by its id and not by a hash alone.
    let literal_cases = literals["cases"].as_array().unwrap();
    assert!(!literal_cases.is_empty());
    for literal in literal_cases {
        let id = literal["id"].as_str().unwrap();
        let case = parsed
            .iter()
            .find(|row| row.id == id)
            .unwrap_or_else(|| panic!("literal {id} has no case"));
        assert_eq!(line_of(case), literal["line"].as_str().unwrap(), "{id}");
    }

    let mut canonical = String::new();
    for case in &parsed {
        let line = line_of(case);
        canonical.push_str(&line);
        canonical.push('\n');
    }
    let digest = format!("{:x}", Sha256::digest(canonical.as_bytes()));
    assert_eq!(
        digest,
        digest_file["digest"].as_str().unwrap(),
        "the canonical lines of the {} cases",
        parsed.len()
    );
}

/// Every case the row names is in the table, so the digest covers the row's
/// close conditions and not a subset of them: an NPC, a missing circuit, a
/// circuit without `ViaHGLogin`, either module missing, and a null or empty
/// list, beside the arrival that forwards.
#[test]
fn the_table_covers_every_condition_the_row_names() {
    let document = cases();
    let ids: Vec<&str> = document
        .iter()
        .map(|row| row["id"].as_str().unwrap())
        .collect();
    for expected in [
        "open-one",
        "open-two",
        "open-three",
        "npc",
        "no-scene-agent",
        "null-circuit",
        "no-bit",
        "via-login-only",
        "other-bit",
        "bit-and-via-login",
        "all-bits",
        "no-offline-im",
        "no-messaging",
        "open-null-list",
        "open-empty-list",
        "closed-with-set",
        "foreign-recipient",
    ] {
        assert!(ids.contains(&expected), "case {expected} is missing");
    }
    // The forwarded identities are recorded, not a count: the three-message
    // case answers the order, and the foreign-recipient case answers the filter
    // the handler does not make.
    let order = case_of(
        document
            .iter()
            .find(|row| row["id"].as_str().unwrap() == "open-three")
            .unwrap(),
    );
    let report = on_complete_movement(&order.arrival(), &mut transfer());
    assert_eq!(report.forwarded.len(), 3);
    let forwarded: Vec<String> = report
        .forwarded
        .iter()
        .map(|row| row.message.message.clone())
        .collect();
    assert_eq!(forwarded, vec!["alpha", "beta", "gamma"]);

    let foreign = case_of(
        document
            .iter()
            .find(|row| row["id"].as_str().unwrap() == "foreign-recipient")
            .unwrap(),
    );
    let report = on_complete_movement(&foreign.arrival(), &mut transfer());
    assert_eq!(report.forwarded.len(), 1);
    assert_ne!(
        report.forwarded[0].message.to_agent_id,
        uuid_str(VISITOR),
        "the case's message is addressed elsewhere"
    );
}
