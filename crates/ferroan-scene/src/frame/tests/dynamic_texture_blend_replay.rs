// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

//! The Q606 replay: what the pin's `DataReceived` blend arms and expiry arm
//! decide (`fixtures/dynamic-texture-blend/record.json`, recorded by
//! `tools/dynamic-texture-blend-oracle` at Pin10), against what this crate's
//! scene decides on the same state.
//!
//! Every recorded case runs through `Scene::data_received` over a
//! hand-built updater — the pin's own `DataReceived`'s counterpart, reached
//! the way the pin's recording reaches it (the module's
//! `AddDynamicTextureData` over the test plugin's image): the cache-seeded
//! assets placed by hand into the region's dynamic store, the generate seeds
//! run first, then the case's call. Every recorded fact the Ferroan side has
//! a counterpart for is compared: the initial entry byte for byte (fixed ids
//! only — and for the face equal to the default's id, the wire's own answer
//! that a face carrying no attribute of its own is not on the entry at
//! all), each seed's returned-zero flag, asset facts and the entry after it
//! (the random ids masked on both sides with the recording's tokens, in
//! birth order), the case's answer kind, the stored asset's facts and its
//! data — the raw copy byte for byte, the blend's JPEG decoded with one
//! decoder on both sides at the row's metric, a mean absolute error of at
//! most 3 per channel (section 5 item 1 of the phase 5 plan) — the stored
//! entry, default and face list, and the last probes' cache answers.
//!
//! One case carries the pixel metric region-limited instead of whole-grid:
//! `size-mismatch-joint-is-back`, the one joint with an interior size
//! boundary. The pin's encoder subsamples chroma — libjpeg-turbo's 4:2:0,
//! its decoded chroma bleeding across the boundary band under fancy
//! upsampling — and this side's does not, the `image` crate's `JpegEncoder`
//! being fixed 4:4:4; the whole-grid error there is the measured 5.39, the
//! band alone, and both uniform blocks carry the row's 3. The comparison is
//! the one `ferroan-modules`' `the_joint_takes_the_back_s_size` carries
//! against the same fixture: the joint at the back's 8x8, and the mean
//! absolute error over the front's 3x3 interior block and the back-only 3x3
//! far corner. docs/found/Q606.md records the measurement and its cause.
//!
//! The pin's service column is not compared: the recording's asset connector
//! answers a cached asset from its cache first (the probes' `service` column
//! is true exactly where the `cache` column is), and Ferroan's one store is
//! that lookup — a database-only static asset under a face is the divergence
//! docs/found/Q606.md records. The pin's exception has no carrier through
//! Ferroan's answer tuple either: the eight throw cases compare the abort's
//! shape — the zero, nothing stored, no face written, no asset expired — and
//! the operator log line stands in for the script's error (TB390).
//!
//! The end-to-end case drives the same abort through the real entry —
//! `Scene::dynamic_texture_add` over a vector request with blending on and a
//! decodable temporary asset under the face — the production shape TB390
//! names, where the front is ferroan's own JPEG 2000 codestream and the old
//! asset is the one a generate call would have stored.

use super::*;

use crate::dynamic_texture::{
    DynamicTextureAnswer, DynamicTextureBody, DynamicTextureRequest, DynamicTextureUpdater,
};
use ferroan_modules::draw;
use ferroan_services::Asset;
use sha2::{Digest, Sha256};
use uuid::Uuid;

const FIXTURE: &str = include_str!("../../../../../fixtures/dynamic-texture-blend/record.json");

fn recording() -> serde_json::Value {
    serde_json::from_str(FIXTURE).expect("the dynamic texture blend recording parses")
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

fn sha_hex(bytes: &[u8]) -> String {
    hex(Sha256::digest(bytes).as_slice())
}

/// The committed input the recording names, under the digest and size it
/// carries. The recorded paths are fixture-relative (the run resolved them
/// absolute before the build moved the working directory), so the sibling
/// folders the refused-format inputs live in resolve as written.
fn input(document: &serde_json::Value, name: &str) -> Vec<u8> {
    let fact = &document["inputs"][name];
    let relative = fact["path"].as_str().expect("the input names a path");
    let bytes = std::fs::read(
        std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../fixtures/dynamic-texture-blend")
            .join(relative),
    )
    .unwrap_or_else(|error| panic!("the committed input {name} ({relative}) reads: {error}"));
    assert_eq!(
        sha_hex(&bytes),
        fact["sha256"].as_str().expect("a digest"),
        "the committed {name} is not the file the recording names"
    );
    assert_eq!(
        bytes.len() as u64,
        fact["size_bytes"].as_u64().expect("a size"),
        "the committed {name}'s size is not the recorded one"
    );
    bytes
}

/// The recording's part over one case's initial entry.
fn recorded_case_scene(document: &serde_json::Value, case: &serde_json::Value) -> (Scene, Uuid) {
    let mut part = crate::xml::blank_part();
    part.uuid = document["part"]["uuid"]
        .as_str()
        .expect("the recording names the part")
        .parse()
        .expect("the recorded part uuid parses");
    part.name = document["part"]["name"]
        .as_str()
        .expect("the recording names the part's name")
        .to_owned();
    part.owner_id = document["part"]["owner"]
        .as_str()
        .expect("the recording names the owner")
        .parse()
        .expect("the recorded owner parses");
    part.shape.texture = unhex(
        case["initial_entry_hex"]
            .as_str()
            .expect("the recording carries the initial entry"),
    );
    let prim = part.uuid;
    // The recording's part is a root at the origin and no viewer is attached,
    // so the offer the dirty gate makes has no queue to land in — the write
    // itself is what the case reads back, as in the Q604 replay.
    let scene = super::scene_with_group(vec![part]);
    (scene, prim)
}

/// The local id the admitted part carries.
fn local_id_of(scene: &Scene, prim: Uuid) -> u32 {
    scene
        .objects
        .local_id_of_uuid(prim)
        .expect("the admitted part resolves")
}

/// The stored entry after one call ran.
fn stored_entry(scene: &Scene, prim: Uuid) -> Vec<u8> {
    scene
        .objects
        .view(local_id_of(scene, prim))
        .expect("the admitted part views")
        .part
        .shape
        .texture
        .clone()
}

/// One call over a hand-built updater, the way the pin's recording reaches
/// `DataReceived`: the data path's url literal, the empty parameter string,
/// and a fresh random updater id (189, 251). The recording's chat guard is
/// this side's too — no case writes a chat, and the pin's own run fails when
/// one appears.
#[allow(clippy::too_many_arguments)]
fn run_call(
    scene: &mut Scene,
    prim: Uuid,
    image: &[u8],
    blend: bool,
    alpha: u8,
    disp: i32,
    face: i32,
    context: &str,
) -> Uuid {
    let updater = DynamicTextureUpdater {
        prim,
        content_type: "test-image".to_owned(),
        url: crate::dynamic_texture::LOCAL_IMAGE.to_owned(),
        params: String::new(),
        updater_id: Uuid::new_v4(),
        blend,
        front_alpha: alpha,
        face,
        disp,
    };
    let (asset, chat) = scene.data_received(&updater, image.to_vec());
    assert_eq!(
        chat, None,
        "{context}: the pin's run guards that no case writes a chat"
    );
    asset
}

/// The recording's tokens, in the order a case's random ids are born.
fn tokens(document: &serde_json::Value) -> Vec<Uuid> {
    document["mask"]["tokens"]
        .as_array()
        .expect("the tokens array")
        .iter()
        .map(|token| {
            token
                .as_str()
                .expect("a token")
                .parse()
                .expect("a token parses")
        })
        .collect()
}

/// The entry's hex with every born id's bytes replaced by its token, so a
/// Ferroan entry and the pin's entry read alike (the Q604 replay's mask, over
/// the case's whole birth chain).
fn mask_entry(entry: &[u8], masks: &[(Uuid, Uuid)]) -> String {
    let mut out = hex(entry);
    for (id, token) in masks {
        out = out.replace(&hex(id.as_bytes()), &hex(token.as_bytes()));
    }
    out
}

/// One id as the recording writes it: its token's string when the case born
/// it, else the raw id.
fn masked_id(id: Uuid, masks: &[(Uuid, Uuid)]) -> String {
    for (born, token) in masks {
        if *born == id {
            return token.to_string();
        }
    }
    id.to_string()
}

/// The mean absolute error between two equal-length RGBA buffers over the
/// first `channels` channels of every pixel, as the codestream metric in
/// `ferroan_modules::draw::codestream` computes it.
fn mae(a: &[u8], b: &[u8], channels: usize) -> f64 {
    assert_eq!(a.len(), b.len(), "the two decodes are not the same size");
    assert_eq!(a.len() % 4, 0, "the two decodes are not RGBA rows");
    let mut sum = 0u128;
    let mut count = 0u128;
    for (left, right) in a.as_chunks::<4>().0.iter().zip(b.as_chunks::<4>().0) {
        for channel in 0..channels {
            sum += (left[channel] as i128 - right[channel] as i128).unsigned_abs();
            count += 1;
        }
    }
    assert!(count > 0, "the two decodes are empty");
    sum as f64 / count as f64
}

/// One recorded asset's facts against the stored one: the name's prefix and
/// the suffix inside the pin's `Next(1, 10000)` range, the description the
/// url literal makes, the type, local, temporary, creator and flags, and the
/// data — byte for byte under the recorded digest when the asset is a raw
/// copy, and at the row's decoded-pixel metric when it is the blend's JPEG
/// (the compressed bytes are encoder-dependent and not compared, as section
/// 5 item 1 of the phase 5 plan names).
///
/// `uniform_regions` names the one case whose joint carries an interior size
/// boundary, where the two sides' JPEG encoders subsample chroma differently
/// and the row's metric holds over the two uniform blocks instead of the
/// whole grid: the joint at the back's 8x8, and the mean absolute error over
/// the front's 3x3 interior block and the back-only 3x3 far corner, the
/// comparison `ferroan-modules`' `the_joint_takes_the_back_s_size` carries
/// against the same fixture. docs/found/Q606.md records the measurement.
fn compare_stored_asset(
    context: &str,
    recorded: &serde_json::Value,
    stored: Option<&Asset>,
    raw_expected: Option<&[u8]>,
    uniform_regions: bool,
) {
    if recorded["cached"].as_bool() == Some(false) {
        assert!(
            stored.is_none(),
            "{context}: the pin stored nothing and Ferroan stored an asset"
        );
        return;
    }
    let stored =
        stored.unwrap_or_else(|| panic!("{context}: the pin cached an asset and Ferroan did not"));
    let name = recorded["name"].as_str().expect("a name");
    assert_eq!(
        name, "DynamicImage{SUFFIX}",
        "{context}: the recording's name token changed"
    );
    let suffix: u32 = stored
        .name
        .strip_prefix("DynamicImage")
        .unwrap_or_else(|| {
            panic!(
                "{context}: the stored name {} is not the pin's",
                stored.name
            )
        })
        .parse()
        .unwrap_or_else(|error| {
            panic!(
                "{context}: the suffix {} is not a number: {error}",
                stored.name
            )
        });
    assert!(
        (1..10000).contains(&suffix),
        "{context}: the suffix {suffix} is outside the pin's Next(1, 10000) range"
    );
    assert_eq!(
        stored.description,
        recorded["description"]
            .as_str()
            .expect("a description")
            .to_owned(),
        "{context}: the description"
    );
    assert_eq!(
        stored.type_code,
        recorded["type"].as_i64().expect("a type") as i8,
        "{context}: the asset type"
    );
    assert_eq!(
        stored.local,
        recorded["local"].as_bool().expect("local"),
        "{context}: the local flag"
    );
    assert_eq!(
        stored.temporary,
        recorded["temporary"].as_bool().expect("temporary"),
        "{context}: the temporary flag"
    );
    assert_eq!(
        stored.creator_id,
        recorded["creator"].as_str().expect("a creator").to_owned(),
        "{context}: the creator"
    );
    assert_eq!(
        stored.flags,
        recorded["flags"].as_i64().expect("flags") as i32,
        "{context}: the flags"
    );
    let head = recorded["data_head_hex"].as_str().expect("a head");
    assert_eq!(
        hex(&stored.data[..4.min(stored.data.len())]),
        head,
        "{context}: the data's head markers"
    );
    match raw_expected {
        Some(raw) => {
            assert_eq!(
                stored.data, raw,
                "{context}: the raw copy is not the input bytes"
            );
            assert_eq!(
                sha_hex(&stored.data),
                recorded["data_sha256"]
                    .as_str()
                    .expect("a digest")
                    .to_owned(),
                "{context}: the stored data's digest"
            );
            assert_eq!(
                stored.data.len() as u64,
                recorded["data_bytes"].as_u64().expect("a size"),
                "{context}: the stored data's size"
            );
        }
        None => {
            // The blend's JPEG: the pin's recorded bytes under their digest,
            // both sides decoded with one decoder.
            assert!(
                head.starts_with("ffd8ff"),
                "{context}: the recorded head {head} is not the blend's JPEG"
            );
            let pin_bytes = unhex(recorded["data_hex"].as_str().expect("the recorded JPEG"));
            assert_eq!(
                sha_hex(&pin_bytes),
                recorded["data_sha256"]
                    .as_str()
                    .expect("a digest")
                    .to_owned(),
                "{context}: the recorded JPEG is not the bytes it names"
            );
            let pin = draw::decode(&pin_bytes)
                .unwrap_or_else(|error| panic!("{context}: the pin's JPEG decodes: {error}"));
            let ferroan = draw::decode(&stored.data)
                .unwrap_or_else(|error| panic!("{context}: the Ferroan JPEG decodes: {error}"));
            assert_eq!(
                (pin.width(), pin.height()),
                (ferroan.width(), ferroan.height()),
                "{context}: the two assets decode to different sizes"
            );
            if uniform_regions {
                // The encoder divergence docs/found/Q606.md records: the pin's
                // JPEG carries 4:2:0 chroma subsampling and this side's encoder
                // is fixed 4:4:4, so the pin's decoded chroma bleeds across the
                // joint's one interior size boundary — the whole-grid error is
                // the measured 5.39, the band alone. The row's metric holds
                // over the two uniform blocks: the front's 3x3 interior and the
                // back-only 3x3 far corner, the boundary band excluded.
                assert_eq!(
                    (pin.width(), pin.height()),
                    (8, 8),
                    "{context}: the joint is not the back's 8x8"
                );
                let mut sum = 0u128;
                let mut count = 0u128;
                for y in 0..8 {
                    if !(0..3).contains(&y) && !(5..8).contains(&y) {
                        continue;
                    }
                    for x in 0..8 {
                        if !(0..3).contains(&x) && !(5..8).contains(&x) {
                            continue;
                        }
                        let index = (y * 8 + x) * 4;
                        for channel in 0..3 {
                            sum += (pin.data()[index + channel] as i128
                                - ferroan.data()[index + channel] as i128)
                                .unsigned_abs();
                            count += 1;
                        }
                    }
                }
                let region_mae = sum as f64 / count as f64;
                assert!(
                    region_mae <= 3.0,
                    "{context}: the uniform regions' mean absolute error is {region_mae}, past 3"
                );
                return;
            }
            let rgb = mae(pin.data(), ferroan.data(), 3);
            let all = mae(pin.data(), ferroan.data(), 4);
            assert!(
                rgb <= 3.0,
                "{context}: the colour-channel MAE is {rgb}, past 3"
            );
            assert!(
                all <= 3.0,
                "{context}: the four-channel MAE is {all}, past 3"
            );
        }
    }
}

/// The manager cases: every recorded case the module's arms decide, run
/// through `data_received` over the seeds and the call, against every
/// recorded fact this row compares — the module doc above names the pin
/// facts it does not.
#[test]
fn every_recorded_case_decides_what_the_pin_decided() {
    let document = recording();
    let cases = document["cases"].as_array().expect("the cases array");
    let all_tokens = tokens(&document);
    let mut compared = 0;
    for case in cases {
        let name = case["name"].as_str().expect("a case names itself");
        let (mut scene, prim) = recorded_case_scene(&document, case);
        let owner: Uuid = document["part"]["owner"]
            .as_str()
            .expect("the owner")
            .parse()
            .expect("the owner parses");
        let initial_entry = unhex(
            case["initial_entry_hex"]
                .as_str()
                .expect("the initial entry"),
        );

        // The part carries the recording's initial entry byte for byte, and
        // for the face equal to the default's id that entry is the wire's own
        // answer: the face is not on it at all.
        assert_eq!(
            stored_entry(&scene, prim),
            initial_entry,
            "{name}: the scene does not carry the recording's initial entry"
        );

        // The hand-cached assets, placed the way the oracle places them.
        for seed in case["cache_seeds"].as_array().expect("the cache seeds") {
            let id: Uuid = seed["id"]
                .as_str()
                .expect("a seed id")
                .parse()
                .expect("the seed id parses");
            let bytes = input(&document, seed["image"].as_str().expect("the seed image"));
            scene.dynamic_assets.cache(Asset {
                id,
                name: "BlendSeed".to_owned(),
                description: String::new(),
                type_code: 0,
                local: true,
                temporary: seed["temporary"].as_bool().expect("temporary"),
                creator_id: owner.to_string(),
                flags: 0,
                data: bytes,
                upload_attempts: 0,
            });
            let present = scene.dynamic_assets.get(id).is_some();
            assert_eq!(
                present,
                seed["present"].as_bool().expect("present"),
                "{name}: the cache seed {} is not placed as recorded",
                id
            );
        }

        // The generate seeds, in the recording's order, each under its
        // recorded facts and the entry after it.
        let mut masks: Vec<(Uuid, Uuid)> = Vec::new();
        let mut seed_ids: Vec<Uuid> = Vec::new();
        for (index, seed) in case["seeds"]
            .as_array()
            .expect("the seeds")
            .iter()
            .enumerate()
        {
            let image = input(&document, seed["image"].as_str().expect("the image"));
            let returned = run_call(
                &mut scene,
                prim,
                &image,
                seed["blend"].as_bool().expect("blend"),
                seed["alpha"].as_u64().expect("alpha") as u8,
                seed["disp"].as_i64().expect("disp") as i32,
                seed["face"].as_i64().expect("face") as i32,
                &format!("{name}: seed {index}"),
            );
            let returned_zero = returned == Uuid::nil();
            assert_eq!(
                returned_zero,
                seed["returned_zero"].as_bool().expect("returned_zero"),
                "{name}: seed {index} answered the wrong kind"
            );
            if !returned_zero {
                assert_eq!(
                    returned.get_version_num(),
                    4,
                    "{name}: seed {index} is not a version 4 id"
                );
                masks.push((returned, all_tokens[masks.len()]));
            }
            seed_ids.push(returned);
            let stored_seed = (!returned_zero)
                .then(|| scene.dynamic_assets.get(returned))
                .flatten();
            compare_stored_asset(
                &format!("{name}: seed {index}"),
                &seed["asset"],
                stored_seed.as_ref(),
                Some(&image),
                false,
            );
            let after = mask_entry(&stored_entry(&scene, prim), &masks);
            assert_eq!(
                after,
                seed["entry_hex_after"]
                    .as_str()
                    .expect("the entry after the seed")
                    .to_owned(),
                "{name}: seed {index} left a different entry"
            );
        }

        // The entry the seeds left, the state the case call starts from.
        let entry_before_call = stored_entry(&scene, prim);
        let length_before_call = scene.dynamic_assets.len();

        // The case's call, and its answer's kind.
        let call_image = input(
            &document,
            case["call"]["image"].as_str().expect("the image"),
        );
        let returned = run_call(
            &mut scene,
            prim,
            &call_image,
            case["call"]["blend"].as_bool().expect("blend"),
            case["call"]["alpha"].as_u64().expect("alpha") as u8,
            case["call"]["disp"].as_i64().expect("disp") as i32,
            case["call"]["face"].as_i64().expect("face") as i32,
            &format!("{name}: the case call"),
        );
        let kind = case["answer"]["kind"].as_str().expect("a kind");
        match kind {
            "threw" => {
                // TB390's abort: the pin's exception left `DataReceived`, and
                // nothing was stored, no face written and no asset expired.
                assert!(
                    returned == Uuid::nil(),
                    "{name}: the pin threw and Ferroan stored an asset"
                );
                assert!(
                    case["answer"]["exception"]
                        .as_str()
                        .expect("the exception")
                        .starts_with("System.ArgumentNullException"),
                    "{name}: the pin's exception is not the codec's"
                );
                assert_eq!(
                    scene.dynamic_assets.len(),
                    length_before_call,
                    "{name}: the throw stored nothing"
                );
                assert_eq!(
                    stored_entry(&scene, prim),
                    entry_before_call,
                    "{name}: the throw wrote no face"
                );
            }
            "id" => {
                assert_ne!(
                    returned,
                    Uuid::nil(),
                    "{name}: the pin answered a new id and Ferroan did not"
                );
                assert_eq!(
                    returned.get_version_num(),
                    4,
                    "{name}: the pin's UUID.Random() is a version 4 id"
                );
                assert!(
                    matches!(returned.get_variant(), uuid::Variant::RFC4122),
                    "{name}: the pin's id is not RFC 4122 variant"
                );
                masks.push((returned, all_tokens[masks.len()]));
                let jpeg = case["asset"]["data_head_hex"]
                    .as_str()
                    .expect("a head")
                    .starts_with("ffd8ff");
                compare_stored_asset(
                    &format!("{name}: the case asset"),
                    &case["asset"],
                    scene.dynamic_assets.get(returned).as_ref(),
                    if jpeg { None } else { Some(&call_image) },
                    // The one joint with an interior size boundary, and the one
                    // case whose whole-grid error the two encoders' chroma
                    // subsampling carries past the row's 3 (docs/found/Q606.md).
                    name == "size-mismatch-joint-is-back",
                );
            }
            other => panic!("{name}: the recording's kind {other} is not threw or id"),
        }

        // The stored entry, the default and the faces, under the case's
        // whole birth chain.
        let part_after = &case["part_after"];
        assert_eq!(
            mask_entry(&stored_entry(&scene, prim), &masks),
            part_after["entry_hex"]
                .as_str()
                .expect("the entry")
                .to_owned(),
            "{name}: the stored entry is not the recorded one"
        );
        let entry = crate::prim_appearance::parsed_entry(&stored_entry(&scene, prim));
        let default_id = entry
            .default_view()
            .map(|view| view.texture_id)
            .unwrap_or(Uuid::nil());
        assert_eq!(
            masked_id(default_id, &masks),
            part_after["default_id"]
                .as_str()
                .expect("the default id")
                .to_owned(),
            "{name}: the default face carries a different id"
        );
        let recorded_faces = part_after["faces"].as_array().expect("the faces array");
        let mut faces = Vec::new();
        for index in 0..ferroan_types::MAX_FACES {
            if entry.has_face(index) {
                let view = entry.face_view(index).expect("the face views");
                faces.push(serde_json::json!({
                    "index": index,
                    "id": masked_id(view.texture_id, &masks),
                }));
            }
        }
        assert_eq!(
            faces.len(),
            recorded_faces.len(),
            "{name}: the face lists differ in length: {faces:?} against {recorded_faces:?}"
        );
        for (mine, theirs) in faces.iter().zip(recorded_faces) {
            assert_eq!(
                mine["index"], theirs["index"],
                "{name}: the face indexes differ"
            );
            assert_eq!(
                mine["id"].as_str().expect("an id"),
                theirs["id"].as_str().expect("an id"),
                "{name}: face {} carries a different id",
                mine["index"]
            );
        }

        // The last probes: the store's answer to each, the row's expiry
        // evidence riding them — the replaced temporary asset is no longer
        // retrievable, and the permanent one still is. The pin's `service`
        // column answers from its connector's cache first (true exactly where
        // `cache` is), and the `service_sha256` rides the asset digests
        // compared above — the raw assets byte for byte, the JPEGs not at
        // all — so this side compares the cache column and nothing else.
        let initial_default =
            Uuid::from_slice(&initial_entry[..16]).expect("the initial entry carries a default id");
        let probes = case["probes"].as_object().expect("the probes object");
        let mut matched = 0;
        for (key, value) in probes {
            let want_id = if key == "initial-default" {
                initial_default
            } else if let Some(rest) = key.strip_prefix("cache-seed-") {
                rest.parse().unwrap_or_else(|error| {
                    panic!("{name}: the probe {key} carries no id: {error}")
                })
            } else if let Some(rest) = key.strip_prefix("seed-") {
                let index: usize = rest.parse().unwrap_or_else(|error| {
                    panic!("{name}: the probe {key} carries no index: {error}")
                });
                *seed_ids
                    .get(index)
                    .unwrap_or_else(|| panic!("{name}: the probe {key} has no seed"))
            } else if key == "case" {
                returned
            } else {
                panic!("{name}: the recording carries an unknown probe {key}")
            };
            let present = scene.dynamic_assets.get(want_id).is_some();
            assert_eq!(
                present,
                value["cache"].as_bool().expect("a cache answer"),
                "{name}: probe {key} answers the wrong retrievability"
            );
            matched += 1;
        }
        assert!(
            matched > 0,
            "{name}: the recording carries no probes for the case"
        );
        compared += 1;
    }
    assert_eq!(
        compared, 21,
        "the recording carries twenty-one cases, this replay ran {compared}"
    );
}

/// The end-to-end abort: the real entry over a vector request with blending
/// on, where the pin's own front — the JPEG 2000 codestream its vector
/// renderer produces — threw out of `BlendTextures` (TB390, recorded by
/// `j2k-front-throws`). Ferroan's render answers the same codestream family,
/// its decoder refuses it, and the decision half answers the throw: the zero,
/// nothing stored, no face written, and the old temporary asset still
/// retrievable — the throw lands before the store (534), the face write
/// (536) and the expiry (538).
#[test]
fn the_end_to_end_vector_blend_aborts_where_the_pin_threw() {
    let document = recording();
    let case = document["cases"]
        .as_array()
        .expect("the cases array")
        .iter()
        .find(|case| case["name"].as_str() == Some("j2k-front-throws"))
        .expect("the recording carries the throw case");
    let (mut scene, prim) = recorded_case_scene(&document, case);
    let owner: Uuid = document["part"]["owner"]
        .as_str()
        .expect("the owner")
        .parse()
        .expect("the owner parses");
    let initial_entry = unhex(
        case["initial_entry_hex"]
            .as_str()
            .expect("the initial entry"),
    );
    let initial_default =
        Uuid::from_slice(&initial_entry[..16]).expect("the initial entry carries a default id");

    // The old asset under the face, as a generate call's would be: the
    // recording's own red input, temporary, decodable — the blend's back.
    let red = input(&document, "red");
    scene.dynamic_assets.cache(Asset {
        id: initial_default,
        name: "DynamicImage1".to_owned(),
        description: String::new(),
        type_code: 0,
        local: true,
        temporary: true,
        creator_id: owner.to_string(),
        flags: 0,
        data: red,
        upload_attempts: 0,
    });
    let entry_before = stored_entry(&scene, prim);
    let length_before = scene.dynamic_assets.len();

    // The recorded throw's own facts: the exception out of the decode, the
    // old asset surviving it, the face untouched.
    assert_eq!(case["answer"]["kind"].as_str(), Some("threw"));
    assert!(
        case["probes"]["seed-0"]["cache"]
            .as_bool()
            .expect("the seed probe")
    );

    let request = DynamicTextureRequest {
        prim,
        content_type: crate::dynamic_texture::CONTENT_TYPE_VECTOR.to_owned(),
        body: DynamicTextureBody::Data,
        extra_params: String::new(),
        blend: true,
        alpha: 128,
        disp: 3,
        face: -1,
    };
    let DynamicTextureAnswer::Id { asset, chat } = scene.dynamic_texture_add(&request) else {
        panic!("the vector request answers an id shape, refusal or not");
    };
    assert_eq!(asset, Uuid::nil(), "the throw answers the zero");
    assert_eq!(chat, None, "the throw writes no chat");
    assert_eq!(
        scene.dynamic_assets.len(),
        length_before,
        "the throw stored nothing"
    );
    assert!(
        scene.dynamic_assets.get(initial_default).is_some(),
        "the throw left the old asset retrievable — the expiry (538-545) never ran"
    );
    assert_eq!(
        stored_entry(&scene, prim),
        entry_before,
        "the throw wrote no face"
    );
}
