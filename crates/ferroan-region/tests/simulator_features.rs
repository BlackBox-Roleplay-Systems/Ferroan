// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

//! The `SimulatorFeatures` capability against `fixtures/simulator-features`, the
//! recording `tools/simulator-features-oracle` writes at Pin10
//! `7dbaf74dd6d4c520d31875b7e37a31fade29323a` from the pin's own
//! `SimulatorFeaturesModule` — the assembly `OpenSim.Region.ClientStack.LindenCaps`
//! ships, not a file compiled in beside the oracle.
//!
//! Every case is replayed here through the production path and nothing else: the
//! grant set [`caps_policy::cap_grants`] builds, a [`CapsRegistry`] over a real
//! loopback listener, one agent registered against it, the viewer's seed asking
//! for the name and for the flags it wants, and the URL the seed answers posted
//! to over HTTP. The bytes compared are the pin's, recorded by the oracle; nothing
//! here is compared against a Ferroan round trip.
//!
//! One test goes past the recording to the region's own construction: it resolves
//! an ini carrying `[SimulatorFeatures] ExportSupported = true`, builds the
//! [`SimulationState`] the way the region does and serves the store that state
//! filled, so the fill inside the constructor is witnessed and not assumed. Every
//! other row in this file drives a store the test filled itself, and a
//! constructor that stopped filling it would leave them all green.
//!
//! Four rows are compared **byte for byte** ([`BYTE_EXACT_REQUESTS`] and
//! [`BYTE_EXACT_STORE_ROWS`]): they are the rows whose store holds nothing but
//! what both sides write, so the pin's full default set is not in them and the
//! seven keys Ferroan states nothing for cannot hide a difference. The rest
//! are compared as documents: the recorded body parsed with the keys
//! [`OMITTED`] and [`OMITTED_EXTRAS`] name taken out, then the whole tree,
//! order included, against what Ferroan answers **with nothing taken out of
//! it**, and with every one of those keys asserted absent from the answer.
//! Both tables are asserted against the recording on every row, so a key the
//! pin states that this table does not name reddens the run instead of
//! disappearing from it.
//!
//! The removal is on the recording's side alone, and that asymmetry is the
//! point. Taking the same keys out of both sides lets a handler advertise one
//! it has no code for and pass every row, because the removal hides the
//! advertisement on the side being measured; the served side is compared
//! complete, so a key Ferroan states that neither table names is a difference
//! and not a removal.

use std::sync::Arc;
use std::sync::Mutex;

use axum::http::StatusCode;
use axum::http::header::CONTENT_TYPE;
use ferroan_client::{CapExchange, CapService, CapsRegistry};
use ferroan_llsd::{Llsd, Map, from_xml, to_xml};
use ferroan_region::caps_policy;
use ferroan_region::config::RegionConfig;
use ferroan_region::simulation::SimulationState;
use ferroan_region::simulator_features::{SIMULATOR_FEATURES_CAP, SimulatorFeaturesCaps};
use ferroan_scene::features::{SimulatorFeatures, SimulatorFeaturesConfig};
use serde_json::Value;
use sha2::{Digest, Sha256};
use tokio::net::TcpListener;
use uuid::Uuid;

/// The pin the recording is of (`docs/REFERENCES.md`, `OpenSim-Tranquillity`).
const PIN: &str = "7dbaf74dd6d4c520d31875b7e37a31fade29323a";

/// The agent the oracle registered every module against, and the one whose id
/// the handler writes into `destination-guide-url`. Fixed so the replaced URL is
/// a literal on both sides.
const AGENT: &str = "00000000-0000-0000-0000-000000000918";

const RECORDING: &str = include_str!("../../../fixtures/simulator-features/cases.json");
const REVISION: &str = include_str!("../../../fixtures/simulator-features/revision.txt");
const DIGEST: &str = include_str!("../../../fixtures/simulator-features/digest.txt");

/// The keys the pin's default set states and Ferroan states nothing for, each
/// with the reason. The first four are top-level, the last under
/// `OpenSimExtras`.
///
/// `LSLSyntaxId` is the one whose presence the pin's own answer decides: 184–185
/// writes it only when `m_doScriptSyntax` is on and the cached UUID is not zero,
/// and the UUID comes from a `ScriptSyntax.xml` read out of the working directory
/// (450–493). Ferroan ships no such file, so the key is absent here and the
/// `script-syntax-file-present` row is the one that measures its presence.
const OMITTED: [(&str, &str); 5] = [
    (
        "AnimatedObjects",
        "no animated-object subsystem in the tree: no hit for `AnimatedObject`, \
         for either member of the map the pin writes, or for 150000 as a \
         triangle count",
    ),
    (
        "LSLSyntaxId",
        "the script-syntax leg is the phase 6 plan's question 11 and P6.47's own \
         row excludes it; Ferroan ships no `ScriptSyntax.xml`",
    ),
    (
        "MaxTextureResolution",
        "no texture-resolution bound anywhere in the tree, so stating one would \
         name a ceiling nothing enforces",
    ),
    (
        "MeshUploadEnabled",
        "the one key where Ferroan's behaviour is the pin's opposite: \
         `fetch_caps.rs` refuses the viewer's mesh-upload POST with \"mesh upload \
         is not stored\" (D60), and stating `true` would advertise a refusal the \
         region makes",
    ),
    ("MirrorsEnabled", "no mirror subsystem in the tree"),
];

/// The keys under `OpenSimExtras` the pin states and Ferroan does not.
const OMITTED_EXTRAS: [(&str, &str); 2] = [
    (
        "AvatarSkeleton",
        "no hit for the key or for an avatar-skeleton subsystem",
    ),
    (
        "AnimationSet",
        "the pin's 218 advertises the viewer's `animset` upload, taken at \
         `BunchOfCaps.cs` 714-719 as `CustomInventoryType.AnimationSet` and \
         `CustomAssetType.AnimationSet`, both 0x60 (`CustomTypes.cs` 30-40), \
         and `fetch_caps.rs`'s `upload_kind` has no case for it: the POST is \
         refused with \"this upload type is not served by this capability\". \
         The scene's own `AnimationSet` struct is an object-animation \
         subsystem on the frame and not that upload",
    ),
];

/// The request rows whose bodies Ferroan writes byte for byte: the store holds
/// nothing but what both sides put in it, so the pin's default set is not in the
/// document and no omission can hide behind the comparison. The third one,
/// `get-tpbr-over-an-uninitialised-store`, needs a seed that carries `VTPBR` and
/// is driven on its own below.
const BYTE_EXACT_REQUESTS: [&str; 2] = ["get-over-an-uninitialised-store", "post-is-404"];

/// The store rows whose documents Ferroan writes byte for byte, for the same
/// reason: a module nothing has initialised, so the only key in either document
/// is the one the row itself writes.
const BYTE_EXACT_STORE_ROWS: [&str; 2] = [
    "add-feature-on-an-empty-store",
    "add-extra-on-an-empty-store",
];

/// The content type every row carries. The handler sets none (356–357 set only
/// the buffer and the status), so the pin's HTTP layer writes its own default
/// beside the body and the recording read that default off the pinned assembly
/// rather than taking it from the handler.
const DEFAULT_CONTENT_TYPE: &str = "text/html;charset=UTF-8";

fn document() -> Value {
    serde_json::from_str(RECORDING).expect("the recording parses")
}

/// The recording is what the pinned oracle wrote at Pin10: its digest is the
/// SHA-256 of `cases.json`'s own bytes, and `revision.txt` names the revision.
#[test]
fn the_recording_is_what_the_pin_wrote() {
    let bytes = RECORDING.as_bytes();
    let digest = format!("{:x}", Sha256::digest(bytes));
    assert_eq!(
        DIGEST.trim(),
        digest,
        "fixtures/simulator-features/cases.json is not the file the pinned oracle wrote"
    );
    assert_eq!(REVISION.trim(), PIN, "the recording is of a different pin");
    assert_eq!(
        document()["revision"].as_str(),
        Some(PIN),
        "the recording's own revision header does not name Pin10"
    );
}

fn section(name: &str) -> Vec<Value> {
    document()
        .get(name)
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_else(|| panic!("the recording has no {name} rows"))
}

fn row(list: &str, name: &str) -> Value {
    section(list)
        .into_iter()
        .find(|case| case["name"].as_str() == Some(name))
        .unwrap_or_else(|| panic!("the recording has no {list} row {name}"))
}

fn text<'a>(value: &'a Value, name: &'a str) -> &'a str {
    value.get(name).and_then(Value::as_str).unwrap_or("")
}

fn flag(value: &Value, name: &str) -> bool {
    value
        .get(name)
        .and_then(Value::as_bool)
        .unwrap_or_else(|| panic!("the recording's {name} is not a boolean"))
}

fn string_list(value: &Value, name: &str) -> Vec<String> {
    value
        .get(name)
        .and_then(Value::as_array)
        .unwrap_or_else(|| panic!("the recording's {name} is not an array"))
        .iter()
        .map(|item| {
            item.as_str()
                .unwrap_or_else(|| panic!("the recording's {name} holds a non-string"))
                .to_owned()
        })
        .collect()
}

// ------------------------------------------------------------------ the door

/// A region's cap chain over one feature store, served on a real listener, with
/// one agent registered against it. The grant set, the registry, the service and
/// the bind are the four the region's own startup makes; nothing here builds a
/// handler by hand.
async fn region(features: SimulatorFeatures) -> Served {
    region_store(Arc::new(Mutex::new(features))).await
}

/// The same chain over a store the caller already holds, which is what lets a
/// test serve the store the region's own state built rather than one it filled
/// by hand. The four steps below are the region's own startup's and in the same
/// order.
async fn region_store(store: Arc<Mutex<SimulatorFeatures>>) -> Served {
    let server = config();
    let grants = caps_policy::cap_grants(&server).expect("grants");
    assert!(
        grants.contains(SIMULATOR_FEATURES_CAP),
        "cap_grants does not grant {SIMULATOR_FEATURES_CAP}, so no seed would answer the name"
    );

    let listener = TcpListener::bind("127.0.0.1:0").await.expect("bind");
    let port = listener.local_addr().expect("port").port();
    let base = format!("http://127.0.0.1:{port}");
    let caps = Arc::new(SimulatorFeaturesCaps::new());
    let service = caps.service();
    let registry =
        CapsRegistry::with_grants(&base, grants, Some(Arc::clone(&service))).expect("registry");
    caps.bind(Arc::clone(&store), registry.clone());

    let seed_path = "/CAPS/q918replay00000000000000000/".to_owned();
    let agent = Uuid::parse_str(AGENT).expect("the recording's agent");
    registry
        .register_agent(&seed_path, agent)
        .expect("register");
    let serving = registry.clone();
    tokio::spawn(async move {
        axum::serve(listener, serving.router())
            .await
            .expect("serve");
    });

    Served {
        base,
        seed_path,
        agent,
        registry,
        store,
        service,
        http: client(),
    }
}

fn client() -> reqwest::Client {
    reqwest::Client::builder()
        .redirect(reqwest::redirect::Policy::none())
        .build()
        .expect("client")
}

struct Served {
    base: String,
    /// The path the agent was registered under, which is where the viewer's seed
    /// goes. It is per region and not a constant: the registry refuses a second
    /// agent on a path already taken, and every test below builds its own region.
    seed_path: String,
    agent: Uuid,
    /// The registry the agent above is registered in, held so a case can put a
    /// **second** seed on the same agent. One agent holding two registrations is
    /// not a curiosity of the test rig: `crates/ferroan-region/src/simulation.rs`
    /// 1469 registers `/CAPS/{caps_path}0000/` for an agent that may already hold
    /// one, and `register_agent` refuses only a duplicate `seed_path`, never a
    /// duplicate agent.
    registry: CapsRegistry,
    store: Arc<Mutex<SimulatorFeatures>>,
    service: CapService,
    http: reqwest::Client,
}

/// The viewer's seed: the names it asks for, and the URL the region answers for
/// the one this file is about. `VTPBR` in the list is the pin's own way of
/// setting `CapsFlags.TPBR` (`BunchOfCaps.cs` 385–396), which is what the
/// handler's two PBR keys read.
async fn seed_url(served: &Served, names: &[&str]) -> String {
    seed_url_at(served, &served.seed_path, names).await
}

/// The same seed against another of the agent's registered paths, which is what
/// a child reuse leaves behind: each registration mints its own granted URLs and
/// carries its own seed flags, and `VTPBR` on one of them must reach the handler
/// behind that one and not the other's.
async fn seed_url_at(served: &Served, path: &str, names: &[&str]) -> String {
    let mut request = String::from("<llsd><array>");
    for name in names {
        request.push_str("<string>");
        request.push_str(name);
        request.push_str("</string>");
    }
    request.push_str("</array></llsd>");
    let seed = served
        .http
        .post(format!("{}{}", served.base, path))
        .header(CONTENT_TYPE, "application/llsd+xml")
        .body(request)
        .send()
        .await
        .expect("seed");
    assert_eq!(seed.status(), StatusCode::OK, "the seed was refused");
    let bytes = seed.bytes().await.expect("seed body");
    let parsed = from_xml(&bytes).expect("the seed is LLSD");
    let Llsd::Map(entries) = parsed else {
        panic!("the seed answers a map");
    };
    entries
        .get(SIMULATOR_FEATURES_CAP)
        .unwrap_or_else(|| panic!("the seed answers no {SIMULATOR_FEATURES_CAP} URL"))
        .to_osd_string()
        .to_owned()
}

struct Reply {
    status: StatusCode,
    content_type: String,
    /// Every header the layer wrote, and not only the content type above. A cap
    /// handler answers through a `CapAnswer`, which carries no header field, so
    /// the one answer in this file that does carry headers is the preflight the
    /// caps layer answers for itself before a handler is looked up.
    headers: axum::http::HeaderMap,
    body: Vec<u8>,
}

async fn get(served: &Served, url: &str) -> Reply {
    send(served, url, "GET").await
}

async fn post(served: &Served, url: &str) -> Reply {
    send(served, url, "POST").await
}

async fn send(served: &Served, url: &str, method: &str) -> Reply {
    let sent = served
        .http
        .request(
            reqwest::Method::from_bytes(method.as_bytes()).expect("a method"),
            url,
        )
        .body(String::new())
        .send()
        .await
        .expect("the request");
    let status = sent.status();
    let headers = sent.headers().clone();
    let content_type = headers
        .get(CONTENT_TYPE)
        .and_then(|value| value.to_str().ok())
        .unwrap_or_default()
        .to_owned();
    let body = sent.bytes().await.expect("body").to_vec();
    Reply {
        status,
        content_type,
        headers,
        body,
    }
}

// ------------------------------------------------------------- the comparison

/// A serialised document read for a comparison, with [`OMITTED`] and
/// [`OMITTED_EXTRAS`] taken out of the **recording** and asserted absent from
/// **the answer**.
///
/// The two sides are not treated alike, and the asymmetry is the finding this
/// closes. Taking the same keys out of both let a handler advertise one it has
/// no code for and pass every row, because the removal hid the advertisement on
/// the side being measured. The served document is compared complete, so a key
/// Ferroan states that neither table names is a difference and not a removal,
/// and the served side's assertion is the check on `AnimationSet` and the one
/// `MeshUploadEnabled`'s reason in [`OMITTED`] names: a key the region refuses
/// must not appear in what it answers.
///
/// Nothing here asserts that an omitted key was in the recording:
/// [`pins_document`] does that, where a key this table does not name cannot
/// leave quietly.
///
/// `LSLSyntaxId` is the one key whose presence the recording decides, so on a
/// row that does not expect it its presence is a failure on either side and not
/// a removal.
fn comparison_document(body: &[u8], expects_lsl_syntax: bool, reference: bool) -> Llsd {
    let mut tree = from_xml(body).unwrap_or_else(|error| panic!("a body does not parse: {error}"));
    let Llsd::Map(map) = &mut tree else {
        panic!("a document is a map");
    };
    for (key, reason) in OMITTED {
        if key == "LSLSyntaxId" && !expects_lsl_syntax {
            assert!(
                !map.contains_key(key),
                "a document states LSLSyntaxId on a row that does not expect it"
            );
        }
        if reference {
            map.shift_remove(key);
        } else {
            assert!(
                !map.contains_key(key),
                "the answer states {key}, which Ferroan has no code for: {reason}"
            );
        }
    }
    if let Some(Llsd::Map(extras)) = map.get_mut(ferroan_scene::features::OPEN_SIM_EXTRAS) {
        for (key, reason) in OMITTED_EXTRAS {
            if reference {
                extras.shift_remove(key);
            } else {
                assert!(
                    !extras.contains_key(key),
                    "the answer states {key} under OpenSimExtras, which Ferroan has no code \
                     for: {reason}"
                );
            }
        }
    }
    tree
}

/// The recording's own body, with the removal of every omitted key asserted
/// against the key lists the row itself recorded: a key the pin states that this
/// table does not name reddens the run here rather than disappearing from the
/// comparison below it, and a key the pin stopped stating reddens it too.
fn pins_document(case: &Value, expects_lsl_syntax: bool) -> Llsd {
    let stated = recorded_keys(case, "keys");
    let stated_extras = recorded_keys(case, "extras_keys");
    for (key, reason) in OMITTED {
        if key == "LSLSyntaxId" {
            assert_eq!(
                stated.iter().any(|held| held.as_str() == key),
                expects_lsl_syntax,
                "{}: the recording's LSLSyntaxId presence is not what the row expects",
                case["name"].as_str().unwrap_or_default()
            );
            continue;
        }
        assert!(
            stated.iter().any(|held| held.as_str() == key),
            "{key} is not in the pin's document, and it is in the omission table: {reason}"
        );
    }
    for (key, reason) in OMITTED_EXTRAS {
        assert!(
            stated_extras.iter().any(|held| held.as_str() == key),
            "{key} is not under OpenSimExtras, and it is in the omission table: {reason}"
        );
    }
    comparison_document(text(case, "body").as_bytes(), expects_lsl_syntax, true)
}

fn ours(store: &SimulatorFeatures) -> Llsd {
    Llsd::Map(store.get_features())
}

impl Served {
    /// What the store holds, which is the document the cap answers from a copy
    /// of. The copy's independence is measured by the store row below and not
    /// conflated with this comparison.
    fn document(&self) -> Llsd {
        ours(&self.store.lock().expect("store"))
    }
}

fn map_of(tree: &Llsd) -> &Map {
    match tree {
        Llsd::Map(map) => map,
        other => panic!("expected a map, found {other:?}"),
    }
}

// ---------------------------------------------------------------- the default

/// The default set the pin's `Initialise` (78–89) fills through
/// `AddDefaultFeatures` (172–230), one recorded shape of `[SimulatorFeatures]`
/// at a time, against what [`SimulatorFeatures::add_default_features`] writes
/// for the same shape.
///
/// The comparison is the whole document: keys, their order, their types and
/// their values, with the recording's [`OMITTED`] and [`OMITTED_EXTRAS`] keys
/// taken out of the recording alone and their presence there asserted, against
/// the complete document Ferroan writes. A figure Ferroan restated instead of
/// reading from its own enforcement point turns this red, as does a key stated
/// where the pin states none.
#[test]
fn the_default_set_is_the_pins_minus_what_ferroan_has_no_source_for() {
    let cases = [
        ("no-section", None),
        ("section-without-the-key", None),
        ("export-supported-true", Some(true)),
        ("export-supported-false", Some(false)),
        ("script-syntax-false", None),
    ];
    for (name, export_supported) in cases {
        let case = row("defaults", name);
        let config = SimulatorFeaturesConfig {
            export_supported: export_supported.unwrap_or(false),
        };
        let mut features = SimulatorFeatures::new();
        features.add_default_features(&config);
        let document = ours(&features);
        assert_recording_is_self_consistent(&case);
        assert_eq!(
            pins_document(&case, false),
            document,
            "the {name} default set differs from the pin's"
        );
        assert_document(&case, &document);
    }
}

/// The two rows the default set cannot answer: the one whose value Nini refuses,
/// where the pin's `Initialise` throws and fills nothing at all, and the one
/// where a `ScriptSyntax.xml` is in the working directory and the pin states
/// `LSLSyntaxId` and registers a second cap.
#[test]
fn the_two_default_rows_ferroan_does_not_reproduce() {
    // `ExportSupported = maybe`: 82's `GetBoolean` throws, so 88's
    // `AddDefaultFeatures` never runs and the module's map stays empty. The
    // recording says exactly that — no body, no keys, and the exception type.
    let refused = row("defaults", "export-supported-not-a-boolean");
    assert!(!flag(&refused, "initialised"));
    assert_eq!(
        text(&refused, "exception"),
        "System.ArgumentException",
        "the recorded exception is not the one Nini throws"
    );
    assert!(
        refused.get("body").is_none() || text(&refused, "body").is_empty(),
        "a refused Initialise recorded a body"
    );
    for list in [
        "keys",
        "entries",
        "extras_keys",
        "extras_entries",
        "body",
        "body_bytes",
    ] {
        assert!(
            refused.get(list).is_none(),
            "a refused Initialise recorded {list}, and the throw leaves it before \
             the defaults are filled"
        );
    }

    // Ferroan's own answer to the same ini is a refusal to start rather than a
    // throw out of a module, and it is the same answer in effect: no region
    // comes up carrying a half-filled feature map.
    let server = ferroan_config::Config::parse(
        "[Network]\nhttp_listener_port=9100\nbind_ip_address=127.0.0.2\n\
         [GridService]\nGridServerURI=http://127.0.0.1:8003\n\
         [PresenceService]\nPresenceServerURI=http://127.0.0.1:8003\n\
         [GridUserService]\nGridUserServerURI=http://127.0.0.1:8003\n\
         [Map]\nGenerateMaptiles=false\n[SimulatorFeatures]\nExportSupported = maybe\n",
    )
    .expect("the ini parses");
    let regions = ferroan_config::Config::parse(
        "[Ferroan Test]\nRegionUUID=6d1a7f4e-0c3b-4f53-9a1e-5f0e3c2a9b01\n\
         Location=1000,1001\nInternalAddress=127.0.0.1\nInternalPort=9100\n\
         ExternalHostName=127.0.0.1\n",
    )
    .expect("the region ini parses");
    let resolved = RegionConfig::from_configs(&server, &regions);
    assert!(
        resolved.is_err(),
        "a value Nini refuses was accepted: the pin throws and fills nothing"
    );

    // The shipped region's own answer to the same section: the section absent,
    // or present without the key, is the field initialiser's `false` (68), and
    // [`ferroan_region::config`]'s read gives the same for a key that is not
    // there.
    let shipped = ferroan_config::Config::parse(
        "[Network]\nhttp_listener_port=9100\nbind_ip_address=127.0.0.2\n\
         [GridService]\nGridServerURI=http://127.0.0.1:8003\n\
         [PresenceService]\nPresenceServerURI=http://127.0.0.1:8003\n\
         [GridUserService]\nGridUserServerURI=http://127.0.0.1:8003\n\
         [Map]\nGenerateMaptiles=false\n",
    )
    .expect("the ini parses");
    let resolved =
        RegionConfig::from_configs(&shipped, &regions).expect("the shipped ini resolves");
    assert!(
        !resolved.simulator_features.export_supported,
        "the shipped region states the export key, and the pin's initialiser is false"
    );
}

/// The script-syntax row: the pin states `LSLSyntaxId` and registers `LSLSyntax`
/// beside `SimulatorFeatures` when a `ScriptSyntax.xml` is in the working
/// directory, and Ferroan states neither. The difference is the one key and the
/// one name, and this is the measure of it.
#[test]
fn the_script_syntax_row_adds_one_key_and_one_cap() {
    let case = row("defaults", "script-syntax-file-present");
    let mut features = SimulatorFeatures::new();
    features.add_default_features(&SimulatorFeaturesConfig::default());
    let document = ours(&features);
    assert_recording_is_self_consistent(&case);
    assert_eq!(
        pins_document(&case, true),
        document,
        "the syntax row's default set differs beyond LSLSyntaxId"
    );
    assert_document(&case, &document);

    assert!(
        string_list(&case, "keys").contains(&"LSLSyntaxId".to_owned()),
        "the recorded document carries no LSLSyntaxId, so the row measures nothing"
    );
    let caps = string_list(&case, "caps");
    assert_eq!(
        caps,
        vec!["LSLSyntax".to_owned(), "SimulatorFeatures".to_owned()],
        "the registration the syntax file turns on is not the one recorded"
    );
    assert_eq!(
        text(&case, "syntax_id_after"),
        "3c5411df-387f-39c3-345f-4e1b7c7e7c45",
        "the cached UUID is not the file's first line"
    );
    assert_eq!(
        case["syntax_xml_bytes"].as_i64(),
        Some(60),
        "the cached syntax document is not the size the row recorded"
    );

    // Ferroan registers one name and states one key fewer, and the grant set is
    // the witness of the first: `LSLSyntax` is not in it, so no seed could answer
    // the name even if a region wanted to.
    let grants = caps_policy::cap_grants(&config()).expect("grants");
    assert!(
        !grants.contains("LSLSyntax"),
        "Ferroan grants LSLSyntax, which the pin registers only with a syntax file"
    );
    assert!(
        features.try_get_feature("LSLSyntaxId").is_none(),
        "Ferroan states LSLSyntaxId with no syntax file to read it from"
    );
}

// ------------------------------------------------------------- registration

/// What `RegisterCaps` (232–246) leaves behind: the names, the shape of the path
/// each is reached at, and whether the listener holds a handler for it. The path
/// itself is minted by `UUID.Random()` (235) and the recording masks it, so the
/// shape is what is compared and not the value.
#[test]
fn the_registration_names_one_cap_at_a_uuid_shaped_path() {
    for name in ["initialised-no-syntax-file", "uninitialised"] {
        let case = row("registration", name);
        let initialised = flag(&case, "initialised");
        assert_eq!(
            string_list(&case, "caps"),
            vec![SIMULATOR_FEATURES_CAP.to_owned()],
            "the {name} registration left names the pin does not"
        );
        assert!(
            flag(&case, "path_is_uuid_shape"),
            "the {name} path is not UUID shaped"
        );
        assert_eq!(
            case["path_length"].as_i64(),
            Some(37),
            "the {name} path length moved"
        );
        assert!(
            flag(&case, "listener_has_every_path"),
            "the {name} registration left a path the listener holds no handler for"
        );
        // Both statics the syntax leg caches in are zero before any row runs, so
        // neither of these two registrations saw a syntax file.
        assert_eq!(
            text(&case, "syntax_id_before"),
            "00000000-0000-0000-0000-000000000000"
        );
        assert_eq!(text(&case, "syntax_xml_before"), "null");
        assert_eq!(
            case["syntax_file_present"].as_bool(),
            Some(false),
            "a registration row wrote a syntax file"
        );
        assert_eq!(
            case["paths"][SIMULATOR_FEATURES_CAP].as_str(),
            Some("/<uuid>"),
            "the recorded path is not the masked shape"
        );
        assert_eq!(
            initialised,
            name == "initialised-no-syntax-file",
            "the row's own name and its `initialised` disagree"
        );
    }

    // Ferroan's registry mints the same shape: the seed answers a URL on this
    // region's listener and past the seed path, and `the_cap_answers_a_viewer_s_get`
    // below drives one.
}

// -------------------------------------------------------------- the requests

/// The store a **running region** answers from. Every other test in this file
/// builds a `SimulatorFeatures` by hand and calls `add_default_features` itself,
/// so none of them drives the line that fills the region's own store: the pin's
/// `Initialise` (78–89) reads `[SimulatorFeatures]` and then fills the defaults
/// (88), and `SimulationState::new` does the same two steps in that order with
/// the region's resolved config. This test takes the state the way the region
/// builds it, from an ini carrying `ExportSupported = true`, and drives the
/// document a viewer is answered with out of that state's own store.
///
/// It is red if the fill is deleted, if a default config is passed in place of
/// the region's, or if the config read loses the section: the first two empty the
/// served document and the third drops the one extra the section moves.
#[tokio::test]
async fn the_regions_own_state_fills_the_store_the_cap_answers_from() {
    let server = ferroan_config::Config::parse(
        "[Network]\nhttp_listener_port=9100\nbind_ip_address=127.0.0.2\n\
         [GridService]\nGridServerURI=http://127.0.0.1:8003\n\
         [PresenceService]\nPresenceServerURI=http://127.0.0.1:8003\n\
         [GridUserService]\nGridUserServerURI=http://127.0.0.1:8003\n\
         [Map]\nGenerateMaptiles=false\n\
         [SimulatorFeatures]\nExportSupported = true\n",
    )
    .expect("the ini parses");
    let regions = ferroan_config::Config::parse(
        "[Ferroan Test]\nRegionUUID=6d1a7f4e-0c3b-4f53-9a1e-5f0e3c2a9b01\n\
         Location=1000,1001\nInternalAddress=127.0.0.1\nInternalPort=9100\n\
         ExternalHostName=127.0.0.1\n",
    )
    .expect("the region ini parses");
    let config = RegionConfig::from_configs(&server, &regions).expect("the ini resolves");
    assert!(
        config.simulator_features.export_supported,
        "the config the region resolved lost the section's value, so the state \
         below cannot witness the fill"
    );

    // Nothing admits an agent in this test, so the receiving end is not held;
    // `SimulationState::new` only stores the sender.
    let (agents, _accepted) = tokio::sync::mpsc::channel(4);
    let state = SimulationState::new(
        &config,
        CapsRegistry::new("http://127.0.0.1:9").expect("a registry"),
        agents,
    );
    let store = state.features();

    // The store is filled before any request arrives, and filled with the pin's
    // set and the region's own extra. `MaxAgentGroups` stands for the default
    // set because the state reads it from the module that enforces it and not
    // from a second literal.
    let held = store.lock().expect("store").get_features();
    assert_eq!(
        held.get("MaxAgentGroups"),
        Some(&Llsd::Integer(60)),
        "the region's own state did not fill the default set"
    );
    assert_eq!(
        held.get("OpenSimExtras")
            .and_then(Llsd::as_map)
            .and_then(|extras| extras.get("ExportSupported")),
        Some(&Llsd::Boolean(true)),
        "the region's config asked for the export extra and the state's store \
         does not hold it"
    );
    drop(held);

    // And the document a viewer is answered with is the pin's own for the same
    // section, served from that same store and not from a copy of it.
    let served = region_store(Arc::clone(&store)).await;
    let url = seed_url(&served, &[SIMULATOR_FEATURES_CAP]).await;
    let reply = get(&served, &url).await;
    assert_eq!(
        reply.status,
        StatusCode::OK,
        "the region's store answered 404"
    );
    assert_eq!(
        reply.content_type, DEFAULT_CONTENT_TYPE,
        "the content type is not the layer default the pin's rows carry"
    );
    let case = row("defaults", "export-supported-true");
    assert_recording_is_self_consistent(&case);
    let answered = comparison_document(&reply.body, false, false);
    assert_eq!(
        pins_document(&case, false),
        answered,
        "the document the running region answers differs from the pin's for the \
         same section"
    );
    assert_document(&case, &answered);
}

/// The cap's answer for every shape of request the pin's handler branches on,
/// driven over a real listener: the viewer seeds for the name, is answered with
/// its URL, and sends the request there.
///
/// The filled-store rows are compared as documents with the recording's
/// omissions taken out and the answer's asserted free of them; the three
/// byte-exact ones are compared as bytes.
#[tokio::test]
async fn the_cap_answers_a_viewer_s_get() {
    let mut filled = SimulatorFeatures::new();
    filled.add_default_features(&SimulatorFeaturesConfig::default());
    let served = region(filled).await;
    // What the store holds before any request arrives. The handler answers from a
    // copy (331) and writes the two PBR keys on that copy, so nothing below
    // reaches the store and this is the witness of it: the document is compared
    // whole at the end, not key by key.
    let untouched = served.document();

    // A GET with no `TPBR` in the seed: the two PBR keys are not written (330).
    let url = seed_url(&served, &[SIMULATOR_FEATURES_CAP]).await;
    let reply = get(&served, &url).await;
    let case = row("requests", "get-no-tpbr");
    assert_reply_matches(&case, &reply);
    assert!(
        !map_of(&from_xml(&reply.body).expect("the reply parses"))
            .contains_key("PBRMaterialSwatchEnabled"),
        "a viewer that did not ask for terrain PBR was told it is on"
    );

    // The same GET with `VTPBR` in the seed: 332–333 write the two booleans on
    // the copy, so the store is unchanged and a second viewer without the flag
    // still gets no PBR keys.
    let pbr_url = seed_url(&served, &[SIMULATOR_FEATURES_CAP, "VTPBR"]).await;
    let reply = get(&served, &pbr_url).await;
    let case = row("requests", "get-tpbr");
    assert_reply_matches(&case, &reply);
    let tree = from_xml(&reply.body).expect("the reply parses");
    let map = map_of(&tree);
    assert_eq!(
        map.get("PBRMaterialSwatchEnabled"),
        Some(&Llsd::Boolean(true))
    );
    assert_eq!(map.get("PBRTerrainEnabled"), Some(&Llsd::Boolean(true)));
    assert!(
        served
            .store
            .lock()
            .expect("store")
            .try_get_feature("PBRMaterialSwatchEnabled")
            .is_none(),
        "the handler wrote the PBR keys into the store and not into its copy"
    );
    assert!(
        served
            .store
            .lock()
            .expect("store")
            .try_get_feature("PBRTerrainEnabled")
            .is_none(),
        "the handler wrote PBRTerrainEnabled into the store and not into its copy"
    );

    // Any method but GET is the 404 with no body (322–326).
    let reply = post(&served, &url).await;
    let case = row("requests", "post-is-404");
    assert_reply(&reply, &case);
    assert_eq!(reply.status, StatusCode::NOT_FOUND);
    assert!(reply.body.is_empty());

    // Two seeds, two GETs and a POST later the store is exactly what it was
    // before any of them: the PBR keys went on the handler's copy and the 404
    // wrote nothing.
    assert_eq!(
        served.document(),
        untouched,
        "a request reached the store, and the handler answers from a copy of it"
    );
}

/// One agent, two seeds, and each GET reads the flags of the seed it came from.
///
/// `register_agent` refuses a duplicate `seed_path` and nothing else, so one
/// agent holds two registrations whenever a child reuse registers a second seed
/// for it (`crates/ferroan-region/src/simulation.rs` 1469), and each
/// registration carries its own `CapsState` and its own seed flags. The pin's
/// handler is a closure over the `Caps` object `RegisterCaps` was handed
/// (`SimulatorFeaturesModule.cs` 232–238) and 330 reads *that* object's
/// `CapsFlags.TPBR`, so the two PBR keys belong to the viewer that asked for
/// them on that seed and to no other.
///
/// A read keyed on the agent answers both GETs from whichever registration it
/// finds first. This reddens that: the first URL is requested before the second
/// seed is sent and again after it, so a flag that landed on the agent rather
/// than on the second registration would show up in both places.
#[tokio::test]
async fn each_of_two_seeds_for_one_agent_reads_its_own_terrain_pbr_flag() {
    let mut filled = SimulatorFeatures::new();
    filled.add_default_features(&SimulatorFeaturesConfig::default());
    let served = region(filled).await;

    let child = "/CAPS/q918child000000000000000/".to_owned();
    served
        .registry
        .register_agent(&child, served.agent)
        .expect("a second registration for the same agent");

    let plain = seed_url(&served, &[SIMULATOR_FEATURES_CAP]).await;
    let with_pbr = seed_url_at(&served, &child, &[SIMULATOR_FEATURES_CAP, "VTPBR"]).await;
    assert_ne!(
        plain, with_pbr,
        "the two registrations minted one URL, so this case measures nothing"
    );

    let reply = get(&served, &plain).await;
    assert_eq!(reply.status, StatusCode::OK);
    let tree = from_xml(&reply.body).expect("the reply parses");
    let map = map_of(&tree);
    assert!(
        !map.contains_key("PBRMaterialSwatchEnabled") && !map.contains_key("PBRTerrainEnabled"),
        "the seed that did not ask for terrain PBR was answered as if it had"
    );

    // The seed that asked, on its own registration.
    let reply = get(&served, &with_pbr).await;
    assert_eq!(reply.status, StatusCode::OK);
    let tree = from_xml(&reply.body).expect("the reply parses");
    let map = map_of(&tree);
    assert_eq!(
        map.get("PBRMaterialSwatchEnabled"),
        Some(&Llsd::Boolean(true)),
        "the seed that asked for terrain PBR was answered without it"
    );
    assert_eq!(map.get("PBRTerrainEnabled"), Some(&Llsd::Boolean(true)));

    // And the first URL is still without them once the second registration has
    // its flag set: the bit landed on that registration's state, not on the
    // agent's, and not on the store either (332–333 write the handler's copy).
    let reply = get(&served, &plain).await;
    assert_eq!(reply.status, StatusCode::OK);
    let tree = from_xml(&reply.body).expect("the reply parses");
    assert!(
        !map_of(&tree).contains_key("PBRTerrainEnabled"),
        "the second seed's flag reached the first seed's URL"
    );
    assert!(
        served
            .store
            .lock()
            .expect("store")
            .try_get_feature("PBRTerrainEnabled")
            .is_none(),
        "the handler wrote the PBR keys into the store and not into its copy"
    );
}

/// The two spellings of a granted path the caps layer answers itself, and the
/// one request the handler still refuses.
///
/// `BaseHttpServer.OnRequest` answers the poll service at 573 and then
/// `HandleRequest` answers an OPTIONS at 621–635, **before** the handler lookup
/// at 704, so a preflight against a granted cap URL never reaches
/// `SimulatorFeaturesModule`'s non-GET branch (322–326). Answering it there
/// instead is a 404 carrying no `Access-Control-Allow-Origin`, which in a
/// browser is a failed CORS check and not a status a viewer retries. The
/// trailing slash is the same lookup read through `Util.TrimEndSlash`
/// (`OpenSim.Framework/Util.cs` 2818–2825), applied at 704 before the lookup,
/// and the grant itself is minted without one (`GetNewCapPath`, 166–169), so a
/// viewer that echoes a URL back with a slash gets the grant and not a 404.
#[tokio::test]
async fn a_granted_path_answers_a_preflight_and_a_trailing_slash() {
    let mut filled = SimulatorFeatures::new();
    filled.add_default_features(&SimulatorFeaturesConfig::default());
    let served = region(filled).await;
    let url = seed_url(&served, &[SIMULATOR_FEATURES_CAP]).await;

    let reply = send(&served, &url, "OPTIONS").await;
    assert_eq!(
        reply.status,
        StatusCode::OK,
        "the preflight was not answered"
    );
    // 623–625, the three the pin's own preflight sets.
    for (name, value) in [
        ("access-control-allow-origin", "*"),
        (
            "access-control-allow-methods",
            "GET, POST, DELETE, PUT, OPTIONS",
        ),
        ("access-control-allow-headers", "Content-Type"),
    ] {
        assert_eq!(
            reply
                .headers
                .get(name)
                .and_then(|value| value.to_str().ok()),
            Some(value),
            "{name} is not the header 623–625 sets"
        );
    }

    let slashed = format!("{url}/");
    let reply = get(&served, &slashed).await;
    assert_eq!(
        reply.status,
        StatusCode::OK,
        "a trailing slash was not the grant's"
    );
    // The same document the unsullied spelling answers, and not merely a 200:
    // the trim happens before the lookup, so what follows it is unchanged.
    let case = row("requests", "get-no-tpbr");
    assert_reply_matches(&case, &reply);

    // 322–326 still answers a POST with the empty 404, at both spellings: the
    // trim is the layer's and the refusal is the handler's.
    for path in [url.as_str(), slashed.as_str()] {
        let reply = post(&served, path).await;
        assert_eq!(reply.status, StatusCode::NOT_FOUND, "{path}");
        assert!(reply.body.is_empty(), "{path} answered a body");
    }
}

/// Ferroan's reply against the recording's, in full: the status and the content
/// type, then the two documents compared whole — keys, order, variants and
/// values — with [`OMITTED`] and [`OMITTED_EXTRAS`] taken out of the
/// **recording** alone and asserted absent from **the answer**, which is the
/// asymmetry [`comparison_document`] names and not a removal from both sides;
/// then the key order at both levels and the runtime type of every key Ferroan
/// states.
///
/// Comparing the reply and not the store is what makes the three
/// `destination-guide-url` rows comparable: the handler rewrites that one key on
/// its copy, so the store still holds the URL as it was published and the
/// recording holds the one the viewer was answered with.
fn assert_reply_matches(case: &Value, reply: &Reply) {
    assert_reply(reply, case);
    let ours = comparison_document(&reply.body, false, false);
    assert_eq!(
        pins_document(case, false),
        ours,
        "{}: Ferroan's document differs from the pin's",
        case["name"].as_str().unwrap_or_default()
    );
    assert_document(case, &ours);
}

/// The rows compared byte for byte, over a store nothing has filled. They are
/// the rows whose document holds nothing but what both sides write, so the pin's
/// default set is not in them and no omission can hide behind the comparison.
#[tokio::test]
async fn the_byte_exact_request_rows_are_byte_exact() {
    let served = region(SimulatorFeatures::new()).await;
    let url = seed_url(&served, &[SIMULATOR_FEATURES_CAP]).await;

    for name in BYTE_EXACT_REQUESTS {
        let case = row("requests", name);
        let method = text(&case, "method");
        let reply = if method == "POST" {
            post(&served, &url).await
        } else {
            get(&served, &url).await
        };
        assert_reply(&reply, &case);
        assert_eq!(
            reply.body,
            text(&case, "body").as_bytes(),
            "{name} is not byte for byte the pin's document"
        );
        assert_eq!(
            reply.body.len(),
            case["body_bytes"].as_u64().expect("a length") as usize,
            "{name}'s recorded length is not its body's"
        );
        assert_eq!(
            case["keys"].as_array().map_or(0, Vec::len),
            0,
            "{name} holds keys, so it is not a row the byte comparison can carry"
        );
    }

    // The TPBR row over the same empty store, seeded with the flag: 127 bytes of
    // two booleans and nothing else, which is the smallest document that tells
    // the two serialisers apart.
    let pbr_url = seed_url(&served, &[SIMULATOR_FEATURES_CAP, "VTPBR"]).await;
    let case = row("requests", "get-tpbr-over-an-uninitialised-store");
    let reply = get(&served, &pbr_url).await;
    assert_reply(&reply, &case);
    assert_eq!(
        reply.body,
        text(&case, "body").as_bytes(),
        "the uninitialised TPBR GET is not byte for byte the pin's document"
    );
}

/// The three `destination-guide-url` shapes, each published into the store
/// before the viewer seeds, and each answered with what `Replace` (442–448) does
/// to it: every occurrence of the token replaced when the URL holds one and is
/// not empty, and the URL itself otherwise.
#[tokio::test]
async fn the_destination_guide_is_replaced_the_way_the_pins_helper_replaces_it() {
    let cases = [
        (
            "destination-guide",
            "http://guide.example/map?uuid=[USERID]&x=1",
            format!("http://guide.example/map?uuid={AGENT}&x=1"),
        ),
        (
            "destination-guide-no-placeholder",
            "http://guide.example/map",
            "http://guide.example/map".to_owned(),
        ),
        ("destination-guide-empty", "", String::new()),
    ];
    for (name, published, expected) in cases {
        let mut features = SimulatorFeatures::new();
        features.add_default_features(&SimulatorFeaturesConfig::default());
        features.add_open_sim_extra_feature(
            "destination-guide-url",
            Llsd::String(published.to_owned()),
        );
        let served = region(features).await;
        let url = seed_url(&served, &[SIMULATOR_FEATURES_CAP]).await;
        let reply = get(&served, &url).await;
        let case = row("requests", name);
        assert_reply_matches(&case, &reply);

        let tree = from_xml(&reply.body).expect("the reply parses");
        let extras = map_of(&tree)
            .get(ferroan_scene::features::OPEN_SIM_EXTRAS)
            .and_then(Llsd::as_map)
            .unwrap_or_else(|| panic!("{name}: the reply holds no OpenSimExtras"));
        assert_eq!(
            extras.get("destination-guide-url"),
            Some(&Llsd::String(expected.clone())),
            "{name}: the published URL did not come back the way the pin's answers it"
        );
        // The store still holds the URL as it was published: the replacement is
        // the handler's on its copy and not a write back, so a second viewer
        // without an id is answered with the token and not with the first one's.
        assert_eq!(
            served
                .store
                .lock()
                .expect("store")
                .try_get_open_sim_extra_feature("destination-guide-url"),
            Some(&Llsd::String(published.to_owned())),
            "{name}: the handler wrote the replaced URL back into the store"
        );
    }
}

/// The one request row Ferroan does not reproduce, and the reason it is a
/// divergence and not a fault. The pin's `AddOpenSimExtraFeature` (254–268) casts
/// the stored entry with `as OSDMap`, which answers null when `OpenSimExtras`
/// holds anything else, and the next line writes through that null: the recorded
/// answer is a 500 with no body, thrown inside the handler's own bare catch. The
/// same state reached through a GET is the 500 the recording holds, because the
/// handler's untested casts at 336–343 read the entry the same way.
///
/// Ferroan's writer cannot throw — it replaces an entry that is not a map with a
/// fresh one, which is the answer 263–264 gives for a key that is not there at
/// all — and its handler pattern-matches, so it answers 200 with the array
/// serialised. Both are measured here rather than assumed, and the pin's three
/// readers are pattern-matched and answer false or empty on that state, so the
/// difference is the writer's fault and not the module's behaviour.
#[tokio::test]
async fn the_extras_that_are_not_a_map_row_is_a_ferroan_two_hundred() {
    let case = row("requests", "get-with-extras-that-are-not-a-map");
    assert_eq!(
        case["status"].as_u64(),
        Some(500),
        "the pin stopped answering 500 on this state, and the divergence below is stale"
    );
    assert!(
        text(&case, "body").is_empty(),
        "the pin's 500 carried a body, so the row is not the bare catch the module doc names"
    );
    assert!(
        !flag(&case, "tpbr") && text(&case, "destination_guide").is_empty(),
        "the row is not the plain GET the divergence is about"
    );

    let mut features = SimulatorFeatures::new();
    features.add_default_features(&SimulatorFeaturesConfig::default());
    features.add_feature(
        ferroan_scene::features::OPEN_SIM_EXTRAS,
        Llsd::Array(vec![Llsd::Integer(1)]),
    );
    let served = region(features).await;
    let url = seed_url(&served, &[SIMULATOR_FEATURES_CAP]).await;
    let reply = get(&served, &url).await;
    assert_eq!(
        reply.status,
        StatusCode::OK,
        "Ferroan answered the state the pin throws on with anything but a 200"
    );
    assert_eq!(reply.content_type, DEFAULT_CONTENT_TYPE);

    let mut tree = comparison_document(&reply.body, false, false);
    let mut expected = pins_document(&row("defaults", "no-section"), false);
    let (Llsd::Map(mine), Llsd::Map(theirs)) = (&mut tree, &mut expected) else {
        panic!("both documents are maps");
    };
    assert_eq!(
        mine.get(ferroan_scene::features::OPEN_SIM_EXTRAS),
        Some(&Llsd::Array(vec![Llsd::Integer(1)])),
        "Ferroan's answer holds an extras map where the store holds an array"
    );
    // The rest of the document is the default set the pin would have answered
    // had its writer not thrown, and the one key that differs is the one the
    // row wrote. Everything else — every other key, its order and its type — is
    // what the pin's own default document holds.
    theirs.insert(
        ferroan_scene::features::OPEN_SIM_EXTRAS.to_owned(),
        Llsd::Array(vec![Llsd::Integer(1)]),
    );
    assert_eq!(
        expected, tree,
        "Ferroan's answer differs beyond the one key"
    );
}

fn assert_reply(reply: &Reply, case: &Value) {
    assert_eq!(
        reply.status,
        StatusCode::from_u16(case["status"].as_u64().expect("a status") as u16)
            .expect("a recorded status"),
        "{}: the status is not the pin's",
        case["name"].as_str().unwrap_or_default()
    );
    assert_eq!(
        reply.content_type,
        text(case, "content_type"),
        "{}: the content type is not the pin's",
        case["name"].as_str().unwrap_or_default()
    );
    assert_eq!(
        text(case, "content_type"),
        DEFAULT_CONTENT_TYPE,
        "{}: the pin's own content type is not the layer default Ferroan states",
        case["name"].as_str().unwrap_or_default()
    );
    // The handler adds no header (356–357 set only the buffer and the status),
    // so the recording holds an empty map on every row. A row that gained one
    // would be a header [`CapAnswer`] carries no field for, and this is the
    // assertion that says so rather than dropping it.
    assert!(
        case["headers"]
            .as_object()
            .is_some_and(serde_json::Map::is_empty),
        "{}: the recording holds a header Ferroan's answer carries no field for",
        case["name"].as_str().unwrap_or_default()
    );
}

/// One of the recording's key lists, in the order it lists them. `keys` and
/// `extras_keys` are the two the oracle wrote for a document and they hold bare
/// strings; `entries` and `extras_entries` carry the same keys beside the runtime
/// type of each and hold one object per key. The two shapes are read apart so a
/// row that mixed them would not be compared as one list.
fn recorded_keys(case: &Value, list: &str) -> Vec<String> {
    case[list]
        .as_array()
        .unwrap_or_else(|| panic!("{}: the row records no {list}", case["name"]))
        .iter()
        .map(|entry| {
            entry
                .as_str()
                .unwrap_or_else(|| panic!("{}: {list} holds an object, not a key", case["name"]))
                .to_owned()
        })
        .collect()
}

/// The keys of one of the recording's entry lists, in the order it lists them.
fn recorded_entry_keys(case: &Value, list: &str) -> Vec<String> {
    case[list]
        .as_array()
        .unwrap_or_else(|| panic!("{}: the row records no {list}", case["name"]))
        .iter()
        .map(|entry| entry["key"].as_str().expect("a key").to_owned())
        .collect()
}

/// The top-level keys a comparison runs against: the recording's own list with
/// the ones [`OMITTED`] names taken out. Derived from the recording and not
/// written out, so a key the pin gains reaches the comparison as a key Ferroan
/// has to state and reddens the run rather than disappearing from it.
fn kept_keys(case: &Value) -> Vec<String> {
    recorded_keys(case, "keys")
        .into_iter()
        .filter(|key| !OMITTED.iter().any(|(omitted, _)| omitted == key))
        .collect()
}

/// The same for the keys under `OpenSimExtras`.
fn kept_extras(case: &Value) -> Vec<String> {
    recorded_keys(case, "extras_keys")
        .into_iter()
        .filter(|key| !OMITTED_EXTRAS.iter().any(|(omitted, _)| omitted == key))
        .collect()
}

/// The recording's two lists of a document agree with each other and with the
/// order its own body holds. The pin's `OSDMap` is a .NET dictionary whose
/// enumeration order is not promised, so the recording is the measurement of
/// what that order is at this revision; this ties the measurement to the bytes
/// it describes, so a row whose list and body disagreed is not compared as one
/// thing.
fn assert_recording_is_self_consistent(case: &Value) {
    let name = case["name"].as_str().unwrap_or_default();
    let keys = recorded_keys(case, "keys");
    assert_eq!(
        keys,
        recorded_entry_keys(case, "entries"),
        "{name}: the recorded key order and the recorded entries disagree"
    );
    let extras = recorded_keys(case, "extras_keys");
    assert_eq!(
        extras,
        recorded_entry_keys(case, "extras_entries"),
        "{name}: the recorded extras key order and the recorded extras entries disagree"
    );
    let body = from_xml(text(case, "body").as_bytes())
        .unwrap_or_else(|error| panic!("{name}: the recorded body does not parse: {error}"));
    assert_eq!(
        keys,
        map_of(&body).keys().cloned().collect::<Vec<String>>(),
        "{name}: the recorded key order is not the order the body holds"
    );
    let nested = body
        .as_map()
        .and_then(|map| map.get(ferroan_scene::features::OPEN_SIM_EXTRAS))
        .and_then(Llsd::as_map);
    if let Some(nested) = nested {
        assert_eq!(
            extras,
            nested.keys().cloned().collect::<Vec<String>>(),
            "{name}: the recorded extras order is not the order the body holds"
        );
    } else {
        assert!(
            extras.is_empty(),
            "{name}: the body's OpenSimExtras is not a map, and the row lists {} extras under it",
            extras.len()
        );
    }
}

/// The variant Ferroan's [`Llsd`] holds, named the way the pinned assembly names
/// its own runtime types.
fn ferroan_variant(value: &Llsd) -> &'static str {
    match value {
        Llsd::Boolean(_) => "OSDBoolean",
        Llsd::Integer(_) => "OSDInteger",
        Llsd::Real(_) => "OSDReal",
        Llsd::String(_) => "OSDString",
        Llsd::Uuid(_) => "OSDUUID",
        Llsd::Date(_) => "OSDDate",
        Llsd::Uri(_) => "OSDURI",
        Llsd::Binary(_) => "OSDBase64",
        Llsd::Array(_) => "OSDArray",
        Llsd::Map(_) => "OSDMap",
        Llsd::Undef => "OSDUndefined",
    }
}

/// What Ferroan answers, against everything the recording holds for it: the key
/// order at both levels, and the runtime type of each key Ferroan states.
///
/// [`from_xml`] reads `<integer>` and `<real>` into different variants and
/// `<boolean>1</boolean>` into a boolean, so a document comparison already
/// witnesses the types. This compares them against the type names the oracle
/// read off the pinned assembly instead, which is the witness that the two type
/// tables line up and not only their values: a key the pin holds as an `OSDReal`
/// and Ferroan as an `Llsd::Integer` would have to survive the document
/// comparison at `-100` against `-100.0`, and this does not let it.
///
/// A value the pin's reader came back with the bare name `OSD` and no runtime
/// type is a failure on every row: the oracle parses the values it writes through
/// `OSDParser.DeserializeLLSDXml`, which answers a concrete `OSDString`,
/// `OSDInteger` or `OSDReal` for a whole document and `OSD.Null()` for a
/// fragment, so a bare name means the row stored something the writer was never
/// asked to store.
fn assert_document(case: &Value, document: &Llsd) {
    let name = case["name"].as_str().unwrap_or_default();
    let map = map_of(document);
    assert_eq!(
        kept_keys(case),
        map.keys().cloned().collect::<Vec<String>>(),
        "{name}: Ferroan's top-level key order is not the pin's"
    );
    let nested = map
        .get(ferroan_scene::features::OPEN_SIM_EXTRAS)
        .and_then(Llsd::as_map);
    let Some(nested) = nested else {
        panic!("{name}: Ferroan's document holds no OpenSimExtras map");
    };
    assert_eq!(
        kept_extras(case),
        nested.keys().cloned().collect::<Vec<String>>(),
        "{name}: Ferroan's extras key order is not the pin's"
    );

    for (entry, list) in [
        (case["entries"].as_array().expect("entries"), false),
        (
            case["extras_entries"].as_array().expect("extras entries"),
            true,
        ),
    ] {
        for entry in entry {
            let key = entry["key"].as_str().expect("a key");
            let recorded = entry["value"]["type"].as_str().unwrap_or("null");
            let held = if list { nested.get(key) } else { map.get(key) };
            let Some(value) = held else {
                continue;
            };
            let level = if list { "the extra " } else { "" };
            assert_ne!(
                recorded, "OSD",
                "{name}: {level}{key} came back with the bare OSD name, so the row stored a \
                 value the writer was never asked to store"
            );
            assert_eq!(
                recorded,
                ferroan_variant(value),
                "{name}: {level}{key} is held by the pin as {recorded} and by Ferroan as {}",
                ferroan_variant(value)
            );
        }
    }
}

// ------------------------------------------------------------------- the store

/// The seven `ISimulatorFeaturesModule` methods (248–306) and the private
/// `DeepCopy` beside them (308–316), over the eight states the pin's own guards
/// choose. Every return value the recording holds is compared — the two
/// removals, the four lookups and the `out` argument's state on a miss, the
/// three containment answers, and the three reads of the deep copy — and not
/// collapsed into a count, because the pin's answers differ one from another on
/// states that a total would flatten.
#[tokio::test]
async fn the_seven_store_methods_answer_what_the_pin_answers() {
    for case in section("store") {
        let name = case["name"].as_str().expect("a name").to_owned();
        let filled = flag(&case, "filled");
        let overwrite_extras = name == "extras-that-are-not-a-map";
        let publishes = matches!(
            name.as_str(),
            "add-extra-on-an-empty-store"
                | "add-extra-over-a-filled-store"
                | "extras-that-are-not-a-map"
        );
        let rewrites = name == "rewrite-keeps-the-position";
        let removes = name == "remove-and-miss";
        let copies = name == "deep-copy-is-independent";

        let mut features = ferroan_scene::features::SimulatorFeatures::new();
        if filled {
            features
                .add_default_features(&ferroan_scene::features::SimulatorFeaturesConfig::default());
        }
        if overwrite_extras {
            features.add_feature(
                ferroan_scene::features::OPEN_SIM_EXTRAS,
                Llsd::Array(vec![Llsd::Integer(1)]),
            );
        }
        if publishes {
            features
                .add_open_sim_extra_feature("probe-extra", Llsd::String("published".to_owned()));
        } else if !overwrite_extras {
            features.add_feature("probe-feature", Llsd::String("stored".to_owned()));
        }
        if rewrites {
            features.add_feature("MaxAgentGroups", Llsd::Integer(61));
            features.add_open_sim_extra_feature("MaxSimHeight", Llsd::Real(50001.0));
        }

        // The two removals run before the document is read, because the pin
        // serialises the field after it has removed and looked up (270-274 and
        // the reads that follow), and a document taken before them would compare
        // a key the pin no longer holds against one it still does.
        if removes {
            assert!(
                features.remove_feature("MaxAgentGroups"),
                "{name}: the removal of a key that is there answered false"
            );
            assert!(flag(&case, "removed_present"));
        } else {
            assert!(
                case.get("removed_present").is_none(),
                "{name}: the recording holds a removal verdict the row did not run"
            );
        }
        assert_eq!(
            features.remove_feature("no-such-feature"),
            flag(&case, "removed_absent"),
            "{name}: the removal of a key that is not there"
        );

        // The document, byte for byte on the two rows whose store holds nothing
        // but what the row itself wrote, and as a tree with the omissions taken
        // out on the rest. The row that overwrites `OpenSimExtras` with an array
        // is the one row whose document is not compared: the pin's throws and
        // leaves an array in the store, and Ferroan replaces it, so the two
        // documents differ by design and the difference is asserted below.
        let document = Llsd::Map(features.get_features());
        if BYTE_EXACT_STORE_ROWS.contains(&name.as_str()) {
            assert_eq!(
                to_xml(&document),
                text(&case, "body").as_bytes(),
                "{name} is not byte for byte the pin's document"
            );
        } else if !overwrite_extras {
            assert_recording_is_self_consistent(&case);
            assert_eq!(
                pins_document(&case, false),
                document,
                "{name}: the document differs from the pin's"
            );
            assert_document(&case, &document);
        } else {
            // The pin's `OpenSimExtras` is an array here, so its own recorded
            // extras list is empty; Ferroan's is a map holding what the writer
            // published into it. That is the whole of the difference and it is
            // measured on both sides rather than assumed.
            assert!(
                recorded_keys(&case, "extras_keys").is_empty(),
                "{name}: the pin recorded extras under an OpenSimExtras that is not a map"
            );
            assert_eq!(
                features
                    .get_features()
                    .get(ferroan_scene::features::OPEN_SIM_EXTRAS)
                    .and_then(Llsd::as_map)
                    .map_or(0, |map| map.len()),
                1,
                "{name}: Ferroan's replaced extras map does not hold exactly the one \
                 key the writer published"
            );
        }

        // The seven methods' own answers.
        assert_eq!(
            features.try_get_feature("MaxAgentGroups").is_some(),
            !matches!(
                case["try_get_present"]["type"].as_str(),
                Some("null") | None
            ),
            "{name}: the lookup of a key answered the wrong side of the pair"
        );
        assert!(
            features.try_get_feature("no-such-feature").is_none(),
            "{name}: a key that is not there was found"
        );
        assert_eq!(
            case["try_get_absent"]["type"].as_str(),
            Some("null"),
            "{name}: the miss recorded a value"
        );
        assert!(
            flag(&case, "try_get_absent_left_the_out_null"),
            "{name}: the pin's miss left its `out` argument holding something"
        );
        assert_eq!(
            features
                .try_get_open_sim_extra_feature("MaxSimHeight")
                .is_some(),
            !matches!(
                case["try_get_extra_present"]["type"].as_str(),
                Some("null") | None
            ),
            "{name}: the extra lookup answered the wrong side of the pair"
        );
        assert_eq!(
            features
                .try_get_open_sim_extra_feature("no-such-extra")
                .is_some(),
            flag(&case, "try_get_extra_absent"),
            "{name}: the extra miss"
        );
        assert_eq!(
            features.open_sim_extra_feature_contains("MaxSimHeight"),
            flag(&case, "contains_present"),
            "{name}: the containment of a key that is there"
        );
        assert_eq!(
            features.open_sim_extra_feature_contains("no-such-extra"),
            flag(&case, "contains_absent"),
            "{name}: the containment of a key that is not there"
        );
        assert_eq!(
            features.open_sim_extra_feature_contains("MaxAgentGroups"),
            flag(&case, "contains_a_top_level_key"),
            "{name}: a top-level key answered as an extra"
        );

        // The publisher's own verdict, which is the one row where the pin throws.
        if rewrites || publishes {
            let recorded = text(
                &case,
                if rewrites {
                    "rewritten_extra"
                } else {
                    "published_extra"
                },
            );
            if overwrite_extras {
                assert_eq!(
                    recorded, "threw System.NullReferenceException",
                    "{name}: the pin's writer did not throw on an extras entry that is not a map"
                );
                // Ferroan's writer cannot throw: it replaces the entry that is not
                // a map with a fresh one, which is the answer 263–264 gives for a
                // key that is not there at all. The recording is the measure of
                // the difference and this file names it rather than reproducing
                // a fault no production code can reach.
                assert!(
                    features
                        .try_get_open_sim_extra_feature("probe-extra")
                        .is_some(),
                    "{name}: Ferroan published nothing where the pin threw"
                );
            } else {
                assert_eq!(recorded, "published", "{name}: the pin did not publish");
                assert!(
                    features
                        .try_get_open_sim_extra_feature(if rewrites {
                            "MaxSimHeight"
                        } else {
                            "probe-extra"
                        })
                        .is_some(),
                    "{name}: Ferroan did not publish what the pin did"
                );
            }
        }

        if copies {
            let mut copy = features.deep_copy();
            copy.insert("probe-copy".to_owned(), Llsd::Boolean(true));
            let Some(Llsd::Map(extras)) = copy.get_mut(ferroan_scene::features::OPEN_SIM_EXTRAS)
            else {
                panic!("{name}: the store's OpenSimExtras is not a map to copy into");
            };
            extras.insert("probe-copy-extra".to_owned(), Llsd::Boolean(true));
            // The pin counts the keys of its own copy and Ferroan's store is the
            // pin's store less [`OMITTED`], so both figures below are read off the
            // recording and reduced by the table rather than compared to a number
            // written here: a copy that lost a key the table does not name would
            // still reach a hard-coded count, and would not reach this set.
            let stored = recorded_entry_keys(&case, "entries");
            let omitted_here = OMITTED
                .iter()
                .filter(|(key, _)| stored.iter().any(|held| held == *key))
                .count();
            let mut expected: Vec<&str> = stored
                .iter()
                .map(String::as_str)
                .filter(|key| !OMITTED.iter().any(|(omitted, _)| omitted == key))
                .chain(["probe-copy"])
                .collect();
            let mut held: Vec<&str> = copy.keys().map(String::as_str).collect();
            expected.sort_unstable();
            held.sort_unstable();
            assert_eq!(
                held, expected,
                "{name}: the copy holds a key the pin's copy does not, or is missing one it holds"
            );
            assert_eq!(
                copy.len(),
                case["copy_keys"].as_u64().expect("a count") as usize - omitted_here,
                "{name}: the copy does not hold as many keys as the pin's does less the omitted"
            );
            assert!(
                copy.contains_key("probe-copy"),
                "{name}: the copy did not take the key"
            );
            assert!(flag(&case, "copy_took_the_key"));
            assert!(flag(&case, "copy_took_the_extra"));
            assert!(
                features.try_get_feature("probe-copy").is_none(),
                "{name}: the store took a write to the copy"
            );
            assert!(
                features
                    .try_get_open_sim_extra_feature("probe-copy-extra")
                    .is_none(),
                "{name}: the store's extras took a write to the copy"
            );
            assert!(!flag(&case, "store_took_the_key"));
            assert!(!flag(&case, "store_took_the_extra"));
            assert!(
                features.try_get_feature("MaxAgentGroups").is_some(),
                "{name}: the copy's writes reached the store"
            );
            assert!(flag(&case, "store_still_holds_the_original"));

            // The pin's third reader of the same map is the odd one: `GetFeatures`
            // (302–306) builds `new OSDMap(m_features)` and the recording counts
            // zero entries in it, while the field itself holds the defaults. No
            // code at the pin calls it — `.GetFeatures()` has no hit in the
            // pin's `Source/` or `Tests/` — so the difference is unobservable
            // there, and Ferroan's `get_features` returns the whole map. It is
            // recorded here because it is measured, and not reproduced.
            assert_eq!(case["get_features_keys"].as_u64(), Some(0));
            assert!(!flag(&case, "get_features_took_the_key"));
            assert!(!flag(&case, "get_features_holds_the_original"));
            assert!(flag(&case, "m_features_holds_the_original"));
        }
    }
}

// --------------------------------------------------------------------- the bound

/// Count the refusals one limit id has reported, read from the registry
/// [`ferroan_diag::refuse`] writes into and [`ferroan_diag::metrics`] renders.
/// A caller compares two reads rather than asserting one value: the registry is
/// process-wide and every test in this binary shares it.
fn limit_refusals(limit: &str) -> u64 {
    let prefix = format!("ferroan_limit_hits_total{{limit=\"{limit}\",action=\"refuse\"}} ");
    for line in ferroan_diag::metrics().lines() {
        if let Some(count) = line.strip_prefix(&prefix) {
            return count
                .trim()
                .parse()
                .unwrap_or_else(|error| panic!("the {limit} counter did not parse: {error}"));
        }
    }
    0
}

/// The reply bound. Nothing at the pin bounds a SimulatorFeatures reply and the
/// feature map itself carries no bound (D235), so what the module's
/// `MAX_REPLY_BYTES` bounds is the document one GET copies and writes; the only
/// thing that can grow it is region code. A document past it is a 400 with no
/// body and one refusal under its own limit id, and the store is untouched by
/// the refusal.
#[tokio::test]
async fn the_reply_bound_refuses_and_reports_under_its_own_id() {
    let limit = ferroan_diag::REGION_SIMULATOR_FEATURES_BYTES;
    let mut features = ferroan_scene::features::SimulatorFeatures::new();
    features.add_default_features(&ferroan_scene::features::SimulatorFeaturesConfig::default());
    features.add_feature("oversized", Llsd::String("x".repeat(3 * 1024 * 1024)));
    let served = region(features).await;
    let url = seed_url(&served, &[SIMULATOR_FEATURES_CAP]).await;

    let before = limit_refusals(limit);
    let reply = get(&served, &url).await;
    assert_eq!(
        reply.status,
        StatusCode::BAD_REQUEST,
        "the bound did not refuse"
    );
    assert!(reply.body.is_empty(), "the refusal carried a body");
    assert_eq!(
        limit_refusals(limit),
        before + 1,
        "the refusal did not report once under its own limit id"
    );
    assert!(
        served
            .store
            .lock()
            .expect("store")
            .try_get_feature("oversized")
            .is_some(),
        "the refusal took the oversized entry out of the store"
    );

    // A document under the bound is answered, so the bound is a bound on the
    // reply and not a refusal of the cap.
    let mut small = ferroan_scene::features::SimulatorFeatures::new();
    small.add_default_features(&ferroan_scene::features::SimulatorFeaturesConfig::default());
    let served = region(small).await;
    let url = seed_url(&served, &[SIMULATOR_FEATURES_CAP]).await;
    let before = limit_refusals(limit);
    let reply = get(&served, &url).await;
    assert_eq!(reply.status, StatusCode::OK);
    assert_eq!(
        limit_refusals(limit),
        before,
        "a document under the bound reported a refusal"
    );
}

/// The region server ini every cap chain in this file is built from, with the
/// world map's four keys left at their shipped defaults.
fn config() -> ferroan_config::Config {
    ferroan_config::Config::parse(
        "[Network]\nhttp_listener_port=9100\nbind_ip_address=127.0.0.2\n\
         [GridService]\nGridServerURI=http://127.0.0.1:8003\n\
         [PresenceService]\nPresenceServerURI=http://127.0.0.1:8003\n\
         [GridUserService]\nGridUserServerURI=http://127.0.0.1:8003\n\
         [Map]\nGenerateMaptiles=false\n",
    )
    .expect("config")
}

// ------------------------------------------------------------------ the cap name

/// An unbound service is a wiring fault and not a request. The pin's handler
/// takes `caps` as a parameter of the call (318) and its module holds
/// `m_features`, so neither can be missing when a request arrives; Ferroan builds
/// the chain that holds this service before it builds either, and the answer is
/// the 501 the other unbound region caps answer. Driven over a real listener and
/// seeded through the real registry, so the 501 is what a viewer would meet.
#[tokio::test]
async fn an_unbound_service_answers_the_501_the_other_region_caps_answer() {
    let listener = TcpListener::bind("127.0.0.1:0").await.expect("bind");
    let port = listener.local_addr().expect("port").port();
    let base = format!("http://127.0.0.1:{port}");
    let caps = Arc::new(SimulatorFeaturesCaps::new());
    let registry = CapsRegistry::with_grants(
        &base,
        caps_policy::cap_grants(&config()).expect("grants"),
        Some(caps.service()),
    )
    .expect("registry");
    let agent = Uuid::parse_str(AGENT).expect("agent");
    let seed_path = "/CAPS/q918unbound000000000000000/".to_owned();
    registry
        .register_agent(&seed_path, agent)
        .expect("register");
    let serving = registry.clone();
    tokio::spawn(async move {
        axum::serve(listener, serving.router())
            .await
            .expect("serve");
    });

    let served = Served {
        base,
        seed_path,
        agent,
        registry,
        store: Arc::new(Mutex::new(SimulatorFeatures::new())),
        service: caps.service(),
        http: client(),
    };
    let url = seed_url(&served, &[SIMULATOR_FEATURES_CAP]).await;
    let reply = get(&served, &url).await;
    assert_eq!(
        reply.status,
        StatusCode::NOT_IMPLEMENTED,
        "an unbound service answered anything but the 501 the other unbound region caps answer"
    );
    assert!(reply.body.is_empty());
    assert_eq!(reply.content_type, DEFAULT_CONTENT_TYPE);
}

/// A name the chain does not hold is not this handler's and misses, so the chain
/// falls through rather than meeting a status of its own. The pin's handler is
/// reached only through the path its own registration minted, so the recording
/// holds no answer for this one; what is compared is that Ferroan's member
/// declines it, which is the answer the other region caps give for a foreign name
/// and the one that keeps this handler from answering a request the chain sent
/// somewhere else. Driven through the chain's own member and not through a
/// listener, because no listener path reaches a name the registry did not grant.
#[tokio::test]
async fn a_foreign_name_misses() {
    let mut features = SimulatorFeatures::new();
    features.add_default_features(&SimulatorFeaturesConfig::default());
    let served = region(features).await;
    let exchange = CapExchange {
        name: "SomeOtherCap".to_owned(),
        path: format!("/{}", served.agent),
        method: "GET".to_owned(),
        query: String::new(),
        range: None,
        body: Vec::new(),
        agent_id: served.agent,
        peer: None,
    };
    let answer = (served.service)(exchange).await;
    assert!(
        !answer.handled,
        "a name the module does not register was answered rather than missed"
    );

    // The name it does register is answered, so the miss above is the name and
    // not a service that never bound.
    let url = seed_url(&served, &[SIMULATOR_FEATURES_CAP]).await;
    let reply = get(&served, &url).await;
    assert_eq!(reply.status, StatusCode::OK);
}
