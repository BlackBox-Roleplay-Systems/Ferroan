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
//! each case produces is compared with the line the oracle transcribed from the
//! pin's source — a transcription, not a pin recording (D261). A gate the handler reads wrong, a forwarded message dropped
//! or reordered, or a fetch answered where a gate is closed changes a line and
//! breaks the digest. The last test reads the fetch's half of that contract off
//! the compiled pin's own recording
//! ([fixtures/offlineim/service.json](../../../fixtures/offlineim/README.md)),
//! so the `consumed` column states a rule the pin's service was observed doing.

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

    // The report's flag against the gate it is set from, which is a coupling
    // check and not a verdict check: `on_complete_movement` sets `fetched`
    // from this same call, so no input makes the two disagree and a mutated
    // gate moves both sides together. What a mutated gate breaks is the
    // recording the digest test below compares against, and the oracle writes
    // that recording, not this file: `literals.json` quotes eight of the
    // seventeen cases' whole canonical line, its `fetched=` word included,
    // matched by case id, and `digest.json` holds a SHA-256 over all
    // seventeen.
    // Measured on 16 December 2026 by inverting the NPC gate in
    // `reaches_fetch`: 2 of the target's three tests went red, the first at
    // `:225` with the case id in its message (`open-two`). The file was
    // reverted to its committed blob and touched, so the green after it is
    // not the mutated object reused.
    // What the assertion does catch is a report whose `fetched` stops coming
    // from the gate at all.
    assert_eq!(report.fetched, reaches_fetch(&arrival), "{}", case.id);

    // The fetch's contract (OfflineIMService.cs 99–117): the pin's service
    // deletes the rows exactly when it returned a set — 104–105 answers before
    // the delete when the store holds nothing — and a closed gate never reaches
    // the fetch, so it never deletes. The real delete is the pin service's,
    // recorded by tools/offlineim-oracle in fixtures/offlineim/service.json and
    // read back off that recording by
    // `the_consumed_column_states_the_pins_observed_delete` below, so the
    // column states an observed contract and not a rule this file invents.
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

/// The compiled pin's offline-IM recording at the same pin. It is
/// `tools/offlineim-oracle`'s run of the pin's `OfflineIMService` over SQLite,
/// and it stores and consumes rows for the same principal the arrival table
/// forwards for, so the `consumed` column states a contract this file's own
/// test reads off the pin's service instead of restating.
fn offlineim_recording() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../fixtures/offlineim/service.json")
}

/// One step of the recording, found by its label.
fn step<'a>(steps: &'a [Value], label: &str) -> &'a Value {
    steps
        .iter()
        .find(|row| row["label"].as_str() == Some(label))
        .unwrap_or_else(|| panic!("the recording has no {label} step"))
}

/// A step's `reply`, which the recording stores as the hex of the reply's UTF-8
/// bytes.
fn reply_of(entry: &Value) -> String {
    let label = entry["label"].as_str().unwrap_or("a step");
    let text = entry["reply"]
        .as_str()
        .unwrap_or_else(|| panic!("{label} has no reply"));
    assert!(text.len().is_multiple_of(2), "{label}: odd hex length");
    let bytes: Vec<u8> = text
        .as_bytes()
        .chunks(2)
        .map(|pair| u8::from_str_radix(std::str::from_utf8(pair).unwrap(), 16).unwrap())
        .collect();
    String::from_utf8(bytes).unwrap_or_else(|error| panic!("{label}: {error}"))
}

/// What `OfflineIMService.GetMessages` answers when the store holds nothing for
/// the principal: the empty list, with no rows to delete (104–105).
const EMPTY_ANSWER: &str =
    "<?xml version=\"1.0\"?><ServerResponse><RESULT type=\"List\" /></ServerResponse>";

/// The `consumed` column is the fetch's contract projected through the gate, and
/// the contract is the pin's: `GetMessages` reads the rows and then deletes them
/// (`OfflineIMService.cs` 107–117), and answers before the delete when the store
/// holds nothing (104–105). This test reads both halves off the compiled pin's
/// recording, so a rule the column states that the service does not do fails
/// here, and a handler that fetched where a gate is closed would consume the
/// stored set the recording shows still being there.
#[test]
fn the_consumed_column_states_the_pins_observed_delete() {
    let document: Value =
        serde_json::from_str(&fs::read_to_string(offlineim_recording()).unwrap()).unwrap();
    assert_eq!(
        document["pin"].as_str().unwrap(),
        "7dbaf74dd6d4c520d31875b7e37a31fade29323a",
        "the recording the column cites is the pin's"
    );
    assert_eq!(document["realm"].as_str().unwrap(), "im_offline");
    let steps = document["steps"].as_array().unwrap();

    // The recording's principal is the arrival table's visitor, so the two
    // recordings are about the same agent, and the store holds rows for it
    // before the get: the count step says how many, and the assertions below
    // read the recording's own numbers rather than pinning this run's.
    let held = step(steps, "count recipient at cap");
    assert_eq!(held["principal"].as_str().unwrap(), VISITOR);
    let held_rows = held["count"].as_u64().unwrap();
    assert!(
        held_rows > 0,
        "the recording stores nothing for the visitor"
    );

    // The get the recording makes before any store answers the empty list, and
    // it precedes the first store: nothing was consumed when there was nothing
    // to consume.
    let first_store = steps
        .iter()
        .position(|row| {
            row["body"]
                .as_str()
                .is_some_and(|body| body.starts_with("METHOD=STORE"))
        })
        .unwrap_or_else(|| panic!("the recording stores nothing"));
    let before = steps
        .iter()
        .position(|row| row["label"].as_str() == Some("get empty"))
        .unwrap_or_else(|| panic!("the recording has no get empty step"));
    assert!(
        before < first_store,
        "the empty get must precede the stores"
    );
    assert_eq!(reply_of(step(steps, "get empty")), EMPTY_ANSWER);

    // The get that answers a set: its reply carries one element per row the
    // store held for the principal, and the rows it left behind hold none for
    // the visitor, so the delete ran inside the get. That is what `consumed=yes`
    // on an open gate over a set states.
    let served = step(steps, "get after stores");
    assert_eq!(
        served["body"].as_str().unwrap(),
        format!("METHOD=GET&PrincipalID={VISITOR}")
    );
    let answer = reply_of(served);
    assert!(answer.contains("<im-"), "the get answered a set: {answer}");
    assert_eq!(
        answer.matches("<im-").count(),
        usize::try_from(held_rows).unwrap(),
        "the get answered every row the store held for the principal"
    );
    let left = served["rows"].as_array().unwrap();
    assert!(
        !left
            .iter()
            .any(|row| row["principal"].as_str().unwrap() == VISITOR),
        "the visitor's rows are gone after the get: {left:?}"
    );

    // The same get again answers the empty list: the second fetch consumes
    // nothing, which is the pin's answer for a principal whose rows are gone.
    let again = step(steps, "get after delivery");
    assert_eq!(
        again["body"].as_str().unwrap(),
        served["body"].as_str().unwrap(),
        "the second get is for the same principal"
    );
    assert_eq!(reply_of(again), EMPTY_ANSWER);
}
