// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

//! The Q604 replay: what the pin's `DynamicTextureModule` answers a dynamic
//! texture request with (`fixtures/dynamic-texture/record.json`, recorded by
//! `tools/dynamic-texture-oracle` at Pin10), against what this crate's scene
//! answers the same request.
//!
//! Every case runs the real entry — `Scene::dynamic_texture_add`, the method
//! the frame's `Request::DynamicTexture` arm calls — over a scene whose part
//! carries the recording's initial texture entry, and every recorded fact
//! this row's Ferroan side has a counterpart for is compared: the answer's
//! kind and id shape, the cached asset's fields, the stored texture entry
//! byte for byte (the random asset id masked on both sides with the
//! recording's token), the face list, the cache, the chat, the
//! recording's zero-viewer premise — `clients` is 0 in every recorded case,
//! and the replay scene holds no viewers either — and, per case, the state
//! the registry holds afterwards: a contract the pin's lines 133-139 and
//! 204-205 fix rather than a recorded field, so a rendered request withdraws
//! its updater, a refused or content-type-gated request registers none, and
//! a vector URL request's updater stays for the fetch Q605 lands.
//!
//! The rest of the recording is pin facts with no Ferroan counterpart in
//! this row, and is not compared: the `PseudoCRC` delta, the update flag and
//! the group-changed mark (the pin's `ScheduleUpdate` bookkeeping,
//! SceneObjectPart.cs 3471-3500 — the update flag stays 0 with no clients
//! connected, and `HasGroupChanged` reads true in every recorded case
//! because the pin's scene sets it when the object is added, so it
//! discriminates nothing between cases; Ferroan's counterpart to the
//! schedule is the viewer offer the region's end-to-end test proves), and
//! the codestream's length and digest (the compressed bytes are
//! encoder-dependent — section 5 item 1 of the phase 5 plan compares the two
//! assets decoded, and `ferroan-modules`'s own codestream test already gates
//! that metric against the committed pin codestream). What the data does get
//! here is the shape every raw JPEG 2000 codestream shares: its first four
//! bytes, the start-of-codestream and start-of-header markers.
//!
//! The chat case runs through `Scene::data_received` directly, the way the
//! pin's own recording reaches it: the vector render cannot produce empty
//! data on this host, so the arm's pin-side observation is the module's
//! public `DataReceived` over a hand-built updater (DynamicTextureModule.cs
//! 468-484), and the Ferroan side is the same method over the same updater
//! shape.

use super::*;

use crate::dynamic_texture::{
    DynamicTextureAnswer, DynamicTextureBody, DynamicTextureChat, DynamicTextureRequest,
    DynamicTextureUpdater, RenderRefusal,
};
use ferroan_modules::draw::ParamError;
use uuid::Uuid;

/// The token the recording replaces every random dynamic texture id with.
const MASK_TOKEN: &str = "00000000-0000-4000-8000-000000000001";

fn recording() -> serde_json::Value {
    serde_json::from_str(include_str!(
        "../../../../../fixtures/dynamic-texture/record.json"
    ))
    .expect("the dynamic texture recording parses")
}

fn unhex(text: &str) -> Vec<u8> {
    assert!(
        text.len().is_multiple_of(2),
        "the recorded hex has a half byte"
    );
    (0..text.len() / 2)
        .map(|index| u8::from_str_radix(&text[index * 2..index * 2 + 2], 16).expect("a hex byte"))
        .collect()
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|byte| format!("{byte:02x}")).collect()
}

/// The hex of `bytes` with every occurrence of `id`'s raw bytes replaced by
/// the recording's token, so a Ferroan entry and the pin's entry read alike.
fn mask_id(bytes: &[u8], id: Uuid) -> String {
    let token: Uuid = MASK_TOKEN.parse().expect("the token parses");
    hex(bytes).replace(&hex(id.as_bytes()), &hex(token.as_bytes()))
}

/// The raw hex of a recorded id: the oracle writes face and default ids as
/// UUID strings (`MaskedId`) while the entries are hex, so both sides of a
/// comparison read alike.
fn recorded_id(text: &str) -> String {
    hex(Uuid::parse_str(text)
        .expect("the recorded id parses")
        .as_bytes())
}

/// The recording's part: the uuid, name, owner, position and initial texture
/// entry the oracle ran over.
fn recorded_part(document: &serde_json::Value) -> crate::ObjectPart {
    let scene = &document["scene"];
    let mut part = crate::xml::blank_part();
    part.uuid = scene["part_uuid"]
        .as_str()
        .expect("the recording names the part")
        .parse()
        .expect("the recorded part uuid parses");
    part.name = scene["part_name"]
        .as_str()
        .expect("the recording names the part")
        .to_owned();
    part.owner_id = scene["owner"]
        .as_str()
        .expect("the recording names the owner")
        .parse()
        .expect("the recorded owner parses");
    let position = scene["position"].as_array().expect("the position array");
    part.group_position = [
        position[0].as_f64().expect("x") as f32,
        position[1].as_f64().expect("y") as f32,
        position[2].as_f64().expect("z") as f32,
    ];
    part.shape.texture = unhex(
        scene["initial_entry_hex"]
            .as_str()
            .expect("the recording carries the initial entry"),
    );
    part
}

/// The request one recorded case names.
fn recorded_request(
    document: &serde_json::Value,
    case: &serde_json::Value,
) -> DynamicTextureRequest {
    let request = &case["request"];
    let body = request["body"].as_str().expect("the case carries a body");
    DynamicTextureRequest {
        prim: document["scene"]["part_uuid"]
            .as_str()
            .expect("the recording names the part")
            .parse()
            .expect("the recorded part uuid parses"),
        content_type: request["content_type"]
            .as_str()
            .expect("the case carries a content type")
            .to_owned(),
        body: match body {
            "data" | "direct" => DynamicTextureBody::Data,
            "url" => DynamicTextureBody::Url(
                request["url"]
                    .as_str()
                    .expect("the url case carries a url")
                    .to_owned(),
            ),
            other => panic!("the recording's body {other} is neither data nor url"),
        },
        extra_params: request["extra"]
            .as_str()
            .expect("the case carries extras")
            .to_owned(),
        blend: request["blend"].as_bool().expect("the case carries blend"),
        alpha: request["alpha"].as_i64().expect("the case carries alpha") as u8,
        disp: request["disp"].as_i64().expect("the case carries disp") as i32,
        face: request["face"].as_i64().expect("the case carries face") as i32,
    }
}

/// One scene over the recording's part, for one case to run against.
fn recorded_scene(document: &serde_json::Value) -> (Scene, Uuid) {
    let part = recorded_part(document);
    let prim = part.uuid;
    let scene = super::scene_with_group(vec![part]);
    // The recording's part is a root at its group position; the bare scene's
    // culling is off and no viewer is attached, so the offer the dirty gate
    // makes has no queue to land in — the write itself is what the case
    // reads back.
    (scene, prim)
}

/// The local id the admitted part carries.
fn local_id_of(scene: &Scene, prim: Uuid) -> u32 {
    scene
        .objects
        .local_id_of_uuid(prim)
        .expect("the admitted part resolves")
}

/// The stored entry after one case ran.
fn stored_entry(scene: &Scene, prim: Uuid) -> Vec<u8> {
    let local_id = local_id_of(scene, prim);
    scene
        .objects
        .view(local_id)
        .expect("the admitted part views")
        .part
        .shape
        .texture
        .clone()
}

/// The manager cases: every recorded request the module answers, run through
/// the real entry, against every recorded fact this row compares — the
/// module doc above names the pin facts it does not.
#[test]
fn every_recorded_manager_case_answers_what_the_pin_answered() {
    let document = recording();
    let cases = document["cases"].as_array().expect("the cases array");
    let mut compared = 0;
    for case in cases {
        let name = case["name"].as_str().expect("a case names itself");
        if case["request"]["body"].as_str() == Some("direct") {
            continue; // the chat arm runs in its own test below
        }
        let (mut scene, prim) = recorded_scene(&document);
        let request = recorded_request(&document, case);
        let answer = scene.dynamic_texture_add(&request);
        compare_case(&document, case, &answer, &mut scene, prim, name);
        compared += 1;
    }
    assert_eq!(
        compared, 10,
        "the recording carries ten manager cases, this replay ran {compared}"
    );
}

/// One recorded case against the answer, the store, the part and the cache.
fn compare_case(
    document: &serde_json::Value,
    case: &serde_json::Value,
    answer: &DynamicTextureAnswer,
    scene: &mut Scene,
    prim: Uuid,
    name: &str,
) {
    let recorded_answer = &case["answer"];
    let kind = recorded_answer["kind"].as_str().expect("a kind");
    let returned = match answer {
        DynamicTextureAnswer::Id { asset, chat } => {
            match kind {
                "zero" => {
                    assert_eq!(*asset, Uuid::nil(), "{name}: the pin answered zero");
                }
                "id" => {
                    assert_ne!(*asset, Uuid::nil(), "{name}: the pin answered a new id");
                    assert_eq!(
                        asset.get_version_num(),
                        4,
                        "{name}: the pin's UUID.Random() is a version 4 id"
                    );
                    assert!(
                        matches!(asset.get_variant(), uuid::Variant::RFC4122),
                        "{name}: the pin's id is not RFC 4122 variant"
                    );
                    assert_eq!(
                        recorded_answer["returned_id_shape"]["version"]
                            .as_u64()
                            .expect("the recorded version"),
                        4,
                        "{name}: the recording's id shape is not version 4"
                    );
                    assert!(
                        recorded_answer["returned_id_shape"]["variant_rfc4122"]
                            .as_bool()
                            .expect("the recorded variant"),
                        "{name}: the recording's id shape is not RFC 4122 variant"
                    );
                }
                other => panic!("{name}: the recording's answer kind {other} is not this port's"),
            }
            // The manager cases never write the empty-data chat.
            assert!(chat.is_none(), "{name}: the manager wrote a chat");
            *asset
        }
        DynamicTextureAnswer::Refused(RenderRefusal::Params(error)) => {
            // The pin's throw leaves AddDynamicTextureData through the
            // caller; the recorded case is the empty altdatadelim, which
            // this port refuses as the walk's empty delimiter.
            assert_eq!(
                recorded_answer["exception"]
                    .as_str()
                    .expect("the exception"),
                "IndexOutOfRangeException",
                "{name}: the recording's throw is not the one this port refuses"
            );
            assert!(
                matches!(error, ParamError::EmptyAltDataDelim),
                "{name}: the refused walk is not the empty delimiter: {error:?}"
            );
            Uuid::nil()
        }
        other => panic!("{name}: the answer {other:?} is not the pin's shape"),
    };

    // The asset.
    let cached = case["asset"]["cached"].as_bool().expect("cached");
    if cached {
        let asset = scene
            .dynamic_assets
            .get(returned)
            .unwrap_or_else(|| panic!("{name}: the returned id is not in the store"));
        let recorded = &case["asset"];
        assert!(
            asset.name.starts_with("DynamicImage"),
            "{name}: the asset name is {}",
            asset.name
        );
        let suffix: i32 = asset.name["DynamicImage".len()..]
            .parse()
            .unwrap_or_else(|error| panic!("{name}: the name suffix is not a number: {error}"));
        assert!(
            (1..10000).contains(&suffix),
            "{name}: the name suffix {suffix} is outside the pin's Next(1, 10000)"
        );
        assert_eq!(
            asset.description,
            recorded["description"].as_str().expect("the description"),
            "{name}: the description"
        );
        assert_eq!(
            asset.type_code as i64,
            recorded["type"].as_i64().expect("the type"),
            "{name}: the type"
        );
        assert!(asset.local, "{name}: the asset is not local");
        assert_eq!(
            asset.temporary,
            recorded["temporary"].as_bool().expect("temporary"),
            "{name}: the temporary bit"
        );
        assert_eq!(
            asset.creator_id,
            recorded["creator"].as_str().expect("the creator"),
            "{name}: the creator"
        );
        assert_eq!(
            asset.flags as i64,
            recorded["flags"].as_i64().expect("the flags"),
            "{name}: the flags"
        );
        assert!(
            !asset.data.is_empty(),
            "{name}: the codestream is empty; the pin's empty-data arm would have chatted"
        );
        assert_eq!(
            hex(&asset.data[..4.min(asset.data.len())]),
            recorded["data_head_hex"].as_str().expect("the head"),
            "{name}: the codestream does not start at the raw markers"
        );
        // The codestream's bytes and length are pin facts, not comparisons:
        // the two implementations' encoders differ (the phase 5 plan's
        // section 5 item 1), and the decoded-asset metric is gated in
        // ferroan-modules.
    } else {
        assert!(
            scene.dynamic_assets.is_empty(),
            "{name}: the pin cached nothing, the store holds an asset"
        );
    }

    // The part's stored entry, the face list and the cache.
    let recorded_part_block = &case["part"];
    // The recording ran with no viewers connected — `clients` is 0 in every
    // case — and the replay scene holds none either: the entry, face and
    // cache comparisons below read a part no viewer has been offered, as the
    // pin's did.
    assert_eq!(
        recorded_part_block["clients"].as_u64(),
        Some(0),
        "{name}: the recording was not run with viewers connected"
    );
    assert!(
        scene.viewers.is_empty(),
        "{name}: the replay scene holds viewers the recording did not"
    );
    let entry = stored_entry(scene, prim);
    let recorded_entry = recorded_part_block["entry_hex"]
        .as_str()
        .expect("the entry");
    let got_entry = if returned == Uuid::nil() {
        hex(&entry)
    } else {
        mask_id(&entry, returned)
    };
    assert_eq!(got_entry, recorded_entry, "{name}: the stored entry");

    let initial = document["scene"]["initial_entry_hex"]
        .as_str()
        .expect("the initial entry");
    if !cached {
        assert_eq!(
            got_entry, initial,
            "{name}: the part moved without an asset"
        );
    }

    let tex = crate::prim_appearance::parsed_entry(&entry);
    let default_id = recorded_id(
        recorded_part_block["default_id"]
            .as_str()
            .expect("the default"),
    );
    let got_default = tex
        .default_view()
        .map(|view| view.texture_id)
        .expect("the decoded entry has a default face");
    let got_default = if returned == Uuid::nil() {
        hex(got_default.as_bytes())
    } else {
        mask_id(got_default.as_bytes(), returned)
    };
    assert_eq!(got_default, default_id, "{name}: the default face id");

    let recorded_faces = recorded_part_block["faces"].as_array().expect("the faces");
    for face in recorded_faces {
        let index = face["index"].as_u64().expect("the face index") as usize;
        let want = recorded_id(face["id"].as_str().expect("the face id"));
        let got = tex
            .face_view(index)
            .map(|view| view.texture_id)
            .unwrap_or_else(|| panic!("{name}: face {index} is missing"));
        let got = if returned == Uuid::nil() {
            hex(got.as_bytes())
        } else {
            mask_id(got.as_bytes(), returned)
        };
        assert_eq!(got, want, "{name}: face {index}");
    }
    let mut present = 0;
    for index in 0..ferroan_types::MAX_FACES {
        if tex.has_face(index) {
            present += 1;
        }
    }
    assert_eq!(
        present,
        recorded_faces.len(),
        "{name}: the face count differs"
    );

    let recorded_cache = &case["cache"];
    assert_eq!(
        scene.dynamic_assets.len(),
        recorded_cache["count"].as_u64().expect("the cache count") as usize,
        "{name}: the cache count"
    );
    assert!(
        recorded_cache["expired"]
            .as_array()
            .expect("expired")
            .is_empty(),
        "{name}: the pin expired an asset; the expiry arm is Q606's"
    );

    // The registry after the case, as the request's shape demands. The
    // vector URL request's updater stays for the fetch Q605 lands (204-205),
    // and every other case leaves nothing registered: the rendered requests
    // withdrew theirs through `return_data` as the pin's does (133-139), the
    // refused walk never got past the parse, and the unregistered content
    // types answered the zero at the gate (182, 227-228).
    let expected_updaters = match (
        case["request"]["body"].as_str(),
        case["request"]["content_type"].as_str(),
    ) {
        (Some("url"), Some("vector")) => 1,
        _ => 0,
    };
    assert_eq!(
        scene.dynamic_updaters.len(),
        expected_updaters,
        "{name}: the registry holds what the request's shape leaves"
    );
}

/// The empty-data arm: `data_received` over a hand-built updater, the way the
/// recording reaches it, against the recorded chat.
#[test]
fn the_chat_arm_writes_the_pins_error_chat_and_caches_nothing() {
    let document = recording();
    let case = document["cases"]
        .as_array()
        .expect("the cases array")
        .iter()
        .find(|case| case["name"].as_str() == Some("chat_empty_data"))
        .expect("the recording carries the chat case");
    let (mut scene, prim) = recorded_scene(&document);
    let before = stored_entry(&scene, prim);

    let updater = DynamicTextureUpdater {
        prim,
        content_type: "vector".to_owned(),
        url: "Local image".to_owned(),
        params: String::new(),
        updater_id: Uuid::new_v4(),
        blend: false,
        front_alpha: 255,
        face: case["request"]["face"].as_i64().expect("the face") as i32,
        disp: case["request"]["disp"].as_i64().expect("the disp") as i32,
    };
    let (asset, chat) = scene.data_received(&updater, Vec::new());

    assert_eq!(asset, Uuid::nil(), "the arm answers the zero");
    let recorded_chat = case["chat"].as_object().expect("the recorded chat");
    let position = recorded_chat["position"].as_array().expect("the position");
    assert_eq!(
        chat,
        Some(DynamicTextureChat {
            text: recorded_chat["text"].as_str().expect("the text").to_owned(),
            position: [
                position[0].as_f64().expect("x") as f32,
                position[1].as_f64().expect("y") as f32,
                position[2].as_f64().expect("z") as f32,
            ],
            name: recorded_chat["name"].as_str().expect("the name").to_owned(),
            source: recorded_chat["source"]
                .as_str()
                .expect("the source")
                .parse()
                .expect("the recorded source parses"),
        }),
        "the chat the arm writes"
    );
    assert!(scene.dynamic_assets.is_empty(), "the arm caches nothing");
    assert_eq!(stored_entry(&scene, prim), before, "the arm writes no face");
    assert_eq!(
        scene.dynamic_updaters.len(),
        0,
        "the direct call leaves no registered updater"
    );
}

/// TB228's arm and the operator diagnostic the 27 November 2026 decision
/// names: the pin's `DataReceived` tests `part == null` and then reads
/// `part.ParentGroup` in the error chat, so a prim deleted while the image is
/// in flight throws there (477-484), and Ferroan sends nothing and logs
/// instead (Q605). The prim below is the recording's, admitted into this scene
/// and removed from it before the data arrives — the shape the unwired URL
/// path carries, the vector path having resolved the part before the updater
/// registered and so never reaching the arm.
///
/// The ring assertion is exact here, not best-effort, on the three properties
/// `crates/ferroan-scripting/tests/yengine_report.rs` names. The diagnostic's
/// slot keys on `error:region.dynamic-texture` (`ferroan_diag::log_boundary`);
/// the limit family keys on the limit id (`ferroan_diag::hit`), so the
/// URL-bound refusals beside this file raise a different slot and neither
/// consumes nor is consumed by this one; and the crate's other `log_boundary`
/// is on `bot::SAVE_ROUTE` (`frame.rs` 24494). No sibling in this binary emits
/// under this key, so the route's first line of the process is always due, and
/// the needle carries this call's random updater id, so no other line can
/// satisfy the count. Without the `log_boundary` call in the arm the count
/// stays 0 and this test fails.
#[test]
fn the_deleted_prim_arm_sends_nothing_and_logs_the_operator_diagnostic() {
    let document = recording();
    let (mut scene, prim) = recorded_scene(&document);
    let local_id = local_id_of(&scene, prim);
    assert!(
        scene.objects.remove_group(local_id),
        "the recorded part leaves the scene"
    );

    let updater = DynamicTextureUpdater {
        prim,
        content_type: "image".to_owned(),
        url: "https://example.test/deleted-prim.png".to_owned(),
        params: String::new(),
        updater_id: Uuid::new_v4(),
        blend: false,
        front_alpha: 255,
        face: 0,
        disp: 0,
    };
    let needle = format!("updater {} and prim {}", updater.updater_id, updater.prim);
    let before = ferroan_diag::render();
    assert!(
        !before.contains(&needle),
        "the diagnostic is not in the ring before the call"
    );

    let (asset, chat) = scene.data_received(&updater, Vec::new());

    assert_eq!(asset, Uuid::nil(), "the arm answers the zero");
    assert_eq!(
        chat, None,
        "the arm writes no chat: the position it would name is read from the group the pin cannot"
    );
    let after = ferroan_diag::render();
    assert_eq!(
        after.matches(&needle).count(),
        1,
        "the ring carries the diagnostic exactly once"
    );
    let line = after
        .lines()
        .find(|line| line.contains(&needle))
        .expect("the diagnostic is in the ring");
    assert!(
        line.contains(crate::dynamic_texture::ROUTE),
        "the line names the route: {line}"
    );
}

/// A refused walk leaves nothing registered: the pin keeps its updater when
/// `Draw` throws out of `AsyncConvertData` (281-293); Ferroan refuses before
/// registering, and the answer the script gets is the throw's either way.
#[test]
fn a_refused_walk_registers_nothing_and_the_url_bound_answers_zero() {
    // The 9000-byte URL below raises `modules.image-url-bytes`, and
    // `dynamic_texture.rs`'s `a_url_past_the_bound_is_refused_under_its_own_id`
    // deltas that same counter from the same lib test binary. This test reads
    // the answer and the registry and never the counter, but it takes the
    // crate's counter lock so its raise cannot land inside that test's window.
    // The recording's own two URL cases carry 24-byte URLs, under the bound, so
    // they raise nothing and the pair above is the whole competitor set;
    // `ferroan-modules`'s `from_url` raises the id too but lives in another
    // crate's test binary.
    let _limits = crate::parcels::limits_lock();
    let document = recording();
    let (mut scene, prim) = recorded_scene(&document);

    // The recorded refusal.
    let request = DynamicTextureRequest {
        prim,
        content_type: "vector".to_owned(),
        body: DynamicTextureBody::Data,
        extra_params: "altdatadelim:".to_owned(),
        blend: false,
        alpha: 255,
        disp: 3,
        face: -1,
    };
    let answer = scene.dynamic_texture_add(&request);
    assert!(
        matches!(
            answer,
            DynamicTextureAnswer::Refused(RenderRefusal::Params(ParamError::EmptyAltDataDelim))
        ),
        "the empty delimiter answers the refusal: {answer:?}"
    );

    // The parameter string past the walk's bound.
    let long = DynamicTextureRequest {
        prim,
        content_type: "vector".to_owned(),
        body: DynamicTextureBody::Data,
        extra_params: "w".repeat(64 * 1024 + 1),
        blend: false,
        alpha: 255,
        disp: 3,
        face: -1,
    };
    let answer = scene.dynamic_texture_add(&long);
    assert!(
        matches!(
            answer,
            DynamicTextureAnswer::Refused(RenderRefusal::Params(ParamError::TooLong { .. }))
        ),
        "the long parameter string answers the refusal: {answer:?}"
    );
    assert!(
        scene.dynamic_updaters.is_empty(),
        "a refused request registers nothing"
    );
    assert!(
        scene.dynamic_assets.is_empty(),
        "a refused request caches nothing"
    );

    // The URL past the fetch bound: the zero the pin answers, without the
    // registration.
    let url = DynamicTextureRequest {
        prim,
        content_type: "vector".to_owned(),
        body: DynamicTextureBody::Url("u".repeat(9000)),
        extra_params: String::new(),
        blend: false,
        alpha: 255,
        disp: 3,
        face: -1,
    };
    assert_eq!(
        scene.dynamic_texture_add(&url),
        DynamicTextureAnswer::Id {
            asset: Uuid::nil(),
            chat: None,
        },
        "the URL past the bound answers the zero"
    );
    assert!(
        scene.dynamic_updaters.is_empty(),
        "the refused URL registers nothing"
    );

    // The URL within the bound: the updater stays registered, as the pin's
    // does (204-205), and the answer is still the zero.
    let url = DynamicTextureRequest {
        prim,
        content_type: "vector".to_owned(),
        body: DynamicTextureBody::Url("http://127.0.0.1:9/x.png".to_owned()),
        extra_params: String::new(),
        blend: false,
        alpha: 255,
        disp: 3,
        face: -1,
    };
    assert_eq!(
        scene.dynamic_texture_add(&url),
        DynamicTextureAnswer::Id {
            asset: Uuid::nil(),
            chat: None,
        },
        "the vector URL request answers the zero"
    );
    assert_eq!(
        scene.dynamic_updaters.len(),
        1,
        "the registered updater stays for the fetch Q605 lands"
    );
    assert!(
        scene.dynamic_assets.is_empty(),
        "the URL request caches nothing"
    );
}

/// The content-type gate: an unregistered plugin answers the zero before any
/// part is read (182, 227-228), and the part is left alone.
#[test]
fn an_unknown_content_type_answers_the_zero_and_touches_nothing() {
    let document = recording();
    let (mut scene, prim) = recorded_scene(&document);
    let before = stored_entry(&scene, prim);
    for body in [
        DynamicTextureBody::Data,
        DynamicTextureBody::Url("http://127.0.0.1:9/x.png".to_owned()),
    ] {
        let request = DynamicTextureRequest {
            prim,
            content_type: "image".to_owned(),
            body: body.clone(),
            extra_params: String::new(),
            blend: false,
            alpha: 255,
            disp: 3,
            face: -1,
        };
        assert_eq!(
            scene.dynamic_texture_add(&request),
            DynamicTextureAnswer::Id {
                asset: Uuid::nil(),
                chat: None,
            },
            "the unregistered content type answers the zero"
        );
    }
    assert_eq!(stored_entry(&scene, prim), before, "the part is untouched");
    assert!(scene.dynamic_assets.is_empty(), "nothing is cached");
    assert!(scene.dynamic_updaters.is_empty(), "nothing is registered");
}
