// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

//! Q483's agent information recording against the pin:
//! `fixtures/script-oracle/agentinfo.txt`, written by `tools/script-oracle`
//! from a real Phlox engine on the Tranquillity pin, replayed here on the
//! Ferroan frame through the region-start path — the entry the production
//! region start runs and the entry the bridge's part owner serves (D39: the
//! frame owns the scene state, and the script thread blocks for the answer
//! while this frame thread answers its own request loop).
//!
//! The recording holds two sections and they are the same 32 lines: the first
//! runs on a scene with the pin's `FriendsModule` registered and the second on
//! one without it, and `llIsFriend` answers 0 on both because the registered
//! module reads a friends cache the harness never primes (`LSLSystemAPI.cs`
//! 4291-4292, `FriendsModule.cs` 254-263). Ferroan's frame holds no friends
//! module at all, so the one replay below is compared against both sections,
//! and the parse says so when the two ever stop agreeing.
//!
//! The scene the pin recorded is rebuilt here from the recording's own fixed
//! ids (`tools/script-oracle/Sets/AgentInfo.cs`): the standing, flying and
//! sitting avatars the row names, the flag-case avatars (typing, busy, the
//! three movement animations and the on-object sitter), the west, middle and
//! east presences the three scopes filter, the child agent, the god,
//! the NPC and the far presence, the plain part the sitter sits on, and three
//! parcels whose ids and owners the tool pins. Every presence is seated once,
//! and the handler walks Ferroan's unordered presence map sorted by agent id —
//! the order the pin's scene graph inserted these ids and the order its lists
//! answer, the one order both sides can pin; the seating order carries no
//! weight in any recorded value.
//!
//! The flag cases ride Ferroan's own paths, where the pin's harness rides its
//! seams: the ground sitter's state and the SIT_GROUND_CONSTRAINED implicit
//! default both come from the real `CONTROL_SIT_ON_GROUND` update (which is
//! also where the pin's stale mouselook literal — 0x00020000, the enum's
//! SIT_ON_GROUND bit — gets read: 24 is sitting plus that bit on both sides);
//! typing rides the viewer state byte on an agent update; busy rides the
//! animation add, with the recording's `busy-animation` line tying Ferroan's
//! animation table to the pin's before the add; the three movement
//! animations ride the real walk integration and heartbeat, which is why the
//! replay waits frames before the script starts and why the two walking
//! avatars sit far inside the west band (the pin's harness steps no physics
//! and sets its movement animations by reflection instead); and the on-object
//! sitter rides the sit request onto the plain part, as the pin's own sit
//! test does. The always-run flag has no case on either side: the pin's
//! harness actor refuses the request and Ferroan has no inert layer to seat
//! (docs/found/Q483.md records why).
//!
//! The ground contact is the one state the two sides reach differently:
//! Ferroan's frame steps physics every tick and `walk::integrate` snaps a
//! grounded presence to the terrain and marks it colliding, so the standing
//! avatar answers 0 here; the pin's harness forces `IsColliding` on every
//! grounded, non-sitting presence to meet it there (the tool's file header
//! records why). `docs/found/Q483.md` records the stale literals, the flags
//! with no Ferroan source, the list order choice and the byte-boxed visual
//! params the recording reads with `llList2String`.
//!
//! `agentinfo.lsl` is the script the recording is of and
//! `agentinfo-cases.txt` the name and expression of every case, from the tool's
//! one case list; the recording's own `script` line ties the two to the said
//! lines, and `agentinfo.sha256` covers the recording.

use super::*;
use ferroan_scripting::{RegionNote, SceneArgs, SessionId};

/// The pin the recording is of (REFERENCES.md, `OpenSim-Tranquillity`).
const AGENT_INFO_PIN: &str = "7dbaf74dd6d4c520d31875b7e37a31fade29323a";

/// The longest the replay waits for the frame's say note. The start answer
/// itself is the region start's own wait; the note rides the same channel.
const AGENT_INFO_WAIT: Duration = Duration::from_secs(30);

/// The frames the replay lets run before the script starts: the inbound
/// updates land, the ground snap collides every grounded presence and the
/// animator heartbeat (every second call) settles the three movement
/// animations. Ten is several times what the settle needs and the walk drift
/// it costs stays far inside the west band's boundary.
const AGENT_INFO_SETTLE_FRAMES: u64 = 10;

// The recording's fixed ids, as `AgentInfo.cs` pins them: the avatars' keys are
// the trailing 32 bits of its `00000000-0000-0000-0000-0000048300NN` strings,
// and the avatars are seated in this ascending order, the order its lists
// answer. The two ids the tool's `Program` shares every set (`Source` and
// `Owner`) are the script part's and the part's owner's.
const STAND: u128 = 0x0483_0001;
const FLY: u128 = 0x0483_0002;
const SIT: u128 = 0x0483_0003;
const WEST: u128 = 0x0483_0004;
const MIDDLE: u128 = 0x0483_0005;
const CHILD: u128 = 0x0483_0006;
const GOD: u128 = 0x0483_0007;
const NPC: u128 = 0x0483_0008;
const FAR: u128 = 0x0483_0009;
const TYPING: u128 = 0x0483_0101;
const BUSY: u128 = 0x0483_0102;
const WALK: u128 = 0x0483_0103;
const CROUCH: u128 = 0x0483_0104;
const CROUCHWALK: u128 = 0x0483_0105;
const SITOBJ: u128 = 0x0483_0107;

/// The recording's script part, its owner and the item the replay rezzes into,
/// and the plain part the on-object sitter sits on. The pin's own item id is
/// drawn by `RezScriptInto` and the recording carries none, so this one is the
/// row's block's. `llIsFriend` reads the part's owner on the pin's side and
/// Ferroan answers 0 without a friends module to read it for, so the owner is
/// seated as the recording has it and no case turns on it.
const SCRIPT_PART: u128 = 0x1111;
const SCRIPT_ITEM: u128 = 0x0483_00e0;
const SCRIPT_OWNER: u128 = 0x2222;
const SITTER_PART: u128 = 0x0483_00d0;

/// The three parcels: the global ids and the two owners
/// (`AgentInfo.cs`'s `WestGlobal` to `EastOwner`). One owner owns the west and
/// the middle, which is what tells the PARCEL and PARCEL_OWNER scopes apart.
const WEST_GLOBAL: u128 = 0x0483_00e1;
const MIDDLE_GLOBAL: u128 = 0x0483_00e2;
const EAST_GLOBAL: u128 = 0x0483_00e3;
const WEST_OWNER: u128 = 0x0483_00f0;
const EAST_OWNER: u128 = 0x0483_00f1;

/// The positions the tool seats its presences and its two prims at. The bands
/// are the parcel map's four-metre cells: the west is below x=100, the middle
/// to x=199 and the east beyond, so the script part at 12.5 stands on the west
/// and the far presence at 220 stands on the east.
const STAND_AT: [f32; 3] = [64.0, 64.0, 30.0];
const FLY_AT: [f32; 3] = [60.0, 64.0, 30.0];
const SIT_AT: [f32; 3] = [68.0, 64.0, 30.0];
const WEST_AT: [f32; 3] = [40.0, 40.0, 30.0];
const MIDDLE_AT: [f32; 3] = [150.0, 150.0, 30.0];
const CHILD_AT: [f32; 3] = [30.0, 30.0, 30.0];
const GOD_AT: [f32; 3] = [44.0, 44.0, 30.0];
const NPC_AT: [f32; 3] = [48.0, 48.0, 30.0];
const FAR_AT: [f32; 3] = [220.0, 220.0, 30.0];
const TYPING_AT: [f32; 3] = [36.0, 36.0, 30.0];
const BUSY_AT: [f32; 3] = [32.0, 32.0, 30.0];
const WALK_AT: [f32; 3] = [20.0, 36.0, 30.0];
const CROUCH_AT: [f32; 3] = [24.0, 32.0, 30.0];
const CROUCHWALK_AT: [f32; 3] = [28.0, 28.0, 30.0];
const SITOBJ_AT: [f32; 3] = [80.0, 80.0, 30.0];
const SITTER_AT: [f32; 3] = [80.0, 80.0, 25.0];
const PRIM_AT: [f32; 3] = [12.5, 40.0, 23.0];

/// The standing avatar's appearance: a height no default answers (the shared
/// test look carries 1.9) and five visual parameters, so a size or a parameter
/// read of the wrong avatar, of the default or of nothing answers different
/// text.
const STAND_HEIGHT: f32 = 2.25;
const STAND_VISUAL: [u8; 5] = [10, 20, 30, 40, 50];

/// The viewer state byte's typing bit, `OpenMetaverse.AgentState.Typing` as
/// measured against the pin's own package (docs/found/Q483.md), which the
/// pin's body tests at `LSLSystemAPI.cs` 4216.
const AGENT_STATE_TYPING: u8 = 4;

/// One recorded section: its name, its said bytes in case order and the queue
/// the run left.
struct AgentInfoSection {
    name: String,
    says: Vec<Vec<u8>>,
    queue: Option<usize>,
}

/// The recording and its script, every tie checked: the digest over the
/// recording, the pin, the engine, the script hash per section, the shape —
/// two sections in the order the oracle runs them, one said line per case per
/// section, an empty queue, and the case list the script's lines are built
/// from — plus the one state line the sections share: the pin's animation
/// table's BUSY id, which the busy case played and the tie below holds
/// Ferroan's table to.
struct AgentInfoRecording {
    script: &'static str,
    cases: Vec<(String, String)>,
    sections: Vec<AgentInfoSection>,
    busy_animation: String,
}

impl AgentInfoRecording {
    /// Every section, in the order the oracle ran them.
    fn sections(&self) -> &[AgentInfoSection] {
        &self.sections
    }
}

/// The section the parse is filling: every line but `pin` belongs to the
/// section above it, and a line before any section fails the test.
fn current_section(sections: &mut [AgentInfoSection]) -> &mut AgentInfoSection {
    sections
        .last_mut()
        .expect("an agentinfo.txt line before any section")
}

fn agent_info_recording() -> AgentInfoRecording {
    let text = include_str!("../../../../../fixtures/script-oracle/agentinfo.txt");
    let digest = include_str!("../../../../../fixtures/script-oracle/agentinfo.sha256");
    assert_eq!(
        agent_info_sha256(text.as_bytes()),
        digest.trim(),
        "the digest does not cover the recording"
    );
    let script = include_str!("../../../../../fixtures/script-oracle/agentinfo.lsl");
    let script_hash = agent_info_sha256(script.as_bytes());
    let cases_text = include_str!("../../../../../fixtures/script-oracle/agentinfo-cases.txt");
    let cases: Vec<(String, String)> = cases_text
        .lines()
        .map(|line| {
            let (name, expr) = line
                .split_once('\t')
                .unwrap_or_else(|| panic!("a case line has no tab: {line}"));
            (name.to_owned(), expr.to_owned())
        })
        .collect();
    assert!(!cases.is_empty(), "the case list is empty");

    let mut sections: Vec<AgentInfoSection> = Vec::new();
    let mut busy_animations: Vec<String> = Vec::new();
    for line in text.lines() {
        let mut words = line.split(' ');
        match words.next() {
            Some("pin") => {
                assert_eq!(
                    words.next(),
                    Some(AGENT_INFO_PIN),
                    "agentinfo.txt is not the recording at the pin"
                );
                assert!(words.next().is_none(), "a pin line has extra words");
            }
            Some("section") => {
                let name = words
                    .next()
                    .unwrap_or_else(|| panic!("a section line has no name"));
                assert!(words.next().is_none(), "a section line has extra words");
                sections.push(AgentInfoSection {
                    name: name.to_owned(),
                    says: Vec::new(),
                    queue: None,
                });
            }
            Some("engine") => {
                assert_eq!(
                    words.next(),
                    Some("InWorldz.Phlox"),
                    "agentinfo.txt was not recorded on the pinned Phlox engine"
                );
                assert!(words.next().is_none(), "an engine line has extra words");
            }
            Some("script") => {
                let hash = words
                    .next()
                    .unwrap_or_else(|| panic!("a script line has no hash"));
                assert_eq!(
                    hash, script_hash,
                    "an agentinfo.txt section is not the recording of agentinfo.lsl"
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
            Some("busy-animation") => {
                let uuid = words
                    .next()
                    .unwrap_or_else(|| panic!("a busy-animation line has no uuid"));
                assert!(
                    words.next().is_none(),
                    "a busy-animation line has extra words"
                );
                assert!(
                    Uuid::parse_str(uuid).is_ok(),
                    "a busy-animation line is not a UUID: {uuid}"
                );
                busy_animations.push(uuid.to_owned());
            }
            _ => panic!("unknown line in agentinfo.txt: {line}"),
        }
    }

    assert_eq!(
        sections.len(),
        2,
        "the recording holds {} sections",
        sections.len()
    );
    let names: Vec<&str> = sections.iter().map(|s| s.name.as_str()).collect();
    assert_eq!(
        names,
        ["agents", "nomodule"],
        "the recording's sections are not the two the tool runs"
    );
    for section in &sections {
        assert_eq!(
            section.says.len(),
            cases.len(),
            "the {} section recorded {} says for {} cases",
            section.name,
            section.says.len(),
            cases.len()
        );
        assert_eq!(
            section.queue,
            Some(0),
            "the {} section left events in the queue",
            section.name
        );
    }
    assert_eq!(
        sections[0].says, sections[1].says,
        "the two recorded sections differ: the pin's friends module answered \
         something the absent one did not, so Ferroan's single answer cannot \
         match both"
    );
    assert!(
        !busy_animations.is_empty(),
        "the recording carries no busy-animation line"
    );
    assert!(
        busy_animations
            .iter()
            .all(|value| value == &busy_animations[0]),
        "the sections recorded different BUSY ids"
    );
    AgentInfoRecording {
        script,
        cases,
        sections,
        busy_animation: busy_animations[0].clone(),
    }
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

/// The recording's fifteen presences and the sitter part. The seating order
/// carries no weight in any recorded value: Ferroan's list handler walks the
/// presences sorted by agent id, and the tool adds its avatars in the
/// ascending id order those ids name, so the two lists agree by construction
/// (the live-region divergence is recorded in docs/found/Q483.md). The frames'
/// ticks have not run yet: [`AGENT_INFO_SETTLE_FRAMES`] after this does the
/// ground snap, the inbound updates' landing and the animator heartbeats the
/// movement cases read.
fn seat_the_recording(frame: &TerrainFrame, busy_animation: &Uuid) {
    seat(frame, Uuid::from_u128(STAND), STAND_AT);
    seat(frame, Uuid::from_u128(WEST), WEST_AT);
    seat(frame, Uuid::from_u128(MIDDLE), MIDDLE_AT);
    seat(frame, Uuid::from_u128(GOD), GOD_AT);
    seat(frame, Uuid::from_u128(FAR), FAR_AT);

    // The flying avatar: the flight flag rides an agent update, and the
    // arrival samples it after, as the pin's harness sets `Flying` on the
    // presence's actor (ScenePresence.cs 328-336). Its actor stays uncollided
    // above its clearance, as the pin's does: the flying branch is the first
    // the body takes and reads no collision.
    let fly = Uuid::from_u128(FLY);
    let fly_pose = pose_at(FLY_AT);
    login(frame, fly, fly_pose);
    frame
        .agent_update(fly, walking_update(1_000, 1, crate::motion::CONTROL_FLY))
        .unwrap();
    frame
        .arrive(fly, fly_pose, EAST)
        .unwrap()
        .blocking_wait()
        .unwrap();

    // The ground sitter: the sit control bit — which is also the bit the pin's
    // stale mouselook literal reads (LSLSystemAPI.cs 4208-4210) — sets the
    // motion state, the SIT_GROUND_CONSTRAINED implicit default and the
    // retained control flags, the three halves the pin's harness sets by seam.
    let sit = Uuid::from_u128(SIT);
    let sit_pose = pose_at(SIT_AT);
    login(frame, sit, sit_pose);
    frame
        .arrive(sit, sit_pose, EAST)
        .unwrap()
        .blocking_wait()
        .unwrap();
    frame
        .agent_update(
            sit,
            walking_update(2_000, 2, crate::motion::CONTROL_SIT_ON_GROUND),
        )
        .unwrap();

    // The child agent: the flag alone, as the pin's `IsChildAgent` is. The
    // tool's child is one the scene never completed (ScenePresence.cs 1185);
    // Ferroan's `set_child` is the same flag on a seated presence.
    let child = Uuid::from_u128(CHILD);
    seat(frame, child, CHILD_AT);
    frame.set_child(child, true).unwrap();

    // The NPC: the seat Q627's `AddNpc` makes, with the presence type that
    // sets `IsNPC` (ScenePresence.cs 130-139). The tool reaches the same type
    // through the property's private setter. The pin's NPC is a finished
    // create on both sides — `CreateNPC` calls `CompleteMovement`
    // (NPCModule.cs 234), and the harness's `AddScenePresence` completes too
    // (SceneHelpers.cs 558) — so the replay completes the arrival as well.
    // The held actor is what the old `child_agent()` test read as a root;
    // the list's `is_child()` reads an arrived presence, as the pin's
    // `IsChildAgent` reads the completed create.
    let npc = Uuid::from_u128(NPC);
    assert!(
        frame
            .add_npc(npc, pose_at(NPC_AT))
            .unwrap()
            .blocking_wait()
            .unwrap()
            .is_some(),
        "the frame seated no NPC presence"
    );
    frame
        .arrive(npc, pose_at(NPC_AT), EAST)
        .unwrap()
        .blocking_wait()
        .unwrap();

    // The typing avatar: the viewer state byte's typing bit on an agent
    // update, as the pin's `State` carries it (`State = agentData.State`,
    // ScenePresence.cs 2826 — the file ends at 7679) and the tool's seam
    // sets it.
    let typing = Uuid::from_u128(TYPING);
    seat(frame, typing, TYPING_AT);
    let mut typing_update = walking_update(3_000, 3, 0);
    typing_update.state = AGENT_STATE_TYPING;
    frame.agent_update(typing, typing_update).unwrap();

    // The busy avatar: the animation add, with the pin's table's own id — the
    // tie the test asserts before this runs — as `HandleStartAnim` delivers
    // it (ScenePresence.cs 3968-3972; 3963-3966 is `HandleSetAlwaysRun`).
    let busy = Uuid::from_u128(BUSY);
    seat(frame, busy, BUSY_AT);
    frame
        .agent_animation(busy, vec![(*busy_animation, true)])
        .unwrap();

    // The three movement avatars: the real walk integration and heartbeat, as
    // a viewer's control word drives them. The two with a held X move east
    // while the script runs and stay far inside the west band.
    seat(frame, Uuid::from_u128(WALK), WALK_AT);
    frame
        .agent_update(
            Uuid::from_u128(WALK),
            walking_update(4_000, 4, crate::motion::CONTROL_AT_POS),
        )
        .unwrap();
    seat(frame, Uuid::from_u128(CROUCH), CROUCH_AT);
    frame
        .agent_update(
            Uuid::from_u128(CROUCH),
            walking_update(5_000, 5, crate::motion::CONTROL_UP_NEG),
        )
        .unwrap();
    seat(frame, Uuid::from_u128(CROUCHWALK), CROUCHWALK_AT);
    frame
        .agent_update(
            Uuid::from_u128(CROUCHWALK),
            walking_update(
                6_000,
                6,
                crate::motion::CONTROL_AT_POS | crate::motion::CONTROL_UP_NEG,
            ),
        )
        .unwrap();

    // The on-object sitter: the sit request onto the plain part, as the pin's
    // `SeatedAvatarLinkTests` seats its avatars through the scene's own sit
    // request; the seat is what the body's `ParentPart != null` tests
    // (LSLSystemAPI.cs 4230-4234).
    let sit_obj = Uuid::from_u128(SITOBJ);
    seat(frame, sit_obj, SITOBJ_AT);
    frame
        .sit_request(sit_obj, Uuid::from_u128(SITTER_PART), [0.0, 0.0, 0.0])
        .unwrap();

    // The two looks the row reads: the standing avatar's appearance through
    // its viewer link, and the god's viewer carrying the god flag the pin's
    // `IsViewerUIGod` answers from (the flag Ferroan keeps on the link).
    attach_look(frame, Uuid::from_u128(STAND), stand_look(), false);
    attach_look(frame, Uuid::from_u128(GOD), look_of("God"), true);
}

/// One presence's viewer link, as the shared `attach` helper builds it and with
/// the look and the god flag this row's recording names.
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

/// The standing avatar's appearance, as the tool sets it: the recording's
/// height and its five visual parameters.
fn stand_look() -> Arc<AvatarLook> {
    Arc::new(AvatarLook {
        outfit: Default::default(),
        first_name: "Standing".to_owned(),
        last_name: "Resident".to_owned(),
        title: String::new(),
        visual_params: STAND_VISUAL.to_vec(),
        texture: vec![4, 5],
        height: STAND_HEIGHT,
        hover: 0.0,
    })
}

/// The recording's script part: the blank part at `PRIM_AT` the tool's harness
/// adds, holding one running LSL item — the item the region start rezzes and
/// the part whose root position the two parcel scopes read the land under.
fn agent_info_part() -> ObjectPart {
    let mut part = crate::xml::blank_part();
    part.uuid = Uuid::from_u128(SCRIPT_PART);
    part.owner_id = Uuid::from_u128(SCRIPT_OWNER);
    part.group_position = PRIM_AT;
    let mut row = crate::xml::blank_item(1);
    row.item_id = Uuid::from_u128(SCRIPT_ITEM);
    row.inv_type = INV_TYPE_LSL;
    row.running = true;
    part.items.push(row);
    part
}

/// The plain part the tool's harness adds for the on-object sitter: no items,
/// the sit target's own position, and the key the sit request names.
fn sitter_part() -> ObjectPart {
    let mut part = crate::xml::blank_part();
    part.uuid = Uuid::from_u128(SITTER_PART);
    part.owner_id = Uuid::from_u128(SCRIPT_OWNER);
    part.group_position = SITTER_AT;
    part
}

/// A frame holding the recording's two parts over the recording's three
/// parcels, with the region's own `collidable_prim` configuration off. That
/// sixth argument of `with_object_settings` is the `[Startup] collidable_prim`
/// the region reads (`config.rs` 935 of `ferroan-region`, default true), and
/// the door is the pin's own scene and not an engine one: `AgentInfo.cs` 453
/// builds a `SchedulerHarness`, whose `SceneHelpers.cs` 331-341 sets
/// `[Startup] physics = basicphysics` and a `BasicScene` that overrides no
/// `SitAvatar`, so the recorded sit answers the base 0
/// (`PhysicsScene.cs` 380-383), `PhysicsSit` 3695-3700 zeroes the requested
/// target and returns false, and the position fallback seats. The harness's
/// own `Require(sitObj.ParentID != 0)` at `AgentInfo.cs` 530 is the witness,
/// and the recording's 48 is the seated avatar it produces.
///
/// Off places no body at all — `actor_clamps_scale` returns false for every
/// part (`stored_scene.rs` 434-436), so `physics_prims` collects none and the
/// startup sync posts nothing — and the sit route then reads the sitter part
/// as the pin's scene reads it: no actor, and a shape that is `PHYS_PRIM` (0)
/// and not `PHYS_NONE` (1) (`prim_flags.rs` 75-79), so `PhysicsSit`
/// 3686-3690 answers false and the direct path seats, setting the `ParentPart`
/// the body tests (`LSLSystemAPI.cs` 4230-4234). Collidable, the same part is
/// placed as the zero-scale blank box `blank_shape` carries (`xml_read.rs`
/// 937), the worker's sit ray answers the ignore status for geometry it cannot
/// test (`JoltSitAvatar.cs` 72-76 at Pin9), and the pin drops that status bare
/// (`ScenePresence.cs` 3718-3719), which is the 0 this case answered before
/// the door. `identity_getters_replay.rs`'s frame takes it for this reason.
/// The recording, its expected values and the sit gate are untouched.
fn agent_info_frame() -> TerrainFrame {
    TerrainFrame::with_object_settings(
        None,
        Some(crate::parcels::ParcelMap::test_three_bands([
            (Uuid::from_u128(WEST_GLOBAL), Uuid::from_u128(WEST_OWNER)),
            (Uuid::from_u128(MIDDLE_GLOBAL), Uuid::from_u128(WEST_OWNER)),
            (Uuid::from_u128(EAST_GLOBAL), Uuid::from_u128(EAST_OWNER)),
        ])),
        Arc::new(vec![
            ObjectGroup {
                from_item_id: Uuid::nil(),
                rez_parameter: None,
                parts: vec![agent_info_part()],
            },
            ObjectGroup {
                from_item_id: Uuid::nil(),
                rez_parameter: None,
                parts: vec![sitter_part()],
            },
        ]),
        None,
        crate::stored_scene::PhysicsScaleLimits::default(),
        false,
        true,
        String::new(),
        super::super::default_jolt_config().unwrap(),
    )
    .unwrap()
}

/// The region start of the recording's script through the frame: the answer's
/// says and the sink's notes. The start is the production path's — the frame's
/// `StartRegionScript` handler, the script thread's region-start command with
/// the part's owner as the scene context, and the scene calls answered here, on
/// the frame thread, in frame order (D39).
fn start_agent_info_script(frame: &TerrainFrame, source: &str) -> (Vec<HostSay>, Vec<HostSay>) {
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
    let notes = match rx.recv_timeout(AGENT_INFO_WAIT) {
        Ok(RegionNote::Says(says)) => says,
        Ok(other) => panic!("the sink got {other:?}"),
        Err(error) => panic!("no say note arrived: {error}"),
    };
    (says, notes)
}

/// Every said line against the recording, byte for byte, each one named by its
/// case: the answer, the channel and the order are all the pin's.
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
        "the {what} section's says do not line up with the case list"
    );
    for (((name, expr), say), want) in cases.iter().zip(got).zip(recorded) {
        assert_eq!(say.channel, 0, "the case {name} did not say on channel 0");
        assert_eq!(
            &say.message,
            want,
            "case {name} (`{expr}`): Ferroan says {:?}, the pin recorded {:?}",
            String::from_utf8_lossy(&say.message),
            String::from_utf8_lossy(want)
        );
    }
}

/// The recording's 32 cases against the frame, in both of its sections. One
/// replay answers both, because Ferroan holds no friends module for either
/// section to turn on; the parse above says so when the pin's two sections ever
/// stop agreeing.
#[test]
fn the_agent_information_matches_the_phlox_recording() {
    let recording = agent_info_recording();
    // The busy tie, before the seat that plays it: Ferroan's animation table
    // must hold the pin's own BUSY id, or the add below adds a different
    // animation than the pin's harness did and the busy case would prove
    // nothing about the table.
    let busy = crate::animation::get_default_animation("BUSY")
        .expect("Ferroan's animation table holds no BUSY");
    assert_eq!(
        busy.to_string(),
        recording.busy_animation,
        "Ferroan's BUSY animation id is not the one the pin's table holds"
    );
    let frame = agent_info_frame();
    seat_the_recording(&frame, &busy);
    wait_frames(&frame, AGENT_INFO_SETTLE_FRAMES);
    let (says, notes) = start_agent_info_script(&frame, recording.script);
    for section in recording.sections() {
        assert_says(&section.name, &recording.cases, &says, &section.says);
        assert_says(
            &format!("{} sink", section.name),
            &recording.cases,
            &notes,
            &section.says,
        );
    }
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

fn agent_info_sha256(bytes: &[u8]) -> String {
    use sha2::{Digest, Sha256};
    Sha256::digest(bytes)
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect()
}
/// `cast_to_int`'s arms against the pin's own answers, the two shapes the
/// recording cannot carry included.
///
/// The replay's `visual_index_casts` case covers the hex, decimal, no-match,
/// empty, decimal-overflow and leading-`+` shapes, but not the **hex**
/// overflow: no recorded index is a long hex run. The pin answers -1 for one
/// (`Encoding.cs` 67-69 parses `v.Substring(2)` as a `HexNumber`, which throws
/// `OverflowException` for eight `F`s, and 76-79 catches it to -1), and so
/// does this row -- but nothing else would notice if it stopped being, so the
/// arm is pinned here directly. Every expected value below is the pin's, read
/// at `Encoding.cs` 45-83 and Pin10 `7dbaf74dd6`: the `+` strip at position 0
/// only (50-54), the regex (55), the empty match's 0 (59-62), the hex arm's
/// `Substring(2)` (67-69), the decimal arm (73) and the overflow's -1 (76-79).
/// The one shape the pin cannot answer at all -- a hex run carrying a leading
/// space, whose `Substring(2)` cuts into the `x` and throws a `FormatException`
/// its `OverflowException`-only catch does not take -- is the recorded
/// divergence in docs/found/Q483.md and is deliberately not asserted here.
#[test]
fn the_text_index_cast_matches_the_pins_answers() {
    let cases: &[(&[u8], i32, &str)] = &[
        // The pin's hex arm, which keys on `v.Contains("x")`.
        (b"0x0", 0, "hex zero"),
        (b"0X2", 2, "hex with an upper-case prefix"),
        (b"0xff", 255, "hex with lower-case digits"),
        // A hex run with no digit after the prefix fails the pin's hex arm,
        // which needs one `[0-9A-Fa-f]`, and falls to its decimal arm, which
        // matches the leading `0` and parses it.
        (b"0x", 0, "hex prefix with no digit"),
        (b"0X", 0, "upper-case hex prefix with no digit"),
        // The pin's decimal arm.
        (b"2", 2, "decimal"),
        (b"-3", -3, "decimal with a minus"),
        // The `+` strip fires only at position 0, so a `+` after a space
        // reaches the regex, which then matches nothing and the empty value
        // answers 0. docs/found/Q483.md records the shape.
        (b"+3", 3, "plus at position zero"),
        (b" +3", 0, "plus after a space matches nothing"),
        // No match at all answers 0 through the empty value.
        (b"abc", 0, "no digit anywhere"),
        (b"", 0, "empty"),
        // Both overflow arms answer the catch's -1. The decimal one the
        // recording carries; the two hex ones only this test does.
        (b"99999999999", -1, "decimal overflow"),
        (b"-99999999999", -1, "decimal overflow with a minus"),
        (b"0xFFFFFFFF", -1, "hex overflow"),
        (b"0x100000000", -1, "hex overflow past eight digits"),
    ];
    for (text, expected, what) in cases {
        assert_eq!(
            Scene::cast_to_int(text),
            *expected,
            "the pin answers {expected} for {what}: {:?}",
            String::from_utf8_lossy(text)
        );
    }
}

// ── The interval between a login and the arrival that completes it ─────────
//
// The review at `98fae62afb`'s one FIX: the pin marks every presence a child
// agent from its constructor (`ScenePresence.cs` 1185 at Pin10) until
// `MakeRootAgent` clears the flag (1484), which `CompleteMovement` runs, and
// the three readers answer a child 0 (`LSLSystemAPI.cs` 4192),
// `Vector3.Zero` (4265) and the skip (11697). Ferroan's login pose and hop
// completion hold the actor instead — `Request::Pose`'s `set_actor(false)`
// and `hold_for_arrival` — and the handlers tested the neighbour flag alone,
// so the interval answered as a root. The frame's interval test is
// `is_child()`: the child flag, or no actor. A seated root keeps its actor,
// so the test does not drop a sitter, and the arrival's `arrive_at_rest` is
// what makes the presence root, as `CompleteMovement` does.
//
// The recording cannot cover the interval: its child is
// `AddChildScenePresence` (`SceneHelpers.cs` 586, no `CompleteMovement`),
// and its NPC is one the harness seated through `AddScenePresence`, which
// completes (558) — so the replay seats the NPC arrived (above), and the two
// tests below drive the interval on Ferroan's own paths, taking the expected
// values from the pin's child gates above. The typing update each test sends
// inside the interval is what tells the two answers apart: the pin's
// `HandleAgentUpdate` returns while the flag is set (2763–2767) and drops it,
// while a handler that read the interval presence as a root raises the bit
// the update stores here — the inbound drop gate reads the packet's own child
// and transit bits, not the presence's state.

/// The interval tests' presences: ids no recorded case names — the tool's
/// list stops at `0107` and its absent key is `000c` — inside the west band
/// over the west parcel, where the seated root answers the same list the
/// interval presence is measured against.
const INTERVAL_ROOT: u128 = 0x0483_000d;
const INTERVAL_HELD: u128 = 0x0483_000e;
const INTERVAL_HOPPER: u128 = 0x0483_000f;
const ROOT_AT: [f32; 3] = [40.0, 60.0, 30.0];
const HELD_AT: [f32; 3] = [36.0, 60.0, 30.0];
const HOPPER_AT: [f32; 3] = [44.0, 60.0, 30.0];

/// One scene call over the frame's request channel — the bridge's own shape
/// (`Request::ScriptScene`, the entry the script thread's scene calls run) —
/// and the answer the frame's loop gave.
fn interval_call(frame: &TerrainFrame, func: i32, args: SceneArgs) -> SceneAnswer {
    let (tx, rx) = mpsc::channel();
    frame
        .request(Request::ScriptScene {
            call: SceneCall {
                func,
                owner: SceneOwner::Part(Uuid::from_u128(SCRIPT_PART)),
                session: SessionId::Item(Uuid::from_u128(SCRIPT_ITEM)),
                item: Some(Uuid::from_u128(SCRIPT_ITEM)),
                args,
            },
            reply: tx,
        })
        .expect("the frame is running");
    rx.recv_timeout(AGENT_INFO_WAIT)
        .expect("the frame did not answer the interval's scene call")
}

/// The three readers' answers for one presence: `llGetAgentInfo`'s word,
/// `llGetAgentSize`'s vector, and whether `llGetAgentList`'s REGION scope
/// (4, `SlConst.cs` 28-30) carries the presence's key.
fn interval_answers(frame: &TerrainFrame, agent: Uuid) -> (SceneAnswer, SceneAnswer, bool) {
    let key = agent.to_string().into_bytes();
    let info = interval_call(
        frame,
        SCENE_GET_AGENT_INFO,
        SceneArgs {
            texts: vec![key.clone()],
            ..SceneArgs::default()
        },
    );
    let size = interval_call(
        frame,
        SCENE_GET_AGENT_SIZE,
        SceneArgs {
            texts: vec![key],
            ..SceneArgs::default()
        },
    );
    let listed = interval_call(
        frame,
        SCENE_GET_AGENT_LIST,
        SceneArgs {
            ints: vec![4],
            ..SceneArgs::default()
        },
    );
    let listed = match listed {
        SceneAnswer::Value(SceneValue::List(entries)) => entries
            .iter()
            .any(|entry| *entry == ListValue::Text(agent.to_string().into_bytes())),
        other => panic!("the list answered {other:?}"),
    };
    (info, size, listed)
}

/// The typing update sent inside an interval: the state byte's typing bit on
/// an agent update with no control flags, the shape the recording's typing
/// case rides. The pin drops it (`ScenePresence.cs` 2763–2767); Ferroan's
/// inbound path stores it, which is what makes the interval's
/// `llGetAgentInfo` answer tell a child gate from a root read.
fn interval_typing_update(now_ms: u64, sequence: u32) -> MotionUpdate {
    let mut update = walking_update(now_ms, sequence, 0);
    update.state = AGENT_STATE_TYPING;
    update
}

/// The login interval: a presence the region holds from the chat pose
/// (`Request::Pose`, the actor held) until the arrival samples it
/// (`Request::Arrive` — the frame's `CompleteMovement`) answers the pin's
/// child answers inside the interval, and the root answers after it.
#[test]
fn the_login_interval_answers_the_pins_child_answers() {
    let frame = agent_info_frame();
    // The root beside it: seated and arrived, so the list's skip is told
    // apart from an empty list.
    let root = Uuid::from_u128(INTERVAL_ROOT);
    seat(&frame, root, ROOT_AT);
    let held = Uuid::from_u128(INTERVAL_HELD);
    let pose = login(&frame, held, pose_at(HELD_AT));
    frame
        .agent_update(held, interval_typing_update(7_000, 7))
        .unwrap();
    wait_frames(&frame, 2);

    let (info, size, listed) = interval_answers(&frame, held);
    assert_eq!(
        info,
        SceneAnswer::Value(SceneValue::Int(0)),
        "the pin answers 0 for a presence whose movement has not completed \
         (LSLSystemAPI.cs 4192 under IsChildAgent, set at ScenePresence.cs \
         1185 and cleared by MakeRootAgent at 1484)"
    );
    assert_eq!(
        size,
        SceneAnswer::Value(SceneValue::Vector([0.0; 3])),
        "the pin answers Vector3.Zero for a child (LSLSystemAPI.cs 4265)"
    );
    assert!(
        !listed,
        "the pin skips a child presence from every list scope (LSLSystemAPI.cs 11697)"
    );

    // The arrival — `arrive_at_rest`, the frame's `CompleteMovement` — makes
    // the presence root: the size answers the fixed footprint with the
    // fallback height (4267, `Appearance?.AvatarHeight ?? 1.8f`; no look is
    // attached here), and the list carries both presences. `llGetAgentInfo`
    // is not read after the arrival: the typing update the interval stored
    // still rides the body, and the pin dropped it instead — the inbound
    // path's residue, which docs/found/Q483.md records.
    frame
        .arrive(held, pose, EAST)
        .unwrap()
        .blocking_wait()
        .unwrap();
    let (_info, size, listed) = interval_answers(&frame, held);
    assert_eq!(
        size,
        SceneAnswer::Value(SceneValue::Vector([0.45, 0.6, 1.8])),
        "the arrived root answers the pin's fixed footprint (LSLSystemAPI.cs 4267)"
    );
    assert!(
        listed,
        "the arrived root is listed where the pin lists its completed presence"
    );
    let both = interval_call(
        &frame,
        SCENE_GET_AGENT_LIST,
        SceneArgs {
            ints: vec![4],
            ..SceneArgs::default()
        },
    );
    assert_eq!(
        both,
        SceneAnswer::Value(SceneValue::List(vec![
            ListValue::Text(root.to_string().into_bytes()),
            ListValue::Text(held.to_string().into_bytes()),
        ])),
        "the list carries both presences in the handler's id order"
    );
}

/// The hop interval: `Request::Complete`'s `hold_for_arrival` — the child
/// flag cleared, the actor held — is the frame's returning presence between
/// the two halves of a hop, where the pin's returning presence is a child
/// from its constructor (`ScenePresence.cs` 1185) until `CompleteMovement`
/// (`MakeRootAgent`, 1484). The same three answers inside, and the same
/// arrival completes it.
#[test]
fn the_hop_interval_answers_the_pins_child_answers() {
    let frame = agent_info_frame();
    let hopper = Uuid::from_u128(INTERVAL_HOPPER);
    seat(&frame, hopper, HOPPER_AT);
    // The hop completion: the returning update as `CopyFrom` stores it, the
    // presence held for the arrival packet's sample.
    let landed = frame
        .complete_hop(hopper, standing_return(HOPPER_AT))
        .unwrap()
        .blocking_wait()
        .unwrap();
    frame
        .agent_update(hopper, interval_typing_update(8_000, 8))
        .unwrap();
    wait_frames(&frame, 2);

    let (info, size, listed) = interval_answers(&frame, hopper);
    assert_eq!(
        info,
        SceneAnswer::Value(SceneValue::Int(0)),
        "the pin answers 0 for a returning presence before its \
         CompleteMovement (LSLSystemAPI.cs 4192)"
    );
    assert_eq!(
        size,
        SceneAnswer::Value(SceneValue::Vector([0.0; 3])),
        "the pin answers Vector3.Zero for the hop's child (LSLSystemAPI.cs 4265)"
    );
    assert!(
        !listed,
        "the pin skips the hop's child from the list (LSLSystemAPI.cs 11697)"
    );

    frame
        .arrive(hopper, landed, EAST)
        .unwrap()
        .blocking_wait()
        .unwrap();
    let (_info, size, listed) = interval_answers(&frame, hopper);
    assert_eq!(
        size,
        SceneAnswer::Value(SceneValue::Vector([0.45, 0.6, 1.8])),
        "the returned root answers the pin's fixed footprint (LSLSystemAPI.cs 4267)"
    );
    assert!(
        listed,
        "the returned root is listed where the pin lists its completed presence"
    );
}
