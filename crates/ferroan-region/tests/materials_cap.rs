// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

//! The `RenderMaterials` capability, driven over a real listener and compared
//! with a recording of the pinned C#.
//!
//! This is the door's own test and not the handler's: [`caps_policy::cap_grants`]
//! builds the grant set, [`CapsRegistry::with_grants`] takes it with a
//! `MaterialsCaps` service of its own, an agent is registered against it, the seed
//! answers the name with the URL the registry allocated, and every request below
//! goes out over a socket to that URL. The unit tests in
//! `crates/ferroan-region/src/materials.rs` call `MaterialsCaps::handle`
//! directly, which proves the dispatch and nothing about the path a viewer is
//! given; a door that only a unit test reaches is not done.
//!
//! What this test does **not** witness is the composition. Its registry stands the
//! materials service up alone, so `startup.rs` could drop
//! `materials_caps.service()` from the `viewer_bakes::compose` nesting and every
//! row below would still pass while a viewer's granted URL answered nothing. That
//! chain is witnessed where it is built: `startup.rs`'s own test module holds
//! `the_cap_stage_registry_serves_the_older_materials_cap`, which calls
//! `stage_caps`, registers an agent against the registry the stage returns and
//! drives a GET over a socket to the URL the seed answers, so the deletion reddens
//! it with a 404 and reddens nothing here.
//!
//! Nothing here is retyped from the reading. The store is filled from the
//! `osmaterial` asset bytes the pin's own `toLLSDxml` wrote, every request is the
//! recorded request bytes, and every reply is compared with the recorded reply.
//! Of the fifteen recorded rows, four answer byte for byte alike, five answer
//! the same rows through a different deflate stream, one holds the same rows in a
//! different order because Ferroan sorts the whole store where the pin enumerates
//! a dictionary, and five answer a different status. Each of those five is named
//! as a divergence with the recorded status beside Ferroan's: three are the 400
//! the pin's dispatcher overwrites at 262
//! (`docs/tranquillity-bugs/tb467-the-status-the-dispatcher-overwrites.md`), one
//! is the 500 an escaping throw reaches
//! (`docs/tranquillity-bugs/tb468-the-zipped-element-that-throws.md`) and one is
//! the write Ferroan does not have.
//!
//! The deflate stream is the one part of a reply the two sides cannot agree on,
//! and it is not part of what a viewer reads: flate2's `Compression::best` over
//! miniz_oxide is not .NET's `DeflateStream`, and the empty array's twelve bytes
//! are the one place the two coincide — which is the whole of
//! `GetPutEmptyResponseBytes`'s (68) claim, and why the `empty-get` row answers
//! byte for byte. On the other five the envelope is the same 41 bytes, the
//! inflated document is the same bytes and Ferroan's stream is the longer one — by
//! three bytes of stream on each of the three one-row replies and fifteen on each
//! of the two larger ones, which is four and twenty bytes of XML once the stream is
//! base64 (382 against 378 on `held-get-one`, `post-uuid-id` and
//! `post-element-is-a-map` alike, 494 against 474, 522 against 502), so
//! [`SAME_ROWS`] compares the document and [`ALIKE`] the whole body. The split is
//! measured and not assumed: a row that moved group fails
//! the assertion that says where it belongs, and so does a row whose margin moved
//! ([`STREAM_DELTA`]).
//!
//! `post-uuid-id` is in that group because the pin answers it identically to
//! `held-get-one` — the recording carries the same body bytes, the same length and
//! the same inflated digest for both — and it is the row FIX 2 turns on. 502 reads
//! every element of the request's array through `elem.AsBinary()` and not through a
//! test for a binary element, and the `zipped_element` probe measures what that
//! call answers for each element type: sixteen bytes for a `<uuid>`, twenty for the
//! twenty-character string, and four, five, zero and three for the integer, string,
//! array and short binary. The same rows record what `new(UUID, byte[], 0)` makes of
//! those bytes, and it throws on **none** of them — it reads the array in order and
//! zero-fills to sixteen — so the integer names `00000007-0000-0000-0000-000000000000`
//! and the empty array names the nil id. Ferroan read the element type instead of the
//! bytes and dropped the uuid, answering 200 with an empty array.
//!
//! `post-element-is-a-map` is the group's third member and the one the first-pass
//! review asked for: the element the probe records throwing on, posted *inside* the
//! request's array rather than as the `Zipped` element, where 502's read sits under
//! the loop's own `try` at 500 and not under the one at 493.
//!
//! The recording's `encodings` group is witnessed rather than replayed: it
//! measures the pin's two encodings of one record disagreeing on three keys, and
//! [`seed_recorded`] reproduces the decoded face both ways byte for byte, which
//! is the same claim made of this port rather than of the pin.

use std::io::Read;
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::Mutex;
use std::sync::OnceLock;

use axum::http::StatusCode;
use axum::http::header::CONTENT_TYPE;
use base64::{Engine, engine::general_purpose::STANDARD};
use ferroan_client::CapsRegistry;
use ferroan_llsd::{Llsd, Map, from_xml, to_xml, to_xml_spaced};
use ferroan_region::caps_policy;
use ferroan_region::materials::{MaterialsCaps, RENDER_MATERIALS_CAP, to_osd_row_ids};
use ferroan_scene::materials::{EMPTY_MATERIALS_RESPONSE, z_compress_osd, z_decompress_to_osd};
use ferroan_scene::materials_store::{
    DecodedAsset, GET_CACHE_SECONDS, MAX_ZIPPED_BYTES, MaterialsStore, request_ids_within_bound,
};
use serde_json::Value;
use sha2::{Digest, Sha256};
use tokio::net::TcpListener;
use uuid::Uuid;

/// The name the PBR capability uses. `ModifyMaterialParams` is a different
/// system — `Primitive.RenderMaterials.entries` and the `MatOvrd` overrides,
/// whose scene side is `crates/ferroan-scene/src/gltf.rs` — and this region does
/// not grant it, because a grant whose handler is a refusal is a URL a viewer is
/// given and cannot use. `docs/found/Q923.md` records the split.
const PBR_CAP: &str = "ModifyMaterialParams";

const SEED_PATH: &str = "/CAPS/q923test0000/";

/// The rows the pin and Ferroan answer **byte for byte**: the same status, the
/// same envelope and the same deflate stream, because every one of them is either
/// an empty reply or the constant's own twelve bytes. `held-get-two` is not among
/// them and has its own test, because Ferroan sorts the whole-store reply and the
/// pin enumerates a dictionary.
const ALIKE: &[&str] = &[
    "empty-get",
    "post-unknown",
    "post-absent-zipped",
    "unlisted-verb",
];

/// The rows whose **inflated** document is the pin's byte for byte and whose
/// deflate stream is not, because the two compressors are different programs.
/// `held-get-two` is not among them for the same reason as above.
const SAME_ROWS: &[&str] = &[
    "held-get-one",
    "post-element-is-a-map",
    "post-ordered",
    "post-repeat",
    "post-uuid-id",
];

/// How many bytes longer Ferroan's whole body is than the pin's on each
/// [`SAME_ROWS`] row, measured over the door and not read off a comment. The
/// envelope is the same [`ENVELOPE_BYTES`] bytes on all five and the inflated
/// document is the same bytes, so the whole of the difference is the deflate
/// stream: three bytes of it on each of the three one-row replies and fifteen on
/// each of the two larger ones, which base64 writes as four and twenty
/// characters. A row whose margin moved fails here rather than in the prose that
/// names it.
const STREAM_DELTA: &[(&str, u64)] = &[
    ("held-get-one", 4),
    ("post-element-is-a-map", 4),
    ("post-ordered", 20),
    ("post-repeat", 20),
    ("post-uuid-id", 4),
];

/// The envelope [`envelope`] returns: the reply with the binary element and its
/// text removed, which is `<llsd><map><key>Zipped</key>` (28 bytes) and
/// `</map></llsd>` (13). The binary element's own markers are not in it, so the
/// whole reply is this plus 8, the stream's base64 and 9.
const ENVELOPE_BYTES: usize = 41;

fn fixture_path(name: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../..")
        .join("fixtures/materials-cap")
        .join(name)
}

fn read_fixture(name: &str) -> String {
    let path = fixture_path(name);
    std::fs::read_to_string(&path).unwrap_or_else(|error| panic!("{path:?}: {error}"))
}

/// The recording, read once. Every test below takes its values out of this and
/// none retypes one.
fn recording() -> &'static Value {
    static ONCE: OnceLock<Value> = OnceLock::new();
    ONCE.get_or_init(|| {
        let path = fixture_path("cases.json");
        let text = read_fixture("cases.json");
        serde_json::from_str(&text).unwrap_or_else(|error| panic!("{path:?}: {error}"))
    })
}

/// One row of one group, or a panic naming the group's rows.
fn row(group: &str, name: &str) -> Value {
    let rows = recording()[group]
        .as_array()
        .unwrap_or_else(|| panic!("the recording carries no {group} group"));
    rows.iter()
        .find(|entry| entry["name"] == Value::String(name.to_owned()))
        .unwrap_or_else(|| {
            let held: Vec<&str> = rows
                .iter()
                .filter_map(|entry| entry["name"].as_str())
                .collect();
            panic!("the recording's {group} group carries no {name} row; it carries {held:?}")
        })
        .clone()
}

/// One recorded verb row, by the name the oracle gave it.
fn verb(name: &str) -> Value {
    row("verbs", name)
}

/// One recorded handler-status row: the status the pin's own handler left beside
/// the status its dispatcher answered.
fn handler_row(name: &str) -> Value {
    row("handler_status", name)
}

/// One recorded material row, by the name the oracle gave the face.
fn material(name: &str) -> Value {
    row("materials", name)
}

/// One recorded row of the `zipped_element` probe, by the LLSD type it asks about.
fn zipped_element(type_name: &str) -> Value {
    let rows = recording()["zipped_element"]
        .as_array()
        .expect("the recording carries a zipped_element group");
    rows.iter()
        .find(|entry| entry["type"] == Value::String(type_name.to_owned()))
        .unwrap_or_else(|| panic!("the zipped_element probe carries no {type_name} row"))
        .clone()
}

/// The request bytes one recorded row was driven with.
fn recorded_request(name: &str) -> Vec<u8> {
    decode(verb(name)["request"].as_str().expect("request"))
}

/// The reply bytes one recorded row answers.
fn recorded_body(name: &str) -> Vec<u8> {
    decode(verb(name)["body_bytes"].as_str().expect("body_bytes"))
}

fn decode(text: &str) -> Vec<u8> {
    STANDARD
        .decode(text)
        .unwrap_or_else(|error| panic!("not base64: {error}"))
}

fn sha256(bytes: &[u8]) -> String {
    format!("{:x}", Sha256::digest(bytes))
}

/// The recording is what the pinned oracle wrote at Pin10: its digest is the
/// SHA-256 of the file's own bytes, in the repository's format, and the revision
/// both `revision.txt` and the document itself name is the pin.
#[test]
fn the_materials_recording_is_what_the_pin_wrote() {
    let path = fixture_path("cases.json");
    let bytes = std::fs::read(&path).unwrap_or_else(|error| panic!("{path:?}: {error}"));
    let recorded = read_fixture("digest.txt");
    assert_eq!(
        recorded.trim(),
        sha256(&bytes),
        "fixtures/materials-cap/cases.json is not the file the pinned oracle wrote"
    );
    let named = recording()["revision"].as_str().unwrap_or_default();
    assert!(
        named.starts_with("7dbaf74dd6"),
        "the recording is from {named}, not from Pin10"
    );
    assert_eq!(
        read_fixture("revision.txt").trim(),
        named,
        "revision.txt and the document name different revisions"
    );
}

fn client() -> reqwest::Client {
    reqwest::Client::builder()
        .redirect(reqwest::redirect::Policy::none())
        .build()
        .expect("client")
}

/// The region server ini the grants are built from, with the materials module's
/// two keys left at their shipped defaults and the world map's tile generation
/// off, as `world_map_endpoints.rs` leaves it.
fn config() -> ferroan_config::Config {
    config_with("")
}

/// The same ini with lines appended to its `[Materials]` section, which is how
/// the unit tests in `crates/ferroan-region/src/materials.rs` move those two keys:
/// the config has no setter, so a test that wants a different value writes a
/// different document.
fn config_with(materials: &str) -> ferroan_config::Config {
    let section = if materials.is_empty() {
        String::new()
    } else {
        format!("[Materials]\n{materials}\n")
    };
    ferroan_config::Config::parse(&format!(
        "[Network]\nhttp_listener_port=9100\nbind_ip_address=127.0.0.2\n\
         [GridService]\nGridServerURI=http://127.0.0.1:8003\n\
         [PresenceService]\nPresenceServerURI=http://127.0.0.1:8003\n\
         [GridUserService]\nGridUserServerURI=http://127.0.0.1:8003\n\
         [Map]\nGenerateMaptiles=false\n{section}"
    ))
    .expect("config")
}

/// Binds an ephemeral loopback port and returns its base URL and the listener,
/// so a registry can be built over the URL it will be served on: the granted
/// cap URLs are built from the base at registration time.
async fn bind() -> (String, TcpListener) {
    let listener = TcpListener::bind("127.0.0.1:0").await.expect("bind");
    let port = listener.local_addr().expect("port").port();
    (format!("http://127.0.0.1:{port}"), listener)
}

/// One store over a clock the test moves by hand, so the GET's thirty-second
/// window (756-758) is a fact of the test and not of the wall clock.
fn store_with_clock(now: f64) -> (Arc<MaterialsCaps>, Arc<Mutex<f64>>) {
    let ticker = Arc::new(Mutex::new(now));
    let reading = Arc::clone(&ticker);
    let store = Arc::new(Mutex::new(MaterialsStore::new()));
    let caps = Arc::new(MaterialsCaps::with_clock(
        Arc::clone(&store),
        Arc::new(move || *reading.lock().unwrap()),
    ));
    (caps, ticker)
}

/// The door over a socket: a registry over the grant set the region builds, an
/// agent registered against it, and the listener served.
async fn door(now: f64) -> (String, Arc<MaterialsCaps>, Arc<Mutex<f64>>, reqwest::Client) {
    let grants = caps_policy::cap_grants(&config()).expect("grants");
    let (caps, ticker) = store_with_clock(now);
    let (base, listener) = bind().await;
    let registry =
        CapsRegistry::with_grants(&base, grants, Some(caps.service())).expect("registry");
    registry
        .register_agent(
            SEED_PATH,
            Uuid::parse_str("92392392-3923-9239-2392-392392392392").expect("agent"),
        )
        .expect("register");
    tokio::spawn(async move {
        axum::serve(listener, registry.router())
            .await
            .expect("serve");
    });
    (base, caps, ticker, client())
}

/// The URL the seed answers for one name. `crates/ferroan-client/src/caps.rs`
/// 1035-1037 omits a name the grant set does not hold, so asking for exactly one is
/// what proves the grant.
async fn seed_url(base: &str, http: &reqwest::Client, name: &str) -> String {
    let seed = http
        .post(format!("{base}{SEED_PATH}"))
        .header(CONTENT_TYPE, "application/llsd+xml")
        .body(format!(
            "<llsd><array><string>{name}</string></array></llsd>"
        ))
        .send()
        .await
        .expect("seed");
    assert_eq!(seed.status(), StatusCode::OK);
    let bytes = seed.bytes().await.expect("seed body");
    let parsed = from_xml(&bytes).expect("seed llsd");
    let url = parsed.get(name).to_osd_string();
    assert!(
        url.starts_with(&format!("{base}/")),
        "the granted URL {url:?} is not on this region's listener"
    );
    url
}

/// One GET over the door, its body read out. The pin's `RenderMaterialsGetCap`
/// (750-782) reads nothing from its request, so the request carries nothing.
async fn get_over_the_door(http: &reqwest::Client, url: &str) -> Vec<u8> {
    http.get(url)
        .send()
        .await
        .expect("get")
        .bytes()
        .await
        .expect("body")
        .to_vec()
}

/// The rows a reply carries, inflated out of its `Zipped` binary. The inner
/// document is LLSD **binary** (`ZCompressOSD` 796-803 compresses
/// `SerializeLLSDBinary`), so this is the same walk a viewer's client does.
fn rows_of(body: &[u8]) -> Vec<Llsd> {
    let document = from_xml(body).expect("the reply is LLSD XML");
    let zipped = document.get("Zipped").as_binary().to_vec();
    let inner = z_decompress_to_osd(&zipped, MAX_ZIPPED_BYTES).expect("the inner document");
    inner.as_array().to_vec()
}

/// A reply with the bytes between `<binary>` and `</binary>` removed. What is left
/// is the envelope — the LLSD element's name and the XML around it — and the part
/// removed is the deflate stream, which is the one part of a reply the pin's
/// `DeflateStream` and flate2's `Compression::best` do not write alike.
fn envelope(body: &[u8]) -> Vec<u8> {
    let text = std::str::from_utf8(body).expect("a reply is XML text");
    const OPEN: &str = "<binary>";
    const CLOSE: &str = "</binary>";
    let open = text.find(OPEN).expect("the reply carries a binary element");
    let close = text.find(CLOSE).expect("the binary element is closed");
    // The two offsets are byte offsets: `str::find` answers them as such, so
    // slicing the bytes and slicing the string agree and the former is the one
    // `sliced_string_as_bytes` asks for.
    let bytes = text.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    out.extend_from_slice(&bytes[..open]);
    out.extend_from_slice(&bytes[close + CLOSE.len()..]);
    out
}

/// The document a reply carries, **before** compression: the `Zipped` element's
/// bytes read out and inflated with a plain zlib decoder rather than with
/// [`z_decompress_to_osd`], so the recording's `inflated_*` digests are compared
/// against bytes neither side's own LLSD parser has touched. The pin records the
/// same figure from `ZDecompressBytesToOsd` (805-813) and
/// `SerializeLLSDBinary` (798), which is the walk 796-803 runs in reverse.
fn inflated(body: &[u8]) -> Vec<u8> {
    let document = from_xml(body).expect("the reply is LLSD XML");
    raw_inflate(document.get("Zipped").as_binary())
}

/// A deflate stream read with a plain zlib decoder, which is what 808's
/// `ZLibStream` opens it as and what [`z_decompress_to_osd`] opens it as one layer
/// down. Used directly on the recording's `zip` group, where the stream and not a
/// reply is what is under observation.
fn raw_inflate(stream: &[u8]) -> Vec<u8> {
    let mut out = Vec::new();
    flate2::read::ZlibDecoder::new(stream)
        .read_to_end(&mut out)
        .expect("the stream is a zlib stream, which 808 opens it as");
    out
}

fn inflated_sha(body: &[u8]) -> String {
    sha256(&inflated(body))
}

/// The viewer's request document: `Zipped` holding the deflate stream of an LLSD
/// array of the ids asked for — the shape 488-497 reads and `ZDecompressBytesToOsd`
/// answers.
fn request_document(ids: &[Uuid]) -> Vec<u8> {
    let array = Llsd::Array(
        ids.iter()
            .map(|id| Llsd::Binary(id.as_bytes().to_vec()))
            .collect(),
    );
    let zipped = z_compress_osd(&array).expect("compress");
    let mut map = Map::new();
    map.insert("Zipped".to_owned(), Llsd::Binary(zipped));
    to_xml(&Llsd::Map(map))
}

/// The face names one recorded row holds its store with.
fn names_of(entry: &Value) -> Vec<&str> {
    entry["store"]
        .as_array()
        .expect("a row carries its store")
        .iter()
        .map(|held| held.as_str().expect("a face name"))
        .collect()
}

/// Fill the store the way the asset service hands a material over, from the pin's
/// own bytes: each named row's `osmaterial` data goes through
/// [`MaterialsStore::decode_asset`], which is the half of `GetStoredMaterialInFace`
/// (377-435) that runs once the bytes have arrived — decode at 404, construct at
/// 412, and the id **assigned** at 422 rather than recomputed.
///
/// Four claims are checked on the way in, and they are why the store is filled
/// from the recording rather than rebuilt field by field. The asset bytes are the
/// bytes the recording digested. The stored face keeps the id the asset service
/// would have named for it, which is the pin's own behaviour at 422 and not a
/// claim about `gen_id`: the codec does not round trip, so the id generated from
/// the un-decoded face is not the id a second `genID` over the decoded one would
/// give, and the pin never asks it to be. Ferroan's `to_llsd_xml` reproduces the
/// pin's `toLLSDxml` over the **decoded** record byte for byte, which is the
/// recording's `stored_asset` and its `round_trip_is_lossy` flag both. And
/// Ferroan's `to_osd` reproduces the pin's `toOSD` over that same decoded record,
/// which is the `Material` map the cap answers with and the recording's
/// `stored_osd`.
fn seed_recorded(caps: &MaterialsCaps, names: &[&str]) -> Vec<Uuid> {
    let mut ids = Vec::with_capacity(names.len());
    for name in names {
        let entry = material(name);
        let id = Uuid::parse_str(entry["id"].as_str().expect("the recorded id"))
            .unwrap_or_else(|error| panic!("{name}: the recorded id is not a uuid: {error}"));
        let asset = decode(entry["asset"].as_str().expect("the recorded asset"));
        assert_eq!(
            sha256(&asset),
            entry["asset_sha256"].as_str().expect("the recorded digest"),
            "{name}: the asset bytes are not the bytes the recording digested"
        );
        let reencoded = decode(entry["stored_asset"].as_str().expect("the stored asset"));
        assert_eq!(
            sha256(&reencoded),
            entry["stored_asset_sha256"]
                .as_str()
                .expect("the stored digest"),
            "{name}: the stored asset bytes are not the bytes the recording digested"
        );
        assert_eq!(
            entry["round_trip_is_lossy"].as_bool().expect("the flag"),
            reencoded != asset,
            "{name}: the recording's lossy flag is not what its two byte strings say"
        );

        let mut guard = caps.store().lock().unwrap();
        let stored = match guard.decode_asset(id, &asset) {
            DecodedAsset::Stored(stored) => stored,
            other => panic!("{name}: {other:?} for the pin's own asset bytes"),
        };
        assert_eq!(
            stored.id, id,
            "{name}: 422 assigns the id the asset service named, it does not recompute it"
        );
        assert_eq!(
            stored.to_asset_bytes(),
            reencoded,
            "{name}: Ferroan's second round trip is not the pin's"
        );
        assert_eq!(
            to_xml_spaced(&stored.to_osd()),
            entry["stored_osd"]
                .as_str()
                .expect("the stored osd")
                .as_bytes(),
            "{name}: Ferroan's to_osd is not the map the pin's cap answers with"
        );
        ids.push(id);
    }
    ids
}

/// 232-242 registers both names on every agent, each at a path minted with
/// `UUID.Random()`, so no two runs agree and the recording never carries one. What
/// it carries is the shape: the name landed, its path is a uuid, the listener
/// holds that path and the handler is a `SimpleStreamHandler`.
#[test]
fn the_recording_says_both_names_are_registered_at_a_minted_path() {
    for name in [RENDER_MATERIALS_CAP, PBR_CAP] {
        let entry = row("registration", name);
        assert_eq!(entry["registered"].as_bool(), Some(true), "{name}");
        assert_eq!(entry["path_is_uuid"].as_bool(), Some(true), "{name}");
        assert_eq!(entry["listener_has_path"].as_bool(), Some(true), "{name}");
        assert_eq!(
            entry["handler_is_simple_stream"].as_bool(),
            Some(true),
            "{name}"
        );
    }
}

/// The pin's `AddRegion` (91-102) returns before it subscribes when the module is
/// off, and `OnRegisterCaps` (230-243) registers what the module holds. So the
/// grant follows the module's own switch, and the PBR name is not in the set at
/// all.
#[test]
fn the_region_grants_the_name_and_not_the_pbr_one() {
    let grants = caps_policy::cap_grants(&config()).expect("grants");
    assert!(
        grants.contains(RENDER_MATERIALS_CAP),
        "the region does not grant {RENDER_MATERIALS_CAP}, so no seed answers it"
    );
    assert!(
        !grants.contains(PBR_CAP),
        "{PBR_CAP} is granted but its handler is a refusal, which is a URL a viewer cannot use"
    );

    let grants = caps_policy::cap_grants(&config_with("enable_materials = false"))
        .expect("grants with the module off");
    assert!(
        !grants.contains(RENDER_MATERIALS_CAP),
        "the module is off, so 91-102 has already returned and nothing is registered"
    );
}

/// `Initialise` (70-83) reads both keys before `AddRegion` tests the first, so a
/// value Nini's `GetBoolean` or `GetInt` would throw on ends the region's startup
/// here too, rather than being read as false.
#[test]
fn a_value_the_pins_nini_would_throw_on_ends_the_grant_set() {
    assert!(
        caps_policy::cap_grants(&config_with("enable_materials = yes")).is_err(),
        "`yes` is not `true` or `false`, and GetBoolean throws on it"
    );
    assert!(
        caps_policy::cap_grants(&config_with("MaxMaterialsPerTransaction = 3.5")).is_err(),
        "GetInt throws on 3.5, and RegionLoaded (116-127) has not run to read it"
    );
}

/// `GetPutEmptyResponseBytes` (68), read out of the pinned assembly rather than
/// transcribed, and the document a first GET on an empty store computes at 778.
/// They are the same bytes, which is why the unreachable `??` at 780 is a claim
/// about the code and not about the wire.
#[test]
fn the_empty_store_reply_is_the_pins_own_constant() {
    let entry = row("empty_response", "get-put-empty-response-bytes");
    let bytes = decode(entry["body_bytes"].as_str().expect("body_bytes"));
    assert_eq!(
        bytes, EMPTY_MATERIALS_RESPONSE,
        "the constant the pin holds is not the constant this port carries"
    );
    assert_eq!(
        bytes.len(),
        entry["length"].as_u64().expect("length") as usize
    );
    assert_eq!(
        entry["body_sha256"].as_str().expect("digest"),
        sha256(&bytes)
    );
}

/// The whole door in one pass: the seed answers the name, the URL it answers is
/// reachable, and a GET over an empty store is the bytes the pinned serializer
/// wrote — `OSDParser.SerializeLLSDXmlToBytes` at 778, which is `ferroan_llsd`'s
/// one-argument form and not the spaced one 546 answers a POST with.
#[tokio::test]
async fn the_seed_answers_the_url_and_a_get_over_it_is_the_pinned_bytes() {
    let (base, _caps, _ticker, http) = door(0.0).await;
    let url = seed_url(&base, &http, RENDER_MATERIALS_CAP).await;

    let got = http.get(&url).send().await.expect("get");
    assert_eq!(got.status(), StatusCode::OK);
    let entry = verb("empty-get");
    // The pin's handler names no content type on any path, so what goes out is
    // `HttpResponse.DefaultContentType` (10, used at 262) and the recording read
    // that field out of the pinned assembly rather than transcribing it.
    assert_eq!(
        entry["content_type_set"].as_bool(),
        Some(false),
        "the recording says the pin's handler named no content type"
    );
    assert_eq!(
        got.headers()[CONTENT_TYPE],
        entry["content_type_default"]
            .as_str()
            .expect("content_type_default"),
        "Ferroan's content type is not the default the pin's layer sends"
    );
    let body = got.bytes().await.expect("body");
    assert_eq!(
        body.as_ref(),
        EMPTY_MATERIALS_RESPONSE,
        "an empty store answers the document 778 computes, byte for byte"
    );

    assert_eq!(entry["status"].as_i64(), Some(200));
    assert_eq!(
        decode(entry["body_bytes"].as_str().expect("body_bytes")),
        body.as_ref(),
        "Ferroan's empty-store GET is not the bytes the pinned serializer wrote"
    );
    assert_eq!(
        entry["body_sha256"].as_str().expect("digest"),
        sha256(&body),
        "the recorded digest is not the body's"
    );
}

/// The eight rows the pin and Ferroan answer alike, replayed over the door: the
/// recorded request bytes out with the recorded verb, the recorded reply back, and
/// the recorded status between them. Each row gets its own door and its own store,
/// because the rows are independent observations of the pin and not a sequence.
///
/// The two groups are compared at different depths and the reason is measured
/// here rather than taken on trust. [`ALIKE`] is compared whole, down to the
/// recorded length and digest, because every one of its bodies is empty or the
/// constant's own twelve bytes. [`SAME_ROWS`] is compared after inflation and by
/// envelope, and asserts that Ferroan's body is longer by exactly the bytes
/// [`STREAM_DELTA`] records: the stream is the divergence, and a row that stopped
/// diverging — or diverged by a different amount — would mean the measurement
/// behind the split was stale.
#[tokio::test]
async fn every_row_the_pin_answers_alike_is_answered_alike_over_the_door() {
    for name in ALIKE.iter().chain(SAME_ROWS.iter()) {
        let entry = verb(name);
        let (base, caps, _ticker, http) = door(0.0).await;
        let url = seed_url(&base, &http, RENDER_MATERIALS_CAP).await;
        seed_recorded(&caps, &names_of(&entry));

        let request = match entry["verb"].as_str().expect("verb") {
            "GET" => http.get(&url),
            "POST" => http.post(&url),
            "DELETE" => http.delete(&url),
            other => panic!("the {name} row is a {other}, which is in neither group"),
        };
        let answered = request
            .header(CONTENT_TYPE, "application/llsd+xml")
            .body(recorded_request(name))
            .send()
            .await
            .unwrap_or_else(|error| panic!("{name}: {error}"));

        let pinned = entry["status"].as_i64().expect("status");
        assert_eq!(
            answered.status().as_u16() as i64,
            pinned,
            "{name}: Ferroan did not answer the status the pin answered"
        );
        assert_eq!(
            entry["request_sha256"].as_str().expect("digest"),
            sha256(&recorded_request(name)),
            "{name}: the request replayed is not the request the pin answered"
        );

        let body = answered.bytes().await.expect("body");
        let expected = recorded_body(name);
        if expected.is_empty() {
            assert!(
                body.is_empty(),
                "{name}: the pin answered a {pinned} with nothing and Ferroan answered {} bytes",
                body.len()
            );
            continue;
        }
        assert_eq!(
            rows_of(&body),
            rows_of(&expected),
            "{name}: the inflated document is not the one the pinned code wrote"
        );
        assert_eq!(
            inflated_sha(&body),
            entry["inflated_sha256"]
                .as_str()
                .expect("the inflated digest"),
            "{name}: the document Ferroan compressed is not the document the pin compressed"
        );
        assert_eq!(
            inflated(&body).len(),
            entry["inflated_length"]
                .as_i64()
                .expect("the inflated length") as usize,
            "{name}: the document's length is not the recording's"
        );

        if ALIKE.contains(name) {
            assert_eq!(
                body.as_ref(),
                expected.as_slice(),
                "{name} is in ALIKE, so its body is not the bytes the pinned code wrote"
            );
            assert_eq!(
                body.len(),
                entry["body_length"].as_u64().expect("length") as usize,
                "{name}: the recorded length is not Ferroan's"
            );
            assert_eq!(
                entry["body_sha256"].as_str().expect("digest"),
                sha256(&body),
                "{name}: the recorded digest is not the body's"
            );
        } else {
            assert_ne!(
                body.as_ref(),
                expected.as_slice(),
                "{name} is in SAME_ROWS, so its body happens to be the pin's and the \
                 split between the two groups needs re-measuring"
            );
            let recorded = entry["body_length"].as_u64().expect("length");
            assert!(
                body.len() as u64 > recorded,
                "{name}: Ferroan's stream is not the longer one, so the split between \
                 ALIKE and SAME_ROWS needs re-measuring"
            );
            assert_eq!(
                body.len() as u64 - recorded,
                STREAM_DELTA
                    .iter()
                    .find(|(row, _)| *row == *name)
                    .unwrap_or_else(|| panic!("{name} is in SAME_ROWS and not in STREAM_DELTA"))
                    .1,
                "{name}: the stream's margin moved, so the measurement the split rests on is stale"
            );
            assert_eq!(
                envelope(&body),
                envelope(&expected),
                "{name}: the envelope around the stream is not the pin's"
            );
            assert_eq!(
                envelope(&body).len(),
                ENVELOPE_BYTES,
                "{name}: the envelope is not the {ENVELOPE_BYTES} bytes it claims"
            );
        }
    }
}

/// The one row the two do not answer alike for a reason that is not a status:
/// 762-770 enumerates `m_Materials`, a `Dictionary` whose order the pin does not
/// fix and a viewer does not read because it keys on `ID`. Ferroan sorts, says so,
/// and holds the pin's own rows — so the comparison is the recorded rows
/// reordered by id, and the row is worth nothing unless the pin's own order is
/// **not** sorted, which is asserted rather than assumed.
#[tokio::test]
async fn the_whole_store_reply_holds_the_pins_rows_in_ferroan_s_order() {
    let (base, caps, _ticker, http) = door(0.0).await;
    let url = seed_url(&base, &http, RENDER_MATERIALS_CAP).await;
    let entry = verb("held-get-two");
    seed_recorded(&caps, &names_of(&entry));

    let answered = http.get(&url).send().await.expect("get");
    let ferroan = rows_of(&answered.bytes().await.expect("body"));

    let pinned = rows_of(&recorded_body("held-get-two"));
    let mut sorted = pinned.clone();
    sorted.sort_by_key(|held| held.get("ID").as_binary().to_vec());
    assert_ne!(
        pinned, sorted,
        "the pin's own order happens to be sorted here, so this row witnesses nothing"
    );
    assert_eq!(
        ferroan, sorted,
        "Ferroan's rows are not the pin's rows reordered by id"
    );
    assert_eq!(ferroan.len(), 2);
    assert_eq!(
        ferroan[0].get("ID").as_binary(),
        Uuid::parse_str(material("two")["id"].as_str().expect("id"))
            .expect("the recorded id")
            .as_bytes(),
        "sorted by id puts `two` (85ba…) before `plain` (9d8b…)"
    );
}

/// A material the store holds reaches the wire through the door, and the GET's
/// cache is the pin's: 756 rebuilds when the cache is null or older than the
/// window, 758 stamps **before** the rebuild, and 780 answers `CacheGet`. The
/// window is the recording's own number, not a literal here, and the sequence is
/// the recording's own — seed one, read twice, add a second, move the stamp past
/// the window, read again — so the three digests the pin recorded are compared
/// rather than merely recounted.
#[tokio::test]
async fn a_get_over_the_door_carries_a_material_and_honours_the_cache_window() {
    let (base, caps, ticker, http) = door(0.0).await;
    let url = seed_url(&base, &http, RENDER_MATERIALS_CAP).await;
    let recorded = row("cache", "get-cache-window");
    assert_eq!(
        recorded["window_seconds"].as_f64(),
        Some(GET_CACHE_SECONDS),
        "the pin's window is not the constant this port holds"
    );
    assert_eq!(recorded["inside_window_same"].as_bool(), Some(true));
    assert_eq!(recorded["after_window_differs"].as_bool(), Some(true));
    assert_eq!(
        recorded["cache_get_equals_last_reply"].as_bool(),
        Some(true)
    );

    seed_recorded(&caps, &["plain"]);
    let first = get_over_the_door(&http, &url).await;
    assert_eq!(
        rows_of(&first).len(),
        1,
        "756 finds no cache and rebuilds, so the first answer carries the one held material"
    );
    assert_eq!(
        inflated_sha(&first),
        recorded["first_inflated_sha256"].as_str().expect("digest"),
        "the pin's first document is not the document Ferroan answers"
    );

    // Inside the window the store is not read again, so the second answer is the
    // first document and not the material that has since joined the store.
    seed_recorded(&caps, &["two"]);
    let second = get_over_the_door(&http, &url).await;
    assert_eq!(
        second.as_slice(),
        first.as_slice(),
        "756-770 answers the cached document inside the window"
    );
    assert_eq!(
        inflated_sha(&second),
        recorded["second_inflated_sha256"].as_str().expect("digest"),
        "the second document is not the pin's, and it should be the first's: 756 \
         answers CacheGet inside the window"
    );

    // Past the window the store is read again, and the row count and the digest
    // are the recording's own.
    *ticker.lock().unwrap() += GET_CACHE_SECONDS + 1.0;
    let past = get_over_the_door(&http, &url).await;
    assert_ne!(
        past.as_slice(),
        second.as_slice(),
        "the far side of the window answered the cache again"
    );
    let rows = rows_of(&past);
    assert_eq!(
        rows.len(),
        recorded["after_window_rows"].as_u64().expect("rows") as usize,
        "the rebuild did not pick up the material that joined the store"
    );
    assert_eq!(
        inflated(&past).len(),
        recorded["after_window_inflated_length"]
            .as_i64()
            .expect("length") as usize,
        "the rebuilt document's length is not the recording's"
    );
    // Not a digest: the rebuild holds two rows and 769-777 enumerates a dictionary
    // whose order the pin does not fix, while Ferroan sorts by id. The length above
    // is order-independent and the rows below are the pin's own, reordered the way
    // `the_whole_store_reply_holds_the_pins_rows_in_ferroan_s_order` measures.
    let mut pinned = rows_of(&recorded_body("held-get-two"));
    pinned.sort_by_key(|held| held.get("ID").as_binary().to_vec());
    assert_eq!(rows, pinned, "the rebuild is not the pin's two rows");

    // The material the asset service would have handed over, on the wire as the
    // pin's own map and in the pin's own field names. `stored_osd` and not `osd`:
    // the store holds the decoded face, so this is the map the pin's cap answers
    // with for the material as it stands after 404 and 412. The row is found by its
    // id and not by its position, because the store now holds two materials and
    // Ferroan sorts: `two` (85ba…) comes before `plain` (9d8b…).
    let id =
        Uuid::parse_str(material("plain")["id"].as_str().expect("id")).expect("the recorded id");
    let plain = rows
        .iter()
        .find(|held| held.get("ID").as_binary() == id.as_bytes())
        .unwrap_or_else(|| panic!("the rebuild carries no row for the material named {id}"));
    let expected = from_xml(
        material("plain")["stored_osd"]
            .as_str()
            .expect("the stored osd")
            .as_bytes(),
    )
    .expect("the recorded stored_osd");
    assert_eq!(
        plain.get("Material"),
        &expected,
        "the row's material is not the pin's toOSD map"
    );
    let held = plain.get("Material").as_map().expect("the material map");
    assert_eq!(
        held.get("SpecExp").expect("SpecExp").as_i32(),
        51,
        "SpecularLightExponent's default, the pin's 108"
    );
    assert_eq!(
        held.get("NormRepeatX").expect("NormRepeatX").as_i32(),
        10_000,
        "the wire scale is 10000 and the default repeat is 1"
    );
    let colour = held.get("SpecColor").expect("SpecColor").as_array();
    assert_eq!(
        colour.len(),
        4,
        "SpecColor is four elements and its fourth is the literal 255 (277)"
    );
    assert_eq!(
        colour[3].as_i32(),
        255,
        "the dead SpecularLightColorA never goes out as the fourth element"
    );

    // The other material's loss, on the wire and beside the recording's own two
    // figures for it. `two` is built with `NormalOffsetX = -1.2f`; its asset writes
    // `(int)(10000f * -1.2f + 0.5f)` = -11999 (289, 300), the store decodes that at
    // `0.0001f` (169) and the cap writes the result back with the truncating cast,
    // which lands on -11998. The face a PUT would have stored answers -12000, and
    // the recording holds both: `osd` is the un-decoded face's map and `stored_osd`
    // is the one that is on the wire. Neither figure is a defect of this port —
    // the pin's own constructor scales by the same `0.0001f` at 169 — and the
    // assertion on the second is what says so.
    let second =
        Uuid::parse_str(material("two")["id"].as_str().expect("id")).expect("the recorded id");
    let decoded = rows
        .iter()
        .find(|held| held.get("ID").as_binary() == second.as_bytes())
        .unwrap_or_else(|| panic!("the rebuild carries no row for the material named {second}"))
        .get("Material")
        .as_map()
        .expect("the material map");
    assert_eq!(
        decoded.get("NormOffsetX").expect("NormOffsetX").as_i32(),
        -11_998,
        "the wire does not carry what the decoded face encodes to"
    );
    let un_decoded = from_xml(material("two")["osd"].as_str().expect("osd").as_bytes())
        .expect("the recorded osd");
    let un_decoded = un_decoded.as_map().expect("the recorded osd is a map");
    assert_eq!(
        un_decoded.get("NormOffsetX").expect("NormOffsetX").as_i32(),
        -12_000,
        "the recording's un-decoded map no longer disagrees with the wire, so the \
         lossy round trip this test measures needs re-reading"
    );
}

/// 542-545 compresses the reply's array with `ZCompressOSD(value, false)` (796-803)
/// and the recording carries three of those compressions: the empty array the
/// constant holds, and two of a material's own maps. What is compared is the
/// **document**, in both directions: the pin's stream inflates to the recorded
/// bytes through a plain zlib decoder and through [`z_decompress_to_osd`], and
/// Ferroan's stream inflates to the same bytes.
///
/// The stream itself is compared only where the two compressors are measured to
/// agree — the empty array's twelve bytes, which is the whole of
/// [`EMPTY_MATERIALS_RESPONSE`]'s claim and the reason the `empty-get` row answers
/// byte for byte — and on the two larger documents this asserts they do **not**
/// agree. A claim that flate2's `Compression::best` over miniz_oxide and .NET's
/// `DeflateStream` write the same bytes would be a claim about two deflate
/// implementations and not about this cap; a viewer inflates before it reads, so
/// nothing on the wire depends on it, and AGENTS.md §1 asks for the observable
/// behaviour and not for the compressor's internals.
#[test]
fn the_zip_helpers_agree_with_the_pin_s_over_the_same_documents() {
    let rows = recording()["zip"]
        .as_array()
        .expect("the recording carries a zip group");
    assert_eq!(rows.len(), 3);
    for entry in rows {
        let name = entry["name"].as_str().expect("name");
        let value = from_xml(entry["value"].as_str().expect("value").as_bytes())
            .expect("the recorded value");
        let compressed = decode(entry["compressed"].as_str().expect("compressed"));
        assert_eq!(
            compressed.len(),
            entry["compressed_length"].as_u64().expect("length") as usize
        );
        assert_eq!(
            entry["compressed_sha256"].as_str().expect("digest"),
            sha256(&compressed)
        );
        assert_eq!(
            entry["use_header"].as_bool(),
            Some(false),
            "{name}: the pin compresses without a header"
        );
        assert_eq!(
            from_xml(entry["round_trip"].as_str().expect("round_trip").as_bytes())
                .expect("the pin's round trip"),
            value,
            "{name}: the pin's own decompressed document is not the document it compressed"
        );

        // The pin's stream through Ferroan's decoder, and Ferroan's stream through
        // Ferroan's: the same document out of each.
        assert_eq!(
            z_decompress_to_osd(&compressed, MAX_ZIPPED_BYTES).expect("the pin's stream"),
            value,
            "{name}: the pin's own stream does not round trip through this port"
        );
        let mine = z_compress_osd(&value).expect("compress");
        assert_eq!(
            z_decompress_to_osd(&mine, MAX_ZIPPED_BYTES).expect("Ferroan's stream"),
            value,
            "{name}: Ferroan's stream does not carry the document"
        );

        // The two streams' contents agree byte for byte, and so does Ferroan's LLSD
        // binary writer with the `SerializeLLSDBinary` (798) the pin compressed.
        let theirs = raw_inflate(&compressed);
        assert_eq!(
            raw_inflate(&mine),
            theirs,
            "{name}: the two compressors do not agree on the document they carry"
        );
        assert_eq!(
            ferroan_llsd::binary::to_binary(&value),
            theirs,
            "{name}: Ferroan's binary writer is not the pin's SerializeLLSDBinary"
        );

        if name == "empty-array" {
            assert_eq!(
                mine, compressed,
                "the empty array's stream is where the two compressors are measured to \
                 agree, and GetPutEmptyResponseBytes (68) is the constant that holds it"
            );
        } else {
            assert_ne!(
                mine, compressed,
                "{name} is recorded as a stream the two compressors do not write alike; \
                 if they now do, the split the reply test draws between ALIKE and \
                 SAME_ROWS needs re-measuring"
            );
        }
    }
    assert!(
        rows.iter()
            .any(|entry| entry["name"] == Value::String("empty-array".to_owned())),
        "the zip group carries no empty-array row, so the constant's own compression \
         is not witnessed"
    );
}

/// Q923 FIX 2: an id the viewer spells as an LLSD `<uuid>` element is read the way
/// the pin reads one, as bytes and not as an element type.
///
/// The element conversion at 502 against the pin's own construction, row by row.
///
/// `id_from_bytes` is what `new(elem.AsBinary(), 0)` answered on the pin and
/// `id_threw` the exception it threw, both read out of the recording and not
/// recomputed here. The construction throws on nothing the probe measured, so the
/// pin names an id for every element but a map and the absent key.
/// [`to_osd_row_ids`] models the call for the three spellings a viewer writes an id
/// in and answers nothing for the fixed-width kinds, so the two agree on the two
/// rows whose bytes reach sixteen and differ on the rest — where the pin's id is
/// those bytes and zeros, which no `osmaterial` a grid handed out carries, and
/// 515-523 skips it there as Ferroan's silence skips it here.
///
/// The divergence is asserted and not hidden, so a pin bump that moved either half
/// reddens here: this fails if the construction starts throwing on a short array,
/// if it stops answering one, or if Ferroan begins answering a spelling the port
/// does not model.
#[test]
fn the_element_conversion_agrees_where_it_claims_and_differs_where_it_does_not() {
    // A map is the one element the pin's `AsBinary` throws on. The two assertions
    // below measure the probe's half of that — the call answers no bytes and no id
    // — and not what either side does with the throw at a call site, which the two
    // sites answer differently: at 491 the read sits outside the `try` at 493 and
    // the throw reaches a 500 (`post-zipped-is-a-map`, TB468), while at 502 it sits
    // inside the loop's own `try` at 500, whose `catch` at 526-530 logs and
    // continues and the ids behind the element are answered. `post-element-is-a-map`
    // records that second row over the pin's handler, the map first so that a walk
    // which stopped at the throw could not answer it, and
    // `a_map_element_inside_the_array_is_skipped_and_the_id_behind_it_is_answered`
    // replays it over the door.
    let map = zipped_element("map");
    assert_eq!(map["threw"].as_str(), Some("InvalidCastException"));
    assert!(
        map["id_from_bytes"].is_null(),
        "the pin's construction now runs on a map element, so the element conversion \
         this test names is not the one it measures"
    );
    assert!(to_osd_row_ids(&[Llsd::Map(Map::new())]).is_empty());

    for (type_name, element, modelled) in [
        ("integer", Llsd::Integer(7), false),
        ("string", Llsd::String("seven".to_owned()), false),
        ("array", Llsd::Array(Vec::new()), false),
        ("binary", Llsd::Binary(vec![1, 2, 3]), false),
        (
            "uuid",
            Llsd::Uuid(
                Uuid::parse_str("92392392-3923-9239-2392-392392392393")
                    .expect("a literal in this test"),
            ),
            true,
        ),
        (
            "long-string",
            Llsd::String("0123456789abcdefghij".to_owned()),
            true,
        ),
    ] {
        let row = zipped_element(type_name);
        let recorded = row["id_from_bytes"].as_str().unwrap_or_else(|| {
            panic!(
                "{type_name}: the pin's `new(elem.AsBinary(), 0)` answered no id, so \
                 this row is not the witness its half of the test names"
            )
        });
        let answered = to_osd_row_ids(&[element]).first().copied();
        if modelled {
            assert_eq!(
                answered,
                Some(Uuid::parse_str(recorded).expect("the recorded id parses")),
                "{type_name}: Ferroan's element conversion answers a different id \
                 from the pin's, on bytes both sides read the same way"
            );
        } else {
            assert_eq!(
                answered, None,
                "{type_name}: Ferroan now answers an id for a spelling the port does \
                 not model, so the divergence this test records is not the one it \
                 records"
            );
        }
    }
}

/// `RenderMaterialsPostCap` (473-551 at Pin10 `7dbaf74dd6`) walks the request's
/// array at 498 and reads each element at 502 with `new(elem.AsBinary(), 0)`. No
/// test for a binary element sits anywhere in that loop, and the `zipped_element`
/// probe measures what the call answers for all eight element types: sixteen bytes
/// for a `<uuid>` and twenty for the twenty-character string, against four, five,
/// zero and three for the integer, the string, the array and the short binary.
/// The same rows measure what the read makes of those bytes, and it throws on
/// **none** of them: it zero-fills to sixteen, so only a map — the one type whose
/// `AsBinary` throws at 491 — and the absent key name nothing.
///
/// The recorded `post-uuid-id` row is `held-get-one`'s store with the held id
/// spelled as a uuid instead of a binary, and the pin answers the two identically:
/// the recording carries the same body bytes, the same length and the same
/// inflated digest for both. Ferroan tested the element's type instead of its bytes
/// and dropped it, answering 200 with an empty array, so the row is driven here
/// over the door and compared with the recording and with the binary row alike.
#[tokio::test]
async fn a_uuid_element_is_read_as_bytes_and_answers_the_held_material() {
    // The probe's whole group, so an element type the pin's call answers cannot
    // join the recording without this test naming it.
    assert_eq!(
        recording()["zipped_element"]
            .as_array()
            .expect("group")
            .len(),
        8,
        "the zipped_element probe moved, so the element conversion this test names is \
         not the one it measures"
    );
    for (type_name, length, threw) in [
        ("integer", 4, None),
        ("string", 5, None),
        ("array", 0, None),
        ("binary", 3, None),
        ("uuid", 16, None),
        ("long-string", 20, None),
        ("map", 0, Some("InvalidCastException")),
        ("absent", 0, None),
    ] {
        let row = zipped_element(type_name);
        assert_eq!(
            row["as_binary_length"].as_u64(),
            Some(length),
            "{type_name}: AsBinary answered a different length from the pin's"
        );
        assert_eq!(
            row["threw"].as_str(),
            threw,
            "{type_name}: AsBinary threw a different exception from the pin's"
        );
    }

    // The recording answers the two spellings of one id with one reply.
    let row = verb("post-uuid-id");
    assert_eq!(row["status"].as_i64(), Some(200));
    assert_eq!(
        row["body_bytes"],
        verb("held-get-one")["body_bytes"],
        "the pin does not answer the uuid element as it answers the binary one, so \
         this row is not the evidence FIX 2 rests on"
    );

    let (base, caps, _ticker, http) = door(0.0).await;
    let url = seed_url(&base, &http, RENDER_MATERIALS_CAP).await;
    let ids = seed_recorded(&caps, &names_of(&row));
    assert_eq!(ids.len(), 1, "the row holds one material");

    let answered = http
        .post(&url)
        .header(CONTENT_TYPE, "application/llsd+xml")
        .body(recorded_request("post-uuid-id"))
        .send()
        .await
        .unwrap_or_else(|error| panic!("post-uuid-id: {error}"));
    assert_eq!(answered.status(), StatusCode::OK);
    let body = answered.bytes().await.expect("body");
    let rows = rows_of(&body);
    assert_eq!(
        rows.len(),
        1,
        "the uuid element was dropped, so the reply carries no row for the id the \
         store holds and the viewer is told the material is absent"
    );
    assert_eq!(
        inflated_sha(&body),
        row["inflated_sha256"].as_str().expect("digest"),
        "the document Ferroan compressed is not the document the pin compressed"
    );
    assert_eq!(
        inflated(&body),
        inflated(&recorded_body("post-uuid-id")),
        "the inflated document is not the one the pinned code wrote"
    );
    // 508-513 names the row with the id the element carried, which is the whole of
    // what the two spellings have to agree on.
    assert_eq!(
        rows[0].get("ID").as_binary(),
        ids[0].as_bytes(),
        "the answered row is not for the id the uuid element named"
    );
}

/// The one element the pin's read throws on, *inside* the request's array. 502
/// sits under the loop's own `try` at 500, whose `catch` at 526-530 logs and
/// `continue`s, so the element is skipped and the id behind it still appends its
/// row: 200 with one row. The same call at 491 sits outside any `try` and its
/// throw reaches a 500 (`post-zipped-is-a-map`, TB468), so the two rows are the
/// two halves of one contrast and this is the measurement the element
/// conversion's comment rests on.
///
/// The map goes **first**, ahead of the held id, on purpose: a walk that stopped
/// where the read threw would answer no rows here and the row would not tell it
/// from one that carried on, which is the only thing this row is for.
#[tokio::test]
async fn a_map_element_inside_the_array_is_skipped_and_the_id_behind_it_is_answered() {
    let row = verb("post-element-is-a-map");
    assert_eq!(
        row["status"].as_i64(),
        Some(200),
        "the pin did not carry on past the element its read threw on, so this row is \
         not the measurement the skip rests on"
    );
    // The pin's own reply, inflated out of its `Zipped` element: one row, the one
    // behind the map. Zero would mean the walk stopped and two would mean the map
    // named an id of its own.
    assert_eq!(
        rows_of(&recorded_body("post-element-is-a-map")).len(),
        1,
        "the recorded reply does not carry exactly the one row the element behind \
         the map named, so this row is not the measurement the skip rests on"
    );

    let (base, caps, _ticker, http) = door(0.0).await;
    let url = seed_url(&base, &http, RENDER_MATERIALS_CAP).await;
    let ids = seed_recorded(&caps, &names_of(&row));
    assert_eq!(ids.len(), 1, "the row holds one material");

    let answered = http
        .post(&url)
        .header(CONTENT_TYPE, "application/llsd+xml")
        .body(recorded_request("post-element-is-a-map"))
        .send()
        .await
        .unwrap_or_else(|error| panic!("post-element-is-a-map: {error}"));
    assert_eq!(answered.status(), StatusCode::OK);
    let body = answered.bytes().await.expect("body");
    let rows = rows_of(&body);
    assert_eq!(
        rows.len(),
        1,
        "Ferroan dropped the walk where the element threw, or answered a row for the \
         map itself, so the reply is not the one the pinned code answered"
    );
    assert_eq!(
        rows[0].get("ID").as_binary(),
        ids[0].as_bytes(),
        "the answered row is not for the id the element behind the map named"
    );
    assert_eq!(
        inflated_sha(&body),
        row["inflated_sha256"].as_str().expect("digest"),
        "the document Ferroan compressed is not the document the pin compressed"
    );
    assert_eq!(
        inflated(&body),
        inflated(&recorded_body("post-element-is-a-map")),
        "the inflated document is not the one the pinned code wrote"
    );
}

/// The five rows where Ferroan and the pin do not answer alike, each driven over
/// the door with its recorded request and compared with both halves of the
/// recording: Ferroan's status, and the status the pin's own handler left beside
/// the status its dispatcher answered.
///
/// Three are `tb467`: the handler sets a 400 and `preprocess` writes OK at 262
/// after every arm but the default, so the viewer is told the request succeeded
/// and given nothing to read. Ferroan answers the 400 it means, which AGENTS.md §1
/// allows because no viewer posts a document it cannot parse and nothing depends
/// on the overwrite.
///
/// The fourth is `tb468`: a `Zipped` element that is a **map** makes `AsBinary`
/// throw at 491, which sits outside the `try` at 493, so the throw escapes the
/// handler and `SimpleStreamHandler.Handle` 98-101 answers 500. The probe records
/// the exception by type. Ferroan refuses the same body with a 400: the element is
/// malformed, the region is not at fault, and no viewer sends it.
///
/// The fifth is the write Ferroan does not have. Its 404 is Ferroan's own and not
/// the pin's `default` arm, which 252-254 does not reach.
#[tokio::test]
async fn the_rows_where_ferroan_diverges_are_named_and_measured() {
    let (base, caps, _ticker, http) = door(0.0).await;
    let url = seed_url(&base, &http, RENDER_MATERIALS_CAP).await;

    for (name, pinned) in [
        ("post-not-a-map", 200),
        ("post-bad-deflate", 200),
        ("post-zipped-not-binary", 200),
        ("post-zipped-is-a-map", 500),
    ] {
        let entry = verb(name);
        assert_eq!(
            entry["status"].as_i64(),
            Some(pinned),
            "{name}: the recording moved, so the divergence this test names is not the one it happens"
        );
        assert!(
            names_of(&entry).is_empty(),
            "{name} holds a store, which this row does not"
        );

        let posted = http
            .post(&url)
            .header(CONTENT_TYPE, "application/llsd+xml")
            .body(recorded_request(name))
            .send()
            .await
            .unwrap_or_else(|error| panic!("{name}: {error}"));
        assert_eq!(
            posted.status(),
            StatusCode::BAD_REQUEST,
            "{name}: Ferroan answers the 400 it means, not the {pinned} the pin's dispatcher sends"
        );
        assert!(
            posted.bytes().await.expect("body").is_empty(),
            "{name}: a refusal carries no body"
        );
    }

    // The handler's own status is recorded beside the dispatched one, so the
    // overwrite is measured at both ends and not read off the wire alone. Four
    // rows carry it; the 500 is not among them, because that handler threw and
    // `handler_threw` on the rows that did not is what tells the two apart.
    assert_eq!(
        recording()["handler_status"]
            .as_array()
            .expect("group")
            .len(),
        4,
        "the handler_status group moved, so the overwrite is witnessed by a different number of rows"
    );
    for name in [
        "post-not-a-map",
        "post-bad-deflate",
        "post-zipped-not-binary",
        "put-unparseable",
    ] {
        let handler = handler_row(name);
        assert!(
            handler["handler_threw"].is_null(),
            "{name}: the pin's handler threw rather than setting a status, so this row is not \
             the overwrite"
        );
        assert_eq!(handler["handler_status"].as_i64(), Some(400));
        assert_eq!(handler["dispatched_status"].as_i64(), Some(200));
        assert_eq!(handler["handler_body_set"].as_bool(), Some(false));
        assert_eq!(handler["dispatched_body_set"].as_bool(), Some(false));
        assert_eq!(verb(name)["status"].as_i64(), Some(200));
    }

    // The 500 is the one row the overwrite does not reach, and the probe says why:
    // a map is the one element type whose `AsBinary` throws rather than answering
    // bytes, and 491 sits outside the `try` at 493.
    for (type_name, length, threw) in [
        ("integer", 4, None),
        ("string", 5, None),
        ("array", 0, None),
        ("binary", 3, None),
        ("map", 0, Some("InvalidCastException")),
    ] {
        let probe = zipped_element(type_name);
        assert_eq!(
            probe["as_binary_length"].as_u64(),
            Some(length),
            "{type_name}: AsBinary answered a different length from the pin's"
        );
        assert_eq!(
            probe["threw"].as_str(),
            threw,
            "{type_name}: AsBinary threw a different exception from the pin's"
        );
    }
    // The absent element is the one `post-absent-zipped` drives, and it answers
    // bytes-of-nothing rather than throwing, which is why that row is a 200 and
    // not a 500.
    assert_eq!(
        zipped_element("absent")["as_binary_is_null"].as_bool(),
        Some(true)
    );
    assert!(zipped_element("absent")["threw"].is_null());

    let put = verb("put-unparseable");
    assert_eq!(put["status"].as_i64(), Some(200));
    let refused = http
        .put(&url)
        .header(CONTENT_TYPE, "application/llsd+xml")
        .body(recorded_request("put-unparseable"))
        .send()
        .await
        .expect("put");
    assert_eq!(
        refused.status(),
        StatusCode::NOT_FOUND,
        "553-733 is not ported, and the 404 is Ferroan's own and not the pin's default arm"
    );
    assert!(refused.bytes().await.expect("body").is_empty());
    assert!(
        caps.store().lock().unwrap().is_empty(),
        "a refused write stores nothing"
    );

    // A name the region did not register is not answered by the seed either, so
    // the viewer is never handed the PBR path in the same breath.
    let seed = http
        .post(format!("{base}{SEED_PATH}"))
        .header(CONTENT_TYPE, "application/llsd+xml")
        .body(format!(
            "<llsd><array><string>{PBR_CAP}</string></array></llsd>"
        ))
        .send()
        .await
        .expect("seed");
    let parsed = from_xml(&seed.bytes().await.expect("body")).expect("seed llsd");
    assert!(
        parsed.get(PBR_CAP).is_undef(),
        "the seed answers a name the region did not register"
    );
}

/// The bound a POST's element count crosses is reported through the diagnostics
/// registry rather than answered silently: 512 ids is the store's bound and 513
/// is refused whole with a 400 (`materials.request-ids`). The pin counts nothing
/// at 495-531, so this refusal is Ferroan's and not a reproduction.
#[tokio::test]
async fn a_post_past_the_ids_bound_is_refused_whole_over_the_door() {
    let (base, _caps, _ticker, http) = door(0.0).await;
    let url = seed_url(&base, &http, RENDER_MATERIALS_CAP).await;

    let too_many: Vec<Uuid> = (0..=512u32).map(|n| Uuid::from_u128(n as u128)).collect();
    assert_eq!(too_many.len(), 513);
    assert!(request_ids_within_bound(512));
    assert!(!request_ids_within_bound(513));

    // The refusal left a readout, which is what AGENTS.md §6 asks of a bound.
    // Two reads rather than one value: the registry is process-wide.
    let before = limit_refusals(ferroan_diag::MATERIALS_REQUEST_IDS);

    let posted = http
        .post(&url)
        .header(CONTENT_TYPE, "application/llsd+xml")
        .body(request_document(&too_many))
        .send()
        .await
        .expect("post");
    assert_eq!(posted.status(), StatusCode::BAD_REQUEST);
    assert!(posted.bytes().await.expect("body").is_empty());

    assert!(
        limit_refusals(ferroan_diag::MATERIALS_REQUEST_IDS) > before,
        "the bound crossed over the door reported nothing through the registry"
    );
}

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
