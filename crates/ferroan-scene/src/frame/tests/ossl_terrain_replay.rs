// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

//! Q519's eight `os*` terrain calls (the P4.G15.3 row) against the pin:
//! `fixtures/script-oracle/ossl-terrain.txt`, written by `tools/script-oracle`
//! from a real Phlox engine on the Tranquillity pin with the pin's own
//! `EstateManagementModule` added to the scene, replayed here.
//!
//! The recording's conditions, and the stance the replay gives them:
//!
//! - The oracle harness scene registers no permissions module
//!   (`SceneHelpers.SetupScene` adds the gods module and the services, and
//!   only `PermissionsModule` subscribes `OnTerraformLand` and
//!   `OnIsAdministrator`), so the pin's `CanTerraformLand` and `IsGod` answer
//!   their handler-less `true` (`Scene.Permissions.cs` 833-845, 883-895) and
//!   every write in the recording lands. The replay's frames run
//!   [`PermissionMode::NoModule`] through `set_edit_permissions` — the
//!   stance a region without the module runs under, the one
//!   `can_terraform_land`'s handler-less arm and `is_god`'s `NoModule` arm
//!   both answer through — and the settings scenes carry the same mode.
//! - The estate settings are read off the frame the recorded script ran on,
//!   through its own handshake fan. Each run section's frame carries one
//!   open-circuit viewer and a stand-in builder installed through
//!   `TerrainFrame::set_handshake_builder`; the builder records the
//!   `TerrainSettings` the frame's `send_region_handshake_to_all` hands it
//!   (`EstateManagementModule.cs` 251-253, 325-327, 710-712 over 205-208) and
//!   stamps the packet's twelve terrain fields. After each recorded run the
//!   recording's `settings` and `elevations` line — the pin's harness reading
//!   `RegionInfo.RegionSettings` beside the run — is compared against that
//!   model, whole (both texture sets and all eight elevations; the packet
//!   carries one set of four detail ids and the eight elevations, so the log
//!   carries what the packet cannot), and against the fanned packet's own
//!   fields. So the Lua→`SceneArgs` marshalling of the three estate calls — the
//!   int and key slots of `osSetTerrainTexture`, the list and type of
//!   `osSetTerrainTextures`, the corner and two `ConvToFloat` heights of
//!   `osSetTerrainTextureHeight` — is on the compared path, the way the heights
//!   section's cell reads pin the two height bindings. The frame owns the scene
//!   (D39) and this row's busy-file rule still lets it touch `frame.rs` for the
//!   module line and the dispatch arms alone, so the fan — not a new observation
//!   request — is the seam that carries the model out of the frame thread.
//! - The settings scenes remain as the per-call cross-check: the same
//!   `Scene::scene_call` the frame's request loop reaches
//!   (`Request::ScriptScene` -> `answer` -> `scene_call`, the direct-call path
//!   the make-notecard replay drives), driven call by call on a scene the test
//!   holds, where each run's calls answer the pin's silence or its `ShoutError`
//!   in order and the eight slots accumulate after each. Every call in the
//!   recording's script runs as the scene call the trampoline makes for it, in
//!   order, on one accumulating scene, so the settings after run N are the
//!   settings run N left. The script-observable lines — the says, the shouts,
//!   the two kill sections — replay through the production region start, and the
//!   drives cross-check: a call the script makes but the scene drive does not
//!   moves no slot the recording names.
//! - The heightmap reads compare against `TerrainFrame::ground`, the frame's
//!   own cell read: `Heightmap::height_at` at an interior integer coordinate
//!   is the cell itself (the bilinear weights collapse at `dx = dy = 0`,
//!   height.rs 399-432), and every point the recording reads is interior. The
//!   write the call queues rides the pending mutation the frame loop drains
//!   after the answer (`scene_os_terrain_height.rs`), so the read after the
//!   run sees what the script's own `osGetTerrainHeight` said during it.
//! - The settings scenes open on the pin's fresh `RegionSettings`: the four
//!   classic and four PBR slots at the nil UUID (the field initialisers,
//!   `RegionSettings.cs` 225-282 — the zero substitution lives on the
//!   property's setter and the estate methods never write zero) and the
//!   elevations at 10 and 60 (286-339). The recording's first read of each
//!   section is that state, and the replay installs it.
//!
//! The sections and what each proves:
//!
//! - heights: the row's three points and the deprecated pair's point, each
//!   set answered and read back through the exact F text, the four stored
//!   cells read off the frame after the run, and the past-the-region pair on
//!   both names with its coordinate shouts and 0 / 0f answers.
//! - textures: each classic slot through `osSetTerrainTexture`, the level and
//!   zero-UUID refusals, the four-slot form at types 2, 0 and 1 with the
//!   empty entries, the planted inventory names through the type-0 refusal
//!   and the type-1 fallback, and the three shout forms — every run proved by
//!   the eight-slot settings read beside it.
//! - elevations: the four corners and the invalid one, with the clamp's two
//!   cases, proved by the eight-elevation read.
//! - flush: the run's three markers and the silence — the taint reaches
//!   viewers, and the recording's scene has none.
//! - gate and threat: the master switch's kill and the handler's own threat
//!   refusal, each a stopped script with the pin's terminated text, the
//!   marker say and the kill shout.
//! - gate-reset: the master switch's kill run twice over one reset, the
//!   second flush answered at the throttle so the script says its after
//!   marker and lives. It is the section the flush marker's `gate=handler`
//!   exists for: a generated master-switch test in front of the handler takes
//!   no stamp on the first kill and refuses the second call the pin returns.
//!
//! The twelve `.lsl` inputs are the scripts the recording is of — the reset
//! section runs the gate section's own, so seven sections and twelve inputs
//! — and every run's `script` line ties it to its input by hash, and
//! `ossl-terrain.sha256` covers the recording.

use super::*;
use crate::client_flags::PermissionMode;
use crate::stored_scene::StoredScene;
use crate::terrain_handshake::TerrainSettings;
use ferroan_scripting::{ListValue, RegionNote, SceneArgs, SceneOwner, SessionId};

/// The pin the recording is of (REFERENCES.md, `OpenSim-Tranquillity`).
const OSSL_TERRAIN_PIN: &str = "7dbaf74dd6d4c520d31875b7e37a31fade29323a";

/// The quiet window the sink collection runs to after the start's answer: the
/// notes arrive with the drive, so this much silence proves nothing more is
/// coming, and the settings drives' wait for one answer.
const OSSL_TERRAIN_SETTLE: Duration = Duration::from_millis(500);
const OSSL_TERRAIN_WAIT: Duration = Duration::from_secs(60);

/// The recorded part and the per-section run items: the part carries one
/// running LSL item per run, as the oracle's `RezScriptInto` rezzes one per
/// run, and the script thread holds an instance by its item id.
const OSSL_TERRAIN_PART: u128 = 0x4519_0001;
const OSSL_TERRAIN_OWNER: u128 = 0x4519_0002;
const OSSL_TERRAIN_ITEM_HEIGHTS: u128 = 0x4519_0010;
const OSSL_TERRAIN_ITEM_TEXTURES: u128 = 0x4519_0020;
const OSSL_TERRAIN_ITEM_ELEVATIONS: u128 = 0x4519_0030;
const OSSL_TERRAIN_ITEM_FLUSH: u128 = 0x4519_0040;
const OSSL_TERRAIN_ITEM_GATE: u128 = 0x4519_0050;
const OSSL_TERRAIN_ITEM_THREAT: u128 = 0x4519_0051;
const OSSL_TERRAIN_ITEM_GATE_RESET: u128 = 0x4519_0052;

/// The two viewers the handshake-tail test attaches: the one on the
/// recording's stance, and the one on the Enforce scene whose gate refuses
/// the write.
const OSSL_TERRAIN_VIEWER: u128 = 0x4519_0060;
const OSSL_TERRAIN_STRICT_VIEWER: u128 = 0x4519_0061;

/// The viewer each run section's frame attaches: the recorded runs' frames
/// carry one open-circuit viewer and the fan log, so the estate writes the
/// script makes fan to it and the model the fan hands the builder is read off
/// the frame that ran the script.
const OSSL_TERRAIN_FAN_VIEWER: u128 = 0x4519_0062;

/// The planted items the name walk finds, and the keys the texture runs
/// write: the same pinned ids the oracle set declares, so the settings the
/// recording names are the settings these constants drive. A divergence
/// between the two reddens the section's first settings read.
const PLANTED_TEXTURE: &str = "00000000-0000-0000-0000-000005190030";
const PLANTED_MATERIAL: &str = "00000000-0000-0000-0000-000005190031";
const PLANTED_TEXTURE_ITEM: u128 = 0x4519_0030;
const PLANTED_MATERIAL_ITEM: u128 = 0x4519_0031;
const PLANTED_TEXTURE_NAME: &str = "planted-texture";
const PLANTED_MATERIAL_NAME: &str = "planted-material";

const KEY_A: &str = "00000000-0000-0000-0000-000005190001";
const KEY_B: &str = "00000000-0000-0000-0000-000005190002";
const KEY_C: &str = "00000000-0000-0000-0000-000005190003";
const KEY_D: &str = "00000000-0000-0000-0000-000005190004";
const KEY_E: &str = "00000000-0000-0000-0000-000005190005";
const KEY_ZERO: &str = "00000000-0000-0000-0000-000000000000";
const KEY_F0: &str = "00000000-0000-0000-0000-000005190006";
const KEY_F1: &str = "00000000-0000-0000-0000-000005190007";
const KEY_F2: &str = "00000000-0000-0000-0000-000005190008";
const KEY_F3: &str = "00000000-0000-0000-0000-000005190009";
const KEY_G0: &str = "00000000-0000-0000-0000-00000519000a";
const KEY_G2: &str = "00000000-0000-0000-0000-00000519000c";
const KEY_H1: &str = "00000000-0000-0000-0000-00000519000d";
const KEY_H3: &str = "00000000-0000-0000-0000-00000519000f";
const KEY_J0: &str = "00000000-0000-0000-0000-000005190010";
const KEY_J1: &str = "00000000-0000-0000-0000-000005190011";
const KEY_J2: &str = "00000000-0000-0000-0000-000005190012";
const KEY_J3: &str = "00000000-0000-0000-0000-000005190013";

/// One recorded run: its name, the script's hash and the bytes it said (the
/// script's own llSays and the engine's shouts, channel and all, in order).
/// The queue line beside it is asserted at the parse: every run in the
/// recording left an empty queue, as a settled script does.
struct TerrainRun {
    name: String,
    script: String,
    says: Vec<(i32, Vec<u8>)>,
}

/// One recorded state read of a section: the eight settings slots, the eight
/// elevations, or one stored heightmap cell.
#[derive(Clone)]
enum TerrainRead {
    Settings([Uuid; 8]),
    Elevations([f64; 8]),
    Heightmap(i32, i32, f32),
}

/// One recorded event of a section: a run, or a read.
enum TerrainEvent {
    Run(TerrainRun),
    Read(TerrainRead),
}

/// The recorded kill-shaped section: the config line, the script's hash and
/// asset, the says, the termination reason and the settled state.
///
/// The two kill sections record one run and end `RunState=Killed`.
/// `gate-reset` records two runs of one script over one reset: its says are
/// both runs' in order, `reset_at` is the index the second run's lines start
/// at, `reset_from` the run state the harness read when it reset, and the
/// section's one `status` line the state the second run settled on.
struct TerrainGate {
    config: String,
    script: String,
    asset: String,
    says: Vec<(i32, Vec<u8>)>,
    reset_at: Option<usize>,
    reset_from: String,
    terminated: String,
    on_run_queue: bool,
    queue: usize,
}

/// One recorded section: its name, its config line, its engine (the run
/// sections name it, the kill sections do not) and its events in the file's
/// order.
struct TerrainSection {
    name: String,
    config: String,
    engine: Option<String>,
    events: Vec<TerrainEvent>,
    gate: Option<TerrainGate>,
}

impl TerrainSection {
    fn runs(&self) -> Vec<&TerrainRun> {
        self.events
            .iter()
            .filter_map(|event| match event {
                TerrainEvent::Run(run) => Some(run),
                TerrainEvent::Read(_) => None,
            })
            .collect()
    }

    fn reads(&self) -> Vec<&TerrainRead> {
        self.events
            .iter()
            .filter_map(|event| match event {
                TerrainEvent::Read(read) => Some(read),
                TerrainEvent::Run(_) => None,
            })
            .collect()
    }

    fn gate(&self) -> &TerrainGate {
        self.gate
            .as_ref()
            .unwrap_or_else(|| panic!("the {} section records no gate", self.name))
    }
}

/// The whole recording: the four run sections and the three kill-shaped
/// sections.
struct TerrainRecording {
    sections: Vec<TerrainSection>,
}

impl TerrainRecording {
    fn section(&self, name: &str) -> &TerrainSection {
        self.sections
            .iter()
            .find(|section| section.name == name)
            .unwrap_or_else(|| panic!("the recording holds no {name} section"))
    }
}

/// The run's script: the fixture input of the run's name.
fn ossl_terrain_input(name: &str) -> &'static str {
    match name {
        "heights" => include_str!("../../../../../fixtures/script-oracle/ossl-terrain-heights.lsl"),
        "base" => include_str!("../../../../../fixtures/script-oracle/ossl-terrain-base.lsl"),
        "badtext" => {
            include_str!("../../../../../fixtures/script-oracle/ossl-terrain-badtext.lsl")
        }
        "two" => include_str!("../../../../../fixtures/script-oracle/ossl-terrain-two.lsl"),
        "classic" => {
            include_str!("../../../../../fixtures/script-oracle/ossl-terrain-classic.lsl")
        }
        "pbr" => include_str!("../../../../../fixtures/script-oracle/ossl-terrain-pbr.lsl"),
        "names" => include_str!("../../../../../fixtures/script-oracle/ossl-terrain-names.lsl"),
        "shouts" => include_str!("../../../../../fixtures/script-oracle/ossl-terrain-shouts.lsl"),
        "elevations" => {
            include_str!("../../../../../fixtures/script-oracle/ossl-terrain-elevations.lsl")
        }
        "flush" => include_str!("../../../../../fixtures/script-oracle/ossl-terrain-flush.lsl"),
        other => panic!("the recording holds a run of unknown name {other}"),
    }
}

/// One kill-shaped section's script. The reset section runs the gate
/// section's own script: the two sections differ in what happens after the
/// kill, not in what the script says into it, and a second input would only
/// give the recording a second hash to compare.
fn ossl_terrain_gate_input(name: &str) -> &'static str {
    match name {
        "gate" => include_str!("../../../../../fixtures/script-oracle/ossl-terrain-gate.lsl"),
        "gate-reset" => {
            include_str!("../../../../../fixtures/script-oracle/ossl-terrain-gate.lsl")
        }
        "threat" => include_str!("../../../../../fixtures/script-oracle/ossl-terrain-threat.lsl"),
        other => panic!("the {other} section is not a kill section"),
    }
}

fn ossl_terrain_recording() -> TerrainRecording {
    let text = include_str!("../../../../../fixtures/script-oracle/ossl-terrain.txt");
    let digest = include_str!("../../../../../fixtures/script-oracle/ossl-terrain.sha256");
    assert_eq!(
        ossl_terrain_sha256(text.as_bytes()),
        digest.trim(),
        "the digest does not cover the recording"
    );

    let mut sections: Vec<TerrainSection> = Vec::new();
    let mut run: Option<TerrainRun> = None;
    for line in text.lines() {
        let (key, rest) = line
            .split_once(' ')
            .unwrap_or_else(|| panic!("a recording line has no value: {line}"));
        match key {
            "pin" => {
                assert!(
                    sections.is_empty() && run.is_none(),
                    "the pin line is not the recording's first"
                );
                assert_eq!(
                    rest, OSSL_TERRAIN_PIN,
                    "ossl-terrain.txt is not the recording at the pin"
                );
            }
            "section" => {
                assert!(run.is_none(), "a section opens inside a run");
                let kill = rest == "gate" || rest == "threat" || rest == "gate-reset";
                sections.push(TerrainSection {
                    name: rest.to_owned(),
                    config: String::new(),
                    engine: None,
                    events: Vec::new(),
                    gate: kill.then(|| TerrainGate {
                        config: String::new(),
                        script: String::new(),
                        asset: String::new(),
                        says: Vec::new(),
                        reset_at: None,
                        reset_from: String::new(),
                        terminated: String::new(),
                        on_run_queue: false,
                        queue: 0,
                    }),
                });
            }
            "config" => {
                let section = last_section(&mut sections, key);
                assert!(section.config.is_empty(), "a section names two configs");
                section.config = rest.to_owned();
                if let Some(gate) = section.gate.as_mut() {
                    gate.config = rest.to_owned();
                }
            }
            "engine" => {
                let section = last_section(&mut sections, key);
                assert!(section.gate.is_none(), "a kill section names no engine");
                assert_eq!(
                    rest, "InWorldz.Phlox",
                    "ossl-terrain.txt was not recorded on the pinned Phlox engine"
                );
                section.engine = Some(rest.to_owned());
            }
            "run" => {
                let section = last_section(&mut sections, key);
                assert!(section.gate.is_none(), "a kill section runs no script run");
                assert!(run.is_none(), "a run opens inside a run");
                run = Some(TerrainRun {
                    name: rest.to_owned(),
                    script: String::new(),
                    says: Vec::new(),
                });
            }
            "script" => {
                let section = last_section(&mut sections, key);
                if let Some(gate) = section.gate.as_mut() {
                    assert!(gate.script.is_empty(), "a kill section names two scripts");
                    gate.script = rest.to_owned();
                    assert_eq!(
                        ossl_terrain_sha256(ossl_terrain_gate_input(&section.name).as_bytes()),
                        rest,
                        "the {} section is not the recording of its input",
                        section.name
                    );
                } else {
                    let run = run.as_mut().expect("a script line outside a run");
                    assert!(run.script.is_empty(), "a run names two scripts");
                    run.script = rest.to_owned();
                    assert_eq!(
                        ossl_terrain_sha256(ossl_terrain_input(&run.name).as_bytes()),
                        rest,
                        "a run of the {} section is not the recording of its input",
                        section.name
                    );
                }
            }
            "said" => {
                let section = last_section(&mut sections, key);
                let (channel, bytes) = ossl_terrain_said(rest);
                if let Some(gate) = section.gate.as_mut() {
                    gate.says.push((channel, bytes));
                } else {
                    run.as_mut()
                        .expect("a said line outside a run")
                        .says
                        .push((channel, bytes));
                }
            }
            "queue" => {
                let section = last_section(&mut sections, key);
                let count: usize = rest.parse().unwrap_or_else(|error| {
                    panic!("the queue count is not a number: {rest}: {error}")
                });
                assert_eq!(
                    count, 0,
                    "the recording's {} section left {count} events in the queue",
                    section.name
                );
                if let Some(gate) = section.gate.as_mut() {
                    gate.queue = count;
                } else {
                    let closed = run.take().expect("a queue line outside a run");
                    section.events.push(TerrainEvent::Run(closed));
                }
            }
            "asset" => {
                let gate = last_section(&mut sections, key)
                    .gate
                    .as_mut()
                    .expect("an asset line outside a kill section");
                assert!(gate.asset.is_empty(), "a kill section names two assets");
                gate.asset = rest.to_owned();
            }
            "status" => {
                let section = last_section(&mut sections, key);
                let gate = section
                    .gate
                    .as_mut()
                    .expect("a status line outside a kill section");
                gate.terminated = rest
                    .split_once("terminated=")
                    .unwrap_or_else(|| panic!("the status line has no reason: {line}"))
                    .1
                    .to_owned();
                if section.name == "gate-reset" {
                    // The section's one status line is the state the second
                    // run settled on: the reset took the killed script back,
                    // that run reached the end of its state_entry and waits,
                    // and it carries no termination reason.
                    assert!(
                        rest.contains("RunState=Waiting") && rest.contains("GeneralEnable=True"),
                        "the reset section's script did not survive its second run: {rest}"
                    );
                    assert_eq!(
                        gate.terminated, "-",
                        "the reset section's script carries a reason: {rest}"
                    );
                } else {
                    assert!(
                        rest.contains("RunState=Killed") && rest.contains("GeneralEnable=False"),
                        "the kill section's script did not stop: {rest}"
                    );
                }
            }
            "on-run-queue" => {
                let gate = last_section(&mut sections, key)
                    .gate
                    .as_mut()
                    .expect("an on-run-queue line outside a kill section");
                gate.on_run_queue = match rest {
                    "false" => false,
                    "true" => true,
                    other => panic!("unknown on-run-queue value {other}"),
                };
            }
            "reset" => {
                let section = last_section(&mut sections, key);
                assert_eq!(
                    section.name, "gate-reset",
                    "a section other than the reset's records a reset"
                );
                let gate = section
                    .gate
                    .as_mut()
                    .expect("a reset line outside a kill section");
                assert!(gate.reset_at.is_none(), "the reset section resets twice");
                // The state the harness read when it reset the script: the
                // pin's `ResetNow` takes a crashed one back and clears its
                // reason, which is what the second run's status shows.
                assert_eq!(
                    rest, "Killed",
                    "the reset section reset a script that was not killed: {rest}"
                );
                gate.reset_from = rest.to_owned();
                gate.reset_at = Some(gate.says.len());
            }
            "settings" => {
                let section = last_section(&mut sections, key);
                assert!(section.gate.is_none(), "a kill section reads no settings");
                assert!(run.is_none(), "a settings read opens inside a run");
                let words: Vec<&str> = rest.split(' ').collect();
                assert_eq!(
                    words.len(),
                    8,
                    "a settings line has {}/8 slots",
                    words.len()
                );
                let mut slots = [Uuid::nil(); 8];
                for (index, slot) in slots.iter_mut().enumerate() {
                    *slot = Uuid::parse_str(words[index])
                        .unwrap_or_else(|error| panic!("a settings slot is not a key: {error}"));
                }
                section
                    .events
                    .push(TerrainEvent::Read(TerrainRead::Settings(slots)));
            }
            "elevations" => {
                let section = last_section(&mut sections, key);
                assert!(section.gate.is_none(), "a kill section reads no elevations");
                assert!(run.is_none(), "an elevations read opens inside a run");
                let words: Vec<&str> = rest.split(' ').collect();
                assert_eq!(
                    words.len(),
                    8,
                    "an elevations line has {}/8 values",
                    words.len()
                );
                let mut values = [0f64; 8];
                for (index, slot) in values.iter_mut().enumerate() {
                    *slot = words[index]
                        .parse()
                        .unwrap_or_else(|error| panic!("an elevation is not a number: {error}"));
                }
                section
                    .events
                    .push(TerrainEvent::Read(TerrainRead::Elevations(values)));
            }
            "heightmap" => {
                let section = last_section(&mut sections, key);
                assert!(section.gate.is_none(), "a kill section reads no heightmap");
                assert!(run.is_none(), "a heightmap read opens inside a run");
                let mut words = rest.split(' ');
                let x: i32 = words
                    .next()
                    .and_then(|word| word.parse().ok())
                    .expect("a heightmap line has no x");
                let y: i32 = words
                    .next()
                    .and_then(|word| word.parse().ok())
                    .expect("a heightmap line has no y");
                let height: f32 = words
                    .next()
                    .and_then(|word| word.parse().ok())
                    .expect("a heightmap line has no height");
                assert!(words.next().is_none(), "a heightmap line has extra words");
                section
                    .events
                    .push(TerrainEvent::Read(TerrainRead::Heightmap(x, y, height)));
            }
            other => panic!("unknown line in ossl-terrain.txt: {other} (from {line})"),
        }
    }
    assert!(run.is_none(), "the recording ends inside a run");

    let names: Vec<&str> = sections
        .iter()
        .map(|section| section.name.as_str())
        .collect();
    assert_eq!(
        names,
        [
            "heights",
            "textures",
            "elevations",
            "flush",
            "gate",
            "gate-reset",
            "threat"
        ],
        "the recording's sections are not the seven the row's oracle names"
    );
    for section in &sections {
        assert!(
            !section.config.is_empty(),
            "the {} section records no config",
            section.name
        );
        match &section.gate {
            Some(gate) => {
                assert!(section.engine.is_none(), "a kill section names an engine");
                assert!(section.events.is_empty(), "a kill section holds runs");
                assert!(
                    !gate.terminated.is_empty(),
                    "the {} section records no stop",
                    section.name
                );
            }
            None => {
                assert!(
                    section.engine.is_some(),
                    "the {} section records no engine",
                    section.name
                );
                assert!(
                    !section.runs().is_empty(),
                    "the {} section holds no run",
                    section.name
                );
            }
        }
    }

    TerrainRecording { sections }
}

/// The section a line after the first belongs to.
fn last_section<'a>(sections: &'a mut [TerrainSection], key: &str) -> &'a mut TerrainSection {
    let index = sections
        .len()
        .checked_sub(1)
        .unwrap_or_else(|| panic!("a {key} line before any section"));
    &mut sections[index]
}

/// One said line: its channel and its bytes.
fn ossl_terrain_said(rest: &str) -> (i32, Vec<u8>) {
    let mut words = rest.split(' ');
    let channel: i32 = words
        .next()
        .expect("a said line has no channel")
        .parse()
        .expect("the said channel is a number");
    let bytes = hex_decode(words.next().expect("a said line has no hex"));
    assert!(words.next().is_none(), "a said line has extra words");
    (channel, bytes)
}

fn hex_decode(text: &str) -> Vec<u8> {
    assert!(
        text.len().is_multiple_of(2),
        "the hex in the recording has a half byte"
    );
    (0..text.len() / 2)
        .map(|i| u8::from_str_radix(&text[2 * i..2 * i + 2], 16).unwrap())
        .collect()
}

fn ossl_terrain_sha256(bytes: &[u8]) -> String {
    use sha2::{Digest, Sha256};
    Sha256::digest(bytes)
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect()
}

// ── The frames and scenes ────────────────────────────────────────────────────

/// The section's region ini: the recorded `[OSSL]` line over the Jolt startup
/// the frames run on, spelled the way the config reader takes it.
fn terrain_ini(config: &str) -> String {
    format!(
        "[Startup]\nphysics = Jolt\n[OSSL]\n{}\n\n\n[InWorldz.Phlox]\nChatThrottle = false\n",
        config.replacen('=', " = ", 1)
    )
}

/// One stored part for the replay: a blank part at the recording's placement
/// with the given uuid, the owner the pin's part carries and the items the
/// section's lookups read.
fn terrain_part(items: Vec<InventoryItem>) -> ObjectPart {
    let mut part = crate::xml::blank_part();
    part.uuid = Uuid::from_u128(OSSL_TERRAIN_PART);
    part.owner_id = Uuid::from_u128(OSSL_TERRAIN_OWNER);
    part.group_position = [12.5, 40.0, 23.0];
    part.items = items;
    part
}

/// One running LSL item for a section's run.
fn terrain_script_item(item: u128) -> InventoryItem {
    let mut row = crate::xml::blank_item(1);
    row.item_id = Uuid::from_u128(item);
    row.inv_type = INV_TYPE_LSL;
    row.running = true;
    row
}

/// The two planted items the name walk finds: a texture and a material under
/// the pinned asset ids — `AssetType.Texture` 0 and `AssetType.Material` 57,
/// the two the lookup matches (`scene_os_terrain_height.rs`) — the pair the
/// type-1 fallback exists for.
fn planted_items() -> Vec<InventoryItem> {
    let mut texture = crate::xml::blank_item(1);
    texture.item_id = Uuid::from_u128(PLANTED_TEXTURE_ITEM);
    texture.asset_id = Uuid::parse_str(PLANTED_TEXTURE).expect("the planted texture is a key");
    texture.asset_type = 0;
    texture.name = PLANTED_TEXTURE_NAME.to_owned();
    let mut material = crate::xml::blank_item(1);
    material.item_id = Uuid::from_u128(PLANTED_MATERIAL_ITEM);
    material.asset_id = Uuid::parse_str(PLANTED_MATERIAL).expect("the planted material is a key");
    material.asset_type = 57;
    material.name = PLANTED_MATERIAL_NAME.to_owned();
    vec![texture, material]
}

/// The pin's fresh `RegionSettings` stance the settings scenes open on, which
/// the recording's first `settings` line names: the four default terrain
/// textures on **both** sets and the elevations 10 and 60. Neither set is nil.
/// A zero `TerrainTexture` takes `DEFAULT_TERRAIN_TEXTURE_n` through its setter
/// (`RegionSettings.cs` 109-112, 227-255) and a row whose four `TerrainPBR`
/// are nil takes the classics in their place (`Scene.cs` 923-931) — the fill
/// [`TerrainSettings::default`] already models, and the recording measures it:
/// the initial read is the four defaults on both sets, and the `base` run's
/// zero-texture call leaves the PBR set carrying them.
fn pin_fresh_settings() -> TerrainSettings {
    TerrainSettings::default()
}

/// A frame for one section: the recorded part with the section's items, the
/// section's config, the handler-less permission mode and — the heights and
/// flush sections — the heightmap the calls' mutations land in and `ground`
/// reads.
fn terrain_frame(
    section: &TerrainSection,
    map: Option<Heightmap>,
    items: Vec<InventoryItem>,
) -> TerrainFrame {
    let frame = TerrainFrame::with_object_settings(
        map,
        None,
        Arc::new(vec![ObjectGroup {
            from_item_id: Uuid::nil(),
            rez_parameter: None,
            parts: vec![terrain_part(items)],
        }]),
        None,
        PhysicsScaleLimits::default(),
        false,
        true,
        String::new(),
        Config::parse(&terrain_ini(&section.config)).expect("the region ini parses"),
    )
    .expect("the frame opens");
    // The oracle harness registers no permissions module, so the pin's
    // CanTerraformLand and IsGod answer their handler-less true; the frame
    // runs the same stance through the door the region's module install uses.
    frame
        .set_edit_permissions(PermissionMode::NoModule)
        .expect("the mode installs")
        .blocking_wait()
        .expect("the mode answers");
    frame
}

/// The settings scene: a hand-driven scene on the `scene_call` path the
/// frame's request loop reaches, holding the part with the planted items and
/// the pin's fresh settings, under the section's gate.
fn terrain_settings_scene(section: &TerrainSection) -> Scene {
    let mut scene = bare_scene();
    scene.permission_mode = PermissionMode::NoModule;
    scene.terrain = pin_fresh_settings();
    scene.objects = Arc::new(StoredScene::admit(
        Arc::new(vec![ObjectGroup {
            from_item_id: Uuid::nil(),
            rez_parameter: None,
            parts: vec![terrain_part(planted_items())],
        }]),
        None,
        PhysicsScaleLimits::default(),
        false,
        false,
        {
            let mut next = 0u32;
            move || {
                next += 1;
                next
            }
        },
    ));
    scene.ossl = Arc::new(
        OsslGate::new(
            &Config::parse(&terrain_ini(&section.config)).expect("the gate's ini parses"),
        )
        .expect("the gate reads"),
    );
    scene
}

/// One scene call driven on the settings scene the way the frame's request
/// loop drives it (`Request::ScriptScene` -> `scene_call`), and its answer.
fn drive_terrain_call(scene: &mut Scene, func: i32, args: SceneArgs) -> SceneAnswer {
    drive_terrain_call_on(scene, func, args, None)
}

/// The same drive with the heightmap the frame hands the call. The estate
/// writes never read it, so [`drive_terrain_call`] passes `None`; the height
/// setters do, and a call without one answers the pin's `World.Heightmap ==
/// null` 0 (13451) before it reaches the permission test, which is the branch
/// [`the_height_setters_refuse_an_owner_who_may_not_terraform`] needs the map
/// for.
fn drive_terrain_call_on(
    scene: &mut Scene,
    func: i32,
    args: SceneArgs,
    map: Option<&Heightmap>,
) -> SceneAnswer {
    let (tx, rx) = mpsc::channel();
    let call = SceneCall {
        func,
        owner: SceneOwner::Part(Uuid::from_u128(OSSL_TERRAIN_PART)),
        session: SessionId::Item(Uuid::from_u128(OSSL_TERRAIN_PART)),
        item: None,
        args,
    };
    assert!(
        answer(
            Request::ScriptScene { call, reply: tx },
            scene,
            map,
            &[],
            0,
            no_physics(),
            None
        ),
        "the settings scene stopped on a terrain call"
    );
    rx.recv_timeout(OSSL_TERRAIN_WAIT)
        .expect("the settings scene did not answer")
}

/// The stand-in for the region's `terrain_handshake_for`: the packet's twelve
/// terrain fields the production builder writes from the live model — the
/// classic set's four detail ids and the eight elevations in the pin's
/// 975-1010 wire order — so a queued packet asserts against the
/// `TerrainSettings` the tail handed the builder. The stand-in reads no caps
/// and builds no non-terrain field, as a scene test holds neither the
/// registry nor the config.
fn handshake_packet_of(
    _agent: Uuid,
    settings: &TerrainSettings,
) -> ferroan_protocol::msgs::RegionHandshake {
    let mut packet = ferroan_protocol::msgs::RegionHandshake::default();
    let info = &mut packet.region_info;
    info.terrain_detail0 = settings.textures[0];
    info.terrain_detail1 = settings.textures[1];
    info.terrain_detail2 = settings.textures[2];
    info.terrain_detail3 = settings.textures[3];
    info.terrain_start_height00 = settings.start_heights[0] as f32;
    info.terrain_start_height01 = settings.start_heights[1] as f32;
    info.terrain_start_height10 = settings.start_heights[2] as f32;
    info.terrain_start_height11 = settings.start_heights[3] as f32;
    info.terrain_height_range00 = settings.height_ranges[0] as f32;
    info.terrain_height_range01 = settings.height_ranges[1] as f32;
    info.terrain_height_range10 = settings.height_ranges[2] as f32;
    info.terrain_height_range11 = settings.height_ranges[3] as f32;
    packet
}

/// One open-circuit viewer on the settings scene through the frame's own
/// `Request::Attach`, and the feed the handshake tail fills — the sink beside
/// the builder the handshake-tail test needs.
fn attach_terrain_viewer(scene: &mut Scene, agent: Uuid) -> Arc<ViewerFeed> {
    let feed = Arc::new(ViewerFeed::new(AvatarBoard::default()));
    let link = ViewerLink {
        feed: Arc::clone(&feed),
        seeds_sent: Arc::new(AtomicBool::new(false)),
        circuit_open: Arc::new(AtomicBool::new(true)),
        look: look_of("Handshake"),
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
        "the settings scene stopped on the viewer attach"
    );
    rx.blocking_recv()
        .expect("the viewer attach did not answer");
    feed
}

/// The frame's fan model log: the `TerrainSettings` the frame's own
/// `send_region_handshake_to_all` hands the installed builder, one entry per
/// fan, in fan order. The recorded runs' estate settings are read off the
/// frame the script ran on through this — the model the fanned packet's twelve
/// fields are built from — so the Lua→`SceneArgs` marshalling of the three
/// estate calls is on the compared path, the way the heights section's cell
/// reads pin the two height bindings. The packet carries one set of four
/// detail ids (the production builder stamps the PBR set for a viewer whose
/// capability chose it and the classic set otherwise), so the log carries the
/// model whole — both texture sets and all eight elevations — where the packet
/// alone would carry the classic four.
struct TerrainFanLog(Arc<Mutex<Vec<TerrainSettings>>>);

impl TerrainFanLog {
    /// The model the latest fan handed the builder.
    fn latest(&self) -> Option<TerrainSettings> {
        self.0
            .lock()
            .expect("the fan log is not poisoned")
            .last()
            .cloned()
    }
}

/// One open-circuit viewer on the frame and the fan log beside it: the builder
/// installed through the frame's own `set_handshake_builder` and the viewer
/// through `attach`, both before any run, so every landed estate write the
/// recorded script makes fans to this feed and its model into this log. The
/// builder is the recording's stand-in (`handshake_packet_of`) with the log
/// recorded ahead of the packet, on the frame thread, where the production
/// builder runs.
fn attach_frame_fan(frame: &TerrainFrame, agent: Uuid) -> (Arc<ViewerFeed>, TerrainFanLog) {
    let log = TerrainFanLog(Arc::new(Mutex::new(Vec::new())));
    let captured = TerrainFanLog(Arc::clone(&log.0));
    let builder: crate::terrain_handshake::HandshakeBuilder = Arc::new(move |_agent, settings| {
        captured
            .0
            .lock()
            .expect("the fan log is not poisoned")
            .push(settings.clone());
        handshake_packet_of(_agent, settings)
    });
    frame
        .set_handshake_builder(builder)
        .expect("the builder installs")
        .blocking_wait()
        .expect("the builder answers");
    let (_, feed, _) = attach(frame, agent);
    (feed, log)
}

/// The packet's twelve terrain fields against the model the write left on the
/// scene: the builder was handed the live `TerrainSettings` the tail passed,
/// not a default, a pre-write copy or another write's model.
fn assert_handshake_carries(
    packet: &ferroan_protocol::msgs::RegionHandshake,
    terrain: &TerrainSettings,
    what: &str,
) {
    let info = &packet.region_info;
    assert_eq!(info.terrain_detail0, terrain.textures[0], "{what}: detail0");
    assert_eq!(info.terrain_detail1, terrain.textures[1], "{what}: detail1");
    assert_eq!(info.terrain_detail2, terrain.textures[2], "{what}: detail2");
    assert_eq!(info.terrain_detail3, terrain.textures[3], "{what}: detail3");
    assert_eq!(
        info.terrain_start_height00, terrain.start_heights[0] as f32,
        "{what}: the SW start height"
    );
    assert_eq!(
        info.terrain_start_height01, terrain.start_heights[1] as f32,
        "{what}: the NW start height"
    );
    assert_eq!(
        info.terrain_start_height10, terrain.start_heights[2] as f32,
        "{what}: the SE start height"
    );
    assert_eq!(
        info.terrain_start_height11, terrain.start_heights[3] as f32,
        "{what}: the NE start height"
    );
    assert_eq!(
        info.terrain_height_range00, terrain.height_ranges[0] as f32,
        "{what}: the SW height range"
    );
    assert_eq!(
        info.terrain_height_range01, terrain.height_ranges[1] as f32,
        "{what}: the NW height range"
    );
    assert_eq!(
        info.terrain_height_range10, terrain.height_ranges[2] as f32,
        "{what}: the SE height range"
    );
    assert_eq!(
        info.terrain_height_range11, terrain.height_ranges[3] as f32,
        "{what}: the NE height range"
    );
}

/// The production region start of one recorded run: the outcome and every
/// line the sink carried until it went quiet, channel and bytes.
fn start_terrain_run(
    frame: &TerrainFrame,
    item: u128,
    asset: Option<&str>,
    source: &str,
) -> (RegionScriptOutcome, Vec<(i32, Vec<u8>)>) {
    let item = RegionScriptItem {
        item_id: Uuid::from_u128(item),
        part_id: Uuid::from_u128(OSSL_TERRAIN_PART),
        asset_id: asset
            .map(|asset| Uuid::parse_str(asset).expect("the recorded asset is a key"))
            .unwrap_or_else(Uuid::nil),
    };
    let (tx, rx) = mpsc::channel();
    let sink: RegionSink = Box::new(move |note| {
        let _ = tx.send(note);
    });
    let outcome = frame
        .start_region_script(item, source.as_bytes(), true, sink, shipped_layout())
        .expect("the start posts")
        .blocking_wait()
        .expect("the start answers");
    let mut says: Vec<(i32, Vec<u8>)> = Vec::new();
    while let Ok(note) = rx.recv_timeout(OSSL_TERRAIN_SETTLE) {
        if let RegionNote::Says(said) = note {
            says.extend(said.iter().map(|say| (say.channel, say.message.clone())));
        }
    }
    (outcome, says)
}

// ── The run's calls, as scene calls ──────────────────────────────────────────

fn terrain_key_args(level: i32, key: &str) -> SceneArgs {
    SceneArgs {
        ints: vec![level],
        texts: vec![key.as_bytes().to_vec()],
        ..SceneArgs::default()
    }
}

fn terrain_list_args(ids: &[&str], ltypes: i32) -> SceneArgs {
    SceneArgs {
        ints: vec![ltypes],
        lists: vec![
            ids.iter()
                .map(|id| ListValue::Text(id.as_bytes().to_vec()))
                .collect(),
        ],
        ..SceneArgs::default()
    }
}

fn terrain_elevation_args(corner: i32, low: f32, high: f32) -> SceneArgs {
    SceneArgs {
        ints: vec![corner],
        floats: vec![low, high],
        ..SceneArgs::default()
    }
}

/// The two height setters' arguments: the cell and the height, in the order
/// the marker's `args=iif` names (13449, 13459).
fn terrain_height_args(x: i32, y: i32, val: f32) -> SceneArgs {
    SceneArgs {
        ints: vec![x, y],
        floats: vec![val],
        ..SceneArgs::default()
    }
}

/// One recorded run's calls in the order the script makes them, as the scene
/// calls the trampoline makes for each: the settings scene drives these, the
/// script runs them, and the two must move the settings alike. The heights
/// run writes the map through the frame's own loop and the flush writes
/// nothing the settings reads show; neither has calls here.
fn terrain_run_calls(run: &TerrainRun) -> Vec<(i32, SceneArgs)> {
    match run.name.as_str() {
        "base" => vec![
            (SCENE_SET_TERRAIN_TEXTURE, terrain_key_args(0, KEY_A)),
            (SCENE_SET_TERRAIN_TEXTURE, terrain_key_args(1, KEY_B)),
            (SCENE_SET_TERRAIN_TEXTURE, terrain_key_args(2, KEY_C)),
            (SCENE_SET_TERRAIN_TEXTURE, terrain_key_args(3, KEY_D)),
            (SCENE_SET_TERRAIN_TEXTURE, terrain_key_args(-1, KEY_E)),
            (SCENE_SET_TERRAIN_TEXTURE, terrain_key_args(4, KEY_E)),
            (SCENE_SET_TERRAIN_TEXTURE, terrain_key_args(0, KEY_ZERO)),
        ],
        "badtext" => vec![
            (SCENE_SET_TERRAIN_TEXTURE, terrain_key_args(0, "not-a-key")),
            (SCENE_SET_TERRAIN_TEXTURE, terrain_key_args(1, "")),
        ],
        "two" => vec![(
            SCENE_SET_TERRAIN_TEXTURES,
            terrain_list_args(&[KEY_F0, KEY_F1, KEY_F2, KEY_F3], 2),
        )],
        "classic" => vec![(
            SCENE_SET_TERRAIN_TEXTURES,
            terrain_list_args(&[KEY_G0, "", KEY_G2, ""], 0),
        )],
        "pbr" => vec![(
            SCENE_SET_TERRAIN_TEXTURES,
            terrain_list_args(&["", KEY_H1, "", KEY_H3], 1),
        )],
        "names" => vec![
            (
                SCENE_SET_TERRAIN_TEXTURES,
                terrain_list_args(
                    &[PLANTED_TEXTURE_NAME, PLANTED_MATERIAL_NAME, KEY_J0, KEY_J1],
                    0,
                ),
            ),
            (
                SCENE_SET_TERRAIN_TEXTURES,
                terrain_list_args(
                    &[PLANTED_TEXTURE_NAME, PLANTED_MATERIAL_NAME, KEY_J2, KEY_J3],
                    1,
                ),
            ),
        ],
        "shouts" => vec![
            (
                SCENE_SET_TERRAIN_TEXTURES,
                terrain_list_args(&[KEY_A, KEY_B, KEY_C], 0),
            ),
            (
                SCENE_SET_TERRAIN_TEXTURES,
                terrain_list_args(&[KEY_A, KEY_B, KEY_C, KEY_D], 3),
            ),
            (
                SCENE_SET_TERRAIN_TEXTURES,
                terrain_list_args(&["no-such-item", KEY_B, KEY_C, KEY_D], 0),
            ),
        ],
        "elevations" => vec![
            (
                SCENE_SET_TERRAIN_TEXTURE_HEIGHT,
                terrain_elevation_args(0, 5.0, 70.0),
            ),
            (
                SCENE_SET_TERRAIN_TEXTURE_HEIGHT,
                terrain_elevation_args(1, -1000.0, 5000.0),
            ),
            (
                SCENE_SET_TERRAIN_TEXTURE_HEIGHT,
                terrain_elevation_args(2, 10.5, 60.25),
            ),
            (
                SCENE_SET_TERRAIN_TEXTURE_HEIGHT,
                terrain_elevation_args(3, 2.5, 90.0),
            ),
            (
                SCENE_SET_TERRAIN_TEXTURE_HEIGHT,
                terrain_elevation_args(4, 1.0, 2.0),
            ),
        ],
        "heights" | "flush" => Vec::new(),
        other => panic!("the recording holds a run of unknown name {other}"),
    }
}

// ── The compares ─────────────────────────────────────────────────────────────

/// Every said line against the recording's, byte for byte, channel and all.
fn assert_terrain_says(what: &str, got: &[(i32, Vec<u8>)], recorded: &[(i32, Vec<u8>)]) {
    assert_eq!(
        got.len(),
        recorded.len(),
        "the {what} said {} lines, the pin recorded {}",
        got.len(),
        recorded.len()
    );
    for (index, (got, want)) in got.iter().zip(recorded).enumerate() {
        assert_eq!(
            got.0, want.0,
            "the {what} line {index} is on channel {}, the pin recorded {}",
            got.0, want.0
        );
        assert_eq!(
            &got.1,
            &want.1,
            "the {what} line {index}: Ferroan says {:?}, the pin recorded {:?}",
            String::from_utf8_lossy(&got.1),
            String::from_utf8_lossy(&want.1)
        );
    }
}

/// The settings against the recording's eight slots.
fn assert_terrain_settings(what: &str, want: &[Uuid; 8], got: &TerrainSettings) {
    let have = [
        got.textures[0],
        got.textures[1],
        got.textures[2],
        got.textures[3],
        got.pbr[0],
        got.pbr[1],
        got.pbr[2],
        got.pbr[3],
    ];
    for (index, (want, have)) in want.iter().copied().zip(have).enumerate() {
        assert_eq!(want, have, "{what}: settings slot {index} differs");
    }
}

/// The elevations against the recording's eight, bitwise: the pin's
/// round-trip text parses back to the exact double it names.
fn assert_terrain_elevations(what: &str, want: &[f64; 8], got: &TerrainSettings) {
    let have = [
        got.start_heights[0],
        got.start_heights[1],
        got.start_heights[2],
        got.start_heights[3],
        got.height_ranges[0],
        got.height_ranges[1],
        got.height_ranges[2],
        got.height_ranges[3],
    ];
    for (index, (want, have)) in want.iter().copied().zip(have).enumerate() {
        assert_eq!(
            want.to_bits(),
            have.to_bits(),
            "{what}: elevation {index} differs — the pin recorded {want}, Ferroan answered {have}"
        );
    }
}

/// The fanned packet's four classic detail ids against the recording's
/// classic half. The packet carries one set of four — `terrain_detail0` to
/// `_3`, the stand-in stamping the classic set as the production builder does
/// for a viewer without the PBR capability — so the PBR half the recording's
/// `settings` line names is compared on the log's model, which carries both
/// sets whole.
fn assert_fan_details(
    what: &str,
    packet: &ferroan_protocol::msgs::RegionHandshake,
    want: &[Uuid; 8],
) {
    let info = &packet.region_info;
    let fanned = [
        info.terrain_detail0,
        info.terrain_detail1,
        info.terrain_detail2,
        info.terrain_detail3,
    ];
    for (index, (want, fanned)) in want.iter().copied().zip(fanned).enumerate() {
        assert_eq!(
            want, fanned,
            "{what}: fanned detail{index} differs — the pin recorded {want}, the frame's fan carried {fanned}"
        );
    }
}

/// The fanned packet's eight elevations against the recording's eight, in the
/// wire order the stand-in stamps (975-1010): the four start heights then the
/// four height ranges. The packet carries `F32`, so each is compared as the
/// recording's double casts to it.
fn assert_fan_elevations(
    what: &str,
    packet: &ferroan_protocol::msgs::RegionHandshake,
    want: &[f64; 8],
) {
    let info = &packet.region_info;
    let fanned = [
        info.terrain_start_height00,
        info.terrain_start_height01,
        info.terrain_start_height10,
        info.terrain_start_height11,
        info.terrain_height_range00,
        info.terrain_height_range01,
        info.terrain_height_range10,
        info.terrain_height_range11,
    ];
    for (index, (want, fanned)) in want.iter().copied().zip(fanned).enumerate() {
        assert_eq!(
            want as f32, fanned,
            "{what}: fanned elevation {index} differs — the pin recorded {want}, the frame's fan carried {fanned}"
        );
    }
}

// ── The sections ─────────────────────────────────────────────────────────────

/// The heights section: the run through the production region start — the
/// twelve answers and the four coordinate shouts, in the pin's order — and
/// the four stored cells read off the frame after it, the write the script
/// saw land in the map the frame owns.
#[test]
fn the_heights_section_matches_the_phlox_recording() {
    let recording = ossl_terrain_recording();
    let section = recording.section("heights");
    let map = Heightmap::from_cells(256, 256, vec![0.0; 256 * 256]);
    let frame = terrain_frame(
        section,
        Some(map),
        vec![terrain_script_item(OSSL_TERRAIN_ITEM_HEIGHTS)],
    );
    let labels: Vec<&str> = section
        .events
        .iter()
        .map(|event| match event {
            TerrainEvent::Run(_) => "run",
            TerrainEvent::Read(_) => "read",
        })
        .collect();
    assert_eq!(
        labels,
        ["run", "read", "read", "read", "read"],
        "the heights section's events are not the recording's"
    );
    let run = section
        .runs()
        .into_iter()
        .next()
        .expect("the section holds a run");
    assert_eq!(run.name, "heights");
    let (outcome, says) = start_terrain_run(
        &frame,
        OSSL_TERRAIN_ITEM_HEIGHTS,
        None,
        ossl_terrain_input("heights"),
    );
    match outcome {
        RegionScriptOutcome::Started {
            ran_state_entry,
            finished,
            ..
        } => {
            assert!(ran_state_entry, "state_entry did not run");
            assert!(finished, "the heights run did not finish");
        }
        other => panic!("the heights section did not start: {other:?}"),
    }
    assert_terrain_says("heights run", &says, &run.says);
    for read in section.reads() {
        let TerrainRead::Heightmap(x, y, want) = read.clone() else {
            panic!("the heights section reads no heightmap cell");
        };
        let got = frame
            .ground(x as f32, y as f32)
            .expect("the frame holds the map")
            .blocking_wait()
            .expect("the height answers");
        assert_eq!(
            want.to_bits(),
            got.to_bits(),
            "the cell ({x}, {y}): the pin stored {want}, Ferroan stored {got}"
        );
    }
}

/// The textures section: every run through the production region start for
/// its says, and every run's calls on the settings scene for the settings the
/// recording reads beside it — the eight slots after the initial read and
/// after each of the section's runs, in the file's order.
#[test]
fn the_textures_section_matches_the_phlox_recording() {
    let recording = ossl_terrain_recording();
    let section = recording.section("textures");
    let runs = section.runs();
    let run_names: Vec<&str> = runs.iter().map(|run| run.name.as_str()).collect();
    assert_eq!(
        run_names,
        [
            "base", "badtext", "two", "classic", "pbr", "names", "shouts"
        ],
        "the textures section's runs are not the recording's"
    );
    let mut items = planted_items();
    for (index, run) in runs.iter().enumerate() {
        let _ = run;
        items.push(terrain_script_item(
            OSSL_TERRAIN_ITEM_TEXTURES + index as u128,
        ));
    }
    let frame = terrain_frame(section, None, items);
    // The frame the script runs on carries one open-circuit viewer and the fan
    // log, so every recorded run's estate writes are read off this frame — the
    // model the fan hands the builder and the packet it sends — and not only
    // off the parallel settings scene below. The Lua→`SceneArgs` marshalling of
    // the three estate calls is on this compared path.
    let (fan_feed, fan_log) = attach_frame_fan(&frame, Uuid::from_u128(OSSL_TERRAIN_FAN_VIEWER));
    let mut scene = terrain_settings_scene(section);
    let reads = section.reads();
    assert_eq!(
        reads.len(),
        runs.len() + 1,
        "the textures section reads {} times for {} runs",
        reads.len(),
        runs.len()
    );
    // The section opens on the fresh settings the recording's first read names.
    let TerrainRead::Settings(want) = reads[0].clone() else {
        panic!("the textures section's first read is not settings");
    };
    assert_terrain_settings("the initial read", &want, &scene.terrain);
    for (index, run) in runs.iter().enumerate() {
        let (outcome, says) = start_terrain_run(
            &frame,
            OSSL_TERRAIN_ITEM_TEXTURES + index as u128,
            None,
            ossl_terrain_input(&run.name),
        );
        assert!(
            matches!(
                outcome,
                RegionScriptOutcome::Started {
                    ran_state_entry: true,
                    finished: true,
                    ..
                }
            ),
            "the {} run did not finish: {outcome:?}",
            run.name
        );
        assert_terrain_says(&format!("the {} run", run.name), &says, &run.says);
        let calls = terrain_run_calls(run);
        assert!(
            !calls.is_empty(),
            "the {} run drives no scene call",
            run.name
        );
        // The pin's `ShoutError` runs inside the call, so a call that refuses
        // answers `ValueDelayed` carrying the shout the recording says on
        // DEBUG_CHANNEL — the text `assert_terrain_says` above already compared
        // against the run's own lines, now compared against the handler's, and
        // in the recording's order. Every say in this section is one of those
        // shouts: the seven runs' `llSay` count is zero.
        let shouts: Vec<(i32, Vec<u8>)> = run
            .says
            .iter()
            .filter(|(channel, _)| *channel == i32::MAX)
            .cloned()
            .collect();
        let mut next = 0;
        for (func, args) in calls {
            let answer = drive_terrain_call(&mut scene, func, args);
            match &answer {
                SceneAnswer::Value(SceneValue::Void) => assert_eq!(
                    next,
                    shouts.len(),
                    "the {} run's scene call answered with no shout and the \
                     recording holds {} more",
                    run.name,
                    shouts.len() - next
                ),
                SceneAnswer::ValueDelayed {
                    value,
                    sleep_ms,
                    shout,
                } => {
                    assert!(
                        matches!(value, SceneValue::Void),
                        "the {} run's shouting call answered {value:?}, not the body's nothing",
                        run.name
                    );
                    assert_eq!(
                        *sleep_ms, 0,
                        "the {} run's shout left the script asleep",
                        run.name
                    );
                    let text = shout
                        .as_deref()
                        .expect("a delayed answer carries its shout or none");
                    assert!(
                        next < shouts.len(),
                        "the {} run's scene call shouted and the recording holds no more",
                        run.name
                    );
                    let (channel, bytes) = &shouts[next];
                    assert_eq!(
                        *channel,
                        i32::MAX,
                        "the {} run's shout is not on DEBUG_CHANNEL",
                        run.name
                    );
                    assert_eq!(
                        text.as_bytes(),
                        bytes.as_slice(),
                        "the {} run's shout {} is not the recording's",
                        run.name,
                        next
                    );
                    next += 1;
                }
                other => panic!(
                    "the {} run's scene call answered {other:?}, the pin's body answers nothing",
                    run.name
                ),
            }
        }
        assert_eq!(
            next,
            shouts.len(),
            "the {} run's calls shouted {next} times and the recording holds {}",
            run.name,
            shouts.len()
        );
        let TerrainRead::Settings(want) = reads[index + 1].clone() else {
            panic!("the {} run is read as settings", run.name);
        };
        assert_terrain_settings(&format!("the {} run", run.name), &want, &scene.terrain);
        // The frame the script ran on: the model its last fan handed the
        // builder, against the same recording read the settings scene proved. A
        // run that lands no estate write (badtext, shouts) fans nothing and the
        // log's latest entry is the previous run's — the unchanged model this
        // read names — so the comparison holds there too, and a run that wrongly
        // lands a write reddens it here, off the frame, where the Lua→
        // `SceneArgs` marshalling is on the compared path.
        let model = fan_log
            .latest()
            .expect("no estate write on the frame fanned a handshake the log could carry");
        assert_terrain_settings(
            &format!("the {} run, read off the frame's fan", run.name),
            &want,
            &model,
        );
        let fanned = handshakes(&fan_feed);
        if let Some(packet) = fanned.last() {
            assert_fan_details(&format!("the {} run's fan", run.name), packet, &want);
        }
    }
}

/// The elevations section: the read, the run through the region start and its
/// calls on the settings scene, the read — the four corners' writes and the
/// clamp's two cases proved by the eight elevations.
#[test]
fn the_elevations_section_matches_the_phlox_recording() {
    let recording = ossl_terrain_recording();
    let section = recording.section("elevations");
    let labels: Vec<&str> = section
        .events
        .iter()
        .map(|event| match event {
            TerrainEvent::Run(_) => "run",
            TerrainEvent::Read(_) => "read",
        })
        .collect();
    assert_eq!(
        labels,
        ["read", "run", "read"],
        "the elevations section's events are not the recording's"
    );
    let frame = terrain_frame(
        section,
        None,
        vec![terrain_script_item(OSSL_TERRAIN_ITEM_ELEVATIONS)],
    );
    let (fan_feed, fan_log) = attach_frame_fan(&frame, Uuid::from_u128(OSSL_TERRAIN_FAN_VIEWER));
    let mut scene = terrain_settings_scene(section);
    let reads = section.reads();
    let TerrainRead::Elevations(initial) = reads[0].clone() else {
        panic!("the elevations section's first read is not elevations");
    };
    assert_terrain_elevations("the initial read", &initial, &scene.terrain);
    let runs = section.runs();
    assert_eq!(runs.len(), 1, "the elevations section holds one run");
    let run = runs.into_iter().next().expect("the run");
    assert_eq!(run.name, "elevations");
    let (outcome, says) = start_terrain_run(
        &frame,
        OSSL_TERRAIN_ITEM_ELEVATIONS,
        None,
        ossl_terrain_input("elevations"),
    );
    assert!(
        matches!(
            outcome,
            RegionScriptOutcome::Started {
                ran_state_entry: true,
                finished: true,
                ..
            }
        ),
        "the elevations run did not finish: {outcome:?}"
    );
    assert_terrain_says("the elevations run", &says, &run.says);
    let calls = terrain_run_calls(run);
    assert_eq!(calls.len(), 5, "the elevations run drives five calls");
    for (func, args) in calls {
        let answer = drive_terrain_call(&mut scene, func, args);
        assert_eq!(
            answer,
            SceneAnswer::Value(SceneValue::Void),
            "the elevations run's scene call answered {answer:?}"
        );
    }
    let TerrainRead::Elevations(want) = reads[1].clone() else {
        panic!("the elevations section's last read is not elevations");
    };
    assert_terrain_elevations("the elevations run", &want, &scene.terrain);
    // The frame the script ran on: the model its last fan handed the builder.
    // The run lands corners 0 to 3 — four fans — and the corner-4 refusal fans
    // nothing, so the log's latest entry is corner 3's fan, the full post-run
    // model, against the recording's final elevations read. This is the read the
    // first-pass review found missing: the heights the script's own calls
    // marshalled are now compared off the frame they ran on, so swapping the two
    // `ConvToFloat` heights in the binding reddens it here.
    let model = fan_log
        .latest()
        .expect("the elevations run fanned no handshake the log could carry");
    assert_terrain_elevations(
        "the elevations run, read off the frame's fan",
        &want,
        &model,
    );
    let fanned = handshakes(&fan_feed);
    if let Some(packet) = fanned.last() {
        assert_fan_elevations("the elevations run's fan", packet, &want);
    }
}

/// The flush section: the run's three markers and the silence between them —
/// the taint the call queues reaches viewers, and the recording's scene holds
/// none, so the run's own says are the whole of it.
#[test]
fn the_flush_section_matches_the_phlox_recording() {
    let recording = ossl_terrain_recording();
    let section = recording.section("flush");
    let map = Heightmap::from_cells(256, 256, vec![0.0; 256 * 256]);
    let frame = terrain_frame(
        section,
        Some(map),
        vec![terrain_script_item(OSSL_TERRAIN_ITEM_FLUSH)],
    );
    let runs = section.runs();
    assert_eq!(runs.len(), 1, "the flush section holds one run");
    assert!(
        section.reads().is_empty(),
        "the flush section records no read"
    );
    let run = runs.into_iter().next().expect("the run");
    assert_eq!(run.name, "flush");
    let (outcome, says) = start_terrain_run(
        &frame,
        OSSL_TERRAIN_ITEM_FLUSH,
        None,
        ossl_terrain_input("flush"),
    );
    match outcome {
        RegionScriptOutcome::Started {
            ran_state_entry,
            finished,
            ..
        } => {
            assert!(ran_state_entry, "state_entry did not run");
            assert!(finished, "the flush run did not finish");
        }
        other => panic!("the flush section did not start: {other:?}"),
    }
    assert_terrain_says("the flush run", &says, &run.says);
}

/// One kill section's replay: the frame its config opens, the start of the
/// recorded script under the recorded asset, and the stop the pin recorded —
/// the outcome's refusal text, the marker and the kill shout, and the section's
/// settled state.
fn assert_terrain_gate(name: &str, item: u128) {
    let recording = ossl_terrain_recording();
    let section = recording.section(name);
    let gate = section.gate();
    assert!(!gate.on_run_queue, "the {name} script is on the run queue");
    assert_eq!(gate.queue, 0, "the {name} run left events in the queue");
    assert_eq!(
        gate.says.len(),
        2,
        "the {name} section said {} lines, not the marker and the shout",
        gate.says.len()
    );
    let script = ossl_terrain_gate_input(name);
    let frame = terrain_frame(section, None, vec![terrain_script_item(item)]);
    let (outcome, says) = start_terrain_run(&frame, item, Some(&gate.asset), script);
    match outcome {
        RegionScriptOutcome::Refused(reason) => assert_eq!(
            reason, gate.terminated,
            "the {name} section stopped with a different reason"
        ),
        other => panic!("the {name} section did not stop: {other:?}"),
    }
    assert_terrain_says(&format!("the {name} section"), &says, &gate.says);
}

/// The master switch's kill: `AllowOSFunctions=false`, the flush refused
/// before the scene call, the marker said and the shout beside it.
#[test]
fn the_gate_section_stops_with_the_pin_s_text() {
    let recording = ossl_terrain_recording();
    let gate = recording.section("gate").gate();
    assert_eq!(
        gate.config, "AllowOSFunctions=false",
        "the gate section's config is not the master switch off"
    );
    // The `status` line's `terminated=` field carries the gate's own reason and
    // nothing else; the prefix and the asset belong to the kill shout, which is
    // the section's second say and what `assert_terrain_gate` compares
    // Ferroan's `Refused` reason and its says against.
    assert_eq!(
        gate.terminated, "OSSL Permission Error: All unsafe OSSL funtions disabled",
        "the gate section's stop is not the master switch's text"
    );
    assert_eq!(
        gate.says.len(),
        2,
        "the gate section did not say its two lines"
    );
    assert_eq!(
        gate.says[1],
        (
            i32::MAX,
            format!(
                "Script error: Script {} encountered a problem and was stopped: \
                 OSSL Permission Error: All unsafe OSSL funtions disabled",
                gate.asset
            )
            .into_bytes()
        ),
        "the gate section's shout is not the kill line's"
    );
    assert_terrain_gate("gate", OSSL_TERRAIN_ITEM_GATE);
}

/// The reset section: the gate section's own master switch and its own
/// script, run twice over one reset, and the second run's flush answered at
/// the throttle instead of killed.
///
/// The pin's first run stamps before its gate refuses (`LSLSystemAPI.cs`
/// 13491 ahead of 13492), and a reset keeps the API object the stamp lives
/// in: `Interpreter.Reset` calls `OnScriptReset` on the same shim
/// (`Interpreter.cs` 122-126), `OnScriptReset` clears no field of the kind
/// (691-696), and `ResetNow` takes a crashed script back over the same
/// `Interpreter` (`PhloxExecutionScheduler.cs` 841-903, the per-item API
/// built once at 276). The second flush is therefore inside the minute and
/// the body returns at 13490 before it reaches the gate, so the script says
/// its after marker and settles.
///
/// Ferroan has no `llResetScript`, so the replay's second run is a second
/// start of the same item on the same frame: the session a stamp is keyed by
/// is the item (`SessionId::Item`), and keeping one item's session across a
/// start is the one thing the pin's reset also keeps. What the section proves
/// is the order the marker's `gate=handler` exists for — the stamp inside the
/// handler, and no generated master-switch test in front of it taking none on
/// the first kill. A port that ran such a test there would refuse this second
/// run with the gate section's own text, and both the outcome below and the
/// second run's two says would fail.
///
/// The row the two runs leave behind is part of the sequence and not a detail
/// of it: the pin's kill writes the item's Running flag off
/// (`PhloxExecutionScheduler.cs` 3463) and its reset writes it back on (866, in
/// `ResetNow`'s `wasCrashed` arm, over the write 3463 took), so the second run
/// finds a running row and a running row is what 397 reads. Ferroan's
/// stand-in for the reset is a start, and a start reads the flag, so the
/// section carries 866's write itself — `reset_held`'s crashed arm is the same
/// write and cannot reach here, a kill in the load's first slice inserting no
/// session for it to reset (`docs/found/Q878.md`).
#[test]
fn the_gate_reset_section_returns_at_the_throttle_after_the_kill() {
    let recording = ossl_terrain_recording();
    let section = recording.section("gate-reset");
    let gate = section.gate();
    assert_eq!(
        gate.config, "AllowOSFunctions=false",
        "the reset section's config is not the master switch off"
    );
    assert_eq!(
        gate.reset_at,
        Some(2),
        "the reset section does not split its says into the killed run's two and \
         the reset run's two"
    );
    assert_eq!(
        gate.reset_from, "Killed",
        "the reset section did not record resetting a killed script"
    );
    assert_eq!(
        gate.script,
        recording.section("gate").gate().script,
        "the reset section does not run the gate section's script"
    );
    assert!(
        !gate.on_run_queue,
        "the reset section's script is on the run queue"
    );
    assert_eq!(
        gate.queue, 0,
        "the reset section's run left events in the queue"
    );

    let script = ossl_terrain_gate_input("gate-reset");
    let frame = terrain_frame(
        section,
        None,
        vec![terrain_script_item(OSSL_TERRAIN_ITEM_GATE_RESET)],
    );
    // The first run: the gate section's own kill under this section's asset,
    // and the stamp it takes on the way to it.
    let (outcome, says) = start_terrain_run(
        &frame,
        OSSL_TERRAIN_ITEM_GATE_RESET,
        Some(&gate.asset),
        script,
    );
    match outcome {
        RegionScriptOutcome::Refused(reason) => assert_eq!(
            reason,
            recording.section("gate").gate().terminated,
            "the reset section's first run stopped with a different reason"
        ),
        other => panic!("the reset section's first run did not stop: {other:?}"),
    }
    let split = gate.reset_at.expect("the parser read the reset line");
    assert_terrain_says("the reset section's first run", &says, &gate.says[..split]);

    // The reset's own write, the pair the two runs stand for: the kill took the
    // item's flag off at 3463 and `ResetNow`'s crashed arm puts it back on at
    // 866 before the engine resumes the script. Ferroan's `reset_held` makes
    // that write and needs a session to make it on, which a first-slice kill
    // does not leave (`docs/found/Q878.md`), so the replay's stand-in for the
    // reset carries it here, through the store's own door and with the local id
    // the frame's resolves. Without it the start below reads the flag 3463 left
    // off and answers `Stopped` from the pin's held branch (397).
    let item = Uuid::from_u128(OSSL_TERRAIN_ITEM_GATE_RESET);
    let local = frame
        .local_id_of_uuid(Uuid::from_u128(OSSL_TERRAIN_PART))
        .expect("the frame holds the part the section runs in");
    let killed_flag = frame
        .objects
        .view(local)
        .expect("the store holds the part")
        .part
        .items
        .iter()
        .find(|row| row.item_id == item)
        .expect("the part holds the section's item")
        .running;
    assert!(
        !killed_flag,
        "the first run's kill left the item's flag on, so this section no \
         longer runs the pair 3463 and 866 stand for"
    );
    frame
        .objects
        .set_item_running(local, item, true)
        .expect("the reset's write lands on the flag the kill took off");

    // The second run, inside the minute the first run's stamp opened: the
    // throttle answers it and the script runs to the end of its state_entry.
    let (outcome, says) = start_terrain_run(
        &frame,
        OSSL_TERRAIN_ITEM_GATE_RESET,
        Some(&gate.asset),
        script,
    );
    match outcome {
        RegionScriptOutcome::Started {
            ran_state_entry,
            finished,
            ..
        } => {
            assert!(ran_state_entry, "the reset run did not run state_entry");
            assert!(finished, "the reset run did not finish");
        }
        other => panic!(
            "the reset section's second run did not survive its flush, so the \
             first kill took no stamp: {other:?}"
        ),
    }
    assert_terrain_says("the reset section's second run", &says, &gate.says[split..]);
}

/// The handler's own threat refusal: the shipped VeryLow maximum, the High
/// height setter refused at the handler's gate test — the section that proves
/// the handler runs the gate.
#[test]
fn the_threat_section_stops_with_the_pin_s_text() {
    let recording = ossl_terrain_recording();
    let gate = recording.section("threat").gate();
    assert_eq!(
        gate.config, "OSFunctionThreatLevel=VeryLow",
        "the threat section's config is not the shipped maximum"
    );
    // As the master-switch section: the reason bare in `terminated=`, and the
    // prefixed kill line in the section's second say.
    assert_eq!(
        gate.terminated,
        "OSSL Permission Error: osSetTerrainHeight permission denied.  Allowed threat level \
         is VeryLow but function threat level is High",
        "the threat section's stop is not the threat refusal's text"
    );
    assert_eq!(
        gate.says.len(),
        2,
        "the threat section did not say its two lines"
    );
    assert_eq!(
        gate.says[1],
        (
            i32::MAX,
            format!(
                "Script error: Script {} encountered a problem and was stopped: \
                 OSSL Permission Error: osSetTerrainHeight permission denied.  Allowed threat \
                 level is VeryLow but function threat level is High",
                gate.asset
            )
            .into_bytes()
        ),
        "the threat section's shout is not the kill line's"
    );
    assert_terrain_gate("threat", OSSL_TERRAIN_ITEM_THREAT);
}

/// The estate writes' god skip and the height form's gate that no god skips:
/// the pin runs `OsslCheck(TlHigh, …)` only for an owner who is **not** a god
/// on `osSetTerrainTexture` (13762) and `osSetTerrainTextures` (13771), and runs
/// it *before* the god test on `osSetTerrainTextureHeight` (13796-13797), so a god is
/// refused there whatever the config.
///
/// No recorded line can show the branch. The pin's harness registers no
/// permissions module, so `IsGod` answers its handler-less true and every owner
/// in the recording is a god, and the run sections' config is
/// `OSFunctionThreatLevel=High`, which the High calls pass anyway — so a port
/// that dropped the god skip, or one that dropped the height form's gate, would
/// match the whole file. This drives the three handlers over the same path the
/// frame's request loop drives them (`Request::ScriptScene` into `answer`), both
/// ways round the one branch, at the VeryLow maximum the threat section already
/// records. It lives in this file rather than one of its own because the scene
/// builders are here and the frame's test module carries one `mod` line for
/// this row, not two.
#[test]
fn the_estate_writes_skip_the_gate_only_for_an_owner_who_is_not_a_god() {
    let section = TerrainSection {
        name: "god".to_string(),
        config: "OSFunctionThreatLevel=VeryLow".to_string(),
        engine: None,
        events: Vec::new(),
        gate: None,
    };
    // The gate's own refusal text, which the handler hands back unwrapped: the
    // singular name the plural call is gated under too (13771).
    let texture = "OSSL Permission Error: osSetTerrainTexture permission denied.  \
                   Allowed threat level is VeryLow but function threat level is High";
    let height = "OSSL Permission Error: osSetTerrainTextureHeight permission denied.  \
                  Allowed threat level is VeryLow but function threat level is High";
    let key = |text: &str| Uuid::parse_str(text).expect("the pinned key parses");

    // The recording's stance: NoModule makes every owner a god, so the two
    // texture writes never meet the gate and their slots are written, while the
    // height form meets it whatever the owner is.
    let mut god = terrain_settings_scene(&section);
    assert_eq!(
        god.permission_mode,
        PermissionMode::NoModule,
        "the scene is not the stance the recording runs under"
    );
    let written = drive_terrain_call(
        &mut god,
        SCENE_SET_TERRAIN_TEXTURE,
        terrain_key_args(0, KEY_A),
    );
    assert!(
        matches!(written, SceneAnswer::Value(SceneValue::Void)),
        "a god owner's osSetTerrainTexture met the gate: {written:?}"
    );
    assert_eq!(
        god.terrain.textures[0],
        key(KEY_A),
        "the god's write did not land in the classic slot"
    );

    let both = drive_terrain_call(
        &mut god,
        SCENE_SET_TERRAIN_TEXTURES,
        terrain_list_args(&[KEY_F0, KEY_F1, KEY_F2, KEY_F3], 2),
    );
    assert!(
        matches!(both, SceneAnswer::Value(SceneValue::Void)),
        "a god owner's osSetTerrainTextures met the gate: {both:?}"
    );
    let slots = [key(KEY_F0), key(KEY_F1), key(KEY_F2), key(KEY_F3)];
    assert_eq!(
        god.terrain.textures, slots,
        "the type-2 write did not land in the four classic slots"
    );
    assert_eq!(
        god.terrain.pbr, slots,
        "the type-2 write did not land in the four PBR slots"
    );

    let refused_height = drive_terrain_call(
        &mut god,
        SCENE_SET_TERRAIN_TEXTURE_HEIGHT,
        terrain_elevation_args(0, 5.0, 70.0),
    );
    assert!(
        matches!(&refused_height, SceneAnswer::Failed(text) if text == height),
        "the height form's gate did not refuse a god owner: {refused_height:?}"
    );
    assert_eq!(
        god.terrain.start_heights[0], 10.0,
        "the refused height form wrote the corner anyway"
    );

    // Enforce: the owner is not a god, so the singular write meets the same
    // gate the god skipped — the branch no recorded line can show.
    let mut stranger = terrain_settings_scene(&section);
    stranger.permission_mode = PermissionMode::Enforce;
    let before = stranger.terrain.textures[0];
    let refused = drive_terrain_call(
        &mut stranger,
        SCENE_SET_TERRAIN_TEXTURE,
        terrain_key_args(0, KEY_A),
    );
    assert!(
        matches!(&refused, SceneAnswer::Failed(text) if text == texture),
        "a non-god owner's osSetTerrainTexture was not refused: {refused:?}"
    );
    assert_eq!(
        stranger.terrain.textures[0], before,
        "the refused write landed in the classic slot anyway"
    );
}
/// The height setters' permission half: `CanTerraformLand(m_host.OwnerID, new
/// Vector3(x, y, 0))` (13453, 13463) answers 0 before any write, and Ferroan's
/// predicate is the one Q624's brush pinned. No recorded line shows it either —
/// the harness carries no permissions module, so the pin's answer is the
/// handler-less true for every owner in it — so this drives both setters on a
/// scene the frame's own default stance would refuse: Enforce, with no parcel
/// at the cell, where `can_terraform_land` answers false
/// (`crates/ferroan-scene/src/parcels/edit.rs` 630's Enforce gate, then the
/// no-parcel refusal at 643-645). The control is
/// the same call on the recording's NoModule stance, which answers 1 and queues
/// the write for the frame loop to apply.
#[test]
fn the_height_setters_refuse_an_owner_who_may_not_terraform() {
    let section = TerrainSection {
        name: "permission".to_string(),
        config: "OSFunctionThreatLevel=High".to_string(),
        engine: None,
        events: Vec::new(),
        gate: None,
    };
    let side = 256;
    let map = Heightmap::from_cells(side, side, vec![0.0; (side * side) as usize]);

    // Enforce with no parcel: a stranger may not terraform, so both setters
    // answer the pin's 0 and queue nothing.
    let mut stranger = terrain_settings_scene(&section);
    stranger.permission_mode = PermissionMode::Enforce;
    for (func, name) in [
        (SCENE_SET_TERRAIN_HEIGHT, "osSetTerrainHeight"),
        (SCENE_TERRAIN_SET_HEIGHT, "osTerrainSetHeight"),
    ] {
        let refused = drive_terrain_call_on(
            &mut stranger,
            func,
            terrain_height_args(10, 20, 76.5),
            Some(&map),
        );
        assert!(
            matches!(&refused, SceneAnswer::Value(SceneValue::Int(0))),
            "{name} did not answer the pin's 0 for an owner who may not \
             terraform: {refused:?}"
        );
        assert!(
            stranger.pending_height_mutation.is_none(),
            "{name} queued a heightmap mutation it was refused"
        );
    }

    // The recording's stance: NoModule answers the handler-less true, the call
    // is admitted, and the write rides the scene for the frame loop.
    let mut owner = terrain_settings_scene(&section);
    assert_eq!(
        owner.permission_mode,
        PermissionMode::NoModule,
        "the scene is not the stance the recording runs under"
    );
    let written = drive_terrain_call_on(
        &mut owner,
        SCENE_SET_TERRAIN_HEIGHT,
        terrain_height_args(10, 20, 76.5),
        Some(&map),
    );
    assert!(
        matches!(written, SceneAnswer::Value(SceneValue::Int(1))),
        "the admitted setter did not answer the pin's 1: {written:?}"
    );
    assert!(
        owner.pending_height_mutation.is_some(),
        "the admitted setter queued no heightmap mutation"
    );
}

/// The three estate writes' handshake tail: `sendRegionHandshakeToAll()`
/// (`EstateManagementModule.cs` 251-253, 325-327 and 710-712, over the
/// 205-208 `Scene.ForEachClient(SendRegionHandshake)`) is the only
/// viewer-visible side effect the estate writes add, and no recorded line can
/// show it — the pin's harness has no clients (docs/found/Q519.md), and the
/// settings scenes the recording's replay drives hold no viewer and install no
/// builder, so dropping the tail, or firing it on a refused or no-op write,
/// would match every test in the row. This drives the three handlers over the
/// frame's own path (`Request::ScriptScene` into `answer`) on a settings scene
/// with one open-circuit viewer attached through `Request::Attach` and the
/// packet builder installed, and asserts the packet reaches that viewer's feed
/// only when the write landed, carrying the post-write model: the landed
/// base-texture, four-slot and height writes each fan one packet, while the
/// zero-UUID return (230-231), the body's level test (13759), the all-empty
/// list the pin's own `hasChanges` guard keeps from the estate call
/// (13787-13789), the corner test (13795) and the gate refusal each fan
/// nothing. It lives in this file for the same reason the god-skip test does:
/// the scene builders are here and the frame's test module carries one `mod`
/// line for this row, not two.
#[test]
fn the_estate_writes_fan_the_handshake_out_only_when_the_write_lands() {
    let key = |text: &str| Uuid::parse_str(text).expect("the pinned key parses");
    // The run sections' config and the recording's stance: High lets the three
    // High calls through and NoModule makes the owner the god the pin's harness
    // has, so every landed write below reaches its estate method.
    let section = TerrainSection {
        name: "handshake".to_string(),
        config: "OSFunctionThreatLevel=High".to_string(),
        engine: None,
        events: Vec::new(),
        gate: None,
    };
    let mut scene = terrain_settings_scene(&section);
    let builder: crate::terrain_handshake::HandshakeBuilder = Arc::new(handshake_packet_of);
    scene.handshake_builder = Some(builder);
    let feed = attach_terrain_viewer(&mut scene, Uuid::from_u128(OSSL_TERRAIN_VIEWER));

    // 1. osSetTerrainTexture(0, KEY_A) lands: the classic slot 0 takes the key
    //    and the tail (251-253) fans one packet to the open viewer.
    let written = drive_terrain_call(
        &mut scene,
        SCENE_SET_TERRAIN_TEXTURE,
        terrain_key_args(0, KEY_A),
    );
    assert!(
        matches!(written, SceneAnswer::Value(SceneValue::Void)),
        "a god owner's osSetTerrainTexture met the gate: {written:?}"
    );
    let queued = handshakes(&feed);
    assert_eq!(
        queued.len(),
        1,
        "the landed base-texture write fanned the handshake to {} viewers; \
         the pin's tail reaches every open client",
        queued.len()
    );
    assert_eq!(
        queued[0].region_info.terrain_detail0,
        key(KEY_A),
        "the packet does not carry the key the write landed"
    );
    assert_handshake_carries(
        &queued[0],
        &scene.terrain,
        "the base-texture write's packet",
    );

    // 2. osSetTerrainTexture(0, KEY_ZERO): the estate method's zero return
    //    (230-231) is before the tail — no write, no packet, no model touch.
    let before = scene.terrain.clone();
    let zero = drive_terrain_call(
        &mut scene,
        SCENE_SET_TERRAIN_TEXTURE,
        terrain_key_args(0, KEY_ZERO),
    );
    assert!(
        matches!(zero, SceneAnswer::Value(SceneValue::Void)),
        "the zero-UUID write did not answer the pin's silent return: {zero:?}"
    );
    assert!(
        handshakes(&feed).is_empty(),
        "the zero-UUID write fanned the handshake; the pin's 230-231 return \
         is before the tail"
    );
    assert_eq!(
        scene.terrain, before,
        "the zero-UUID write touched the model"
    );

    // 3. osSetTerrainTexture at levels 4 and -1: the body's level test (13759)
    //    returns before the estate method — no tail on either.
    for level in [4, -1] {
        let refused = drive_terrain_call(
            &mut scene,
            SCENE_SET_TERRAIN_TEXTURE,
            terrain_key_args(level, KEY_A),
        );
        assert!(
            matches!(refused, SceneAnswer::Value(SceneValue::Void)),
            "level {level} did not answer the pin's silent return: {refused:?}"
        );
        assert!(
            handshakes(&feed).is_empty(),
            "the bad-level write ({level}) fanned the handshake; the pin's \
             13759 test is before the estate method"
        );
        assert_eq!(
            scene.terrain, before,
            "the bad-level write ({level}) touched the model"
        );
    }

    // 4. osSetTerrainTextures([KEY_F0..KEY_F3], 2) lands: both sets take the
    //    four keys and the tail (325-327) fans one packet carrying them.
    let both = drive_terrain_call(
        &mut scene,
        SCENE_SET_TERRAIN_TEXTURES,
        terrain_list_args(&[KEY_F0, KEY_F1, KEY_F2, KEY_F3], 2),
    );
    assert!(
        matches!(both, SceneAnswer::Value(SceneValue::Void)),
        "a god owner's osSetTerrainTextures met the gate: {both:?}"
    );
    let queued = handshakes(&feed);
    assert_eq!(
        queued.len(),
        1,
        "the landed four-slot write fanned the handshake to {} viewers",
        queued.len()
    );
    let details = [
        queued[0].region_info.terrain_detail0,
        queued[0].region_info.terrain_detail1,
        queued[0].region_info.terrain_detail2,
        queued[0].region_info.terrain_detail3,
    ];
    for (index, text) in [KEY_F0, KEY_F1, KEY_F2, KEY_F3].into_iter().enumerate() {
        assert_eq!(
            details[index],
            key(text),
            "the packet's detail{index} is not the key the type-2 write landed"
        );
    }
    assert_handshake_carries(&queued[0], &scene.terrain, "the four-slot write's packet");

    // 5. osSetTerrainTextures(["", "", "", ""], 0): every empty entry is the
    //    zero UUID the walk skips (13779), `hasChanges` stays false (13787),
    //    and the pin's own test in front of the estate call (13789) keeps the
    //    method and its tail from running at all. The estate write's type-0
    //    switch answers true over four zeroes, so this is the one refusal only
    //    the handler's guard prevents.
    let before = scene.terrain.clone();
    let empty = drive_terrain_call(
        &mut scene,
        SCENE_SET_TERRAIN_TEXTURES,
        terrain_list_args(&["", "", "", ""], 0),
    );
    assert!(
        matches!(empty, SceneAnswer::Value(SceneValue::Void)),
        "the all-empty list did not answer the pin's silence: {empty:?}"
    );
    assert!(
        handshakes(&feed).is_empty(),
        "the all-empty list fanned the handshake; the pin's 13789 keeps the \
         estate call from running"
    );
    assert_eq!(
        scene.terrain, before,
        "the all-empty list touched the model"
    );

    // 6. osSetTerrainTextureHeight(2, 10.5, 60.25) lands: the SE corner's two
    //    elevations take the values and the tail (710-712) fans one packet
    //    carrying them in the wire order (996-1010).
    let raised = drive_terrain_call(
        &mut scene,
        SCENE_SET_TERRAIN_TEXTURE_HEIGHT,
        terrain_elevation_args(2, 10.5, 60.25),
    );
    assert!(
        matches!(raised, SceneAnswer::Value(SceneValue::Void)),
        "the height form's gate did not pass the recording's stance: {raised:?}"
    );
    let queued = handshakes(&feed);
    assert_eq!(
        queued.len(),
        1,
        "the landed height write fanned the handshake to {} viewers",
        queued.len()
    );
    assert_eq!(
        queued[0].region_info.terrain_start_height10, 10.5,
        "the packet does not carry the corner's Elevation1"
    );
    assert_eq!(
        queued[0].region_info.terrain_height_range10, 60.25,
        "the packet does not carry the corner's Elevation2"
    );
    assert_handshake_carries(&queued[0], &scene.terrain, "the height write's packet");

    // 7. osSetTerrainTextureHeight(4, 1.0, 2.0): the body's corner test (13795)
    //    returns before the estate method, whose own `default: return` (706-707)
    //    the write's unit test pins — no tail on either.
    let before = scene.terrain.clone();
    let refused = drive_terrain_call(
        &mut scene,
        SCENE_SET_TERRAIN_TEXTURE_HEIGHT,
        terrain_elevation_args(4, 1.0, 2.0),
    );
    assert!(
        matches!(refused, SceneAnswer::Value(SceneValue::Void)),
        "the corner-4 write did not answer the pin's silent return: {refused:?}"
    );
    assert!(
        handshakes(&feed).is_empty(),
        "the corner-4 write fanned the handshake; the pin's 13795 test is \
         before the estate method"
    );
    assert_eq!(
        scene.terrain, before,
        "the corner-4 write touched the model"
    );

    // 8. The gate refusal: under Enforce the owner is no god — the pin's
    //    harness always had one — so the singular write meets the gate the god
    //    skipped, and a refused write runs no estate method and no tail. The
    //    stranger scene carries the same builder and viewer, so its empty feed
    //    is the refusal's and not a missing sink.
    let strict = TerrainSection {
        name: "handshake-refused".to_string(),
        config: "OSFunctionThreatLevel=VeryLow".to_string(),
        engine: None,
        events: Vec::new(),
        gate: None,
    };
    let mut stranger = terrain_settings_scene(&strict);
    stranger.permission_mode = PermissionMode::Enforce;
    let builder: crate::terrain_handshake::HandshakeBuilder = Arc::new(handshake_packet_of);
    stranger.handshake_builder = Some(builder);
    let stranger_feed =
        attach_terrain_viewer(&mut stranger, Uuid::from_u128(OSSL_TERRAIN_STRICT_VIEWER));
    let texture = "OSSL Permission Error: osSetTerrainTexture permission denied.  \
                   Allowed threat level is VeryLow but function threat level is High";
    let before = stranger.terrain.clone();
    let refused = drive_terrain_call(
        &mut stranger,
        SCENE_SET_TERRAIN_TEXTURE,
        terrain_key_args(0, KEY_A),
    );
    assert!(
        matches!(&refused, SceneAnswer::Failed(text) if text == texture),
        "a non-god owner's osSetTerrainTexture was not refused: {refused:?}"
    );
    assert!(
        handshakes(&stranger_feed).is_empty(),
        "the gate-refused write fanned the handshake; the pin refuses before \
         the estate method"
    );
    assert_eq!(
        stranger.terrain, before,
        "the gate-refused write touched the model"
    );
}
