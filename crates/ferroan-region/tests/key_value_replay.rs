// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

//! Q445's key-value recording against the pin: `fixtures/script-oracle/
//! key-value.txt`, written by `tools/script-oracle` from a real Phlox engine
//! on the Tranquillity pin (eight sections over the six calls: the wiki
//! form's create/read/update chain with the quota and the store's own
//! statuses, the SL wrappers, the key and value bounds, the store's quota,
//! and the three runs without a working store), replayed here on the Ferroan
//! frame through the region-start path with the real
//! [`ScriptServiceDoorSource`], the real `ScriptServiceDoor` and the real
//! [`ExperienceClient`] over HTTP against the stub below.
//!
//! The replay runs the production wiring end to end: the stored part and its
//! item carry the section's experience id, the frame's start reads them
//! through `gate_facts_from` (`region_start.rs`), the script thread's
//! admission boxes the session's door and registers the six key-value bodies
//! over it (`thread.rs`), the bodies reach the store through the door's five
//! key-value methods, and the client posts the pinned connector's
//! `METHOD=accesskvdatabase` forms. A wiring that dropped the item's
//! experience id would answer `0,5` where the recording carries `1,one`, and
//! a body that reached the wrong namespace would leave the recording's
//! `namespace` and `stored-row` lines unmatched: the replay proves the facts
//! flow, not only the call shapes.
//!
//! The stub is the service side of that wire: the pin's served handler's four
//! key-value branches (`ExperienceServerPostHandler.cs` 310-404: `GET`
//! answers `success` with the value or `missing`, `CREATE` answers behind its
//! own existence pre-check, `UPDATE` posts straight to the service, `SIZE`
//! answers the reported count) over the recording fake's in-memory semantics
//! (`ExperienceService.cs` 622-657: the create's quota-then-existence order,
//! the update's missing-mismatch-quota order, and the size the pairs' .NET
//! unit counts sum — the fake's create and update quota checks sum the raw
//! pairs, and only its `GetSize` adds the extra knob, so the stub does the
//! same), with the pin suite's three knobs (`KeyValueSlFormTests.cs` 31-106:
//! `ExtraReportedSize`, `ServiceQuota`, `Throw` — the fake records the
//! namespace it was reached for before it throws, and so does the stub). The
//! forms parse with the production `parse_query_string` and the replies build
//! with the production `build_xml_response`, the two ends the Q642 capture
//! pins; the fake's quota-before-existence order and the handler's
//! existence-before-quota order differ only for a create over quota of a key
//! that already exists, which no section performs.
//!
//! The observability seams, and what each recorded line is matched against:
//!
//!   - `said` lines are compared byte for byte, in order: the script's own
//!     verdict says (tag, payload length, first four characters, last) and
//!     the SL forms' whole answers.
//!   - `answer-count` is the dataserver events the ran trace carries; the
//!     `answer <tag> <hex>` lines are the pin's full payload evidence, and
//!     the replay witnesses each one through the verdict say derived from it
//!     — the same byte comparison the `said` lines carry — which is the seam
//!     the notecard replay uses for its dataserver payloads (a `RegionNote`
//!     carries no event bytes, and llSay's 1024-byte cap cannot say a
//!     4097-byte answer whole; the `stored-row` lines carry the long value's
//!     bytes beside it).
//!   - `queries` is the ran trace's event count; `distinct` is the
//!     recording's own consistency fact and the script's ask-table match —
//!     two answers on one key would say one verdict twice and break the byte
//!     comparison. The keys themselves are random per run on both sides (the
//!     pin's `NewDataserverQuery`, Ferroan's `Uuid::new_v4` in
//!     `key_value.rs`), which is why the script keeps the table and the
//!     recording carries counts.
//!   - `stored`, `stored-row`, `namespaces` and `namespace` are the stub's
//!     own state at the section's end, compared byte for byte in the
//!     recording's order (namespace ordinal, then key hex).
//!   - `state` and `queue` are compared against Ferroan's own run, not merely
//!     accounted: after the quiet window the replay reads the held session
//!     back off the frame through [`TerrainFrame::script_session_state`] — the
//!     run state by name and the posted queue's depth, the two facts
//!     `ScriptThread::session_state` answers and the frame's thread-level
//!     replays read by holding the thread (`grid_info_replay.rs`'s
//!     `assert_run_settled`) — and compares both against the recording's
//!     lines. All eight settle to `Waiting` and `0`. The replay's own
//!     settling witnesses stand beside them: every say accounted for, the ran
//!     trace's count exact, no fault or kill note, and the quiet window that
//!     proves nothing more arrives.
//!
//! The knobs the stub runs with are read off the recording's own `knobs`
//! line, so a recording whose knobs moved would fail the run; the one piece
//! of setup the recording does not carry is the quota section's pre-seeded
//! pair (`RunQuota` seeds `a = "1234"` before the run, and the section's
//! final rows witness the swap that followed).

use std::collections::BTreeMap;
use std::sync::{Arc, Mutex, mpsc};
use std::time::{Duration, Instant};

use axum::Router;
use axum::http::HeaderName;
use axum::http::StatusCode;
use axum::http::header;
use axum::routing::post;
use ferroan_config::Config;
use ferroan_http::{Field, FieldMap, build_xml_response, parse_query_string};
use ferroan_region::experience::ExperienceClient;
use ferroan_region::service_door::{RegionServices, ScriptServiceDoorSource};
use ferroan_scene::{
    EngineLayout, INV_TYPE_LSL, InventoryItem, ObjectGroup, ObjectPart, RegionNote,
    RegionScriptItem, RegionScriptOutcome, RegionSink, TerrainFrame, blank_part,
};
use ferroan_scripting::RanEvent;
use sha2::{Digest, Sha256};
use uuid::Uuid;

/// The pin the recording is of (REFERENCES.md, `OpenSim-Tranquillity`).
const KEY_VALUE_PIN: &str = "7dbaf74dd6d4c520d31875b7e37a31fade29323a";

/// The longest the replay waits for the flow's notes. Every call is a
/// loopback HTTP round trip and the scripts carry no sleep, so the cap is
/// room for a loaded host rather than for the work.
const KEY_VALUE_WAIT: Duration = Duration::from_secs(60);

/// The window that proves nothing more arrives: the shape the remote-data
/// replay's settle check uses.
const KEY_VALUE_QUIET: Duration = Duration::from_millis(1500);

/// The part ids the replay rezzes its sections into, distinct per section.
/// The item and asset ids are the recording's own (`script` lines).
const PART_WIKI_FORM: u128 = 0x4450_0001;
const PART_SL_FORMS: u128 = 0x4450_0002;
const PART_LIMITS: u128 = 0x4450_0003;
const PART_QUOTA: u128 = 0x4450_0004;
const PART_QUOTA_STORE: u128 = 0x4450_0005;
const PART_NO_STORE: u128 = 0x4450_0006;
const PART_NO_EXPERIENCE: u128 = 0x4450_0007;
const PART_STORE_FAILURE: u128 = 0x4450_0008;

/// The eight sections, in the recording's order.
const SECTIONS: [&str; 8] = [
    "wiki-form",
    "sl-forms",
    "limits",
    "quota",
    "quota-store",
    "no-store",
    "no-experience",
    "store-failure",
];

// ── The recording ────────────────────────────────────────────────────────────

/// The store knobs one section ran with, off its `knobs` line.
#[derive(Clone, Copy)]
struct Knobs {
    extra: i64,
    quota: i64,
    throwing: bool,
}

/// One recorded answer: the ask tag and the full payload hex.
#[derive(Clone)]
struct Answer {
    tag: String,
    hex: String,
}

/// One recorded section: its name, its knobs (or its `store none` line), the
/// answer and say lines, the store's end state and the tail.
#[derive(Clone)]
struct Section {
    name: String,
    knobs: Option<Knobs>,
    answer_count: usize,
    answers: Vec<Answer>,
    queries: usize,
    distinct: usize,
    says: Vec<(i32, Vec<u8>)>,
    has_store_block: bool,
    stored_count: usize,
    stored: Vec<(String, String, String)>,
    namespaces_count: usize,
    namespaces: Vec<String>,
    state: String,
    queue: usize,
}

struct Recording {
    experience: Uuid,
    /// Each section's script line, in order: the tag, the item and asset ids
    /// the run rezzed under, and the source's hash.
    scripts: Vec<(String, Uuid, Uuid, String)>,
    sections: Vec<Section>,
}

impl Recording {
    fn section(&self, name: &str) -> &Section {
        self.sections
            .iter()
            .find(|section| section.name == name)
            .unwrap_or_else(|| panic!("the recording holds no {name} section"))
    }
}

fn rest<'a>(line: &'a str, prefix: &str) -> &'a str {
    line.strip_prefix(prefix)
        .unwrap_or_else(|| panic!("the line {line:?} does not start with {prefix:?}"))
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|byte| format!("{byte:02x}")).collect()
}

fn unhex(text: &str) -> Vec<u8> {
    assert_eq!(text.len() % 2, 0, "an odd-length hex line");
    (0..text.len() / 2)
        .map(|index| {
            u8::from_str_radix(&text[index * 2..index * 2 + 2], 16)
                .unwrap_or_else(|error| panic!("bad hex {text:?}: {error}"))
        })
        .collect()
}

fn number(text: &str) -> i64 {
    text.parse::<i64>()
        .unwrap_or_else(|error| panic!("a count is not a number {text:?}: {error}"))
}

/// One section's recorded lines, parsed with the section in progress.
fn empty_section(name: String) -> Section {
    Section {
        name,
        knobs: None,
        answer_count: 0,
        answers: Vec::new(),
        queries: 0,
        distinct: 0,
        says: Vec::new(),
        has_store_block: false,
        stored_count: 0,
        stored: Vec::new(),
        namespaces_count: 0,
        namespaces: Vec::new(),
        state: String::new(),
        queue: 0,
    }
}

/// The recording and its ties: the digest over it, the pin, the engine, the
/// experience id, and the eight script lines each tying to its `.lsl` input.
/// The parse fails loudly on any line it does not know, so a recording that
/// grows a fact the replay ignores fails here.
fn key_value_recording() -> Recording {
    let text = include_str!("../../../fixtures/script-oracle/key-value.txt");
    let digest = include_str!("../../../fixtures/script-oracle/key-value.sha256");
    assert_eq!(
        hex(&Sha256::digest(text.as_bytes())),
        digest.trim(),
        "the digest does not cover the recording"
    );

    let mut experience = None;
    let mut engine = None;
    let mut scripts: Vec<(String, Uuid, Uuid, String)> = Vec::new();
    let mut sections: Vec<Section> = Vec::new();
    let mut current: Option<Section> = None;
    for line in text.lines() {
        let mut words = line.split(' ');
        let header = current.is_none();
        match words.next() {
            Some("pin") => {
                assert_eq!(words.next(), Some(KEY_VALUE_PIN), "the pin moved");
                assert!(header, "a pin line inside a section");
            }
            Some("engine") => {
                let name = words.next().unwrap_or("").to_owned();
                assert!(header, "an engine line inside a section");
                engine = Some(name);
            }
            Some("experience") => {
                let id = words
                    .next()
                    .unwrap_or("")
                    .parse::<Uuid>()
                    .unwrap_or_else(|error| panic!("the experience line: {error}"));
                assert!(header, "an experience line inside a section");
                experience = Some(id);
            }
            Some("script") => {
                assert!(header, "a script line inside a section");
                let tag = words.next().unwrap_or("").to_owned();
                let item = words
                    .next()
                    .unwrap_or("")
                    .parse::<Uuid>()
                    .unwrap_or_else(|error| panic!("the script line's item: {error}"));
                let asset = words
                    .next()
                    .unwrap_or("")
                    .parse::<Uuid>()
                    .unwrap_or_else(|error| panic!("the script line's asset: {error}"));
                let hash = words.next().unwrap_or("").to_owned();
                scripts.push((tag, item, asset, hash));
            }
            Some("section") => {
                if let Some(done) = current.take() {
                    sections.push(done);
                }
                current = Some(empty_section(words.next().unwrap_or("").to_owned()));
            }
            Some(field) => {
                let section = current.get_or_insert_with(|| empty_section(String::new()));
                match field {
                    "knobs" => {
                        assert_eq!(words.next(), Some("extra"), "a knobs line");
                        let extra = number(words.next().unwrap_or(""));
                        assert_eq!(words.next(), Some("quota"), "a knobs line");
                        let quota = number(words.next().unwrap_or(""));
                        assert_eq!(words.next(), Some("throwing"), "a knobs line");
                        section.knobs = Some(match words.next() {
                            Some("true") => Knobs {
                                extra,
                                quota,
                                throwing: true,
                            },
                            Some("false") => Knobs {
                                extra,
                                quota,
                                throwing: false,
                            },
                            other => panic!("the throwing flag reads {other:?}"),
                        });
                    }
                    "store" => {
                        assert_eq!(
                            rest(line, "store "),
                            "none",
                            "a store line that is not `store none`"
                        );
                        assert!(
                            section.knobs.is_none(),
                            "a section carries both a knobs and a store-none line"
                        );
                    }
                    "answer-count" => {
                        section.answer_count = number(words.next().unwrap_or("")) as usize
                    }
                    "answer" => section.answers.push(Answer {
                        tag: words.next().unwrap_or("").to_owned(),
                        hex: words.next().unwrap_or("").to_owned(),
                    }),
                    "queries" => {
                        // "queries <n> distinct <n>".
                        let tail: Vec<&str> = rest(line, "queries ").split(' ').collect();
                        assert_eq!(tail.len(), 3, "a queries line");
                        assert_eq!(tail[1], "distinct", "a queries line");
                        section.queries = number(tail[0]) as usize;
                        section.distinct = number(tail[2]) as usize;
                    }
                    "said" => {
                        let channel = number(words.next().unwrap_or("")) as i32;
                        section
                            .says
                            .push((channel, unhex(words.next().unwrap_or(""))));
                    }
                    "stored" => {
                        section.has_store_block = true;
                        assert_eq!(
                            section.stored_count, 0,
                            "a section carries two stored counts"
                        );
                        section.stored_count = number(words.next().unwrap_or("")) as usize;
                    }
                    "stored-row" => {
                        section.has_store_block = true;
                        section.stored.push((
                            words.next().unwrap_or("").to_owned(),
                            words.next().unwrap_or("").to_owned(),
                            words.next().unwrap_or("").to_owned(),
                        ));
                    }
                    "namespaces" => {
                        section.has_store_block = true;
                        section.namespaces_count = number(words.next().unwrap_or("")) as usize;
                    }
                    "namespace" => {
                        section.has_store_block = true;
                        section
                            .namespaces
                            .push(words.next().unwrap_or("").to_owned());
                    }
                    "state" => section.state = words.next().unwrap_or("").to_owned(),
                    "queue" => section.queue = words.next().map(number).unwrap_or(0) as usize,
                    other => panic!("the recording carries an unknown line: {other}"),
                }
            }
            None => {}
        }
    }
    if let Some(done) = current.take() {
        sections.push(done);
    }

    assert_eq!(
        sections.iter().map(|s| s.name.as_str()).collect::<Vec<_>>(),
        SECTIONS,
        "the sections are not the eight the oracle runs, in order"
    );
    assert_eq!(
        engine.as_deref(),
        Some("InWorldz.Phlox"),
        "the engine is not the pin's"
    );
    let experience = experience.expect("the recording names no experience");
    assert_eq!(
        scripts.len(),
        SECTIONS.len(),
        "the recording carries {} script lines, not eight",
        scripts.len()
    );
    for (index, (tag, _, _, hash)) in scripts.iter().enumerate() {
        assert_eq!(*tag, SECTIONS[index], "the script lines are out of order");
        let source = script_source(tag);
        assert_eq!(
            hash,
            &hex(&Sha256::digest(source.as_bytes())),
            "the {} script hash does not tie to its input",
            tag
        );
    }
    for section in &sections {
        assert_eq!(
            section.answers.len(),
            section.answer_count,
            "the {} section's answer lines do not match its count",
            section.name
        );
        assert_eq!(
            section.queries, section.answer_count,
            "the {} section's query count is not its answer count",
            section.name
        );
        assert_eq!(
            section.distinct, section.queries,
            "the {} section's keys are not all distinct",
            section.name
        );
        assert_eq!(
            section.stored.len(),
            section.stored_count,
            "the {} section's stored rows do not match its count",
            section.name
        );
        assert_eq!(
            section.namespaces.len(),
            section.namespaces_count,
            "the {} section's namespaces do not match its count",
            section.name
        );
        if section.name == "no-store" {
            assert!(
                !section.has_store_block,
                "the no-store section carries a store block"
            );
        } else {
            assert!(
                section.knobs.is_some(),
                "the {} section carries no knobs line",
                section.name
            );
            assert!(
                section.has_store_block,
                "the {} section carries no store block",
                section.name
            );
        }
    }
    Recording {
        experience,
        scripts,
        sections,
    }
}

/// One section's recorded script source, tied to its hash by the parse.
fn script_source(tag: &str) -> &'static str {
    match tag {
        "wiki-form" => include_str!("../../../fixtures/script-oracle/key-value-wiki-form.lsl"),
        "sl-forms" => include_str!("../../../fixtures/script-oracle/key-value-sl-forms.lsl"),
        "limits" => include_str!("../../../fixtures/script-oracle/key-value-limits.lsl"),
        "quota" => include_str!("../../../fixtures/script-oracle/key-value-quota.lsl"),
        "quota-store" => {
            include_str!("../../../fixtures/script-oracle/key-value-quota-store.lsl")
        }
        "no-store" => include_str!("../../../fixtures/script-oracle/key-value-no-store.lsl"),
        "no-experience" => {
            include_str!("../../../fixtures/script-oracle/key-value-no-experience.lsl")
        }
        "store-failure" => {
            include_str!("../../../fixtures/script-oracle/key-value-store-failure.lsl")
        }
        other => panic!("an unexpected script tag: {other}"),
    }
}

// ── The stub store ───────────────────────────────────────────────────────────

/// .NET `string.Length`: the UTF-16 code units. The fake's size sums them
/// and every quota this recording turns is ASCII or BMP, so the units and
/// the bytes never diverge observably.
fn units(text: &str) -> i64 {
    text.encode_utf16().count() as i64
}

/// The pairs' own unit-count sum for one namespace, without the extra knob:
/// the size the fake's create and update quota checks compare.
fn raw_size(data: &BTreeMap<String, BTreeMap<String, String>>, namespace: &str) -> i64 {
    data.get(namespace).map_or(0, |pairs| {
        pairs
            .iter()
            .map(|(key, value)| units(key) + units(value))
            .sum()
    })
}

/// The service stub: the pin's served handler's four key-value branches over
/// the recording fake's in-memory semantics and its three knobs.
struct Stub {
    data: Mutex<BTreeMap<String, BTreeMap<String, String>>>,
    /// The namespaces the store was reached for, in reach order — recorded
    /// before the throw, as the fake's `Of` does.
    seen: Mutex<Vec<String>>,
    knobs: Mutex<Knobs>,
}

impl Stub {
    fn new(knobs: Knobs) -> Arc<Self> {
        Arc::new(Self {
            data: Mutex::new(BTreeMap::new()),
            seen: Mutex::new(Vec::new()),
            knobs: Mutex::new(knobs),
        })
    }

    /// The fake's pre-seeded pair (`RunQuota` seeds `a = "1234"`).
    fn seed(&self, namespace: &str, key: &str, value: &str) {
        self.data
            .lock()
            .unwrap()
            .entry(namespace.to_owned())
            .or_default()
            .insert(key.to_owned(), value.to_owned());
    }

    /// The end state the recording's store lines carry: the rows sorted by
    /// namespace ordinal then key hex, and the distinct namespaces reached
    /// for, sorted by ordinal — the fake's `RecordStore` order.
    fn dump(&self) -> (Vec<(String, String, String)>, Vec<String>) {
        let data = self.data.lock().unwrap();
        let mut rows: Vec<(String, String, String)> = Vec::new();
        for (namespace, pairs) in data.iter() {
            for (key, value) in pairs.iter() {
                rows.push((
                    namespace.clone(),
                    hex(key.as_bytes()),
                    hex(value.as_bytes()),
                ));
            }
        }
        rows.sort_by(|left, right| left.0.cmp(&right.0).then_with(|| left.1.cmp(&right.1)));
        let seen = self.seen.lock().unwrap();
        let mut namespaces = seen.clone();
        namespaces.sort();
        namespaces.dedup();
        (rows, namespaces)
    }

    async fn spawn(self: Arc<Self>) -> (u16, tokio::task::JoinHandle<()>) {
        let socket = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let port = socket.local_addr().unwrap().port();
        let state = Arc::clone(&self);
        let app = Router::new().route(
            "/experience",
            post(move |body: String| {
                let state = Arc::clone(&state);
                async move { handle(state, body) }
            }),
        );
        let task = tokio::spawn(async move { axum::serve(socket, app).await.unwrap() });
        (port, task)
    }
}

/// One request: the form parse, the reach record, the throw, then the
/// handler's branch. Only the four actions the six bodies post are answered;
/// any other action is a `400`, which no recorded run produces.
fn handle(
    state: Arc<Stub>,
    body: String,
) -> (StatusCode, [(HeaderName, &'static str); 1], Vec<u8>) {
    let fail = |status: StatusCode| {
        (
            status,
            [(header::CONTENT_TYPE, "application/xml")],
            Vec::new(),
        )
    };
    let fields = match parse_query_string(&body) {
        Ok(fields) => fields,
        Err(_) => return fail(StatusCode::BAD_REQUEST),
    };
    let text = |name: &str| -> Option<String> {
        match fields.get(name) {
            Some(Field::Str(text)) => Some(text.clone()),
            _ => None,
        }
    };
    // The reach is recorded before the throw, as the fake's `Of` does: a
    // section whose store throws still names its namespace.
    if let Some(experience) = text("EXPERIENCE") {
        state.seen.lock().unwrap().push(experience);
    }
    let knobs = *state.knobs.lock().unwrap();
    if knobs.throwing {
        return fail(StatusCode::INTERNAL_SERVER_ERROR);
    }
    let experience = text("EXPERIENCE").unwrap_or_default();
    let mut out = FieldMap::new();
    match text("ACTION").unwrap_or_default().as_str() {
        // 310-327: the value under the ordinal `success`, `missing` without
        // it. A stored empty value is not missing: the service's
        // `GetKeyValue` answers `""` for it and the handler posts the empty
        // `<value>`, which the client reads back as the empty text
        // (`fixtures/experience/connector-kv.json`'s "get gamma empty").
        "GET" => {
            let key = text("KEY").unwrap_or_default();
            let found = state
                .data
                .lock()
                .unwrap()
                .get(&experience)
                .and_then(|pairs| pairs.get(&key).cloned());
            match found {
                Some(value) => {
                    out.insert("result".into(), Field::Str("success".into()));
                    out.insert("value".into(), Field::Str(value));
                }
                None => {
                    out.insert("result".into(), Field::Str("missing".into()));
                }
            }
        }
        // 329-346: the handler's own existence pre-check, then the service's
        // quota-then-write (ExperienceService.cs 622-636: the quota sums the
        // raw pairs and the new pair's units).
        "CREATE" => {
            let key = text("KEY").unwrap_or_default();
            let value = text("VALUE").unwrap_or_default();
            let mut data = state.data.lock().unwrap();
            let exists = data
                .get(&experience)
                .is_some_and(|pairs| pairs.contains_key(&key));
            let size = raw_size(&data, &experience);
            let result = if exists {
                "exists"
            } else if size + units(&key) + units(&value) > knobs.quota {
                "full"
            } else {
                data.entry(experience.clone())
                    .or_default()
                    .insert(key, value);
                "success"
            };
            out.insert("result".into(), Field::Str(result.to_owned()));
        }
        // 348-366: straight to the service, whose own order is missing, the
        // check's mismatch, its quota, then the write (ExperienceService.cs
        // 638-657: the delta subtracts the old value's units alone).
        "UPDATE" => {
            let key = text("KEY").unwrap_or_default();
            let value = text("VALUE").unwrap_or_default();
            let check = text("CHECK").as_deref() == Some("TRUE");
            let original = text("ORIGINAL").unwrap_or_default();
            let mut data = state.data.lock().unwrap();
            let old = data
                .get(&experience)
                .and_then(|pairs| pairs.get(&key))
                .cloned();
            let result = match old {
                None => "missing",
                Some(old) => {
                    if check && old != original {
                        "mismatch"
                    } else {
                        let size = raw_size(&data, &experience);
                        if (size - units(&old)) + units(&value) > knobs.quota {
                            "full"
                        } else {
                            data.entry(experience.clone())
                                .or_default()
                                .insert(key, value);
                            "success"
                        }
                    }
                }
            };
            out.insert("result".into(), Field::Str(result.to_owned()));
        }
        // 397-402: the reported count under the ordinal `success` — the
        // fake's `GetSize`, the raw pairs plus the extra knob.
        "SIZE" => {
            let size = {
                let data = state.data.lock().unwrap();
                knobs.extra + raw_size(&data, &experience)
            };
            out.insert("result".into(), Field::Str("success".into()));
            out.insert("count".into(), Field::Str(size.to_string()));
        }
        _ => return fail(StatusCode::BAD_REQUEST),
    }
    match build_xml_response(&out) {
        Ok(xml) => (
            StatusCode::OK,
            [(header::CONTENT_TYPE, "application/xml")],
            xml.into_bytes(),
        ),
        Err(_) => fail(StatusCode::INTERNAL_SERVER_ERROR),
    }
}

// ── The frame and its run ────────────────────────────────────────────────────

/// The stored part the replay rezzes into: a blank part carrying one running
/// LSL item under the section's experience id and owner, as the region start's
/// own read of the stored scene finds it.
fn replay_part(
    part_id: u128,
    item: Uuid,
    asset: Uuid,
    experience: Uuid,
    owner: Uuid,
) -> ObjectPart {
    let mut part = blank_part();
    part.uuid = Uuid::from_u128(part_id);
    // The host owner the session's door carries: the SL forms' namespace
    // fallback reads it (`LSLSystemAPI.cs` 20448-20451), and the
    // no-experience section's recording names it as the only namespace the
    // store was reached for.
    part.owner_id = owner;
    part.items.push(InventoryItem {
        item_id: item,
        parent_part_id: Uuid::nil(),
        asset_id: asset,
        parent_id: Uuid::nil(),
        inv_type: INV_TYPE_LSL,
        asset_type: 7,
        name: "script".to_owned(),
        description: String::new(),
        creation_date: 0,
        creator_id: Uuid::nil().to_string(),
        xml_creator_data: None,
        owner_id: Uuid::nil(),
        last_owner_id: Uuid::nil(),
        group_id: Uuid::nil(),
        next_permissions: 0,
        current_permissions: 0,
        base_permissions: 0,
        everyone_permissions: 0,
        group_permissions: 0,
        flags: 0,
        // The item's own experience fact: the registration reads it at the
        // start (`thread.rs`'s admission), and the pin reads the inventory
        // item's `ExperienceID` at the call (`PhloxExperienceAdapter.cs`
        // 230-237). Nil for the no-experience section.
        experience_id: experience,
        running: true,
        // Q476's two permission columns, zero as every loaded item carries
        // them; the key-value bodies read no permissions.
        perms_granter: Uuid::nil(),
        perms_mask: 0,
        owner_changed: false,
    });
    part
}

fn replay_frame(part: ObjectPart) -> Arc<TerrainFrame> {
    Arc::new(
        TerrainFrame::with_objects(
            None,
            Arc::new(vec![ObjectGroup {
                from_item_id: Uuid::nil(),
                rez_parameter: None,
                parts: vec![part],
            }]),
            None,
        )
        .unwrap(),
    )
}

/// The configuration the remote connector reads: the section key plural and
/// the service's URI, the shape `remote_config` in `experience.rs`'s tests
/// spells and the shipped includes set.
fn remote_config(uri: &str) -> Config {
    Config::parse(&format!(
        "[Modules]\nExperienceServices = RemoteExperienceServicesConnector\n[ExperienceService]\nExperienceServerURI = {uri}\n"
    ))
    .unwrap()
}

/// One section's replay: what the flow said, what the ran trace carried, and
/// the stub's end state. The keepalives hold the region's services (the doors
/// reach them weakly), the runtime the connector blocks on, the frame and the
/// stub for the length of the comparison.
struct Run {
    says: Vec<(i32, Vec<u8>)>,
    dataservers: usize,
    stored: Vec<(String, String, String)>,
    namespaces: Vec<String>,
    /// Ferroan's own read-back of the settled run: the held session's run
    /// state by name and its posted queue's depth, read off the frame through
    /// [`TerrainFrame::script_session_state`] after the quiet window, and
    /// compared against the recording's `state` and `queue` lines.
    session: Option<(String, usize)>,
    // The keepalives in drop order: the stub and the services (which the
    // doors reach weakly) and the frame go before the runtime, so nothing
    // still holding the connector outlives the runtime its calls block on.
    _stub: Arc<Stub>,
    _services: Arc<RegionServices>,
    _frame: Arc<TerrainFrame>,
    _runtime: tokio::runtime::Runtime,
}

/// One section's whole replay: the stub over its recorded knobs, the client
/// over the stub, the services over the client, the frame over the stored
/// part, the source installed before the script walk, and the section's
/// script started through the worker entry the production frame uses.
fn replay(name: &str) -> Run {
    let recording = key_value_recording();
    let section = recording.section(name);
    let script = recording
        .scripts
        .iter()
        .find(|(tag, _, _, _)| tag == name)
        .unwrap_or_else(|| panic!("the recording holds no {name} script line"));
    let (item, asset) = (script.1, script.2);

    // The part id, distinct per section.
    let part_id = match name {
        "wiki-form" => PART_WIKI_FORM,
        "sl-forms" => PART_SL_FORMS,
        "limits" => PART_LIMITS,
        "quota" => PART_QUOTA,
        "quota-store" => PART_QUOTA_STORE,
        "no-store" => PART_NO_STORE,
        "no-experience" => PART_NO_EXPERIENCE,
        "store-failure" => PART_STORE_FAILURE,
        other => panic!("an unexpected section: {other}"),
    };

    // The session's experience fact: the recording's experience id, nil for
    // the no-experience section, whose prim owner the recording names as the
    // only namespace the store was reached for.
    let (experience, owner) = if name == "no-experience" {
        assert_eq!(
            section.namespaces.len(),
            1,
            "the no-experience section reached more than one namespace"
        );
        (
            Uuid::nil(),
            section.namespaces[0]
                .parse::<Uuid>()
                .unwrap_or_else(|error| panic!("the namespace {:?}: {error}", section.namespaces)),
        )
    } else {
        (recording.experience, Uuid::nil())
    };

    let runtime = tokio::runtime::Builder::new_multi_thread()
        .enable_all()
        .build()
        .unwrap();
    let stub = Stub::new(section.knobs.unwrap_or(Knobs {
        extra: 0,
        quota: i64::from(i32::MAX),
        throwing: false,
    }));
    // The no-store section's `store none` line: the region holds no
    // connector at all, as the pin's module system leaves the interface
    // unregistered. Every other section's client opens over the stub.
    let client = if name == "no-store" {
        None
    } else {
        Some(runtime.block_on(async {
            let (port, _task) = Arc::clone(&stub).spawn().await;
            let client =
                ExperienceClient::open(&remote_config(&format!("http://127.0.0.1:{port}")))
                    .await
                    .unwrap();
            assert!(client.enabled(), "the client did not open over the stub");
            client
        }))
    };

    // The quota section's pre-seeded pair (`RunQuota`), seeded before the
    // walk: the section's swap projects to exactly the quota from it.
    if name == "quota" {
        stub.seed(&experience.to_string(), "a", "1234");
    }

    let services = Arc::new(match &client {
        Some(client) => {
            RegionServices::new().with_experience(client.clone(), runtime.handle().clone())
        }
        None => RegionServices::new(),
    });
    let source = ScriptServiceDoorSource::new(&services);

    let frame = replay_frame(replay_part(part_id, item, asset, experience, owner));
    frame
        .set_service_source(source)
        .unwrap()
        .blocking_wait()
        .unwrap();

    let (sink_tx, rx) = mpsc::channel();
    let sink: RegionSink = Box::new(move |note| {
        let _ = sink_tx.send(note);
    });
    let outcome = frame
        .start_region_script(
            RegionScriptItem {
                item_id: item,
                part_id: Uuid::from_u128(part_id),
                asset_id: asset,
            },
            script_source(name).as_bytes(),
            true,
            sink,
            EngineLayout::new("InWorldz.Phlox"),
        )
        .unwrap()
        .blocking_wait()
        .unwrap();
    assert!(
        matches!(outcome, RegionScriptOutcome::Started { .. }),
        "the {} section did not start: {outcome:?}",
        name
    );

    // The flow's notes: every say and every dataserver event the recording
    // carries, then the quiet window that proves nothing more arrives.
    let (says, dataservers) = collect(&rx, section.says.len(), section.answer_count);
    assert_quiet(&rx);

    // Ferroan's own settled run, read back off the frame while it is still
    // alive: the held session's run state and posted queue depth, the two
    // facts the recording's `state` and `queue` lines carry. The read blocks
    // on the frame and then on the script thread, off the tokio workers, in
    // the order the frame's thread-level replays use.
    let session = frame
        .script_session_state(item)
        .unwrap_or_else(|error| panic!("the frame did not answer the read-back: {error}"));

    let (stored, namespaces) = stub.dump();
    Run {
        says,
        dataservers,
        stored,
        namespaces,
        session,
        _runtime: runtime,
        _services: services,
        _frame: frame,
        _stub: stub,
    }
}

/// Collects the notes until the says and the dataserver events the recording
/// carries have all arrived, or the cap passes. The cap panics with what
/// arrived, so a stalled flow says where it stalled.
fn collect(
    rx: &mpsc::Receiver<RegionNote>,
    want_says: usize,
    want_dataservers: usize,
) -> (Vec<(i32, Vec<u8>)>, usize) {
    let mut says: Vec<(i32, Vec<u8>)> = Vec::new();
    let mut dataservers = 0;
    let until = Instant::now() + KEY_VALUE_WAIT;
    while says.len() < want_says || dataservers < want_dataservers {
        let left = until.saturating_duration_since(Instant::now());
        assert!(
            !left.is_zero(),
            "the flow stalled: {} of {want_says} says and {dataservers} of \
             {want_dataservers} dataservers arrived",
            says.len()
        );
        match rx.recv_timeout(left.min(Duration::from_millis(200))) {
            Ok(RegionNote::Says(more)) => {
                for say in more {
                    says.push((say.channel, say.message));
                }
            }
            Ok(RegionNote::Ran(more)) => {
                dataservers += more
                    .iter()
                    .filter(|(event, ran)| matches!(event, RanEvent::Dataserver) && *ran)
                    .count();
            }
            Ok(RegionNote::Fault(fault)) => panic!("the session faulted: {fault}"),
            Ok(RegionNote::Killed { message }) => panic!("the script was killed: {message}"),
            Err(mpsc::RecvTimeoutError::Timeout) => {}
            Err(mpsc::RecvTimeoutError::Disconnected) => panic!("the sink went away"),
        }
    }
    (says, dataservers)
}

/// The fixed window that proves nothing more arrives: no note but a ran
/// trace inside it.
fn assert_quiet(rx: &mpsc::Receiver<RegionNote>) {
    loop {
        match rx.recv_timeout(KEY_VALUE_QUIET) {
            Ok(RegionNote::Ran(_)) => {}
            Ok(note) => panic!("a note arrived in the quiet window: {note:?}"),
            Err(mpsc::RecvTimeoutError::Timeout) => return,
            Err(mpsc::RecvTimeoutError::Disconnected) => panic!("the sink went away"),
        }
    }
}

// ── The comparison ───────────────────────────────────────────────────────────

/// The verdict the recording's script said off one answer: the tag, the
/// payload's length in UTF-16 units, its first four characters and its last.
/// Every answer this set carries is ASCII, the units, the bytes and the
/// characters agree, and this is the shape the replay's says carry.
fn verdict_of(tag: &str, payload: &[u8]) -> String {
    let text = std::str::from_utf8(payload)
        .unwrap_or_else(|error| panic!("an answer is not utf-8: {error}"));
    let length = text.encode_utf16().count();
    let first: String = text.chars().take(4).collect();
    let last = text.chars().last().expect("an answer is never empty");
    format!("{tag} {length} {first} {last}")
}

/// One section's replay against its recording: every line the replay handles
/// must match, and a line it does not handle fails in the parse above. The
/// tail lines are the accounted pair the module doc names.
fn compare(name: &str, section: &Section, run: &Run) {
    // Every say, byte for byte, in order.
    assert_eq!(
        run.says.len(),
        section.says.len(),
        "the {} section said {} lines, the pin said {}",
        name,
        run.says.len(),
        section.says.len()
    );
    for (index, (got, want)) in run.says.iter().zip(section.says.iter()).enumerate() {
        assert_eq!(got.0, want.0, "say {index} is off a different channel");
        assert_eq!(
            got.1,
            want.1,
            "say {index} differs: the replay said {:?}, the pin said {:?}",
            String::from_utf8_lossy(&got.1),
            String::from_utf8_lossy(&want.1)
        );
    }

    // The ran trace's dataserver count is the recording's answer count.
    assert_eq!(
        run.dataservers, section.answer_count,
        "the ran trace carried {} dataserver events, the recording carries {}",
        run.dataservers, section.answer_count
    );

    // Every recorded answer payload is witnessed through the verdict say
    // derived from it: the payload's length, first four characters and last,
    // said exactly once off channel 0. The verdicts are among the says above,
    // so this is the byte comparison the `answer` lines cannot be run through
    // directly (the replay holds no raw event bytes) — the same seam the
    // notecard replay observes its payloads through.
    for answer in &section.answers {
        let payload = unhex(&answer.hex);
        let verdict = verdict_of(&answer.tag, &payload);
        let count = run
            .says
            .iter()
            .filter(|(channel, bytes)| *channel == 0 && bytes == verdict.as_bytes())
            .count();
        assert_eq!(
            count, 1,
            "the {} answer's verdict '{}' was said {} times",
            answer.tag, verdict, count
        );
    }

    // The store's end state, byte for byte, in the recording's order.
    assert_eq!(
        run.stored.len(),
        section.stored.len(),
        "the store holds {} rows, the recording carries {}",
        run.stored.len(),
        section.stored.len()
    );
    for (index, (got, want)) in run.stored.iter().zip(section.stored.iter()).enumerate() {
        assert_eq!(got, want, "stored row {index} differs");
    }
    assert_eq!(
        run.namespaces, section.namespaces,
        "the namespaces reached differ"
    );

    // The settling tail, compared and not merely accounted: Ferroan's own
    // read-back of the held session answers the recording's `state` and
    // `queue` lines — the run state by name, the leftover queue depth by
    // count — as the frame's thread-level replays read the same two facts
    // (`grid_info_replay.rs`'s `assert_run_settled`, whose `Waiting` and `0`
    // these eight sections carry). A run Ferroan left holding its session in
    // another state, or with events still queued, fails here; so does a run
    // that released a session the recording still holds.
    let (runstate, queue) = run.session.as_ref().unwrap_or_else(|| {
        panic!(
            "the {} section's Ferroan run left no held session, and the recording holds one",
            name
        )
    });
    assert_eq!(
        runstate, &section.state,
        "the {} section's Ferroan run state is not the recorded one",
        name
    );
    assert_eq!(
        *queue, section.queue,
        "the {} section's Ferroan run left a different queue depth",
        name
    );
}

// ── The tests ────────────────────────────────────────────────────────────────

/// The recording is the pin's, it is of the Phlox engine, it is of the eight
/// scripts whose hashes the parse above tied to their inputs, and its digest
/// covers it.
#[test]
fn the_recording_is_the_pins_and_of_these_scripts() {
    let recording = key_value_recording();
    assert_eq!(recording.sections.len(), SECTIONS.len());
    for (index, name) in SECTIONS.iter().enumerate() {
        assert_eq!(recording.sections[index].name, *name);
        let hash = &recording.scripts[index].3;
        assert_eq!(hash.len(), 64, "the {} hash is not sha256", name);
    }
}

/// One section against its recording: the shared shape of the eight below,
/// each its own test so a failure names its section.
fn replay_and_compare(name: &str) {
    let recording = key_value_recording();
    let section = recording.section(name).clone();
    let run = replay(name);
    compare(name, &section, &run);
}

#[test]
fn the_wiki_form_section_matches_the_pin_recording() {
    replay_and_compare("wiki-form");
}

#[test]
fn the_sl_forms_section_matches_the_pin_recording() {
    replay_and_compare("sl-forms");
}

#[test]
fn the_limits_section_matches_the_pin_recording() {
    replay_and_compare("limits");
}

#[test]
fn the_quota_section_matches_the_pin_recording() {
    replay_and_compare("quota");
}

#[test]
fn the_quota_store_section_matches_the_pin_recording() {
    replay_and_compare("quota-store");
}

#[test]
fn the_no_store_section_matches_the_pin_recording() {
    replay_and_compare("no-store");
}

#[test]
fn the_no_experience_section_matches_the_pin_recording() {
    replay_and_compare("no-experience");
}

#[test]
fn the_store_failure_section_matches_the_pin_recording() {
    replay_and_compare("store-failure");
}
