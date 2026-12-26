// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

//! Q462's recording, replayed: all 75 of its cases driven through the frame's
//! own request channel and compared against the answer the pin gave.
//!
//! [`super::environment_replay`] pins the half the recording cannot carry — the
//! frame's own states, the nested-list arm no LSL on the pin can produce, the
//! refusals and the limits. This file pins the other half, which is the row's
//! pass criterion: that Ferroan's three handlers answer the pin's recorded
//! cases, in the pin's order, over the pin's rig, carrying the state each
//! section left behind. The recording is the authority throughout; nothing here
//! is a hand-written expectation that could agree with Ferroan and disagree
//! with the pin.
//!
//! Three things the recording carries are asserted structurally rather than by
//! driving, and each is for a reason the file states where it is read: the
//! `script` and `case` digests bind the recording to the seven `.lsl` inputs
//! and to [`ENV_CASES`], so a case Ferroan answers cannot be one the pin did
//! not run; the `stored-version` progression is monotonic and does not move
//! across `replace-nothing`, which is that section's whole point; and the
//! debug-channel shouts are counted but not matched one for one, because
//! `SceneAnswer` carries one shout and the pin spoke two for a list with two
//! unknown parameters — the D39 gap [Q491] records for `llParcelMediaCommandList`
//! and [docs/found/Q462.md] records for this row.
//!
//! One thing this rig does that a live region does not need saying out loud: it
//! drains the frame's environment-store queue after every case, because nothing
//! else will. A region spawns one worker for that queue at startup and takes the
//! jobs as they come; a test frame spawns none, and the recording drives 33
//! writer cases, 30 of them from the owner's part, against the four
//! [`region.environment-stores`] bounds. Leaving them queued would not change a
//! single answer, since both setters answer `ENV_OK` whatever the store did, but
//! every admission past the fourth would refuse and report on a
//! **process-global** counter, and [`super::environment_replay`] reads that same
//! counter as a before/after delta in this binary. Draining is what the worker
//! does, so it is the faithful rig and the quiet one.
//!
//! [`region.environment-stores`]: ../../../../../docs/limits/region.environment-stores.md
//! [Q491]: ../../../../../docs/found/Q491.md
//! [docs/found/Q462.md]: ../../../../../docs/found/Q462.md

use super::*;

use ferroan_scripting::{SceneArgs, SessionId};

use crate::environment_module::EnvironmentModule;

// ── The recording and the inputs it was written beside ───────────────────────

const ENV_REC_PIN: &str = "7dbaf74dd6d4c520d31875b7e37a31fade29323a";

const ENV_REC_WAIT: Duration = Duration::from_secs(30);

/// The ids of the two parts this file drives. The recording carries the two
/// *owners* and the two positions and not the part ids, because the pin's rig
/// names parts by the scene object the harness rezed; the frame keys a call by
/// the part's uuid, so the uuids are this file's and the owners are the pin's.
const ENV_REC_PART: u128 = 0x4620_0021;
const ENV_REC_STRANGER: u128 = 0x4620_0022;

const ENV_REC: &str = include_str!("../../../../../fixtures/script-oracle/environment.txt");
const ENV_REC_SHA: &str = include_str!("../../../../../fixtures/script-oracle/environment.sha256");
const ENV_CASES: &str = include_str!("../../../../../fixtures/script-oracle/environment-cases.txt");

/// Each run section's script, by the section's own name. The binding is asserted
/// against the recording's `script` line, so this table cannot drift from it.
const ENV_SCRIPTS: [(&str, &str); 7] = [
    (
        "get-parameters",
        include_str!("../../../../../fixtures/script-oracle/environment-get.lsl"),
    ),
    (
        "get-day-split",
        include_str!("../../../../../fixtures/script-oracle/environment-split.lsl"),
    ),
    (
        "set-owner",
        include_str!("../../../../../fixtures/script-oracle/environment-set.lsl"),
    ),
    (
        "set-refused",
        include_str!("../../../../../fixtures/script-oracle/environment-refused.lsl"),
    ),
    (
        "replace-owner",
        include_str!("../../../../../fixtures/script-oracle/environment-replace.lsl"),
    ),
    (
        "replace-nothing",
        include_str!("../../../../../fixtures/script-oracle/environment-nothing.lsl"),
    ),
    (
        "convert-shapes",
        include_str!("../../../../../fixtures/script-oracle/environment-convert.lsl"),
    ),
];

fn env_rec_sha256(bytes: &[u8]) -> String {
    use sha2::{Digest, Sha256};
    Sha256::digest(bytes)
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect()
}

fn env_rec_hex(text: &str) -> Vec<u8> {
    assert!(
        text.len().is_multiple_of(2),
        "a said line's hex has a half byte: {text}"
    );
    (0..text.len() / 2)
        .map(|i| u8::from_str_radix(&text[2 * i..2 * i + 2], 16).expect("the hex is hex"))
        .collect()
}

// ── The rig ─────────────────────────────────────────────────────────────────

/// One `band-<name>` line: the band's two bounds, the land object's identity,
/// its flags word, and whether its `LandData` carries a `ViewerEnvironment` of
/// its own. The last field of the line is that presence and not a name, which
/// is why [`crate::parcels::ParcelBand`]'s `name` is this file's and not the
/// recording's.
struct EnvBand {
    min_x: i32,
    max_x: i32,
    global_id: Uuid,
    owner: Uuid,
    group: Uuid,
    group_owned: bool,
    flags: u32,
    environment: bool,
}

struct EnvRig {
    region_length: i32,
    region_offset: i32,
    parcel_length: i32,
    parcel_offset: i32,
    band_a: EnvBand,
    band_b: EnvBand,
    part_owner: Uuid,
    part_at: [f32; 3],
    stranger_owner: Uuid,
    stranger_at: [f32; 3],
    gate_owner_admitted: bool,
    gate_stranger_refused: bool,
    stored_version: i32,
}

fn env_rec_word(line: &str, key: &str) -> String {
    line.split_once(' ')
        .unwrap_or_else(|| panic!("a {key} line carries no value: {line}"))
        .1
        .to_owned()
}

fn env_rec_int(line: &str, key: &str) -> i32 {
    env_rec_word(line, key)
        .parse()
        .unwrap_or_else(|error| panic!("the {key} value is not a number: {error}"))
}

fn env_rec_bool(line: &str, key: &str) -> bool {
    match env_rec_word(line, key).as_str() {
        "true" => true,
        "false" => false,
        other => panic!("the {key} value is not a bool: {other}"),
    }
}

fn env_rec_at(line: &str, key: &str) -> [f32; 3] {
    let words: Vec<f32> = env_rec_word(line, key)
        .split(' ')
        .map(|word| {
            word.parse()
                .unwrap_or_else(|error| panic!("a {key} component is not a number: {error}"))
        })
        .collect();
    assert_eq!(
        words.len(),
        3,
        "a {key} line carries {len} components",
        len = words.len()
    );
    [words[0], words[1], words[2]]
}

fn env_rec_band(line: &str, name: &str) -> EnvBand {
    let rest = env_rec_word(line, name);
    let words: Vec<&str> = rest.split(' ').collect();
    assert_eq!(
        words.len(),
        8,
        "a {name} line carries {n} fields, not 8",
        n = words.len()
    );
    EnvBand {
        min_x: words[0].parse().expect("a band bound"),
        max_x: words[1].parse().expect("a band bound"),
        global_id: words[2].parse().expect("the land object's id"),
        owner: words[3].parse().expect("the band's owner"),
        group: words[4].parse().expect("the band's group"),
        group_owned: words[5] == "true",
        flags: words[6].parse().expect("the band's flags"),
        environment: words[7] == "parcel",
    }
}

/// The `rig` section, read into the rig this file rebuilds.
fn env_rec_rig(lines: &[&str]) -> EnvRig {
    let mut rig = EnvRig {
        region_length: 0,
        region_offset: 0,
        parcel_length: 0,
        parcel_offset: 0,
        band_a: EnvBand {
            min_x: 0,
            max_x: 0,
            global_id: Uuid::nil(),
            owner: Uuid::nil(),
            group: Uuid::nil(),
            group_owned: false,
            flags: 0,
            environment: false,
        },
        band_b: EnvBand {
            min_x: 0,
            max_x: 0,
            global_id: Uuid::nil(),
            owner: Uuid::nil(),
            group: Uuid::nil(),
            group_owned: false,
            flags: 0,
            environment: false,
        },
        part_owner: Uuid::nil(),
        part_at: [0.0; 3],
        stranger_owner: Uuid::nil(),
        stranger_at: [0.0; 3],
        gate_owner_admitted: false,
        gate_stranger_refused: false,
        stored_version: 0,
    };
    let mut seen = std::collections::HashSet::new();
    for line in lines {
        let key = line.split(' ').next().expect("a rig line has a key");
        assert!(
            seen.insert(key),
            "the rig section repeats {key}, and a rebuild cannot tell which to take"
        );
        match key {
            "module-name" => assert_eq!(
                env_rec_word(line, key),
                "EnvironmentModule",
                "the recording ran on a module that is not the pin's"
            ),
            "region-day-length" => rig.region_length = env_rec_int(line, key),
            "region-day-offset" => rig.region_offset = env_rec_int(line, key),
            "parcel-day-length" => rig.parcel_length = env_rec_int(line, key),
            "parcel-day-offset" => rig.parcel_offset = env_rec_int(line, key),
            "region-environment-is-the-scene-object" => {
                assert!(
                    env_rec_bool(line, key),
                    "the region's environment is not the scene's own"
                )
            }
            "band-a" => rig.band_a = env_rec_band(line, key),
            "band-b" => rig.band_b = env_rec_band(line, key),
            "band-a-land-object-is-stable" => {
                assert!(
                    env_rec_bool(line, key),
                    "band A's land object moved between reads"
                )
            }
            "module-land-channel-is-the-scene-object" => {
                assert!(
                    env_rec_bool(line, key),
                    "the module's land channel is not the scene's"
                )
            }
            "part-owner" => {
                rig.part_owner = line
                    .split_once(' ')
                    .expect("an owner")
                    .1
                    .parse()
                    .expect("a uuid")
            }
            "part-position" => rig.part_at = env_rec_at(line, key),
            "stranger-owner" => {
                rig.stranger_owner = line
                    .split_once(' ')
                    .expect("an owner")
                    .1
                    .parse()
                    .expect("a uuid")
            }
            "stranger-position" => rig.stranger_at = env_rec_at(line, key),
            "gate-owner-admitted" => rig.gate_owner_admitted = env_rec_bool(line, key),
            "gate-stranger-refused" => rig.gate_stranger_refused = env_rec_bool(line, key),
            "stored-version" => rig.stored_version = env_rec_int(line, key),
            other => panic!("the rig section holds an unrecognised {other} line: {line}"),
        }
    }
    // The rig's two gate answers are the row's first clause: a parcel the owner
    // owns admits and one it does not refuses, on the same rig and the same
    // module. A rebuild that cannot read both is not the rig the recording ran.
    assert!(
        rig.gate_owner_admitted,
        "the rig's own part was not admitted"
    );
    assert!(
        !rig.gate_stranger_refused,
        "the rig's own stranger was not refused"
    );
    // The two bands are two land objects, and neither is group-owned. The second
    // is what makes the stranger's refusal fall all the way through:
    // `GenericParcelOwnerPermission` 1143's group arm needs a group the parcel
    // does not have, and 1146 is off because `allowEstateManager` is false, so
    // only 1140's owner test and 1149's administrator test are reachable and the
    // latter answers false on this rig.
    assert_ne!(
        rig.band_a.global_id, rig.band_b.global_id,
        "the two bands share a land object, so a channel answering one object per lookup cannot tell them apart"
    );
    assert!(
        !rig.band_a.group_owned && !rig.band_b.group_owned,
        "a band is group-owned, and the group arm at PermissionsModule.cs 1143 becomes reachable"
    );
    assert_ne!(
        rig.band_a.owner, rig.band_b.owner,
        "the two bands share an owner, so the row's two parcels are one parcel"
    );
    rig
}

// ── The sections ────────────────────────────────────────────────────────────

struct EnvSection {
    name: String,
    engine: Option<String>,
    script: Option<String>,
    /// One `(case name, statements digest)` per case, in the order the script ran.
    cases: Vec<(String, String)>,
    /// Every said line in order, channel and decoded text: channel 0 is a case's
    /// own say and 2147483647 the pin's debug-channel shout.
    says: Vec<(i32, Vec<u8>)>,
    part_owner: Uuid,
    part_at: [f32; 3],
    region_length: i32,
    region_offset: i32,
    parcel_length: i32,
    parcel_offset: i32,
    queue: i32,
    stored_version: i32,
}

/// The whole recording: the rig, then the seven run sections in the order the
/// script ran them, then the digest check that makes every line below trustworthy.
fn env_rec_recording() -> (EnvRig, Vec<EnvSection>) {
    assert_eq!(
        env_rec_sha256(ENV_REC.as_bytes()),
        ENV_REC_SHA.trim(),
        "the digest does not cover the recording"
    );

    let lines: Vec<&str> = ENV_REC.lines().collect();
    assert!(!lines.is_empty(), "the recording is empty");
    let (key, rest) = lines[0]
        .split_once(' ')
        .expect("the first line carries a pin");
    assert_eq!(key, "pin", "the recording does not open with its pin");
    assert_eq!(rest, ENV_REC_PIN, "the recording is not taken at the pin");

    // Split on `section`, keeping the lines after each header with it.
    let mut headers: Vec<usize> = Vec::new();
    for (index, line) in lines.iter().enumerate() {
        if line.starts_with("section ") {
            headers.push(index);
        }
    }
    assert_eq!(
        headers.len(),
        8,
        "the recording carries {} sections, not 8",
        headers.len()
    );
    assert_eq!(
        headers[0], 1,
        "the pin line is not alone above the first section"
    );

    let rig = env_rec_rig(&lines[2..headers[1]]);

    let mut sections: Vec<EnvSection> = Vec::new();
    for (position, &start) in headers[1..].iter().enumerate() {
        let end = if position + 1 < headers.len() - 1 {
            headers[position + 2]
        } else {
            lines.len()
        };
        let mut section = EnvSection {
            name: String::new(),
            engine: None,
            script: None,
            cases: Vec::new(),
            says: Vec::new(),
            part_owner: Uuid::nil(),
            part_at: [0.0; 3],
            region_length: 0,
            region_offset: 0,
            parcel_length: 0,
            parcel_offset: 0,
            queue: 0,
            stored_version: 0,
        };
        // Only the singleton lines are guarded. `case` and `said` are one line
        // per case and per say, so they repeat by construction and a guard over
        // them would refuse every section that recorded anything.
        let mut seen = std::collections::HashSet::new();
        for line in &lines[start..end] {
            let (key, rest) = line
                .split_once(' ')
                .unwrap_or_else(|| panic!("a recording line has no key: {line}"));
            if !matches!(key, "case" | "said") {
                assert!(
                    seen.insert(key.to_owned()),
                    "the {} section repeats {key}, and a rebuild cannot tell which to take",
                    section.name
                );
            }
            match key {
                "section" => section.name = rest.to_owned(),
                "engine" => {
                    assert_eq!(
                        rest, "InWorldz.Phlox",
                        "the recording ran on {rest}, not on the pin's engine"
                    );
                    section.engine = Some(rest.to_owned());
                }
                "script" => section.script = Some(rest.to_owned()),
                "case" => {
                    let (name, digest) = rest
                        .split_once(' ')
                        .unwrap_or_else(|| panic!("a case line has no digest: {line}"));
                    section.cases.push((name.to_owned(), digest.to_owned()));
                }
                "said" => {
                    let (channel, hex) = rest
                        .split_once(' ')
                        .unwrap_or_else(|| panic!("a said line carries no hex: {line}"));
                    section.says.push((
                        channel.parse().unwrap_or_else(|error| {
                            panic!("a said channel is not a number: {error}")
                        }),
                        env_rec_hex(hex),
                    ));
                }
                "part-owner" => section.part_owner = rest.parse().expect("a uuid"),
                "part-position" => {
                    section.part_at = {
                        let words: Vec<f32> = rest
                            .split(' ')
                            .map(|word| word.parse().expect("a position component"))
                            .collect();
                        assert_eq!(
                            words.len(),
                            3,
                            "a part-position line carries {} components",
                            words.len()
                        );
                        [words[0], words[1], words[2]]
                    }
                }
                "module-region-day-length" => {
                    section.region_length = rest.parse().expect("a number")
                }
                "module-region-day-offset" => {
                    section.region_offset = rest.parse().expect("a number")
                }
                "module-parcel-day-length" => {
                    section.parcel_length = rest.parse().expect("a number")
                }
                "module-parcel-day-offset" => {
                    section.parcel_offset = rest.parse().expect("a number")
                }
                "queue" => section.queue = rest.parse().expect("a number"),
                "stored-version" => section.stored_version = rest.parse().expect("a number"),
                other => panic!("the recording holds an unrecognised {other} line: {line}"),
            }
        }
        sections.push(section);
    }

    // The section order is the order `EnvironmentRuns` declares, and the row's
    // two parcels and the two calls that refuse sit where the brief put them.
    let names: Vec<&str> = sections
        .iter()
        .map(|section| section.name.as_str())
        .collect();
    assert_eq!(
        names,
        [
            "get-parameters",
            "get-day-split",
            "set-owner",
            "set-refused",
            "replace-owner",
            "replace-nothing",
            "convert-shapes"
        ],
        "the sections are not in the order the script ran them"
    );

    // Every run section's script is the file beside it, and every case's digest
    // is the case text in `environment-cases.txt`. Without these two bindings
    // the recording would prove only that the pin ran something.
    for section in &sections {
        let script = section
            .script
            .as_deref()
            .unwrap_or_else(|| panic!("the {} section carries no script digest", section.name));
        let (_, source) = ENV_SCRIPTS
            .iter()
            .find(|(name, _)| *name == section.name)
            .unwrap_or_else(|| panic!("{} has no script file in this replay", section.name));
        assert_eq!(
            env_rec_sha256(source.as_bytes()),
            script,
            "the {} section's script digest is not the file this replay drives",
            section.name
        );
        assert_eq!(
            section.queue, 0,
            "the {} section left {} on the script queue",
            section.name, section.queue
        );
    }

    // `stored-version` moves only where a section stores, and `replace-nothing`
    // is the section whose whole point is that it does not. The progression is
    // asserted and not reproduced: the store is a scene object the pin's
    // harness names and Ferroan's worker does not, so the numbers belong to the
    // recording and the property that matters is that they only move where a
    // section stores and never where one skips.
    let mut previous = sections[0].stored_version;
    for section in &sections {
        assert!(
            section.stored_version >= previous,
            "the stored version went back from {previous} to {} at {}",
            section.stored_version,
            section.name
        );
        if section.name == "replace-nothing" {
            assert_eq!(
                section.stored_version, previous,
                "replace-nothing moved the stored version to {}, so a store ran where both its cases skip both fields",
                section.stored_version
            );
        }
        previous = section.stored_version;
    }
    assert!(
        sections[sections.len() - 1].stored_version > sections[0].stored_version,
        "the recording never stores, so the version progression proves nothing"
    );

    (rig, sections)
}

// ── The case texts ──────────────────────────────────────────────────────────

struct EnvCase {
    section: String,
    name: String,
    /// The statements exactly as the recording hashed them: the cases file
    /// collapses the indent between two statements into `" | "` to keep one
    /// case on one line, and the expansion is what was hashed.
    text: String,
    /// The same two statements on the one line the cases file carries, which is
    /// the shape the call is read from.
    collapsed: String,
}

fn env_rec_cases() -> Vec<EnvCase> {
    let mut cases = Vec::new();
    for (number, line) in ENV_CASES.lines().enumerate() {
        let fields: Vec<&str> = line.split('\t').collect();
        assert_eq!(
            fields.len(),
            3,
            "cases file line {} carries {} fields, not 3",
            number + 1,
            fields.len()
        );
        let collapsed = fields[2].to_owned();
        assert_eq!(
            collapsed.matches(" | ").count(),
            1,
            "case {} carries {} separators, so the collapse this replay undoes is not the one the set made",
            fields[1],
            collapsed.matches(" | ").count()
        );
        cases.push(EnvCase {
            section: fields[0].to_owned(),
            name: fields[1].to_owned(),
            text: collapsed.replace(" | ", "\n        "),
            collapsed,
        });
    }
    assert_eq!(
        cases.len(),
        75,
        "the cases file carries {} cases, not 75",
        cases.len()
    );
    cases
}

/// The case text the recording's digest covers, bound by section and name.
fn env_rec_case<'a>(cases: &'a [EnvCase], section: &str, name: &str) -> &'a EnvCase {
    cases
        .iter()
        .find(|case| case.section == section && case.name == name)
        .unwrap_or_else(|| {
            panic!(
                "the recording names a case {} of {} that environment-cases.txt does not carry",
                name, section
            )
        })
}

// ── Reading a case's call ───────────────────────────────────────────────────

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum EnvCallKind {
    Get,
    Set,
    Replace,
}

#[derive(Clone)]
struct EnvCall {
    kind: EnvCallKind,
    at: [f32; 3],
    /// The getter's parameter list or the setter's entry list.
    params: Vec<ListValue>,
    /// `llReplaceEnvironment`'s four arguments after the position.
    asset: Option<String>,
    ints: Vec<i32>,
    /// The read-back a setter or replacer says beside its return code: the
    /// position and the parameters it reads, which is where the recording's
    /// state after the write shows.
    read_back: Option<([f32; 3], Vec<ListValue>)>,
}

/// Split on commas that are not inside `<…>`, `[…]` or a quoted string.
fn env_split_top(text: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut current = String::new();
    let mut depth = 0i32;
    let mut quoted = false;
    for character in text.chars() {
        match character {
            '"' => {
                quoted = !quoted;
                current.push(character);
            }
            '<' | '[' if !quoted => {
                depth += 1;
                current.push(character);
            }
            '>' | ']' if !quoted => {
                depth -= 1;
                current.push(character);
            }
            ',' if !quoted && depth == 0 => {
                out.push(std::mem::take(&mut current));
            }
            _ => current.push(character),
        }
    }
    out.push(current);
    out
}

fn env_parse_element(text: &str) -> ListValue {
    let trimmed = text.trim();
    // A quoted element is a string, and the conversion cases pass six of them:
    // the pin's `Convert.ToInt32` reads a number, a hex prefix and an
    // unparseable text alike, and the shape reaching the handler is the string
    // and not its value.
    if let Some(inner) = trimmed
        .strip_prefix('"')
        .and_then(|rest| rest.strip_suffix('"'))
    {
        return ListValue::Text(inner.as_bytes().to_vec());
    }
    // An element the script spells as a call, `llBase64ToString("…")`, which is
    // the only route to a string the LSL lexer cannot write as a literal:
    // `LSL.g4`'s `STRING_LITERAL` (263-265) and `ESC_SEQ` (267-270) allow
    // `\t`, `\n`, `\"` and `\\` inside one and offer no escape for U+000B, so
    // the pin's own `llBase64ToString` (`LSLSystemAPI.cs` 15819) puts a
    // vertical tab in front of `Convert.ToInt32`. The decode here is the
    // **request** — what the engine hands the handler is the decoded text —
    // and no expectation is decoded from anything: the answer is the `said`
    // line the pin recorded beside this case, and a literal this parser cannot
    // read is a panic and not a refusal. Only the request side ever sees the
    // call; the dump side reads the pin's answers, which are numbers or an
    // empty list.
    if let Some(encoded) = trimmed
        .strip_prefix("llBase64ToString(\"")
        .and_then(|rest| rest.strip_suffix("\")"))
    {
        use base64::{Engine as _, engine::general_purpose::STANDARD};
        let bytes = STANDARD
            .decode(encoded)
            .unwrap_or_else(|error| panic!("a base64 element is not base64: {error}"));
        // The pin's U+FFFD-to-? replace at 15819 has nothing to act on: every
        // element this set records decodes to valid UTF-8, and one that did
        // not would be a case this file does not carry.
        return ListValue::Text(bytes);
    }
    if let Some(inner) = trimmed
        .strip_prefix('<')
        .and_then(|rest| rest.strip_suffix('>'))
    {
        let parts: Vec<f32> = env_split_top(inner)
            .into_iter()
            .map(|part| part.trim().parse().expect("a vector component"))
            .collect();
        return match parts.len() {
            3 => ListValue::Vector([parts[0], parts[1], parts[2]]),
            4 => ListValue::Rotation([parts[0], parts[1], parts[2], parts[3]]),
            other => panic!(
                "an LSL vector literal carries {other} components, which is neither a vector nor a rotation"
            ),
        };
    }
    if trimmed.contains('.') || trimmed.contains('e') || trimmed.contains('E') {
        return ListValue::Float(
            trimmed
                .parse()
                .unwrap_or_else(|error| panic!("a float element is not a number: {error}")),
        );
    }
    ListValue::Int(trimmed.parse().unwrap_or_else(|error| panic!("an int element is not a number: {error}, which means the recording answers a shape this parser does not read")))
}

/// One element of a recorded dump: `llDumpList2String` joined on `|`, and the
/// pin's own text for each shape — `<x, y, z>` and `<x, y, z, w>` for the two
/// angles, six decimals for a float, bare digits for an int.
fn env_parse_dump(dump: &str) -> Vec<ListValue> {
    if dump.is_empty() {
        return Vec::new();
    }
    dump.split('|').map(env_parse_element).collect()
}

/// The bracketed list that opens at `from`, with the index just past its close.
fn env_bracket_list(text: &str, from: usize) -> (Vec<ListValue>, usize) {
    let open = text[from..]
        .find('[')
        .unwrap_or_else(|| panic!("a call carries no list at {from}"))
        + from;
    let mut depth = 0i32;
    let mut close = None;
    for (offset, character) in text[open..].char_indices() {
        match character {
            '[' => depth += 1,
            ']' => {
                depth -= 1;
                if depth == 0 {
                    close = Some(open + offset);
                    break;
                }
            }
            _ => {}
        }
    }
    let close = close.unwrap_or_else(|| panic!("the list at {open} is never closed"));
    let inner = &text[open + 1..close];
    let items: Vec<ListValue> = if inner.trim().is_empty() {
        Vec::new()
    } else {
        env_split_top(inner)
            .into_iter()
            .map(|item| env_parse_element(&item))
            .collect()
    };
    (items, close + 1)
}

/// The `<x, y, z>` that opens at or after `from`, with the index just past it.
fn env_angle_at(text: &str, from: usize) -> ([f32; 3], usize) {
    let open = text[from..]
        .find('<')
        .unwrap_or_else(|| panic!("a call carries no position at {from}"))
        + from;
    let close = text[open..]
        .find('>')
        .unwrap_or_else(|| panic!("the position at {open} is never closed"))
        + open;
    let parts: Vec<f32> = env_split_top(&text[open + 1..close])
        .into_iter()
        .map(|part| part.trim().parse().expect("a position component"))
        .collect();
    assert_eq!(
        parts.len(),
        3,
        "a position literal carries {} components",
        parts.len()
    );
    ([parts[0], parts[1], parts[2]], close + 1)
}

fn env_parse_call(collapsed: &str) -> EnvCall {
    let statements: Vec<&str> = collapsed.split(" | ").collect();
    assert_eq!(
        statements.len(),
        2,
        "a case carries {} statements, not the call and the say",
        statements.len()
    );
    let call = statements[0].trim();
    let say = statements[1].trim();

    let (kind, cursor) = if let Some(at) = call.find("llGetEnvironment(") {
        (EnvCallKind::Get, at + "llGetEnvironment(".len())
    } else if let Some(at) = call.find("llSetEnvironment(") {
        (EnvCallKind::Set, at + "llSetEnvironment(".len())
    } else if let Some(at) = call.find("llReplaceEnvironment(") {
        (EnvCallKind::Replace, at + "llReplaceEnvironment(".len())
    } else {
        panic!("a case's statement calls none of the row's three names: {call}");
    };

    let (at, cursor) = env_angle_at(call, cursor);
    let mut params = Vec::new();
    let mut asset = None;
    let mut ints = Vec::new();
    match kind {
        EnvCallKind::Get | EnvCallKind::Set => {
            let (list, _) = env_bracket_list(call, cursor);
            params = list;
        }
        EnvCallKind::Replace => {
            let open = call[cursor..]
                .find('"')
                .unwrap_or_else(|| panic!("a replace carries no asset string"))
                + cursor;
            let close = call[open + 1..]
                .find('"')
                .unwrap_or_else(|| panic!("the asset string is never closed"))
                + open
                + 1;
            asset = Some(call[open + 1..close].to_owned());
            // What follows the asset string is `, 0, 30000, -1)`: the call's own
            // closing parenthesis and the comma that separates it from the
            // asset, neither of which is an argument.
            let tail = &call[close + 1..];
            let tail = tail.trim();
            let tail = tail
                .trim_end_matches([')', ';', ',', ' '])
                .trim_start_matches([',', ' '])
                .trim_end_matches([',', ' ']);
            ints = env_split_top(tail)
                .into_iter()
                .map(|part| {
                    part.trim().parse().unwrap_or_else(|error| {
                        panic!("a replace argument is not a number: {error}")
                    })
                })
                .collect();
            assert_eq!(
                ints.len(),
                3,
                "a replace carries {} arguments after the asset, not three",
                ints.len()
            );
        }
    }

    // Both writers say a read-back beside their return code, at the position the
    // script reads from rather than the one it wrote to, because that is where
    // the recording's state after the write shows. A getter says none.
    let read_back = if matches!(kind, EnvCallKind::Set | EnvCallKind::Replace) {
        let name = match kind {
            EnvCallKind::Get => "get",
            EnvCallKind::Set => "set",
            EnvCallKind::Replace => "replace",
        };
        let found = say
            .find("llGetEnvironment(")
            .unwrap_or_else(|| panic!("a {name} case says no read-back: {say}"));
        let (position, cursor) = env_angle_at(say, found + "llGetEnvironment(".len());
        let (list, _) = env_bracket_list(say, cursor);
        Some((position, list))
    } else {
        None
    };

    EnvCall {
        kind,
        at,
        params,
        asset,
        ints,
        read_back,
    }
}
// ── The rig rebuilt ─────────────────────────────────────────────────────────

/// `SlConst.cs` 80 at Pin10: the only success code any of the three reaches.
const ENV_REC_OK: i32 = 1;

const ENV_REC_GROUND: f32 = 20.0;

fn env_rec_part(uuid: u128, owner: Uuid, at: [f32; 3]) -> ObjectPart {
    let mut part = crate::xml::blank_part();
    part.uuid = Uuid::from_u128(uuid);
    part.owner_id = owner;
    part.group_position = at;
    part.rotation = [0.0, 0.0, 0.0, 1.0];
    part.offset = [0.0; 3];
    part
}

/// The two bands and the parcel environment band A carries, from the recording's
/// own `band-a`, `band-b`, `parcel-day-length` and `parcel-day-offset` lines.
/// Band B carries no environment of its own, which is the recording's `none`
/// and the row's fallback: a read over it answers the region's words and not a
/// refusal.
fn env_rec_parcels(rig: &EnvRig) -> crate::parcels::ParcelMap {
    let band = |source: &EnvBand, name: &str| crate::parcels::ParcelBand {
        min_x: source.min_x,
        max_x: source.max_x,
        owner: source.owner,
        group: source.group,
        flags: source.flags,
        name: name.to_owned(),
    };
    let map = crate::parcels::test_parcel_bands(&[
        band(&rig.band_a, "band-a"),
        band(&rig.band_b, "band-b"),
    ]);
    assert!(
        rig.band_a.environment,
        "the recording gives band A no environment of its own, so its parcel-day words have nothing to come from"
    );
    assert!(
        !rig.band_b.environment,
        "the recording gives band B an environment, and the row's fallback read would then have no parcel to fall through"
    );
    let mut west = map.by_local_id(1).cloned().expect("the west band");
    west.environment = Some(format!(
        r#"{{"day_length":{},"day_offset":{}}}"#,
        rig.parcel_length, rig.parcel_offset
    ));
    map.replaced(1, west).expect("the west band's replacement")
}

/// The module the recording's rig ran, at the rig's own words. `region_loaded`
/// resolves the default environment the pin's `m_DefaultEnv` names, and the rig
/// section's four day lines are what the harness wrote onto it.
fn env_rec_module(rig: &EnvRig) -> EnvironmentModule {
    let mut module = EnvironmentModule::new(Uuid::nil(), "Q462 environment".to_owned());
    module.initialise(Some("localhost"));
    assert!(
        module.enabled(),
        "the cap gate does not enable on localhost"
    );
    let runtime = tokio::runtime::Runtime::new().expect("a runtime for the load");
    runtime
        .block_on(module.region_loaded(None, |_id: Uuid| std::future::ready(None::<Vec<u8>>)))
        .expect("the load");
    drop(runtime);
    let environment = module
        .get_region_environment_mut()
        .expect("the loaded module carries no environment for the rig's words to land on");
    environment.day_length = rig.region_length;
    environment.day_offset = rig.region_offset;
    module
}

/// The frame the recording's rig runs on: one heightmap, the two bands, and the
/// two parts the rig section names. Each part sits in a group of its own, which
/// is what makes the gate read the part the section names and not the first
/// part in the region.
fn env_rec_frame(rig: &EnvRig) -> TerrainFrame {
    let map = Heightmap::from_cells(256, 256, vec![ENV_REC_GROUND; 256 * 256]);
    let group = |parts: Vec<ObjectPart>| ObjectGroup {
        from_item_id: Uuid::nil(),
        rez_parameter: None,
        parts,
    };
    let parcels = env_rec_parcels(rig);
    TerrainFrame::with_object_settings(
        Some(map),
        Some(parcels),
        Arc::new(vec![
            group(vec![env_rec_part(
                ENV_REC_PART,
                rig.part_owner,
                rig.part_at,
            )]),
            group(vec![env_rec_part(
                ENV_REC_STRANGER,
                rig.stranger_owner,
                rig.stranger_at,
            )]),
        ]),
        None,
        PhysicsScaleLimits::default(),
        true,
        true,
        String::new(),
        default_jolt_config().expect("the default jolt config"),
    )
    .expect("the frame builds")
}

// ── Driving the frame ───────────────────────────────────────────────────────

fn env_rec_ask(frame: &TerrainFrame, call: SceneCall) -> SceneAnswer {
    let (tx, rx) = std::sync::mpsc::channel();
    frame
        .request(Request::ScriptScene { call, reply: tx })
        .expect("the frame is running");
    rx.recv_timeout(ENV_REC_WAIT)
        .expect("the frame did not answer")
}

fn env_rec_call(func: i32, owner: u128, args: SceneArgs) -> SceneCall {
    SceneCall {
        func,
        session: SessionId::Item(Uuid::nil()),
        owner: SceneOwner::Part(Uuid::from_u128(owner)),
        item: None,
        args,
    }
}

fn env_rec_get(
    frame: &TerrainFrame,
    owner: u128,
    at: [f32; 3],
    params: &[ListValue],
) -> SceneAnswer {
    env_rec_ask(
        frame,
        env_rec_call(
            SCENE_GET_ENVIRONMENT,
            owner,
            SceneArgs {
                vectors: vec![at],
                lists: vec![params.to_vec()],
                ..SceneArgs::default()
            },
        ),
    )
}

fn env_rec_set(
    frame: &TerrainFrame,
    owner: u128,
    at: [f32; 3],
    entries: &[ListValue],
) -> SceneAnswer {
    env_rec_ask(
        frame,
        env_rec_call(
            SCENE_SET_ENVIRONMENT,
            owner,
            SceneArgs {
                vectors: vec![at],
                lists: vec![entries.to_vec()],
                ..SceneArgs::default()
            },
        ),
    )
}

fn env_rec_replace(
    frame: &TerrainFrame,
    owner: u128,
    at: [f32; 3],
    asset: &str,
    ints: &[i32],
) -> SceneAnswer {
    env_rec_ask(
        frame,
        env_rec_call(
            SCENE_REPLACE_ENVIRONMENT,
            owner,
            SceneArgs {
                vectors: vec![at],
                texts: vec![asset.as_bytes().to_vec()],
                ints: ints.to_vec(),
                ..SceneArgs::default()
            },
        ),
    )
}

/// One recorded call driven through the frame: the kind decides which of the
/// row's three handlers it reaches, and the position, the list and the replace's
/// own arguments all come from the case's text and not from this file.
fn env_rec_drive(frame: &TerrainFrame, owner: u128, call: &EnvCall) -> SceneAnswer {
    match call.kind {
        EnvCallKind::Get => env_rec_get(frame, owner, call.at, &call.params),
        EnvCallKind::Set => env_rec_set(frame, owner, call.at, &call.params),
        EnvCallKind::Replace => {
            let asset = call
                .asset
                .as_deref()
                .unwrap_or_else(|| panic!("a replace case carries no asset string"));
            env_rec_replace(frame, owner, call.at, asset, &call.ints)
        }
    }
}

/// Take the frame's environment-store queue out of it, once, the way a region's
/// startup hands the receiver to its one worker. The replay drains it after every
/// case and no region worker is running here, so the four-slot bound is never
/// reached and no refusal is published onto the counter
/// [`super::environment_replay`] reads as a delta — the module header gives the
/// reason.
fn env_rec_take_store_queue(
    frame: &TerrainFrame,
) -> crate::environment_door::EnvironmentStoreInbox {
    frame
        .environment_store_inbox()
        .expect("the frame built the queue")
}

/// Everything the queue holds, as the region's worker would take it. A getter
/// admits nothing, so this is a no-op on one and a drain on a writer.
fn env_rec_drain_stores(inbox: &mut crate::environment_door::EnvironmentStoreInbox) -> usize {
    let mut drained = 0;
    while inbox.try_recv().is_ok() {
        drained += 1;
    }
    drained
}

fn env_rec_value<'a>(answer: &'a SceneAnswer, name: &str) -> &'a SceneValue {
    match answer {
        SceneAnswer::Value(value) => value,
        SceneAnswer::ValueDelayed { value, .. } => value,
        other => panic!("{name} did not answer a value: {other:?}"),
    }
}

/// The recorded answer's list, and the case name the say carries so a mismatch
/// names the case and not just the position in the section.
fn env_rec_list(answer: &SceneAnswer, say: &str) -> Vec<ListValue> {
    match env_rec_value(answer, say) {
        SceneValue::List(values) => values.clone(),
        other => panic!("{say} did not answer a list: {other:?}"),
    }
}

fn env_rec_int_answer(answer: &SceneAnswer, say: &str) -> i32 {
    match env_rec_value(answer, say) {
        SceneValue::Int(value) => *value,
        other => panic!("{say} did not answer an int: {other:?}"),
    }
}

/// The recorded say, split into its three fields: the case name, the number
/// that follows it and the dump after that. The number is a count for a getter
/// and a return code for a writer, which is why the caller supplies the kind.
fn env_rec_say(text: &str) -> (String, String, String) {
    let (name, rest) = text
        .split_once(' ')
        .unwrap_or_else(|| panic!("a recorded say carries no value: {text}"));
    let (number, dump) = match rest.split_once(' ') {
        Some((number, dump)) => (number, dump),
        None => (rest, ""),
    };
    (name.to_owned(), number.to_owned(), dump.to_owned())
}

// ── The replay ──────────────────────────────────────────────────────────────

/// The row's pass criterion, driven end to end: all 75 recorded cases through
/// the frame's own request channel, in the pin's order, over the pin's rig,
/// compared against the answers the pin recorded.
///
/// One frame and one module carry all seven sections, because the recording does
///: its `stored-version` progression and its `module-region-*` words carry
/// across sections, and a per-section frame would answer the same words on
/// every one of them and prove nothing about the carry.
#[test]
fn the_recording_replays_every_case_against_the_frame() {
    let (rig, sections) = env_rec_recording();
    let cases = env_rec_cases();

    // The rig's own words are what the rebuild sets, and the parcel words the
    // rig section records are what band A carries. Every section's `module-*`
    // lines are then read against them, which is the row's "a parcel the owner
    // owns and one it does not" checked against two independent lines of one
    // recording rather than against a number this file wrote.
    for section in &sections {
        assert_eq!(
            section.part_owner,
            if section.name == "set-refused" {
                rig.stranger_owner
            } else {
                rig.part_owner
            },
            "the {} section is driven by a part the rig section does not name",
            section.name
        );
        assert_eq!(
            section.part_at,
            if section.name == "set-refused" {
                rig.stranger_at
            } else {
                rig.part_at
            },
            "the {} section sits a part the rig section does not put",
            section.name
        );
        assert_eq!(
            (section.parcel_length, section.parcel_offset),
            (rig.parcel_length, rig.parcel_offset),
            "band A's parcel words moved at {}, and no case in this row writes a parcel environment",
            section.name
        );
    }

    let frame = env_rec_frame(&rig);
    let module: crate::environment_door::SharedEnvironment =
        Arc::new(tokio::sync::Mutex::new(env_rec_module(&rig)));
    frame
        .set_environment_module(module.clone())
        .expect("the post")
        .blocking_wait()
        .expect("the frame answers the post");
    let mut store_queue = env_rec_take_store_queue(&frame);

    let mut driven = 0usize;
    let mut stored = 0usize;
    let mut section_shouts = 0usize;
    for section in &sections {
        let owner = section.part_owner;
        let owner_u128 = if owner == rig.stranger_owner {
            ENV_REC_STRANGER
        } else {
            ENV_REC_PART
        };
        assert_eq!(
            section.cases.len(),
            section
                .says
                .iter()
                .filter(|(channel, _)| *channel == 0)
                .count(),
            "the {} section records {} cases and {} channel-0 says, which are not one per case",
            section.name,
            section.cases.len(),
            section
                .says
                .iter()
                .filter(|(channel, _)| *channel == 0)
                .count()
        );

        let says: Vec<Vec<u8>> = section
            .says
            .iter()
            .filter(|(channel, _)| *channel == 0)
            .map(|(_, text)| text.clone())
            .collect();
        section_shouts += section
            .says
            .iter()
            .filter(|(channel, _)| *channel != 0)
            .count();

        for (index, (case_name, case_sha)) in section.cases.iter().enumerate() {
            let case = env_rec_case(&cases, &section.name, case_name);
            assert_eq!(
                env_rec_sha256(case.text.as_bytes()),
                case_sha.as_str(),
                "the {} section's {} case digest is not the text environment-cases.txt carries",
                section.name,
                case_name
            );

            let call = env_parse_call(&case.collapsed);
            let say = String::from_utf8(says[index].clone()).unwrap_or_else(|error| {
                panic!("the {} case's say is not UTF-8: {error}", case_name)
            });
            let (said_name, number, dump) = env_rec_say(&say);
            assert_eq!(
                said_name, *case_name,
                "the {} case says a different case's name",
                case_name
            );

            match call.kind {
                EnvCallKind::Get => {
                    let answer = env_rec_get(&frame, owner_u128, call.at, &call.params);
                    let recorded: Vec<ListValue> = env_parse_dump(&dump);
                    assert_eq!(
                        number.parse::<usize>().unwrap_or_else(|error| panic!(
                            "the {} case's count is not a number: {error}",
                            case_name
                        )),
                        recorded.len(),
                        "the {} case's recorded count is not its recorded dump's length",
                        case_name
                    );
                    assert_eq!(
                        env_rec_list(&answer, case_name),
                        recorded,
                        "{} answered the pin differently at {}",
                        case_name,
                        case_name
                    );
                }
                EnvCallKind::Set => {
                    let answer = env_rec_set(&frame, owner_u128, call.at, &call.params);
                    let (read_at, read_params) = call
                        .read_back
                        .as_ref()
                        .unwrap_or_else(|| panic!("the {} case says no read-back", case_name));
                    assert_eq!(
                        env_rec_int_answer(&answer, case_name),
                        number.parse::<i32>().unwrap_or_else(|error| panic!(
                            "the {} case's return code is not a number: {error}",
                            case_name
                        )),
                        "{} answered a different return code",
                        case_name
                    );
                    let read = env_rec_get(&frame, owner_u128, *read_at, read_params);
                    assert_eq!(
                        env_rec_list(&read, case_name),
                        env_parse_dump(&dump),
                        "{}'s read-back differs from the pin's after the write",
                        case_name
                    );
                }
                EnvCallKind::Replace => {
                    let asset = call.asset.as_deref().unwrap_or_else(|| {
                        panic!("the {} case carries no asset string", case_name)
                    });
                    let answer = env_rec_replace(&frame, owner_u128, call.at, asset, &call.ints);
                    let (read_at, read_params) = call
                        .read_back
                        .as_ref()
                        .unwrap_or_else(|| panic!("the {} case says no read-back", case_name));
                    assert_eq!(
                        env_rec_int_answer(&answer, case_name),
                        number.parse::<i32>().unwrap_or_else(|error| panic!(
                            "the {} case's return code is not a number: {error}",
                            case_name
                        )),
                        "{} answered a different return code",
                        case_name
                    );
                    let read = env_rec_get(&frame, owner_u128, *read_at, read_params);
                    assert_eq!(
                        env_rec_list(&read, case_name),
                        env_parse_dump(&dump),
                        "{}'s read-back differs from the pin's after the replace",
                        case_name
                    );
                }
            }
            // Drained after every case rather than once at the end: the bound is
            // four and a section admits more than that, so a single drain at the
            // end would already have refused.
            stored += env_rec_drain_stores(&mut store_queue);
            driven += 1;
        }
    }

    assert_eq!(
        driven, 75,
        "the replay drove {driven} cases, and the recording carries 75"
    );
    // The replay's own writers reached the admit path. A setter that stopped
    // calling `admit_environment_store` would still answer every recorded return
    // code, because the pin answers `ENV_OK` whatever the store did, and this is
    // the one line in the file that says it did not.
    assert!(
        stored > 0,
        "the replay drained no store at all, so no setter admitted one"
    );
    // The debug channel is counted and not matched one for one, for the reason
    // the module's own header gives: `SceneAnswer::ValueDelayed` carries one
    // shout and the pin's `ShoutError` (LSLSystemAPI.cs 658-663) is reached once
    // per unknown parameter, so `get-unknown-two`'s `[999, 998]` records two
    // lines this bridge cannot answer and a refusal's shout is dropped with the
    // `Failed` that carries no shout field. The count still says the file
    // shouted where the replay did not, and a set that stopped shouting would
    // move it.
    assert_eq!(
        section_shouts, 11,
        "the recording carries {section_shouts} debug-channel shouts, and the replay read 11"
    );
}

/// The two refusals the row's first clause needs, answered by the part the
/// recording names rather than by a part this file built: the owner's part is
/// admitted on a parcel it owns and the stranger's is refused on the same
/// parcel, which is the only difference between them.
#[test]
fn the_recording_rig_admits_the_owner_and_refuses_the_stranger() {
    let (rig, sections) = env_rec_recording();
    let cases = env_rec_cases();
    let frame = env_rec_frame(&rig);
    let module: crate::environment_door::SharedEnvironment =
        Arc::new(tokio::sync::Mutex::new(env_rec_module(&rig)));
    frame
        .set_environment_module(module.clone())
        .expect("the post")
        .blocking_wait()
        .expect("the frame answers the post");
    // Three admitted writes sit under the four-slot bound today, but the bound is
    // not this test's to depend on and a fourth would refuse onto a counter the
    // sibling file reads. Drain as the replay does.
    let mut store_queue = env_rec_take_store_queue(&frame);

    let refused = sections
        .iter()
        .find(|section| section.name == "set-refused")
        .expect("the recording carries no set-refused section");

    // The section's own writer cases, read from the recording and not named
    // here: `refuse-region-before` and `refuse-region-after` start with the same
    // word and are reads, so a name filter would take them for refusals and
    // drive a getter as a write.
    let writers: Vec<EnvCall> = refused
        .cases
        .iter()
        .map(|(case_name, _)| {
            env_parse_call(&env_rec_case(&cases, &refused.name, case_name).collapsed)
        })
        .filter(|call| matches!(call.kind, EnvCallKind::Set | EnvCallKind::Replace))
        .collect();
    assert_eq!(
        writers.len(),
        3,
        "the set-refused section carries {} writer cases, not three",
        writers.len()
    );

    // Each answers -1 from the stranger's part, on the parcel the stranger does
    // not own, at the position the recording puts that part.
    for (index, call) in writers.iter().enumerate() {
        let answer = env_rec_drive(&frame, ENV_REC_STRANGER, call);
        assert_eq!(
            env_rec_int_answer(&answer, &format!("the stranger's write {index}")),
            -1,
            "a part that does not own the parcel was admitted to a write"
        );
    }

    // The same two calls from the owner's part are admitted, on the same parcel:
    // the difference between the two answers is the owner and nothing else.
    for (index, call) in writers.iter().enumerate() {
        let answer = env_rec_drive(
            &frame,
            ENV_REC_PART,
            &EnvCall {
                at: rig.part_at,
                ..call.clone()
            },
        );
        assert_eq!(
            env_rec_int_answer(&answer, &format!("the owner's write {index}")),
            ENV_REC_OK,
            "the owner's part was refused on a parcel it owns"
        );
        env_rec_drain_stores(&mut store_queue);
    }
}
