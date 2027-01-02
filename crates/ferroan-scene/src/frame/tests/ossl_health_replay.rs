// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

//! `ossl-health` (Q532, P4.G18.3) replayed against the pin.
//!
//! The recording is `fixtures/script-oracle/ossl-health.txt`, written by
//! `tools/script-oracle/Sets/OsslHealth.cs` at Pin10 over eleven sections and
//! nine `.lsl` inputs, and this file is its replay: every section runs the
//! script the pin ran, on the gate the pin ran, over one vulnerable presence,
//! and every line the pin recorded is compared. What the recording cannot
//! carry, the unit proof in [`super::ossl_health`] carries beside it.
//!
//! # The rig is a raw `Scene`, and that is a choice with three reasons
//!
//! The six handlers are `Scene` methods, so the rig is the raw [`Scene`]
//! [`super::health_damage`] builds and not a live [`TerrainFrame`].
//!
//! * **A live frame would move the health the recording pins.** The frame's own
//!   loop runs `heartbeat_end` every frame, and `RegionHeartbeatEnd`'s heal
//!   block (`ScenePresence.cs` 1344-1358, held at `crates/ferroan-scene/src/
//!   frame.rs` 34968-34986) calls [`AvatarHealth::heal_tick`] on every presence
//!   whose health is not at 100. The pin's harness pumps the script engine and
//!   no region update, so its `sp.Health` read is the stored value and no tick
//!   has touched it; a live frame here would answer a tick later than the read
//!   the recording names. Q474 met the same wall and met it the same way
//!   (`damage_health_replay.rs`'s `dh_worn_scene`).
//! * **A raw scene has no frame to route a call to**, so the script thread gets
//!   this file's [`OhBridge`] instead of the frame's `FrameBridge`
//!   (`frame/scene_state.rs` 1258). The bridge
//!   hands the call to the thread that owns the scene over a channel and waits
//!   for the answer, which is the shape the pin's own harness has — the script
//!   thread blocks in the shim and the region answers — and it keeps the scene
//!   out of the bridge, so no `Arc` cycle runs scene, thread, bridge, scene.
//! * **The door's wait is the one thing the raw rig cannot witness.** The two
//!   damage-reaching calls hand [`Scene::raise_damage_worn`] the script
//!   thread's own id, so `may_wait_for` reads false and the batch lands
//!   inline. That is the row's first recorded divergence (`docs/found/Q532.md`,
//!   bullet 1) and it is observable here only as the absence of a wait: a worn
//!   `on_damage` handler's `llAdjustDamage` would land after the batch. The
//!   second (bullet 2) is not observable here at all, because it is about a
//!   refusal the pin's own deferred shims swallow. No
//!   section of this recording wears a prim, because the pin's harness seats no
//!   attachment either, so the wait is not on trial in any of them.
//!
//! # What a live frame would witness, and what stands in for it
//!
//! * **The `send` lines, off a seated viewer and not off a frame.** An
//!   unseated `Scene::send` finds no viewer and drops the packet, which is why
//!   Q474's replay compares its sends on the lane rig and not on the raw one.
//!   This rig seats one instead: [`oh_seat_viewer`] attaches an open-circuit
//!   viewer through the frame's own `Request::Attach`, the shape Q519's
//!   `attach_terrain_viewer` uses in the sibling replay, and every driven
//!   section compares what its run left on that feed against what the pin
//!   recorded — the `sends` count and each `send` value, the zero the two gate
//!   sections record, and nothing for the two that move no health and so carry
//!   no `sends` line at all. A frame is still not what witnesses them: seating
//!   a viewer adds no loop, so the health the first bullet names does not move.
//!   The parse-time tie stands beside the comparison — every `send` of a
//!   section equals that section's own `health` line — so the number the pin
//!   sent, the number the presence holds and the number the feed carries are
//!   one number.
//! * **The `status` lines.** `SchedulerHarness.StatusOf`
//!   (`Tests/InWorldz.Phlox.Tests/SchedulerHarness.cs` 347-351 at Pin10) writes
//!   the pin scheduler's own seven-field record — `Found`, `RunState`,
//!   `Enabled`, `GeneralEnable`, `LocalDisable`, `queued`, `terminated`.
//!   Ferroan's script thread keeps no status record and this row does not add
//!   one, so the replay checks the record's shape and ties its `RunState=`
//!   field to the section's own `state` line. The one field it reads further is
//!   the last, and only in the two gate sections, where it carries the pin's
//!   refusal text and is compared against what Ferroan stopped on: Q519's
//!   `ossl_terrain_replay.rs` 443-447 reads the same field the same way, and
//!   1671-1674 compares it to the outcome a run gave. Everywhere else the
//!   refusal is witnessed by `state`, by the says and by the health instead.
//! * **The parcel half of `osCauseDamage`'s admission.** Every section reaches
//!   the branch through `RegionSettings.AllowDamage` and none carries a parcel
//!   whose mask holds the bit, which is the pin harness's own land channel
//!   (`docs/found/Q532.md`, bullet 7). The replay sets the region flag the
//!   recording names and reads no parcel. The unit rig in `ossl_health.rs`
//!   seats a parcel map and proves that half.
//!
//! The pin is `7dbaf74dd6d4c520d31875b7e37a31fade29323a` (REFERENCES.md,
//! `OpenSim-Tranquillity`), and every C# line number above was read in the
//! clean pinned checkout REFERENCES.md names.

use super::*;
use crate::health::HEALTH_DEFAULT;
use ferroan_scripting::{DEBUG_CHANNEL, RegionNote, SceneBridge, StartRouting};
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};

/// The pin the recording is of (REFERENCES.md, `OpenSim-Tranquillity`).
const OH_PIN: &str = "7dbaf74dd6d4c520d31875b7e37a31fade29323a";

/// The longest the replay waits for a session to settle or a call to be
/// answered. The pin's own settle is a bound pump plus a fixed 500 ms window
/// (`OsslHealth.cs` 554-560); this is the ceiling on the whole of one section.
const OH_WAIT: Duration = Duration::from_secs(60);

/// The region clock the drive starts at, as Q474's drive does.
const OH_BASE_MS: u64 = 5_000;

/// The part and the item the rig rezzes on. The pin gives each role its own
/// part uuid (`OsslHealth.cs` 136-140) and the harness picks the item's
/// (`h.RezScript`, `OsslHealth.cs` 541), and the recording prints neither, so
/// one pair serves every section here — each section gets a fresh scene. The
/// values take the shape the repo's rig ids take: the high bits name the row
/// and the low bits the role (`damage_health_replay.rs` 249-271 does the same
/// and says why). What they print is not the pin's key and is not meant to be.
const OH_PART: u128 = 0x532_0000_0000_0000_0023;
const OH_ITEM: u128 = 0x532_0000_0000_0000_0130;

/// The owner the pin's parts carry (`OsslHealth.cs` 129). A boolean `Allow_`
/// line names no role, so the owner decides nothing in any section here, and
/// the constant is here so the rig is the pin's rig and not a guess at it.
const OH_OWNER: u128 = 0x532_0000_0000_0000_0020;

/// The avatar every section's scripts name: the text the set builds its
/// scripts from (`OsslHealth.cs` 131) and the presence the harness makes
/// (`OsslHealth.cs` 134).
const OH_TARGET: &str = "00000000-0000-0000-0000-000000005321";

/// The two asset keys the gate sections rezz on (`OsslHealthAssetGate` and
/// `OsslHealthAssetSwitch`, `OsslHealth.cs` 195-196), used at 415 and 453. The
/// recording prints
/// no `asset` line, and the key is the one field of a kill shout that differs
/// between the two sections, because they share one script and the shout names
/// `script.Script.AssetId` (`PhloxExecutionScheduler.cs` 3475). So the rig
/// reads the key back out of the pin's own shout, compares it with the
/// constant here and hands the same key to `region_start`, which is what lets
/// the two shouts be compared byte for byte. The key is witnessed twice over:
/// once by this constant against `OsslHealth.cs`, and once by the recording
/// set's own `Require` that the item came up on the asset it asked for
/// (`OsslHealth.cs` 542-544).
const OH_GATE_ASSET_THREAT: &str = "00000000-0000-0000-0000-000000005335";
const OH_GATE_ASSET_SWITCH: &str = "00000000-0000-0000-0000-000000005336";

/// The nine LSL sources the set writes, in `Inputs`' order. The file per source
/// is what ties a recorded `script` line to the bytes a section ran, so an
/// empty file would hash to something and still prove nothing.
const OH_ROLES: [&str; 9] = [
    "damage",
    "healing",
    "healing-floor",
    "set-health",
    "set-health-zero",
    "set-health-rise",
    "heal-rate",
    "readers",
    "gate",
];

/// One recorded section. Every repeated key is a `Vec` rather than a field,
/// because `heal-rate` and `readers` each record more than one.
struct OhSection {
    name: String,
    engine: String,
    /// The section's `[OSSL]` keys as `Name Value`, in the order they were set.
    ossl: Vec<String>,
    allow_damage: Option<bool>,
    invulnerable: Option<bool>,
    scripts: Vec<String>,
    says: Vec<(i32, Vec<u8>)>,
    states: Vec<String>,
    statuses: Vec<String>,
    health: Vec<f32>,
    rates: Vec<f32>,
    amounts: Vec<f32>,
    values: Vec<f32>,
    send_count: Option<usize>,
    sends: Vec<f32>,
}

/// The parsed recording: the pin, the engine and the eleven sections in
/// `Record`'s order.
struct OhRecording {
    pin: String,
    engine: String,
    sections: Vec<OhSection>,
}

impl OhRecording {
    /// One section by name.
    fn section(&self, name: &str) -> &OhSection {
        self.sections
            .iter()
            .find(|section| section.name == name)
            .unwrap_or_else(|| panic!("ossl-health.txt holds no {name} section"))
    }
}

/// The LSL source one role names.
fn oh_lsl(role: &str) -> &'static str {
    match role {
        "damage" => include_str!("../../../../../fixtures/script-oracle/ossl-health-damage.lsl"),
        "healing" => {
            include_str!("../../../../../fixtures/script-oracle/ossl-health-healing.lsl")
        }
        "healing-floor" => {
            include_str!("../../../../../fixtures/script-oracle/ossl-health-healing-floor.lsl")
        }
        "set-health" => {
            include_str!("../../../../../fixtures/script-oracle/ossl-health-set-health.lsl")
        }
        "set-health-zero" => {
            include_str!("../../../../../fixtures/script-oracle/ossl-health-set-health-zero.lsl")
        }
        "set-health-rise" => {
            include_str!("../../../../../fixtures/script-oracle/ossl-health-set-health-rise.lsl")
        }
        "heal-rate" => {
            include_str!("../../../../../fixtures/script-oracle/ossl-health-heal-rate.lsl")
        }
        "readers" => include_str!("../../../../../fixtures/script-oracle/ossl-health-readers.lsl"),
        "gate" => include_str!("../../../../../fixtures/script-oracle/ossl-health-gate.lsl"),
        other => panic!("the recording holds a {other} source this replay does not know"),
    }
}

/// The SHA-256 the set writes for one source, over its bytes and not over its
/// text: `OsslHealthScriptHash` hashes `Encoding.UTF8.GetBytes(source)`
/// (`OsslHealth.cs` 582-583), which is the same bytes the `.lsl` file holds.
fn oh_script_hash(source: &str) -> String {
    use sha2::{Digest, Sha256};
    Sha256::digest(source.as_bytes())
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect()
}

/// The recording, its digest and its nine sources, every tie checked: the
/// digest over the recording's own bytes, the pin, the engine, the eleven
/// sections in `Record`'s order, each section's engine, every `script` line
/// against the SHA-256 of the source the section's role names, every `send`
/// against that section's own `health`, and every `status` record's shape with
/// its `RunState=` field against the section's `state` line.
fn oh_recording() -> OhRecording {
    let bytes = include_bytes!("../../../../../fixtures/script-oracle/ossl-health.txt");
    let digest = include_str!("../../../../../fixtures/script-oracle/ossl-health.sha256");
    assert_eq!(
        oh_sha256(bytes),
        digest.trim(),
        "ossl-health.sha256 does not cover the recording"
    );

    for role in OH_ROLES {
        assert!(
            !oh_lsl(role).is_empty(),
            "the set's {role} source is empty, so its hash proves nothing"
        );
    }

    let text = String::from_utf8(bytes.to_vec()).expect("the recording is UTF-8");
    let mut pin = String::new();
    let mut engine = String::new();
    let mut sections: Vec<OhSection> = Vec::new();

    for line in text.lines() {
        let words: Vec<&str> = line.split_whitespace().collect();
        // The two header lines come before any section, so the section the line
        // belongs to is read inside the arms that have one and not before the
        // match.
        let (key, rest) = match words.split_first() {
            Some((first, rest)) => (*first, rest),
            None => ("", &[] as &[&str]),
        };
        match key {
            "pin" => {
                assert_eq!(rest.len(), 1, "a pin line has extra words: {line}");
                pin = rest[0].to_owned();
            }
            "engine" => {
                assert_eq!(rest.len(), 1, "an engine line has extra words: {line}");
                if sections.is_empty() {
                    engine = rest[0].to_owned();
                } else {
                    oh_current(&mut sections, line).engine = rest[0].to_owned();
                }
            }
            "section" => {
                assert_eq!(rest.len(), 1, "a section line has extra words: {line}");
                sections.push(OhSection {
                    name: rest[0].to_owned(),
                    engine: String::new(),
                    ossl: Vec::new(),
                    allow_damage: None,
                    invulnerable: None,
                    scripts: Vec::new(),
                    says: Vec::new(),
                    states: Vec::new(),
                    statuses: Vec::new(),
                    health: Vec::new(),
                    rates: Vec::new(),
                    amounts: Vec::new(),
                    values: Vec::new(),
                    send_count: None,
                    sends: Vec::new(),
                });
            }
            // `ossl Name Value`, the section's own `[OSSL]` keys as the pin set
            // them, written beside the config the harness runs with: 222-223 for
            // the first allowing section, 392-394 for the last, and the four
            // sites between them (246-247, 271-272, 295-296, 357) the same
            // shape. A name with a space in it would not survive
            // `split_whitespace`, and no OSSL key has one.
            "ossl" => {
                assert_eq!(rest.len(), 2, "an ossl line has extra words: {line}");
                oh_current(&mut sections, line)
                    .ossl
                    .push(format!("{} = {}", rest[0], rest[1]));
            }
            "allow-damage" => {
                oh_current(&mut sections, line).allow_damage =
                    Some(oh_bool(rest, "allow-damage", line))
            }
            "invulnerable" => {
                oh_current(&mut sections, line).invulnerable =
                    Some(oh_bool(rest, "invulnerable", line))
            }
            "script" => {
                assert_eq!(rest.len(), 1, "a script line has extra words: {line}");
                oh_current(&mut sections, line)
                    .scripts
                    .push(rest[0].to_owned());
            }
            "said" => {
                assert_eq!(rest.len(), 2, "a said line has extra words: {line}");
                let channel: i32 = rest[0]
                    .parse()
                    .unwrap_or_else(|error| panic!("the said channel is not a number: {error}"));
                oh_current(&mut sections, line)
                    .says
                    .push((channel, oh_hex_decode(rest[1])));
            }
            "state" => {
                assert_eq!(rest.len(), 1, "a state line has extra words: {line}");
                oh_current(&mut sections, line)
                    .states
                    .push(rest[0].to_owned());
            }
            "status" => {
                // The record is taken whole and not counted here: its seventh
                // field, `terminated=`, carries the pin's own refusal text and
                // the spaces in it (`ossl-terrain.txt` 108), so a killed
                // script's status line is many words and a waiting one's is
                // seven. It is read off the line's own tail and not off `rest`,
                // which `split_whitespace` above built: upstream's threat text
                // carries two spaces after "denied." and folding them into one
                // would break the tie both gate sections draw between this
                // record and their hex-decoded kill shout, which keeps both.
                // `ossl_terrain_replay.rs` 315-317 splits its one free-text
                // field the same way, for the same reason.
                assert!(!rest.is_empty(), "a status line has no record: {line}");
                let record = line.split_once(' ').map_or(line, |(_, tail)| tail);
                oh_current(&mut sections, line)
                    .statuses
                    .push(record.to_owned());
            }
            "health" => oh_current(&mut sections, line)
                .health
                .push(oh_float(rest, "health", line)),
            "heal-rate" => {
                oh_current(&mut sections, line)
                    .rates
                    .push(oh_float(rest, "heal-rate", line))
            }
            "amount" => oh_current(&mut sections, line)
                .amounts
                .push(oh_float(rest, "amount", line)),
            "value" => oh_current(&mut sections, line)
                .values
                .push(oh_float(rest, "value", line)),
            "sends" => {
                oh_current(&mut sections, line).send_count = Some(oh_count(rest, "sends", line))
            }
            "send" => oh_current(&mut sections, line)
                .sends
                .push(oh_float(rest, "send", line)),
            other => panic!("unknown line in ossl-health.txt: {other:?}"),
        }
    }

    assert_eq!(
        pin, OH_PIN,
        "ossl-health.txt is not the recording at the pin"
    );
    assert_eq!(engine, "InWorldz.Phlox", "the recording ran on {engine}");
    assert_eq!(
        sections
            .iter()
            .map(|section| section.name.as_str())
            .collect::<Vec<_>>(),
        [
            "scene",
            "damage",
            "healing",
            "healing-floor",
            "set-health",
            "set-health-zero",
            "set-health-rise",
            "heal-rate",
            "readers",
            "gate-threat",
            "gate-switch-off",
        ],
        "ossl-health.txt's sections are not the set's eleven in Record's order"
    );
    for section in &sections {
        assert_eq!(
            section.engine, "InWorldz.Phlox",
            "the {} section ran on {}",
            section.name, section.engine
        );
        assert_eq!(
            section.sends.len(),
            section.send_count.unwrap_or(0),
            "the {} section's send lines do not match its sends count",
            section.name
        );
        // The tie the `send` witness rests on: what the pin sent is what the
        // section recorded the presence holding. It belongs to the six sections
        // that send a health and not to all eleven, because five send none, and
        // the five are not one kind. Three — `scene`, `gate-threat` and
        // `gate-switch-off` — attach a client and record `sends 0`: the scene
        // section makes no call, and a refusal leaves the presence untouched,
        // which is the point of the two gate sections. The other two, `heal-rate`
        // and `readers`, carry no `sends` line at all, because neither moves the
        // health — one writes the rate and reads it back, the other only reads —
        // so there is no health update for a client to be sent, and both bind the
        // harness's client to `_` and never call the writer (`OsslHealth.cs`
        // 338-376). A recorded health is therefore not what separates the five:
        // four of them record one and only `heal-rate` does not. Requiring a send
        // unconditionally made every test in this file fail here rather than at
        // the section it names, because this loop is in the loader all twelve
        // call.
        if !section.sends.is_empty() {
            let recorded = section.health.first().copied().unwrap_or_else(|| {
                panic!(
                    "the {} section sent a health and recorded none",
                    section.name
                )
            });
            for (index, sent) in section.sends.iter().enumerate() {
                assert_eq!(
                    *sent, recorded,
                    "the {} section's send {index} is not the health it recorded",
                    section.name
                );
            }
        }
        // The status record's shape, and its `RunState` against the state line
        // beside it. The other six fields are the pin scheduler's own and
        // Ferroan keeps no record to compare them with, so only the two gate
        // sections read one of them further, for the refusal text it carries.
        for (index, status) in section.statuses.iter().enumerate() {
            let fields: Vec<&str> = status.split(' ').collect();
            // Seven fields and no fewer: `terminated=` is the last and runs to
            // the end of the line, message and its spaces included, so a killed
            // script's record splits into more than seven tokens and a waiting
            // one's into exactly seven.
            assert!(
                fields.len() >= 7,
                "the {} section's status {index} is not the pin's seven-field record: {status}",
                section.name
            );
            for (field, expected) in fields.iter().zip([
                "Found=",
                "RunState=",
                "Enabled=",
                "GeneralEnable=",
                "LocalDisable=",
                "queued=",
                "terminated=",
            ]) {
                assert!(
                    field.starts_with(expected),
                    "the {} section's status {index} field {field:?} is not {expected:?}",
                    section.name
                );
            }
            let recorded = fields[1]
                .strip_prefix("RunState=")
                .unwrap_or_else(|| panic!("the status record has no RunState field"));
            assert_eq!(
                Some(recorded),
                section.states.get(index).map(String::as_str),
                "the {} section's status {index} names a different run state than its state line",
                section.name
            );
        }
    }
    OhRecording {
        pin,
        engine,
        sections,
    }
}

/// The section the parse is filling. Every line but the two header ones belongs
/// to the section above it.
fn oh_current<'a>(sections: &'a mut [OhSection], line: &str) -> &'a mut OhSection {
    sections
        .last_mut()
        .unwrap_or_else(|| panic!("a ossl-health.txt line before any section: {line}"))
}

/// The one value a two-word line holds, as a bool.
fn oh_bool(rest: &[&str], key: &str, line: &str) -> bool {
    assert_eq!(rest.len(), 1, "a {key} line has extra words: {line}");
    match rest[0] {
        "true" => true,
        "false" => false,
        other => panic!("a {key} line holds {other:?}, not a bool"),
    }
}

/// The one value a two-word line holds, as a count.
fn oh_count(rest: &[&str], key: &str, line: &str) -> usize {
    assert_eq!(rest.len(), 1, "a {key} line has extra words: {line}");
    rest[0]
        .parse()
        .unwrap_or_else(|error| panic!("a {key} count is not a number: {error}"))
}

/// The one value a two-word line holds, as the `F` round-trip float the set
/// writes every health and rate with (`tools/script-oracle/Program.cs` 461's
/// `ToString("R")`).
fn oh_float(rest: &[&str], key: &str, line: &str) -> f32 {
    assert_eq!(rest.len(), 1, "a {key} line has extra words: {line}");
    rest[0]
        .parse()
        .unwrap_or_else(|error| panic!("a {key} value is not a number: {error}"))
}

/// One recorded `said` line's hex, decoded over the **bytes** and not over
/// string offsets.
fn oh_hex_decode(text: &str) -> Vec<u8> {
    let bytes = text.as_bytes();
    assert!(
        bytes.len().is_multiple_of(2),
        "the hex in the recording has a half byte"
    );
    bytes
        .chunks(2)
        .map(|pair| {
            let pair = std::str::from_utf8(pair)
                .unwrap_or_else(|error| panic!("the recording's hex is not ASCII: {error}"));
            u8::from_str_radix(pair, 16)
                .unwrap_or_else(|error| panic!("the recording's hex is not a byte: {error}"))
        })
        .collect()
}

fn oh_sha256(bytes: &[u8]) -> String {
    use sha2::{Digest, Sha256};
    Sha256::digest(bytes)
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect()
}

// ── The rig ──────────────────────────────────────────────────────────────────

/// The scene bridge a raw scene's script thread runs under. The frame installs
/// `FrameBridge`, which routes every call to the frame thread; a raw scene has
/// no frame, and the six handlers are `Scene` methods, so this hands the call
/// to the thread that owns the scene and waits for the answer.
struct OhBridge {
    calls: mpsc::Sender<(SceneCall, mpsc::Sender<SceneAnswer>)>,
}

impl SceneBridge for OhBridge {
    fn call(&self, call: SceneCall) -> SceneAnswer {
        let (reply, answered) = mpsc::channel();
        self.calls
            .send((call, reply))
            .unwrap_or_else(|error| panic!("the replay's scene side is gone: {error}"));
        answered
            .recv()
            .unwrap_or_else(|error| panic!("the replay's scene side dropped the call: {error}"))
    }
}

/// The says one drive handed over, shared between the drive and the comparing
/// thread as Q474's sink log is.
type OhSays = Arc<Mutex<Vec<(i32, Vec<u8>)>>>;

/// The kill a drive ended on, if it ended on one. A gate refusal stops the
/// script (D181), so the two gate sections expect one and the other nine must
/// not produce one.
type OhKilled = Arc<Mutex<Option<String>>>;

/// A scene holding the pin's part with one LSL item aboard, one vulnerable
/// presence at [`OH_TARGET`], the gate the section's own `[OSSL]` keys build and
/// the region flag the section records.
fn oh_scene(ossl: &[String], allow_damage: bool, vulnerable: bool) -> Scene {
    let mut part = crate::xml::blank_part();
    part.uuid = Uuid::from_u128(OH_PART);
    part.owner_id = Uuid::from_u128(OH_OWNER);
    part.group_position = [128.0, 128.0, 25.0];
    part.shape.scale = [1.0, 1.0, 1.0];
    let mut row = crate::xml::blank_item(1);
    row.item_id = Uuid::from_u128(OH_ITEM);
    row.inv_type = INV_TYPE_LSL;
    row.asset_type = ASSET_TYPE_LSL_TEXT;
    row.running = true;
    part.items.push(row);
    let group = ObjectGroup {
        from_item_id: Uuid::nil(),
        rez_parameter: None,
        parts: vec![part],
    };
    let mut scene = object_scene(
        vec![group],
        crate::culling::settings(true, true, 5000.0, 32.0),
    );
    let ini = oh_ini(ossl);
    let config = Config::parse(&ini).expect("the section's config parses");
    scene.ossl = Arc::new(OsslGate::new(&config).expect("the section's gate reads"));
    scene.allow_damage = allow_damage;
    let mut avatar = Avatar::new(oh_agent(), pose_at([0.0, 0.0, 22.0]), false, serials());
    // `ScenePresence.cs` 598: a presence starts invulnerable and the door's
    // guard at 5822 takes the batch. The `scene` section records the default
    // and the ten below it record the false direction, which is what
    // `OsslHealthVulnerable` (`OsslHealth.cs` 516-523) writes, so the rig takes
    // the direction the section names.
    if vulnerable {
        avatar.health.set_invulnerable(false);
    }
    scene.presences.insert(oh_agent(), avatar);
    scene
}

/// The region ini one section's `ossl` lines build, so the gate Ferroan runs is
/// the gate the pin ran and the two cannot drift. An empty list is the shipped
/// stance, which is what a config with no `[OSSL]` key reads.
fn oh_ini(ossl: &[String]) -> String {
    let mut out =
        String::from("[Startup]\nphysics = Jolt\n\n\n[InWorldz.Phlox]\nChatThrottle = false\n");
    if ossl.is_empty() {
        return out;
    }
    out.push_str("[OSSL]\n");
    for line in ossl {
        out.push_str(line);
        out.push('\n');
    }
    out
}

fn oh_agent() -> Uuid {
    try_parse_uuid(OH_TARGET).expect("the recording's target key parses")
}

/// The run one section's script makes, and what it handed over: its says in
/// order and the kill it ended on, if any.
///
/// The script runs on the thread's own region start, the entry the frame's
/// request runs, while a driver pump stands in for the pin's harness pump and
/// the calling thread answers the scene calls the script makes. That is the
/// pin's shape: `OsslHealthSettle` (`OsslHealth.cs` 554-560) pumps until the
/// session reads `Waiting` and then holds a fixed window, and the drive here
/// runs to the same two states plus the `Killed` a refusal ends on.
///
/// `refused` is what the recording says of this section's own `state` line, and
/// it is the only input that lets the start's answer be an error: a section the
/// pin ran must start here too. The eight arguments are the one section's
/// own facts — what it is rezzed under, what it says and what it ended on —
/// and the crate's other many-argument builders carry the same scoped allow.
#[allow(clippy::too_many_arguments)]
fn oh_run(
    scene: &mut Scene,
    thread: &Arc<ScriptThread>,
    source: &str,
    asset: Uuid,
    what: &str,
    refused: bool,
    says: &OhSays,
    killed: &OhKilled,
) {
    let (tx, calls) = mpsc::channel();
    thread
        .set_scene_bridge(Arc::new(OhBridge { calls: tx }) as Arc<dyn SceneBridge>)
        .expect("the scene bridge installed");
    // The gate goes on the thread as well as on the scene, and before the first
    // start, because that is where production puts it (`frame/run.rs` 346-349,
    // the two installs beside each other after `ScriptThread::start`). The scene's
    // copy answers the handler's per-function level; the thread's copy is what
    // the generated gate arm and the engine's own denial placeholders read, so
    // without it the master-switch section would refuse a layer late or not at
    // all, and the two halves of `OsslGate::check_call` would not be one gate.
    thread
        .set_ossl_gate(Arc::clone(&scene.ossl))
        .expect("the section's gate went on the thread");
    // The door reads the script thread off the scene to decide whether it may
    // wait (`may_wait_for`), and with no thread installed it reads true and
    // pays the bound. The pin's `canWait` (`PhloxEngine.cs` 1877) reads the
    // same id, so the rig installs the same one.
    scene.script_clock.thread = Some(Arc::clone(thread));

    let log = Arc::clone(says);
    let kill = Arc::clone(killed);
    let sink: RegionSink = Box::new(move |note: RegionNote| match note {
        RegionNote::Says(says) => {
            let mut log = log.lock().unwrap_or_else(|error| error.into_inner());
            for say in says {
                log.push((say.channel, say.message));
            }
        }
        RegionNote::Ran(_) => {}
        RegionNote::Fault(text) => {
            let mut kill = kill.lock().unwrap_or_else(|error| error.into_inner());
            *kill = Some(format!("fault: {text}"));
        }
        RegionNote::Killed { message } => {
            let mut kill = kill.lock().unwrap_or_else(|error| error.into_inner());
            *kill = Some(message);
        }
    });

    let routing = StartRouting {
        object: Uuid::from_u128(OH_PART),
        flags: 0,
        layout: shipped_layout(),
    };
    // The start is **submitted**, not waited on, and the reason is a deadlock
    // this file shipped once. [`ScriptThread::region_start`] (`thread.rs`
    // 4972-5002) is a wrapper over `region_start_async` that ends in `rx.recv()`:
    // it does not return until the completion fires. The completion cannot fire
    // while the script is inside the bridge above, because the bridge blocks on
    // a reply from *this* thread and this thread is inside `region_start`. The
    // nine sections whose script reaches the scene therefore hang here with all
    // three threads asleep, and the two the gate stops are the only ones that
    // ever return — a refusal is thrown at the call, so no call reaches the
    // bridge and the completion fires with the error. Submitting and answering
    // from two threads is the shape the region frame itself uses, and the answer
    // is read at the end of the run.
    let (start_tx, start_rx) = mpsc::channel();
    let answered = Arc::new(AtomicBool::new(false));
    let flag = Arc::clone(&answered);
    thread
        .region_start_async(
            Uuid::from_u128(OH_ITEM),
            asset,
            source.as_bytes(),
            REGION_START_ARRIVAL.change,
            // The four the synchronous form passes for them: a region start
            // posts no `on_rez` and carries no start parameter.
            false,
            0,
            true,
            false,
            sink,
            routing,
            None,
            None,
            None,
            Box::new(move |result| {
                flag.store(true, Ordering::Release);
                let _ = start_tx.send(result);
            }),
        )
        .expect("the section's start was submitted");

    // The driver: one thread raising the region clock while this one answers
    // the calls, as the pin's harness pumps the engine while it waits.
    let stop = Arc::new(AtomicBool::new(false));
    let clock = Arc::new(AtomicU64::new(OH_BASE_MS));
    let driver = {
        let thread = Arc::clone(thread);
        let stop = Arc::clone(&stop);
        let clock = Arc::clone(&clock);
        std::thread::spawn(move || {
            let deadline = Instant::now() + OH_WAIT;
            while Instant::now() < deadline && !stop.load(Ordering::Relaxed) {
                let now = clock.fetch_add(25, Ordering::Relaxed);
                let _ = thread.set_region_clock(Some(now));
                std::thread::sleep(Duration::from_millis(2));
            }
        })
    };

    let deadline = Instant::now() + OH_WAIT;
    loop {
        match calls.recv_timeout(Duration::from_millis(5)) {
            Ok((call, reply)) => {
                let answer = scene.scene_call(&call, None, None);
                let _ = reply.send(answer);
            }
            Err(mpsc::RecvTimeoutError::Disconnected) => break,
            Err(mpsc::RecvTimeoutError::Timeout) => {
                // The start's answer gates the settle test. A session can read
                // `Waiting` before the script has been driven once, and with the
                // start submitted rather than waited on that is a state this loop
                // can now reach; the pin's `PumpUntil` cannot, because its pump
                // is already running when it first reads the state. Trusting an
                // unstarted session would break the drive before the script's
                // first call and hand the section an empty log.
                if (answered.load(Ordering::Acquire) && oh_settled(thread))
                    || killed.lock().unwrap_or_else(|e| e.into_inner()).is_some()
                {
                    // One quiet window for a post the settling state follows,
                    // then the drive is done.
                    match calls.recv_timeout(Duration::from_millis(250)) {
                        Ok((call, reply)) => {
                            let answer = scene.scene_call(&call, None, None);
                            let _ = reply.send(answer);
                        }
                        Err(_) => break,
                    }
                } else if Instant::now() >= deadline {
                    panic!(
                        "the {what} script never settled: run state {:?}, no kill",
                        oh_runstate(thread)
                    );
                }
            }
        }
    }

    stop.store(true, Ordering::Release);
    let _ = driver.join();
    let now = clock.fetch_add(25, Ordering::Relaxed) + 1_000;
    let report = thread
        .set_region_clock(Some(now))
        .expect("the settling drive ran");
    assert!(
        !report.capped,
        "the settling drive hit a cap after {} passes and {} drives",
        report.passes, report.drives
    );
    // The start's own answer, read last because the drive is what makes it
    // arrive. It is the one fact the loop cannot answer for itself, and a
    // refusal is expected only where the recording says the pin stopped the
    // script; there the kill the test compares is the sink's and not this.
    let start = start_rx
        .recv_timeout(OH_WAIT)
        .unwrap_or_else(|error| panic!("the {what} start never answered: {error}"));
    match start {
        Ok(start) => assert!(
            start.queued_state_entry,
            "the {what} start queued no state_entry"
        ),
        Err(error) => {
            assert!(
                refused,
                "the {what} start was refused — {error} — and its recorded section ran"
            );
            assert!(
                killed.lock().unwrap_or_else(|e| e.into_inner()).is_some(),
                "the {what} start refused with {error} and the sink carried no kill beside it"
            );
        }
    }
}

/// The run state the section's session reads, as the pin spells it
/// (`RunState.name`), or `None` where the thread holds no session.
fn oh_runstate(thread: &ScriptThread) -> Option<String> {
    thread
        .session_state(Uuid::from_u128(OH_ITEM))
        .unwrap_or_else(|error| panic!("the section's session could not be read: {error}"))
        .map(|state| state.runstate.name().to_owned())
}

/// Whether the session has reached a state the pin's settle waits for: `Waiting`
/// after a script that ran to its end.
///
/// A refusal is not a state here and not a branch of this predicate. The pin's
/// `RuntimeState.Status` has five members and `Killed` is the last
/// (`RuntimeState.cs` 70-101 at Pin10); Ferroan's `RunState` has two,
/// `Waiting` and `Sleeping` (`ferroan-scripting` `thread.rs` 585-603), and a
/// refusal closes the session out of the thread's map before it hands the kill
/// over — `close_faulted` removes the item at 3257 and only then emits the
/// shout and the [`RegionNote::Killed`] at 3279-3280. So a stopped script reads
/// `None` from [`ScriptThread::session_state`] and the caller's own `killed`
/// cell is what says it stopped; the drive's loop tests the two beside each
/// other and not through this predicate.
fn oh_settled(thread: &ScriptThread) -> bool {
    matches!(oh_runstate(thread).as_deref(), Some("Waiting"))
}

/// The health the presence holds, read the way the pin's `Health` field reads.
fn oh_health(scene: &Scene) -> f32 {
    scene.presences[&oh_agent()].health.health()
}

/// The stored heal rate, which is what `osGetHealRate` answers.
fn oh_rate(scene: &Scene) -> f32 {
    scene.presences[&oh_agent()].health.heal_rate()
}

/// One open-circuit viewer on the section's scene, through the frame's own
/// `Request::Attach`. The seat is what makes `Scene::send` reach a feed instead
/// of dropping the packet, and the presence is the section's own and is not
/// touched, so the rig's vulnerable direction stands. Q519's
/// `attach_terrain_viewer` is the same seat in the sibling replay.
fn oh_seat_viewer(scene: &mut Scene, agent: Uuid) -> Arc<ViewerFeed> {
    let feed = Arc::new(ViewerFeed::new(AvatarBoard::default()));
    let link = ViewerLink {
        feed: Arc::clone(&feed),
        seeds_sent: Arc::new(AtomicBool::new(false)),
        circuit_open: Arc::new(AtomicBool::new(true)),
        look: look_of("Health"),
        teleport_flags: Arc::new(AtomicU32::new(1 << 7)),
        rights: DeleteRights::default(),
        god: crate::GodController::default(),
    };
    let (tx, rx) = oneshot::channel();
    assert!(
        answer(
            Request::Attach {
                agent,
                link,
                reply: tx
            },
            scene,
            None,
            &[],
            0,
            no_physics(),
            None,
        ),
        "the section's scene stopped on the viewer attach"
    );
    rx.blocking_recv()
        .expect("the viewer attach did not answer");
    feed
}

/// The health messages a run left on the seated viewer's feed, in the order the
/// scene sent them: Ferroan's `AvatarPacket::Health` against the pin's
/// `ControllingClient.SendHealth`.
fn oh_health_sent(feed: &ViewerFeed) -> Vec<f32> {
    feed.take_avatar_packets(usize::MAX)
        .into_iter()
        .filter_map(|packet| match packet {
            AvatarPacket::Health(health) => Some(health),
            _ => None,
        })
        .collect()
}

/// What the section sent against what the pin recorded sending: the count and
/// every value, or nothing at all where the recording carries no `sends` line.
///
/// The two sections that carry none — `heal-rate` and `readers` — are the ones
/// that move no health, so the pin had nothing to send and neither has Ferroan.
/// An empty list is therefore the expectation there and not an absence of one.
fn oh_compare_sends(what: &str, section: &OhSection, sent: &[f32]) {
    match section.send_count {
        Some(recorded) => {
            assert_eq!(
                sent.len(),
                recorded,
                "the {what} section sent {} health messages, the pin recorded {}",
                sent.len(),
                recorded
            );
            for (index, value) in sent.iter().enumerate() {
                assert_eq!(
                    *value, section.sends[index],
                    "the {what} section's send {index} is not the health the pin sent"
                );
            }
        }
        None => assert!(
            sent.is_empty(),
            "the {what} section moved no health and sent {} health messages",
            sent.len()
        ),
    }
}

/// The says a run handed over.
fn oh_says(log: &OhSays) -> Vec<(i32, Vec<u8>)> {
    log.lock()
        .unwrap_or_else(|error| error.into_inner())
        .clone()
}

/// The kill a run ended on.
fn oh_kill(killed: &OhKilled) -> Option<String> {
    killed
        .lock()
        .unwrap_or_else(|error| error.into_inner())
        .clone()
}

/// The `terminated=` field of one status record, taken to the end of the line
/// because it is the record's last field and carries the pin's refusal text and
/// the spaces in it (`SchedulerHarness.cs` 350 at Pin10, the shape
/// `ossl_terrain_replay.rs` 443-447 reads the same way).
fn oh_terminated(status: &str) -> &str {
    status
        .split_once("terminated=")
        .unwrap_or_else(|| panic!("the status record has no reason: {status}"))
        .1
}

/// The asset key a section's kill shout names, or `None` where the section
/// recorded no shout on [`DEBUG_CHANNEL`].
///
/// The pin's kill shout spells
/// `Script error: Script {asset} encountered a problem and was stopped: {message}`
/// (`PhloxExecutionScheduler.cs` 3475 hands `Interpreter.ShoutError` the second
/// half and `LSLSystemAPI.cs` 658-662 prepends `Script error: `), and
/// `kill_shout` (`ferroan-scripting` `thread.rs` 2726-2734) spells the same text
/// off the session's asset. This set records no `asset` line — the terrain set
/// does, and `ossl_terrain_replay.rs` 1004-1010 reads it because its route takes
/// one — so the shout is the only place the key is written down, and the rig
/// hands the key it decodes here to `region_start` so that the two shouts can be
/// compared byte for byte instead of one field apart.
///
/// The key is not taken on trust: each gate section compares the one decoded
/// here with its own constant, and the recording set asserts at record time that
/// the item came up on the asset it asked for (`OsslHealth.cs` 542-544).
fn oh_recorded_asset(says: &[(i32, Vec<u8>)]) -> Option<Uuid> {
    const PREFIX: &str = "Script error: Script ";
    const SUFFIX: &str = " encountered a problem and was stopped: ";
    let shout = says.iter().find(|(channel, _)| *channel == DEBUG_CHANNEL)?;
    let text = std::str::from_utf8(&shout.1).ok()?;
    let (_, rest) = text.split_once(PREFIX)?;
    let (asset, _) = rest.split_once(SUFFIX)?;
    Uuid::parse_str(asset).ok()
}

/// Compare a run's says with the recording's, line for line.
fn oh_compare(what: &str, got: &[(i32, Vec<u8>)], want: &[(i32, Vec<u8>)]) {
    let render = |lines: &[(i32, Vec<u8>)]| {
        lines
            .iter()
            .map(|(channel, message)| format!("{channel} {:?}", String::from_utf8_lossy(message)))
            .collect::<Vec<_>>()
            .join(", ")
    };
    assert_eq!(
        got.len(),
        want.len(),
        "the {what} section said {} lines, the pin recorded {}. Ferroan said [{}], the pin recorded [{}]",
        got.len(),
        want.len(),
        render(got),
        render(want)
    );
    for (index, (recorded, said)) in want.iter().zip(got).enumerate() {
        assert_eq!(
            said.0, recorded.0,
            "the {what} says line {index} was on channel {}, the pin recorded {}",
            said.0, recorded.0
        );
        assert_eq!(
            &said.1,
            &recorded.1,
            "the {what} says line {index}: Ferroan said {:?}, the pin recorded {:?}",
            String::from_utf8_lossy(&said.1),
            String::from_utf8_lossy(&recorded.1)
        );
    }
}

/// The one script a moving section runs, and what every section of that shape
/// records: its says, its run state and the health it left. The section's own
/// gate lines and region flag build the scene, and its `script` line is checked
/// against the SHA-256 of the source the section ran. The health messages the
/// run sent are compared against the recording's own `sends` and `send` lines
/// inside [`oh_run_section_with_rate`] and not returned, because the comparison
/// is the witness and no test reads the list.
///
/// Two inputs the recording carries no line for. `vulnerable`: only the `scene`
/// section writes `invulnerable` (`OsslHealth.cs` 244), so each test passes the
/// direction the presence helper its section calls implies —
/// `OsslHealthVulnerable` for nine of them and `OsslHealthPresence` for
/// `readers`. The stored heal rate: `Readers` writes `sp.HealRate = 25.0f`
/// (`OsslHealth.cs` 369) before it rezzes and the section's script only reads
/// the rate, so [`oh_run_section_with_rate`] installs it and the other ten
/// leave the default.
struct OhRun {
    says: Vec<(i32, Vec<u8>)>,
    state: Option<String>,
    kill: Option<String>,
    health: f32,
    rate: f32,
}

fn oh_run_section(
    recording: &OhRecording,
    section_name: &str,
    role: &str,
    vulnerable: bool,
) -> OhRun {
    oh_run_section_with_rate(recording, section_name, role, vulnerable, None)
}

/// [`oh_run_section`] with the heal rate the pin's rig stored before it rezzed.
///
/// Only `readers` passes one, and `heal-rate` must never be given the value its
/// recording prints: that section's script writes the rate three times and the
/// recorded 0 is the last of them and not the starting one, so a rate installed
/// from the recording would install the answer the section exists to disprove.
fn oh_run_section_with_rate(
    recording: &OhRecording,
    section_name: &str,
    role: &str,
    vulnerable: bool,
    rate: Option<f32>,
) -> OhRun {
    let section = recording.section(section_name);
    let source = oh_lsl(role);
    assert_eq!(
        section.scripts,
        vec![oh_script_hash(source)],
        "the {section_name} section is not the recording of the {role} source"
    );
    let allow_damage = section.allow_damage.unwrap_or(false);
    // The key the pin rezzed on, where the section's kill shout carries one and
    // the nil uuid where it carries none. [`oh_recorded_asset`] is what makes
    // the two shouts comparable rather than one field apart.
    let asset = oh_recorded_asset(&section.says).unwrap_or_else(Uuid::nil);
    let mut scene = oh_scene(&section.ossl, allow_damage, vulnerable);
    if let Some(rate) = rate {
        // `None` for the frame time is the pin's `Scene == null` branch
        // (`health.rs` 372-373), which stores 0.05 whatever the rate is. No
        // section in this set reads the per-frame value: the drive raises the
        // script thread's region clock and not the scene's frame loop, so no
        // heal tick runs and the stored rate is the whole of what the rig's
        // write is for.
        scene
            .presences
            .get_mut(&oh_agent())
            .expect("the rig's presence is aboard")
            .health
            .set_heal_rate(rate, None);
    }
    let thread = Arc::new(ScriptThread::start().expect("the script thread started"));
    let says: OhSays = Arc::new(Mutex::new(Vec::new()));
    let killed: OhKilled = Arc::new(Mutex::new(None));
    // The seat goes on before the run and the feed is read after it, so the
    // only health messages in it are the ones this section's calls wrote.
    let feed = oh_seat_viewer(&mut scene, oh_agent());
    // Whether the pin stopped this section's script, read off the section's own
    // `state` line and not named by the caller, so no section can be handed a
    // refusal it did not record.
    let refused = section.states.first().map(String::as_str) == Some("Killed");
    oh_run(
        &mut scene,
        &thread,
        source,
        asset,
        section_name,
        refused,
        &says,
        &killed,
    );
    let sent = oh_health_sent(&feed);
    oh_compare_sends(section_name, section, &sent);
    OhRun {
        says: oh_says(&says),
        state: oh_runstate(&thread),
        kill: oh_kill(&killed),
        health: oh_health(&scene),
        rate: oh_rate(&scene),
    }
}

// ── The eleven sections ──────────────────────────────────────────────────────

/// The recording and its ties, on its own: the digest, the pin, the engine, the
/// eleven sections in order, every `script` line against the source it names,
/// every `send` against the health beside it and every `status` record against
/// its `state` line. [`oh_recording`] asserts all of it; this test is the one
/// that names it, so a failure reads as the recording's and not as a section's.
#[test]
fn the_recording_is_the_pins_and_every_tie_in_it_holds() {
    let recording = oh_recording();
    assert_eq!(recording.pin, OH_PIN);
    assert_eq!(recording.engine, "InWorldz.Phlox");
    assert_eq!(recording.sections.len(), 11, "the set's eleven sections");
    // The `scene` section is the only one that records no script and the only
    // one that records the invulnerable default, and it is the section the ten
    // below turn.
    let scene = recording.section("scene");
    assert!(
        scene.scripts.is_empty(),
        "the scene section rezzed a script"
    );
    assert_eq!(
        scene.invulnerable,
        Some(true),
        "a fresh presence is invulnerable"
    );
    assert_eq!(scene.health, vec![HEALTH_DEFAULT]);
    assert_eq!(scene.send_count, Some(0), "a fresh presence sent a health");
    assert_eq!(scene.allow_damage, Some(false), "the shipped region flag");
    // `ScenePresence.cs` 1180's constructor writes `HealRate = 0.5f` at 1243,
    // over the field's own `1f` (392) and through the setter at 1035-1051,
    // which takes 0.5 unchanged. The rig's constructor has to land on the same
    // 0.5 and the next test is what says so.
    assert_eq!(scene.rates, vec![0.5_f32], "the constructor's heal rate");
}

/// The `scene` section's two defaults are the ones the rig installs, so a
/// section below that turns them is turning something real. The rig's
/// `vulnerable` flag is the negation of the section's own `invulnerable` line
/// and not a choice made here, so what this compares is `oh_scene` and
/// [`Avatar::new`] against the recording.
#[test]
fn the_scene_sections_defaults_are_what_the_rig_installs() {
    let recording = oh_recording();
    let section = recording.section("scene");
    assert_eq!(
        section.invulnerable,
        Some(true),
        "the scene section is not the one that records the fresh default"
    );
    // `true` in the recording is `false` in the rig: the section leaves the
    // presence invulnerable, so the rig must not turn it off.
    let scene = oh_scene(&section.ossl, section.allow_damage.unwrap_or(false), false);
    assert_eq!(oh_health(&scene), section.health[0]);
    assert_eq!(oh_rate(&scene), section.rates[0]);
    assert!(
        scene.presences[&oh_agent()].health.invulnerable(),
        "the fresh presence is not invulnerable, so the door's guard would let a batch through"
    );
    // No region flag and no parcel: the admission half `osCauseDamage` reads is
    // off, which is the stance the healing and set-health sections below turn.
    assert!(!scene.allow_damage);
}

/// The `damage` section: `osCauseDamage` in a damage-enabled region lands the
/// amount through Q474's one door, says nothing after the call, and leaves the
/// session waiting.
#[test]
fn the_damage_section_lands_the_amount_through_the_one_door() {
    let recording = oh_recording();
    let section = recording.section("damage");
    assert_eq!(
        section.allow_damage,
        Some(true),
        "the section's region flag"
    );
    let run = oh_run_section(&recording, "damage", "damage", true);
    oh_compare("damage", &run.says, &section.says);
    assert_eq!(run.state.as_deref(), Some(section.states[0].as_str()));
    assert_eq!(run.kill, None, "the damage call was refused");
    assert_eq!(run.health, section.health[0], "the amount did not land");
    assert_eq!(
        section.health[0], 90.0,
        "the recorded health is not 100 - 10"
    );
}

/// The `healing` section: `osCauseHealing` is a plain store beside a
/// `SendHealth`, with no door, no damage-flag test and no death test
/// (`docs/found/Q532.md`, bullet 3). A negative healing of -50 on a region whose
/// damage flag is off moves the health to 50 and raises nothing.
#[test]
fn the_healing_section_stores_with_no_door_and_reads_no_damage_flag() {
    let recording = oh_recording();
    let section = recording.section("healing");
    assert_eq!(
        section.allow_damage,
        Some(false),
        "the section's region flag"
    );
    assert_eq!(section.amounts, vec![-50.0], "the recorded amount");
    let run = oh_run_section(&recording, "healing", "healing", true);
    oh_compare("healing", &run.says, &section.says);
    assert_eq!(run.state.as_deref(), Some(section.states[0].as_str()));
    assert_eq!(run.kill, None, "the healing call was refused");
    assert_eq!(run.health, section.health[0]);
    assert_eq!(
        section.health[0], 50.0,
        "the recorded health is not 100 - 50"
    );
}

/// The `healing-floor` section: `Math.Min(100f, …)` holds the top and nothing
/// holds the bottom, so -1000 on a presence at 100 leaves it at -900 with no
/// kill, no door and no flag test. This is the section two of the brief's four
/// ask for, and its -900 is the pin's own reading and not the port's: the unit
/// rig asserts the same number against Ferroan's handler in
/// `os_cause_healing_writes_outside_the_door_and_has_no_floor`, so what this
/// section adds is that the number came out of the pin, through a rezzed script
/// on its scheduler, with the region's damage flag off.
#[test]
fn the_healing_floor_section_has_no_floor_and_no_kill() {
    let recording = oh_recording();
    let section = recording.section("healing-floor");
    assert_eq!(
        section.allow_damage,
        Some(false),
        "the section's region flag"
    );
    assert_eq!(section.amounts, vec![-1000.0], "the recorded amount");
    let run = oh_run_section(&recording, "healing-floor", "healing-floor", true);
    oh_compare("healing-floor", &run.says, &section.says);
    assert_eq!(run.state.as_deref(), Some(section.states[0].as_str()));
    assert_eq!(
        run.kill, None,
        "the floor section raised a kill, and a health the door never saw is not this row's to close"
    );
    assert_eq!(run.health, section.health[0]);
    assert_eq!(
        section.health[0], -900.0,
        "the recorded health is not 100 - 1000"
    );
}

/// The `set-health` section: a fall clamps to 1..100 and raises a
/// `DamageBatch` of the difference through the same door, so 50 lands as 50 and
/// the session waits as it does after any damage.
#[test]
fn the_set_health_section_lowers_through_the_same_door() {
    let recording = oh_recording();
    let section = recording.section("set-health");
    assert_eq!(
        section.allow_damage,
        Some(false),
        "the section's region flag"
    );
    assert_eq!(section.values, vec![50.0], "the recorded value");
    let run = oh_run_section(&recording, "set-health", "set-health", true);
    oh_compare("set-health", &run.says, &section.says);
    assert_eq!(run.state.as_deref(), Some(section.states[0].as_str()));
    assert_eq!(run.kill, None, "the set-health call was refused");
    assert_eq!(run.health, section.health[0]);
    assert_eq!(section.health[0], 50.0, "the recorded health is not 50");
}

/// The `set-health-zero` section: `Math.Clamp(health, 1f, 100f)` at 13312 makes
/// a scripted 0 a rise to 1 and not the death `llSetHealth`'s 0 makes, which
/// clamps to `0f` and goes through the door whole
/// (`docs/found/Q532.md`, bullet 4).
#[test]
fn the_set_health_zero_section_clamps_to_one_and_is_not_a_death() {
    let recording = oh_recording();
    let section = recording.section("set-health-zero");
    assert_eq!(section.values, vec![0.0], "the recorded value");
    let run = oh_run_section(&recording, "set-health-zero", "set-health-zero", true);
    oh_compare("set-health-zero", &run.says, &section.says);
    assert_eq!(run.state.as_deref(), Some(section.states[0].as_str()));
    assert_eq!(
        run.kill, None,
        "setting 0 killed the presence, and the pin's low bound is 1 and not 0"
    );
    assert_eq!(run.health, section.health[0]);
    assert_eq!(
        section.health[0], 1.0,
        "the recorded health is not the clamp's low bound"
    );
}

/// The `set-health-rise` section: 250 clamps to the top, `health < current`
/// reads false at equality, so the store path runs and the health is sent at
/// 100 with no batch raised.
#[test]
fn the_set_health_rise_section_clamps_to_the_top_and_stores() {
    let recording = oh_recording();
    let section = recording.section("set-health-rise");
    assert_eq!(section.values, vec![250.0], "the recorded value");
    let run = oh_run_section(&recording, "set-health-rise", "set-health-rise", true);
    oh_compare("set-health-rise", &run.says, &section.says);
    assert_eq!(run.state.as_deref(), Some(section.states[0].as_str()));
    assert_eq!(run.kill, None, "the rise was refused");
    assert_eq!(run.health, section.health[0]);
    assert_eq!(
        section.health[0], HEALTH_DEFAULT,
        "the recorded health is not the clamp's top"
    );
}

/// The `heal-rate` section: this row is the first scripted writer of the rate
/// (`docs/found/Q532.md`, bullet 9), so the three bounds the setter holds are
/// witnessed through a script and not only through a unit test — 50 stores, 250
/// stores the cap and -5 stores 0, and each read answers what the last store
/// left. The three says are the script's own `(integer)` truncations of them.
#[test]
fn the_heal_rate_section_stores_through_the_setters_three_bounds() {
    let recording = oh_recording();
    let section = recording.section("heal-rate");
    assert_eq!(
        section.allow_damage,
        Some(false),
        "the section's region flag"
    );
    let run = oh_run_section(&recording, "heal-rate", "heal-rate", true);
    oh_compare("heal-rate", &run.says, &section.says);
    assert_eq!(run.state.as_deref(), Some(section.states[0].as_str()));
    assert_eq!(run.kill, None, "a rate store was refused");
    assert_eq!(run.rate, section.rates[0]);
    assert_eq!(
        section.rates[0], 0.0,
        "the last store was -5 and the setter takes it to 0"
    );
    // The three says are the three reads, truncated: 50, the cap 100 and 0.
    let texts: Vec<String> = run
        .says
        .iter()
        .map(|(_, message)| String::from_utf8_lossy(message).into_owned())
        .collect();
    assert_eq!(
        texts,
        vec![
            "rate 50".to_owned(),
            "rate 100".to_owned(),
            "rate 0".to_owned()
        ],
        "the three rate reads are not the three stores' answers"
    );
}

/// The `readers` section: the two readers' unresolved answers, which differ
/// (`docs/found/Q532.md`, bullet 5) — `-1` for `osGetHealth` on an id that does
/// not parse, on the zero id and on an absent presence, and `0` for
/// `osGetHealRate` on the two of those it is asked of — an id that does not
/// parse and an absence — with no zero id of its own: the script reads four
/// healths and three rates (`ossl-health-readers.lsl` 5-11).
///
/// This is the one rezzing section whose presence stays invulnerable: it builds
/// it with `OsslHealthPresence` (`OsslHealth.cs` 505) and the other nine through
/// the six `OsslHealthVulnerable` sites at 277, 301, 326, 349, 414 and 452 —
/// `Healing` (288) serves two of the nine sections and `SetHealth` (313) three,
/// so six sites carry nine — and that helper turns the flag off and requires 100
/// first (520-521). Neither reader reads the flag, so the direction changes no
/// answer here, and the rig takes the pin's anyway.
#[test]
fn the_readers_section_answers_the_pins_two_unresolveds() {
    let recording = oh_recording();
    let section = recording.section("readers");
    // The rig's stored rate and not the recording's: `Readers` writes 25.0
    // before it rezzes (`OsslHealth.cs` 369), and the `run.rate` assertion
    // below ties that constant with the value the section recorded, so the two
    // cannot drift apart in either direction.
    let run = oh_run_section_with_rate(&recording, "readers", "readers", false, Some(25.0));
    oh_compare("readers", &run.says, &section.says);
    assert_eq!(run.state.as_deref(), Some(section.states[0].as_str()));
    assert_eq!(run.kill, None, "a reader was refused");
    assert_eq!(run.health, section.health[0]);
    assert_eq!(run.rate, section.rates[0]);
    let texts: Vec<String> = run
        .says
        .iter()
        .map(|(_, message)| String::from_utf8_lossy(message).into_owned())
        .collect();
    assert_eq!(
        texts,
        vec![
            "health 100".to_owned(),
            "health -1".to_owned(),
            "health -1".to_owned(),
            "health -1".to_owned(),
            // The section stores 25 before it rezzes (`OsslHealth.cs` 369) and
            // the reader has no zero-id test of its own, so the resolved avatar
            // answers the stored rate and only the two unresolved ids answer 0.
            "rate 25".to_owned(),
            "rate 0".to_owned(),
            "rate 0".to_owned(),
        ],
        "the seven reads are not the four healths and the three rates"
    );
}

/// The `gate-threat` section: the shipped stance, `OSFunctionThreatLevel` at
/// VeryLow and no `Allow_` line, so the body's High test (`LSLSystemAPI.cs`
/// 13324) refuses and the script stops with the pin's text (D181). Nothing the
/// script says after the call is recorded — the one `said` line is the engine's
/// own kill shout — and neither the health nor the rate moves and no health is
/// sent, so the refusal is proved by the whole section and not by one line of
/// it. The recording carries the same text three times, in the shout's message,
/// in the status record's `terminated=` and in the stop's own reason, and the
/// test ties all three together before it compares any of them with Ferroan's.
///
/// The call is `osSetHealRate` and not `osCauseDamage`, which is the one thing
/// in this set a reader would otherwise take for a slip. The gate's refusal is a
/// `VMException` thrown by `OsslGate.Check`, and `Shim_osCauseDamage`
/// (`SyscallShim.cs` 8402-8408) defers the body through `RunAsync` onto a pool
/// worker, where `RunAsync`'s `try/finally` (1099-1105) completes the syscall
/// anyway and `DrainAsyncQueue`'s catch (`PhloxExecutionScheduler.cs`
/// 3509-3512) logs the throw and drops it — so a refused `osCauseDamage` leaves
/// the pin's script `Waiting` and speaking, and a recording cannot tell that
/// apart from a body that ran and found nobody (`LSLSystemAPI.cs` 13280-13287
/// returns without a word three ways). `Shim_osSetHealRate` (8422-8427) runs the
/// body on the script thread, where the throw does stop it. Ferroan stops the
/// script for all six and that mismatch is recorded, not closed:
/// `docs/found/Q532.md`'s second bullet.
#[test]
fn the_gate_threat_section_refuses_at_the_level_and_stops_the_script() {
    let recording = oh_recording();
    let section = recording.section("gate-threat");
    assert_eq!(
        section.ossl,
        vec!["OSFunctionThreatLevel = VeryLow".to_owned()],
        "the section's gate is not the shipped stance"
    );
    assert_eq!(
        section.allow_damage,
        Some(true),
        "the section's region flag"
    );
    let run = oh_run_section(&recording, "gate-threat", "gate", true);
    // The section's one recorded line is the pin's kill shout and not the
    // script's own `llSay`: the refusal is thrown at the call, so the line after
    // it never runs, and `ShoutError` reaches `OnChatFromWorld` as the chat it is
    // (`LSLSystemAPI.cs` 658-662 through `HostSimChat`), which is the page the
    // harness records on (`SchedulerHarness.cs` 129-135). The shout is what makes
    // the asset key legible: `oh_recorded_asset` reads it back out and this test
    // holds it against the constant, and `oh_run_section` hands the same key to
    // `region_start` so that `oh_compare` below can put Ferroan's shout beside
    // the pin's byte for byte rather than one field apart.
    assert_eq!(
        section.says.len(),
        1,
        "the pin recorded more than the kill shout for a script the gate stopped"
    );
    assert_eq!(
        section.says[0].0, DEBUG_CHANNEL,
        "the pin's kill shout was not on DEBUG_CHANNEL"
    );
    assert_eq!(
        oh_recorded_asset(&section.says),
        Some(try_parse_uuid(OH_GATE_ASSET_THREAT).expect("the constant is a key")),
        "the shout names an asset key this set does not rezz the gate section on"
    );
    oh_compare("gate-threat", &run.says, &section.says);
    let refusal = run.kill.as_deref().unwrap_or_else(|| {
        panic!("the gate-threat section did not stop the script, so there is no refusal to read")
    });
    // The shout and the status record are two lines of one refusal, and they
    // agree with each other before either is compared with Ferroan's.
    let tail = format!(": {}", oh_terminated(&section.statuses[0]));
    let shout = String::from_utf8_lossy(&section.says[0].1).into_owned();
    assert!(
        shout.ends_with(&tail),
        "the recorded shout {shout:?} does not end in the recorded reason {tail:?}"
    );
    // `OsslGate.cs` 211's ceiling text through `Check`'s 127 prefix: the
    // function the body asks for at High (13324), the level the section set and
    // the level the function asks for, both as the enum names `ToString` writes,
    // and the two spaces upstream's string carries after "denied."
    assert_eq!(
        refusal,
        "OSSL Permission Error: osSetHealRate permission denied.  \
         Allowed threat level is VeryLow but function threat level is High",
        "the refusal is not the pin's threat-level text"
    );
    assert_eq!(
        oh_terminated(&section.statuses[0]),
        refusal,
        "the recording's status record does not carry the reason the script stopped on"
    );
    // The pin reads `Killed` off the interpreter's own run state; Ferroan's has
    // no such member and a refusal takes the session off the thread instead, so
    // the state read answers `None` and `run.kill` above is the side that
    // carries the text. [`oh_settled`] is where that is written down.
    assert_eq!(
        section.states[0], "Killed",
        "the recording does not say the pin stopped the script"
    );
    assert_eq!(
        run.state, None,
        "Ferroan left the refused script's session on the thread"
    );
    assert_eq!(run.health, section.health[0]);
    assert_eq!(
        section.health[0], HEALTH_DEFAULT,
        "the refused call moved the health"
    );
    assert_eq!(run.rate, section.rates[0], "the refused call stored a rate");
    assert_eq!(
        section.rates[0],
        recording.section("scene").rates[0],
        "the refused call did not leave the rate where the scene section found it"
    );
    assert_eq!(
        section.send_count,
        Some(0),
        "the recording carries a send for a call the gate refused"
    );
}

/// The `gate-switch-off` section: the master switch off at a threat level High
/// enough to admit the call on its own, so the refusal is the switch's and not
/// the level's (`OsslGate.cs` 123-124 runs before 125's `Test`). The same
/// synchronous call as `gate-threat`, for the same reason: a deferred body would
/// carry this throw off the script thread too, and the section would record a
/// script that ran on.
#[test]
fn the_gate_switch_off_section_refuses_by_the_master_switch() {
    let recording = oh_recording();
    let section = recording.section("gate-switch-off");
    assert_eq!(
        section.ossl,
        vec![
            "OSFunctionThreatLevel = High".to_owned(),
            "Allow_osSetHealRate = true".to_owned(),
            "AllowOSFunctions = false".to_owned(),
        ],
        "the section's gate is not the switch-off stance"
    );
    // The region admits damage here for the same reason the threat section's does:
    // the master switch is the only thing this section's refusal can be, and a rig
    // built without the flag would refuse for a reason the recording never states.
    // Without this line the test passes either way, because the switch stops the
    // call before the region is read — which is how the flag went unwritten once.
    assert_eq!(
        section.allow_damage,
        Some(true),
        "the section's region flag"
    );
    let run = oh_run_section(&recording, "gate-switch-off", "gate", true);
    // The same one shout, on the section's own asset key: the two gate sections
    // share one script and differ in nothing the recording prints but this.
    assert_eq!(
        section.says.len(),
        1,
        "the pin recorded more than the kill shout for a script the switch stopped"
    );
    assert_eq!(
        section.says[0].0, DEBUG_CHANNEL,
        "the pin's kill shout was not on DEBUG_CHANNEL"
    );
    assert_eq!(
        oh_recorded_asset(&section.says),
        Some(try_parse_uuid(OH_GATE_ASSET_SWITCH).expect("the constant is a key")),
        "the shout names an asset key this set does not rezz the switch section on"
    );
    oh_compare("gate-switch-off", &run.says, &section.says);
    let tail = format!(": {}", oh_terminated(&section.statuses[0]));
    let shout = String::from_utf8_lossy(&section.says[0].1).into_owned();
    assert!(
        shout.ends_with(&tail),
        "the recorded shout {shout:?} does not end in the recorded reason {tail:?}"
    );
    assert_eq!(
        run.kill.as_deref(),
        Some("OSSL Permission Error: All unsafe OSSL funtions disabled"),
        "the refusal is not the master switch's text, upstream's spelling and all"
    );
    assert_eq!(
        oh_terminated(&section.statuses[0]),
        "OSSL Permission Error: All unsafe OSSL funtions disabled",
        "the recording's status record does not carry the switch's text"
    );
    // The same two-sided state reading the threat section carries: the pin's
    // `Killed` has no Ferroan member and the session is gone from the thread.
    assert_eq!(
        section.states[0], "Killed",
        "the recording does not say the pin stopped the script"
    );
    assert_eq!(
        run.state, None,
        "Ferroan left the refused script's session on the thread"
    );
    assert_eq!(run.health, section.health[0]);
    assert_eq!(
        section.health[0], HEALTH_DEFAULT,
        "the refused call moved the health"
    );
    assert_eq!(run.rate, section.rates[0], "the refused call stored a rate");
    assert_eq!(
        section.rates[0],
        recording.section("scene").rates[0],
        "the refused call did not leave the rate where the scene section found it"
    );
    assert_eq!(
        section.send_count,
        Some(0),
        "the recording carries a send for a call the gate refused"
    );
}
