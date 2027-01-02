// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

//! Q562's five `iw` agent queries against the pin's recording, one scene per
//! section and every answer compared byte for byte.
//!
//! `fixtures/script-oracle/agent-queries.txt` is written by
//! `tools/script-oracle` (`Sets/AgentQueries.cs`) from the pinned C# engine at
//! Pin10 `7dbaf74dd6`, and holds four sections — `present`, `bot`, `sitting` and
//! `scopes` — each the run of one LSL script over one scene. The four are four
//! scenes and not one because each asks something the previous scene cannot
//! hold: `present` is the resident and the script's own prim with every other
//! key absent, `bot` adds a real bot made the way the pin makes one, `sitting`
//! holds a two-part linkset with an avatar on its child, and `scopes` holds
//! three parcels and the six presences the three scopes and the box filter
//! separate. The replay rebuilds each of the four from the recording's own
//! fixed ids and runs that section's script beside it.
//!
//! The order the lists answer is the one order both sides can pin. The pin walks
//! `World.GetScenePresences()` (`LSLSystemAPI.cs` 11718), which is `Scene.cs`
//! 5778-5782 into `SceneGraph.cs` 963-988's `GetScenePresences`: the list it hands
//! back is cached at 975 from `m_scenePresenceMap.Values` (70) and dropped on
//! every add (743-745) and every remove (777-780), so a section that removes
//! nothing re-enumerates a plain `Dictionary<UUID, ScenePresence>` in insertion
//! order. Ferroan's presence map carries no arrival sequence and its handler
//! walks the keys sorted by agent id, so the two agree only where the pin seated
//! its presences in that order — which is the choice `agentinfo.txt` records and
//! for the same reason, and `docs/found/Q562.md` and `docs/found/Q483.md` hold
//! the divergence a live region with out-of-order arrivals would show. The tool
//! seats the resident before the bot for exactly this reason, the bot's key
//! being the higher of the two.
//!
//! The height a presence stands at is the one fact the two rigs hold differently
//! and the recording does not compare on. The tool assigns every avatar a
//! position outright and requires it back (`Sets/AgentQueries.cs` 527-544), so
//! the resident, the bot and the six scope presences all stand at the z their
//! constant names, 30. Ferroan steps physics every tick and a grounded presence
//! holding an actor is snapped down to the terrain plus `AVATAR_SIZE_Z`, which is
//! 2.1, so a box that turned on z would record that gap and not a property of
//! the pin's `InRange`. Every box corner in the set therefore carries 0.0 on z,
//! which the pin's own `InRange` (`LSLSystemAPI.cs` 11721-11722) reads as "any
//! value on this axis": the boxes separate by x and y alone and neither rig's
//! height enters an answer. `docs/found/Q562.md` holds the measurement, the
//! survey of doors that could have held a height instead, and the coverage the
//! fixture change costs.
//!
//! The appearance is the one thing the two sides reach by different routes and
//! still answer alike. `present`'s resident carries the five visual parameters
//! the tool sets (`{11, 22, 33, 44, 55}`, every one distinct and none a default,
//! so a read of the wrong index, of the wrong avatar, of the count instead of an
//! element or of nothing answers different text), and Ferroan hands it the same
//! five through the viewer's look. The bot and the sitter carry what the pin's
//! own appearance ladder gives them: `BotManager.CreateBotIn` reaches
//! `new AvatarAppearance()` at 526 because the harness's owner is no presence
//! (510-511) and no avatar service is registered (518-524), and the seated
//! avatar's appearance is the one `GenerateAgentData` builds — both the 218-byte
//! `SetDefaultParams` array (`AvatarAppearance.cs` 352-355) whose first byte is
//! 33, which the recording measures at `bot_appearance_count` and
//! `bot_appearance_first`. Ferroan's `NpcCreate` carries those bytes through
//! `avatar.npc.look` unchanged, so the replay hands the query the appearance the
//! pin's presence holds. What Ferroan's **production** bot door stores instead is
//! empty (`crate::bot`'s `empty_appearance`, `docs/found/Q631.md`), which is
//! another row's divergence and not this recording's.
//!
//! The linkset is two parts in one group, root first, and the script runs in the
//! root: the tool links them the way the pin's own test does
//! (`SceneObjectLinkingTests.cs` 81-87) because the scene's other door goes
//! through a permissions module the harness does not register. The sitter sits
//! on the child, so `iwAvatarOnLink` answers the zero key for the root, for
//! `LINK_THIS` and for every link number past the part count, and the sitter's
//! key for the set, the others, the children and link 2 — the whole of
//! `iwAvatarOnLink` in `LSLSystemAPI.cs` (5080-5089) read over the whole of
//! `GetLinkParts` (7050-7080).
//!
//! The parcels are the same three bands `test_three_bands` builds and the pin's
//! `AgentQueriesLandChannel` bands: west below metre x 100, middle to 199, east
//! to the edge, the west and the middle sharing one owner so the PARCEL and
//! PARCEL_OWNER scopes answer two different lists from one rig. The six
//! presences are the three the bands separate plus the three every scope
//! filters: a child agent, a viewer UI god and an NPC. `IsDeleted` (11697) and
//! `IsInTransit` (11727) have no case on either side and no Ferroan source;
//! `docs/found/Q562.md` records both.
//!
//! `agent-queries-<section>.lsl` is the script each section is the recording of
//! and `agent-queries-cases.txt` the name, section and expression of every case,
//! all five from the tool's one case list. Each section's `script` line is the
//! hash of that section's whole file, so the parse below ties every said line to
//! the script that said it and needs no split rule of its own;
//! `agent-queries.sha256` covers the recording.

use super::*;
use ferroan_scripting::{RegionNote, SceneArgs};

/// The pin the recording is of (REFERENCES.md, `OpenSim-Tranquillity`).
const AGENT_QUERIES_PIN: &str = "7dbaf74dd6d4c520d31875b7e37a31fade29323a";

/// The longest the replay waits for the frame's say note. The start answer
/// itself is the region start's own wait; the note rides the same channel.
const AGENT_QUERIES_WAIT: Duration = Duration::from_secs(30);

/// The frames the replay lets run before the script starts: the inbound updates
/// land, the ground snap runs and the sit request reaches the seat. Ten is what
/// `agentinfo.txt`'s replay waits and several times what the landing needs.
const AGENT_QUERIES_SETTLE_FRAMES: u64 = 10;

// The keys the replay seats, in the order the tool adds them. The four
// `0562010x` ids are the parcels' global ids and owners. Three more keys the
// tool pins live only in the four scripts and not here: the absent avatar
// `05620002`, which no scene places, and the two groups `05620004` and
// `05620005`, which `iwActiveGroup` is asked about and which no presence holds.
const RESIDENT: u128 = 0x0562_0001;
const BOT: u128 = 0x0562_0003;
const PRIM: u128 = 0x0562_0006;
const SEAT: u128 = 0x0562_0007;
const SITTER: u128 = 0x0562_0009;
const WEST_AVATAR: u128 = 0x0562_000a;
const MIDDLE_AVATAR: u128 = 0x0562_000b;
const EAST_AVATAR: u128 = 0x0562_000c;
const GOD_AVATAR: u128 = 0x0562_000d;
const NPC_AVATAR: u128 = 0x0562_000e;
const CHILD_AVATAR: u128 = 0x0562_000f;
const WEST_GLOBAL: u128 = 0x0562_0101;
const MIDDLE_GLOBAL: u128 = 0x0562_0102;
const EAST_GLOBAL: u128 = 0x0562_0103;
const WEST_OWNER: u128 = 0x0562_0104;
const EAST_OWNER: u128 = 0x0562_0105;

/// The recording's script part, its owner and the item the replay rezzes into.
/// The pin's own item id is drawn by `RezScriptInto` and the recording carries
/// none, so this one is the row's block's. The sitting section's script part is
/// the linkset's root and no other part, which is what makes `LINK_THIS` answer
/// the zero key there.
const SCRIPT_PART: u128 = PRIM;
const SCRIPT_ITEM: u128 = 0x0562_00e0;
const SCRIPT_OWNER: u128 = 0x2222;

/// The positions the tool seats its presences and its prims at. The bands are
/// the parcel map's four-metre cells: the west is below x=100, the middle to
/// x=199 and the east beyond, so the script part at 12.5 stands on the west and
/// the east presence at 220 stands on the east.
const PRIM_AT: [f32; 3] = [12.5, 40.0, 23.0];
const RESIDENT_AT: [f32; 3] = [64.0, 64.0, 30.0];
const BOT_AT: [f32; 3] = [100.0, 100.0, 30.0];
const SEAT_AT: [f32; 3] = [80.0, 80.0, 23.0];
const SITTER_AT: [f32; 3] = [80.0, 80.0, 28.0];
const WEST_AT: [f32; 3] = [40.0, 40.0, 30.0];
const MIDDLE_AT: [f32; 3] = [150.0, 150.0, 30.0];
const EAST_AT: [f32; 3] = [220.0, 220.0, 30.0];
const GOD_AT: [f32; 3] = [44.0, 44.0, 30.0];
const NPC_AT: [f32; 3] = [48.0, 48.0, 30.0];
const CHILD_AT: [f32; 3] = [30.0, 30.0, 30.0];

/// The resident's five visual parameters, and the height every look in the four
/// scenes carries. No recorded case reads a height, so the one is Q483's
/// standing height and the recording does not turn on it.
const RESIDENT_VISUAL: [u8; 5] = [11, 22, 33, 44, 55];
const LOOK_HEIGHT: f32 = 2.25;

/// The two names the recorded details answers carry, and the prim's.
const RESIDENT_FIRST: &str = "Q Fifty";
const RESIDENT_LAST: &str = "SixtyTwo";
const BOT_FIRST: &str = "Test";
const BOT_LAST: &str = "Bot";
const PRIM_NAME: &str = "AgentQueriesPrim";
const SEAT_NAME: &str = "AgentQueriesSeat";

/// The four section scripts, named as the recording names them. A section the
/// recording holds and this list does not is a parse failure and not a skip.
const SECTION_SOURCES: &[(&str, &str)] = &[
    (
        "present",
        include_str!("../../../../../fixtures/script-oracle/agent-queries-present.lsl"),
    ),
    (
        "bot",
        include_str!("../../../../../fixtures/script-oracle/agent-queries-bot.lsl"),
    ),
    (
        "sitting",
        include_str!("../../../../../fixtures/script-oracle/agent-queries-sitting.lsl"),
    ),
    (
        "scopes",
        include_str!("../../../../../fixtures/script-oracle/agent-queries-scopes.lsl"),
    ),
];

/// One section of the recording: the name, the script that said the lines, the
/// cases its lines belong to, the lines themselves and the queue count.
struct AgentQueriesSection {
    name: String,
    script: &'static str,
    cases: Vec<(String, String)>,
    says: Vec<Vec<u8>>,
    queue: Option<usize>,
}

/// The whole recording, its four sections in the order the tool ran them.
struct AgentQueriesRecording {
    sections: Vec<AgentQueriesSection>,
}

impl AgentQueriesRecording {
    /// One section by the name the tool gives it.
    fn section(&self, name: &str) -> &AgentQueriesSection {
        self.sections
            .iter()
            .find(|section| section.name == name)
            .unwrap_or_else(|| panic!("the recording holds no {name} section"))
    }
}

/// The last section opened, which is the one a `said` or a `queue` line belongs
/// to. A line before the first `section` is a recording the parse cannot place.
fn current_section(sections: &mut [AgentQueriesSection]) -> &mut AgentQueriesSection {
    sections
        .last_mut()
        .expect("a line arrived before the first section line")
}

/// The recording and its four inputs, tied together by the digest, the per
/// section script hashes and the case list.
fn agent_queries_recording() -> AgentQueriesRecording {
    let text = include_str!("../../../../../fixtures/script-oracle/agent-queries.txt");
    let digest = include_str!("../../../../../fixtures/script-oracle/agent-queries.sha256");
    assert_eq!(
        agent_queries_sha256(text.as_bytes()),
        digest.trim(),
        "the digest does not cover the recording"
    );

    // `name<TAB>section<TAB>expr`, one line per case, in the order the tool ran
    // them: the middle field is what binds a case to the section's lines.
    let cases_text = include_str!("../../../../../fixtures/script-oracle/agent-queries-cases.txt");
    let mut cases: Vec<(String, String, String)> = Vec::new();
    for line in cases_text.lines() {
        let (name, rest) = line
            .split_once('\t')
            .unwrap_or_else(|| panic!("a case line has no tab: {line}"));
        let (section, expr) = rest
            .split_once('\t')
            .unwrap_or_else(|| panic!("a case line has no section tab: {line}"));
        cases.push((name.to_owned(), section.to_owned(), expr.to_owned()));
    }
    assert!(!cases.is_empty(), "the case list is empty");

    let mut sections: Vec<AgentQueriesSection> = Vec::new();
    for line in text.lines() {
        let mut words = line.split(' ');
        match words.next() {
            Some("pin") => {
                assert_eq!(
                    words.next(),
                    Some(AGENT_QUERIES_PIN),
                    "agent-queries.txt is not the recording at the pin"
                );
                assert!(words.next().is_none(), "a pin line has extra words");
            }
            Some("section") => {
                let name = words
                    .next()
                    .unwrap_or_else(|| panic!("a section line has no name"));
                assert!(words.next().is_none(), "a section line has extra words");
                let source = SECTION_SOURCES
                    .iter()
                    .find(|(known, _)| *known == name)
                    .unwrap_or_else(|| panic!("the recording holds a {name} section and the replay holds no script for it"));
                sections.push(AgentQueriesSection {
                    name: name.to_owned(),
                    script: source.1,
                    cases: Vec::new(),
                    says: Vec::new(),
                    queue: None,
                });
            }
            Some("engine") => {
                assert_eq!(
                    words.next(),
                    Some("InWorldz.Phlox"),
                    "agent-queries.txt was not recorded on the pinned Phlox engine"
                );
                assert!(words.next().is_none(), "an engine line has extra words");
            }
            Some("script") => {
                let hash = words
                    .next()
                    .unwrap_or_else(|| panic!("a script line has no hash"));
                let section = current_section(&mut sections);
                assert_eq!(
                    hash,
                    agent_queries_sha256(section.script.as_bytes()),
                    "the {} section is not the recording of its own script",
                    section.name
                );
                assert!(words.next().is_none(), "a script line has extra words");
            }
            Some("said") => {
                let channel: i32 = words
                    .next()
                    .expect("a said line has no channel")
                    .parse()
                    .expect("the said channel is a number");
                let bytes = hex_decode(words.next().expect("a said line has no hex"));
                assert!(words.next().is_none(), "a said line has extra words");
                assert_eq!(channel, 0, "the recording holds a say on channel {channel}");
                current_section(&mut sections).says.push(bytes);
            }
            Some("queue") => {
                let count: usize = words
                    .next()
                    .expect("a queue line has no count")
                    .parse()
                    .expect("the queue count is a number");
                assert!(words.next().is_none(), "a queue line has extra words");
                current_section(&mut sections).queue = Some(count);
            }
            _ => panic!("unknown line in agent-queries.txt: {line}"),
        }
    }

    assert_eq!(
        sections.len(),
        SECTION_SOURCES.len(),
        "the recording holds {} sections and the replay holds {} scripts",
        sections.len(),
        SECTION_SOURCES.len()
    );
    let names: Vec<&str> = sections.iter().map(|s| s.name.as_str()).collect();
    assert_eq!(
        names,
        ["present", "bot", "sitting", "scopes"],
        "the recording's sections are not the four the tool runs"
    );
    let known: Vec<&str> = names.clone();
    for (name, section, _) in &cases {
        assert!(
            known.contains(&section.as_str()),
            "the case {name} names the section {section}, which the recording does not hold"
        );
    }
    for section in &mut sections {
        let name = section.name.clone();
        section.cases = cases
            .iter()
            .filter(|(_, belongs, _)| **belongs == name)
            .map(|(case, _, expr)| (case.clone(), expr.clone()))
            .collect();
    }
    for section in &sections {
        assert!(
            !section.cases.is_empty(),
            "the {} section holds no case",
            section.name
        );
        assert_eq!(
            section.says.len(),
            section.cases.len(),
            "the {} section recorded {} says for {} cases",
            section.name,
            section.says.len(),
            section.cases.len()
        );
        assert_eq!(
            section.queue,
            Some(0),
            "the {} section left events in the queue",
            section.name
        );
    }
    AgentQueriesRecording { sections }
}

/// One presence seated as the tool seats it: logged in at `at`, then arrived,
/// which samples the pose and gives the presence the physics actor the pin's
/// harness login leaves it.
fn seat(frame: &TerrainFrame, agent: Uuid, at: [f32; 3]) {
    let pose = pose_at(at);
    login(frame, agent, pose);
    frame
        .arrive(agent, pose, EAST)
        .unwrap()
        .blocking_wait()
        .unwrap();
}

/// One presence's viewer link, as the shared `attach` helper builds it and with
/// the look and the god flag this row's recording names. The god flag is the one
/// every scope filters on (11727) and the only one of the three it can read.
fn attach_look(frame: &TerrainFrame, agent: Uuid, look: Arc<AvatarLook>, god: bool) {
    let feed = frame.new_feed();
    let seeds = Arc::new(AtomicBool::new(false));
    let link = ViewerLink {
        feed: Arc::clone(&feed),
        seeds_sent: Arc::clone(&seeds),
        circuit_open: Arc::new(AtomicBool::new(true)),
        look,
        teleport_flags: Arc::new(AtomicU32::new(1 << 7)),
        rights: DeleteRights::default(),
        god: if god {
            crate::GodController::new(crate::god_mode::GOD_LEVEL, false, true)
        } else {
            crate::GodController::default()
        },
    };
    frame.attach(agent, link).unwrap().blocking_wait().unwrap();
}

/// One presence's look with the visual parameters the section names, as the
/// tool's `GenerateAgentData` gives it with those parameters set.
fn look_of_params(first: &str, last: &str, visual: &[u8]) -> Arc<AvatarLook> {
    Arc::new(AvatarLook {
        outfit: Default::default(),
        first_name: first.to_owned(),
        last_name: last.to_owned(),
        title: String::new(),
        visual_params: visual.to_vec(),
        texture: vec![4, 5],
        height: LOOK_HEIGHT,
        hover: 0.0,
    })
}

/// The appearance the pin's bot and the pin's seated avatar both carry: the
/// 218-byte default `AvatarAppearance.SetDefaultParams()` builds
/// (`AvatarAppearance.cs` 352-355), which `ferroan_types::DEFAULT_VISUAL_PARAMS`
/// holds byte for byte. The create door takes it as the NPC's look and the
/// presence answers `iwGetAppearanceParam` from it, so the recording's 218 and
/// 33 are the same array and not a coincidence of two defaults.
fn default_appearance() -> crate::npc::NpcAppearance {
    crate::npc::NpcAppearance {
        outfit: Default::default(),
        visual_params: ferroan_types::DEFAULT_VISUAL_PARAMS.to_vec(),
        texture: Vec::new(),
        height: LOOK_HEIGHT,
        hover: 0.0,
    }
}

/// One NPC under the key the tool pins, created the way the pin creates one:
/// `NPCModule.CreateNPC` (`NPCModule.cs` 158-160), the ten-argument overload
/// `BotManager.CreateBotIn` reaches for the bot and the one the scopes section's
/// NPC stands in for. The answer is the pinned key or a refusal, and a refusal
/// fails the section rather than record a scene the tool did not build.
fn create_pinned_npc(frame: &TerrainFrame, agent: u128, first: &str, last: &str, at: [f32; 3]) {
    let created = frame
        .create_npc(crate::npc::NpcCreate {
            agent_id: Some(Uuid::from_u128(agent)),
            first_name: first.to_owned(),
            last_name: last.to_owned(),
            position: at,
            owner: Uuid::from_u128(SCRIPT_OWNER),
            sense_as_agent: true,
            group_title: String::new(),
            group_id: Uuid::nil(),
            appearance: default_appearance(),
        })
        .unwrap()
        .blocking_wait()
        .unwrap();
    assert_eq!(
        created,
        Some(Uuid::from_u128(agent)),
        "the frame created no NPC under the pinned key {agent:x}"
    );
}

/// The recording's script part: the blank part the tool's harness adds at `at`
/// under its own name, holding one running LSL item — the item the region start
/// rezzes into and the part whose root position the two parcel scopes read the
/// land under.
fn script_part(at: [f32; 3], name: &str) -> ObjectPart {
    let mut part = crate::xml::blank_part();
    part.uuid = Uuid::from_u128(SCRIPT_PART);
    part.name = name.to_owned();
    part.owner_id = Uuid::from_u128(SCRIPT_OWNER);
    part.group_position = at;
    let mut row = crate::xml::blank_item(1);
    row.item_id = Uuid::from_u128(SCRIPT_ITEM);
    row.inv_type = INV_TYPE_LSL;
    row.running = true;
    part.items.push(row);
    part
}

/// A part with no script in it, as the tool's harness adds one.
fn plain_part(uuid: u128, name: &str, at: [f32; 3]) -> ObjectPart {
    let mut part = crate::xml::blank_part();
    part.uuid = Uuid::from_u128(uuid);
    part.name = name.to_owned();
    part.owner_id = Uuid::from_u128(SCRIPT_OWNER);
    part.group_position = at;
    part
}

/// The frame every section runs on: no heightmap, the groups the section names,
/// the parcels only the scopes section has, and `collidable_prims` off as
/// `agentinfo.txt`'s frame has it — the choice
/// `crates/ferroan-scene/src/frame/tests/identity_getters_replay.rs` 381-395
/// records for the same reason. Off places no body at all for a part, because
/// `actor_clamps_scale` refuses every one
/// (`crates/ferroan-scene/src/stored_scene.rs` 467-469), so the sit route reads
/// the seat as the pin's scene reads it: an actorless part, the `return false`
/// at `ScenePresence.cs` 3686-3690 and the avatar seated at the height
/// fallback at 3516. On, a body would take the sit and move the seated avatar
/// off the position the box cases read.
fn agent_queries_frame(
    parcels: Option<crate::parcels::ParcelMap>,
    groups: Vec<ObjectGroup>,
) -> TerrainFrame {
    TerrainFrame::with_object_settings(
        None,
        parcels,
        Arc::new(groups),
        None,
        crate::stored_scene::PhysicsScaleLimits::default(),
        false,
        true,
        String::new(),
        super::super::default_jolt_config().unwrap(),
    )
    .expect("the frame starts")
}

fn one_group(parts: Vec<ObjectPart>) -> Vec<ObjectGroup> {
    vec![ObjectGroup {
        from_item_id: Uuid::nil(),
        rez_parameter: None,
        parts,
    }]
}

/// `present`: the resident and the script's own prim, and nothing else. Every
/// key the script names but the resident's and the prim's is absent from a scene
/// the run asserts is empty of them, which is what the absent, malformed and
/// zero-key cases answer.
fn present_frame() -> TerrainFrame {
    let frame = agent_queries_frame(None, one_group(vec![script_part(PRIM_AT, PRIM_NAME)]));
    seat(&frame, Uuid::from_u128(RESIDENT), RESIDENT_AT);
    attach_look(
        &frame,
        Uuid::from_u128(RESIDENT),
        look_of_params(RESIDENT_FIRST, RESIDENT_LAST, &RESIDENT_VISUAL),
        false,
    );
    frame
}

/// `bot`: the resident seated first and then the bot, because the pin's presence
/// dictionary walks in insertion order and the bot's key is the higher of the
/// two. The resident carries the same five parameters as in `present` and the
/// bot carries the pin's 218-byte default through the create door.
fn bot_frame() -> TerrainFrame {
    let frame = agent_queries_frame(None, one_group(vec![script_part(PRIM_AT, PRIM_NAME)]));
    seat(&frame, Uuid::from_u128(RESIDENT), RESIDENT_AT);
    attach_look(
        &frame,
        Uuid::from_u128(RESIDENT),
        look_of_params(RESIDENT_FIRST, RESIDENT_LAST, &RESIDENT_VISUAL),
        false,
    );
    create_pinned_npc(&frame, BOT, BOT_FIRST, BOT_LAST, BOT_AT);
    frame
}

/// `sitting`: the two-part linkset with the script in its root and an avatar on
/// its child. Both parts stand at the seat's position, as the tool puts them, and
/// the sitter stands above them.
fn sitting_frame() -> TerrainFrame {
    let mut root = script_part(SEAT_AT, PRIM_NAME);
    root.link_num = 1;
    let mut seat_part = plain_part(SEAT, SEAT_NAME, SEAT_AT);
    seat_part.link_num = 2;
    let frame = agent_queries_frame(None, one_group(vec![root, seat_part]));
    seat(&frame, Uuid::from_u128(SITTER), SITTER_AT);
    attach_look(
        &frame,
        Uuid::from_u128(SITTER),
        look_of_params(
            RESIDENT_FIRST,
            "Seated",
            ferroan_types::DEFAULT_VISUAL_PARAMS,
        ),
        false,
    );
    frame
        .sit_request(
            Uuid::from_u128(SITTER),
            Uuid::from_u128(SEAT),
            [0.0, 0.0, 0.0],
        )
        .unwrap();
    frame
}

/// `scopes`: the three parcels, the script's prim on the west and the six
/// presences in the order the tool seats them, which ascends with their ids — the
/// three the bands separate, then the god, the NPC and the child. The order
/// carries no weight in Ferroan's answer, whose handler walks its presence keys
/// sorted by agent id, and the replay keeps it anyway so the two rigs hold the
/// scene in one order rather than in two that happen to agree. The child's flag
/// and the NPC's presence type are the two the scope filters read and the frame
/// has no viewer route for, so the child rides the inbound the frame's own door
/// offers and the NPC rides the create the pin's bot manager reaches.
fn scopes_frame() -> TerrainFrame {
    let frame = agent_queries_frame(
        Some(crate::parcels::ParcelMap::test_three_bands([
            (Uuid::from_u128(WEST_GLOBAL), Uuid::from_u128(WEST_OWNER)),
            (Uuid::from_u128(MIDDLE_GLOBAL), Uuid::from_u128(WEST_OWNER)),
            (Uuid::from_u128(EAST_GLOBAL), Uuid::from_u128(EAST_OWNER)),
        ])),
        one_group(vec![script_part(PRIM_AT, PRIM_NAME)]),
    );
    seat(&frame, Uuid::from_u128(WEST_AVATAR), WEST_AT);
    seat(&frame, Uuid::from_u128(MIDDLE_AVATAR), MIDDLE_AT);
    seat(&frame, Uuid::from_u128(EAST_AVATAR), EAST_AT);
    seat(&frame, Uuid::from_u128(GOD_AVATAR), GOD_AT);
    attach_look(
        &frame,
        Uuid::from_u128(GOD_AVATAR),
        look_of_params(RESIDENT_FIRST, "God", &RESIDENT_VISUAL),
        true,
    );
    create_pinned_npc(&frame, NPC_AVATAR, RESIDENT_FIRST, "Npc", NPC_AT);
    seat(&frame, Uuid::from_u128(CHILD_AVATAR), CHILD_AT);
    frame
        .set_child(Uuid::from_u128(CHILD_AVATAR), true)
        .unwrap();
    frame
}

/// The section's script started in the frame, and the two places its says arrive:
/// the start answer's own list and the frame's sink. The recording says every
/// case on channel 0 and the parse has already asserted it, so both lists are
/// compared against the same lines.
fn start_agent_queries_script(frame: &TerrainFrame, source: &str) -> (Vec<HostSay>, Vec<HostSay>) {
    let item = RegionScriptItem {
        item_id: Uuid::from_u128(SCRIPT_ITEM),
        part_id: Uuid::from_u128(SCRIPT_PART),
        asset_id: Uuid::nil(),
    };
    let (tx, rx) = mpsc::channel();
    let sink: RegionSink = Box::new(move |note| {
        let _ = tx.send(note);
    });
    let outcome = frame
        .start_region_script(item, source.as_bytes(), true, sink, shipped_layout())
        .unwrap()
        .blocking_wait()
        .unwrap();
    let says = match outcome {
        RegionScriptOutcome::Started {
            says,
            ran_state_entry,
            finished,
            ..
        } => {
            assert!(ran_state_entry, "state_entry did not run");
            assert!(finished, "the region start did not finish");
            says
        }
        other => panic!("the recording did not start: {other:?}"),
    };
    let notes = match rx.recv_timeout(AGENT_QUERIES_WAIT) {
        Ok(RegionNote::Says(says)) => says,
        Ok(other) => panic!("the sink got {other:?}"),
        Err(error) => panic!("no say note arrived: {error}"),
    };
    (says, notes)
}

/// Every case's line against the recording's, in the order both hold them.
fn assert_says(what: &str, cases: &[(String, String)], got: &[HostSay], recorded: &[Vec<u8>]) {
    assert_eq!(
        got.len(),
        recorded.len(),
        "the {what} section said {} lines, the pin recorded {}",
        got.len(),
        recorded.len()
    );
    assert_eq!(
        got.len(),
        cases.len(),
        "the {what} section has {} lines and {} cases",
        got.len(),
        cases.len()
    );
    for (((name, expr), say), want) in cases.iter().zip(got).zip(recorded) {
        assert_eq!(say.channel, 0, "the case {name} did not say on channel 0");
        assert_eq!(
            &say.message, want,
            "case {name} (`{expr}`): the recording and the frame disagree"
        );
    }
}

/// Four scenes, four scripts, four sets of lines: each section runs on the frame
/// that holds what the tool held and none of them shares a scene with another,
/// so a section that answers a wrong value fails on its own name and not on a
/// list another section built.
#[test]
fn the_agent_queries_match_the_phlox_recording() {
    let recording = agent_queries_recording();

    let present = recording.section("present");
    {
        let frame = present_frame();
        wait_frames(&frame, AGENT_QUERIES_SETTLE_FRAMES);
        let (says, notes) = start_agent_queries_script(&frame, present.script);
        assert_says("present", &present.cases, &says, &present.says);
        assert_says("present sink", &present.cases, &notes, &present.says);
    }

    let bot = recording.section("bot");
    {
        let frame = bot_frame();
        wait_frames(&frame, AGENT_QUERIES_SETTLE_FRAMES);
        let (says, notes) = start_agent_queries_script(&frame, bot.script);
        assert_says("bot", &bot.cases, &says, &bot.says);
        assert_says("bot sink", &bot.cases, &notes, &bot.says);
    }

    let sitting = recording.section("sitting");
    {
        let frame = sitting_frame();
        wait_frames(&frame, AGENT_QUERIES_SETTLE_FRAMES);
        let (says, notes) = start_agent_queries_script(&frame, sitting.script);
        assert_says("sitting", &sitting.cases, &says, &sitting.says);
        assert_says("sitting sink", &sitting.cases, &notes, &sitting.says);
    }

    let scopes = recording.section("scopes");
    {
        let frame = scopes_frame();
        wait_frames(&frame, AGENT_QUERIES_SETTLE_FRAMES);
        let (says, notes) = start_agent_queries_script(&frame, scopes.script);
        assert_says("scopes", &scopes.cases, &says, &scopes.says);
        assert_says("scopes sink", &scopes.cases, &notes, &scopes.says);
    }
}

/// The bound tests' four presences' id base, distinct from every recorded id
/// above, and the four positions they stand at. The positions keep the four
/// apart the way a region's presences are; no filter the region-scope walk runs
/// reads one.
const AGENT_QUERIES_BOUND_BASE: u128 = 0x0562_0200;
const BOUND_AT: [[f32; 3]; 4] = [RESIDENT_AT, WEST_AT, MIDDLE_AT, EAST_AT];

/// The four presences the two bound tests seat, the parameter counts each is
/// sent against, and the two totals those products reach. Four presences over
/// 5,000 converted details are 20,000 answers, and the encoder's charge passes
/// `script.scene-list-bytes`' 1,048,576 at the 12,788th of them — inside the
/// third agent's batch, so the two batches before it are already accumulated in
/// the walk's counters when the refusal fires. Four over 2,500 are 10,000
/// answers at 820,000, under the budget by 228,576.
const BOUND_PRESENCES: usize = BOUND_AT.len();
const BOUND_OVER_DETAILS: usize = 5_000;
const BOUND_UNDER_DETAILS: usize = 2_500;

/// The details parameter list the two bound tests send: every other element a
/// code whose answer is the agent's own 36-byte dashed key text
/// (`DETAIL_OWNER`), every other a code whose answer is the pose vector and
/// carries no bytes (`DETAIL_POS`). Both of the walk's accumulators therefore
/// grow as it goes, and the refusal lands where the two together cross the
/// budget — the 12,788th answer — rather than where the element count alone
/// would, the 16,385th.
fn bound_details(count: usize) -> Vec<ListValue> {
    (0..count)
        .map(|index| {
            if index % 2 == 0 {
                ListValue::Int(Scene::DETAIL_OWNER)
            } else {
                ListValue::Int(Scene::DETAIL_POS)
            }
        })
        .collect()
}

/// The frame the two bound tests run on: no parts and no parcels, and four
/// seated presences. The region scope reads no land and the zero corners make
/// the box inert, so the walk's only work is the details leg and the presence
/// filters a seated, non-child, non-god presence passes.
fn bound_frame() -> TerrainFrame {
    let frame = agent_queries_frame(None, Vec::new());
    for (index, at) in BOUND_AT.iter().enumerate() {
        seat(
            &frame,
            Uuid::from_u128(AGENT_QUERIES_BOUND_BASE + index as u128),
            *at,
        );
    }
    frame
}

/// One `iwGetAgentList` on the frame's request channel — the bridge's own
/// shape — and the answer the frame's loop gave, as the position and
/// prim-params replays' helpers do. The call bypasses the bridge's encoder, so
/// the charge this walk runs is the only one in the path. The two corners are
/// parameters because the box test below names one of them; the zero pair the
/// bound tests send leaves the box inert, as 11723 makes it.
fn agent_list_call(
    frame: &TerrainFrame,
    details: Vec<ListValue>,
    min_corner: [f32; 3],
    max_corner: [f32; 3],
) -> SceneAnswer {
    let (tx, rx) = mpsc::channel();
    frame
        .request(Request::ScriptScene {
            call: SceneCall {
                func: SCENE_GET_AGENT_LIST_IW,
                session: SessionId::Item(Uuid::nil()),
                owner: SceneOwner::Part(Uuid::nil()),
                item: None,
                args: SceneArgs {
                    ints: vec![Scene::AGENT_LIST_REGION],
                    vectors: vec![min_corner, max_corner],
                    lists: vec![details],
                    ..SceneArgs::default()
                },
            },
            reply: tx,
        })
        .expect("the frame is running");
    rx.recv_timeout(AGENT_QUERIES_WAIT)
        .expect("the frame did not answer")
}

/// The same call with the box inert, which is what the two bound tests send.
fn bound_agent_list(frame: &TerrainFrame, details: Vec<ListValue>) -> SceneAnswer {
    agent_list_call(frame, details, [0.0; 3], [0.0; 3])
}

/// The per-agent charge over `script.scene-list-bytes`, driven past the budget
/// on the frame rather than from a recording: the widest scene the harness holds
/// is the recording's six presences, whose details answer is orders of magnitude
/// under the budget, so no captured case reaches this arm and a walk that never
/// charged, charged nothing of the batch it had just appended, or charged each
/// agent's batch against a fresh zero would answer the whole list here and pass
/// every recorded case.
///
/// The refusal's readout is part of the witness, as the prim-params getter
/// walk's is: the charge that stops the walk reports on `script.scene-list-bytes`
/// itself and the `Failed` arm adds no second readout, so one over-budget call
/// leaves one report. The counter is process-global, so this test and the
/// control below take the crate's limits lock in turn with the prim-params tests
/// that also drive a refusing walk.
#[test]
fn the_agent_list_answer_refuses_past_the_list_budget() {
    let frame = bound_frame();
    let _lock = crate::parcels::limits_lock();
    let before = refuse_count(
        &ferroan_diag::metrics(),
        ferroan_diag::SCRIPT_SCENE_LIST_BYTES,
    );
    let answer = bound_agent_list(&frame, bound_details(BOUND_OVER_DETAILS));
    assert_eq!(
        answer,
        SceneAnswer::Failed("scene list answer is past its budget".into()),
        "the over-budget agent list is not the encoder's refusal"
    );
    assert_eq!(
        refuse_count(
            &ferroan_diag::metrics(),
            ferroan_diag::SCRIPT_SCENE_LIST_BYTES
        ) - before,
        1,
        "the over-budget agent list did not report the refusal on its id"
    );
}

/// The refusal's control: the same walk one detail-short of the budget answers
/// in full — four presences over 2,500 converted details, 10,000 answers at
/// 820,000 of the 1,048,576 — and reports nothing on the id. A charge that
/// refused everything, or a walk that stopped at the first agent whose batch
/// crossed, fails this beside the test above.
#[test]
fn the_agent_list_answer_answers_under_the_list_budget() {
    let frame = bound_frame();
    let _lock = crate::parcels::limits_lock();
    let before = refuse_count(
        &ferroan_diag::metrics(),
        ferroan_diag::SCRIPT_SCENE_LIST_BYTES,
    );
    let answer = bound_agent_list(&frame, bound_details(BOUND_UNDER_DETAILS));
    let items = match &answer {
        SceneAnswer::Value(SceneValue::List(items)) => items,
        other => panic!("the under-budget agent list did not answer: {other:?}"),
    };
    assert_eq!(
        items.len(),
        BOUND_PRESENCES * BOUND_UNDER_DETAILS,
        "the under-budget agent list is not the whole product"
    );
    assert!(
        items
            .iter()
            .all(|item| matches!(item, ListValue::Text(_) | ListValue::Vector(_))),
        "the under-budget agent list holds something the details leg does not build"
    );
    assert_eq!(
        refuse_count(
            &ferroan_diag::metrics(),
            ferroan_diag::SCRIPT_SCENE_LIST_BYTES
        ) - before,
        0,
        "the under-budget agent list reported a refusal on the id"
    );
}

/// The box test's one presence's id base, beside the recorded ids above and the
/// bound tests' four.
const AGENT_QUERIES_BOX_BASE: u128 = 0x0562_0300;

/// The frame the box test runs on: one seated presence at `WEST_AT` and nothing
/// else, so an answer's length is the box's verdict on that presence and not on
/// a scene the test would have to describe alongside it.
fn box_frame() -> TerrainFrame {
    let frame = agent_queries_frame(None, Vec::new());
    seat(&frame, Uuid::from_u128(AGENT_QUERIES_BOX_BASE), WEST_AT);
    frame
}

/// `InRange`'s NaN leg (11721-11722), driven through the handler rather than
/// called, because the divergence is in what the handler answers and not in a
/// number a unit test could read on one side. The pin's `Math.Min` and
/// `Math.Max` propagate a NaN operand — measured under .NET 10.0.15, where
/// `Math.Min(NaN, 0f)` and `Math.Max(NaN, 0f)` are both NaN and every
/// comparison against NaN is false — so a box with one NaN corner excludes
/// every presence, whichever corner carries it. Rust's `f32::min` and `f32::max`
/// do the opposite, each returning the other operand, so a walk that borrowed
/// them answers the range test on the one non-NaN corner and includes a presence
/// the pin excludes.
///
/// The corner is named from the presence's own coordinate rather than written as
/// a literal beside it, which is what keeps the witness structural: the box's
/// non-NaN corner is exactly `WEST_AT`'s x, the one value the borrowed pair
/// admits and the pin does not, so a position that moved away from it would take
/// the divergence with it instead of leaving a test that passes either way.
///
/// The third call is the control, and it is the reason the first two mean
/// anything: the same frame, the same walk and the same presence under an
/// ordinary box that straddles it answer the presence, so the two empty answers
/// are the NaN's doing and not the frame's, the region scope's or one of the
/// presence filters'. The recording cannot hold this case — every corner of all
/// seven box-bearing calls it carries is `0.0`, and a corner that is a literal
/// zero is the corner 11723's `useBBox` reads as absent.
#[test]
fn the_agent_list_box_excludes_a_presence_behind_a_nan_corner() {
    let frame = box_frame();
    let hit_x = WEST_AT[0];
    let listed = |answer: SceneAnswer| match &answer {
        SceneAnswer::Value(SceneValue::List(items)) => items.len(),
        other => panic!("the box agent list did not answer: {other:?}"),
    };
    // 11723's `useBBox` holds on a NaN corner, because the pin's field-wise
    // `Vector3` inequality (`LSL_Types.cs` 227-235) reads NaN as not equal to
    // zero and this side's `[NaN, 0, 0] != [0.0; 3]` reads it the same way: the
    // box applies, and the range test then excludes the presence on that axis.
    assert_eq!(
        listed(agent_list_call(
            &frame,
            Vec::new(),
            [f32::NAN, 0.0, 0.0],
            [hit_x, 0.0, 0.0]
        )),
        0,
        "a NaN lower corner admitted the presence the pin excludes"
    );
    assert_eq!(
        listed(agent_list_call(
            &frame,
            Vec::new(),
            [hit_x, 0.0, 0.0],
            [f32::NAN, 0.0, 0.0]
        )),
        0,
        "a NaN upper corner admitted the presence the pin excludes"
    );
    assert_eq!(
        listed(agent_list_call(
            &frame,
            Vec::new(),
            [hit_x - 10.0, 0.0, 0.0],
            [hit_x + 10.0, 0.0, 0.0]
        )),
        1,
        "the control box did not answer the presence it straddles"
    );
}

/// A hex byte string, as the recording's `said` lines hold it.
fn hex_decode(text: &str) -> Vec<u8> {
    assert!(
        text.len().is_multiple_of(2),
        "the hex in the recording has a half byte"
    );
    (0..text.len() / 2)
        .map(|i| u8::from_str_radix(&text[2 * i..2 * i + 2], 16).unwrap())
        .collect()
}

/// The digest of the bytes the recording's `script` line and the recording's own
/// `.sha256` file carry.
fn agent_queries_sha256(bytes: &[u8]) -> String {
    use sha2::{Digest, Sha256};
    Sha256::digest(bytes)
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect()
}
