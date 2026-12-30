// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

//! The build window's four capabilities, driven over a real listener.
//!
//! Every byte this test expects is read from `fixtures/viewer-bakes/cases.json`,
//! the recording `tools/viewer-bakes-oracle` writes from the pinned C# at Pin10
//! `7dbaf74dd6d4c520d31875b7e37a31fade29323a`; `cargo xtask viewer-bakes verify`
//! rebuilds it from the C# and requires the same bytes, so the test asserts the
//! revision, reads the file, and restates nothing from it. The four names are
//! granted by [`caps_policy::cap_grants`] over an ini carrying the shipped
//! `[Mesh] AllowMeshUpload = true` (`RegionServerDefaults.ini` 1139-1143),
//! composed onto one cap chain the way `startup` composes them, registered
//! against an agent at a seed path, and the seed answers each name with the URL a
//! viewer then posts to. The frame under the three cost caps is built from the
//! recording's own `prims` rows, so the numbers in the bodies are the numbers the
//! pin read and not ones typed here.
//!
//! **The engine the recording's numbers came from, and the one this frame runs.**
//! `new SceneHelpers()` starts a `BasicScene` in its own constructor
//! (`SceneHelpers.cs` 82-103, `StartPhysicsScene` 331-342, `[Startup] physics =
//! basicphysics` at 335), so there is no `SceneHelpers` rig without a physics
//! scene, and `BasicPhysicsPrim` overrides neither
//! `PhysicsActor.PhysicsCost` — the base's `0.1f` (`PhysicsActor.cs` 486-492) —
//! nor `PhysicsCostIsShapeCount` (`PhysicsActor.cs` 499, false), so every physics
//! number in the recording comes from the no-actor road of
//! `SceneObjectPart.PhysicsCost` (`SceneObjectPart.cs` 1897-1898) and not from
//! the engine. A shipped Ferroan region starts Jolt and places its parts, where
//! `JoltPrim.ComplexityCount` (`JoltPrim.cs` 273) answers one hull for a box and
//! `PhysicsCostIsShapeCount` is true (277), so the same part costs one and not
//! 0.1. The frame below takes the region's `collidable_prim` **off**, which
//! places no body at all, reads the actor as null and runs the road the recording
//! ran; `crates/ferroan-scene/src/frame/tests/agent_info_replay.rs` takes the
//! same door for the same reason. The hull-count road is witnessed where it
//! belongs and not here: `the_physics_cost_takes_the_four_branches_in_the_pins_order`
//! in `crates/ferroan-scene/src/frame/scene_build_costs.rs`, and
//! `a_none_shape_part_costs_no_physics_whatever_the_engine_holds` in
//! `crates/ferroan-region/src/object_costs.rs`, whose numbers depend on neither
//! engine.
//!
//! **The content type the recording cannot witness.** The oracle calls each
//! handler in process against `TestOSHttpResponse`, whose `ContentType` is an
//! unset auto-property, so every recorded `content_type` is `null`: the handler
//! sets none. The layer that supplies the default is not in that call. Ferroan's
//! reply therefore carries the constant `OSHttpServer/HttpResponse.cs` 10
//! supplies, `text/html;charset=UTF-8`, which is the value
//! `fixtures/world-map/layer.json` records as `default_content_type` and the
//! crate's other hand-written caps answer with.
//!
//! **What a viewer makes of `GetObjectPhysicsData`'s stray close is not decided
//! here.** The two-or-more-part rows carry one `</map>` too many, which
//! `OSDParser.ParseLLSDXmlMap` (2836-2876) reads as the end of the whole map, so
//! the viewer is handed the first part's entry under a 200. The bytes are compared
//! whole and the truncation is [docs/tranquillity-bugs/tb99-a-stray-end-map.md](../../../docs/tranquillity-bugs/tb99-a-stray-end-map.md)'s.

use std::collections::BTreeMap;
use std::path::PathBuf;
use std::sync::Arc;

use axum::http::StatusCode;
use axum::http::header::CONTENT_TYPE;
use ferroan_client::CapsRegistry;
use ferroan_config::Config;
use ferroan_llsd::from_xml;
use ferroan_region::caps_policy;
use ferroan_region::mesh_upload_flag::{MESH_UPLOAD_FLAG_CAP, mesh_upload_flag_service};
use ferroan_region::object_costs::{
    OBJECT_COST_CAP, ObjectCosts, PHYSICS_DATA_CAP, RESOURCE_COST_SELECTED_CAP,
};
use ferroan_region::viewer_bakes::compose;
use ferroan_scene::{ObjectGroup, PhysicsScaleLimits, TerrainFrame, blank_part};
use serde_json::Value;
use sha2::{Digest, Sha256};
use tokio::net::TcpListener;
use uuid::Uuid;

/// The layer's default content type, written because all four handlers set none
/// (`OSHttpServer/HttpResponse.cs` 10), the same value
/// `crates/ferroan-region/src/estate_access.rs` and `object_media.rs` record for
/// the same reason.
const LAYER_CONTENT_TYPE: &str = "text/html;charset=UTF-8";
/// The four names the seed is asked for, in the order the pin registers them:
/// the three cost caps at `BunchOfCaps.RegisterRegionServiceHandlers` (192-199)
/// and the flag at `MeshUploadFlagModule.RegisterCaps` (111).
const NAMES: [&str; 4] = [
    PHYSICS_DATA_CAP,
    OBJECT_COST_CAP,
    RESOURCE_COST_SELECTED_CAP,
    MESH_UPLOAD_FLAG_CAP,
];

fn fixture_path(name: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../..")
        .join("fixtures/viewer-bakes")
        .join(name)
}

fn fixture() -> Value {
    let path = fixture_path("cases.json");
    let text = std::fs::read_to_string(&path).unwrap_or_else(|error| panic!("{path:?}: {error}"));
    serde_json::from_str(&text).unwrap_or_else(|error| panic!("{path:?}: {error}"))
}

/// The recording is the pinned oracle's at Pin10. `cargo xtask viewer-bakes
/// verify` is the byte witness — it rebuilds the oracle and requires the same
/// bytes — so this asserts only the revision the section was written at.
#[test]
fn the_recording_is_from_the_pin() {
    let revision = fixture()["revision"]
        .as_str()
        .unwrap_or_default()
        .to_owned();
    assert!(
        revision.starts_with("7dbaf74dd6"),
        "the recording is from {revision}, not from Pin10"
    );
}

fn client() -> reqwest::Client {
    reqwest::Client::builder()
        .redirect(reqwest::redirect::Policy::none())
        .build()
        .expect("client")
}

/// Binds an ephemeral loopback port and returns its base URL and the listener, so
/// a registry can be built over the URL it will be served on: the granted cap
/// URLs are built from the base at registration time.
async fn bind() -> (String, TcpListener) {
    let listener = TcpListener::bind("127.0.0.1:0").await.expect("bind");
    let port = listener.local_addr().expect("port").port();
    (format!("http://127.0.0.1:{port}"), listener)
}

/// The region ini the grants are built from, with the shipped `[Mesh]` key
/// (`RegionServerDefaults.ini` 1139-1143) and nothing else. `cap_grants` reads no
/// other section for these four names.
fn config() -> Config {
    Config::parse(
        "[Network]\nhttp_listener_port=9100\nbind_ip_address=127.0.0.2\n\
         [Mesh]\nAllowMeshUpload = true\n",
    )
    .expect("config")
}

fn hex(bytes: &[u8]) -> String {
    format!("{:x}", Sha256::digest(bytes))
}

/// The bytes the oracle sent, decoded out of the recording's `request_hex`.
///
/// The readable `request` field is `Encoding.UTF8.GetString` over the same bytes
/// and is a rendering, not the request. LLSD binary writes every length as a
/// big-endian 32-bit count, so the first of those counts to reach 128 puts a byte
/// at or above `0x80` into the body and `GetString` answers U+FFFD for it. None
/// of the recorded bodies does — the widest binary row is 66 bytes and not one of
/// the 71 carries a byte at or above `0x80` — so the two fields agree on every
/// row today, and that agreement is a property of these rows and not of the
/// field. `request_len` and `request_sha256` are taken over the bytes the pin
/// saw, and the assertions in the replay bind the decoded hex to both, which is
/// what makes this the witness and the text not.
fn recorded_request(case: &Value, name: &str, cap: &str) -> Vec<u8> {
    let text = case["request_hex"].as_str().expect("request_hex");
    assert_eq!(
        text.len() % 2,
        0,
        "{name}/{cap}: an odd-length request_hex is not hex"
    );
    let mut out = Vec::with_capacity(text.len() / 2);
    for pair in text.as_bytes().chunks(2) {
        let digit = |byte: u8| {
            (byte as char)
                .to_digit(16)
                .unwrap_or_else(|| panic!("{name}/{cap}: request_hex is not hex"))
        };
        out.push((digit(pair[0]) * 16 + digit(pair[1])) as u8);
    }
    out
}

fn number(value: &Value) -> f32 {
    match value.as_f64() {
        Some(value) => value as f32,
        None => panic!("a recorded number was not a number: {value}"),
    }
}

/// The frame holding the recording's eight parts, grouped exactly as the
/// recording groups them and carrying the stored fields the three handlers read —
/// every one of them but the sculpt entry, which is named below and which no
/// recorded number turns on.
///
/// `collidable_prims` is false for the reason the module note gives: the
/// recording's engine answers no actor, and this frame must read the same road.
/// `default_jolt_config` is private to `ferroan-scene`, so the ini it carries is
/// written here — `physics = Jolt` is the production default and the config the
/// other doors hand the frame.
///
/// **One stored field the handlers read is not carried.** `HasMesh`
/// (`SceneObjectPart.cs` 1847-1854) reads the sculpt entry out of
/// `Shape.ExtraParams`, and nothing here writes one: `blank_part` leaves
/// `extra_params` at the empty blob, so `has_mesh` is false for all eight parts
/// and the mesh root's recorded `sculpt_type` 5 never reaches the frame.
/// `ferroan_scene` offers no public door that writes an entry — `apply_extra`
/// and `encode_extras` are both `pub(crate)` — so carrying it would mean typing
/// the blob's bytes here, which is what this file's own rule forbids. That the
/// omission changes no recorded answer is measured over the fixture and not
/// argued: of the eight parts exactly one carries a non-zero `sculpt_type`, the
/// mesh root, and that part shares its linkset with the `none` child whose
/// `physics_shape_type` 1 already makes `uses_complex_cost` true, so
/// `group_sums` — which reads that predicate once over the group's parts and not
/// per part — takes the complex branch either way, and the six groups holding one
/// part each are simple either way. The mesh-alone road, a mesh part making a
/// group complex by itself, is witnessed where the entry can be built through the
/// crate's own door: `a_mesh_part_alone_makes_the_group_complex` and
/// `a_none_shape_and_a_mesh_are_the_complex_ones` in
/// `crates/ferroan-scene/src/frame/scene_build_costs.rs`.
fn recorded_frame(build: &Value) -> Arc<TerrainFrame> {
    let mut groups: Vec<ObjectGroup> = Vec::new();
    let mut by_name: BTreeMap<&str, usize> = BTreeMap::new();
    let prims = build["prims"].as_array().expect("prims");
    for (local_id, prim) in (1u32..).zip(prims.iter()) {
        let mut part = blank_part();
        part.uuid = Uuid::parse_str(prim["uuid"].as_str().expect("uuid")).expect("a uuid");
        part.link_num = prim["link_num"].as_i64().expect("link_num") as i32;
        part.local_id = local_id;
        part.physics_shape_type = prim["physics_shape_type"].as_u64().expect("shape") as u8;
        part.density = number(&prim["density"]);
        part.friction = number(&prim["friction"]);
        part.restitution = number(&prim["restitution"]);
        part.gravity_modifier = number(&prim["gravity_modifier"]);
        part.flags = prim["flags"].as_u64().expect("flags") as u32;
        let scale = prim["scale"].as_array().expect("scale");
        part.shape.scale = [number(&scale[0]), number(&scale[1]), number(&scale[2])];
        // The recording holds no local id — `Scene.cs` 870 seeds the allocator
        // from `Random.Shared` and every run differs — but it holds which part is
        // a root (`parent_id_is_zero`, `SceneObjectPart.ParentID`), so the child's
        // parent is the local id the root above it was given.
        if !prim["is_root"].as_bool().expect("is_root") {
            part.parent_id = local_id - 1;
        }

        match prim["group"].as_str() {
            Some(name) => {
                if !by_name.contains_key(name) {
                    by_name.insert(name, groups.len());
                    groups.push(ObjectGroup {
                        from_item_id: Uuid::nil(),
                        rez_parameter: None,
                        parts: Vec::new(),
                    });
                }
                let index = by_name[name];
                groups[index].parts.push(part);
            }
            None => groups.push(ObjectGroup {
                from_item_id: Uuid::nil(),
                rez_parameter: None,
                parts: vec![part],
            }),
        }
    }

    Arc::new(
        TerrainFrame::with_object_settings(
            None,
            None,
            Arc::new(groups),
            None,
            PhysicsScaleLimits::default(),
            false,
            true,
            String::new(),
            Config::parse("[Startup]\nphysics = Jolt\n\n[InWorldz.Phlox]\nChatThrottle = false\n")
                .expect("the config every frame door hands"),
        )
        .expect("frame opens"),
    )
}

/// The seed answers a name only when the client asked for it, with the URL the
/// registry allocated for it (`caps.rs` 406-409). The path is also the shape
/// `GetNewCapPath` (`BunchOfCaps.cs` 166-169) gives it — a slash and a UUID, 37
/// characters — which is what every recorded row's `path_is_root_plus_uuid` holds
/// and what this returns alongside the URL.
async fn seed(http: &reqwest::Client, base: &str) -> BTreeMap<String, String> {
    let mut list = String::from("<llsd><array>");
    for name in NAMES {
        list.push_str("<string>");
        list.push_str(name);
        list.push_str("</string>");
    }
    list.push_str("</array></llsd>");
    let reply = http
        .post(format!("{base}/CAPS/q919test0000/"))
        .header(CONTENT_TYPE, "application/llsd+xml")
        .body(list)
        .send()
        .await
        .expect("seed");
    assert_eq!(reply.status(), StatusCode::OK);
    let bytes = reply.bytes().await.expect("seed body");
    let parsed = from_xml(&bytes).expect("seed llsd");

    let mut urls = BTreeMap::new();
    for name in NAMES {
        let url = parsed.get(name).to_osd_string();
        assert!(
            url.starts_with(&format!("{base}/")),
            "the granted URL {url:?} for {name} is not on this region's listener"
        );
        let path = &url[base.len()..];
        assert_eq!(
            path.len(),
            37,
            "{name} was granted {path:?}, which is not the 37 characters GetNewCapPath gives"
        );
        assert!(path.starts_with('/'), "{name} was granted {path:?}");
        assert!(
            Uuid::parse_str(&path[1..]).is_ok(),
            "{name} was granted {path:?}, whose path is not a UUID"
        );
        urls.insert((*name).to_owned(), url);
    }
    urls
}

/// The region's cap chain for this test: the mesh flag and the three cost caps,
/// composed in the order `startup` composes them, over a frame holding the
/// recording's parts.
///
/// **This copy witnesses the handlers, not the wiring.** `stage_caps` belongs to
/// the binary, so an integration test cannot reach it and the chain is built
/// here instead; `stage_caps_answers_the_build_window_and_the_map_layer_over_the_listener`
/// in `crates/ferroan-region/src/startup.rs` runs the stage itself and asks the
/// four names of the registry it returns, which is what reddens when the pair is
/// deleted from `stage_caps` or composed over a name an existing service answers.
async fn region() -> (String, BTreeMap<String, String>) {
    let build = fixture()["build_costs"].clone();
    let grants = caps_policy::cap_grants(&config()).expect("grants");
    for name in NAMES {
        assert!(
            grants.contains(name),
            "cap_grants does not grant {name}, so no seed would answer the name"
        );
    }
    let agent = Uuid::parse_str("91919191-2222-3333-4444-555555555555").expect("agent");
    let (base, listener) = bind().await;
    let costs = Arc::new(ObjectCosts::new(Some(recorded_frame(&build))));
    let chain = compose(mesh_upload_flag_service(), costs.service());
    let registry = CapsRegistry::with_grants(&base, grants, Some(chain)).expect("registry");
    registry
        .register_agent("/CAPS/q919test0000/", agent)
        .expect("register");
    tokio::spawn(async move {
        axum::serve(listener, registry.router())
            .await
            .expect("serve");
    });
    let http = client();
    let urls = seed(&http, &base).await;
    (base, urls)
}

/// All seventy-one recorded request-and-reply pairs, each asked of the cap a viewer
/// was given and each answer compared whole: the status, the body's bytes by SHA-256
/// and by length, and — for the rows the pin left the buffer on — that the body is
/// empty.
///
/// The request is compared before it is sent, by length and digest, so a difference
/// below is known to be in the answer and not in the ask. The bytes asked are
/// decoded out of the row's `request_hex` and bound to its own `request_len` and
/// `request_sha256` first, because the `request` text beside them is
/// `Encoding.UTF8.GetString` over the same bytes and is a rendering and not the
/// request. Every one of the seventy-one is a case the row names: the stray close
/// of `two-found` and `three-found` against the balanced `one-found`, the
/// `none-found` empty map against the `empty-list` one, `both-keys` against
/// `selected-prims`, `roots-twice` against `selected-roots`, the 400 of the first
/// two caps against the 500 of the third, the four verbs' worth of malformed body
/// each handler answers in its own way, and the four encodings of one request —
/// `encoding-json`, `encoding-notation` and `encoding-binary` across the three
/// caps, the four `encoding-*-found` rows over a part the scene holds — the three
/// arms on `GetObjectPhysicsData` and the binary one again on `ResourceCostSelected`,
/// over its own `selected_roots` key — so an arm is proved to reach the handler and
/// not merely to parse, on two handlers and not one, and `unspaced-binary`, the
/// spelling the pin's own serializer writes and its sniff does not name.
#[tokio::test]
async fn every_recorded_build_window_case_answers_the_pinned_bytes() {
    let build = fixture()["build_costs"].clone();
    let (_base, urls) = region().await;
    let http = client();
    let cases = build["cases"].as_array().expect("cases");

    let mut answered = 0;
    for case in cases {
        let name = case["name"].as_str().expect("name");
        let cap = case["cap"].as_str().expect("cap");
        let method = case["method"].as_str().expect("method");
        let url = urls
            .get(cap)
            .unwrap_or_else(|| panic!("no granted URL for {cap}, so {name} was not asked"));
        let request = recorded_request(case, name, cap);
        assert_eq!(
            request.len(),
            case["request_len"].as_u64().expect("request_len") as usize,
            "{name}/{cap}: the recorded request is not the length the oracle sent"
        );
        assert_eq!(
            hex(&request),
            case["request_sha256"].as_str().expect("request_sha256"),
            "{name}/{cap}: the recorded request is not the bytes the oracle sent"
        );

        let reply = http
            .request(
                reqwest::Method::from_bytes(method.as_bytes()).expect("the recorded method"),
                url,
            )
            .body(request.to_vec())
            .send()
            .await
            .unwrap_or_else(|error| panic!("{name}/{cap}: {error}"));
        assert_eq!(
            reply.status().as_u16(),
            case["status"].as_u64().expect("status") as u16,
            "{name}/{cap}: the status is not the pin's"
        );
        // The handler set no content type, so the layer's default is what goes on
        // the wire; the recording holds `null` for it and nothing more.
        assert!(
            case["content_type"].is_null(),
            "{name}/{cap} recorded a content type the handler set, which the note above does not describe"
        );
        let content_type = reply.headers()[CONTENT_TYPE].to_owned();
        assert_eq!(
            content_type, LAYER_CONTENT_TYPE,
            "{name}/{cap}: the layer's default is not what the reply carries"
        );

        let body = reply.bytes().await.expect("body");
        if case["raw_buffer_set"].as_bool().expect("raw_buffer_set") {
            assert_eq!(
                body.len(),
                case["body_len"].as_u64().expect("body_len") as usize,
                "{name}/{cap}: the reply is not the length the pin wrote"
            );
            assert_eq!(
                hex(&body),
                case["body_sha256"].as_str().expect("body_sha256"),
                "{name}/{cap}: the reply is not the pin's bytes.\nrecorded: {}\nFerroan:  {}",
                case["body"].as_str().expect("body"),
                String::from_utf8_lossy(&body)
            );
        } else {
            // 91-95, 120-130 and the two handlers' own refusals leave the buffer
            // untouched, so the reply carries no body at all.
            assert!(
                body.is_empty(),
                "{name}/{cap} answered {} bytes where the pin left the buffer untouched",
                body.len()
            );
            assert!(case["body_sha256"].is_null(), "{name}/{cap}");
            assert_eq!(
                case["body_len"].as_u64().expect("body_len"),
                0,
                "{name}/{cap}"
            );
        }
        answered += 1;
    }
    assert_eq!(
        answered,
        cases.len(),
        "the recording holds {expected} cases and {answered} were asked",
        expected = cases.len()
    );
}

/// `MeshUploadFlagModule`'s own handler over the same listener: the one word a
/// viewer reads before it will offer a mesh upload, and the 404 a verb other than
/// its own gets. Both rows are read from the configuration this test's ini carries.
#[tokio::test]
async fn the_mesh_flag_answers_the_one_word_over_the_listener() {
    let build = fixture()["build_costs"].clone();
    let (_base, urls) = region().await;
    let http = client();
    let url = urls
        .get(MESH_UPLOAD_FLAG_CAP)
        .expect("MeshUploadFlag was not granted");

    let row = build["mesh_upload_flag"]["configurations"]
        .as_array()
        .expect("configurations")
        .iter()
        .find(|row| row["configuration"] == Value::String("true".to_owned()))
        .expect("no row for the shipped configuration");
    assert!(row["enabled"].as_bool().expect("enabled"));
    assert!(
        row["mesh_upload_flag_registered"]
            .as_bool()
            .expect("mesh_upload_flag_registered"),
        "the shipped configuration does not register the name, and this test's ini carries it"
    );

    for (method, key) in [("GET", "handler_get"), ("POST", "handler_post")] {
        let recorded = &row[key];
        let reply = http
            .request(
                reqwest::Method::from_bytes(method.as_bytes()).expect("method"),
                url,
            )
            .send()
            .await
            .expect("request");
        assert_eq!(
            reply.status().as_u16(),
            recorded["status"].as_u64().expect("status") as u16,
            "{method} on MeshUploadFlag"
        );
        assert!(
            recorded["content_type"].is_null(),
            "{method} recorded a content type the handler set"
        );
        assert_eq!(
            reply.headers()[CONTENT_TYPE].to_owned(),
            LAYER_CONTENT_TYPE,
            "{method} on MeshUploadFlag"
        );
        let body = reply.bytes().await.expect("body");
        if recorded["raw_buffer_set"]
            .as_bool()
            .expect("raw_buffer_set")
        {
            assert_eq!(
                body.len(),
                recorded["body_len"].as_u64().expect("body_len") as usize,
                "{method} on MeshUploadFlag"
            );
            assert_eq!(
                hex(&body),
                recorded["body_sha256"].as_str().expect("body_sha256"),
                "{method} on MeshUploadFlag: the reply is not the pin's bytes.\nrecorded: {}\nFerroan:  {}",
                recorded["body"].as_str().expect("body"),
                String::from_utf8_lossy(&body)
            );
        } else {
            assert!(
                body.is_empty(),
                "{method} on MeshUploadFlag answered {} bytes",
                body.len()
            );
        }
    }
}

/// The grant over all four recorded configurations, driven through
/// `cap_grants` — the production path — and not through `mesh_upload_flag::grant`
/// alone. The fourth row is the one the recording's own rig could not follow to the
/// end: the oracle catches Nini's throw and then reads the module's fields, so
/// `mesh_upload_flag_registered` is `true` there for a name the pin never served.
/// At the pin nothing catches that throw — `RegionModulesControllerPlugin.cs` 401
/// calls `Initialise` bare, `OpenSimBase.cs` 457 calls `AddRegionToModules` with
/// none, and `LoadRegionsPlugin.cs` 131 calls `CreateRegion` with none — so the
/// region's startup ends there and no seed exists to grant into.
#[test]
fn the_grants_follow_the_recorded_configurations() {
    let build = fixture()["build_costs"].clone();
    let configurations = build["mesh_upload_flag"]["configurations"]
        .as_array()
        .expect("configurations");
    assert_eq!(
        configurations.len(),
        4,
        "the recording carries four configurations"
    );

    for row in configurations {
        let name = row["configuration"].as_str().expect("configuration");
        let mut ini = String::from("[Network]\nhttp_listener_port=9100\n");
        if row["mesh_section_present"]
            .as_bool()
            .expect("mesh_section_present")
        {
            let value = row["allow_mesh_upload"]
                .as_str()
                .expect("allow_mesh_upload");
            ini.push_str("[Mesh]\nAllowMeshUpload = ");
            ini.push_str(value);
            ini.push('\n');
        }
        let config = Config::parse(&ini).unwrap_or_else(|error| panic!("{name}: {error}"));

        if row["initialise"].as_str().expect("initialise") == "threw" {
            let error = caps_policy::cap_grants(&config)
                .expect_err("the pin's Nini throw must stop the same start here");
            assert_eq!(
                row["throw_type"].as_str().expect("throw_type"),
                "System.ArgumentException",
                "{name}: the recording is not the throw this asserts against"
            );
            assert!(
                error.to_string().contains("AllowMeshUpload"),
                "{name} reported without naming the key: {error}"
            );
            continue;
        }

        let grants =
            caps_policy::cap_grants(&config).unwrap_or_else(|error| panic!("{name}: {error}"));
        assert_eq!(
            grants.contains(MESH_UPLOAD_FLAG_CAP),
            row["mesh_upload_flag_registered"]
                .as_bool()
                .expect("mesh_upload_flag_registered"),
            "{name}: the grant and the registration disagree"
        );
        assert_eq!(
            grants.contains(MESH_UPLOAD_FLAG_CAP),
            row["enabled"].as_bool().expect("enabled"),
            "{name}: a name was granted the module had not enabled"
        );
    }
}

/// `region.build-cost-ids` reached from a viewer's packet: a list past the bound is
/// refused before the scene is asked and reports the id under the cap's own name as
/// the route. The status is the one this crate's `SimpleOSDMapHandler` mirror already
/// answers for a request it will not take, and it is a divergence and not the pin's:
/// the pin holds no bound, so the same well-formed request is answered with the whole
/// list and a 200. The count and the bytes are two different bounds —
/// `region.cap-body-bytes` reads the body to eight mebibytes, and this one is what
/// the body's length cannot tell, 784 KiB of request at the bound being well inside
/// it — so the refusal is measured as a delta on a registry every test in this binary
/// shares.
///
/// **The name's second half is the code's and not this test's measurement.**
/// Nothing below observes the frame. `id_list` in
/// `crates/ferroan-region/src/object_costs.rs` refuses a count past the bound and
/// returns `None` before `physics_data` reaches `frame.object_physics_data`, so a
/// handler that asked the scene and threw the rows away would answer the same 400,
/// the same empty body and the same delta. What this test compares is the refusal
/// and not the work; the witness the bound still owes for the work not having been
/// done is a count of the frame's reads serving a refused request, and that count
/// has no seam short of test-only instrumentation in production code, which is
/// scope this row does not take.
#[tokio::test]
async fn a_list_past_the_bound_is_refused_before_the_scene_is_asked() {
    let (_base, urls) = region().await;
    let http = client();
    let url = urls.get(PHYSICS_DATA_CAP).expect("GetObjectPhysicsData");

    let mut request = String::from("<llsd><map><key>object_ids</key><array>");
    for index in 0..16_385u32 {
        request.push_str("<uuid>");
        let mut bytes = [0u8; 16];
        bytes[12..].copy_from_slice(&index.to_be_bytes());
        request.push_str(&Uuid::from_bytes(bytes).to_string());
        request.push_str("</uuid>");
    }
    request.push_str("</array></map></llsd>");

    let before = refusals();
    let reply = http
        .post(url)
        .body(request.into_bytes())
        .send()
        .await
        .expect("post");
    assert_eq!(reply.status(), StatusCode::BAD_REQUEST);
    let body = reply.bytes().await.expect("body");
    assert!(body.is_empty(), "the refusal answered {} bytes", body.len());
    assert_eq!(
        refusals() - before,
        1,
        "the refusal did not report region.build-cost-ids once under this cap's route"
    );
}

/// Count the refusals one limit id has reported, read from the registry
/// `ferroan_diag::refuse` writes into and `ferroan_diag::metrics` renders. Zero
/// when the registry carries no such row, which is its state before any call has
/// crossed that bound.
fn refusals() -> u64 {
    let prefix = format!(
        "ferroan_limit_hits_total{{limit=\"{}\",action=\"refuse\"}} ",
        ferroan_diag::BUILD_COST_IDS
    );
    for line in ferroan_diag::metrics().lines() {
        if let Some(count) = line.strip_prefix(&prefix) {
            return count
                .trim()
                .parse()
                .unwrap_or_else(|error| panic!("the bound counter did not parse: {error}"));
        }
    }
    0
}

/// The encoder's shapes, bound to the mirror the hand-written writer is built
/// from.
///
/// `llsdxml_encode2` records `LLSDxmlEncode2` of the compiled
/// `UtopiaSkye.OpenMetaverse.StructuredData` package called on its own — no
/// scene, no region, no handler — and no test replays it row by row. This is not
/// one. It binds the four things that section decides which a recorded case can
/// turn on, so the hand-written writer in `crates/ferroan-region/src/object_costs.rs`
/// cannot drift from the encoder it mirrors while `build_costs.cases` still
/// passes: every recorded `float` against `format_single`, the mirror each
/// `<real>` is rendered with, on the encoder's own element bytes and not on
/// `Single.ToString()`, which the two differ on for negative zero; `AddEmptyMap`
/// against the empty-list reply, which
/// is the `Count == 0` branch at 1482-1483 and 1527-1528 and nothing else;
/// `ResourceCostSelected`'s skeleton against the cases whose selection resolved
/// to nothing, that handler having no empty-list branch; and `starts` and `bom`
/// against the fact that no reply carries a declaration or a mark, only the
/// two-argument `Start` writing one and neither handler calling it.
#[test]
fn the_encoder_shapes_are_the_ones_the_writer_reproduces() {
    let fixture = fixture();
    let encoder = &fixture["llsdxml_encode2"];
    let cases = fixture["build_costs"]["cases"]
        .as_array()
        .expect("build_costs.cases");
    assert!(!cases.is_empty(), "the recording carries no case");

    // The float overload writes the single's spelling and not the double's. The
    // section separates the two by name, and the element it records for those
    // bits carries the narrower one, which is what `AddElem(name, float)` is.
    let widening = &encoder["widening"]["single"];
    let single = widening["net_single_to_string"]
        .as_str()
        .expect("the single's spelling");
    let widened = widening["net_widened_to_string"]
        .as_str()
        .expect("the widened spelling");
    assert_ne!(
        single, widened,
        "the two spellings the section separates are one, so nothing is bound"
    );
    assert!(
        widening["element_text"]
            .as_str()
            .expect("the element")
            .ends_with(&format!("<real>{single}</real>")),
        "widening: the element does not carry the single's spelling"
    );

    // Every recorded float against the mirror, on the bytes the encoder wrote.
    // The bits are the recording's own, so a value the mirror spells differently
    // is a row in the file and not a guess made here.
    let floats = encoder["floats"].as_array().expect("floats");
    assert!(!floats.is_empty(), "the recording carries no float row");
    let mut spelled = Vec::with_capacity(floats.len());
    for row in floats {
        let label = row["label"].as_str().unwrap_or_default();
        let bits = row["to_bits"].as_str().unwrap_or_default();
        let bits = u32::from_str_radix(bits, 16)
            .unwrap_or_else(|error| panic!("floats/{label}: {bits:?} is not bits: {error}"));
        let element = row["element_text"].as_str().unwrap_or_default();
        let payload = element
            .split_once("<real>")
            .and_then(|(_, rest)| rest.split_once("</real>"))
            .map(|(value, _)| value.to_owned())
            .unwrap_or_else(|| panic!("floats/{label}: {element:?} is not a <real> element"));
        assert_eq!(
            ferroan_region::instant_message::format_single(f32::from_bits(bits)),
            payload,
            "floats/{label}: the mirror spells these bits differently from what the encoder wrote"
        );
        spelled.push((
            label.to_owned(),
            payload,
            row["net_single_to_string"]
                .as_str()
                .unwrap_or_default()
                .to_owned(),
        ));
    }

    // The section's two spellings are not one thing, and the row they differ on
    // is bound by name so the loop above cannot pass by reading only
    // `ToString()`: a negative zero keeps its sign there and loses it in the
    // encoder's own `e == 0f` test, which is the branch `REAL_ZERO` in
    // `object_costs.rs` reproduces. Every other row agrees with both.
    let negative_zero = spelled
        .iter()
        .find(|(label, _, _)| label == "negative-zero")
        .expect("the section carries no negative-zero row");
    assert_eq!(
        negative_zero.2, "-0",
        "negative zero no longer spells as -0, so the row binds nothing"
    );
    assert_eq!(
        negative_zero.1, "0",
        "the encoder keeps the sign now, and the writer's zero branch is wrong"
    );
    let diverging = spelled
        .iter()
        .filter(|(_, payload, net)| payload != net)
        .count();
    assert_eq!(
        diverging, 1,
        "{} rows carry bytes the encoder's own `ToString()` does not spell, and more than one is not the difference this section records",
        diverging
    );

    // The empty-list reply is `AddEmptyMap`'s, by text, length and digest.
    let empty = &encoder["empty_forms"]["AddEmptyMap"];
    let mut empties = 0;
    for case in cases {
        if case["name"].as_str() != Some("empty-list") || case["status"].as_u64() != Some(200) {
            continue;
        }
        let body = case["body"].as_str().expect("an empty-list body");
        assert_eq!(body, empty["text"].as_str().expect("AddEmptyMap's text"));
        assert_eq!(
            body.len(),
            empty["length"].as_u64().expect("AddEmptyMap's length") as usize,
            "empty-list: the recorded length is not the recorded body's"
        );
        assert_eq!(
            hex(body.as_bytes()),
            empty["sha256"].as_str().expect("AddEmptyMap's digest")
        );
        empties += 1;
    }
    assert!(
        empties > 0,
        "no empty-list case was read, so the binding above proved nothing"
    );

    // The skeleton `ResourceCostSelected` writes when nothing resolved. Only the
    // answers are read: a refusal answers no document at all, its recorded body
    // being null rather than empty, so a case whose status is not 200 is skipped
    // here and its emptiness is the case test's to witness.
    let skeleton = &encoder["resource_cost_selected_skeleton"];
    let skeleton_text = skeleton["text"].as_str().expect("the skeleton's text");
    let mut skeletons = 0;
    let mut other = 0;
    for case in cases {
        if case["cap"].as_str() != Some("ResourceCostSelected")
            || case["status"].as_u64() != Some(200)
        {
            continue;
        }
        let body = case["body"].as_str().expect("a ResourceCostSelected body");
        if body != skeleton_text {
            other += 1;
            continue;
        }
        assert_eq!(
            body.len(),
            skeleton["length"].as_u64().expect("the skeleton's length") as usize,
            "the skeleton's length is not its body's"
        );
        assert_eq!(
            hex(body.as_bytes()),
            skeleton["sha256"].as_str().expect("the skeleton's digest")
        );
        skeletons += 1;
    }
    assert!(
        skeletons > 0,
        "no ResourceCostSelected case carried the skeleton, so nothing was bound"
    );
    assert!(
        other > 0,
        "every answered ResourceCostSelected case carries the skeleton, so the \
         comparison above distinguishes nothing"
    );

    // No declaration and no mark. The rule is read out of `starts` rather than
    // restated from it: the rows carrying `<?xml` are the rows whose call carries
    // the argument that writes one.
    let starts = encoder["starts"].as_array().expect("starts");
    assert!(!starts.is_empty(), "the recording carries no Start row");
    for row in starts {
        let call = row["call"].as_str().unwrap_or_default();
        let text = row["text"].as_str().unwrap_or_default();
        if text.contains("<?xml") {
            assert!(
                call.contains(", true"),
                "{call} writes a declaration without the argument that writes it"
            );
        }
    }
    let prefix = starts[0]["text"].as_str().expect("the first Start's text");
    let mark_hex = encoder["bom"]["utf8_bom_hex"]
        .as_str()
        .expect("the mark's hex");
    assert!(
        mark_hex.len().is_multiple_of(2),
        "bom: {mark_hex:?} is not a whole number of bytes"
    );
    let mark: Vec<u8> = mark_hex
        .as_bytes()
        .chunks(2)
        .map(|pair| {
            let pair = std::str::from_utf8(pair).unwrap_or_default();
            u8::from_str_radix(pair, 16).unwrap_or_else(|error| panic!("bom: {error}"))
        })
        .collect();
    assert!(
        !encoder["bom"]["starts_with_bom"]
            .as_bool()
            .expect("the mark's answer"),
        "the recording says a document begins with a mark, and this test says none does"
    );
    for case in cases {
        let name = case["name"].as_str().unwrap_or_default();
        let body = case["body"].as_str().unwrap_or_default();
        if body.is_empty() {
            continue;
        }
        assert!(
            body.starts_with(prefix),
            "{name}: the reply does not begin with what Start writes"
        );
        assert!(
            !body.contains("<?xml"),
            "{name}: the reply carries a declaration no handler asked for"
        );
        assert!(
            !body.as_bytes().starts_with(&mark),
            "{name}: the reply begins with a byte order mark"
        );
    }
}
