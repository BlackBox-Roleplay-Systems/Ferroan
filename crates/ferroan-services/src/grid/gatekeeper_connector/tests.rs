// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

//! The outbound gatekeeper connector's tests (Q37a2a).
//!
//! # What the captures witness
//!
//! `fixtures/hg-baseline/baselines.json` carries the pin's own C# answer to
//! three `link_region` requests per grid of the pair — six request bodies and
//! six replies, recorded from the two grids linking to each other. This module
//! compares all six bodies against [`serialize_call`] over
//! [`link_region_params`] and replays all six replies through [`link_region`].
//!
//! What that witnesses on bytes the pin wrote: the request writer's empty string
//! as `<string></string>` and not the response writer's `<string />` (the third
//! probe of each grid), the seven reads off a `result True` reply (the first
//! probe of each grid), and the `return true` at 158 against a `result False`
//! reply (the second and third probes). The false replies are the strongest of
//! the three: they carry an `external_name` the defaults do not hold, so a port
//! that read the members outside the pin's `if (success)` block fails there and
//! nowhere else.
//!
//! # What no capture witnesses
//!
//! No fixture at this pin carries a `get_region` reply — the harness's
//! gatekeeper probes are the three `link_region` calls and nothing else. So the
//! ten reads [`read_hyperlink_region`] makes are witnessed by hand-built replies
//! whose member set is `HypergridHandlers.GetRegionCore`'s (160–205), read off
//! the pin's source and not off a wire. That is a weaker witness than the six
//! above, and it is stated here rather than replaced by a round trip through
//! [`super::gatekeeper::get_region_reply`], which would prove only that the
//! port's two halves agree with each other and nothing about the pin. Recording
//! one needs the `xmlrpc.dll` oracle under `tools/xmlrpc-oracle`, and is an open
//! point of the item.
//!
//! The reply bound and the production transport are witnessed over a real
//! loopback listener at the end of the file, so the client's redirect policy,
//! the request's headers and body, and the bound's own measurement ride along in
//! the test rather than in a recorder.

use std::collections::VecDeque;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use ferroan_http::{ReplyBody, XmlValue, serialize_call, serialize_reply};
use uuid::Uuid;

use super::*;

/// Grid a's gatekeeper URL, from the fixture's `[Hypergrid] GatekeeperURI` and
/// the `external_name` its three replies carry.
const GATEKEEPER_A: &str = "http://127.0.0.1:9010";
/// Grid b's gatekeeper URL.
const GATEKEEPER_B: &str = "http://127.0.0.1:9013";
/// Grid a's own region, as the recorded reply and the `regions` dump name it.
const REGION_A: &str = "9f2c6a81-3d47-4e59-b862-1c7f0a95e2d4";
/// Grid b's own region.
const REGION_B: &str = "b7d4e2f9-5c18-4a63-9e07-2f8b1d64a3c5";
/// Grid a's map tile, as the recorded `region_image` spells it: the remote
/// grid's HTTP port and the region's UUID without its dashes.
const TILE_A: &str =
    "http://127.0.0.1:9012/index.php?method=regionImage9f2c6a813d474e59b8621c7f0a95e2d4";
const TILE_B: &str =
    "http://127.0.0.1:9015/index.php?method=regionImageb7d4e2f95c184a639e072f8b1d64a3c5";
const HANDLE_A: u64 = 1101710651287552;
const HANDLE_B: u64 = 1103909674543104;

/// The three names the harness sent, per grid, in the fixture's probe order.
const NAMES: [&str; 6] = [
    "Ferroan HG",
    "No Such Region",
    "",
    "Ferroan HG Partner",
    "No Such Region",
    "",
];

/// The ten members `GetRegionCore` writes when it answers a region
/// (`HypergridHandlers.cs` 186–195), over grid b's own recorded row, in the
/// pin's ordinal order.
const REGION_MEMBERS: [(&str, &str); 10] = [
    ("uuid", REGION_B),
    ("x", "257024"),
    ("y", "256000"),
    ("size_x", "256"),
    ("size_y", "256"),
    ("region_name", "Ferroan HG Partner"),
    ("hostname", "127.0.0.1"),
    ("http_port", "9013"),
    ("internal_port", "9014"),
    ("server_uri", "http://127.0.0.1:9013"),
];

fn gatekeeper(grid: usize) -> &'static str {
    if grid == 0 {
        GATEKEEPER_A
    } else {
        GATEKEEPER_B
    }
}

// # The recording sender

/// What one programmed send answers.
enum Answer {
    /// The reply's bytes.
    Reply(Vec<u8>),
    /// A send that could not complete.
    Fail(SendFailure),
}

/// A sender that records the URL and the bytes of every request and answers the
/// programmed replies in order.
///
/// The recording is what the tests read, because the URL is a remote grid's
/// `ServerURI` out of a database row and no unit test can point the connector at
/// anything real.
struct Recording {
    answers: Mutex<VecDeque<Answer>>,
    sent: Mutex<Vec<(String, Vec<u8>)>>,
}

impl Recording {
    fn new(answers: Vec<Answer>) -> Self {
        Self {
            answers: Mutex::new(answers.into()),
            sent: Mutex::new(Vec::new()),
        }
    }

    /// One send, answered with `bytes`.
    fn reply(bytes: Vec<u8>) -> Self {
        Self::new(vec![Answer::Reply(bytes)])
    }

    /// The one request the call made, which is what the URL assertions read.
    fn one(&self) -> (String, Vec<u8>) {
        let sent = self.sent.lock().expect("the recording");
        assert_eq!(sent.len(), 1, "the call made exactly one send");
        sent.first().expect("one send").clone()
    }
}

impl GatekeeperSender for Recording {
    fn send<'a>(
        &'a self,
        url: &'a str,
        body: &'a [u8],
    ) -> ConnectorFuture<'a, Result<Vec<u8>, SendFailure>> {
        Box::pin(async move {
            self.sent
                .lock()
                .expect("the recording")
                .push((url.to_owned(), body.to_vec()));
            match self
                .answers
                .lock()
                .expect("the programmed replies")
                .pop_front()
            {
                Some(Answer::Reply(bytes)) => Ok(bytes),
                Some(Answer::Fail(failure)) => Err(failure),
                None => panic!("the connector made a send no answer was programmed for"),
            }
        })
    }
}

// # The fixture

/// The fixture, which must name the pin this crate builds.
fn fixture() -> serde_json::Value {
    let path = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../fixtures/hg-baseline/baselines.json"
    );
    let value: serde_json::Value =
        serde_json::from_slice(&std::fs::read(path).expect("the fixture"))
            .expect("the fixture is JSON");
    assert_eq!(
        value["pin"].as_str(),
        Some(ferroan_http::REFERENCE_TRANQUILLITY_REVISION),
        "the fixture is recorded at the pin this crate builds"
    );
    assert_eq!(value["suite"].as_str(), Some("hg-baselines"));
    value
}

/// One gatekeeper probe of one grid, as the fixture records it.
fn probe(grid: usize, index: usize) -> serde_json::Value {
    let labels = [
        "link_region known name",
        "link_region unknown name",
        "link_region empty name",
    ];
    let document = fixture();
    let probes = document["grids"][grid]["gatekeeper"]
        .as_array()
        .expect("the grid's probes");
    assert_eq!(
        probes[index]["label"].as_str().expect("a label"),
        labels[index],
        "the fixture's probe order"
    );
    probes[index].clone()
}

/// The fixture's lowercase hex, back to bytes.
fn unhex(text: &str) -> Vec<u8> {
    text.as_bytes()
        .chunks(2)
        .map(|pair| {
            u8::from_str_radix(std::str::from_utf8(pair).expect("a hex pair"), 16).expect("hex")
        })
        .collect()
}

fn request_body(grid: usize, index: usize) -> Vec<u8> {
    unhex(
        probe(grid, index)["body"]
            .as_str()
            .expect("a recorded body"),
    )
}

fn recorded_reply(grid: usize, index: usize) -> Vec<u8> {
    unhex(
        probe(grid, index)["reply"]
            .as_str()
            .expect("a recorded reply"),
    )
}

// # Reply documents

/// The reply document the pin's serializer writes and the fixture's six replies
/// are written in.
const PREAMBLE: &str =
    "<?xml version=\"1.0\" encoding=\"utf-8\"?><methodResponse><params><param><value>";
const EPILOGUE: &str = "</value></param></params></methodResponse>";

/// A `<string>` member value.
fn text(value: &str) -> String {
    format!("<string>{value}</string>")
}

/// A reply whose parameter is a struct carrying `members` as their wire values,
/// in the order given. The value is the inner XML, so a test can write a member
/// of a type the pin's responder never writes and watch the cast throw.
fn reply(members: &[(String, String)]) -> Vec<u8> {
    let mut written = String::from(PREAMBLE);
    written.push_str("<struct>");
    for (name, value) in members {
        written.push_str(&format!(
            "<member><name>{name}</name><value>{value}</value></member>"
        ));
    }
    written.push_str("</struct>");
    written.push_str(EPILOGUE);
    written.into_bytes()
}

/// The same with every member a string, `result` first as the pin's responder
/// writes it.
fn string_reply(result: &str, members: &[(&str, &str)]) -> Vec<u8> {
    let mut all = vec![("result".to_owned(), text(result))];
    all.extend(
        members
            .iter()
            .map(|(name, value)| ((*name).to_owned(), text(value))),
    );
    reply(&all)
}

/// The plain successful `get_region` reply.
fn region_reply() -> Vec<u8> {
    region_reply_with("true", "", "")
}

/// A `get_region` reply over [`REGION_MEMBERS`] with `name`'s member replaced by
/// the inner XML `value`. An empty `name` replaces nothing.
fn region_reply_with(result: &str, name: &str, value: &str) -> Vec<u8> {
    let mut all = vec![("result".to_owned(), text(result))];
    for (key, member) in REGION_MEMBERS {
        if key == name {
            all.push((key.to_owned(), value.to_owned()));
        } else {
            all.push((key.to_owned(), text(member)));
        }
    }
    reply(&all)
}

// # link_region against the recorded bytes

/// The six request bodies the pin's own handler parsed and answered, against
/// what the connector posts for the same six names.
///
/// The recording's `body` is the pair harness's own request echoed at record
/// time — `xtask/src/hg_pair.rs` 460's `link_region_call`, into `xmlrpc_step`'s
/// `("body", json!(hex(request_body.as_bytes())))` at `:896` — and not a capture
/// of the pin's serializer, so what it witnesses is what the harness asked and
/// not what ferroan sends. Four of the six probes carry a name that is not empty
/// and there the two agree byte for byte, the harness's `format!` and the
/// connector's writer having the same shape for a non-empty string; those four
/// are compared as they stand.
///
/// The two empty-name probes are the one place the two no longer agree, and the
/// difference is the slash alone. Q37a2b's finding 4 moved ferroan's request
/// writer onto the spelling the captures carry — `<value><string /></value>`,
/// which sixteen of the twenty-three inbound `link_region` bodies in
/// `fixtures/grid/linker.json` hold — while the harness keeps its own `format!`
/// and closes the element it opened. Both are one element to any XML reader, so
/// the pin boxes them both as `null` (Q36a, recorded at
/// `fixtures/login/request-types.json`'s `empty` case) and the reply each probe
/// recorded does not move with the spelling; what moved is ferroan's wire alone,
/// and `tests/grid_linker_console.rs` compares all twenty-three captured bodies
/// byte for byte rather than against this recording.
///
/// The harness's request is left as it was, so the fixture stays the bytes a
/// `cargo xtask live hg-pair --write` run writes. Editing either recording to
/// the new spelling would also oblige an edit to its cross twin
/// `fixtures/hg-baseline/ngc12-baselines.json`, which
/// `xtask/src/hg_pair.rs`'s `the_committed_cross_fixture_is_the_committed_pair_fixture_plus_trees`
/// holds to be this document plus `trees`, and re-recording either needs a live
/// run and a build of both C# trees.
#[test]
fn the_six_recorded_request_bodies_are_what_the_connector_posts() {
    for grid in 0..2 {
        for index in 0..3 {
            let position = grid * 3 + index;
            let posted = serialize_call(
                LINK_REGION_METHOD,
                &link_region_params(Some(NAMES[position])),
            );
            let recorded = request_body(grid, index);
            let expected = if NAMES[position].is_empty() {
                // The empty member, spelled the way the connector now spells
                // it. A writer that stopped self-closing reddens here and only
                // here, which is what this probe pair was for before the fix.
                String::from_utf8_lossy(&recorded)
                    .replace(
                        "<value><string></string></value>",
                        "<value><string /></value>",
                    )
                    .into_bytes()
            } else {
                recorded
            };
            assert_eq!(
                String::from_utf8_lossy(&posted),
                String::from_utf8_lossy(&expected),
                "grid {grid}'s probe {index} ({:?}): the connector's request and the \
                 recording's are not the same call",
                NAMES[position]
            );
        }
    }
}

/// The known name's recorded reply, read through the connector on both grids:
/// the seven outs as the pin's C# wrote them, and the send to the gatekeeper the
/// linker was given.
#[tokio::test]
async fn the_recorded_successful_reply_fills_the_seven_outs() {
    for (grid, region, handle, tile, name) in [
        (
            0,
            REGION_A,
            HANDLE_A,
            TILE_A,
            "http://127.0.0.1:9010/ Ferroan HG",
        ),
        (
            1,
            REGION_B,
            HANDLE_B,
            TILE_B,
            "http://127.0.0.1:9013/ Ferroan HG Partner",
        ),
    ] {
        let recorder = Recording::reply(recorded_reply(grid, 0));
        let report = link_region(&recorder, gatekeeper(grid), Some(NAMES[grid * 3]))
            .await
            .expect("a recorded reply is a table");
        assert!(report.linked);
        assert_eq!(
            report.link,
            RemoteLink {
                region_id: Uuid::parse_str(region).expect("the fixture's uuid"),
                handle,
                external_name: name.to_owned(),
                image_url: tile.to_owned(),
                reason: String::new(),
                size_x: REGION_SIZE,
                size_y: REGION_SIZE,
            },
            "grid {grid}'s known name"
        );
        assert_eq!(
            recorder.one().0,
            gatekeeper(grid),
            "the send goes to the gatekeeper the linker was given"
        );
    }
}

/// The `result False` replies on both grids. `return true` at 158 sits outside
/// `if (success)`, so the call answers `linked: true` with the seven defaults and
/// an empty `reason`, and the caller's own zero-UUID test (`HypergridLinker.cs`
/// 204 and 366) is what catches it.
#[tokio::test]
async fn a_false_result_still_answers_true_with_the_defaults() {
    for grid in 0..2 {
        for index in [1, 2] {
            let recorder = Recording::reply(recorded_reply(grid, index));
            let report = link_region(&recorder, gatekeeper(grid), Some(NAMES[grid * 3 + index]))
                .await
                .expect("a recorded reply is a table");
            assert!(
                report.linked,
                "grid {grid}'s probe {index}: 158 is outside if (success)"
            );
            assert_eq!(
                report.link,
                RemoteLink::defaults(),
                "grid {grid}'s probe {index}: the defaults stand, and the \
                 recorded external_name the reply carries is not one of them"
            );
        }
    }
}

/// `(Hashtable)response.Value` at 115 sits outside the `try`, so the
/// `InvalidCastException` reaches the connector's caller and neither contact
/// reason ever becomes it.
#[tokio::test]
async fn a_reply_that_is_not_a_table_is_a_refusal_neither_catch_becomes() {
    for (inner, found) in [
        ("<string>x</string>", "System.String"),
        ("<i4>5</i4>", "System.Int32"),
        ("<boolean>1</boolean>", "System.Boolean"),
        ("<double>1.5</double>", "System.Double"),
        ("<nil/>", "null"),
        (
            "<array><data><value><i4>1</i4></value></data></array>",
            "System.Collections.ArrayList",
        ),
    ] {
        let bytes = format!("{PREAMBLE}{inner}{EPILOGUE}").into_bytes();
        let recorder = Recording::reply(bytes);
        let error = link_region(&recorder, GATEKEEPER_A, Some(NAMES[0]))
            .await
            .expect_err("the cast throws and nothing catches it");
        assert_eq!(
            error,
            ConnectorError::NotATable {
                found: found.to_owned()
            },
            "the value {inner} is not a table"
        );
    }
}

/// A reply the XML reader cannot read: the throw `XmlRpcRequest.Send` makes,
/// which the contact catch at 101–106 takes, so the call answers the contact
/// failure with the defaults standing.
#[tokio::test]
async fn an_unreadable_reply_answers_the_contact_failure() {
    for bytes in [
        &b"not xml at all"[..],
        b"<methodResponse></methodResponse>",
        b"",
        b"<methodResponse><params><param><value><nonesuch>x</value></param></params></methodResponse>",
    ] {
        let recorder = Recording::reply(bytes.to_vec());
        let report = link_region(&recorder, GATEKEEPER_A, Some(NAMES[0]))
            .await
            .expect("an unreadable reply is the contact failure");
        assert!(!report.linked);
        assert_eq!(
            report.link,
            RemoteLink {
                reason: CONTACT_FAILED_LINK.to_owned(),
                ..RemoteLink::defaults()
            },
            "the reply {:?}",
            String::from_utf8_lossy(bytes)
        );
    }
}

/// A fault: 108–113 writes the fault's own text into `reason`, which is the one
/// path where the responder's words cross the wire.
#[tokio::test]
async fn a_fault_answers_its_own_text_as_the_reason() {
    let fault = serialize_reply(&ReplyBody::Fault {
        code: -32601,
        message: "Specified method is not supported.".to_owned(),
    });
    let recorder = Recording::reply(fault);
    let report = link_region(&recorder, GATEKEEPER_A, Some(NAMES[0]))
        .await
        .expect("a fault is read, not refused");
    assert!(!report.linked);
    assert_eq!(
        report.link,
        RemoteLink {
            reason: "Specified method is not supported.".to_owned(),
            ..RemoteLink::defaults()
        }
    );
}

/// A send that could not complete: 101–106, the contact failure, the defaults
/// standing and no word from the responder. The bound's refusal lands here too,
/// because .NET's `HttpClient` throws inside the same `try` when a reply passes
/// `MaxResponseContentBufferSize`.
#[tokio::test]
async fn a_send_that_fails_answers_the_contact_failure() {
    for failure in [SendFailure::Transport, SendFailure::ReplyLimit] {
        let recorder = Recording::new(vec![Answer::Fail(failure)]);
        let report = link_region(&recorder, GATEKEEPER_A, Some(NAMES[0]))
            .await
            .expect("a failed send is the contact failure");
        assert!(!report.linked);
        assert_eq!(
            report.link,
            RemoteLink {
                reason: CONTACT_FAILED_LINK.to_owned(),
                ..RemoteLink::defaults()
            }
        );
    }
}

// # The link_region reads, one quirk at a time

/// A throw inside the one `try` at 118–150 abandons the reads after it. The bad
/// `handle` is the pin's own: `Convert.ToUInt64` at 128 throws on a text that is
/// not a plain non-negative integer, and 151–156 catches it into
/// [`PARSE_FAILED_LINK`]. `region_id` was read at 124 before the throw and
/// stands; the four members after it do not.
#[tokio::test]
async fn a_bad_handle_abandons_the_reads_after_it() {
    let recorder = Recording::reply(string_reply(
        "True",
        &[
            ("uuid", REGION_A),
            ("handle", "1101710651287552x"),
            ("region_image", "http://127.0.0.1:9012/tile"),
            ("external_name", "http://127.0.0.1:9010/ Ferroan HG"),
            ("size_x", "512"),
            ("size_y", "512"),
        ],
    ));
    let report = link_region(&recorder, GATEKEEPER_A, Some(NAMES[0]))
        .await
        .expect("a bad handle is the parse failure");
    assert!(!report.linked);
    assert_eq!(
        report.link,
        RemoteLink {
            region_id: Uuid::parse_str(REGION_A).expect("the fixture's uuid"),
            reason: PARSE_FAILED_LINK.to_owned(),
            ..RemoteLink::defaults()
        }
    );
}

/// A member that is not a string throws the same cast: 126's
/// `(string)hash["handle"]` runs before the null test, so an integer member is
/// the parse failure and not a skipped read.
#[tokio::test]
async fn a_member_that_is_not_a_string_is_the_parse_failure() {
    for member in [
        "result",
        "uuid",
        "handle",
        "region_image",
        "external_name",
        "size_x",
    ] {
        let recorder = Recording::reply(reply(&[
            ("result".to_owned(), text("True")),
            (member.to_owned(), "<i4>7</i4>".to_owned()),
            ("size_y".to_owned(), "<i4>9</i4>".to_owned()),
        ]));
        let report = link_region(&recorder, GATEKEEPER_A, Some(NAMES[0]))
            .await
            .expect("a non-string member is the parse failure");
        assert!(!report.linked, "the {member} member threw");
        assert_eq!(report.link.reason, PARSE_FAILED_LINK);
        assert_eq!(
            report.link.size_y, REGION_SIZE,
            "the read after the throwing one never ran"
        );
    }
}

/// A failed `Int32.TryParse` writes its zero, so a bad `size_x` at 143 resets the
/// 256 default from 80 rather than leaving it standing.
#[tokio::test]
async fn a_failed_size_parse_resets_the_default_to_zero() {
    let recorder = Recording::reply(string_reply(
        "True",
        &[("size_x", "not a number"), ("size_y", "512")],
    ));
    let report = link_region(&recorder, GATEKEEPER_A, Some(NAMES[0]))
        .await
        .expect("a bad size is not a throw");
    assert!(report.linked);
    assert_eq!(
        report.link,
        RemoteLink {
            size_x: 0,
            size_y: 512,
            ..RemoteLink::defaults()
        }
    );
}

/// A `uuid` that does not parse leaves the zero standing, which is what
/// `regionID` already holds at 75, so the failed write is not observable.
#[tokio::test]
async fn a_uuid_that_does_not_parse_leaves_the_zero() {
    let recorder = Recording::reply(string_reply(
        "True",
        &[("uuid", "not a uuid"), ("handle", "7")],
    ));
    let report = link_region(&recorder, GATEKEEPER_A, Some(NAMES[0]))
        .await
        .expect("a bad uuid is not a throw");
    assert!(report.linked);
    assert_eq!(report.link.handle, 7);
    assert_eq!(report.link.region_id, Uuid::nil());
}

/// The pin's `UUID.TryParse` (124) strips surrounding ASCII spaces, so a padded
/// `uuid` resolves where Rust's `Uuid::parse_str` refuses and the zero would
/// stand for the linked region's id.
#[tokio::test]
async fn a_space_padded_link_table_uuid_resolves_under_the_pins_rule() {
    let padded = format!(" {REGION_B} ");
    let recorder = Recording::reply(string_reply(
        "True",
        &[("uuid", padded.as_str()), ("handle", "7")],
    ));
    let report = link_region(&recorder, GATEKEEPER_A, Some(NAMES[0]))
        .await
        .expect("a padded uuid is read");
    assert!(report.linked);
    assert_eq!(
        report.link.region_id,
        Uuid::parse_str(REGION_B).expect("the fixture's uuid")
    );
}

/// The same read on the `get_region` reply's `uuid` member (276): a padded value
/// resolves onto the row instead of leaving `region_id` at the zero.
#[tokio::test]
async fn a_space_padded_region_reply_uuid_resolves_under_the_pins_rule() {
    let padded = format!(" {REGION_B} ");
    let recorder = Recording::reply(region_reply_with("true", "uuid", &text(padded.as_str())));
    let answer = get_hyperlink_region(&recorder, GATEKEEPER_B, Uuid::nil(), Uuid::nil(), None)
        .await
        .expect("a padded uuid is read");
    assert_eq!(
        answer.region.map(|region| region.region_id),
        Some(Uuid::parse_str(REGION_B).expect("the fixture's uuid"))
    );
}

/// A nil member is the CLR null the pin's `!= null` tests see, so it is a skipped
/// read and not a cast.
#[tokio::test]
async fn a_nil_member_is_a_skipped_read() {
    let recorder = Recording::reply(reply(&[
        ("result".to_owned(), text("True")),
        ("uuid".to_owned(), "<nil/>".to_owned()),
        ("handle".to_owned(), "<nil/>".to_owned()),
        ("region_image".to_owned(), "<nil/>".to_owned()),
        ("size_x".to_owned(), "<nil/>".to_owned()),
    ]));
    let report = link_region(&recorder, GATEKEEPER_A, Some(NAMES[0]))
        .await
        .expect("nil members are skipped");
    assert!(report.linked);
    assert_eq!(report.link, RemoteLink::defaults());
}

/// A reply with no `result` member at all: `(string)hash["result"]` is the null
/// the cast allows, `Boolean.TryParse` of a null writes the false 120 initialised,
/// and the call still answers true at 158.
#[tokio::test]
async fn an_absent_result_reads_as_false_and_still_answers_true() {
    let recorder = Recording::reply(reply(&[("handle".to_owned(), text("7"))]));
    let report = link_region(&recorder, GATEKEEPER_A, Some(NAMES[0]))
        .await
        .expect("an absent result is a false one");
    assert!(report.linked);
    assert_eq!(report.link, RemoteLink::defaults());
}

/// A member this port does not read. The pin's responder writes seven; a
/// third-party grid may write more, and an unknown member is ignored rather than
/// read.
#[tokio::test]
async fn an_unknown_member_is_ignored() {
    let recorder = Recording::reply(string_reply(
        "True",
        &[("handle", "7"), ("scope_id", REGION_B), ("flags", "524")],
    ));
    let report = link_region(&recorder, GATEKEEPER_A, Some(NAMES[0]))
        .await
        .expect("an unknown member is ignored");
    assert!(report.linked);
    assert_eq!(report.link.handle, 7);
}

// # The get_region parameter table

/// 220–227: `region_uuid` always, `agent_id` with `agent_home_uri` only when the
/// agent is not the zero UUID, and the home URI only when it is not null. The
/// order is the initializer's, which is the order the writer spells.
#[test]
fn the_get_region_table_carries_the_agent_only_when_it_is_not_zero() {
    let region = Uuid::parse_str(REGION_A).expect("the fixture's uuid");
    let agent = Uuid::parse_str(REGION_B).expect("the fixture's uuid");

    let zero = get_region_params(region, Uuid::nil(), Some("http://home/"));
    assert!(zero[0].has("region_uuid"));
    assert!(!zero[0].has("agent_id"), "a zero agent sends none");
    assert!(!zero[0].has("agent_home_uri"));

    let anonymous = get_region_params(region, agent, None);
    assert!(anonymous[0].has("region_uuid"));
    assert!(anonymous[0].has("agent_id"));
    assert!(
        !anonymous[0].has("agent_home_uri"),
        "a null home URI sends none"
    );

    let whole = get_region_params(region, agent, Some("http://home/"));
    for name in ["region_uuid", "agent_id", "agent_home_uri"] {
        assert!(whole[0].has(name), "the {name} member is sent");
    }
    assert_eq!(
        whole[0].member("region_uuid"),
        Some(&XmlValue::Text(region.to_string()))
    );
    assert_eq!(
        whole[0].member("agent_home_uri"),
        Some(&XmlValue::Text("http://home/".to_owned()))
    );

    // The writer orders the members by name and not by the order the pin's
    // initializer writes them in: that is the oracle's ordinal rule, and the
    // fixture's six recorded replies carry it — external_name, handle,
    // region_image, result, size_x, size_y, uuid.
    let body = String::from_utf8_lossy(&serialize_call(GET_REGION_METHOD, &whole)).to_string();
    let positions: Vec<usize> = ["agent_home_uri", "agent_id", "region_uuid"]
        .iter()
        .map(|name| {
            body.find(&format!("<name>{name}</name>"))
                .expect("the member is written")
        })
        .collect();
    assert!(
        positions.windows(2).all(|pair| pair[0] < pair[1]),
        "the members are written in ordinal order: {positions:?}"
    );
}

// # get_region

/// The call names its own method and goes to the gatekeeper the linker was given,
/// and a null reply answers the teleport text the pin's own default at 270
/// carries, or the reply's own `message` member when it has one.
#[tokio::test]
async fn the_null_region_reply_answers_the_teleport_text() {
    let region = Uuid::parse_str(REGION_A).expect("the fixture's uuid");

    let recorder = Recording::reply(string_reply("false", &[]));
    let answer = get_hyperlink_region(&recorder, GATEKEEPER_B, region, Uuid::nil(), None)
        .await
        .expect("a null region is read");
    assert_eq!(
        answer,
        HyperlinkRegion {
            region: None,
            message: Some(NO_DESTINATION.to_owned()),
        }
    );

    let recorder = Recording::reply(string_reply(
        "false",
        &[("message", "Region is not available.")],
    ));
    let answer = get_hyperlink_region(&recorder, GATEKEEPER_B, region, Uuid::nil(), None)
        .await
        .expect("a null region is read");
    assert_eq!(answer.region, None);
    assert_eq!(
        answer.message.as_deref(),
        Some("Region is not available."),
        "the reply's own member outranks the default"
    );

    let (url, body) = recorder.one();
    assert_eq!(url, GATEKEEPER_B);
    assert!(
        String::from_utf8_lossy(&body).starts_with(
            "<?xml version=\"1.0\" encoding=\"utf-8\"?><methodCall><methodName>get_region</methodName>"
        ),
        "the call is the pin's: {}",
        String::from_utf8_lossy(&body)
    );
}

/// A successful reply: the ten reads onto `new GridRegion()` at 274–332 and
/// nothing else. The expected value is the whole struct, so a field the connector
/// assigned that the pin's field initializers would have left standing fails here.
#[tokio::test]
async fn a_successful_reply_rebuilds_the_row() {
    let recorder = Recording::reply(region_reply());
    let answer = get_hyperlink_region(&recorder, GATEKEEPER_B, Uuid::nil(), Uuid::nil(), None)
        .await
        .expect("a full reply is read");
    assert_eq!(
        answer.message, None,
        "a success with no member answers none"
    );
    assert_eq!(
        answer.region,
        Some(GridRegion {
            region_id: Uuid::parse_str(REGION_B).expect("the fixture's uuid"),
            scope_id: Uuid::nil(),
            region_loc_x: 257024,
            region_loc_y: 256000,
            region_size_x: 256,
            region_size_y: 256,
            region_name: Some("Ferroan HG Partner".to_owned()),
            region_flags: None,
            external_host_name: Some("127.0.0.1".to_owned()),
            internal_end_point_port: Some(9014),
            http_port: 9013,
            server_uri: Some("http://127.0.0.1:9013/".to_owned()),
            terrain_image: Uuid::nil(),
            parcel_image: Uuid::nil(),
            access: 0,
            maturity: 0,
            region_secret: Some(String::new()),
            estate_owner: Uuid::nil(),
            token: String::new(),
            viewer_local_address: None,
        }),
        "the member set is GetRegionCore's and the rest are new GridRegion()'s"
    );
}

/// The `message` member outranks the success branch, because 265–270 runs before
/// 272.
#[tokio::test]
async fn the_message_precedence_outranks_the_success_branch() {
    let mut members: Vec<(&str, &str)> = REGION_MEMBERS.to_vec();
    members.push(("message", "gone"));
    let recorder = Recording::reply(string_reply("true", &members));
    let answer = get_hyperlink_region(&recorder, GATEKEEPER_B, Uuid::nil(), Uuid::nil(), None)
        .await
        .expect("a full reply is read");
    assert!(answer.region.is_some());
    assert_eq!(answer.message.as_deref(), Some("gone"));
}

/// 346 answers null before the ten reads run, so a member that would have thrown
/// is not read and does not, and the message stands as the precedence chose.
#[tokio::test]
async fn the_reads_do_not_run_when_the_result_is_false() {
    let recorder = Recording::reply(region_reply_with("false", "hostname", "<i4>7</i4>"));
    let answer = get_hyperlink_region(&recorder, GATEKEEPER_B, Uuid::nil(), Uuid::nil(), None)
        .await
        .expect("the false branch reads nothing");
    assert_eq!(answer.region, None);
    assert_eq!(
        answer.message.as_deref(),
        Some(NO_DESTINATION),
        "the reads never ran, so nothing threw"
    );
}

/// The `server_uri` setter (`IGridService.cs` 162–178) appends the slash unless
/// the value already ends with one. A nil member is a skipped read and leaves the
/// field null, which is what makes `to_key_value_pairs` refuse the row later.
#[tokio::test]
async fn the_server_uri_setter_keeps_what_it_is_given() {
    for (member, stored) in [
        (
            "<string>http://127.0.0.1:9013</string>",
            Some("http://127.0.0.1:9013/"),
        ),
        (
            "<string>http://127.0.0.1:9013/</string>",
            Some("http://127.0.0.1:9013/"),
        ),
        // An empty `<string>` decodes to the CLR null, the rule
        // `request-types.json` and `request-strings.json` record, so this member
        // is a skipped read and the field keeps the null the blank carries.
        ("<string></string>", None),
        ("<nil/>", None),
    ] {
        let recorder = Recording::reply(region_reply_with("true", "server_uri", member));
        let answer = get_hyperlink_region(&recorder, GATEKEEPER_B, Uuid::nil(), Uuid::nil(), None)
            .await
            .expect("a nil member is skipped");
        assert_eq!(
            answer.region.expect("a region").server_uri.as_deref(),
            stored,
            "the member {member}"
        );
    }
}

/// `http_port` is unsigned: `UInt32.TryParse` at 316 answers the probed rule. A
/// leading `+` parses, a negative non-zero magnitude and an overflow answer the
/// zero the blank carried, and `u32::MAX` is the largest value that parses.
#[tokio::test]
async fn the_http_port_is_unsigned() {
    for (given, expected) in [
        ("9013", 9013u32),
        (" 9013 ", 9013),
        ("-1", 0),
        ("+9013", 9013),
        ("4294967295", u32::MAX),
        ("4294967296", 0),
        ("9013x", 0),
        ("", 0),
    ] {
        let recorder = Recording::reply(region_reply_with("true", "http_port", &text(given)));
        let answer = get_hyperlink_region(&recorder, GATEKEEPER_B, Uuid::nil(), Uuid::nil(), None)
            .await
            .expect("a bad port is not a throw");
        assert_eq!(
            answer.region.expect("a region").http_port,
            expected,
            "the member {given:?}"
        );
    }
}

/// The `internal_port` read keeps the port and discards the address, because
/// 320–326 fixes it at `0.0.0.0`. A signed value parses and a bad one writes the
/// zero the blank carried.
#[tokio::test]
async fn the_internal_port_keeps_only_the_port() {
    for (given, expected) in [
        ("9014", Some(9014i32)),
        ("-1", Some(-1)),
        ("-2147483648", Some(i32::MIN)),
        ("2147483648", Some(0)),
        ("not a port", Some(0)),
        // An empty `<string>` is the CLR null, so the read is skipped and the
        // field keeps the null `blank()` carries.
        ("", None),
    ] {
        let recorder = Recording::reply(region_reply_with("true", "internal_port", &text(given)));
        let answer = get_hyperlink_region(&recorder, GATEKEEPER_B, Uuid::nil(), Uuid::nil(), None)
            .await
            .expect("a bad port is not a throw");
        assert_eq!(
            answer.region.expect("a region").internal_end_point_port,
            expected,
            "the member {given:?}"
        );
    }
}

/// The catch at 339–344 overwrites whatever the precedence chose with the parse
/// text and answers null, so the reply's own `message` member does not survive a
/// throw later in the same block.
#[tokio::test]
async fn a_cast_failure_overwrites_the_message() {
    for member in [
        "uuid",
        "x",
        "region_name",
        "hostname",
        "http_port",
        "server_uri",
    ] {
        let mut all = vec![("result".to_owned(), text("true"))];
        all.push(("message".to_owned(), text("gone")));
        for (key, value) in REGION_MEMBERS {
            if key == member {
                all.push((key.to_owned(), "<i4>7</i4>".to_owned()));
            } else {
                all.push((key.to_owned(), text(value)));
            }
        }
        let recorder = Recording::reply(reply(&all));
        let answer = get_hyperlink_region(&recorder, GATEKEEPER_B, Uuid::nil(), Uuid::nil(), None)
            .await
            .expect("a cast failure is the parse failure");
        assert_eq!(answer.region, None, "the {member} member threw");
        assert_eq!(
            answer.message.as_deref(),
            Some(PARSE_FAILED_GET),
            "the catch overwrote the reply's own message for {member}"
        );
    }
}

/// The three paths that answer null with the contact text: a failed send, a fault
/// and an unreadable reply. The reply whose value is not a table is the refusal at
/// 257 and is not a contact text; it has its own test above.
#[tokio::test]
async fn the_get_region_contact_paths_answer_one_text() {
    let region = Uuid::parse_str(REGION_A).expect("the fixture's uuid");
    let fault = serialize_reply(&ReplyBody::Fault {
        code: -32601,
        message: "Specified method is not supported.".to_owned(),
    });
    for answers in [
        vec![Answer::Fail(SendFailure::Transport)],
        vec![Answer::Fail(SendFailure::ReplyLimit)],
        vec![Answer::Reply(fault)],
        vec![Answer::Reply(b"not xml at all".to_vec())],
    ] {
        let recorder = Recording::new(answers);
        let answer = get_hyperlink_region(&recorder, GATEKEEPER_B, region, Uuid::nil(), None)
            .await
            .expect("a contact failure is read");
        assert_eq!(
            answer,
            HyperlinkRegion {
                region: None,
                message: Some(CONTACT_FAILED_GET.to_owned()),
            }
        );
    }
}

/// A non-struct value on the `get_region` side is the same uncaught cast at 257.
#[tokio::test]
async fn a_get_region_reply_that_is_not_a_table_is_a_refusal() {
    let bytes = format!("{PREAMBLE}<string>x</string>{EPILOGUE}").into_bytes();
    let recorder = Recording::reply(bytes);
    let error = get_hyperlink_region(&recorder, GATEKEEPER_B, Uuid::nil(), Uuid::nil(), None)
        .await
        .expect_err("the cast throws and nothing catches it");
    assert_eq!(
        error,
        ConnectorError::NotATable {
            found: "System.String".to_owned()
        }
    );
}

// # The grammar the pin's parsers carry

/// `Int32.TryParse`, `UInt32.TryParse` and `Convert.ToUInt64`: the pin's probed
/// integer grammar — the six whitespaces U+0009 through U+000D and U+0020 at the
/// head, a trailing NUL after the digits and the trailing whitespace again, one
/// optional sign on the signed forms, a `+` or a `-` on zero on the unsigned
/// ones, ASCII digits and nothing else, and the range check that makes an
/// overflow a failure rather than a wrap. The edges are [`crate::dotnet`]'s: the
/// pin's own `PGSQLManager.CreateParameterValue` recorded the twenty spellings
/// of `fixtures/friends/dotnet-parse.json` under `integer_cases` — a trailing
/// NUL answers, the leading one and the NUL-then-space and NUL-then-tab
/// spellings do not, and neither do U+00A0 and U+0085 — and the round-8 probe
/// in `docs/found/Q33d.md` records the refusal of every white-space character
/// outside the six, U+3000 among them, and the unsigned sign rule.
#[test]
fn the_number_grammar_is_the_pins() {
    assert_eq!(try_parse_i32("256"), 256);
    assert_eq!(try_parse_i32(" -256 "), -256);
    assert_eq!(try_parse_i32("+256"), 256);
    assert_eq!(try_parse_i32("2147483647"), i32::MAX);
    assert_eq!(try_parse_i32("-2147483648"), i32::MIN);
    assert_eq!(try_parse_i32("2147483648"), 0, "the overflow is a failure");
    assert_eq!(try_parse_i32("-2147483649"), 0);
    assert_eq!(try_parse_i32("256.0"), 0, "a real is not an integer");
    assert_eq!(try_parse_i32("0x10"), 0);
    assert_eq!(try_parse_i32(""), 0);
    assert_eq!(try_parse_i32("   "), 0);
    assert_eq!(try_parse_i32("1 2"), 0);
    assert_eq!(try_parse_i32("\u{667}\u{665}"), 0, "only ASCII digits");

    // The fixture's own spellings and the probe's: the six whitespaces answer at
    // either end, every white-space character outside them is the pin's refusal,
    // and a NUL answers only at the end, after the digits and the trailing
    // whitespace.
    assert_eq!(try_parse_i32("\t5\n"), 5, "the six whitespaces answer");
    assert_eq!(
        try_parse_i32("\u{3000}5"),
        0,
        "U+3000 is not the pin's white"
    );
    assert_eq!(try_parse_i32("5\u{3000}"), 0);
    assert_eq!(try_parse_i32("\u{a0}5"), 0, "the fixture's nbsp-leading");
    assert_eq!(try_parse_i32("5\u{a0}"), 0, "the fixture's nbsp-trailing");
    assert_eq!(try_parse_i32("5\0"), 5, "the fixture's trailing-nul");
    assert_eq!(try_parse_i32("5 \0"), 5, "the fixture's space-then-nul");
    assert_eq!(try_parse_i32("5\0\0"), 5, "the fixture's double-nul");
    assert_eq!(try_parse_i32("5\0 "), 0, "the fixture's nul-then-space");
    assert_eq!(try_parse_i32("5\0\t"), 0, "the fixture's nul-then-tab");
    assert_eq!(try_parse_i32("\u{0}5"), 0, "the fixture's leading-nul");

    assert_eq!(try_parse_u32("4294967295"), u32::MAX);
    assert_eq!(
        try_parse_u32("-1"),
        0,
        "a negative magnitude is the failure"
    );
    assert_eq!(
        try_parse_u32("+1"),
        1,
        "the unsigned forms take a leading +"
    );
    assert_eq!(try_parse_u32("-0"), 0, "and a - on a value of zero");
    assert_eq!(try_parse_u32("4294967296"), 0);
    assert_eq!(try_parse_u32("\u{3000}5"), 0);
    assert_eq!(try_parse_u32("5\0"), 5);
    assert_eq!(try_parse_u32("5\0 "), 0);

    assert_eq!(
        try_parse_u64("1101710651287552"),
        Some(1101710651287552),
        "the recorded handle"
    );
    assert_eq!(try_parse_u64("0"), Some(0));
    assert_eq!(try_parse_u64("-1"), None, "Convert.ToUInt64 throws");
    assert_eq!(try_parse_u64("-0"), Some(0), "the - on zero answers");
    assert_eq!(try_parse_u64("1.5"), None);
    assert_eq!(try_parse_u64(""), None);
    assert_eq!(try_parse_u64("18446744073709551615"), Some(u64::MAX));
    assert_eq!(try_parse_u64("18446744073709551616"), None);
    assert_eq!(try_parse_u64("8\0"), Some(8), "the probe's trailing NUL");
    assert_eq!(try_parse_u64("8\0 "), None, "the probe's nul-then-space");
    assert_eq!(try_parse_u64("\u{3000}8"), None, "the probe's U+3000");
}

/// `Boolean.TryParse` of the text the pin's own responder writes: the capitalised
/// pair from `Boolean.ToString` and the lowercase pair `GetRegionCore` writes at
/// 181 and 185. Anything else is false, and the probed rule's edges parse: NUL
/// and every `White_Space` character trim from both ends in any interleaving,
/// the round-8 probe in `docs/found/Q33d.md` — while U+200B and U+FEFF are
/// neither white nor NUL and an interior NUL or space survives the trim, so
/// each of those is the pin's refusal.
#[test]
fn the_boolean_grammar_is_the_pins() {
    for parsed in [
        "True",
        "true",
        "TRUE",
        " true ",
        "tRuE",
        "\0True",
        "True\0",
        "True \0",
        "True\u{a0}",
    ] {
        assert!(dotnet_bool_parse(parsed), "{parsed:?} parses as true");
    }
    for refused in [
        "False",
        "false",
        "",
        "   ",
        "yes",
        "1",
        "Tru",
        "T\0rue",
        "\u{200b}True",
        "True x",
    ] {
        assert!(!dotnet_bool_parse(refused), "{refused:?} does not");
    }
}

/// The bound and the id `docs/LIMITS.md`'s row names are the same pair, so neither
/// can be dropped without the other, and the three reproduced pin values are the
/// pin's own.
#[test]
fn the_bounds_and_the_pin_values_are_the_ones_the_docs_name() {
    assert_eq!(HYPERGRID_REPLY_CAP, 64 * 1024);
    assert_eq!(ferroan_diag::HYPERGRID_REPLY_BYTES, "hypergrid.reply-bytes");
    assert_eq!(HYPERGRID_REDIRECTS, 10, "WebUtil.cs 214");
    assert_eq!(
        HYPERGRID_CALL_TIMEOUT,
        Duration::from_secs(10),
        "WebUtil.cs 297"
    );
    assert_eq!(LINK_REGION_METHOD, "link_region", "93");
    assert_eq!(GET_REGION_METHOD, "get_region", "235");
    assert_eq!(CONTACT_FAILED_LINK, "Error contacting remote server");
    assert_eq!(CONTACT_FAILED_GET, "Error contacting grid.");
    assert_eq!(PARSE_FAILED_LINK, "Error parsing return arguments");
    assert_eq!(PARSE_FAILED_GET, "Error parsing response from grid.");
    assert_eq!(
        NO_DESTINATION,
        "The teleport destination could not be found."
    );
}

/// `map_image` is the pin's placeholder and not the zero, which the `regions`
/// dump's own fold distinguishes: `hg_pair.rs`'s `DUMP_SQL` names the sentinel
/// separately from `zero` and from any other UUID.
#[test]
fn the_map_image_is_the_pins_placeholder() {
    assert_eq!(
        map_image().to_string(),
        HG_MAP_IMAGE,
        "the literal 49 writes"
    );
    assert_ne!(map_image(), Uuid::nil());
}

// # The production transport, over a real listener

/// What the loopback gatekeeper was asked for.
#[derive(Clone)]
struct Requested {
    path: String,
    head: String,
    body: Vec<u8>,
}

/// The request's `Content-Length`, or zero when the head does not carry one.
fn content_length(head: &str) -> usize {
    let lower = head.to_ascii_lowercase();
    let Some(index) = lower.find("content-length:") else {
        return 0;
    };
    lower[index + "content-length:".len()..]
        .split_whitespace()
        .next()
        .and_then(|value| value.parse::<usize>().ok())
        .unwrap_or(0)
}

/// A loopback gatekeeper that records the request's path, head and body and
/// answers `reply`, or a body one byte past [`HYPERGRID_REPLY_CAP`] on `/big`.
/// The task is aborted when the test ends, so nothing is left listening behind
/// it.
async fn listener(
    reply: Vec<u8>,
) -> (u16, Arc<Mutex<Vec<Requested>>>, tokio::task::JoinHandle<()>) {
    let recorded: Arc<Mutex<Vec<Requested>>> = Arc::new(Mutex::new(Vec::new()));
    let sink = Arc::clone(&recorded);
    let socket = tokio::net::TcpListener::bind("127.0.0.1:0")
        .await
        .expect("the loopback listener");
    let port = socket.local_addr().expect("its address").port();
    let handle = tokio::spawn(async move {
        loop {
            let Ok((mut stream, _)) = socket.accept().await else {
                return;
            };
            // The head and the body come out of one buffer, because a client
            // that coalesces them into a single segment would otherwise leave a
            // second read waiting for bytes that already arrived, and the call
            // would end at its deadline rather than at the bound under test.
            let mut raw = Vec::new();
            let mut buffer = [0u8; 1024];
            loop {
                let done = match raw.windows(4).position(|window| window == b"\r\n\r\n") {
                    // The head is whole: read the body its length names.
                    Some(end) => {
                        raw.len() >= end + 4 + content_length(&String::from_utf8_lossy(&raw[..end]))
                    }
                    // No head yet: keep reading, and stop at the cap rather
                    // than at a client that never finishes.
                    None => raw.len() > 8192,
                };
                if done {
                    break;
                }
                match tokio::io::AsyncReadExt::read(&mut stream, &mut buffer).await {
                    Ok(0) | Err(_) => break,
                    Ok(n) => raw.extend_from_slice(&buffer[..n]),
                }
            }
            let head_end = raw
                .windows(4)
                .position(|window| window == b"\r\n\r\n")
                .unwrap_or(raw.len());
            let wanted = content_length(&String::from_utf8_lossy(&raw[..head_end]));
            let start = (head_end + 4).min(raw.len());
            let stop = (start + wanted).min(raw.len());
            let request = String::from_utf8_lossy(&raw[..head_end]).to_string();
            let lower = request.to_ascii_lowercase();
            let path = request
                .lines()
                .next()
                .and_then(|line| line.split_whitespace().nth(1))
                .unwrap_or_default()
                .to_owned();
            sink.lock().expect("the recording").push(Requested {
                path,
                head: request,
                body: raw[start..stop].to_vec(),
            });
            let answered: Vec<u8> = if lower.contains("/big") {
                vec![b'x'; HYPERGRID_REPLY_CAP + 1]
            } else {
                reply.clone()
            };
            let mut response = format!(
                "HTTP/1.1 200 OK\r\nContent-Type: text/xml\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                answered.len()
            )
            .into_bytes();
            response.extend_from_slice(&answered);
            let _ = tokio::io::AsyncWriteExt::write_all(&mut stream, &response).await;
            let _ = tokio::io::AsyncWriteExt::shutdown(&mut stream).await;
        }
    });
    (port, recorded, handle)
}

/// The whole path: [`connector_http`]'s client, a real socket, the request the
/// connector builds and the reply it reads. The posted bytes are grid a's
/// recorded `link_region` body, so what the production transport puts on the wire
/// is the body the pin's own handler parsed and answered.
#[tokio::test]
async fn the_connector_posts_the_recorded_body_over_a_real_socket() {
    let (port, recorded, handle) = listener(recorded_reply(0, 0)).await;
    let url = format!("http://127.0.0.1:{port}/");
    let http = connector_http().expect("the connector's client");
    let report = link_region(&http, &url, Some(NAMES[0]))
        .await
        .expect("a table reply");
    handle.abort();

    assert!(report.linked);
    assert_eq!(report.link.handle, HANDLE_A);
    assert_eq!(report.link.region_id.to_string(), REGION_A);

    let sent = recorded.lock().expect("the recording").clone();
    assert_eq!(sent.len(), 1, "one request per call");
    assert_eq!(sent[0].path, "/");
    assert_eq!(
        sent[0].body,
        request_body(0, 0),
        "the recorded request body"
    );
    assert!(
        sent[0]
            .head
            .to_ascii_lowercase()
            .contains("content-type: text/xml"),
        "the head the pin's handler reads: {}",
        sent[0].head
    );
}

/// The bound, measured over the bytes a listener streams and not over a count: one
/// byte past [`HYPERGRID_REPLY_CAP`] is the refusal, and the reply under it reads.
#[tokio::test]
async fn a_reply_past_the_bound_refuses_and_one_under_it_reads() {
    let (port, _recorded, handle) = listener(recorded_reply(0, 0)).await;
    let http = connector_http().expect("the connector's client");
    let over = format!("http://127.0.0.1:{port}/big");
    let under = format!("http://127.0.0.1:{port}/");
    assert_eq!(
        send(&http, &over, b"<methodCall/>").await,
        Err(SendFailure::ReplyLimit)
    );
    assert_eq!(
        send(&http, &under, b"<methodCall/>").await,
        Ok(recorded_reply(0, 0))
    );
    handle.abort();
}

/// A gatekeeper that answers a status the pin's `EnsureSuccessStatusCode`
/// refuses: the contact failure, and no body read.
#[tokio::test]
async fn a_failure_status_answers_the_contact_failure() {
    let socket = tokio::net::TcpListener::bind("127.0.0.1:0")
        .await
        .expect("the loopback listener");
    let port = socket.local_addr().expect("its address").port();
    let handle = tokio::spawn(async move {
        for _ in 0..2 {
            let Ok((mut stream, _)) = socket.accept().await else {
                return;
            };
            // The whole request is read before the answer goes out. A server
            // that answers and closes without reading it leaves the client's
            // post reset, so the call ends at the transport and never reaches
            // the status this test is about.
            let mut raw = Vec::new();
            let mut buffer = [0u8; 1024];
            loop {
                let done = match raw.windows(4).position(|window| window == b"\r\n\r\n") {
                    Some(end) => {
                        raw.len() >= end + 4 + content_length(&String::from_utf8_lossy(&raw[..end]))
                    }
                    None => raw.len() > 8192,
                };
                if done {
                    break;
                }
                match tokio::io::AsyncReadExt::read(&mut stream, &mut buffer).await {
                    Ok(0) | Err(_) => break,
                    Ok(n) => raw.extend_from_slice(&buffer[..n]),
                }
            }
            let body = b"no".to_vec();
            let mut response = format!(
                "HTTP/1.1 500 Internal Server Error\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                body.len()
            )
            .into_bytes();
            response.extend_from_slice(&body);
            let _ = tokio::io::AsyncWriteExt::write_all(&mut stream, &response).await;
            let _ = tokio::io::AsyncWriteExt::shutdown(&mut stream).await;
        }
    });
    let http = connector_http().expect("the connector's client");
    let url = format!("http://127.0.0.1:{port}/");
    assert_eq!(
        send(&http, &url, b"<methodCall/>").await,
        Err(SendFailure::Transport)
    );
    let report = link_region(&http, &url, Some(NAMES[0]))
        .await
        .expect("a contact failure");
    assert!(!report.linked);
    assert_eq!(
        report.link,
        RemoteLink {
            reason: CONTACT_FAILED_LINK.to_owned(),
            ..RemoteLink::defaults()
        }
    );
    handle.abort();
}
