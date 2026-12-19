// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

//! The replay of `fixtures/load-image-url/record.json`, the recording
//! `cargo xtask load-image-url generate` makes from the compiled pin's Skia.
//!
//! Every comparison here is against bytes the pin produced, and none is against
//! this crate's own encoder read back through this crate's own decoder. Three
//! of them are exact rather than within a tolerance, which is a stronger result
//! than [section 5 item 1](../../../../docs/plans/PHASE5-REGION-FEATURES.md)
//! asks for and the reason it is worth stating what each one proves:
//!
//! * `the_decode_is_the_pins_own_decode_of_the_same_body` compares this side's
//!   `draw::decode` of a committed input, converted into the layout the pin's
//!   `SKImage` holds, against the SHA-256 the pin's own decode recorded. That
//!   is the `SKImage.FromEncodedData` at 214, and it is the comparison
//!   `draw::image`'s format test does not make, because that test records what
//!   the vector module's call answered and not what this module's does.
//! * `the_pre_encode_bitmap_is_the_bytes_the_pin_drew` compares the resampled
//!   bitmap against the pin's `SKSurface` snapshot at 253–261, in Skia's own
//!   `Bgra8888`/`Premul` layout, byte for byte. Section 5 item 1 allows two per
//!   channel here; the measurement is zero on every one of the twenty-two
//!   cases, including a 102× upscale and both extreme aspect ratios, which is
//!   what settles `SKSamplingOptions.Default` as nearest-neighbour on this path
//!   rather than as a filter this side approximates.
//! * `the_pin_and_ferroan_jpegs_decode_within_the_metric` is the one comparison
//!   that is not exact, because the compressed bytes are not required to match.
//!   Both assets — the pin's committed JPEG and this side's encode of the same
//!   bitmap — go through **one** decoder, and the mean absolute error per
//!   channel has to be at most 3.
//!
//! The recording's header is checked before any of it is believed, the way
//! `draw::recordings::fixture` checks its own: the oracle task is not part of
//! `cargo xtask check`, so a fixture nobody had regenerated from the pin would
//! otherwise keep every test here passing.

use std::path::Path;

use base64::Engine as _;

use sha2::{Digest, Sha256};

use super::{
    FETCHED_BYTES, Failure, JPEG_QUALITY, Outcome, URL_BYTES, encode_jpeg, fetch, from_body,
    ladder, premultiplied_bgra, resize,
};
use crate::draw::{decode, recordings::pinned_revision};

/// The limit id the body bound reports, spelled out so these tests and the
/// catalog cannot drift apart unnoticed.
const BODY_LIMIT: &str = "modules.url-image-fetched-bytes";

/// The limit id the URL bound reports, the same one `draw::image` reports for
/// the same 8 KiB.
const URL_LIMIT: &str = "modules.image-url-bytes";

/// The serial guard for the two probes of [`BODY_LIMIT`], which are this
/// module's own: one body of exactly the bound, which must not report, and one
/// byte past it, which must. `ferroan_diag`'s counter is process-global and
/// carries no route, so each probe's `before + 1` and `before + 0` are exact
/// only while the two do not overlap — the pattern
/// `crate::serialise_url_byte_probes` documents for the URL id, taken here
/// inside one module because both probes are here.
static BODY_SERIAL: std::sync::Mutex<()> = std::sync::Mutex::new(());

fn serialise_body_probes() -> std::sync::MutexGuard<'static, ()> {
    // Recover one a panic in the test that held it left poisoned, so a failing
    // assertion cannot wedge the other.
    match BODY_SERIAL.lock() {
        Ok(guard) => guard,
        Err(poisoned) => poisoned.into_inner(),
    }
}

/// One decoder, the JPEG the pin's own asset and this side's encode both go
/// through.
fn decode_jpeg(bytes: &[u8]) -> image::RgbaImage {
    image::ImageReader::new(std::io::Cursor::new(bytes))
        .with_guessed_format()
        .expect("the bytes can be sniffed")
        .decode()
        .expect("the one decoder reads both assets")
        .to_rgba8()
}

const FIXTURE: &str = include_str!("../../../../fixtures/load-image-url/record.json");
const FIXTURE_DIR: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../../fixtures/load-image-url");

/// The recording, with its header checked before any of it is believed.
fn fixture() -> serde_json::Value {
    let value: serde_json::Value = serde_json::from_str(FIXTURE)
        .expect("fixtures/load-image-url/record.json is not the recording");
    let pin = value["pin"]
        .as_str()
        .expect("the recording names no pin it was recorded at");
    assert_eq!(
        pin,
        pinned_revision(),
        "the recording was made at {pin}, and docs/REFERENCES.md does not pin that for \
         OpenSim-Tranquillity; regenerate it with `cargo xtask load-image-url generate`"
    );
    let sources = value["sources"]
        .as_array()
        .expect("the recording names no sources");
    let want = "Source/OpenSim.Region.CoreModules/Scripting/LoadImageURL/LoadImageURLModule.cs";
    assert!(
        sources.iter().any(|source| source.as_str() == Some(want)),
        "the recording does not name {want} among {sources:?}, so it is not this module's"
    );
    // The Skia the pin resolves to is the one the recording was made against; a
    // different native asset resamples differently and every digest below would
    // be somebody else's.
    assert_eq!(
        value["skia"]["managed"].as_str(),
        Some("4.157.0"),
        "the recording's SkiaSharp is not the version the pin's \
         OpenSim.Region.CoreModules.csproj resolves to"
    );
    assert_eq!(
        value["skia"]["native"].as_str(),
        Some("4.157.0"),
        "the recording's native Skia asset is not the version the pin resolves to"
    );
    value
}

fn fixture_root() -> &'static Path {
    Path::new(FIXTURE_DIR)
}

fn read(fixture_relative: &str) -> Vec<u8> {
    std::fs::read(fixture_root().join(fixture_relative))
        .unwrap_or_else(|error| panic!("cannot read {fixture_relative}: {error}"))
}

fn hex(bytes: &[u8]) -> String {
    let mut out = String::with_capacity(bytes.len() * 2);
    for byte in bytes {
        out.push_str(&format!("{byte:02x}"));
    }
    out
}

fn sha256(bytes: &[u8]) -> String {
    hex(&Sha256::digest(bytes))
}

fn number(value: &serde_json::Value, key: &str) -> u32 {
    value[key]
        .as_u64()
        .expect("a number where the recording holds one") as u32
}

/// The decoded source and the resampled bitmap in the layout the pin's surface
/// holds, which is what the recording's two `raw_sha256` fields cover.
fn skia_layout(rgba: &[u8]) -> Vec<u8> {
    premultiplied_bgra(rgba).expect("four bytes to a pixel")
}

#[test]
fn the_recording_holds_the_pin_and_the_source_this_module_ports() {
    let value = fixture();
    let inputs = value["inputs"]
        .as_array()
        .expect("the recording holds inputs");
    let cases = value["cases"]
        .as_array()
        .expect("the recording holds cases");
    assert_eq!(
        inputs.len(),
        cases.len(),
        "the recording's two arrays are not the same length"
    );
    assert!(
        inputs.len() >= 20,
        "the recording shrank to {} cases",
        inputs.len()
    );
    // Ordinal file-name order, as the recording's `layout` states, so the two
    // arrays can be walked together.
    let mut names: Vec<&str> = inputs
        .iter()
        .map(|input| input["name"].as_str().expect("a named input"))
        .collect();
    let sorted = names.clone();
    names.sort_unstable();
    assert_eq!(
        names, sorted,
        "the inputs are not in ordinal file-name order"
    );
    for (index, (input, case)) in inputs.iter().zip(cases).enumerate() {
        assert_eq!(
            input["name"].as_str(),
            case["input"].as_str(),
            "case {index} does not name the input beside it"
        );
        assert_eq!(
            case["source"]["width"].as_u64(),
            Some(input["width"].as_u64().expect("a source width")),
            "case {}'s source is not its input's size",
            input["name"].as_str().expect("a name")
        );
    }
}

#[test]
fn every_committed_input_is_the_body_the_recording_hashes() {
    let value = fixture();
    for input in value["inputs"].as_array().expect("inputs") {
        let name = input["name"].as_str().expect("a name");
        let file = input["file"].as_str().expect("a file");
        let bytes = read(file);
        assert_eq!(
            sha256(&bytes),
            input["sha256"].as_str().expect("a digest"),
            "{name}: the committed input is not the body the recording hashed"
        );
        let decoded = decode(&bytes)
            .unwrap_or_else(|error| panic!("{name}: the committed input does not decode: {error}"));
        assert_eq!(
            (decoded.width(), decoded.height()),
            (number(input, "width"), number(input, "height")),
            "{name}: the header's size is not the size the recording holds"
        );
    }
}

#[test]
fn the_decode_is_the_pins_own_decode_of_the_same_body() {
    // 214: `SKImage.FromEncodedData(content)`, over the stream the pin's
    // `ReadAsStreamAsync` at 209 would have handed it.
    let value = fixture();
    for input in value["inputs"].as_array().expect("inputs") {
        let name = input["name"].as_str().expect("a name");
        let bytes = read(input["file"].as_str().expect("a file"));
        let decoded = decode(&bytes).unwrap_or_else(|error| {
            panic!("{name}: this side could not decode the input: {error}")
        });
        assert_eq!(
            (decoded.width(), decoded.height()),
            (number(input, "width"), number(input, "height")),
            "{name}: the two sides decoded different sizes"
        );
        assert_eq!(
            sha256(&skia_layout(decoded.data())),
            input["decoded"]["raw_sha256"]
                .as_str()
                .expect("the recording holds the pin's decode digest"),
            "{name}: this side's decode is not the pin's decode of the same body"
        );
    }
}

#[test]
fn the_rust_ladder_takes_the_rung_the_recording_holds() {
    // 218-247, over the twenty-two committed inputs: every rung, both
    // no-resize boundaries, and the `&&` predicate's two fall-throughs.
    //
    // This is the one comparison in this file that is not a measurement of the
    // pin's raster stack. The six ladder comparisons are integer arithmetic over
    // two dimensions with nothing for Skia to answer, so no call can measure
    // them: `tools/load-image-url-oracle/Program.cs` reproduces them clause for
    // clause in its own `Ladder`, with the pin's line ranges as comments, and
    // the recording's rungs are what that transcription returned. What this test
    // proves is that Rust's `ladder` and the oracle's agree on all 22 inputs and
    // that 249's predicate follows from them — not that the rung is the pin's.
    // That the transcription is faithful is a reading, recorded in
    // docs/found/Q605.md: each of the six `if`s was compared against
    // `LoadImageURLModule.cs` 218-247 at Pin10, bounds 64/128/256/512/1024 with
    // `&&` between the two edges, rungs 32/64/128/256/512/1024 and the
    // fall-through to 1024. Nothing downstream supplies an independent check on
    // it — the surface is created at the rung the transcription chose, so a
    // wrong rung is measured consistently wrong — and that is why the reading is
    // the evidence and the test is not.
    let value = fixture();
    let mut resized = 0usize;
    let mut not_resized = 0usize;
    for case in value["cases"].as_array().expect("cases") {
        let name = case["name"].as_str().expect("a name");
        let (width, height) = (
            number(&case["source"], "width"),
            number(&case["source"], "height"),
        );
        let want = (
            number(&case["ladder"], "width"),
            number(&case["ladder"], "height"),
        );
        assert_eq!(
            ladder(width, height),
            want,
            "{name}: {width}x{height} took a different rung than the recording's"
        );
        assert_eq!(
            case["resized"].as_bool().expect("a resized flag"),
            want != (width, height),
            "{name}: 249's test and the recording disagree about whether the resize ran"
        );
        if want == (width, height) {
            not_resized += 1;
        } else {
            resized += 1;
        }
    }
    // Both arms have to be in the recording, or the no-resize encode at 268-272
    // is untested and a port that always resizes would pass.
    assert!(resized >= 15, "only {resized} cases resized");
    assert!(
        not_resized >= 4,
        "only {not_resized} cases took the no-resize arm"
    );
}

#[test]
fn the_pre_encode_bitmap_is_the_bytes_the_pin_drew() {
    // 252-261: the surface, the two rectangles and `SKSamplingOptions.Default`.
    let value = fixture();
    let cases = value["cases"].as_array().expect("cases");
    let inputs = value["inputs"].as_array().expect("inputs");
    for (case, input) in cases.iter().zip(inputs) {
        let name = case["name"].as_str().expect("a name");
        let bytes = read(input["file"].as_str().expect("a file"));
        let decoded = decode(&bytes).expect("the input decodes");
        let (width, height) = ladder(decoded.width(), decoded.height());
        let (want_w, want_h) = (
            number(&case["snapshot"], "width"),
            number(&case["snapshot"], "height"),
        );
        assert_eq!(
            (width, height),
            (want_w, want_h),
            "{name}: the snapshot's size"
        );
        let pixels = resize(&decoded, width, height).expect("the resample runs");
        assert_eq!(
            sha256(&skia_layout(&pixels)),
            case["snapshot"]["raw_sha256"]
                .as_str()
                .expect("the recording holds the pin's bitmap digest"),
            "{name}: the pre-encode bitmap is not the one the pin drew"
        );
        // The row bytes the recording names are the ones this side's buffer
        // holds, unpadded: a padded surface would put the digest over bytes this
        // side never produces.
        assert!(
            !case["snapshot"]["padded"].as_bool().expect("a padded flag"),
            "{name}: the pin's surface padded its rows, so the digest covers bytes \
             this side does not hold"
        );
    }
}

#[test]
fn the_transparent_case_holds_the_pixels_the_pin_held() {
    // The one case whose input decoded with an alpha type other than Opaque, and
    // the only one the recording carries the rows for. The digest above already
    // proves it; this compares the bytes so a layout mistake — a channel order,
    // a row order, a premultiply that rounds the other way — fails on a value
    // and not only on a hash.
    let value = fixture();
    let cases = value["cases"].as_array().expect("cases");
    let inputs = value["inputs"].as_array().expect("inputs");
    let mut held = 0usize;
    for (case, input) in cases.iter().zip(inputs) {
        let Some(rows) = case["snapshot"]["rows_base64"].as_str() else {
            continue;
        };
        held += 1;
        assert!(
            !input["opaque"].as_bool().expect("an opaque flag"),
            "{}: the recording carries rows for an opaque input",
            case["name"].as_str().expect("a name")
        );
        let want = base64::engine::general_purpose::STANDARD
            .decode(rows)
            .expect("the recorded rows are base64");
        let bytes = read(input["file"].as_str().expect("a file"));
        let decoded = decode(&bytes).expect("the input decodes");
        let (width, height) = ladder(decoded.width(), decoded.height());
        let pixels = resize(&decoded, width, height).expect("the resample runs");
        assert_eq!(
            skia_layout(&pixels),
            want,
            "{}: the pixels are not the pin's, byte for byte",
            case["name"].as_str().expect("a name")
        );
        // And the alpha is not 255 everywhere, or the premultiply this side
        // depends on would be untested by the case that carries the rows.
        assert!(
            pixels.chunks(4).any(|pixel| pixel[3] != 255),
            "{}: the recorded case carries no transparent pixel",
            case["name"].as_str().expect("a name")
        );
    }
    assert_eq!(
        held, 1,
        "the recording carries rows for {held} cases, not one"
    );
}

#[test]
fn the_committed_pin_jpegs_are_the_bytes_the_recording_hashes() {
    // The MAE comparison below is only against the pin's asset if the file on
    // disk is the one the recording vouches for.
    let value = fixture();
    let mut committed = 0usize;
    for case in value["cases"].as_array().expect("cases") {
        let stored = &case["stored"];
        let Some(file) = stored["committed"].as_str() else {
            assert!(
                stored["sha256"].as_str().is_some(),
                "{}: a case with no committed file still has to name the digest",
                case["name"].as_str().expect("a name")
            );
            continue;
        };
        committed += 1;
        let bytes = read(file);
        assert_eq!(
            stored["bytes"].as_u64(),
            Some(bytes.len() as u64),
            "{}: the committed file's length is not the pin's",
            case["name"].as_str().expect("a name")
        );
        assert_eq!(
            sha256(&bytes),
            stored["sha256"].as_str().expect("a digest"),
            "{}: the committed file is not the JPEG the pin stored",
            case["name"].as_str().expect("a name")
        );
        assert_eq!(
            stored["committed_matches"].as_bool(),
            Some(true),
            "{}: the oracle did not reproduce the committed file",
            case["name"].as_str().expect("a name")
        );
    }
    assert!(committed >= 10, "only {committed} committed pin JPEGs");
}

/// One decoder, both assets: the mean absolute error per channel over RGB, the
/// metric section 5 item 1 names.
fn mean_absolute_error(pin: &[u8], ferroan: &[u8]) -> (f64, i32) {
    let left = decode_jpeg(pin);
    let right = decode_jpeg(ferroan);
    assert_eq!(
        (left.width(), left.height()),
        (right.width(), right.height()),
        "the two assets decoded to different sizes"
    );
    let mut sum = 0f64;
    let mut count = 0f64;
    let mut worst = 0i32;
    for (a, b) in left.pixels().zip(right.pixels()) {
        for channel in 0..3 {
            let delta = (a.0[channel] as f64) - (b.0[channel] as f64);
            sum += delta.abs();
            count += 1.0;
            worst = worst.max(delta.abs() as i32);
        }
    }
    (sum / count.max(1.0), worst)
}

#[test]
fn the_pin_and_ferroan_jpegs_decode_within_the_metric() {
    // 263 and 270 at quality 100, compared the way section 5 item 1 compares
    // them: both assets decoded with one decoder, at most 3 per channel. The
    // compressed bytes are not required to match and do not.
    let value = fixture();
    let cases = value["cases"].as_array().expect("cases");
    let inputs = value["inputs"].as_array().expect("inputs");
    let mut measured = 0usize;
    let mut worst_total = 0f64;
    let mut worst_name = String::new();
    for (case, input) in cases.iter().zip(inputs) {
        let Some(file) = case["stored"]["committed"].as_str() else {
            continue;
        };
        let name = case["name"].as_str().expect("a name");
        let bytes = read(input["file"].as_str().expect("a file"));
        let decoded = decode(&bytes).expect("the input decodes");
        let (width, height) = ladder(decoded.width(), decoded.height());
        let pixels = if number(&case["snapshot"], "width") != decoded.width()
            || number(&case["snapshot"], "height") != decoded.height()
        {
            resize(&decoded, width, height).expect("the resample runs")
        } else {
            decoded.data().to_vec()
        };
        let mine = encode_jpeg(&pixels, width, height).expect("the encode runs");
        let pin = read(file);
        let (mean, worst) = mean_absolute_error(&pin, &mine);
        // Printed so the figures the found doc and the README quote can be
        // re-read from a run rather than carried from the session that measured
        // them: `-- --nocapture` gives the whole distribution and both lengths.
        println!(
            "{name}: {mean:.3} per channel apart, worst single channel {worst:.3}; \
             this side stores {} bytes and the pin's {}",
            mine.len(),
            pin.len()
        );
        measured += 1;
        assert!(
            mean <= 3.0,
            "{name}: the two assets decode {mean:.3} per channel apart, past section 5 \
             item 1's 3 (worst single channel {worst})"
        );
        if mean > worst_total {
            worst_total = mean;
            worst_name = name.to_owned();
        }
    }
    assert!(measured >= 10, "only {measured} assets were compared");
    println!(
        "the worst of the {measured} committed assets decodes {worst_total:.3} per channel \
         from the pin's ({worst_name}), against section 5 item 1's 3"
    );
    // The metric has to be reachable and not vacuous: a recording whose every
    // case decoded to zero would pass the assertion above without proving
    // anything, and one whose worst is past the budget would fail it.
    assert!(
        worst_total > 0.0,
        "every case decoded identically, so the comparison proves nothing"
    );
    assert!(
        worst_total < 3.0,
        "the worst case, {worst_name}, is {worst_total} per channel"
    );
}

#[test]
fn the_quality_is_the_pins_and_a_lower_one_widens_the_metric() {
    // The mutation this exists for: 263 and 270 name 100, and a port that
    // encoded at a lower quality would still decode inside the budget on some
    // cases. It has to be measurably worse here, or the constant is not wired.
    let value = fixture();
    let cases = value["cases"].as_array().expect("cases");
    let inputs = value["inputs"].as_array().expect("inputs");
    assert_eq!(JPEG_QUALITY, 100, "263 and 270 name quality 100");
    let mut widened = 0usize;
    for (case, input) in cases.iter().zip(inputs) {
        if case["stored"]["committed"].as_str().is_none() {
            continue;
        }
        let name = case["name"].as_str().expect("a name");
        let bytes = read(input["file"].as_str().expect("a file"));
        let decoded = decode(&bytes).expect("the input decodes");
        let (width, height) = ladder(decoded.width(), decoded.height());
        let pixels = if number(&case["snapshot"], "width") != decoded.width()
            || number(&case["snapshot"], "height") != decoded.height()
        {
            resize(&decoded, width, height).expect("the resample runs")
        } else {
            decoded.data().to_vec()
        };
        let pin = &read(case["stored"]["committed"].as_str().expect("a file"));
        let at = |quality: u8| -> f64 {
            let mut out = Vec::new();
            image::codecs::jpeg::JpegEncoder::new_with_quality(&mut out, quality)
                .encode(
                    &rgb_of(&pixels),
                    width,
                    height,
                    image::ExtendedColorType::Rgb8,
                )
                .expect("the encoder runs");
            mean_absolute_error(pin, &out).0
        };
        let hundred = at(JPEG_QUALITY);
        let half = at(50);
        assert!(
            half > hundred,
            "{name}: quality 50 is not worse than quality 100 ({half:.3} against \
             {hundred:.3}), so the quality the encode uses is not the one 263 names"
        );
        if half - hundred > 0.5 {
            widened += 1;
        }
    }
    assert!(
        widened >= 5,
        "only {widened} of the committed cases widen past half a per-channel point at \
         quality 50, so the metric would not tell a wrong quality from the pin's"
    );
}

/// The straight-alpha rows as the RGB the encoder takes, without this module's
/// premultiply, so the two encode paths can be told apart.
fn rgb_of(rgba: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(rgba.len() / 4 * 3);
    for pixel in rgba.chunks(4) {
        out.extend_from_slice(&pixel[0..3]);
    }
    out
}

#[test]
fn a_straight_alpha_encode_is_not_the_pins_for_a_transparent_source() {
    // The mutation this exists for: dropping the alpha without premultiplying
    // first. For an opaque source the two agree, which is twenty-one of the
    // twenty-two cases; for `alpha63` the pin's stored colour is the
    // premultiplied one and the straight reading is far past the budget.
    let value = fixture();
    let cases = value["cases"].as_array().expect("cases");
    let inputs = value["inputs"].as_array().expect("inputs");
    let mut found = false;
    for (case, input) in cases.iter().zip(inputs) {
        if case["stored"]["committed"].as_str().is_none()
            || input["opaque"].as_bool().expect("an opaque flag")
        {
            continue;
        }
        found = true;
        let name = case["name"].as_str().expect("a name");
        let bytes = read(input["file"].as_str().expect("a file"));
        let decoded = decode(&bytes).expect("the input decodes");
        let (width, height) = ladder(decoded.width(), decoded.height());
        let pixels = resize(&decoded, width, height).expect("the resample runs");
        let pin = &read(case["stored"]["committed"].as_str().expect("a file"));
        let premultiplied = encode_jpeg(&pixels, width, height).expect("the encode runs");
        // The same encoder over the straight rows, alpha dropped.
        let mut straight = Vec::new();
        image::codecs::jpeg::JpegEncoder::new_with_quality(&mut straight, JPEG_QUALITY)
            .encode(
                &rgb_of(&pixels),
                width,
                height,
                image::ExtendedColorType::Rgb8,
            )
            .expect("the encoder runs");
        let good = mean_absolute_error(pin, &premultiplied).0;
        let bad = mean_absolute_error(pin, &straight).0;
        // Printed for the same reason as the metric test's: the two figures the
        // module document and the README quote are a run's output, not a memory.
        println!(
            "{name}: the premultiplied encode decodes {good:.3} from the pin's and the \
             straight-alpha encode {bad:.3}, against section 5 item 1's budget of 3"
        );
        assert!(
            good <= 3.0,
            "{name}: the premultiplied encode is {good:.3}, past the budget"
        );
        assert!(
            bad > 3.0,
            "{name}: the straight-alpha encode decodes {bad:.3} from the pin's, inside \
             the budget, so this case does not tell the two encodes apart"
        );
    }
    assert!(
        found,
        "the recording holds no transparent case with a committed JPEG"
    );
}

#[test]
fn a_filter_resample_is_not_the_bitmap_the_pin_drew() {
    // The mutation this exists for: a bilinear or an area resample in place of
    // 258's nearest. Section 5 item 1 allows two per channel, so the check has
    // to be that a filter is *past* that on at least one case, or the exactness
    // claim above would be unfalsifiable.
    let value = fixture();
    let cases = value["cases"].as_array().expect("cases");
    let inputs = value["inputs"].as_array().expect("inputs");
    let mut past = 0usize;
    for (case, input) in cases.iter().zip(inputs) {
        let name = case["name"].as_str().expect("a name");
        let bytes = read(input["file"].as_str().expect("a file"));
        let decoded = decode(&bytes).expect("the input decodes");
        let (width, height) = ladder(decoded.width(), decoded.height());
        if (width, height) == (decoded.width(), decoded.height()) {
            continue;
        }
        let nearest = resize(&decoded, width, height).expect("the resample runs");
        let bilinear = bilinear_probe(
            decoded.data(),
            decoded.width(),
            decoded.height(),
            width,
            height,
        );
        let area = area_probe(
            decoded.data(),
            decoded.width(),
            decoded.height(),
            width,
            height,
        );
        let want = skia_layout(&nearest);
        let for_bilinear = worst_channel(&skia_layout(&bilinear), &want);
        let for_area = worst_channel(&skia_layout(&area), &want);
        // Printed for the same reason as the other two: the "up to 127" and
        // "up to 255" the found doc and the README quote are a run's output.
        println!("{name}: bilinear {for_bilinear} and area {for_area} per channel");
        assert!(
            for_bilinear > 2 || for_area > 2,
            "{name}: a filter resample lands inside two per channel, so the recording \
             would not tell nearest from a filter"
        );
        if for_bilinear > 2 || for_area > 2 {
            past += 1;
        }
    }
    assert!(
        past >= 10,
        "only {past} cases put a filter past two per channel"
    );
}

fn worst_channel(got: &[u8], want: &[u8]) -> i32 {
    got.chunks(4)
        .zip(want.chunks(4))
        .flat_map(|(a, b)| (0..4).map(move |c| (a[c] as i32 - b[c] as i32).abs()))
        .max()
        .unwrap_or(0)
}

/// Centre-sampled bilinear, the resample a plausible port would have written.
fn bilinear_probe(src: &[u8], sw: u32, sh: u32, dw: u32, dh: u32) -> Vec<u8> {
    let mut out = vec![0u8; (dw * dh * 4) as usize];
    let fx = f64::from(sw) / f64::from(dw);
    let fy = f64::from(sh) / f64::from(dh);
    for y in 0..dh {
        let gy = (((f64::from(y) + 0.5) * fy - 0.5).clamp(0.0, f64::from(sh - 1))) as f32;
        let y0 = gy.floor() as u32;
        let y1 = (y0 + 1).min(sh - 1);
        let wy = gy - y0 as f32;
        for x in 0..dw {
            let gx = (((f64::from(x) + 0.5) * fx - 0.5).clamp(0.0, f64::from(sw - 1))) as f32;
            let x0 = gx.floor() as u32;
            let x1 = (x0 + 1).min(sw - 1);
            let wx = gx - x0 as f32;
            let o = ((y * dw + x) * 4) as usize;
            for c in 0..4usize {
                let p = |yy: u32, xx: u32| {
                    let at = ((yy * sw + xx) * 4) as usize;
                    src[at + c] as f32
                };
                let top = p(y0, x0) * (1.0 - wx) + p(y0, x1) * wx;
                let bot = p(y1, x0) * (1.0 - wx) + p(y1, x1) * wx;
                out[o + c] = (top * (1.0 - wy) + bot * wy).round().min(255.0) as u8;
            }
        }
    }
    out
}

/// Area average over the source footprint, the other resample a plausible port
/// would have written.
fn area_probe(src: &[u8], sw: u32, sh: u32, dw: u32, dh: u32) -> Vec<u8> {
    let mut out = vec![0u8; (dw * dh * 4) as usize];
    let fx = f64::from(sw) / f64::from(dw);
    let fy = f64::from(sh) / f64::from(dh);
    for y in 0..dh {
        let y0 = (f64::from(y) * fy).floor();
        let y1 = (f64::from(y + 1) * fy).ceil();
        for x in 0..dw {
            let x0 = (f64::from(x) * fx).floor();
            let x1 = (f64::from(x + 1) * fx).ceil();
            let o = ((y * dw + x) * 4) as usize;
            let mut acc = [0f64; 4];
            let mut weight = 0f64;
            for sy in y0 as u32..(y1 as u32).min(sh) {
                let wy = ((y1 - y0).min(f64::from(sy) + 1.0) - y0.max(f64::from(sy))).max(0.0);
                for sx in x0 as u32..(x1 as u32).min(sw) {
                    let wx = ((x1 - x0).min(f64::from(sx) + 1.0) - x0.max(f64::from(sx))).max(0.0);
                    let w = wx * wy;
                    if w <= 0.0 {
                        continue;
                    }
                    weight += w;
                    let at = ((sy * sw + sx) * 4) as usize;
                    for c in 0..4usize {
                        acc[c] += src[at + c] as f64 * w;
                    }
                }
            }
            if weight > 0.0 {
                for c in 0..4usize {
                    out[o + c] = (acc[c] / weight).round().min(255.0) as u8;
                }
            }
        }
    }
    out
}

#[test]
fn the_body_bound_is_the_pins_absence_and_reports_its_own_id() {
    // `modules.url-image-fetched-bytes`. The pin caps nothing here: 209 hands
    // the response's stream to the decoder and Skia decodes incrementally, so
    // there is no pin answer to match and the bound is Ferroan's.
    let _serial = serialise_body_probes();
    let before = limit_hits(BODY_LIMIT);
    let body = vec![0u8; FETCHED_BYTES + 1];
    let outcome = fetch(
        "http://example.test/a.png",
        &mut filter(),
        0,
        &dns(),
        |_| Ok(std::io::Cursor::new(body.clone())),
    );
    let Outcome::Returned(fetched) = outcome else {
        panic!(
            "an over-long body is returned, not refused: the pin's ReturnData runs on every arm"
        );
    };
    assert_eq!(
        fetched.failure,
        Some(Failure::BodyTooLong {
            configured: FETCHED_BYTES,
            observed: FETCHED_BYTES + 1,
        })
    );
    assert!(fetched.data.is_empty(), "a refused body stores nothing");
    assert_eq!(
        limit_hits(BODY_LIMIT) - before,
        1,
        "the bound did not report itself"
    );
}

#[test]
fn a_body_of_exactly_the_bound_is_not_the_bound() {
    // The off-by-one the `Take(FETCHED_BYTES + 1)` comment rests on. The extra
    // byte is the whole of the witness: a body of exactly the bound must reach
    // the decoder and must not report, and a body one byte past it must. The
    // test above carries the second half; without this one, a bound of
    // `FETCHED_BYTES - 1` or a `Take` one byte short would still pass it.
    //
    // Sixteen MiB of zeros is not one of the six formats the pin's Skia decodes,
    // so the arm past the bound check is 215's and not a decode refusal.
    let _serial = serialise_body_probes();
    let before = limit_hits(BODY_LIMIT);
    let body = vec![0u8; FETCHED_BYTES];
    let outcome = fetch(
        "http://example.test/a.png",
        &mut filter(),
        0,
        &dns(),
        |_| Ok(std::io::Cursor::new(body.clone())),
    );
    let Outcome::Returned(fetched) = outcome else {
        panic!("a body at the bound is returned, not refused");
    };
    assert_ne!(
        fetched.failure,
        Some(Failure::BodyTooLong {
            configured: FETCHED_BYTES,
            observed: FETCHED_BYTES,
        }),
        "a body of exactly the bound was refused as past it"
    );
    assert_eq!(
        fetched.failure,
        Some(Failure::NotAnImage),
        "the body reached the decoder, which answered 215's null"
    );
    assert_eq!(
        limit_hits(BODY_LIMIT) - before,
        0,
        "a body at the bound reported the bound"
    );
}

#[test]
fn an_over_long_url_is_refused_before_the_filter_and_reports_its_own_id() {
    // `modules.image-url-bytes`, the id `draw::image` reports for the same
    // 8 KiB at `crates/ferroan-modules/src/draw/image.rs` 175-187. The pin
    // builds a `Uri` over any length at 171, so the bound is Ferroan's and so
    // is its answer: `Outcome::Refused`, because it runs before the filter and
    // has no `ReturnData` counterpart in the pin.
    //
    // Without this test the bound and the `refuse` call beside it can both be
    // deleted and every test here stays green, which is the gap the body bound's
    // own test does not cover.
    // The two probes of this id share a serial guard, because neither
    // `ferroan_diag` observable carries a route; see
    // `crate::serialise_url_byte_probes`.
    let _serial = crate::serialise_url_byte_probes();
    // The bound is over the whole URL string, so the length the test means is
    // the prefix's plus the filler's: `draw/image.rs` 726–744 builds the same
    // two URLs the same way and asserts their lengths.
    let prefix = "http://example.test/";
    let url = format!("{prefix}{}", "a".repeat(URL_BYTES + 1 - prefix.len()));
    assert_eq!(
        url.len(),
        URL_BYTES + 1,
        "the URL is one byte past the bound"
    );
    let before = limit_hits(URL_LIMIT);
    let mut opened = 0usize;
    let outcome = fetch(&url, &mut filter(), 0, &dns(), |_| {
        opened += 1;
        Ok(std::io::Cursor::new(Vec::new()))
    });
    assert_eq!(
        outcome,
        Outcome::Refused,
        "a URL past the bound is refused, not returned"
    );
    assert_eq!(
        opened, 0,
        "the transport was reached for a URL past the bound"
    );
    assert_eq!(
        limit_hits(URL_LIMIT) - before,
        1,
        "the bound did not report itself"
    );
    // A URL of exactly the bound is not refused by it, so the filter decides
    // and the transport is reached. `>` rather than `>=` at the bound is the
    // whole of what this half shows, and without it a bound of `URL_BYTES - 1`
    // would still pass the first half.
    let short = format!("{prefix}{}", "a".repeat(URL_BYTES - prefix.len()));
    assert_eq!(short.len(), URL_BYTES, "the URL is exactly at the bound");
    let mut reached = 0usize;
    let outcome = fetch(&short, &mut filter(), 0, &dns(), |_| {
        reached += 1;
        Ok(std::io::Cursor::new(Vec::new()))
    });
    assert_eq!(
        limit_hits(URL_LIMIT) - before,
        1,
        "a URL at the bound reported the bound"
    );
    assert_eq!(
        reached, 1,
        "a URL at the bound was refused by the bound rather than passed to the filter"
    );
    assert!(
        matches!(outcome, Outcome::Returned(_)),
        "an empty body that passed the filter is 215's arm and not a refusal"
    );
}

/// A filter with no disallow list, which is the pin's own default shape and
/// allows everything the resolver answers.
fn filter() -> ferroan_outbound::Filter {
    ferroan_outbound::Filter::new("", "", 30, 0, &ferroan_outbound::Dns::default())
        .expect("the pin's defaults build")
}

fn dns() -> ferroan_outbound::Dns {
    ferroan_outbound::Dns::default()
}

/// The counter's value for one limit id, summed over its actions.
fn limit_hits(id: &str) -> u64 {
    let prefix = format!("ferroan_limit_hits_total{{limit=\"{id}\"");
    ferroan_diag::metrics()
        .lines()
        .filter(|line| line.starts_with(&prefix))
        .filter_map(|line| line.rsplit(' ').next()?.parse::<u64>().ok())
        .sum()
}

#[test]
fn a_filter_refusal_fetches_nothing_and_returns_nothing() {
    // 172-173: the gate runs before the handler at 177 is built, so there is no
    // fetch and no `ReturnData`, and the updater stays registered.
    let dns = ferroan_outbound::Dns::default();
    let mut filter =
        ferroan_outbound::Filter::new("127.0.0.0/8", "", 30, 0, &dns).expect("the filter builds");
    let mut fetched = false;
    let outcome = fetch("http://127.0.0.1/a.png", &mut filter, 0, &dns, |_| {
        fetched = true;
        Ok(std::io::Cursor::new(Vec::new()))
    });
    assert_eq!(outcome, Outcome::Refused);
    assert!(!fetched, "a refused URL must never reach the transport");
}

#[test]
fn a_transport_failure_returns_the_empty_data_the_pin_returns() {
    // 204: a task that did not complete successfully falls through to 295 with
    // the empty array, and 298-301 calls `ReturnData` anyway.
    let outcome = fetch(
        "http://example.test/a.png",
        &mut filter(),
        0,
        &dns(),
        |_| {
            Err::<std::io::Cursor<Vec<u8>>, std::io::Error>(std::io::Error::new(
                std::io::ErrorKind::ConnectionRefused,
                "refused",
            ))
        },
    );
    let Outcome::Returned(fetched) = outcome else {
        panic!("a transport failure is returned, not refused");
    };
    assert_eq!(fetched.failure, Some(Failure::NoResponse));
    assert!(fetched.data.is_empty());
    assert_eq!((fetched.width, fetched.height), (0, 0));
}

// A reader that fails once open, for the arm the transport test above does not
// reach: `fetch` wraps it in the bound's `Take` and `read_to_end` answers `Err`,
// which is 209's `.Result` throwing into the catch at 290 as far as Ferroan can
// tell, and [`Failure::NoData`] covers that with 210's null stream — both pin
// paths end at 295-301 with the empty array and the zero size.
struct FailingStream;

impl std::io::Read for FailingStream {
    fn read(&mut self, _into: &mut [u8]) -> std::io::Result<usize> {
        Err(std::io::Error::new(
            std::io::ErrorKind::UnexpectedEof,
            "the stream broke before the body was complete",
        ))
    }
}

#[test]
fn a_stream_that_breaks_returns_the_empty_data_the_pin_returns() {
    // 210 and 284: the response carried no readable content, the pin warns
    // `[LOADIMAGEURLMODULE] No data returned` and 298-301 calls `ReturnData`
    // with the empty array anyway.
    //
    // The name stops at the data for the reason the test below gives: no test in
    // this repository asserts a log line, `log`'s logger being process-global.
    // What this test pins is the arm's own observable — the variant, the empty
    // data and the zero size — and that the failure is returned rather than
    // refused, so it goes red if the variant changes, if the read error is
    // propagated instead of answered, or if the `is_err` test is dropped and a
    // broken stream falls through to the decode.
    let outcome = fetch(
        "http://example.test/a.png",
        &mut filter(),
        0,
        &dns(),
        |_| Ok(FailingStream),
    );
    let Outcome::Returned(fetched) = outcome else {
        panic!("a broken stream is returned, not refused");
    };
    assert_eq!(fetched.failure, Some(Failure::NoData));
    assert!(fetched.data.is_empty());
    assert_eq!((fetched.width, fetched.height), (0, 0));
}

#[test]
fn a_body_that_is_not_an_image_answers_the_empty_data_and_the_zero_size() {
    // 215: `SKImage.FromEncodedData` answers null and the `if (image != null)`
    // simply does not run, so 199-200's empty array and zero size stand.
    //
    // The name stops at the data because nothing here observes a log line.
    // `log`'s logger is process-global and settable once, so a capture installed
    // by this test would race every other test in the binary and be torn down
    // under it, and the repository has no capture helper to install instead;
    // no test in it asserts a log line. The pin's 295 line is the caller's
    // anyway (`src/url_image.rs`'s module document), so the arm has no line of
    // the pin's left to assert.
    let fetched = from_body(b"this is not an image at all");
    assert_eq!(fetched.failure, Some(Failure::NotAnImage));
    assert!(fetched.data.is_empty());
    assert_eq!((fetched.width, fetched.height), (0, 0));
    assert!(!fetched.is_image());
}

#[test]
fn a_dimension_bound_refusal_answers_the_conversion_arm_with_the_empty_data_and_the_zero_size() {
    // 277-280's catch, driven through the one decode refusal that is not
    // `NotAnImage`: `decode`'s dimension bound past its 4096 edge answers
    // `ImageError::TooLarge` -- `modules.image-dimension` reporting its own id
    // inside `decode` -- and `from_body`'s `Err(_)` arm is the pin's
    // conversion-failed catch as far as the pin is concerned: 279's line
    // verbatim, and 199-200's empty array and zero size standing, because no
    // failure arm assigns either. This was the last of the five `Failure`
    // variants without a direct assertion, and the mutation this exists for is
    // the arm's Conversion return rerouted: the suite was green with it gone.
    //
    // The body is a committed input with its IHDR width patched one past the
    // bound and its CRC recomputed -- the technique
    // `a_patched_huge_dimension_is_reported_as_past_the_bound_in_every_format`
    // in `draw/image.rs` already carries. The pin caps nothing here and would
    // decode the 4097 px edge itself; the bound is Ferroan's documented
    // divergence, and what the arm owes the pin is the shape of the pin's
    // failure answer. The recording's largest committed axis is 2000 px, so no
    // recorded observable answers a bound refusal: what this pins is
    // Ferroan's reading of 277-280's catch, the same reading the `NotAnImage`
    // and transport arms pin, and the recorded form -- a body the pin's own
    // decode fails on -- stays the open question in `docs/found/Q605.md`.
    let mut body = read("inputs/alpha63.png");
    assert_eq!(
        &body[12..16],
        b"IHDR",
        "the committed input carries its IHDR"
    );
    // One past the bound: `MAX_EDGE` is 4096 (`draw/image.rs` 76) and the
    // module is private to `draw`, so the literal carries the value.
    body[16..20].copy_from_slice(&4097u32.to_be_bytes());
    let mut crc = 0xFFFF_FFFFu32;
    for &b in &body[12..29] {
        crc ^= u32::from(b);
        for _ in 0..8 {
            crc = (crc >> 1) ^ (0xEDB8_8320 & (crc & 1).wrapping_neg());
        }
    }
    body[29..33].copy_from_slice(&(!crc).to_be_bytes());
    let fetched = from_body(&body);
    assert_eq!(fetched.failure, Some(Failure::Conversion));
    assert!(fetched.data.is_empty());
    assert_eq!((fetched.width, fetched.height), (0, 0));
    assert!(!fetched.is_image());
}

#[test]
fn a_real_body_answers_the_stored_bytes_and_the_ladders_size() {
    // 214 through 301 over a committed input: the decode, the ladder, the
    // resize and the encode, with the size the `DynamicTexture` carries.
    let value = fixture();
    let cases = value["cases"].as_array().expect("cases");
    let inputs = value["inputs"].as_array().expect("inputs");
    for (case, input) in cases.iter().zip(inputs) {
        let name = case["name"].as_str().expect("a name");
        let bytes = read(input["file"].as_str().expect("a file"));
        let fetched = from_body(&bytes);
        assert!(
            fetched.is_image(),
            "{name}: the fetch answered no image, {:?}",
            fetched.failure
        );
        assert_eq!(
            (fetched.width, fetched.height),
            (
                number(&case["ladder"], "width"),
                number(&case["ladder"], "height")
            ),
            "{name}: the size the DynamicTexture carries is not the pin's"
        );
        assert!(!fetched.data.is_empty(), "{name}: nothing was stored");
        // The stored bytes are a JPEG the one decoder reads.
        let _: image::RgbaImage = decode_jpeg(&fetched.data);
    }
}
