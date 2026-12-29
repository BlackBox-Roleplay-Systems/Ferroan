// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

//! Q528's NPC movement recording against the pin:
//! `fixtures/script-oracle/npc-movement.txt`, written by `tools/script-oracle`
//! from a real Phlox engine on the Tranquillity pin with the pin's own
//! `BotManager` and `NPCModule` registered on the scene, replayed here on the
//! Ferroan frame through the region-start path — the entry the production region
//! start runs (D39: the frame owns the scene state and the script thread blocks
//! for the answer while this frame thread answers its own request loop).
//!
//! # What the pin does, and what this compares
//!
//! At Pin10 the six calls are the host layer's, not OpenSimulator's:
//! `LSLSystemAPI.cs` 14423-14466 over `NpcKey` (14324) and `NpcMove`
//! (14355-14359). The YEngine siblings (`OSSL_Api.cs` 3118-3230) are a different
//! door — they call `INPCModule.MoveToTarget` and `ScenePresence.Rotation`
//! directly and never reach the session — so D124's Phlox reference is what this
//! replay matches, and [docs/found/Q528.md](../../../../../docs/found/Q528.md)
//! records the divergence.
//!
//! Every section is driven through a real script and compared on three things:
//! the `said` lines the run carried, the navigation record the section's calls
//! left, and the answers the six handlers give.
//!
//! The `said` lines are Ferroan's own `llSay` lines beside the pin's, so a key a
//! wrong implementation answered, a pose a wrong read carried and a refusal that
//! reached its `done` line and a refusal that stopped one line later all read as
//! different bytes. The poses ride the scripts' own `F`/`V` text beside
//! `RotationText`'s four components, so a position or a rotation is carried bit
//! for bit and not as the engine's `(string)` print.
//!
//! The record is the moves' evidence, and it is read on both sides for the same
//! reason: a move answers void and nothing integrates the NPC's velocity in the
//! oracle harness, so the pin's recording reads `BotData` by reflection and this
//! one reads Ferroan's own `bot_state` — the same seven fields, `nav`,
//! `nav-modes`, `nav-index`, `nav-in-flight`, `nav-no-fly`, `nav-running` and
//! `nav-target`. The two spellings of an empty list differ and this replay maps
//! them: the pin's `NavModes` is a null `List<TravelMode>` before any set and
//! `none` in the recording, and Ferroan's is an empty `Vec`, which the recording
//! reads the same way. `nav-target` is the one field that is not nullable on
//! either side, so `none` is not one of its answers and the zero vector is.
//!
//! # The bot's key, and why this replay substitutes one
//!
//! The pin's sections create their bot through `BotManager.RespawnBot`
//! (`BotManager.cs` 454-484) under a **fixed** key, the one public door that
//! passes a caller-chosen agent id into `CreateNPC`, which honours it at
//! 181-189. Ferroan's public door for the same create is `TerrainFrame::create_bot`
//! (Q631), and `BotCreate` carries no agent id: `create_bot` hands `create_npc`
//! the zero id and the module draws one (`frame.rs` 11652-11663). This replay
//! therefore creates the bot through the public door and **substitutes the drawn
//! id for the recording's literal key** in the source it runs, which is the one
//! difference between the source it runs and the source the recording hashed.
//! The substitution is asserted rather than assumed: the test checks the recorded
//! source's own SHA-256 against the section's `script` line, and that the source
//! it ran differs from the recorded one in that literal and nowhere else. A test
//! that drew a key and compared nothing would not notice the two drifting.
//!
//! The pin's `RespawnBot` passes `owned: true` and `scriptItemID: UUID.Zero`
//! (467), so the NPC is owned by the caller it records, no path-event script is
//! registered (468-469) and no `bot_update` can fire from any section — P5.47b's
//! event, and not this row's. `create_bot` is driven with the same three.
//!
//! # What the recording cannot carry, and is not compared here
//!
//! The pin's `NpcMgr() == null` answer (`LSLSystemAPI.cs` 14323, read at 14426,
//! 14448, 14456, 14464 and inside `NpcMove` at 14357) has no Ferroan
//! counterpart — the frame always holds its bot session and its NPC records — so
//! the recording holds no section for it and `the_recording_holds_no_moduleless_section`
//! pins what the seventeen do and do not claim. The seated pose read is the
//! second: `GetWorldRotation` (`ScenePresence.cs` 1062-1073) returns the seat
//! part's world rotation times the local one while `IsSatOnObject`, and no
//! section seats the NPC — the handler composes that read from the seat part's
//! own `GetWorldRotation` and the pose's local rotation, and its check is
//! `the_seated_pose_read_composes_the_part_world_rotation`, which seats an NPC
//! on a rotated root through the public `npc_sit` door and reads the composed
//! quaternion back through the script's own text. The third is the poll: the pin's
//! 500 ms navigation poll (`BotManager.cs` 162, 749-837) runs on a thread-pool
//! thread and this frame's runs on the frame's own clock, and neither reaches a
//! change here because every target stands 12 m from the NPC and no section runs
//! anywhere near the 60 s teleport fallback.

use super::*;
use ferroan_scripting::{DEBUG_CHANNEL, RegionNote};

/// The pin the recording is of (REFERENCES.md, `OpenSim-Tranquillity`).
const NPC_MOVEMENT_PIN: &str = "7dbaf74dd6d4c520d31875b7e37a31fade29323a";

/// The longest the replay waits for the frame's answer and its last note.
const NPC_MOVEMENT_WAIT: Duration = Duration::from_secs(60);

/// The part and the item the replay drives, on this row's own id block
/// (Q528's is 52800-52899). The oracle rezzes with an asset key per section,
/// which the recording carries, and the item id its own harness draws, which it
/// does not.
const NPC_MOVEMENT_PART: u128 = 0x5280_0001;
const NPC_MOVEMENT_ITEM: u128 = 0x5280_0011;

/// The keys the recording's scripts name, and the four the set's own setup uses.
/// All four are ids no other set uses, and the bot's is the one the pin's
/// `RespawnBot` passes as the caller-chosen agent id.
const NPC_KEY: &str = "00000000-0000-0000-0000-000005280a01";
const ABSENT_KEY: &str = "00000000-0000-0000-0000-000005280a02";
const NPC_OWNER: &str = "00000000-0000-0000-0000-000005280b01";
const OTHER_OWNER: &str = "00000000-0000-0000-0000-000005280b02";

/// The seat the NPC is created at and the target every move section sends it at,
/// the same two the set's own literals carry (`NpcAt` and `NpcTarget`,
/// `Sets/NpcMovement.cs` 284-285).
const NPC_AT: [f32; 3] = [128.5, 129.25, 30.0];
const NPC_TARGET: [f32; 3] = [140.5, 129.25, 30.0];

/// The seventeen sections, in the recording's order.
const SECTIONS: [&str; 17] = [
    "gate-shipped",
    "gate-switch-off",
    "gate-getpos",
    "gate-moveto",
    "gate-movetotarget",
    "gate-getrot",
    "gate-setrot",
    "gate-stop",
    "pose",
    "setrot",
    "move-to",
    "move-run",
    "move-walk",
    "move-fly",
    "move-both",
    "stop",
    "not-owner",
];

/// One recorded section.
struct NpcSection {
    name: String,
    ossl: Vec<String>,
    bot_manager: Option<String>,
    npc_module: Option<String>,
    prim_owner: Option<String>,
    npc: Option<String>,
    absent: Option<String>,
    bot_owner: Option<String>,
    script: Option<String>,
    asset: Option<String>,
    says: Vec<(i32, Vec<u8>)>,
    state: Option<String>,
    status: Option<String>,
    on_run_queue: Option<String>,
    queue: Option<usize>,
    nav: Option<NpcNav>,
}

/// The seven navigation fields one section's record holds.
#[derive(Clone, Debug, Default, PartialEq)]
struct NpcNav {
    points: Option<usize>,
    modes: Option<Vec<String>>,
    index: Option<usize>,
    in_flight: Option<bool>,
    no_fly: Option<bool>,
    running: Option<bool>,
    target: Option<[f32; 3]>,
}

impl NpcSection {
    /// The asset key the oracle rezzed this section with.
    fn asset_key(&self) -> &str {
        self.asset
            .as_deref()
            .unwrap_or_else(|| panic!("the {} section records no asset key", self.name))
    }

    /// Whether the gate stopped this section's script.
    fn refused(&self) -> bool {
        matches!(self.state.as_deref(), Some("Killed"))
    }

    /// The recorded `terminated=` text of a stop, as the pin's status record
    /// carries it (`SchedulerHarness.StatusOf`) — the text the region start
    /// answers as its refusal and the kill shout carries.
    fn terminated(&self) -> String {
        let status = self
            .status
            .as_deref()
            .unwrap_or_else(|| panic!("the {} section records no status", self.name));
        status
            .split_once(" terminated=")
            .unwrap_or_else(|| {
                panic!(
                    "the {} section's status carries no terminated field",
                    self.name
                )
            })
            .1
            .to_owned()
    }

    /// Whether the gate section refuses one named function, which is the six
    /// per-function sections and not the two stances.
    fn is_gate(&self) -> bool {
        self.name.starts_with("gate-")
    }

    /// One channel-0 said line's value, by the tag the script prefixed it with.
    /// The scripts write `"<tag> " + <expr>` (`Sets/NpcMovement.cs` 387), so the
    /// tag is the message's first whitespace-delimited token and the value is
    /// what follows it: an exact token match, so `pos` cannot pick up a
    /// `null-pos` line and no two tags of one section can collide.
    fn said(&self, tag: &str) -> Option<&str> {
        self.says.iter().find_map(|(channel, message)| {
            if *channel != 0 {
                return None;
            }
            let text = std::str::from_utf8(message).unwrap_or_else(|error| {
                panic!(
                    "the {} section said a line that is not text: {error}",
                    self.name
                )
            });
            let (found, rest) = text.split_once(' ').unwrap_or((text, ""));
            (found == tag).then_some(rest)
        })
    }

    /// The DEBUG_CHANNEL lines the run's refusals carried, in order.
    fn shouts(&self) -> Vec<String> {
        self.says
            .iter()
            .filter(|(channel, _)| *channel == DEBUG_CHANNEL)
            .map(|(_, message)| {
                String::from_utf8(message.clone())
                    .unwrap_or_else(|error| panic!("a shout is not text: {error}"))
            })
            .collect()
    }
}

fn new_section() -> NpcSection {
    NpcSection {
        name: String::new(),
        ossl: Vec::new(),
        bot_manager: None,
        npc_module: None,
        prim_owner: None,
        npc: None,
        absent: None,
        bot_owner: None,
        script: None,
        asset: None,
        says: Vec::new(),
        state: None,
        status: None,
        on_run_queue: None,
        queue: None,
        nav: None,
    }
}

fn current(sections: &mut [NpcSection]) -> &mut NpcSection {
    sections
        .last_mut()
        .expect("an npc-movement.txt line before any section")
}

/// The recording, checked against its own digest and parsed line by line. An
/// unrecognised line is a panic and not a skip: the recording is the reference
/// and a line this replay does not read is a line whose behaviour it does not
/// check.
fn npc_recording() -> Vec<NpcSection> {
    let text = include_str!("../../../../../fixtures/script-oracle/npc-movement.txt");
    let digest = include_str!("../../../../../fixtures/script-oracle/npc-movement.sha256");
    assert_eq!(
        npc_sha256(text.as_bytes()),
        digest.trim(),
        "the digest does not cover the recording"
    );

    let mut sections: Vec<NpcSection> = Vec::new();
    for line in text.lines() {
        let (key, rest) = line
            .split_once(' ')
            .unwrap_or_else(|| panic!("an npc-movement.txt line has no key: {line}"));
        match key {
            "pin" => assert_eq!(
                rest, NPC_MOVEMENT_PIN,
                "npc-movement.txt is not recorded at the pin"
            ),
            "section" => {
                sections.push(new_section());
                sections.last_mut().expect("a section was just pushed").name = rest.to_owned();
            }
            "engine" => {
                assert_eq!(
                    rest, "InWorldz.Phlox",
                    "npc-movement.txt was not recorded on the pinned Phlox engine"
                );
            }
            "ossl" => current(&mut sections).ossl.push(rest.to_owned()),
            "bot-manager" => current(&mut sections).bot_manager = Some(rest.to_owned()),
            "npc-module" => current(&mut sections).npc_module = Some(rest.to_owned()),
            "prim-owner" => current(&mut sections).prim_owner = Some(rest.to_owned()),
            "npc" => {
                if rest != "none" {
                    current(&mut sections).npc = Some(rest.to_owned());
                }
            }
            "absent" => current(&mut sections).absent = Some(rest.to_owned()),
            "bot-owner" => {
                if rest != "none" {
                    current(&mut sections).bot_owner = Some(rest.to_owned());
                }
            }
            "script" => current(&mut sections).script = Some(rest.to_owned()),
            "asset" => current(&mut sections).asset = Some(rest.to_owned()),
            "said" => {
                let (channel, hex) = rest
                    .split_once(' ')
                    .unwrap_or_else(|| panic!("a said line carries no hex: {line}"));
                let channel: i32 = channel
                    .parse()
                    .unwrap_or_else(|error| panic!("a said channel is not a number: {error}"));
                current(&mut sections).says.push((channel, hex_decode(hex)));
            }
            "state" => current(&mut sections).state = Some(rest.to_owned()),
            "status" => current(&mut sections).status = Some(rest.to_owned()),
            "on-run-queue" => current(&mut sections).on_run_queue = Some(rest.to_owned()),
            "queue" => {
                let count: usize = rest
                    .parse()
                    .unwrap_or_else(|error| panic!("the queue count is not a number: {error}"));
                current(&mut sections).queue = Some(count);
            }
            "nav" => {
                let nav = nav_of(&mut sections);
                nav.points = if rest == "none" {
                    None
                } else {
                    Some(
                        rest.parse()
                            .unwrap_or_else(|error| panic!("a nav count is not a number: {error}")),
                    )
                };
            }
            "nav-modes" => {
                let nav = nav_of(&mut sections);
                nav.modes = if rest == "none" {
                    None
                } else {
                    Some(rest.split(',').map(str::to_owned).collect())
                };
            }
            "nav-index" => {
                let nav = nav_of(&mut sections);
                nav.index = Some(
                    rest.parse()
                        .unwrap_or_else(|error| panic!("a nav index is not a number: {error}")),
                );
            }
            "nav-in-flight" => {
                let nav = nav_of(&mut sections);
                nav.in_flight = Some(flag(rest, line));
            }
            "nav-no-fly" => {
                let nav = nav_of(&mut sections);
                nav.no_fly = Some(flag(rest, line));
            }
            "nav-running" => {
                let nav = nav_of(&mut sections);
                nav.running = Some(flag(rest, line));
            }
            "nav-target" => {
                let nav = nav_of(&mut sections);
                nav.target = Some(
                    rest.split(' ')
                        .map(|part| {
                            part.parse::<f32>().unwrap_or_else(|error| {
                                panic!("a nav target component is not a number: {error}")
                            })
                        })
                        .collect::<Vec<f32>>()
                        .try_into()
                        .unwrap_or_else(|vector: Vec<f32>| {
                            panic!(
                                "a nav-target line carries {} components: {line}",
                                vector.len()
                            )
                        }),
                );
            }
            other => panic!("npc-movement.txt holds an unrecognised {other} line: {line}"),
        }
    }
    sections
}

/// The section the `nav` lines belong to, which is the last one the run pushed.
fn nav_of(sections: &mut [NpcSection]) -> &mut NpcNav {
    let section = sections
        .last_mut()
        .expect("an npc-movement.txt nav line before any section");
    section.nav.get_or_insert_with(NpcNav::default)
}

fn flag(rest: &str, line: &str) -> bool {
    match rest {
        "true" => true,
        "false" => false,
        other => panic!("a nav flag is not true or false ({other}): {line}"),
    }
}

fn section_of<'a>(sections: &'a [NpcSection], name: &str) -> &'a NpcSection {
    sections
        .iter()
        .find(|section| section.name == name)
        .unwrap_or_else(|| panic!("the recording holds no {name} section"))
}

/// The script the oracle ran for one section, by name. The recording carries
/// only its SHA-256, so the mapping is here and the run checks the section's
/// recorded hash against this source before it substitutes the drawn key.
fn script_for(name: &str) -> &'static str {
    match name {
        // The two stance sections run one call and the six per-function ones run
        // six, so the mapping is by section and not by script.
        "gate-shipped" | "gate-switch-off" => {
            include_str!("../../../../../fixtures/script-oracle/npc-movement-gate-stance.lsl")
        }
        "gate-getpos" => {
            include_str!("../../../../../fixtures/script-oracle/npc-movement-gate-getpos.lsl")
        }
        "gate-moveto" => {
            include_str!("../../../../../fixtures/script-oracle/npc-movement-gate-moveto.lsl")
        }
        "gate-movetotarget" => {
            include_str!("../../../../../fixtures/script-oracle/npc-movement-gate-movetotarget.lsl")
        }
        "gate-getrot" => {
            include_str!("../../../../../fixtures/script-oracle/npc-movement-gate-getrot.lsl")
        }
        "gate-setrot" => {
            include_str!("../../../../../fixtures/script-oracle/npc-movement-gate-setrot.lsl")
        }
        "gate-stop" => {
            include_str!("../../../../../fixtures/script-oracle/npc-movement-gate-stop.lsl")
        }
        "pose" => include_str!("../../../../../fixtures/script-oracle/npc-movement-pose.lsl"),
        "setrot" => include_str!("../../../../../fixtures/script-oracle/npc-movement-setrot.lsl"),
        "move-to" => {
            include_str!("../../../../../fixtures/script-oracle/npc-movement-move-to.lsl")
        }
        "move-run" => {
            include_str!("../../../../../fixtures/script-oracle/npc-movement-move-run.lsl")
        }
        "move-walk" => {
            include_str!("../../../../../fixtures/script-oracle/npc-movement-move-walk.lsl")
        }
        "move-fly" => {
            include_str!("../../../../../fixtures/script-oracle/npc-movement-move-fly.lsl")
        }
        "move-both" => {
            include_str!("../../../../../fixtures/script-oracle/npc-movement-move-both.lsl")
        }
        "stop" => include_str!("../../../../../fixtures/script-oracle/npc-movement-stop.lsl"),
        "not-owner" => {
            include_str!("../../../../../fixtures/script-oracle/npc-movement-not-owner.lsl")
        }
        other => panic!("the recording holds a {other} section this replay does not know"),
    }
}

/// The region ini one section's `[OSSL]` lines build, so the gate Ferroan runs is
/// the gate the pin ran and the two cannot drift: the recording's own lines are
/// the input, and `ossl_keys` is read back off the built ini to check it.
fn ini_for(ossl: &[String]) -> String {
    let mut out =
        String::from("[Startup]\nphysics = Jolt\n\n\n[InWorldz.Phlox]\nChatThrottle = false\n");
    let mut started = false;
    for line in ossl {
        if line == "(shipped)" {
            continue;
        }
        if !started {
            out.push_str("[OSSL]\n");
            started = true;
        }
        out.push_str(line);
        out.push('\n');
    }
    out
}

/// The `[OSSL]` section's keys of one region ini, in order, each as
/// `name = value` — the same reading `OsslGate::new` makes. An ini with no
/// `[OSSL]` key is the shipped stance, which the oracle records as `(shipped)`
/// and not as an empty list.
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
    if keys.is_empty() {
        keys.push("(shipped)".to_owned());
    }
    keys
}

fn npc_sha256(bytes: &[u8]) -> String {
    use sha2::{Digest, Sha256};
    Sha256::digest(bytes)
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect()
}

fn hex_decode(text: &str) -> Vec<u8> {
    assert!(
        text.len().is_multiple_of(2),
        "a said line's hex is not a whole number of bytes"
    );
    (0..text.len() / 2)
        .map(|index| {
            u8::from_str_radix(&text[index * 2..index * 2 + 2], 16)
                .unwrap_or_else(|error| panic!("a said line's hex is not hex: {error}"))
        })
        .collect()
}

/// The part the replay drives, owned by `owner`, holding one running LSL item.
fn npc_part(owner: Uuid) -> ObjectPart {
    let mut part = crate::xml::blank_part();
    part.uuid = Uuid::from_u128(NPC_MOVEMENT_PART);
    part.owner_id = owner;
    let mut row = crate::xml::blank_item(1);
    row.item_id = Uuid::from_u128(NPC_MOVEMENT_ITEM);
    row.inv_type = INV_TYPE_LSL;
    row.running = true;
    part.items.push(row);
    part
}

/// A frame holding that part, opened on the region ini the section's gate reads.
/// `open_scene` builds the gate from this same config, so the ini is the
/// section's `[OSSL]` keys and nothing else.
fn npc_frame(ini: &str, owner: Uuid) -> TerrainFrame {
    TerrainFrame::with_object_settings(
        None,
        None,
        Arc::new(vec![ObjectGroup {
            from_item_id: Uuid::nil(),
            rez_parameter: None,
            parts: vec![npc_part(owner)],
        }]),
        None,
        crate::PhysicsScaleLimits::default(),
        true,
        true,
        String::new(),
        Config::parse(ini).expect("the region ini parses"),
    )
    .expect("the frame opens")
}

struct NpcRun {
    outcome: RegionScriptOutcome,
    notes: Vec<RegionNote>,
}

/// The region start of the replay's item through the frame, as the production
/// region start runs it, with the notes the sink carried until it went quiet.
fn start_npc(frame: &TerrainFrame, asset: &str, source: &str) -> NpcRun {
    let item = RegionScriptItem {
        item_id: Uuid::from_u128(NPC_MOVEMENT_ITEM),
        part_id: Uuid::from_u128(NPC_MOVEMENT_PART),
        asset_id: Uuid::parse_str(asset).expect("the recorded asset is a key"),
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
    let mut notes = Vec::new();
    let mut wait = NPC_MOVEMENT_WAIT;
    while let Ok(note) = rx.recv_timeout(wait) {
        notes.push(note);
        wait = Duration::from_millis(250);
    }
    NpcRun { outcome, notes }
}

/// The say lines the sink carried, in order. The pin's refusal text rides here
/// too, as the say it is.
fn sink_says(notes: &[RegionNote]) -> Vec<HostSay> {
    notes
        .iter()
        .flat_map(|note| match note {
            RegionNote::Says(says) => says.clone(),
            _ => Vec::new(),
        })
        .collect()
}

/// The bot this replay created, and the key it drew. `create_bot` is the public
/// door for the pin's `CreateBotIn` (531-550) and carries no agent id, so the id
/// is the module's own and the source is substituted for it.
fn create_the_npc(frame: &TerrainFrame, owner: Uuid) -> Uuid {
    let bot = frame
        .create_bot(crate::bot::BotCreate {
            first_name: "Test".to_owned(),
            last_name: "Npc".to_owned(),
            position: NPC_AT,
            outfit_name: String::new(),
            script_item: Uuid::nil(),
            owner,
            owned: true,
            sense_as_agent: true,
            bot_door: false,
        })
        .expect("the frame is running")
        .blocking_wait()
        .expect("the frame answered the create")
        .unwrap_or_else(|| panic!("the frame created no bot for the section"));
    assert_ne!(bot, Uuid::nil(), "the frame drew the zero id for the bot");
    bot
}

/// The recorded source with the drawn key in place of the recording's literal,
/// and the two SHA-256s the section's `script` line has to match. The first is
/// the recorded source's, which is what the recording hashed; the second is the
/// source this replay runs, which differs from it in the one literal and nowhere
/// else, and the assertion below is what makes that claim a checked one rather
/// than a comment.
fn substitute_key(recorded: &str, drawn: Uuid) -> String {
    // The hyphenated spelling, which both sides' key parsers read: the pin's
    // `UUID.TryParse` (14324) and Ferroan's `try_parse_uuid` each take it, and it
    // is the spelling the recording's own literals carry.
    let key = drawn.to_string();
    let ran = recorded.replace(NPC_KEY, &key);
    assert_ne!(
        ran, recorded,
        "the recorded source holds no {NPC_KEY} to substitute"
    );
    assert_eq!(
        ran.matches(&key).count(),
        recorded.matches(NPC_KEY).count(),
        "the substitution changed the number of keys the source names"
    );
    // The two sources differ in the one literal and nowhere else: every key
    // removed from both leaves the same bytes, so a difference anywhere else in
    // the recorded source would be a difference in what this replay ran.
    let stripped = |text: &str| text.replace(NPC_KEY, "\u{0}").replace(&key, "\u{0}");
    assert_eq!(
        stripped(&ran),
        stripped(recorded),
        "the substituted source differs from the recorded one somewhere but the key"
    );
    ran
}

/// Ferroan's read-back of the session's record for one bot, in the recording's
/// own spelling: `None` for the pin's null list and for the empty mode list
/// alike, which is the one place the two sides spell an empty collection
/// differently.
fn ferroan_nav(frame: &TerrainFrame, bot: Uuid) -> NpcNav {
    let record = frame
        .bot_state(bot)
        .expect("the frame is running")
        .blocking_wait()
        .expect("the frame answered the record")
        .unwrap_or_else(|| panic!("the frame holds no session record for the bot it created"));
    NpcNav {
        points: record.nav_points.as_ref().map(Vec::len),
        modes: if record.nav_modes.is_empty() {
            None
        } else {
            Some(
                record
                    .nav_modes
                    .iter()
                    .map(|mode| match mode {
                        crate::bot::TravelMode::Walk => "Walk".to_owned(),
                        crate::bot::TravelMode::Run => "Run".to_owned(),
                        crate::bot::TravelMode::Fly => "Fly".to_owned(),
                        crate::bot::TravelMode::Teleport => "Teleport".to_owned(),
                        crate::bot::TravelMode::Wait => "Wait".to_owned(),
                    })
                    .collect(),
            )
        },
        index: Some(record.nav_index),
        in_flight: Some(record.nav_in_flight),
        no_fly: Some(record.nav_no_fly),
        running: Some(record.nav_running),
        target: Some(record.current_nav_target),
    }
}

/// Every said line against the recording's, byte for byte, channel and all.
fn assert_says(what: &str, got: &[HostSay], recorded: &NpcSection) {
    assert_eq!(
        got.len(),
        recorded.says.len(),
        "the {what} section said {} lines, the pin recorded {}",
        got.len(),
        recorded.says.len()
    );
    for (index, (got, want)) in got.iter().zip(&recorded.says).enumerate() {
        assert_eq!(
            got.channel, want.0,
            "the {what} section's line {index} is on channel {}, the pin recorded {}",
            got.channel, want.0
        );
        assert_eq!(
            &got.message,
            &want.1,
            "the {what} section's line {index}: Ferroan says {:?}, the pin recorded {:?}",
            String::from_utf8_lossy(&got.message),
            String::from_utf8_lossy(&want.1)
        );
    }
}

/// One driven section: the frame, the run's notes and outcome, and the bot the
/// section created. The frame stays in the struct so a test can read the record
/// after the run has finished and the two are still the same region.
struct Driven {
    frame: TerrainFrame,
    notes: Vec<RegionNote>,
    outcome: RegionScriptOutcome,
    bot: Option<Uuid>,
}

impl Driven {
    fn says(&self) -> Vec<HostSay> {
        sink_says(&self.notes)
    }
}

/// Drive one section through the frame the way the production region start runs
/// it, and hand back what the run left. The three checks every section shares run
/// here: the recorded source's own hash, the ini's keys read back, and the bot's
/// key the section recorded.
fn drive(sections: &[NpcSection], name: &str) -> Driven {
    let section = section_of(sections, name);
    let recorded = script_for(name);
    assert_eq!(
        section.script.as_deref(),
        Some(npc_sha256(recorded.as_bytes()).as_str()),
        "the {name} section is not the recording of this source"
    );
    let ini = ini_for(&section.ossl);
    assert_eq!(
        ossl_keys(&ini),
        section.ossl,
        "the {name} section's ini does not carry the keys the recording lists"
    );
    let owner = Uuid::parse_str(
        section
            .prim_owner
            .as_deref()
            .unwrap_or_else(|| panic!("the {name} section records no prim owner")),
    )
    .expect("the recorded prim owner is a key");
    let frame = npc_frame(&ini, owner);

    let mut source = recorded.to_owned();
    let bot = if section.is_gate() {
        // A gate section stages no NPC: `OsslCheck` is the first statement of all
        // six bodies, so the refusal happens before `NpcMgr()` is read.
        assert!(
            section.npc.is_none() && section.bot_owner.is_none() && section.nav.is_none(),
            "the {name} gate section records a bot, a bot owner or a record"
        );
        None
    } else {
        assert_eq!(
            section.npc.as_deref(),
            Some(NPC_KEY),
            "the {name} section's bot is not the key the recording's scripts name"
        );
        assert_eq!(
            section.absent.as_deref(),
            Some(ABSENT_KEY),
            "the {name} section's absent key is not the one its scripts name"
        );
        assert_eq!(
            section.bot_owner.as_deref(),
            Some(NPC_OWNER),
            "the {name} section's bot owner is not the one `RespawnBot` was given"
        );
        let drawn = create_the_npc(&frame, Uuid::parse_str(NPC_OWNER).expect("the NPC's owner"));
        source = substitute_key(recorded, drawn);
        Some(drawn)
    };

    let run = start_npc(&frame, section.asset_key(), &source);
    Driven {
        frame,
        notes: run.notes,
        outcome: run.outcome,
        bot,
    }
}

/// The seven navigation fields against the recording's, one assertion per field
/// so a difference names itself.
fn assert_nav(what: &str, want: &NpcNav, got: &NpcNav) {
    assert_eq!(
        want.points, got.points,
        "{what}: nav differs — the pin recorded {:?}, Ferroan holds {:?}",
        want.points, got.points
    );
    assert_eq!(
        want.modes, got.modes,
        "{what}: nav-modes differs — the pin recorded {:?}, Ferroan holds {:?}",
        want.modes, got.modes
    );
    assert_eq!(
        want.index, got.index,
        "{what}: nav-index differs — the pin recorded {:?}, Ferroan holds {:?}",
        want.index, got.index
    );
    assert_eq!(
        want.in_flight, got.in_flight,
        "{what}: nav-in-flight differs — the pin recorded {:?}, Ferroan holds {:?}",
        want.in_flight, got.in_flight
    );
    assert_eq!(
        want.no_fly, got.no_fly,
        "{what}: nav-no-fly differs — the pin recorded {:?}, Ferroan holds {:?}",
        want.no_fly, got.no_fly
    );
    assert_eq!(
        want.running, got.running,
        "{what}: nav-running differs — the pin recorded {:?}, Ferroan holds {:?}",
        want.running, got.running
    );
    assert_eq!(
        want.target, got.target,
        "{what}: nav-target differs — the pin recorded {:?}, Ferroan holds {:?}",
        want.target, got.target
    );
}

/// The pin's three gate texts, which the gate is a port of and Ferroan answers
/// with the same words (`OsslGate.cs` 118 and 124 for the switch, 211 for the
/// ceiling and 213 for a function's own line false, each through `Check`'s 127
/// prefix).
const THREAT_REFUSAL: &str = "OSSL Permission Error: osNpcGetPos permission denied.  \
     Allowed threat level is VeryLow but function threat level is High";
const SWITCH_REFUSAL: &str = "OSSL Permission Error: All unsafe OSSL funtions disabled";

/// The eight gate sections and the text each refuses with.
const GATE_REFUSALS: [(&str, &str); 8] = [
    ("gate-shipped", THREAT_REFUSAL),
    ("gate-switch-off", SWITCH_REFUSAL),
    (
        "gate-getpos",
        "OSSL Permission Error: osNpcGetPos disabled in region configuration",
    ),
    (
        "gate-moveto",
        "OSSL Permission Error: osNpcMoveTo disabled in region configuration",
    ),
    (
        "gate-movetotarget",
        "OSSL Permission Error: osNpcMoveToTarget disabled in region configuration",
    ),
    (
        "gate-getrot",
        "OSSL Permission Error: osNpcGetRot disabled in region configuration",
    ),
    (
        "gate-setrot",
        "OSSL Permission Error: osNpcSetRot disabled in region configuration",
    ),
    (
        "gate-stop",
        "OSSL Permission Error: osNpcStopMoveToTarget disabled in region configuration",
    ),
];

#[test]
fn the_recording_is_what_the_row_names() {
    let sections = npc_recording();
    let names: Vec<&str> = sections
        .iter()
        .map(|section| section.name.as_str())
        .collect();
    assert_eq!(
        names, SECTIONS,
        "the recording's sections are not the row's seventeen"
    );

    for section in &sections {
        assert!(
            section.script.is_some(),
            "the {} section records no script hash",
            section.name
        );
        assert!(
            section.asset.is_some(),
            "the {} section records no asset key",
            section.name
        );
        let registered = if section.is_gate() { "no" } else { "yes" };
        assert_eq!(
            section.bot_manager.as_deref(),
            Some(registered),
            "the {} section's bot-manager line",
            section.name
        );
        assert_eq!(
            section.npc_module.as_deref(),
            Some(registered),
            "the {} section's npc-module line",
            section.name
        );
        // The nine scene sections carry the record and the eight gate sections,
        // which stage no bot, carry none of it.
        assert_eq!(
            section.nav.is_some(),
            !section.is_gate(),
            "the {} section's seven nav lines",
            section.name
        );
    }

    // The two stance sections refuse the first call of all six and say nothing
    // else; the six per-function ones run the other five first and each says a
    // marker line beside them.
    for name in ["gate-shipped", "gate-switch-off"] {
        let section = section_of(&sections, name);
        assert!(
            section
                .says
                .iter()
                .all(|(channel, _)| *channel == DEBUG_CHANNEL),
            "the {name} section said a channel-0 line, and a stance refuses the first call"
        );
        assert_eq!(
            section.shouts().len(),
            1,
            "the {name} section carries {} shouts, not the gate's one",
            section.shouts().len()
        );
    }
    for (name, refusal) in GATE_REFUSALS.iter().skip(2) {
        let section = section_of(&sections, name);
        // The refusal is the pin's thrown text and Ferroan's gate is a port of
        // it, so the two agree on every word and the recording carries the pin's.
        assert!(
            section.shouts().iter().any(|shout| shout.contains(refusal)),
            "the {name} section's shout does not carry the refusal: {:?}",
            section.shouts()
        );
        let said: Vec<String> = section
            .says
            .iter()
            .filter(|(channel, _)| *channel == 0)
            .map(|(_, message)| String::from_utf8_lossy(message).into_owned())
            .collect();
        assert_eq!(
            said.len(),
            5,
            "the {name} section said {} channel-0 lines, not the five the stance admits",
            said.len()
        );
        for marker in &said {
            assert!(
                marker.starts_with("ran-"),
                "the {name} section said {marker:?}, which is not a marker line"
            );
            assert_ne!(
                marker,
                &format!("ran-{}", refused_key(name)),
                "the {name} section said the refused function's own marker"
            );
        }
    }
}

/// The function a per-function gate section refuses, from its name.
fn refused_key(name: &str) -> &'static str {
    match name {
        "gate-getpos" => "getpos",
        "gate-moveto" => "moveto",
        "gate-movetotarget" => "movetotarget",
        "gate-getrot" => "getrot",
        "gate-setrot" => "setrot",
        "gate-stop" => "stop",
        other => panic!("the {other} section is a stance, which refuses every function"),
    }
}

#[test]
fn the_recording_holds_no_moduleless_section() {
    // `NpcMgr()` is `World?.RequestModuleInterface<IBotManager>()`
    // (`LSLSystemAPI.cs` 14323) and `BotManager` is an optional module, so a
    // region that never loaded it answers the zero vector, the identity and
    // nothing run for all six. Ferroan's frame holds its bot session and its NPC
    // records unconditionally, so no Ferroan run can match such a section and the
    // recording holds none. What the seventeen do claim is pinned here: eight
    // sections stage no NPC at all and nine stage one under the recording's key,
    // and the `absent` key of the nine answers the same three refusals on both
    // sides through `CheckPermissions`' missing-record branch (`NPCModule.cs`
    // 456-465).
    let sections = npc_recording();
    let moduleless: Vec<&str> = sections
        .iter()
        .filter(|section| section.bot_manager.as_deref() == Some("no"))
        .map(|section| section.name.as_str())
        .collect();
    assert_eq!(
        moduleless.len(),
        8,
        "the recording holds {} no-module sections, and the eight gate sections \
         are the ones that stage no module",
        moduleless.len()
    );
    for section in &sections {
        if section.is_gate() {
            assert_eq!(
                section.bot_manager.as_deref(),
                Some("no"),
                "the {} section stages no module and says otherwise",
                section.name
            );
        } else {
            assert_eq!(
                section.bot_manager.as_deref(),
                Some("yes"),
                "the {} section stages the pin's module and says otherwise",
                section.name
            );
            assert_eq!(
                section.npc.as_deref(),
                Some(NPC_KEY),
                "the {} section stages no bot under the recording's key",
                section.name
            );
        }
    }
}

#[test]
fn the_gate_sections_stop_with_the_gate_texts() {
    let sections = npc_recording();
    for (name, refusal) in GATE_REFUSALS {
        let section = section_of(&sections, name);
        let driven = drive(&sections, name);
        assert!(
            section.refused(),
            "the {name} section is recorded as a stop and is not"
        );
        let stop = section.terminated();
        assert_eq!(
            stop, refusal,
            "the {name} section's stop is not the gate's refusal"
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
        // The says are compared byte for byte, so the five markers of a
        // per-function section and the silence of a stance section are both held.
        assert_says(name, &driven.says(), section);
        assert_eq!(
            driven
                .notes
                .iter()
                .filter(|note| matches!(note, RegionNote::Killed { .. }))
                .count(),
            1,
            "the {name} section was killed more than once"
        );
    }
}

#[test]
fn the_pose_and_rotation_sections_match_the_phlox_recording() {
    let sections = npc_recording();
    for name in ["pose", "setrot", "not-owner"] {
        let section = section_of(&sections, name);
        let driven = drive(&sections, name);
        assert!(
            !section.refused(),
            "the {name} section is recorded as a run and the gate stopped it"
        );
        assert_says(name, &driven.says(), section);

        let bot = driven.bot.expect("a scene section created a bot");
        assert_nav(
            name,
            section
                .nav
                .as_ref()
                .expect("a scene section records its nav lines"),
            &ferroan_nav(&driven.frame, bot),
        );

        // The two getters' answers are the recording's own `said` lines and the
        // record beside them is the one a fresh bot holds, so a getter that also
        // wrote the navigation shows here. The pose section's three keys are the
        // whole of the permission surface the pin gives them: the bot answers the
        // seat it was created at, `NULL_KEY` answers the two defaults through
        // `NpcKey`'s zero test (`LSLSystemAPI.cs` 14324), and a key nothing holds
        // answers them through `CheckPermissions`' missing-record branch
        // (`NPCModule.cs` 456-465).
        if name == "pose" {
            for tag in [
                "pos",
                "rot",
                "null-pos",
                "null-rot",
                "absent-pos",
                "absent-rot",
            ] {
                assert!(
                    section.said(tag).is_some(),
                    "the pose section says no {tag} line, so the recording does not \
                     carry one of the two getters' three answers"
                );
            }
            // The three refusals answer the same two defaults, and the seat the
            // bot holds is the one the section created it at.
            assert_eq!(
                section.said("null-pos"),
                section.said("absent-pos"),
                "NULL_KEY and an absent key answer different positions"
            );
            assert_eq!(
                section.said("null-rot"),
                section.said("absent-rot"),
                "NULL_KEY and an absent key answer different rotations"
            );
            assert_ne!(
                section.said("pos"),
                section.said("null-pos"),
                "the bot's own position reads the same as a refused key's, so the \
                 recording does not tell the two apart"
            );
        }
        if name == "setrot" {
            // Two writes each read back, then a write the presence's own guard
            // refuses. Every line is a write followed by a read, so a section
            // that stored without the guard, or that normalised what it stored,
            // answers a different text on the line beside it.
            assert_eq!(
                section.said("kept-short"),
                section.said("second"),
                "the refused rotation replaced the one the guard should have kept"
            );
            assert_ne!(
                section.said("first"),
                section.said("second"),
                "the two rotations read the same, so the recording does not carry \
                 either of them"
            );
        }
        if name == "not-owner" {
            // The one line that differs between this section and the eight beside
            // it is the caller. The prim belongs to a second avatar while the
            // session record still holds the NPC's own owner, and that pair is the
            // whole of what tells the two gates apart: `CheckPermissions` reads
            // the NPC record's owner and answers the two defaults, and
            // `GetBotWithPermission` reads the session's and answers nothing at
            // all, so the run goes on to say `call done`. A section whose two
            // owners were one id would refuse both for the same reason and prove
            // nothing about either predicate.
            assert_eq!(
                section.prim_owner.as_deref(),
                Some(OTHER_OWNER),
                "the not-owner section's caller is not the second avatar"
            );
            assert_eq!(
                section.bot_owner.as_deref(),
                Some(NPC_OWNER),
                "the not-owner section's session owner is not the NPC's owner, so \
                 the two gates would refuse one caller for one reason"
            );
            assert_ne!(
                section.prim_owner, section.bot_owner,
                "the caller and the NPC's owner are one id, so the section does not \
                 tell the two permission records apart"
            );
        }
    }
}

#[test]
fn the_move_sections_store_the_mode_the_options_pick() {
    let sections = npc_recording();
    // The five move calls and the mode each stores: `osNpcMoveTo` always `Fly`
    // (`LSLSystemAPI.cs` 14434), and `osNpcMoveToTarget`'s options pick `Run` at
    // bit 4, `Walk` at bit 1 and `Fly` otherwise (14441), running the first test
    // first so an integer carrying both bits runs.
    let modes = [
        ("move-to", "Fly", false, false),
        ("move-run", "Run", true, true),
        ("move-walk", "Walk", true, false),
        ("move-fly", "Fly", false, false),
        ("move-both", "Run", true, true),
    ];
    for (name, mode, no_fly, running) in modes {
        let section = section_of(&sections, name);
        let driven = drive(&sections, name);
        assert!(
            !section.refused(),
            "the {name} section is a run, not a stop"
        );
        assert_says(name, &driven.says(), section);

        let bot = driven.bot.expect("a move section created a bot");
        let nav = ferroan_nav(&driven.frame, bot);
        assert_nav(
            name,
            section
                .nav
                .as_ref()
                .expect("a move section records its nav lines"),
            &nav,
        );
        // The mode the options picked, and the two flags `MoveToNextNavPoint`
        // (`BotManager.cs` 710-711) resolves from it, are the whole difference
        // between the five records: a wrong bit test, a wrong order or a mode the
        // door never stored answers a different line on both sides.
        assert_eq!(
            nav.modes,
            Some(vec![mode.to_owned()]),
            "the {name} section stored {mode:?} and not the mode its options pick"
        );
        assert_eq!(nav.no_fly, Some(no_fly), "the {name} section's no-fly flag");
        assert_eq!(
            nav.running,
            Some(running),
            "the {name} section's running flag"
        );
        assert_eq!(
            nav.in_flight,
            Some(true),
            "the {name} section's bot is not in flight"
        );
        assert_eq!(
            nav.index,
            Some(1),
            "the {name} section's index is not past its one node"
        );
        assert_eq!(
            nav.points,
            Some(1),
            "the {name} section's waypoint count is not one"
        );
        assert_eq!(
            nav.target,
            Some(NPC_TARGET),
            "the {name} section's target is not the node the script sent"
        );
        // The position a section reads before and after the call is the same on
        // both sides: nothing integrates the NPC's velocity here, so a move does
        // not teleport it, and the recording carries that as two identical lines.
        assert_eq!(
            section.said("before"),
            section.said("after"),
            "the {name} section's position moved across the call, and the recording \
             says it did not"
        );
    }
}

#[test]
fn the_stop_section_clears_the_list_and_leaves_the_mode() {
    let sections = npc_recording();
    let section = section_of(&sections, "stop");
    let driven = drive(&sections, "stop");
    assert!(!section.refused(), "the stop section is a run, not a stop");
    assert_says("stop", &driven.says(), section);

    let bot = driven.bot.expect("the stop section created a bot");
    let nav = ferroan_nav(&driven.frame, bot);
    let want = section
        .nav
        .as_ref()
        .expect("the stop section records its nav lines");
    assert_nav("stop", want, &nav);

    // `StopAllMovement` (`BotManager.cs` 329-343) clears nine of the record's
    // navigation fields and leaves four standing, so the section's own record
    // holds both halves and this test names each. A stop that cleared only the
    // move in flight leaves `nav` and `nav-index` standing; one that cleared the
    // mode list too answers a different `nav-modes` line.
    assert_eq!(
        want.points, None,
        "the recording's stop did not clear the waypoint list"
    );
    assert_eq!(
        nav.points, None,
        "Ferroan's stop did not clear the waypoint list"
    );
    assert_eq!(nav.index, Some(0), "Ferroan's stop did not reset the index");
    assert_eq!(
        nav.in_flight,
        Some(false),
        "Ferroan's stop left the bot in flight"
    );
    assert_eq!(
        nav.modes,
        Some(vec!["Fly".to_owned()]),
        "Ferroan's stop cleared the mode list, which the pin's does not (331-339)"
    );
    assert_eq!(
        nav.target,
        Some(NPC_TARGET),
        "Ferroan's stop cleared the node, which the pin's does not (733)"
    );
}

/// The seat rotation literal the seated check turns its root by: 90 degrees
/// about Z, the same literal the recording's `setrot` section writes and reads
/// back (`NpcSecondRotText`, `Sets/NpcMovement.cs` 371, over the `second`
/// line's `<+0,+0,+11863284p-24,+11863284p-24>`), so the expected texts below
/// are the recording's own component spellings of the same f32 and not new
/// renderings.
///
/// The decimal is the recording's own and its f32 (`0x3f3504f4`) is one ulp
/// above `f32::consts::FRAC_1_SQRT_2`'s (`0x3f3504f3`), which renders
/// `+11863283p-24` and not the recording's `+11863284p-24`: the lint's
/// "consider using the constant directly" would not reproduce the recording,
/// so the allow is this const's own and the difference is documented here
/// rather than silenced -- the shape `compress.rs`'s `dct_scale` module takes.
#[allow(clippy::approx_constant)]
const SEATED_ROOT_ROTATION: [f32; 4] = [0.0, 0.0, 0.7071068, 0.7071068];

/// The read-back script the seated check runs: the pose section's own `F` and
/// `R` renderers over one `osNpcGetRot` call, with the drawn bot key standing
/// in for the placeholder. Not a recording section — the recording stages no
/// seat — so its witness is the composed quaternion the pin's read composes
/// (`ScenePresence.cs` 1062-1073) and not a generated fixture.
const SEATED_READ_SCRIPT: &str = r#"string F(float f)
{
    if (f != f) return "nan";
    string s = "+";
    if (f < 0.0)
    {
        s = "-";
        f = -f;
    }
    else if (f == 0.0)
    {
        if (llAtan2(0.0, f) > 1.0) s = "-";
        return s + "0";
    }
    if (f - f != 0.0) return s + "inf";
    integer e = 0;
    while (f >= 2.0)
    {
        f = f / 2.0;
        e = e + 1;
    }
    while (f < 1.0)
    {
        f = f * 2.0;
        e = e - 1;
    }
    return s + (string)((integer)(f * 8388608.0)) + "p" + (string)(e - 23);
}

string R(rotation r)
{
    return "<" + F(r.x) + "," + F(r.y) + "," + F(r.z) + "," + F(r.s) + ">";
}

default
{
    state_entry()
    {
        llSay(0, "seated " + R(osNpcGetRot("__NPC_KEY__")));
    }
}
"#;

/// The seated check's seat part: the replay's own part, turned by the
/// 90-degree literal above and carrying the case's sit target.
/// `sit_active_range` stays at the blank part's 0.0, which refuses nothing and
/// bounds no distance, so the sit does not depend on where the NPC stands.
fn seated_part(owner: Uuid, sit_target: [f32; 4]) -> ObjectPart {
    let mut part = npc_part(owner);
    part.rotation = SEATED_ROOT_ROTATION;
    part.sit_target_active = true;
    part.sit_target_rotation = sit_target;
    part
}

/// A frame holding that part, built as `npc_frame` builds the replay's own.
fn seated_frame(ini: &str, owner: Uuid, sit_target: [f32; 4]) -> TerrainFrame {
    TerrainFrame::with_object_settings(
        None,
        None,
        Arc::new(vec![ObjectGroup {
            from_item_id: Uuid::nil(),
            rez_parameter: None,
            parts: vec![seated_part(owner, sit_target)],
        }]),
        None,
        crate::PhysicsScaleLimits::default(),
        true,
        true,
        String::new(),
        Config::parse(ini).expect("the region ini parses"),
    )
    .expect("the frame opens")
}

/// The seated pose read the independent review's FIX names: `osNpcGetRot` on
/// an NPC seated on a rotated root answers the pin's composed
/// `GetWorldRotation` — the seat part's world rotation **times** the
/// presence's local rotation (`ScenePresence.cs` 1062-1073) — and not the
/// local rotation alone the pose carries. The sit door writes that local
/// value (`HandleAgentSit` 3899-3911 over the `Rotation` setter at 945-950),
/// so before the fix the handler answered the identity where the pin answers
/// the root's rotation. Two cases over the same 90-degree-about-Z root,
/// because the first alone cannot see the composition's order:
///
/// - an identity sit target: the pin answers the root's own rotation, the
///   recording's own `second` text for the same literal,
///   `seated <+0,+0,+11863284p-24,+11863284p-24>`;
/// - a 180-degree-about-X sit target `<1, 0, 0, 0>`: the composition
///   `quat_mul(<0, 0, s, c>, <1, 0, 0, 0>)` is `<c, s, 0, 0>` with every
///   product taken by 0 or 1 and so exact, and the exchanged order answers
///   `<c, -s, 0, 0>` — a different text on the y component, which is what
///   makes the order observable at all.
///
/// The sit runs through [`TerrainFrame::npc_sit`], the public door Q629
/// shipped, and the read-back rides the script's own `F`/`R` text through the
/// production region start, so the composed quaternion is compared as the
/// bytes the script said and not as a unit's four floats.
#[test]
fn the_seated_pose_read_composes_the_part_world_rotation() {
    let owner = Uuid::parse_str(NPC_OWNER).expect("the NPC's owner");
    let cases = [
        (
            "identity-target",
            [0.0, 0.0, 0.0, 1.0],
            "seated <+0,+0,+11863284p-24,+11863284p-24>",
            "00000000-0000-0000-0000-000005280021",
        ),
        (
            "order-target",
            [1.0, 0.0, 0.0, 0.0],
            "seated <+11863284p-24,+11863284p-24,+0,+0>",
            "00000000-0000-0000-0000-000005280022",
        ),
    ];
    for (case, sit_target, expected, asset) in cases {
        // The pose section's own ini: the shipped stance with the threat
        // ceiling raised to High, which is what lets the High-threat call
        // through the gate.
        let ini = ini_for(&["OSFunctionThreatLevel = High".to_owned()]);
        let frame = seated_frame(&ini, owner, sit_target);
        let bot = create_the_npc(&frame, owner);
        let seated = frame
            .npc_sit(bot, Uuid::from_u128(NPC_MOVEMENT_PART))
            .expect("the frame is running")
            .blocking_wait()
            .expect("the frame answered the sit");
        assert!(seated, "{case}: the module did not run the sit");
        let source = SEATED_READ_SCRIPT.replace("__NPC_KEY__", &bot.to_string());
        let run = start_npc(&frame, asset, &source);
        let says = sink_says(&run.notes);
        assert_eq!(
            says.len(),
            1,
            "{case}: the run said {} lines, expected the one read-back",
            says.len()
        );
        assert_eq!(
            says[0].channel, 0,
            "{case}: the read-back is not on channel 0"
        );
        assert_eq!(
            String::from_utf8_lossy(&says[0].message),
            expected,
            "{case}: the seated read is not the composed quaternion the pin's \
             GetWorldRotation answers"
        );
    }
}
