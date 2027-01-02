// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

//! Q511's (P4.G14.1) six `os` teleport bodies against the pin:
//! `fixtures/script-oracle/teleports.txt`, the recording `tools/script-oracle`
//! wrote from a real Phlox engine at Pin10 `7dbaf74dd6`, replayed here on the
//! Ferroan frame through a real region start — the sixteen sections in the
//! oracle's own order, each on the ini, the geometry, the host, the estate and
//! the seats its own lines carry, and each compared line for line.
//!
//! What the recording carries, and what this file compares against it:
//!
//! - the `tp` lines, one per `IEntityTransferModule.Teleport` the pin's scene
//!   asked for (`Scene.cs` 5419 and 5450 at Pin10), against the
//!   [`ServerTeleport`] the frame queued on the agent's seat through the sink
//!   this replay installs. [`ServerTeleport::WithinRegion`] carries no handle
//!   of its own — the circuit answers the handle its arrival carries, as the
//!   pin's `RequestTeleportLocation` reads `RegionInfo.RegionHandle` back
//!   (5403-5404) — so it is compared against the section's own recorded
//!   `region` handle, and [`ServerTeleport::Region`] against the recorded
//!   handle outright. The agent, the two vectors and the flags are compared
//!   per line.
//! - the two `fail` lines, which are the pin's `SendTeleportFailed` sentence
//!   (`Scene.cs` 5415) and not the frame's: a foreign region name leaves the
//!   loop for the circuit's grid read (D6), so the frame's answer there is
//!   [`ServerTeleport::RegionName`] carrying the name and the scope, and the
//!   sentence is the circuit's. The replay compares the name and the scope and
//!   holds the recorded sentence to the shape the circuit answers with —
//!   `ferroan-client`'s own name-door tests carry the sentence itself.
//! - the `said` lines byte for byte, channel and all, the kill shout included:
//!   the pin's shout rides the sink as a say on `DEBUG_CHANNEL`
//!   (`RegionNote::Says`), and its text names the script asset the section was
//!   rezzed under, which is why the item carries the asset id the set numbered
//!   for that section and not one of this replay's own.
//! - `run-state`, `wake` and `status` against the outcome the region start
//!   answers, the note the sink carried last, and the session Ferroan holds on
//!   its own script thread — the held one read back through
//!   `script_thread_handle`, as `save_appearance_replay.rs` and
//!   `grid_info_replay.rs` read theirs.
//! - the `region`, `part`, `land`, `estate` and `avatar` lines are the rig this
//!   file installs, and the region's handle is read back off the frame after
//!   the install so a geometry that did not take fails on its own line rather
//!   than as a wrong destination.
//!
//! Three things the recording carries that this file does not compare, each
//! named so a reader does not take the silence for an oversight. The
//! `land`/`estate` pair is installed and the answers that depend on it (the
//! two sections the estate refuses, the one the part's own owner admits) are
//! compared through the door; the rule's owner and group legs are not recorded
//! by any section and `frame/tests/teleports.rs` carries them. The grant leg
//! has no production writer (`docs/found/Q511.md`), so no section can record
//! one and `the_grant_leg_reads_the_script_item` is its only witness. The
//! child agent and the in-transit presence are the two legs Ferroan refuses
//! differently, and `docs/found/Q511.md` records the divergence; the recording
//! holds no section for either, because the pin's harness seats root agents and
//! no section sends one mid-crossing.
//!
//! One section does not match, and `the_unseated_target_section_records_the_
//! engines_own_park` carries it: `target-unseated`'s body runs nothing, says
//! its marker and finishes, and the pin's engine parks a finished script as
//! `Sleeping` with a 15 ms wake of its own. Ferroan holds the same session as
//! `Waiting` with no sleep, which is the state its own `RunState` names for a
//! script neither in a handler nor parked in a sleep it asked for.

use super::*;
use ferroan_scripting::{DEBUG_CHANNEL, RegionNote};
use std::sync::Mutex;

/// The pin the recording is of (REFERENCES.md, `OpenSim-Tranquillity`).
const TELEPORTS_PIN: &str = "7dbaf74dd6d4c520d31875b7e37a31fade29323a";

/// The longest the replay waits for the frame's answer, and the settle it then
/// gives the sink before it calls the notes complete.
const TELEPORTS_WAIT: Duration = Duration::from_secs(60);
const TELEPORTS_SETTLE: Duration = Duration::from_millis(250);

/// The part every section's script is rezzed in. The pin's harness builds its
/// part with `UUID.Random()` (`SchedulerHarness.cs` 118), so the recording
/// carries the host's owner, group tag and position and not its id
/// (`docs/found/Q511.md`'s fact (b)); the id is this replay's own and no line
/// of the recording names it.
const TELEPORTS_PART: u128 = 0x511_0201;

/// The asset and item id block the set numbered one per section
/// (`Sets/Teleports.cs`'s `TpAssetFor`/`TpItemFor`), as the two texts the
/// pin's own `UUID` constructor takes: the version and variant nibbles the
/// grid's keys carry, then the block's number in twelve hex digits.
const TP_ASSET_BASE: u64 = 0x511_0010;
const TP_ITEM_BASE: u64 = 0x511_0100;

/// `TeleportFlags.ViaLocation` (`Constants.cs` 122 at Pin10), which all six
/// bodies pass and no body reads back.
const TP_VIA_LOCATION: u32 = 16;

/// The pin's not-found sentence (`Scene.cs` 5415 at Pin10), which is what the
/// circuit answers a name the grid does not resolve, and what the recording's
/// two `fail` lines carry.
fn tp_not_found(name: &str) -> String {
    format!("The region '{name}' could not be found.")
}

/// One recorded section, every line of it.
struct TpSection {
    name: String,
    engine: String,
    ossl: Vec<String>,
    region_name: String,
    region_handle: u64,
    world_loc: (u32, u32),
    size: (u32, u32),
    scope: Uuid,
    part_owner: Uuid,
    part_group: Uuid,
    part_at: [f32; 3],
    call_pos: [f32; 3],
    call_look: [f32; 3],
    land_owner: Uuid,
    land_group: Uuid,
    land_group_owned: bool,
    estate_owner: Uuid,
    avatars: Vec<(Uuid, Option<[f32; 3]>)>,
    tps: Vec<TpDoor>,
    fails: Vec<(Uuid, String)>,
    says: Vec<(i32, Vec<u8>)>,
    run_state: String,
    wake: String,
    status: String,
}

/// One `tp` line: the agent the scene asked about, the handle it asked for and
/// the two vectors and the flags the body passed.
struct TpDoor {
    agent: Uuid,
    handle: u64,
    position: [f32; 3],
    look_at: [f32; 3],
    flags: u32,
}

impl TpSection {
    /// Whether the gate stopped this section's script.
    fn killed(&self) -> bool {
        self.run_state == "Killed"
    }

    /// The `terminated=` field of the section's `status` line: the text the
    /// region start answers as its refusal and the kill shout carries inside
    /// its own sentence, or `-` where the script ran.
    fn terminated(&self) -> &str {
        self.status
            .split_once(" terminated=")
            .unwrap_or_else(|| panic!("the {} section's status has no terminated field", self.name))
            .1
    }

    /// The asset id this section's kill shout names, which is the set's own
    /// numbering and not this replay's.
    fn shouted_asset(&self) -> Option<Uuid> {
        self.says.iter().find_map(|(channel, message)| {
            if *channel != DEBUG_CHANNEL {
                return None;
            }
            let text = String::from_utf8(message.clone()).expect("a shout is text");
            let at = text
                .find("Script error: Script ")
                .expect("the shout is the pin's shape")
                + "Script error: Script ".len();
            let key = &text[at..at + 36];
            Some(Uuid::parse_str(key).unwrap_or_else(|error| {
                panic!("the {} section's shout names no key: {error}", self.name)
            }))
        })
    }
}

fn tp_recording() -> (Vec<TpSection>, Vec<(String, String)>) {
    let text = include_str!("../../../../../fixtures/script-oracle/teleports.txt");
    let digest = include_str!("../../../../../fixtures/script-oracle/teleports.sha256");
    assert_eq!(
        tp_sha256(text.as_bytes()),
        digest.trim(),
        "the digest does not cover the recording"
    );

    let mut scripts: Vec<(String, String)> = Vec::new();
    let mut sections: Vec<TpSection> = Vec::new();
    let mut pin = None;
    let mut engine = None;
    for line in text.lines() {
        let mut words = line.split_whitespace();
        let key = words
            .next()
            .unwrap_or_else(|| panic!("an empty line in teleports.txt"));
        let rest: Vec<&str> = words.collect();
        match key {
            "pin" => {
                assert!(sections.is_empty(), "a pin line comes after a section");
                assert_eq!(rest.len(), 1, "a pin line names one revision");
                pin = Some(rest[0].to_owned());
            }
            "engine" if sections.is_empty() && scripts.is_empty() => {
                engine = Some(rest[0].to_owned());
            }
            "script" => {
                assert!(
                    sections.is_empty(),
                    "a script line comes after a section: the sixteen are the header's"
                );
                assert_eq!(rest.len(), 2, "a script line names a file and a hash");
                scripts.push((rest[0].to_owned(), rest[1].to_owned()));
            }
            "section" => {
                assert_eq!(rest.len(), 1, "a section line names one slug");
                sections.push(TpSection {
                    name: rest[0].to_owned(),
                    engine: String::new(),
                    ossl: Vec::new(),
                    region_name: String::new(),
                    region_handle: 0,
                    world_loc: (0, 0),
                    size: (0, 0),
                    scope: Uuid::nil(),
                    part_owner: Uuid::nil(),
                    part_group: Uuid::nil(),
                    part_at: [0.0; 3],
                    call_pos: [0.0; 3],
                    call_look: [0.0; 3],
                    land_owner: Uuid::nil(),
                    land_group: Uuid::nil(),
                    land_group_owned: false,
                    estate_owner: Uuid::nil(),
                    avatars: Vec::new(),
                    tps: Vec::new(),
                    fails: Vec::new(),
                    says: Vec::new(),
                    run_state: String::new(),
                    wake: String::new(),
                    status: String::new(),
                });
            }
            _ => {
                let section = sections
                    .last_mut()
                    .unwrap_or_else(|| panic!("a {key} line comes before any section"));
                tp_line(section, key, &rest, line);
            }
        }
    }
    assert_eq!(
        pin.as_deref(),
        Some(TELEPORTS_PIN),
        "the recording names another pin"
    );
    assert_eq!(
        engine.as_deref(),
        Some("InWorldz.Phlox"),
        "the recording is not of the Phlox engine"
    );
    (sections, scripts)
}

/// One non-header line of a section, into the field its key names.
fn tp_line(section: &mut TpSection, key: &str, rest: &[&str], line: &str) {
    let name = section.name.clone();
    match key {
        "engine" => {
            assert_eq!(rest.len(), 1, "an engine line names one engine");
            section.engine = rest[0].to_owned();
        }
        "ossl" => section.ossl.push(
            line.strip_prefix("ossl ")
                .expect("an ossl line carries its key")
                .to_owned(),
        ),
        "region" => {
            // The name is the pin's own and carries spaces ("Unit test region"),
            // so it is everything ahead of the six figures the line ends in.
            assert!(
                rest.len() >= 7,
                "a region line carries a name and six fields: {line}"
            );
            let split = rest.len() - 6;
            section.region_name = rest[..split].join(" ");
            section.region_handle = tp_u64(rest[split], line);
            section.world_loc = (tp_u32(rest[split + 1], line), tp_u32(rest[split + 2], line));
            section.size = (tp_u32(rest[split + 3], line), tp_u32(rest[split + 4], line));
            section.scope = tp_uuid(rest[split + 5], line);
        }
        "part" => {
            assert_eq!(rest.len(), 5, "a part line carries five fields");
            section.part_owner = tp_uuid(rest[0], line);
            section.part_group = tp_uuid(rest[1], line);
            section.part_at = tp_vec3(&rest[2..5], line);
        }
        "call" => {
            assert_eq!(rest.len(), 6, "a call line carries six fields");
            section.call_pos = tp_vec3(&rest[0..3], line);
            section.call_look = tp_vec3(&rest[3..6], line);
        }
        "land" => {
            assert_eq!(rest.len(), 3, "a land line carries three fields");
            section.land_owner = tp_uuid(rest[0], line);
            section.land_group = tp_uuid(rest[1], line);
            section.land_group_owned = match rest[2] {
                "group-owned" => true,
                "not-group-owned" => false,
                other => panic!("the {name} section's land line names {other}"),
            };
        }
        "estate" => {
            assert_eq!(rest.len(), 1, "an estate line carries one field");
            section.estate_owner = tp_uuid(rest[0], line);
        }
        "avatar" => {
            let (who, at) = if rest[1] == "none" {
                assert_eq!(rest.len(), 2, "an unseated avatar line carries two fields");
                (tp_uuid(rest[0], line), None)
            } else {
                assert_eq!(rest.len(), 4, "a seated avatar line carries four fields");
                (tp_uuid(rest[0], line), Some(tp_vec3(&rest[1..4], line)))
            };
            section.avatars.push((who, at));
        }
        "tp" => {
            assert_eq!(rest.len(), 9, "a tp line carries nine fields");
            section.tps.push(TpDoor {
                agent: tp_uuid(rest[0], line),
                handle: tp_u64(rest[1], line),
                position: tp_vec3(&rest[2..5], line),
                look_at: tp_vec3(&rest[5..8], line),
                flags: tp_u32(rest[8], line),
            });
        }
        "fail" => {
            assert_eq!(rest.len(), 2, "a fail line carries two fields");
            section.fails.push((
                tp_uuid(rest[0], line),
                String::from_utf8(hex_decode(rest[1])).expect("a fail line is text"),
            ));
        }
        "said" => {
            assert_eq!(rest.len(), 2, "a said line carries two fields");
            section.says.push((
                rest[0].parse().expect("a channel is a number"),
                hex_decode(rest[1]),
            ));
        }
        "run-state" => {
            assert_eq!(rest.len(), 1, "a run-state line names one state");
            section.run_state = rest[0].to_owned();
        }
        "wake" => {
            assert_eq!(rest.len(), 1, "a wake line carries one field");
            section.wake = rest[0].to_owned();
        }
        "status" => {
            section.status = line
                .strip_prefix("status ")
                .expect("a status line carries its record")
                .to_owned()
        }
        other => panic!("teleports.txt carries a {other} line"),
    }
}

fn tp_u64(text: &str, line: &str) -> u64 {
    text.parse()
        .unwrap_or_else(|error| panic!("{line}: {error}"))
}

fn tp_u32(text: &str, line: &str) -> u32 {
    text.parse()
        .unwrap_or_else(|error| panic!("{line}: {error}"))
}

fn tp_uuid(text: &str, line: &str) -> Uuid {
    Uuid::parse_str(text).unwrap_or_else(|error| panic!("{line}: {error}"))
}

fn tp_vec3(words: &[&str], line: &str) -> [f32; 3] {
    let mut out = [0.0f32; 3];
    for (slot, word) in out.iter_mut().zip(words) {
        *slot = word
            .parse()
            .unwrap_or_else(|error| panic!("{line}: {error}"));
    }
    out
}

fn tp_sha256(bytes: &[u8]) -> String {
    use sha2::{Digest, Sha256};
    Sha256::digest(bytes)
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect()
}

fn hex_decode(text: &str) -> Vec<u8> {
    assert!(
        text.len().is_multiple_of(2),
        "the hex in the recording has a half byte"
    );
    (0..text.len() / 2)
        .map(|i| u8::from_str_radix(&text[2 * i..2 * i + 2], 16).expect("the hex is hex"))
        .collect()
}

/// The section's script, as the recording's hash names it.
fn script_for(name: &str) -> &'static str {
    match name {
        "agent-region-here" => {
            include_str!("../../../../../fixtures/script-oracle/teleports-agent-region-here.lsl")
        }
        "agent-region-neighbour" => include_str!(
            "../../../../../fixtures/script-oracle/teleports-agent-region-neighbour.lsl"
        ),
        "agent-position-here" => {
            include_str!("../../../../../fixtures/script-oracle/teleports-agent-position-here.lsl")
        }
        "agent-position-neighbour" => include_str!(
            "../../../../../fixtures/script-oracle/teleports-agent-position-neighbour.lsl"
        ),
        "agent-grid-neighbour" => {
            include_str!("../../../../../fixtures/script-oracle/teleports-agent-grid-neighbour.lsl")
        }
        "owner-region-here" => {
            include_str!("../../../../../fixtures/script-oracle/teleports-owner-region-here.lsl")
        }
        "owner-region-neighbour" => include_str!(
            "../../../../../fixtures/script-oracle/teleports-owner-region-neighbour.lsl"
        ),
        "owner-position-here" => {
            include_str!("../../../../../fixtures/script-oracle/teleports-owner-position-here.lsl")
        }
        "owner-position-neighbour" => include_str!(
            "../../../../../fixtures/script-oracle/teleports-owner-position-neighbour.lsl"
        ),
        "owner-grid-neighbour" => {
            include_str!("../../../../../fixtures/script-oracle/teleports-owner-grid-neighbour.lsl")
        }
        "gate-severe-refused" => {
            include_str!("../../../../../fixtures/script-oracle/teleports-gate-severe-refused.lsl")
        }
        "gate-disabled" => {
            include_str!("../../../../../fixtures/script-oracle/teleports-gate-disabled.lsl")
        }
        "gate-owner-under-verylow" => include_str!(
            "../../../../../fixtures/script-oracle/teleports-gate-owner-under-verylow.lsl"
        ),
        "land-owner-leg" => {
            include_str!("../../../../../fixtures/script-oracle/teleports-land-owner-leg.lsl")
        }
        "land-rule-refused" => {
            include_str!("../../../../../fixtures/script-oracle/teleports-land-rule-refused.lsl")
        }
        "target-unseated" => {
            include_str!("../../../../../fixtures/script-oracle/teleports-target-unseated.lsl")
        }
        other => panic!("teleports.txt names a section {other} this replay does not know"),
    }
}

/// The set's own key text for one section's asset or item, as
/// `Sets/Teleports.cs`'s `TpAssetFor`/`TpItemFor` build it.
fn tp_key(base: u64, index: usize) -> Uuid {
    Uuid::parse_str(&format!(
        "00000000-0000-4000-8000-{:012x}",
        base + index as u64
    ))
    .expect("the set's key text is a key")
}

// ── The frame the replay drives ──────────────────────────────────────────────

/// The region ini one section's `[OSSL]` lines build, so the gate Ferroan runs
/// is the gate the pin ran and the two cannot drift. A section with no `ossl`
/// line ran under the shipped ceiling, which is no key at all.
fn ini_for(ossl: &[String]) -> String {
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

/// The `[OSSL]` section's keys of one region ini, in order, each as
/// `name = value` — the same reading `OsslGate::new` makes, written out so the
/// recording's `ossl` lines and the Rust config can be compared.
fn ossl_keys(ini: &str) -> Vec<String> {
    let mut in_ossl = false;
    let mut keys = Vec::new();
    for line in ini.lines() {
        let line = line.trim();
        if line.starts_with('[') {
            in_ossl = line == "[OSSL]";
            continue;
        }
        if in_ossl && let Some((name, value)) = line.split_once('=') {
            keys.push(format!("{} = {}", name.trim(), value.trim()));
        }
    }
    keys
}

/// The host every section's script runs in: the part the recording's `part`
/// line names, at the position it names, holding the one stored running LSL
/// item the section is rezzed as.
fn tp_part(section: &TpSection, index: usize) -> ObjectPart {
    let mut part = crate::xml::blank_part();
    part.uuid = Uuid::from_u128(TELEPORTS_PART);
    part.owner_id = section.part_owner;
    part.group_id = section.part_group;
    part.group_position = section.part_at;
    let mut row = crate::xml::blank_item(1);
    row.item_id = tp_key(TP_ITEM_BASE, index);
    row.parent_part_id = part.uuid;
    row.asset_id = tp_key(TP_ASSET_BASE, index);
    row.inv_type = INV_TYPE_LSL;
    row.asset_type = ASSET_TYPE_LSL_TEXT;
    row.running = true;
    part.items.push(row);
    part
}

/// The frame one section runs on: the region's own name, handle, world
/// location, size and scope; the parcel the `land` line names; the estate the
/// `estate` line names; the host; and the sink the door's answers are recorded
/// into. The avatars are seated by [`tp_seat`], after the frame is up and
/// before the script starts, as the pin seats them before it rez's.
fn tp_frame(section: &TpSection, index: usize, seen: TpSeen) -> TerrainFrame {
    let ini = ini_for(&section.ossl);
    assert_eq!(
        ossl_keys(&ini),
        section.ossl,
        "the {} section's ini does not carry the keys the recording lists",
        section.name
    );
    // The pin's `TestLandChannel.GetLandObject` answers one no-land parcel over
    // `UUID.Zero` and not group-owned (`TestLandChannel.cs` 78-93,
    // `docs/found/Q511.md`'s fact (d)), and every one of the sixteen sections
    // records that parcel. `test_parcel_bands` builds a parcel whose
    // `group_owned` is false outright, so a recording that carried a group-owned
    // land line fails here rather than installing a parcel that answers the
    // rule's last leg.
    assert!(
        !section.land_group_owned,
        "the {} section's land line is group-owned, and this rig cannot build one",
        section.name
    );
    let parcels = crate::parcels::test_parcel_bands(&[crate::parcels::ParcelBand {
        min_x: 0,
        max_x: section.size.0 as i32,
        owner: section.land_owner,
        group: section.land_group,
        flags: 0,
        name: String::new(),
    }]);
    let frame = TerrainFrame::with_object_settings(
        None,
        Some(parcels),
        Arc::new(vec![ObjectGroup {
            from_item_id: Uuid::nil(),
            rez_parameter: None,
            parts: vec![tp_part(section, index)],
        }]),
        None,
        PhysicsScaleLimits::default(),
        true,
        true,
        section.region_name.clone(),
        Config::parse(&ini).expect("the region ini parses"),
    )
    .expect("the frame opens");

    frame
        .set_region_info_model(crate::region_info::RegionInfoModel {
            sim_name: section.region_name.clone(),
            estate: crate::region_info::EstateInfo {
                owner: section.estate_owner,
                ..Default::default()
            },
            ..Default::default()
        })
        .expect("the frame is running")
        .blocking_wait()
        .expect("the region info did not install");
    frame
        .set_simulator_geo(crate::simulator_data::SimulatorGeo {
            world_loc: section.world_loc,
            size: section.size,
            scope_id: section.scope,
            ..Default::default()
        })
        .expect("the frame is running")
        .blocking_wait()
        .expect("the geometry did not install");
    frame
        .set_region_handle(section.region_handle)
        .expect("the frame is running")
        .blocking_wait()
        .expect("the handle did not install");
    // The sink the region points at a circuit seat in production; here it is a
    // recorder, and `true` because every agent this replay seats holds a seat
    // the door can deliver to. A `false` answer is the frame's own refusal and
    // the pin's body reads nothing of the door's answer either way (4527-4535).
    let recorder = Arc::clone(&seen);
    let sink: crate::server_teleport::ServerTeleportSender = Arc::new(move |agent, spec| {
        recorder
            .lock()
            .expect("the door's sink is not poisoned")
            .push((agent, spec));
        true
    });
    frame
        .set_server_teleport_sender(sink)
        .expect("the frame is running")
        .blocking_wait()
        .expect("the door's sink did not install");
    frame
}

/// The door's sink as this replay holds it: every `(agent, spec)` the frame
/// queued, in order.
type TpSeen = Arc<Mutex<Vec<(Uuid, ServerTeleport)>>>;

fn tp_seen() -> TpSeen {
    Arc::new(Mutex::new(Vec::new()))
}

/// Seat one avatar at the position the recording's `avatar` line names: the
/// presence the oracle's `SceneHelpers.AddScenePresence` gives, arrived, so the
/// child-agent leg of `OsslTeleportTarget` (4511-4512) reads as the pin's root
/// agent reads and not as Ferroan's constructor state
/// (`docs/found/Q511.md`).
fn tp_seat(frame: &TerrainFrame, agent: Uuid, at: [f32; 3]) {
    let feed = frame.new_feed();
    let link = ViewerLink {
        feed: Arc::clone(&feed),
        seeds_sent: Arc::new(AtomicBool::new(false)),
        circuit_open: Arc::new(AtomicBool::new(true)),
        look: Arc::new(AvatarLook {
            outfit: Default::default(),
            // `SceneHelpers.GenerateAgentData`'s two names.
            first_name: "testfirstname".to_owned(),
            last_name: "testlastname".to_owned(),
            title: String::new(),
            visual_params: Vec::new(),
            texture: Vec::new(),
            height: 1.8,
            hover: 0.0,
        }),
        teleport_flags: Arc::new(AtomicU32::new(1 << 7)),
        rights: DeleteRights::default(),
        god: crate::GodController::default(),
    };
    frame.attach(agent, link).unwrap().blocking_wait().unwrap();
    login(frame, agent, pose_at(at));
    frame
        .arrive(agent, pose_at(at), [1.0, 0.0, 0.0])
        .unwrap()
        .blocking_wait()
        .unwrap();
}

/// The section's region start through the frame, as the production region start
/// runs it, with the notes the sink carried. The wait ends on the recording's
/// own say count and not on a quiet sink: a body that parks in a sleep says its
/// marker only when the scheduler wakes it, which is 500 ms for the within-region
/// and refusal legs and 5 s for the three far ones, and a settle sized for the
/// first would cut the others off before they spoke.
fn tp_start(
    frame: &TerrainFrame,
    index: usize,
    source: &str,
    want_says: usize,
) -> (
    RegionScriptOutcome,
    Vec<RegionNote>,
    Option<(String, usize)>,
) {
    let item = RegionScriptItem {
        item_id: tp_key(TP_ITEM_BASE, index),
        part_id: Uuid::from_u128(TELEPORTS_PART),
        asset_id: tp_key(TP_ASSET_BASE, index),
    };
    let (tx, rx) = mpsc::channel();
    let sink: RegionSink = Box::new(move |note| {
        let _ = tx.send(note);
    });
    let outcome = frame
        .start_region_script(item, source.as_bytes(), true, sink, shipped_layout())
        .expect("the frame is running")
        .blocking_wait()
        .expect("the frame answered");
    // The session is read here and not after the drain below, because the two
    // readings are of two different moments. The pin freezes its engine clock
    // for the section, reads `run-state` and `wake` on the frozen clock where
    // the script is still parked in the sleep its body left, and only then
    // releases it so the body wakes and says its marker. Ferroan's scheduler
    // runs on its own clock, so the say count below waits for exactly that
    // wake: read afterwards, the script has woken, said and finished, and its
    // session answers `Waiting` where the recording's `run-state` says
    // `Sleeping`. A gate's kill is read the same way and answers no session at
    // all, which is the recording's `Killed` and its `terminated=` field.
    let session = tp_session(frame, index);
    let mut notes = Vec::new();
    let mut wait = TELEPORTS_WAIT;
    while sink_says(&notes).len() < want_says {
        match rx.recv_timeout(wait) {
            Ok(note) => {
                notes.push(note);
                wait = TELEPORTS_SETTLE;
            }
            Err(mpsc::RecvTimeoutError::Timeout) => break,
            Err(mpsc::RecvTimeoutError::Disconnected) => break,
        }
    }
    // Whatever the drive left past the last say: the gate's kill note rides
    // after its shout, and a drive that faulted says so here rather than as a
    // missing line.
    while let Ok(note) = rx.recv_timeout(TELEPORTS_SETTLE) {
        notes.push(note);
    }
    (outcome, notes, session)
}

/// The session Ferroan holds for the section's item on its own script thread:
/// the run state by the pin's name and the posted queue's depth, or `None` when
/// the run released the session, as a gate's kill does.
fn tp_session(frame: &TerrainFrame, index: usize) -> Option<(String, usize)> {
    let thread = frame
        .script_thread_handle()
        .expect("the frame is running")
        .blocking_wait()
        .expect("the frame answered")
        .expect("the frame's worker started no script thread");
    thread
        .session_state(tp_key(TP_ITEM_BASE, index))
        .expect("the thread answers the read-back")
        .map(|state| (state.runstate.name().to_owned(), state.queue.len()))
}

fn sink_says(notes: &[RegionNote]) -> Vec<HostSay> {
    notes
        .iter()
        .flat_map(|note| match note {
            RegionNote::Says(says) => says.clone(),
            _ => Vec::new(),
        })
        .collect()
}
// ── The drive and the compare ────────────────────────────────────────────────

/// One section's whole drive, read out of the frame before it is dropped: the
/// door's answers, the region start's outcome, the sink's notes and the session
/// Ferroan holds.
struct TpDriven {
    seen: Vec<(Uuid, ServerTeleport)>,
    outcome: RegionScriptOutcome,
    notes: Vec<RegionNote>,
    session: Option<(String, usize)>,
    handle: u64,
}

/// Drive one section: the recording's own rig installed, its avatars seated,
/// its script started, and every figure the compare reads taken off the frame
/// while the frame is still up.
fn tp_drive(sections: &[TpSection], index: usize) -> TpDriven {
    let section = &sections[index];
    let source = script_for(&section.name);
    let seen = tp_seen();
    let frame = tp_frame(section, index, Arc::clone(&seen));
    for (who, at) in &section.avatars {
        if let Some(at) = at {
            tp_seat(&frame, *who, *at);
        }
    }
    let (outcome, notes, session) = tp_start(&frame, index, source, section.says.len());
    let handle = frame
        .region_handle()
        .expect("the frame is running")
        .blocking_wait()
        .expect("the frame answered the handle");
    TpDriven {
        seen: seen
            .lock()
            .expect("the door's sink is not poisoned")
            .clone(),
        outcome,
        notes,
        session,
        handle,
    }
}

/// One section, whole: the rig the recording names, the script the recording's
/// hash names, the door's answers, the says, the state and the status.
fn tp_assert(sections: &[TpSection], index: usize, driven: &TpDriven) {
    let section = &sections[index];
    let name = section.name.as_str();
    assert_eq!(
        driven.handle, section.region_handle,
        "the {} section's frame did not take the recorded handle",
        section.name
    );
    assert_tp_door(name, section, &driven.seen);
    assert_tp_says(name, section, index, &driven.notes);
    assert_tp_state(name, section, driven);
}

/// The door: every spec the frame queued against the `tp` and `fail` lines the
/// pin recorded, in order. A `WithinRegion` carries no handle of its own — the
/// circuit answers the handle its arrival carries, as the pin's
/// `RequestTeleportLocation` reads `RegionInfo.RegionHandle` back — so it is
/// held to the section's own recorded region handle, and a `RegionName` is held
/// to the name and scope the pin's grid lookup was asked about, the sentence
/// itself being the circuit's (`ferroan-client`'s name-door tests carry it).
fn assert_tp_door(name: &str, section: &TpSection, seen: &[(Uuid, ServerTeleport)]) {
    let recorded = section.tps.len() + section.fails.len();
    assert_eq!(
        seen.len(),
        recorded,
        "the {name} section queued {} door calls and the pin recorded {recorded}",
        seen.len()
    );
    let mut tps = section.tps.iter().peekable();
    let mut fails = section.fails.iter().peekable();
    for (order, (agent, spec)) in seen.iter().enumerate() {
        match spec {
            ServerTeleport::WithinRegion {
                position,
                look_at,
                flags,
            } => {
                let want = tps
                    .next()
                    .unwrap_or_else(|| panic!("the {name} section's door call {order} is a within-region one and the recording has no {order}th tp line"));
                assert_eq!(
                    &want.agent, agent,
                    "the {name} section's door call {order} names another agent"
                );
                assert_eq!(
                    want.handle, section.region_handle,
                    "the {name} section's tp line carries a handle this region is not"
                );
                assert_tp_vectors(name, order, section, position, look_at, flags, want);
            }
            ServerTeleport::Region {
                handle,
                position,
                look_at,
                flags,
            } => {
                let want = tps
                    .next()
                    .unwrap_or_else(|| panic!("the {name} section's door call {order} is a far one and the recording has no {order}th tp line"));
                assert_eq!(
                    &want.agent, agent,
                    "the {name} section's door call {order} names another agent"
                );
                assert_eq!(
                    *handle, want.handle,
                    "the {name} section's door call {order} asked for another region"
                );
                assert_tp_vectors(name, order, section, position, look_at, flags, want);
            }
            ServerTeleport::RegionName {
                name: asked,
                scope,
                position,
                look_at,
                flags,
            } => {
                let (who, reason) = fails.next().unwrap_or_else(|| {
                    panic!(
                        "the {name} section's door call {order} is a region name and the pin \
                         recorded no fail line"
                    )
                });
                assert_eq!(
                    who, agent,
                    "the {name} section's door call {order} names another agent"
                );
                assert_eq!(
                    scope, &section.scope,
                    "the {name} section's name leg asked the grid about another scope"
                );
                assert_eq!(
                    reason,
                    &tp_not_found(asked),
                    "the {name} section's recorded refusal is not the pin's not-found sentence \
                     for the name the frame queued"
                );
                assert_eq!(
                    position, &section.call_pos,
                    "the {name} section's name leg carries another position"
                );
                assert_eq!(
                    look_at, &section.call_look,
                    "the {name} section's name leg carries another look"
                );
                assert_eq!(
                    *flags, TP_VIA_LOCATION,
                    "the {name} section's name leg carries another flag"
                );
            }
            ServerTeleport::Landmark { .. } => panic!(
                "the {name} section's door call {order} is a landmark read, and none of the six \
                 bodies asks for one: the landmark branch belongs to `llTeleportAgent` (Q482e), \
                 whose binding row is Q482b and whose replay is the landmark leg's own"
            ),
            ServerTeleport::RequestLocalTeleport { .. } => panic!(
                "the {name} section's door call {order} is the script door's own move, and none \
                 of the six bodies reaches it: `osLocalTeleportAgent` (Q511c) ends at \
                 `ScenePresence.LocalTeleport` with no entity-transfer module behind it, so its \
                 packet is recorded by the local-teleport rig and not by this set \
                 (`docs/found/Q511c.md`)"
            ),
            ServerTeleport::Home => panic!(
                "the {name} section's door call {order} is a home read, and none of the six bodies asks for one"
            ),
        }
    }
    assert!(
        tps.peek().is_none() && fails.peek().is_none(),
        "the {name} section recorded a door line Ferroan never queued"
    );
}

/// The two vectors and the flag one `tp` line carries. The look is the call's
/// own in all six bodies and the position is the call's own or, for the far
/// position form, the call's read into the neighbour region's cell; both are
/// the recording's, and the flag is 16 on every line because all six bodies
/// pass `TeleportFlags.ViaLocation` and no body reads what the door answers.
fn assert_tp_vectors(
    name: &str,
    order: usize,
    section: &TpSection,
    position: &[f32; 3],
    look_at: &[f32; 3],
    flags: &u32,
    want: &TpDoor,
) {
    assert_eq!(
        position, &want.position,
        "the {name} section's door call {order} carries another position"
    );
    assert_eq!(
        look_at, &want.look_at,
        "the {name} section's door call {order} carries another look, and the binding's two \
         trailing vectors are the only place either comes from"
    );
    assert_eq!(
        *flags, want.flags,
        "the {name} section's door call {order} carries another flag"
    );
    assert_eq!(
        *flags, TP_VIA_LOCATION,
        "the {name} section's door call {order} is not the flag all six bodies pass"
    );
    assert_eq!(
        *look_at, section.call_look,
        "the {name} section's door look is not the look its own call line carries"
    );
}

/// Every said line against the recording's, byte for byte, channel and all. The
/// pin's kill shout rides the sink as a say on `DEBUG_CHANNEL`
/// (`RegionNote::Says`), so a gate's section compares one line and the rest
/// compare their marker; the shout's own text names the script asset the set
/// numbered for the section, which is what makes the item's asset id a compared
/// fact rather than a fixture this replay invented.
fn assert_tp_says(name: &str, section: &TpSection, index: usize, notes: &[RegionNote]) {
    let got = sink_says(notes);
    assert_eq!(
        got.len(),
        section.says.len(),
        "the {name} section said {} lines, the pin recorded {}",
        got.len(),
        section.says.len()
    );
    for (index, (got, want)) in got.iter().zip(&section.says).enumerate() {
        assert_eq!(
            got.channel, want.0,
            "the {name} section's line {index} is on channel {}, the pin recorded {}",
            got.channel, want.0
        );
        assert_eq!(
            &got.message,
            &want.1,
            "the {name} section's line {index}: Ferroan says {:?}, the pin recorded {:?}",
            String::from_utf8_lossy(&got.message),
            String::from_utf8_lossy(&want.1)
        );
    }
    if section.killed() {
        let stop = section.terminated().to_owned();
        assert_eq!(
            got.last().map(|say| say.channel),
            Some(DEBUG_CHANNEL),
            "the {name} section's last line is not the pin's shout"
        );
        let asset = tp_key(TP_ASSET_BASE, index);
        assert_eq!(
            section.shouted_asset().as_ref(),
            Some(&asset),
            "the {name} section's shout names an asset the set did not number for it"
        );
        assert_eq!(
            got.last()
                .map(|say| String::from_utf8_lossy(&say.message).into_owned()),
            Some(format!(
                "Script error: Script {asset} encountered a problem and was stopped: {stop}"
            )),
            "the {name} section's shout is not the pin's kill line"
        );
    }
}

/// The state and the status: the outcome the region start answered, the note
/// the sink carried last, and the session Ferroan holds on its own script
/// thread against the recording's `run-state`, `wake` and `status` lines.
fn assert_tp_state(name: &str, section: &TpSection, driven: &TpDriven) {
    if section.killed() {
        let stop = section.terminated().to_owned();
        assert_ne!(
            stop, "-",
            "the {} section stopped without a reason",
            section.name
        );
        assert_eq!(
            driven.outcome,
            RegionScriptOutcome::Refused(stop.clone()),
            "the {name} stance did not stop the script with the gate's text"
        );
        assert!(
            matches!(driven.notes.last(), Some(RegionNote::Killed { message }) if message == &stop),
            "the {name} stance's last note is not the pin's stop: {:?}",
            driven.notes
        );
        assert!(
            driven.session.is_none(),
            "the {name} section's recording says the script died and left nothing, and Ferroan \
             still holds it: {:?}",
            driven.session
        );
        assert!(
            section.status.contains("RunState=Killed")
                && section.status.contains("GeneralEnable=False"),
            "the {name} section's stopped script is not killed: {}",
            section.status
        );
        assert_eq!(
            section.wake, "none",
            "the {} section's stop carries a wake",
            section.name
        );
        return;
    }

    assert!(
        matches!(driven.outcome, RegionScriptOutcome::Started { .. }),
        "the {name} section did not start: {:?}",
        driven.outcome
    );
    assert!(
        section.status.contains("RunState=Sleeping")
            && section.status.contains("Enabled=True")
            && section.status.contains("GeneralEnable=True"),
        "the {name} section's script is not the sleeping one the pin left: {}",
        section.status
    );
    assert!(
        section.status.ends_with(" terminated=-"),
        "the {} section's status carries a stop reason",
        section.name
    );

    let (runstate, queue) = driven
        .session
        .clone()
        .unwrap_or_else(|| panic!("the {name} section's Ferroan run left no held session"));
    assert_eq!(queue, 0, "the {name} section left events queued");
    assert!(
        section.status.contains("queued=0"),
        "the {name} section's recording left events queued: {}",
        section.status
    );

    // The wake is the sleep the body left, in the pin's milliseconds, and
    // Ferroan answers it as the seconds the engine holds the script for.
    let wake: f32 = section.wake.parse::<f32>().unwrap_or_else(|error| {
        panic!(
            "the {} section's wake is not a number: {error}",
            section.name
        )
    }) / 1000.0;
    if let RegionScriptOutcome::Started { sleep, .. } = &driven.outcome {
        if name == TARGET_UNSEATED {
            // The one section that does not match, and the reason is the pin's
            // engine and not the port: the body ran nothing at all, said its
            // marker and finished, and the pin's scheduler parks a finished
            // script as `Sleeping` with a 15 ms wake of its own. Ferroan holds
            // the same session as `Waiting`, which is the state its own
            // `RunState` names for a script neither in a handler nor parked in
            // a sleep it asked for, and it leaves no sleep on the run.
            assert_eq!(
                *sleep, 0.0,
                "the {name} section left a sleep, and its body ran nothing"
            );
            assert_eq!(
                runstate, "Waiting",
                "the {name} section's held session is not the unparked one Ferroan answers"
            );
            assert_eq!(
                section.run_state, "Sleeping",
                "the {name} section's recording is no longer the engine's own park"
            );
            assert_eq!(
                section.wake, "15",
                "the {name} section's recording no longer carries the 15 ms park"
            );
            assert!(
                section.tps.is_empty() && section.fails.is_empty(),
                "the {name} section reached the door, and its target is not seated"
            );
            return;
        }
        assert_eq!(
            *sleep, wake,
            "the {name} section's park is not the wake the pin's body left"
        );
    }
    assert_eq!(
        runstate, section.run_state,
        "the {name} section's Ferroan run state is not the recorded one"
    );
}

/// The section whose target the region does not hold — the one whose run state
/// the pin's engine and not the port decides.
const TARGET_UNSEATED: &str = "target-unseated";

/// The sixteen section slugs in the recording's own order, which is the order
/// the set numbered its asset and item ids by and the order this replay drives
/// them in.
const TP_SECTIONS: [&str; 16] = [
    "agent-region-here",
    "agent-region-neighbour",
    "agent-position-here",
    "agent-position-neighbour",
    "agent-grid-neighbour",
    "owner-region-here",
    "owner-region-neighbour",
    "owner-position-here",
    "owner-position-neighbour",
    "owner-grid-neighbour",
    "gate-severe-refused",
    "gate-disabled",
    "gate-owner-under-verylow",
    "land-owner-leg",
    "land-rule-refused",
    TARGET_UNSEATED,
];

/// The sections that carry an `[OSSL]` line, in the recording's order. The other
/// nine ran under the shipped ceiling, which is no key at all.
const TP_STANCED: [&str; 7] = [
    "agent-region-here",
    "agent-region-neighbour",
    "agent-grid-neighbour",
    "gate-disabled",
    "land-owner-leg",
    "land-rule-refused",
    TARGET_UNSEATED,
];

/// The row's fixed ids and geometry, spelled here as the recording spells them
/// and not read off the implementation.
const TP_REGION_NAME: &str = "Unit test region";
const TP_REGION_HANDLE: u64 = 1125899907366912;
const TP_WORLD: (u32, u32) = (262144, 524288);
const TP_SIZE: (u32, u32) = (256, 256);
const TP_SCOPE: &str = "00000000-0000-0000-0000-00000511000a";
/// The part's owner, the estate owner on fourteen sections and the agent the
/// three `osTeleportOwner` forms pass.
const TP_HOST: &str = "00000000-0000-0000-0000-000005110002";
/// The part's group tag.
const TP_TAG: &str = "00000000-0000-0000-0000-000005110008";
/// The agent the five `osTeleportAgent` sections name.
const TP_AGENT: &str = "00000000-0000-0000-0000-000005110003";
/// The stranger: the estate owner on the two land sections and the unseated
/// target of the last.
const TP_STRANGER: &str = "00000000-0000-0000-0000-000005110004";
/// `TestLandChannel`'s no-land parcel, over `UUID.Zero` and not group-owned.
const TP_NO_LAND: &str = "00000000-0000-0000-0000-000000000000";
const TP_SEATED_AT: [f32; 3] = [128.0, 128.0, 25.0];
const TP_CALL_POS: [f32; 3] = [30.0, 40.0, 25.0];
/// The position the two far-position sections pass: past the region's own
/// 256 m in X, so the body reads it as an offset from this region's corner and
/// sends it to cell (1025, 2048) with a 44 m remainder.
const TP_CALL_OUTSIDE: [f32; 3] = [300.0, 40.0, 25.0];
const TP_CALL_LOOK: [f32; 3] = [1.0, 0.0, 0.0];

fn tp_index(name: &str) -> usize {
    TP_SECTIONS
        .iter()
        .position(|slug| *slug == name)
        .unwrap_or_else(|| panic!("the recording carries no {name} section"))
}

// ── The tests ────────────────────────────────────────────────────────────────

/// The recording's own shape: the sixteen sections in the row's order, one
/// script each behind the hash its line carries, and the rig facts every one of
/// them repeats — the region, the host, the no-land parcel, the two seated
/// avatars and the unseated stranger, the call's two vectors and its one say.
#[test]
fn the_recording_is_what_the_row_names() {
    let (sections, scripts) = tp_recording();
    let names: Vec<&str> = sections
        .iter()
        .map(|section| section.name.as_str())
        .collect();
    assert_eq!(
        names, TP_SECTIONS,
        "the recording is not the sixteen sections in the row's order"
    );
    assert_eq!(
        scripts.len(),
        TP_SECTIONS.len(),
        "the recording does not list one script per section"
    );
    for (index, (file, hash)) in scripts.iter().enumerate() {
        let section = &sections[index];
        assert_eq!(
            file,
            &format!("teleports-{}.lsl", section.name),
            "the {} script line names another file",
            section.name
        );
        assert_eq!(
            hash,
            &tp_sha256(script_for(&section.name).as_bytes()),
            "the {} section is not the recording of the script in fixtures",
            section.name
        );
    }

    let stanced: Vec<&str> = sections
        .iter()
        .filter(|section| !section.ossl.is_empty())
        .map(|section| section.name.as_str())
        .collect();
    assert_eq!(
        stanced, TP_STANCED,
        "another section carries an [OSSL] line"
    );

    for section in &sections {
        let name = section.name.as_str();
        assert_eq!(
            section.engine, "InWorldz.Phlox",
            "the {name} section ran on another engine"
        );
        assert_eq!(
            section.region_name, TP_REGION_NAME,
            "the {name} section's region"
        );
        assert_eq!(
            section.region_handle, TP_REGION_HANDLE,
            "the {name} section's region handle is not the one grid cell (1024, 2048) packs"
        );
        assert_eq!(
            section.world_loc, TP_WORLD,
            "the {name} section's world location"
        );
        assert_eq!(section.size, TP_SIZE, "the {name} section's size");
        assert_eq!(
            section.scope.to_string(),
            TP_SCOPE,
            "the {name} section's scope"
        );
        assert_eq!(
            section.part_owner.to_string(),
            TP_HOST,
            "the {name} section's host owner"
        );
        assert_eq!(
            section.part_group.to_string(),
            TP_TAG,
            "the {name} section's group tag"
        );
        assert_eq!(
            section.part_at, TP_SEATED_AT,
            "the {name} section's host position"
        );
        assert_eq!(
            section.land_owner.to_string(),
            TP_NO_LAND,
            "the {name} section's land owner"
        );
        assert_eq!(
            section.land_group.to_string(),
            TP_NO_LAND,
            "the {name} section's land group"
        );
        assert!(
            !section.land_group_owned,
            "the {name} section's land is group-owned"
        );
        assert_eq!(
            section.call_look, TP_CALL_LOOK,
            "the {name} section's call look"
        );
        // The call's own position is not the same in every section — the far
        // position sections pass 300 m, past the region's 256 — so the census
        // holds only the two figures the row's six bodies share and the
        // per-section compare holds the position the section's own door line
        // carries against the spec the frame queued.
        assert_eq!(
            (section.call_pos[1], section.call_pos[2]),
            (TP_CALL_POS[1], TP_CALL_POS[2]),
            "the {name} section's call carries another height or depth"
        );
        assert!(
            section.call_pos[0] == TP_CALL_POS[0] || section.call_pos[0] == TP_CALL_OUTSIDE[0],
            "the {name} section's call position is neither the one inside the region nor the \
             one past it"
        );
        assert_eq!(
            section.avatars.len(),
            3,
            "the {name} section seats another number of avatars"
        );
        assert_eq!(
            section.avatars[0].0.to_string(),
            TP_AGENT,
            "the {name} section's first avatar"
        );
        assert_eq!(
            section.avatars[0].1,
            Some(TP_SEATED_AT),
            "the {} section's agent",
            name
        );
        assert_eq!(
            section.avatars[1].0.to_string(),
            TP_HOST,
            "the {name} section's second avatar"
        );
        assert_eq!(
            section.avatars[1].1,
            Some(TP_SEATED_AT),
            "the {} section's host",
            name
        );
        assert_eq!(
            section.avatars[2].0.to_string(),
            TP_STRANGER,
            "the {name} section's third avatar"
        );
        assert_eq!(
            section.avatars[2].1, None,
            "the {name} section seats the stranger, and no section of this row unseats him but the last"
        );
        assert_eq!(
            section.says.len(),
            1,
            "the {name} section said another number of lines"
        );
        let estate = if matches!(name, "land-owner-leg" | "land-rule-refused") {
            TP_STRANGER
        } else {
            TP_HOST
        };
        assert_eq!(
            section.estate_owner.to_string(),
            estate,
            "the {name} section's estate is not the one the row puts a stranger on"
        );
    }
}

/// The door census: ten `tp` lines and two `fail` lines in sixteen sections, on
/// the sections the row names, and none at all on the four the gate stops, the
/// land rule refuses and the unseated target never reaches.
#[test]
fn the_recording_carries_the_destination_on_twelve_sections() {
    let (sections, _) = tp_recording();
    let with_door: Vec<(&str, usize, usize)> = sections
        .iter()
        .map(|section| {
            (
                section.name.as_str(),
                section.tps.len(),
                section.fails.len(),
            )
        })
        .filter(|(_, tps, fails)| *tps + *fails != 0)
        .collect();
    assert_eq!(
        with_door,
        vec![
            ("agent-region-here", 1, 0),
            ("agent-region-neighbour", 0, 1),
            ("agent-position-here", 1, 0),
            ("agent-position-neighbour", 1, 0),
            ("agent-grid-neighbour", 1, 0),
            ("owner-region-here", 1, 0),
            ("owner-region-neighbour", 0, 1),
            ("owner-position-here", 1, 0),
            ("owner-position-neighbour", 1, 0),
            ("owner-grid-neighbour", 1, 0),
            ("gate-owner-under-verylow", 1, 0),
            ("land-owner-leg", 1, 0),
        ],
        "the recording's door lines are not the twelve the row's six bodies reach"
    );
    for section in sections.iter().filter(|section| section.killed()) {
        assert!(
            section.tps.is_empty() && section.fails.is_empty(),
            "the {} section stopped at the gate and still reached the door",
            section.name
        );
    }
    // The two refusals the gate does not make: the land rule's, and the
    // unseated target's.
    for name in ["land-rule-refused", TARGET_UNSEATED] {
        let section = section_of_name(&sections, name);
        assert!(
            section.tps.is_empty() && section.fails.is_empty(),
            "the {name} section reached the door"
        );
    }
}

/// The four region-name sections: the two the grid resolves to this region and
/// the two it does not. A foreign name leaves the loop for the circuit's grid
/// read, so those two compare the name and the scope the frame queued and hold
/// the recorded sentence to the shape the circuit answers with.
#[test]
fn the_region_name_sections_match_the_recording() {
    let (sections, _) = tp_recording();
    for name in [
        "agent-region-here",
        "agent-region-neighbour",
        "owner-region-here",
        "owner-region-neighbour",
    ] {
        let index = tp_index(name);
        let driven = tp_drive(&sections, index);
        tp_assert(&sections, index, &driven);
    }
}

/// The six position and grid sections: the two within-region positions, the two
/// far positions and the two grid coordinates. The far position section is the
/// one whose door line carries a cell the call's own position does not name —
/// 300 m reads as cell (1025, 2048) with a 44 m remainder — so its handle and
/// its position are both compared against the recording.
#[test]
fn the_position_and_grid_sections_match_the_recording() {
    let (sections, _) = tp_recording();
    for name in [
        "agent-position-here",
        "agent-position-neighbour",
        "agent-grid-neighbour",
        "owner-position-here",
        "owner-position-neighbour",
        "owner-grid-neighbour",
    ] {
        let index = tp_index(name);
        let driven = tp_drive(&sections, index);
        tp_assert(&sections, index, &driven);
    }
}

/// The five sections the gate and the land rule decide: the two the gate stops
/// with its own text, the `TlNone` owner form the shipped VeryLow ceiling
/// admits, the section the part's own owner admits under a stranger's estate,
/// and the section the stranger's estate refuses.
#[test]
fn the_gate_and_land_sections_match_the_recording() {
    let (sections, _) = tp_recording();
    for name in [
        "gate-severe-refused",
        "gate-disabled",
        "gate-owner-under-verylow",
        "land-owner-leg",
        "land-rule-refused",
    ] {
        let index = tp_index(name);
        let driven = tp_drive(&sections, index);
        tp_assert(&sections, index, &driven);
    }
}

/// The last section, and the one the pin's engine decides alone: an avatar the
/// region does not hold, so `OsslTeleportTarget` (4510-4511) answers null, the
/// body runs nothing and says its marker. The pin's scheduler parks a finished
/// script as `Sleeping` with a 15 ms wake of its own; Ferroan holds the same
/// session as `Waiting` with no sleep, which is what its own `RunState` names
/// for a script neither in a handler nor parked in a sleep it asked for. The
/// section is driven and compared on everything the two agree on — the door
/// reached nothing, the marker said, the status enabled — and on the divergence
/// itself, so a change on either side reddens here rather than passing.
#[test]
fn the_unseated_target_section_records_the_engines_own_park() {
    let (sections, _) = tp_recording();
    let index = tp_index(TARGET_UNSEATED);
    let section = section_of_name(&sections, TARGET_UNSEATED);
    let source = script_for(TARGET_UNSEATED);
    assert!(
        source.contains(TP_STRANGER),
        "the {TARGET_UNSEATED} section's script does not name the unseated avatar"
    );
    assert!(
        !source.contains(TP_AGENT) && !source.contains(TP_HOST),
        "the {TARGET_UNSEATED} section's script names an avatar the region holds"
    );
    let driven = tp_drive(&sections, index);
    assert!(
        driven.seen.is_empty(),
        "the {TARGET_UNSEATED} section reached the door, and its target is not seated: {:?}",
        driven.seen
    );
    assert_tp_says(TARGET_UNSEATED, section, index, &driven.notes);
    assert_tp_state(TARGET_UNSEATED, section, &driven);
}

fn section_of_name<'a>(sections: &'a [TpSection], name: &str) -> &'a TpSection {
    sections
        .iter()
        .find(|section| section.name == name)
        .unwrap_or_else(|| panic!("teleports.txt carries no {name} section"))
}
