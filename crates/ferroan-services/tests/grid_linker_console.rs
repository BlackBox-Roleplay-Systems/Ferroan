// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

//! Replay the pinned `HypergridLinker` operator surface.
//!
//! `cargo xtask grid linker-generate` runs the pinned `HypergridLinker`'s five
//! console registrations, every `link-region` and `unlink-region` argument form
//! and the XML link files against a stub gatekeeper on loopback, and records what
//! the pin's own console wrote, what the stub received and what the store held
//! afterwards into `fixtures/grid/linker.json`. These tests drive the Rust port
//! over the same 92 steps and compare against that capture — not against anything
//! the Rust side produces on its own. The store is the one the pin's run used,
//! the configuration is the recording's own `[section, key, value]` triples, the
//! gatekeeper is a double that answers the way `tools/grid-oracle/LinkerMode.cs`'s
//! `StubGatekeeper` answers, and every console line, every request body and every
//! hyperlink row is the recorded one.
//!
//! # What the replay witnesses
//!
//! - the five `AddCommand` registrations and the four commands `CommandConsole`
//!   collapses them to, the help XML rebuilt from the recorded fields and compared
//!   with `HYPERGRID_COMMANDS`;
//! - the seven seeded rows through the store and the answer the store gave;
//! - the 56 console steps: the lines each handler wrote, in order, and for the 21
//!   steps that carry `requests`, the 23 bodies the stub received, byte for byte;
//! - the eight probes: the store's hyperlink rows in order, field for field;
//! - the 20 link files, written to the temp directory the recording's `@temp@@`
//!   token stood for and read back by the console step that follows.
//!
//! # What it does not witness, and why
//!
//! The 20 `nini` steps are skipped structurally. Their `configs` and `read`
//! objects are what Nini's `XmlConfigSource` answered for each section, and the
//! port reaches that grammar through `crate::library`, whose link-file walk
//! (`hypergrid_console`'s `parse_link_file`) is private to the crate; an
//! integration test cannot call it, and this file does not reach into private code
//! to do so. Three of the twenty — the section with no name, the repeated key and
//! the document type declaration — record a `threw` in place of a reading, and
//! those three are skipped for the same reason. What is compared instead is the
//! delegation the skip rests on: every `nini` step is asserted to be followed
//! immediately by a `console` step whose `cmd[1]` is exactly the `@temp@@/<file>`
//! path this step wrote, and every console step naming a link file is asserted to
//! have one written for it. A break in that invariant reddens the test. The parser
//! itself is covered by
//! `crates/ferroan-services/src/grid/hypergrid_console/tests.rs`.
//!
//! The five console steps carrying `threw` are compared by their empty output
//! alone. The port logs instead of throwing, so the lines written before a throw
//! are nothing and the recording's `outputs: []` is what both sides answer; but the
//! exception's type and message are .NET's, and the helper that reproduces them
//! (`crate::dotnet::convert_i32`) sits behind a private module — `grid/mod.rs`
//! re-exports six `parse_*` names from it and no conversion — so this file asserts
//! the silence and says so rather than restating a message it cannot reach. Four of
//! the five also carry no `requests`, which is compared and witnesses that the
//! refusal happened before the gatekeeper was dialled. The fifth is the divergence
//! named at the foot of this document.
//!
//! One test holds the whole replay, because the store is `NullRegionData::shared()`
//! and `PROCESS_REGIONS` is a process-wide `OnceLock`: a second test in this file
//! would read the first one's rows. A `local()` instance would not do either —
//! `get_flagged` on one answers `RegionStoreError::NoNullInstance`
//! (`regions/mod.rs` 1059–1063) unless a process instance stands beside it, and
//! `HandleShow` 523 asks the store directly, so every `show hyperlinks` step would
//! answer nothing.
//!
//! # Three differences between the capture and the port
//!
//! All three are asserted rather than absorbed, each with its own count at the
//! foot of the test, and none is fixed here by editing the crate that produces the
//! bytes.
//!
//! 1. **A null `region_name` becomes an empty one.** Steps 13 and 19 — `link-region`
//!    with a URL or a `host:port` address and no region name — record
//!    `<member><name>region_name</name><value /></member>`, the C# `null` the pin's
//!    `RunLinkRegionCommand` 570–571 leaves in `remoteName`. The port carries the
//!    empty string for that null on purpose, the reason documented at
//!    `hypergrid_console.rs` 417–427, so its body carries the empty member instead.
//!    The substitution is allowed at exactly those two steps and fails loudly,
//!    naming the step, at any other.
//! 2. **An empty `region_name` is spelled differently.** Every other empty name —
//!    the deprecated four-word form and all 15 link-file sections — records
//!    `<value><string /></value>`, the pin's request writer self-closing an empty
//!    string the way its response writer does. `ferroan_http::serialize_call` takes
//!    the empty string as text and its request writer spells it
//!    `<string></string>`, so all 16 of those bodies differ in that one member and
//!    nowhere else. This is the same member as the first difference and a different
//!    cause: the port sends one spelling for both, and the capture carries two.
//! 3. **`show hyperlinks` over a malformed `flags` cell answers instead of
//!    throwing.** Step 92, the recording's last, records `KeyNotFoundException` and
//!    no line: the pin's `GetHyperlinks` converts every row's `flags` cell and the
//!    two rows seeded immediately before it — steps 88 and 89, one carrying no
//!    `flags` cell, one carrying `abc` — take the whole scan with them. The Rust
//!    store's five flag lists read a missing or unparseable cell as the column
//!    default instead (D161, `regions/mod.rs` 1085–1097), so the read succeeds, the
//!    handler writes its table, and the rows it writes are the ones step 87's probe
//!    recorded with neither malformed row among them. That is what this step
//!    asserts, against the header bytes and the row set the capture carries.
//!
//! The step counts below are the recording's own, asserted rather than assumed: a
//! regenerated recording reddens this file until the replay covers whatever it
//! gained, which is the point of counting.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::collections::BTreeMap;
use std::net::TcpListener;
use std::path::Path;
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::Mutex;

use ferroan_config::Config;
use ferroan_http::{ReplyBody, XmlValue, parse_call, serialize_reply};
use ferroan_services::grid::ConnectorFuture;
use ferroan_services::grid::GatekeeperSender;
use ferroan_services::grid::HYPERGRID_COMMANDS;
use ferroan_services::grid::HypergridCommand;
use ferroan_services::grid::HypergridConsole;
use ferroan_services::grid::HypergridLinker;
use ferroan_services::grid::SendFailure;
use ferroan_services::regions::NullRegionData;
use ferroan_services::regions::RegionData;
use ferroan_services::regions::RegionStore;
use ferroan_testkit::TempDir;
use serde_json::Value;
use uuid::Uuid;

/// The suite name the recording carries.
const SUITE: &str = "grid-linker";

/// The name the stub answers a nil UUID for (`StubGatekeeper.NilUuidName`).
const NIL_UUID_NAME: &str = "Nil UUID Probe";

/// The name the stub answers a fault for (`StubGatekeeper.FaultName`).
const FAULT_NAME: &str = "Fault Probe";

/// The fault's code and text (`StubGatekeeper.HandleRequest`).
const FAULT_CODE: i32 = -32603;
const FAULT_MESSAGE: &str = "Stub refuses this name";

/// The recorded member for the C# `null` `remoteName` at steps 13 and 19.
const RECORDED_NULL_MEMBER: &str = "<member><name>region_name</name><value /></member>";

/// The recorded member for the `string.Empty` the deprecated four-word form and
/// every link-file section send.
const RECORDED_EMPTY_MEMBER: &str =
    "<member><name>region_name</name><value><string /></value></member>";

/// The member the port writes for both of those: `serialize_call` takes the empty
/// string as text, and `xmlrpc.rs`'s request writer spells an empty string
/// `<string></string>` rather than self-closing it.
const PORT_EMPTY_MEMBER: &str =
    "<member><name>region_name</name><value><string></string></value></member>";

/// The steps whose recorded body carries the null member: `link-region` with a URL
/// or a `host:port` address and no region name. Numbered as the recording numbers
/// them, counting from one, which is how every sentence in this file counts; the
/// loop below converts to the array index it walks with.
const NULL_NAME_STEPS: [usize; 2] = [13, 19];

/// The steps this replay was written against, one count per kind: the one
/// registrations step, the seven seeds, the console commands, the probes and the
/// link files.
const STEP_COUNTS: [usize; 5] = [1, 7, 56, 8, 20];

/// The number of steps the fixture carries.
const STEP_TOTAL: usize = 92;

fn fixture(file: &str) -> Value {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../fixtures/grid")
        .join(file);
    let value: Value = serde_json::from_slice(&std::fs::read(&path).unwrap()).unwrap();
    assert_eq!(value["pin"], ferroan_http::REFERENCE_TRANQUILLITY_REVISION);
    assert_eq!(value["suite"].as_str(), Some(SUITE));
    value
}

fn unhex(text: &str) -> Vec<u8> {
    text.as_bytes()
        .chunks(2)
        .map(|pair| {
            u8::from_str_radix(std::str::from_utf8(pair).expect("hex"), 16).expect("a hex pair")
        })
        .collect()
}

/// Two recorded objects compared key by key. `serde_json`'s map keeps insertion
/// order in this build, so a whole-object comparison would also be comparing the
/// order the two writers happened to emit their keys in.
fn same_object(left: &Value, right: &Value, what: &str) {
    let left = left
        .as_object()
        .unwrap_or_else(|| panic!("{what}: {left} is not an object"));
    let right = right
        .as_object()
        .unwrap_or_else(|| panic!("{what}: {right} is not an object"));
    assert_eq!(
        left.len(),
        right.len(),
        "{what}: the two objects carry {} and {} keys",
        left.len(),
        right.len()
    );
    for (key, value) in left {
        assert_eq!(
            Some(value),
            right.get(key),
            "{what}: the key {key:?} carries {value:?} on one side"
        );
    }
}

/// The two tokens the recording scrubbed the run's own port and temp directory out
/// of every string it kept.
struct Tokens {
    port: String,
    temp: String,
    port_token: String,
    temp_token: String,
}

impl Tokens {
    /// Put the run's own port and temp directory back where the recording left a
    /// token.
    fn put(&self, text: &str) -> String {
        text.replace(self.port_token.as_str(), self.port.as_str())
            .replace(self.temp_token.as_str(), self.temp.as_str())
    }
}

/// One count per shape the replay met, so the totals at the foot of the test say
/// what was compared rather than how many lines ran.
#[derive(Default)]
struct Tally {
    registrations: usize,
    seeds: usize,
    console: usize,
    probes: usize,
    nini: usize,
    nini_throws: usize,
    output_lines: usize,
    threw_steps: usize,
    silent_throws: usize,
    malformed_flags_shows: usize,
    probe_rows: usize,
    link_files_written: usize,
    link_file_delegations: usize,
    link_file_steps: usize,
    bodies_exact: usize,
    bodies_null_name: usize,
    bodies_empty_name: usize,
}

/// The three header lines a populated `show hyperlinks` writes, taken from the one
/// recorded step of that kind that answered a table, so the malformed-`flags` step's
/// table is compared against bytes the capture carries rather than against a rule
/// this file restates.
fn recorded_show_header(fixture: &Value) -> Vec<String> {
    let mut found = Vec::new();
    for step in fixture["steps"].as_array().unwrap() {
        let Some(outputs) = step.get("outputs").and_then(|list| list.as_array()) else {
            continue;
        };
        if step["kind"].as_str() != Some("console") || outputs.len() <= 3 {
            continue;
        }
        let Some(cmd) = step["cmd"].as_array() else {
            continue;
        };
        if cmd.len() != 2
            || cmd[0].as_str() != Some("show")
            || cmd[1].as_str() != Some("hyperlinks")
            || outputs[0].as_str() != Some("Region Name")
        {
            continue;
        }
        found.push(
            outputs
                .iter()
                .map(|line| line.as_str().unwrap().to_owned())
                .collect::<Vec<String>>(),
        );
    }
    // Every populated `show hyperlinks` in the recording writes the same three
    // header lines, so one is enough — but the count says whether the fixture
    // carries the shape this branch rests on at all.
    assert_eq!(
        found.len(),
        1,
        "the fixture records {} `show hyperlinks` steps that answered a table",
        found.len()
    );
    found[0][..3].to_vec()
}

/// The `region_name` a request body carried, read with the port's own reader so
/// the double cannot pass by matching text. A body that does not parse, whose first
/// parameter is not a table, whose table carries no `region_name`, or whose
/// `region_name` is not a string — the `<value />` the pin sends for a null remote
/// name among them — answers `None`, which is the stub's answer for a plain link.
fn region_name(body: &[u8]) -> Option<String> {
    let call = parse_call(body).ok()?;
    let table = call.params.first()?.member("region_name")?;
    match table {
        XmlValue::Text(text) => Some(text.clone()),
        _ => None,
    }
}

/// The reply the oracle's stub writes for one call: a fault for `Fault Probe`, a
/// zero UUID for `Nil UUID Probe`, and otherwise the seven-key table
/// `GatekeeperServiceConnector.LinkRegion` 121–148 reads.
fn reply_for(name: Option<&str>, call: usize) -> ReplyBody {
    if name == Some(FAULT_NAME) {
        return ReplyBody::Fault {
            code: FAULT_CODE,
            message: FAULT_MESSAGE.to_owned(),
        };
    }
    let uuid = if name == Some(NIL_UUID_NAME) {
        Uuid::nil()
    } else {
        // `StubGatekeeper.LinkedId`: one id per call, so a row the linker stored
        // before never meets the duplicate-id branch at 373–380.
        Uuid::parse_str(&format!("dddddddd-dddd-4000-8000-{:012x}", 0xa0 + call))
            .expect("the stub's own id shape")
    };
    ReplyBody::Param(XmlValue::struct_of(vec![
        ("result".to_owned(), XmlValue::Text("true".to_owned())),
        ("uuid".to_owned(), XmlValue::Text(uuid.to_string())),
        (
            "handle".to_owned(),
            XmlValue::Text((1_700_000_000_u64 + call as u64).to_string()),
        ),
        ("region_image".to_owned(), XmlValue::Text(String::new())),
        (
            "external_name".to_owned(),
            XmlValue::Text(format!("Stub Remote Region {call:03}")),
        ),
        ("size_x".to_owned(), XmlValue::Text("256".to_owned())),
        ("size_y".to_owned(), XmlValue::Text("256".to_owned())),
    ]))
}

/// The stub gatekeeper: it records every `(url, body)` it is handed and answers
/// the way the oracle's stub answers. The URL is compared on every send, because
/// the recording's own gatekeeper is a second loopback address on the same port and
/// a send to it would be the same-grid refusal the fixture records as no request at
/// all.
struct StubGatekeeper {
    stub_url: String,
    calls: Mutex<usize>,
    sends: Mutex<Vec<(String, Vec<u8>)>>,
}

impl StubGatekeeper {
    fn new(stub_url: String) -> Self {
        Self {
            stub_url,
            calls: Mutex::new(0),
            sends: Mutex::new(Vec::new()),
        }
    }

    /// Forget what has been recorded since the last call, as the oracle's
    /// `Recorder.Console` drains before it invokes a command.
    fn clear(&self) {
        self.sends.lock().unwrap().clear();
    }

    /// Take what the last call recorded, as the oracle's `Drain` does.
    fn drain(&self) -> Vec<(String, Vec<u8>)> {
        std::mem::take(&mut *self.sends.lock().unwrap())
    }

    fn calls(&self) -> usize {
        *self.calls.lock().unwrap()
    }
}

impl GatekeeperSender for StubGatekeeper {
    fn send<'a>(
        &'a self,
        url: &'a str,
        body: &'a [u8],
    ) -> ConnectorFuture<'a, Result<Vec<u8>, SendFailure>> {
        Box::pin(async move {
            let name = region_name(body);
            let call = {
                let mut calls = self.calls.lock().unwrap();
                *calls += 1;
                *calls
            };
            assert_eq!(
                url,
                self.stub_url.as_str(),
                "the linker posted to {url}, and the recording's stub is {}",
                self.stub_url
            );
            self.sends
                .lock()
                .unwrap()
                .push((url.to_owned(), body.to_vec()));
            Ok(serialize_reply(&reply_for(name.as_deref(), call)))
        })
    }
}

/// One recorded `cmd` array mapped to the command and the words behind it.
/// `RunCommand` 547–560 strips the head word itself before it dispatches, and
/// `show hyperlinks` is registered with two words, so the fourth command takes its
/// words from behind the second.
fn dispatch<'a>(words: &'a [&'a str]) -> (HypergridCommand, Vec<&'a str>) {
    match words.first().copied() {
        Some("link-region") => (HypergridCommand::LinkRegion, words[1..].to_vec()),
        Some("unlink-region") => (HypergridCommand::UnlinkRegion, words[1..].to_vec()),
        Some("link-mapping") => (HypergridCommand::LinkMapping, words[1..].to_vec()),
        Some("show") => {
            assert_eq!(
                words.get(1),
                Some(&"hyperlinks"),
                "{words:?} names no registered command"
            );
            (HypergridCommand::ShowHyperlinks, words[2..].to_vec())
        }
        other => panic!(
            "the fixture records the command word {other:?}, which this replay does not dispatch"
        ),
    }
}

/// The help XML the pin's console renders for one registration, rebuilt from the
/// recorded fields: one `<Level Name="word">` per command word, the `<Command>` at
/// the innermost carrying `Module`, `Shared` — the C# boolean's `True`/`False` —
/// `HelpText`, `LongHelp` and `Description` in that order (`CommandConsole.cs`
/// 556–584).
fn registration_help_xml(
    module: &str,
    shared: bool,
    words: &[&str],
    help: &str,
    long_help: &str,
    description: &str,
) -> String {
    let mut xml = String::new();
    for word in words {
        xml.push_str("<Level Name=\"");
        xml.push_str(word);
        xml.push_str("\">");
    }
    xml.push_str("<Command>");
    for (name, text) in [
        ("Module", module),
        ("Shared", if shared { "True" } else { "False" }),
        ("HelpText", help),
        ("LongHelp", long_help),
        ("Description", description),
    ] {
        xml.push('<');
        xml.push_str(name);
        xml.push('>');
        xml.push_str(&xml_text(text));
        xml.push_str("</");
        xml.push_str(name);
        xml.push('>');
    }
    xml.push_str("</Command>");
    for _ in words {
        xml.push_str("</Level>");
    }
    xml
}

/// `XmlDocument.CreateTextNode`'s text-node escaping: `&`, `<` and `>`, and nothing
/// else — a quote in text is not an attribute delimiter.
fn xml_text(text: &str) -> String {
    let mut escaped = String::with_capacity(text.len());
    for ch in text.chars() {
        match ch {
            '&' => escaped.push_str("&amp;"),
            '<' => escaped.push_str("&lt;"),
            '>' => escaped.push_str("&gt;"),
            _ => escaped.push(ch),
        }
    }
    escaped
}

#[tokio::test]
async fn the_hypergrid_linker_console_matches_the_pin() {
    let fixture = fixture("linker.json");
    let steps = fixture["steps"].as_array().unwrap();

    // The one port the recording's two loopback addresses share. Nothing binds it:
    // the stub is an in-process double, and the address only has to be one
    // `OSHHTPHost.Equals` (GridInfo.cs 338–345) can tell apart from the other.
    let port = {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        listener.local_addr().unwrap().port()
    };
    let temp = TempDir::new("grid-linker-console");
    let gatekeeper = &fixture["gatekeeper"];
    let tokens = Tokens {
        port: port.to_string(),
        temp: temp.path().to_string_lossy().into_owned(),
        port_token: gatekeeper["portToken"].as_str().unwrap().to_owned(),
        temp_token: gatekeeper["tempToken"].as_str().unwrap().to_owned(),
    };
    let stub_url = tokens.put(gatekeeper["stub"].as_str().unwrap());
    assert_eq!(
        stub_url,
        format!("http://{}:{port}/", gatekeeper["host"].as_str().unwrap()),
        "the recording's stub URI is not its own host and the allocated port"
    );
    let show_header = recorded_show_header(&fixture);

    // The recording's own configuration, tokens put back.
    let mut config = Config::default();
    for entry in fixture["config"].as_array().unwrap() {
        config.set(
            entry[0].as_str().unwrap(),
            entry[1].as_str().unwrap(),
            tokens.put(entry[2].as_str().unwrap()).as_str(),
        );
    }

    let store: Arc<NullRegionData> = Arc::new(NullRegionData::shared());
    let stub = Arc::new(StubGatekeeper::new(stub_url.clone()));
    let linker = HypergridLinker::open(&config, store.clone(), stub.clone())
        .expect("the recorded configuration opens the linker")
        .expect("the recorded gate is on, so the constructor answers a linker");
    let console = HypergridConsole::new(Arc::new(linker), store.clone());

    let mut tally = Tally::default();
    let mut null_name_steps: Vec<usize> = Vec::new();
    let mut last_probe: Vec<Value> = Vec::new();

    for (index, step) in steps.iter().enumerate() {
        let label = step["label"].as_str().unwrap();
        // The number this file counts steps by, counting from one as the recording
        // and its prose do. `index` is the array position and stays 0-based.
        let number = index + 1;
        match step["kind"].as_str().unwrap() {
            "registrations" => {
                tally.registrations += 1;
                let recorded = fixture["registrations"].as_array().unwrap();
                let collapsed = fixture["collapsedRegistrations"].as_array().unwrap();
                let service = fixture["serviceRegistrations"].as_array().unwrap();
                assert_eq!(
                    recorded.len(),
                    step["count"].as_u64().unwrap() as usize,
                    "{label}: the recording carries {} registrations and the step counts {}",
                    recorded.len(),
                    step["count"].as_u64().unwrap()
                );
                let commands: Vec<Value> = recorded
                    .iter()
                    .map(|entry| entry["command"].clone())
                    .collect();
                assert_eq!(
                    step["commands"],
                    Value::Array(commands),
                    "{label}: the command words"
                );
                assert_eq!(
                    service.len() + recorded.len(),
                    step["afterService"].as_u64().unwrap() as usize,
                    "{label}: the grid service's {} and the linker's {} are not the {} the console \
                     held afterwards",
                    service.len(),
                    recorded.len(),
                    step["afterService"].as_u64().unwrap()
                );
                for entry in recorded.iter().chain(collapsed.iter()) {
                    assert_eq!(
                        entry["delegates"].as_u64(),
                        Some(1),
                        "{label}: registration {:?} carries {} delegates",
                        entry["command"].as_str().unwrap(),
                        entry["delegates"].as_u64().unwrap()
                    );
                }
                // `CommandConsole.AddCommand` 290–320 keeps one `CommandInfo` per
                // command name, so the four the console shows are the first of each
                // distinct name among the five. That is what makes
                // `HYPERGRID_COMMANDS` four entries and not five, and the fifth
                // registration's own help text is the one the console shows.
                let mut firsts: Vec<Value> = Vec::new();
                for entry in recorded {
                    if !firsts
                        .iter()
                        .any(|seen| seen["command"] == entry["command"])
                    {
                        firsts.push(entry.clone());
                    }
                }
                assert_eq!(
                    collapsed.len(),
                    firsts.len(),
                    "{label}: the console keeps {} registrations and the five collapse to {}",
                    collapsed.len(),
                    firsts.len()
                );
                for (position, (entry, first)) in collapsed.iter().zip(&firsts).enumerate() {
                    same_object(
                        entry,
                        first,
                        &format!("{label}: collapsed registration {position}"),
                    );
                }
                assert_eq!(
                    collapsed.len(),
                    HYPERGRID_COMMANDS.len(),
                    "{label}: the console keeps {} registrations and the build carries {}",
                    collapsed.len(),
                    HYPERGRID_COMMANDS.len()
                );
                for (position, (entry, command)) in
                    collapsed.iter().zip(HYPERGRID_COMMANDS).enumerate()
                {
                    let named = entry["command"].as_str().unwrap();
                    let words: Vec<&str> = named.split(' ').collect();
                    assert!(
                        command.words.iter().copied().eq(words.iter().copied()),
                        "registration {position}: the pin registered {words:?} and the build \
                         carries {:?}",
                        command.words
                    );
                    let expected = registration_help_xml(
                        entry["module"].as_str().unwrap(),
                        entry["shared"].as_bool().unwrap(),
                        &words,
                        entry["help"].as_str().unwrap(),
                        entry["longHelp"].as_str().unwrap(),
                        entry["description"].as_str().unwrap(),
                    );
                    assert_eq!(
                        command.help_xml, expected,
                        "registration {position} ({named:?}): the help XML"
                    );
                }
            }
            "seed" => {
                tally.seeds += 1;
                let row = RegionData::new(
                    Uuid::parse_str(step["id"].as_str().unwrap()).unwrap(),
                    Uuid::parse_str(step["scope"].as_str().unwrap()).unwrap(),
                    step["name"].as_str().unwrap().to_owned(),
                    step["x"].as_i64().unwrap() as i32,
                    step["y"].as_i64().unwrap() as i32,
                    step["sizeX"].as_i64().unwrap() as i32,
                    step["sizeY"].as_i64().unwrap() as i32,
                    step["data"]
                        .as_object()
                        .unwrap()
                        .iter()
                        .map(|(key, value)| (key.clone(), value.as_str().map(str::to_owned)))
                        .collect::<BTreeMap<_, _>>(),
                );
                let stored = store
                    .store(Arc::new(row))
                    .await
                    .unwrap_or_else(|error| panic!("{label}: the seed failed: {error}"));
                match &step["result"] {
                    Value::Bool(want) => {
                        assert_eq!(stored, *want, "{label}: the store answered {stored}");
                    }
                    // The pin's store threw for this row. No step of this recording
                    // does — the Null provider's `Store` takes all seven — so the
                    // arm is here for the shape and fails loudly if the fixture ever
                    // carries one, because this replay seeds every row through the
                    // store and has nowhere to put a throw.
                    Value::String(threw) => {
                        panic!(
                            "{label}: the pin's store threw {threw} and this replay seeds every \
                             row through the store, which answered {stored}"
                        );
                    }
                    other => panic!("{label}: unexpected seed result {other}"),
                }
            }
            "console" => {
                tally.console += 1;
                let words: Vec<String> = step["cmd"]
                    .as_array()
                    .unwrap()
                    .iter()
                    .map(|word| tokens.put(word.as_str().unwrap()))
                    .collect();
                let borrowed: Vec<&str> = words.iter().map(String::as_str).collect();
                if words
                    .get(1)
                    .is_some_and(|word| word.starts_with(tokens.temp.as_str()))
                {
                    tally.link_file_steps += 1;
                }
                let (command, args) = dispatch(&borrowed);
                stub.clear();
                let outputs = console.run(command, &args).await;
                let sends = stub.drain();

                let recorded: Vec<String> = step["outputs"]
                    .as_array()
                    .unwrap()
                    .iter()
                    .map(|line| line.as_str().unwrap().to_owned())
                    .collect();
                if let Some(threw) = step.get("threw") {
                    tally.threw_steps += 1;
                    let type_name = threw["type"].as_str().unwrap();
                    let message = threw["message"].as_str().unwrap();
                    assert!(
                        !type_name.is_empty() && !message.is_empty(),
                        "{label}: the recorded throw carries no type or no message"
                    );
                    if borrowed[0] == "show" {
                        replay_malformed_flags_show(
                            &mut tally,
                            label,
                            type_name,
                            &recorded,
                            &outputs,
                            &show_header,
                            &last_probe,
                        );
                    } else {
                        tally.silent_throws += 1;
                        assert!(
                            recorded.is_empty(),
                            "{label}: the pin threw {type_name} and still wrote {} lines",
                            recorded.len()
                        );
                        assert!(
                            outputs.is_empty(),
                            "{label}: the pin threw {type_name} ({message}) and wrote nothing, \
                             and the port wrote {}",
                            outputs.len()
                        );
                        assert!(
                            sends.is_empty(),
                            "{label}: the pin threw {type_name} before it dialled the stub and \
                             the port made {} sends",
                            sends.len()
                        );
                    }
                } else {
                    assert_eq!(outputs, recorded, "{label}: the console lines");
                    tally.output_lines += recorded.len();
                }

                let recorded_bodies: Vec<String> = match step["requests"].as_array() {
                    Some(list) => list
                        .iter()
                        .map(|body| body.as_str().unwrap().to_owned())
                        .collect(),
                    None => Vec::new(),
                };
                assert_eq!(
                    sends.len(),
                    recorded_bodies.len(),
                    "{label}: the stub received {} bodies and the recording carries {}",
                    sends.len(),
                    recorded_bodies.len()
                );
                for ((url, body), recorded_body) in sends.iter().zip(&recorded_bodies) {
                    assert_eq!(
                        url,
                        stub_url.as_str(),
                        "{label}: the send went to {url} and the recording's stub is {stub_url}"
                    );
                    let want = String::from_utf8(unhex(recorded_body)).unwrap_or_else(|error| {
                        panic!("{label}: the recorded body is not UTF-8: {error}")
                    });
                    let got = String::from_utf8(body.clone()).unwrap_or_else(|error| {
                        panic!("{label}: the sent body is not UTF-8: {error}")
                    });
                    if want == got {
                        tally.bodies_exact += 1;
                        continue;
                    }
                    if want.contains(RECORDED_NULL_MEMBER) {
                        assert!(
                            NULL_NAME_STEPS.contains(&number),
                            "{label} (step {number}): the recorded body carries the pin's null \
                             `region_name` member, and this replay allows that substitution at \
                             steps {NULL_NAME_STEPS:?} and nowhere else"
                        );
                        assert_eq!(
                            want.replace(RECORDED_NULL_MEMBER, PORT_EMPTY_MEMBER),
                            got,
                            "{label} (step {number}): the pin sent the C# null remote name and the \
                             port sent its empty string, and the two bodies differ anywhere else \
                             than in that member"
                        );
                        null_name_steps.push(number);
                        tally.bodies_null_name += 1;
                        continue;
                    }
                    if want.contains(RECORDED_EMPTY_MEMBER) {
                        assert_eq!(
                            want.replace(RECORDED_EMPTY_MEMBER, PORT_EMPTY_MEMBER),
                            got,
                            "{label} (step {number}): the pin's request writer self-closes an empty \
                             `region_name` and the port's does not, and the two bodies differ \
                             anywhere else than in that member"
                        );
                        tally.bodies_empty_name += 1;
                        continue;
                    }
                    panic!(
                        "{label} (step {number}): the recorded body and the sent body differ and \
                         no named substitution covers them\nrecorded: {want}\nsent:     {got}"
                    );
                }
            }
            "probe" => {
                tally.probes += 1;
                let rows = store
                    .get_hyperlinks(Uuid::nil())
                    .await
                    .unwrap_or_else(|error| panic!("{label}: the hyperlink read failed: {error}"));
                let got: Vec<Value> = rows
                    .iter()
                    .map(|row| {
                        serde_json::json!({
                            "id": row.region_id().to_string(),
                            "name": row.region_name(),
                            "x": row.pos_x(),
                            "y": row.pos_y(),
                            "flags": row.data().get("flags").cloned().flatten(),
                        })
                    })
                    .collect();
                let want = step["hyperlinks"].as_array().unwrap();
                assert_eq!(
                    got.len(),
                    want.len(),
                    "{label}: the store holds {} hyperlink rows and the recording carries {}",
                    got.len(),
                    want.len()
                );
                for (position, (got_row, want_row)) in got.iter().zip(want).enumerate() {
                    same_object(
                        got_row,
                        want_row,
                        &format!("{label}: hyperlink row {position}"),
                    );
                }
                tally.probe_rows += want.len();
                last_probe = want.clone();
            }
            "nini" => {
                tally.nini += 1;
                let file = step["file"].as_str().unwrap();
                let path = temp.path().join(file);
                std::fs::write(&path, tokens.put(step["text"].as_str().unwrap())).unwrap_or_else(
                    |error| {
                        panic!(
                            "{label}: the link file {} was not written: {error}",
                            path.display()
                        )
                    },
                );
                tally.link_files_written += 1;
                // Nini's own reading of this file threw. The file is on disk all the
                // same — the oracle writes every text it holds before the run — and
                // the console step below reads it, so what is skipped is the reading
                // and not the delegation. Counted so the skip is never silent.
                if let Some(threw) = step.get("threw") {
                    tally.nini_throws += 1;
                    assert!(
                        !threw["type"].as_str().unwrap().is_empty(),
                        "{label}: the recorded Nini throw carries no type"
                    );
                }
                // The delegation the structural skip rests on: the step after this
                // one is the console command that reads the file this one wrote, and
                // it names it by the path the recording's temp token stood for.
                let next = steps
                    .get(index + 1)
                    .unwrap_or_else(|| panic!("{label}: the fixture ends on a link file"));
                assert_eq!(
                    next["kind"].as_str(),
                    Some("console"),
                    "{label}: the link file is followed by a {} step, not by the console command \
                     that reads it",
                    next["kind"].as_str().unwrap()
                );
                let cmd = next["cmd"].as_array().unwrap();
                assert!(
                    cmd.len() > 1,
                    "{label}: the console step that follows carries the words {cmd:?}"
                );
                let named = cmd[1].as_str().unwrap();
                assert_eq!(
                    named,
                    format!("{}/{}", tokens.temp_token, file),
                    "{label}: the console step names {named}, not the file this step wrote"
                );
                let opened = tokens.put(named);
                // Compared as paths, not as text: the recording scrubs the temp
                // directory with a forward slash whatever the host separator is
                // (`LinkerMode.ScrubPath` replaces `tempDir +
                // DirectorySeparatorChar` with the token and a `/`), so on a
                // host whose separator is `\` the token puts back a path
                // mixing both, and only `Path`'s own comparison calls the two
                // the same file.
                assert_eq!(
                    Path::new(&opened),
                    path.as_path(),
                    "{label}: the path the console step names is not the file this step wrote"
                );
                assert!(path.is_file(), "{label}: {} is not on disk", path.display());
                tally.link_file_delegations += 1;
            }
            other => panic!(
                "the fixture carries a {other} step at {number} ({label}), which this replay does \
                 not handle"
            ),
        }
    }

    // ---- what the run compared, counted ----
    let expected = [
        tally.registrations,
        tally.seeds,
        tally.console,
        tally.probes,
        tally.nini,
    ];
    assert_eq!(
        expected, STEP_COUNTS,
        "the arms met {} registrations, {} seeds, {} console steps, {} probes and {} link files",
        expected[0], expected[1], expected[2], expected[3], expected[4]
    );
    assert_eq!(
        steps.len(),
        STEP_TOTAL,
        "the fixture carries {} steps",
        steps.len()
    );
    assert_eq!(
        STEP_COUNTS.iter().sum::<usize>(),
        STEP_TOTAL,
        "the five counts do not add up to the fixture's own step count"
    );
    assert_eq!(
        tally.link_files_written, STEP_COUNTS[4],
        "the link files written"
    );
    assert_eq!(
        tally.link_file_delegations, STEP_COUNTS[4],
        "the link files whose following console step names them"
    );
    assert_eq!(
        tally.link_file_steps, STEP_COUNTS[4],
        "the console steps naming a link file"
    );
    assert!(tally.output_lines > 0, "no console line was compared");
    assert_eq!(tally.threw_steps, 5, "the console steps carrying a throw");
    assert_eq!(
        tally.nini_throws, 3,
        "the link files whose Nini reading threw, and which this replay skips structurally"
    );
    assert_eq!(
        tally.silent_throws, 4,
        "the throws the port answers with silence"
    );
    assert_eq!(
        tally.malformed_flags_shows, 1,
        "the throw the port does not answer with silence"
    );
    assert!(tally.probe_rows > 0, "no hyperlink row was compared");

    let recorded_bodies: usize = steps
        .iter()
        .filter_map(|step| step["requests"].as_array())
        .map(|list| list.len())
        .sum();
    assert_eq!(
        tally.bodies_null_name + tally.bodies_empty_name + tally.bodies_exact,
        recorded_bodies,
        "the request bodies compared do not add up to the {} the recording carries",
        recorded_bodies
    );
    assert_eq!(
        stub.calls(),
        recorded_bodies,
        "the stub's own call count against the {} bodies it received",
        recorded_bodies
    );
    assert_eq!(
        null_name_steps,
        NULL_NAME_STEPS.to_vec(),
        "the steps whose recorded body carries the pin's null `region_name`"
    );
    assert_eq!(tally.bodies_null_name, 2, "the null-name bodies");
    assert_eq!(
        tally.bodies_exact, 5,
        "the bodies that matched byte for byte"
    );
    assert_eq!(
        tally.bodies_empty_name, 16,
        "the bodies whose only difference is the empty-string spelling"
    );

    temp.assert_removed();
}

/// Step 92, the recording's last, the one recorded throw the port does not answer
/// with silence. The pin's `GetHyperlinks` converts every row's `flags` cell and a
/// row carrying none throws `KeyNotFoundException` out of the handler
/// (`NullRegionData.cs` 297), so its console wrote nothing. The Rust store reads a
/// missing cell as the column default (D161), so the read succeeds and the handler
/// writes its table: compared here against the header bytes the capture carries and
/// against the rows step 87's probe recorded, with neither malformed seed among
/// them.
fn replay_malformed_flags_show(
    tally: &mut Tally,
    label: &str,
    type_name: &str,
    recorded: &[String],
    outputs: &[String],
    show_header: &[String],
    last_probe: &[Value],
) {
    tally.malformed_flags_shows += 1;
    assert_eq!(
        type_name, "KeyNotFoundException",
        "{label}: the branch this replay names for a throw is the pin's missing `flags` cell"
    );
    assert!(
        recorded.is_empty(),
        "{label}: the pin wrote lines and threw"
    );
    assert!(
        !outputs.is_empty(),
        "{label}: the pin threw {type_name} and wrote nothing, and the port wrote nothing too, so \
         the difference this branch names did not happen"
    );
    assert!(
        !last_probe.is_empty(),
        "{label}: no probe step ran before it, so there is no recorded row set to compare against"
    );
    assert_eq!(
        outputs.len(),
        show_header.len() + last_probe.len(),
        "{label}: the port wrote {} lines over the {} hyperlink rows the last probe recorded",
        outputs.len(),
        last_probe.len()
    );
    assert_eq!(
        outputs[..show_header.len()],
        show_header[..],
        "{label}: the table's header is not the bytes the recording's own populated \
         `show hyperlinks` wrote"
    );
    for (line, row) in outputs[show_header.len()..].iter().zip(last_probe) {
        let name = row["name"].as_str().unwrap();
        let id = row["id"].as_str().unwrap();
        assert!(
            line.starts_with(&format!("{name}\n")),
            "{label}: the row {line:?} is not the recorded row {name:?}'s"
        );
        assert!(
            line.ends_with(&format!(" {id}\n")),
            "{label}: the row {line:?} does not end at the recorded id {id}"
        );
        assert!(
            !line.contains("No Flags Cell") && !line.contains("Bad Flags"),
            "{label}: the malformed row {line:?} is in the table the pin's own scan threw over"
        );
    }
    tally.output_lines += outputs.len();
}
