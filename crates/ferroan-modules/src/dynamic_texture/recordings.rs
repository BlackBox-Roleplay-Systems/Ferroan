// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

//! The recorded pin's reuse answers, compared with this module and with
//! [`string_size`](crate::draw::string_size).
//!
//! `fixtures/vector-render/reuse.json` is what
//! `cargo xtask dynamic-texture-reuse generate` recorded from the compiled pin —
//! `DynamicTextureModule` and `VectorRenderModule` driven through a real
//! `Scene`, plus Nini's `GetBoolean`, the pin's `Cache` and Skia's metrics
//! read directly. The recording's header is checked before any of it is
//! believed, the way `draw::recordings` checks `draw.json`: the pin against
//! `docs/REFERENCES.md`, the culture the invariant-mapping `to_lower` mirrors,
//! and the committed font's digest.
//!
//! Three relations the recording holds are deviations this module makes on
//! purpose, each named in the module doc and in
//! [docs/found/Q607.md](../../../../../docs/found/Q607.md), and each asserted
//! here as the recording's answer rather than reproduced:
//!
//! * the pin's hit path answers `UUID.Zero` from `AddDynamicTextureData`
//!   (295–304 never sets `updater.newTextureID`) while applying the cached id
//!   to the face — [`plan_add`] answers the cached id, which is what the row's
//!   sentence is about;
//! * the pin's `GetItem` captures an entry before the sweep runs, so an
//!   expired entry can answer once more — the recording's `reuse-on-expired`
//!   case holds that stale call, and this module's clean expiry answers the
//!   row's "a new id after it" from the first call past the TTL;
//! * the pin enforces no count (its `no_count_eviction` fact stores 1025 keys
//!   past the nominal 1024 and keeps all of them) — this module's cap is the
//!   bound [docs/LIMITS.md](../../../../../docs/LIMITS.md) carries under
//!   `modules.dynamic-texture-cache-entries`.

use std::time::{Duration, SystemTime, UNIX_EPOCH};

use serde_json::Value;
use sha2::{Digest, Sha256};
use uuid::Uuid;

use super::*;
use crate::draw::recordings::pinned_revision;
use crate::draw::{HINTED_MAX_SIZE, TextFont, load_text_font, string_size};

const FIXTURE: &str = include_str!("../../../../fixtures/vector-render/reuse.json");

/// The recording, with its header checked before any of it is believed.
fn fixture() -> Value {
    let value: Value = serde_json::from_str(FIXTURE)
        .expect("fixtures/vector-render/reuse.json is not the recording");
    let pin = value["pin"]
        .as_str()
        .expect("the recording names no pin it was recorded at");
    assert_eq!(
        pin,
        pinned_revision(),
        "the recording was made at {pin}, and docs/REFERENCES.md does not pin that for \
         OpenSim-Tranquillity; regenerate it with `cargo xtask dynamic-texture-reuse generate`"
    );
    let sources = value["sources"]
        .as_array()
        .expect("the recording names no sources");
    for want in [
        "Source/OpenSim.Region.CoreModules/Scripting/DynamicTexture/DynamicTextureModule.cs",
        "Source/OpenSim.Region.CoreModules/Scripting/VectorRender/VectorRenderModule.cs",
        "Source/OpenSim.Region.CoreModules/Scripting/DynamicTexture/DynamicTexture.cs",
        "Source/OpenSim.Framework/Cache.cs",
        "Source/OpenSim.Region.CoreModules/ServiceConnectorsOut/Asset/LocalAssetServiceConnector.cs",
        "Source/OpenSim.Region.Framework/Interfaces/IDynamicTextureManager.cs",
    ] {
        assert!(
            sources.iter().any(|source| source.as_str() == Some(want)),
            "the recording does not name {want} among {:?}, so it is not this module's",
            sources
        );
    }
    // The culture the recording ran under: the invariant one, whose `ToLower`
    // is the per-code-unit simple mapping `draw::dotnet::to_lower` reproduces.
    // The store key's normalisation (303–304) runs under whatever culture the
    // server thread carries, and this pinning is what makes the mirror exact.
    assert_eq!(
        value["culture"].as_str().expect("a culture"),
        "",
        "the recording did not run under the invariant culture, so the to_lower mirror is not settled by it"
    );
    value
}

/// The committed font file the recording names, under the digest it carries.
fn committed_font(fixture: &Value) -> TextFont {
    let font = &fixture["font"];
    let path = font["path"]
        .as_str()
        .expect("the recording names a font file");
    let bytes = std::fs::read(
        std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../fixtures/vector-render")
            .join(path),
    )
    .expect("the committed font file reads");
    let digest = Sha256::digest(&bytes);
    let hex: String = digest.iter().map(|byte| format!("{byte:02x}")).collect();
    assert_eq!(
        hex,
        font["sha256"].as_str().expect("a digest"),
        "the committed font is not the file the recording names"
    );
    assert_eq!(
        bytes.len() as u64,
        font["size_bytes"].as_u64().expect("a size"),
        "the committed font's size is not the recorded one"
    );
    load_text_font(&bytes).expect("the committed font loads as a text font")
}

/// An instant `secs` seconds past the epoch, the cache's clock.
fn at(secs: u64) -> SystemTime {
    UNIX_EPOCH + Duration::from_secs(secs)
}

/// A deterministic distinct texture id per case call, standing in for the
/// pin's random ones: what the relations assert is equality between the ids
/// the recording's own relations name, not their values. Never nil.
fn id_for(case: usize, call: usize) -> Uuid {
    Uuid::from_u128(((case as u128 + 1) << 64) | (call as u128 + 1))
}

#[test]
fn the_recording_is_the_pinned_revision_on_the_one_font() {
    let value = fixture();
    assert_eq!(value["font"]["family"].as_str(), Some("DejaVu Sans"));
    assert_eq!(
        value["font"]["typeface_family"].as_str(),
        Some("DejaVu Sans")
    );
    // The font loads and its digest is the recorded one, so every measurement
    // below runs on the one file both sides name.
    committed_font(&value);
}

#[test]
fn the_nini_probes_answer_as_recorded() {
    let value = fixture();
    let nini = &value["nini_getboolean"];
    let probes = nini["probes"].as_array().expect("the probes");
    let mut answered = 0;
    let mut threw = 0;
    for probe in probes {
        let raw = probe["value"].as_str().expect("a value");
        match probe.get("result").and_then(Value::as_bool) {
            Some(result) => {
                answered += 1;
                // The recorded answer, mirrored through both keys: the value
                // resolves to the same bool whichever key holds it.
                let settings = TexturesSettings::from_values(Some(raw), None)
                    .unwrap_or_else(|error| panic!("{raw:?} should resolve: {error}"));
                assert_eq!(
                    settings.reuse_dynamic_textures, result,
                    "{raw:?} answers {result} at the pin"
                );
                assert!(!settings.reuse_dynamic_low_data_textures);
                let mirrored = TexturesSettings::from_values(None, Some(raw))
                    .unwrap_or_else(|error| panic!("{raw:?} should resolve: {error}"));
                assert_eq!(mirrored.reuse_dynamic_low_data_textures, result, "{raw:?}");
                assert!(!mirrored.reuse_dynamic_textures);
            }
            None => {
                threw += 1;
                // Nini throws; the recorded error names the exception type.
                let recorded = probe["error"].as_str().expect("an error");
                assert!(
                    recorded.starts_with("System.ArgumentException"),
                    "{raw:?} records {recorded:?}, not the ArgumentException the module doc names"
                );
                let error = TexturesSettings::from_values(Some(raw), None)
                    .expect_err("Nini throws on this spelling");
                assert_eq!(
                    error,
                    TexturesError::NotABoolean {
                        key: "ReuseDynamicTextures",
                        value: raw.to_string(),
                    }
                );
            }
        }
    }
    assert!(
        answered > 0 && threw > 0,
        "the probes must hold both arms: {answered} answered, {threw} threw"
    );
    // The absent-key probes: the default the parameter carries answers, and
    // the absent section (331–333's null test) leaves the flags at their
    // field defaults. Both defaults are false (52, 63).
    assert_eq!(nini["absent_key_false_default"].as_bool(), Some(false));
    assert_eq!(nini["absent_key_true_default"].as_bool(), Some(true));
    assert_eq!(nini["absent_section"].as_bool(), Some(true));
    assert_eq!(
        TexturesSettings::from_values(None, None).expect("absent resolves"),
        TexturesSettings::default()
    );
}

#[test]
fn the_cache_facts_are_the_ones_this_module_carries() {
    let value = fixture();
    let facts = &value["cache_facts"];
    // The strategy and medium 87 names.
    assert_eq!(facts["strategy_name"].as_str(), Some("Conservative"));
    assert_eq!(facts["medium_name"].as_str(), Some("Memory"));
    // The 24-hour DefaultTTL at 88 and 340, and the item expiry a stored
    // item carries: the store instant plus the TTL. The oracle rounds the
    // gap to three decimal places — 3.6-second granularity — because the two
    // clock reads that bracket the store sit microseconds apart and the raw
    // gap would make the fixture's bytes vary from run to run; the tolerance
    // below is the rounding granularity, and a TTL more than that off still
    // fails it.
    assert_eq!(facts["default_ttl_hours"].as_f64(), Some(24.0));
    assert_eq!(CACHE_TTL, Duration::from_secs(24 * 60 * 60));
    let expiry_gap = facts["stored_item_expires_minus_entered_hours"]
        .as_f64()
        .expect("the expiry gap");
    assert!(
        (expiry_gap - 24.0).abs() <= 0.001,
        "the stored item's expiry is {expiry_gap} hours past its entry, not the 24 the TTL names"
    );
    // The nominal Size the Conservative strategy never enforces: this
    // module's cap carries the same figure (docs/LIMITS.md).
    assert_eq!(facts["size"].as_f64(), Some(1024.0));
    assert_eq!(MAX_CACHE_ENTRIES, 1024);
    // The store-without-update rule: the flags carry no AllowUpdate, so the
    // second Store of a live key keeps the first value and the entry count.
    let no_update = &facts["store_no_update"];
    assert_eq!(no_update["first_kept"].as_bool(), Some(true));
    assert_eq!(no_update["count"].as_u64(), Some(1));
    // No count eviction: 1025 keys past the nominal size all survive beside
    // the facts key. The pin's cache holds 1026; this module's cap refuses
    // the store past 1024, which is the recorded deviation.
    let eviction = &facts["no_count_eviction"];
    assert_eq!(eviction["stored"].as_u64(), Some(1025));
    assert_eq!(eviction["count"].as_u64(), Some(1026));
    // The flags a initialised module carries, and the settings this module
    // resolves the same config text into.
    let flags = &facts["module_flags"];
    assert_eq!(flags["reuse_textures"].as_bool(), Some(true));
    assert_eq!(flags["reuse_low_data_textures"].as_bool(), Some(false));
    assert_eq!(
        TexturesSettings::from_values(Some("true"), Some("false")).expect("the text resolves"),
        TexturesSettings {
            reuse_dynamic_textures: true,
            reuse_dynamic_low_data_textures: false,
        }
    );
}

#[test]
fn the_string_sizes_match_the_pins_numbers_exactly() {
    let value = fixture();
    let font = committed_font(&value);
    let sizes = &value["string_sizes"];
    assert_eq!(sizes["module_family"].as_str(), Some("DejaVu Sans"));
    assert_eq!(
        sizes["font_sha256"].as_str(),
        value["font"]["sha256"].as_str(),
        "the sizes were not measured on the committed font"
    );
    let cases = sizes["cases"].as_array().expect("the cases");
    // The row's contract is a two-pixel budget when both sides name the same
    // font file (decided 27 November 2026). On the committed file the
    // measurement rule the module doc names answers the pin exactly, so the
    // assertion is exact and the budget is what a font the recording does not
    // cover would be allowed. The seven repeated-glyph runs are what make the
    // recording tell the rules apart at all: `cccc` at 10 answers 20 under
    // the single rounding against a recorded 24, and the per-glyph section
    // carries the same six glyphs at the six sizes where the two rules part,
    // one pixel at a time.
    for case in cases {
        let name = case["name"].as_str().expect("a name");
        let text = case["text"].as_str().expect("text");
        let size = case["font_size"].as_i64().expect("a size") as f32;
        let (x, y) = string_size(&font, text, size);
        let recorded_x = case["x"].as_f64().expect("x");
        let recorded_y = case["y"].as_f64().expect("y");
        assert_eq!(
            x, recorded_x,
            "{name}: the width is not the pin's; the row's budget is two pixels"
        );
        assert_eq!(
            y, recorded_y,
            "{name}: the height is not the pin's; the row's budget is two pixels"
        );
    }
}

#[test]
fn the_metrics_are_hhea_derived_as_recorded() {
    let value = fixture();
    let font = committed_font(&value);
    let metrics = value["string_sizes"]["metrics"]
        .as_array()
        .expect("the metrics");
    assert!(!metrics.is_empty());
    for metric in metrics {
        let size = metric["font_size"].as_i64().expect("a size") as f32;
        let (ascent, descent, spacing) = font.line_metrics(size);
        // The three numbers `string_size`'s height is built from, exact: the
        // hhea values over 2048 units at these sizes are representable f32s,
        // and the recorded doubles are the same values.
        assert_eq!(
            f64::from(ascent),
            metric["ascent"].as_f64().expect("ascent"),
            "the ascent at {size} is not the recorded one"
        );
        assert_eq!(
            f64::from(descent),
            metric["descent"].as_f64().expect("descent"),
            "the descent at {size} is not the recorded one"
        );
        assert_eq!(
            f64::from(spacing),
            metric["spacing"].as_f64().expect("spacing"),
            "the spacing at {size} is not the recorded one"
        );
    }
}

#[test]
fn the_measure_text_probes_are_the_two_step_advances() {
    let value = fixture();
    let font = committed_font(&value);
    let probes = value["string_sizes"]["measure_text"]
        .as_array()
        .expect("the measure-text probes");
    let mut differing = 0;
    for probe in probes {
        let size = probe["font_size"].as_i64().expect("a size") as f32;
        let text = probe["text"].as_str().expect("text");
        let hinted = probe["width"].as_f64().expect("the hinted width");
        let unhinted = probe["unhinted_width"]
            .as_f64()
            .expect("the unhinted width");
        // Every probe text is one line, so `string_size`'s width is this
        // text's summed per-glyph advance: the two-step rule must answer the
        // pin's hinted `MeasureText` exactly.
        let (x, _) = string_size(&font, text, size);
        assert_eq!(
            x, hinted,
            "{text:?} at {size}: the summed per-glyph advance is not the pin's hinted width"
        );
        if (hinted - unhinted).abs() > f64::EPSILON {
            differing += 1;
        }
    }
    assert!(
        differing > 0,
        "no probe differed from its unhinted width, so the hinting rule is untested"
    );
}

#[test]
fn the_per_glyph_and_kerning_probes_hold_the_rules() {
    let value = fixture();
    let font = committed_font(&value);
    // The per-glyph rule, asserted twice over. First from the recording's own
    // two columns: the hinted advance is the scaled advance rounded to a 64th
    // of a pixel and then that value rounded to a whole pixel, which is the
    // rule `string_size` implements and which a single rounding of the scaled
    // advance is not. Second from the production path: `string_size` answers
    // the pin's hinted width exactly for every single-glyph text, so the rule
    // it runs on ab_glyph's advance is the rule the pin measured.
    let glyphs = value["string_sizes"]["per_glyph"]
        .as_array()
        .expect("the per-glyph probes");
    assert!(!glyphs.is_empty());
    let mut per_size: std::collections::BTreeMap<i64, usize> = std::collections::BTreeMap::new();
    let mut single_rounding_differed = 0;
    for probe in glyphs {
        let text = probe["char"].as_str().expect("the glyph");
        assert_eq!(text.chars().count(), 1, "{text:?} is not one glyph");
        let size = probe["font_size"].as_i64().expect("a size");
        let hinted = probe["width"].as_f64().expect("the hinted width");
        let unhinted = probe["unhinted_width"]
            .as_f64()
            .expect("the unhinted width");
        // The recorded unhinted width is `advance × size / units_per_em` exactly
        // (this font's units per em is 2048, a power of two, and every recorded
        // size keeps the product inside an f32), so scaling it by 64 recovers
        // the 26.6 value and both steps are exact here.
        let fixed = (unhinted * 64.0 + 0.5).floor();
        assert_eq!(
            hinted,
            (fixed / 64.0 + 0.5).floor(),
            "the hinted width of {text:?} at {size} is not the two-step rounding of its scaled advance"
        );
        if hinted != unhinted.round() {
            single_rounding_differed += 1;
        }
        let (x, _) = string_size(&font, text, size as f32);
        assert_eq!(
            x, hinted,
            "string_size's width for {text:?} at {size} is not the pin's hinted width"
        );
        *per_size.entry(size).or_insert(0) += 1;
    }
    // The section earns its keep: at least one recorded glyph is one the single
    // rounding answers differently, so the two rules are told apart here and
    // not only in the module doc.
    assert!(
        single_rounding_differed > 0,
        "every recorded glyph is the single rounding of its scaled advance, so the per-glyph probes cannot tell the two rules apart"
    );
    // Every size the metrics section records beyond 1 carries the same glyph
    // set.
    assert_eq!(
        per_size.keys().copied().collect::<Vec<_>>(),
        vec![10, 14, 16, 18, 20, 24, 28, 32, 48, 72],
        "the per-glyph probes do not cover the ten sizes"
    );
    let counts: std::collections::BTreeSet<usize> = per_size.values().copied().collect();
    assert_eq!(counts.len(), 1, "the sizes do not carry the same glyph set");
    // The set is the recorded texts' own: every glyph the case and probe
    // texts name is measured, so the rule's coverage is the recording's
    // coverage and the claim cannot drift from the fixture.
    let mut named: std::collections::BTreeSet<char> = std::collections::BTreeSet::new();
    for group in ["cases", "measure_text"] {
        for probe in value["string_sizes"][group].as_array().expect("the texts") {
            for ch in probe["text"].as_str().expect("a text").chars() {
                if !ch.is_whitespace() {
                    named.insert(ch);
                }
            }
        }
    }
    let measured: std::collections::BTreeSet<String> = glyphs
        .iter()
        .filter_map(|p| p["char"].as_str().map(str::to_string))
        .collect();
    for ch in &named {
        assert!(
            measured.contains(&ch.to_string()),
            "the per-glyph probes do not measure {ch:?}, which the recorded texts name"
        );
    }
    // The kerning scan: every ordered letter pair at the size the sum rule
    // is read at, and none of them carries a kerning term, so the per-glyph
    // sum needs none.
    let kerning = &value["string_sizes"]["kerning"];
    assert_eq!(kerning["font_size"].as_i64(), Some(14));
    let letters = kerning["letters"].as_i64().expect("the letter count");
    assert!(
        letters >= 52,
        "the scan does not cover the letters: {letters}"
    );
    let checked = kerning["checked"].as_i64().expect("the checked count");
    assert_eq!(
        checked,
        letters * letters,
        "the scan did not check every pair"
    );
    assert_eq!(
        kerning["differing"].as_i64().expect("the differing count"),
        0,
        "a letter pair carries kerning: {:?}",
        kerning["pairs"]
    );
    assert!(
        kerning["pairs"].as_array().expect("the pairs").is_empty(),
        "the recorded differing pairs are not empty"
    );
}

/// The advance rule past the hinted threshold, from the recording's own two
/// columns. The two-step rule the sizes below carry rounds each glyph's scaled
/// advance to a 26.6 value and then to a whole pixel; from [`HINTED_MAX_SIZE`]
/// up the pin's hinted `MeasureText` stops hinting and answers the unhinted
/// linear advance instead, so a per-glyph two-step rounding leaves a wide row's
/// width several pixels past the pin's `(int)` cast. This section measures the
/// flip glyph by glyph: at the threshold the hinted advance is still the two-step
/// rounding, and one size past it the two recorded columns are equal.
#[test]
fn the_advance_rule_flips_past_the_threshold() {
    let value = fixture();
    let font = committed_font(&value);
    let beyond = &value["string_sizes"]["beyond"];
    let glyphs = beyond["per_glyph"]
        .as_array()
        .expect("the beyond-threshold per-glyph probes");
    assert!(!glyphs.is_empty());
    let mut at_threshold = 0;
    let mut past = 0;
    let mut differs_at_threshold = 0;
    for probe in glyphs {
        let text = probe["char"].as_str().expect("the glyph");
        assert_eq!(text.chars().count(), 1, "{text:?} is not one glyph");
        let size = probe["font_size"].as_i64().expect("a size");
        let hinted = probe["width"].as_f64().expect("the hinted width");
        let unhinted = probe["unhinted_width"]
            .as_f64()
            .expect("the unhinted width");
        // The production path answers the pin's measured width at every one of
        // these sizes: the two-step rounding's whole pixel at or below the
        // threshold, and the linear advance's truncation past it.
        let (x, _) = string_size(&font, text, size as f32);
        if size as f32 <= HINTED_MAX_SIZE {
            // The rule the recorded sizes below the threshold carry, measured
            // here at the threshold itself: the 26.6 rounding of the scaled
            // advance and then the whole-pixel rounding of that. The recorded
            // unhinted width is `advance × size / units_per_em` exactly, as the
            // per-glyph section records, so both steps are exact here too.
            let fixed = (unhinted * 64.0 + 0.5).floor();
            assert_eq!(
                hinted,
                (fixed / 64.0 + 0.5).floor(),
                "the hinted width of {text:?} at {size} is not the two-step rounding of its scaled advance"
            );
            assert_eq!(
                x, hinted,
                "string_size's width for {text:?} at {size} is not the pin's hinted width"
            );
            if (hinted - unhinted).abs() > f64::EPSILON {
                differs_at_threshold += 1;
            }
            at_threshold += 1;
        } else {
            // Past it the pin's hinted measurement IS the unhinted linear
            // advance: the two recorded columns are one number, and
            // `string_size` truncates the summed line the way 158–175's `(int)`
            // cast does.
            assert_eq!(
                hinted, unhinted,
                "the hinted width of {text:?} at {size} is not the unhinted linear advance"
            );
            assert_eq!(
                x,
                hinted.floor(),
                "string_size's width for {text:?} at {size} is not the truncation of the linear advance"
            );
            past += 1;
        }
    }
    // The section earns its keep: sizes on both sides of the threshold, and at
    // the threshold at least one glyph whose hinted advance is not its unhinted
    // one, so the flip is measured here and not assumed from the sizes below.
    assert!(
        at_threshold > 0 && past > 0,
        "the beyond probes do not carry sizes on both sides of the threshold"
    );
    assert!(
        differs_at_threshold > 0,
        "no glyph at the threshold differs from its unhinted width, so the flip is untested"
    );
}

#[test]
fn the_manager_delegation_measures_the_same_string() {
    let value = fixture();
    let font = committed_font(&value);
    let delegation = &value["manager_get_draw_string_size"];
    let vector = &delegation["vector"];
    let (x, y) = string_size(&font, "Hello", 14.0);
    // 314–323's delegation answers what the render module answers for the
    // same text, inside the row's tolerance.
    assert!(
        (x - vector["x"].as_f64().expect("x")).abs() <= 2.0,
        "the manager's vector answer is past the tolerance"
    );
    assert!(
        (y - vector["y"].as_f64().expect("y")).abs() <= 2.0,
        "the manager's vector answer is past the tolerance"
    );
    // And it equals the hello-14 case exactly: the same measurement through
    // one more frame.
    let cases = value["string_sizes"]["cases"]
        .as_array()
        .expect("the cases");
    let hello = cases
        .iter()
        .find(|case| case["name"].as_str() == Some("hello-14"))
        .expect("the hello-14 case");
    assert_eq!(x, hello["x"].as_f64().expect("x"));
    assert_eq!(y, hello["y"].as_f64().expect("y"));
    // The control: an unregistered content type answers 0, 0 (314–323's
    // `ContainsKey` test). Wiring territory — the library has no content
    // types — recorded as evidence of the pin's shape.
    let missing = &delegation["missing_content_type"];
    assert_eq!(missing["x"].as_f64(), Some(0.0));
    assert_eq!(missing["y"].as_f64(), Some(0.0));
}

#[test]
fn the_recorded_keys_and_size_rule_match_this_modules() {
    let value = fixture();
    let cases = value["reuse_cases"].as_array().expect("the cases");
    assert_eq!(cases.len(), 12, "the recorded case set changed");
    for case in cases {
        let name = case["name"].as_str().expect("a name");
        let convert = &case["convert_data"];
        let first = &case["calls"][0];
        let data = first["data"].as_str().expect("data");
        let params = first["extra_params"].as_str().expect("params");
        // The lookup key: 309–312's raw concatenation, as the pin's reflected
        // `GenerateReusableTextureKey` answered for the same inputs.
        assert_eq!(
            case["generated_key"].as_str(),
            Some(lookup_key(data, params).as_str()),
            "{name}: the recorded key is not the raw concatenation"
        );
        // The store key's normalisation: `InputParams` is `Draw`'s trimmed
        // lowercased copy, and the store key is the data over it.
        let input_params = convert["input_params"].as_str().expect("input params");
        assert_eq!(
            store_key(data, params),
            format!("{data}{input_params}"),
            "{name}: the store key is not the data over the normalised parameters"
        );
        assert_eq!(
            convert["input_commands_matches_data"].as_bool(),
            Some(true),
            "{name}: InputCommands is not the raw data"
        );
        // The private size rule, for the rendered facts the gate reads.
        let width = convert["width"].as_i64().expect("width") as i32;
        let height = convert["height"].as_i64().expect("height") as i32;
        let data_len = convert["data_len"].as_u64().expect("data length") as usize;
        assert_eq!(
            is_data_size_reuseable(width, height, data_len),
            case["size_reuse"]["result"]
                .as_bool()
                .expect("the size rule's answer"),
            "{name}: the size rule answers differently for the recorded facts"
        );
        // The same facts through the reflected size record beside it.
        assert_eq!(
            case["size_reuse"]["width"].as_i64(),
            convert["width"].as_i64()
        );
        assert_eq!(
            case["size_reuse"]["height"].as_i64(),
            convert["height"].as_i64()
        );
        assert_eq!(
            case["size_reuse"]["data_len"].as_u64(),
            convert["data_len"].as_u64()
        );
    }
}

#[test]
fn the_reuse_timelines_answer_as_recorded() {
    let value = fixture();
    let cases = value["reuse_cases"].as_array().expect("the cases");
    assert_eq!(cases.len(), 12, "the recorded case set changed");
    for (index, case) in cases.iter().enumerate() {
        let name = case["name"].as_str().expect("a name");
        let reuse = case["scene"]["reuse_textures"].as_bool().expect("reuse");
        let low_data = case["scene"]["reuse_low_data_textures"]
            .as_bool()
            .expect("low data");
        // The module's flags after Initialise read the case's config text,
        // and the manager is the scene's registered one.
        assert_eq!(
            case["manager_flags"]["reuse_textures"].as_bool(),
            Some(reuse),
            "{name}"
        );
        assert_eq!(
            case["manager_flags"]["reuse_low_data_textures"].as_bool(),
            Some(low_data),
            "{name}"
        );
        assert_eq!(case["manager_registered"].as_bool(), Some(true), "{name}");
        // The between-call action, as the case names it: the expired case
        // ages the entry, the removed-asset case expires the asset out from
        // under it, and the rest leave both alone.
        let after_call0 = case["after_call0"].as_str();
        match name {
            "reuse-on-expired" => assert_eq!(after_call0, Some("age-cache-entry"), "{name}"),
            "reuse-on-asset-removed" => assert_eq!(after_call0, Some("remove-asset"), "{name}"),
            _ => assert_eq!(after_call0, None, "{name}"),
        }
        let convert = &case["convert_data"];
        let facts = Rendered {
            id: Uuid::nil(),
            is_reusable: convert["is_reusable"].as_bool().expect("is reusable"),
            width: convert["width"].as_i64().expect("width") as i32,
            height: convert["height"].as_i64().expect("height") as i32,
            data_len: convert["data_len"].as_u64().expect("data length") as usize,
        };
        let cfg = TexturesSettings {
            reuse_dynamic_textures: reuse,
            reuse_dynamic_low_data_textures: low_data,
        };
        let mut cache = ReuseCache::new();
        let calls = case["calls"].as_array().expect("the calls");
        let mut stored: Vec<Uuid> = Vec::new();
        let start = 1_000_000;
        // The key this case's first call stores under: the data over the
        // normalised first-call parameters.
        let key0 = store_key(
            calls[0]["data"].as_str().expect("data"),
            calls[0]["extra_params"].as_str().expect("params"),
        );
        for (call_index, call) in calls.iter().enumerate() {
            let data = call["data"].as_str().expect("data");
            let params = call["extra_params"].as_str().expect("params");
            let blending = call["blending"].as_bool().expect("blending");
            let disp = call["disp"].as_i64().expect("disp") as i32;
            let request = AddRequest {
                data,
                extra_params: params,
                blending,
                disp,
            };
            // The clock and the asset's aliveness for this call: the aged
            // case jumps past the TTL at the second call and runs on from
            // there, the removed-asset case answers the metadata check false
            // at the second call, and the rest run a minute apart with the
            // asset present.
            let (now, alive) = match (call_index, after_call0) {
                (0, _) => (at(start), true),
                (1, Some("age-cache-entry")) => (at(start + 24 * 3600 + 1), true),
                (i, Some("age-cache-entry")) => {
                    (at(start + 24 * 3600 + 1 + 60 * (i as u64 - 1)), true)
                }
                (1, Some("remove-asset")) => (at(start + 60), false),
                (i, _) => (at(start + 60 * i as u64), true),
            };
            // The facts the recording holds about the pin's call, asserted
            // for every call whatever this module's arm turns out to be: a
            // zero answer is the hit path (the face took the cached id and
            // `updater.newTextureID` was never set, 295–304), a non-zero one
            // is a generate (the face took the new id), and a thrown call is
            // the blend path's missing codec (TB390): `BlendTextures`
            // decodes the J2K codestream `Draw` just produced with
            // `SKBitmap.Decode`, SkiaSharp carries no JPEG2000 decoder, and
            // the call throws before any store or face write.
            let threw = call.get("threw").and_then(Value::as_bool).unwrap_or(false);
            let returned_zero = call.get("returned_zero").and_then(Value::as_bool);
            if threw {
                let error = call["error"].as_str().expect("the recorded exception");
                assert!(
                    error.starts_with("System.ArgumentNullException"),
                    "{name} call {call_index}: the recorded exception is {error}"
                );
                assert!(
                    call.get("returned_zero").is_none(),
                    "{name} call {call_index}: a thrown call recorded an answer"
                );
                assert!(
                    call["face_after_zero"].as_bool().is_some(),
                    "{name} call {call_index}: the thrown call recorded no face"
                );
            } else {
                let returned_zero = returned_zero.expect("returned zero");
                assert_eq!(
                    call["face_after_zero"].as_bool(),
                    Some(false),
                    "{name} call {call_index}: the face is zero after the call"
                );
                if returned_zero {
                    assert_eq!(
                        call["face_after_equals_returned"].as_bool(),
                        Some(false),
                        "{name} call {call_index}: a zero answer compared equal to the face"
                    );
                    if call_index > 0 {
                        assert_eq!(
                            call["face_after_equals_first_returned"].as_bool(),
                            Some(true),
                            "{name} call {call_index}: the hit did not put the cached id on the face"
                        );
                        assert_eq!(
                            call["returned_equals_first_returned"].as_bool(),
                            Some(false),
                            "{name} call {call_index}: the hit answered the first id, not zero"
                        );
                    }
                } else {
                    assert_eq!(
                        call["face_after_equals_returned"].as_bool(),
                        Some(true),
                        "{name} call {call_index}: the generate did not put the new id on the face"
                    );
                    if call_index > 0 {
                        assert_eq!(
                            call["returned_equals_first_returned"].as_bool(),
                            Some(false),
                            "{name} call {call_index}: a regenerate answered the first id"
                        );
                    }
                }
            }
            // This module's answer for the call.
            let plan = plan_add(&mut cache, &cfg, request, now, |_| alive);
            // The arms agree call for call everywhere except the expired
            // case's second call onward, which is the recorded deviation:
            // the pin's `GetItem` captures the aged entry before the sweep
            // runs and answers it once more (stale-once-more), then misses
            // and stores a new id, while this module's clean expiry misses
            // from the first call past the TTL and the third call reuses the
            // second's store. Both answer the row's sentence — a new id
            // after the TTL — the pin one call later. The thrown blend call
            // has no arm to compare: the pin's throw sits in the wiring
            // layer above the cache, and this module's answer for it is the
            // gate's decline below.
            let expired_deviation = name == "reuse-on-expired" && call_index >= 1;
            if !expired_deviation {
                match returned_zero {
                    Some(true) => assert!(
                        matches!(plan, AddPlan::Reuse { .. }),
                        "{name} call {call_index}: the pin hit and this module regenerated"
                    ),
                    Some(false) => assert!(
                        matches!(plan, AddPlan::Generate { .. }),
                        "{name} call {call_index}: the pin generated and this module reused"
                    ),
                    None => {}
                }
            }
            match plan {
                AddPlan::Reuse { id } => {
                    assert!(
                        !id.is_nil() && stored.contains(&id),
                        "{name} call {call_index}: the reused id is not one this module stored"
                    );
                }
                AddPlan::Generate { disp: plan_disp } => {
                    // 243–244 ran on the caller's flags: every recorded call
                    // asks for DISP_EXPIRE | DISP_TEMP (the recording's disp 3),
                    // and the pin drops the expire request only under reuse, so
                    // the pin's answer is the literal DISP_TEMP with reuse on
                    // and the flags untouched with reuse off. A literal and not
                    // a second call into disp_for_add: that function's rule is
                    // pinned against literals by
                    // reuse_drops_the_expire_flag_and_nothing_else, and this
                    // assertion's job is that plan_add applied 243–244 at all,
                    // which a raw pass-through of the caller's flags fails.
                    let want_disp = if reuse { DISP_TEMP } else { disp };
                    assert_eq!(
                        plan_disp, want_disp,
                        "{name} call {call_index}: the disp did not come through 243–244"
                    );
                    let store = store_key(request.data, request.extra_params);
                    // The held arm reads this module's cache: the recording
                    // holds no per-call held-at-store-time field, the module's
                    // cache count is pinned against the recording's for every
                    // non-deviation call below, and the expired case's
                    // documented deviation is a held-arm divergence, so a
                    // recording-sourced held would contradict it.
                    let held = cache.get(&store, now).is_some();
                    let id = id_for(index, call_index);
                    let finish =
                        finish_generated(&mut cache, &cfg, request, &Rendered { id, ..facts }, now);
                    // The gate at 125–132 in the pin's order, then the
                    // first-wins rule and the cap. The size arm and its
                    // threshold come from the recording and from literals, not
                    // from the module's own functions: the predicate is the
                    // recording's size_reuse.result — which
                    // the_recorded_keys_and_size_rule_match_this_modules pins
                    // equal to the module's answer for these very facts — and
                    // the threshold is the pin's ceiling arithmetic (155) as
                    // literals for the two canvases the recording carries, the
                    // rule itself pinned by
                    // the_size_threshold_is_the_pins_ceiling_arithmetic.
                    let recorded_size_reuseable = case["size_reuse"]["result"]
                        .as_bool()
                        .expect("the size rule's answer");
                    let want_threshold = match (facts.width, facts.height) {
                        (256, 256) => 2048i64,
                        (1024, 1024) => 32768,
                        (w, h) => panic!("unrecorded canvas {w}x{h}"),
                    };
                    let expected = if !reuse {
                        Finish::Declined(StoreGate::ReuseOff)
                    } else if blending {
                        Finish::Declined(StoreGate::Blending)
                    } else if !facts.is_reusable {
                        Finish::Declined(StoreGate::NotReusable)
                    } else if !low_data && !recorded_size_reuseable {
                        Finish::Declined(StoreGate::DataTooSmall {
                            threshold: want_threshold,
                            data_len: facts.data_len,
                        })
                    } else if held {
                        Finish::AlreadyPresent
                    } else {
                        Finish::Stored
                    };
                    assert_eq!(
                        finish, expected,
                        "{name} call {call_index}: the finish answered differently"
                    );
                    if matches!(finish, Finish::Stored) {
                        stored.push(id);
                    }
                }
            }
            // The cache's recorded state against this module's: the count
            // and the sorted keys. The expired case's second call is the
            // recorded deviation's other half — the pin's sweep drops the
            // aged entry during the get and its stale hit stores nothing,
            // while this module's clean expiry leaves the new store in place.
            let recorded_count = call["cache_count"].as_u64().expect("cache count");
            let recorded_keys: Vec<String> = call["cache_keys"]
                .as_array()
                .expect("cache keys")
                .iter()
                .map(|key| key.as_str().expect("a key").to_string())
                .collect();
            let mut want = match name {
                "reuse-off-two-calls"
                | "expire-old-asset-off"
                | "reuse-on-blend"
                | "reuse-on-image-command"
                | "reuse-on-low-data-refused" => Vec::new(),
                "reuse-on-mixed-case-params"
                | "reuse-on-hit"
                | "reuse-on-asset-removed"
                | "reuse-on-low-data-stored" => vec![key0.clone()],
                "reuse-on-two-keys" | "expire-old-asset-on" => {
                    if call_index == 0 {
                        vec![key0.clone()]
                    } else {
                        vec![key0.clone(), store_key(data, params)]
                    }
                }
                "reuse-on-expired" => {
                    if call_index == 0 || call_index == 2 {
                        vec![key0.clone()]
                    } else {
                        Vec::new()
                    }
                }
                other => panic!("unrecorded case {other}"),
            };
            want.sort();
            if call_index == 1 && after_call0 == Some("age-cache-entry") {
                // The pin's story for the stale call, as recorded: the sweep
                // emptied the cache and nothing was stored.
                assert_eq!(
                    recorded_count, 0,
                    "{name}: the aged call should show the swept cache"
                );
                assert!(
                    recorded_keys.is_empty(),
                    "{name}: the aged call should show no keys"
                );
            } else {
                assert_eq!(
                    cache.len() as u64,
                    recorded_count,
                    "{name} call {call_index}: the cache count differs"
                );
                assert_eq!(
                    recorded_keys, want,
                    "{name} call {call_index}: the recorded keys differ"
                );
            }
        }
        // The expired case end to end: this module stored on the first and
        // the second call and reused the second's id on the third, where the
        // pin stored once, answered the aged entry once more, and stored
        // again — both inside the row's contract, the pin one call later.
        if name == "reuse-on-expired" {
            assert_eq!(
                stored.len(),
                2,
                "{name}: this module should have stored twice"
            );
        }
    }
}
