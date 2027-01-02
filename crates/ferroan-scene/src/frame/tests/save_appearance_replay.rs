// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

//! Q515's save-appearance recording against the pin:
//! `fixtures/script-oracle/save-appearance.txt`, written by `tools/script-oracle`
//! from a real Phlox engine on the Tranquillity pin with the pin's own
//! `BotManager` registered on the scene, replayed here on the Ferroan frame
//! through the region-start path — the entry the production region start runs
//! (D39: the frame owns the scene state and the script thread blocks for the
//! answer while this frame thread answers its own request loop).
//!
//! # What the pin does, and what this compares
//!
//! At Pin10 the four calls are the host layer's, not OpenSimulator's:
//! `LSLSystemAPI.cs` 12194-12210 and 13255-13270. The second argument is an
//! outfit name, the body asks `IBotManager` for `SaveOutfitToDatabase`
//! (`BotManager.cs` 1594-1625), which copies the owner's look into the module's
//! two in-memory maps under `OutfitKey(owner, name)` (1609, 323-327), and the
//! call answers that key's text. Nothing is written into the prim and no
//! appearance XML exists, so there is no notecard document to digest here; the
//! row's sentence about one describes upstream's other face and
//! [docs/found/Q515.md](../../../../../docs/found/Q515.md) records it.
//!
//! Every section is driven through a real script and compared on what the script
//! said. The nine sections' `said` lines — channel and bytes — are Ferroan's own
//! `llSay` lines beside the pin's, so a key a wrong implementation answered, a
//! shout a wrong text carried, a refusal that reached its `done` line and a
//! refusal that stopped one line later all read as different bytes. The store is
//! read back beside it through the frame's own `bot_outfit_names` request, the
//! read `GetBotOutfitsByOwner` (1693-1702) gives: a key alone could come from a
//! call that stored nothing, and the names cannot.
//!
//! The run's end state is read back as well, through the script thread's
//! observation seam as `grid_info_replay.rs` reads its six: the three sections
//! the gate lets through hold their session and answer the recorded `state` and
//! `queue` lines, and the six it refuses release it, which is Ferroan's answer
//! to the `state Killed`, `on-run-queue false` and `queue 0` death lines. The
//! `status` record is the pin harness's own string and Ferroan does not build
//! one, so those two figures are held to the section's kind instead, and the
//! comment at the comparison says which is which.
//!
//! The keys are the pin's literals. The set computes every one it asserts with
//! `BotManagerModule.OutfitKey` — the pin's own static, over the OpenMetaverse
//! build's `Utils.MD5String` and `UUID.Parse` — and `Require`s it against the
//! answer before the recording is written, so a wrong literal stops the oracle
//! run instead of teaching this replay one. The same derivation is
//! `crate::bot::outfit_key`, and `fixtures/npc/session.txt`'s `outfit-key`
//! scenario (Q631) pins it independently of this row.
//!
//! Three things the recording cannot carry are not compared here. The pin's
//! `NpcMgr() == null` answer (12205-12206, 13266) has no Ferroan counterpart —
//! the frame always holds its bot session — so the recording holds no section
//! for it and `the_recording_holds_no_moduleless_section` pins what the nine do
//! and do not claim. `FindSceneForRootAgent`'s "Owner not in any region"
//! (1596-1599) is unreachable in a one-region frame. And the stored appearance
//! is `NpcAppearance`'s four fields where the pin copies the whole
//! `AvatarAppearance` (1610); the store's names are what a recording can hold.
//! `the_long_name_is_refused_before_the_write` is the one comparison the pin
//! cannot make at all, because it reads no cap on the name and Ferroan charges
//! one (`docs/LIMITS.md`, `region.bot-outfit-name-bytes`).

use super::*;
use ferroan_scripting::{DEBUG_CHANNEL, RegionNote, SceneAnswer, SceneArgs, SceneValue, SessionId};

/// The pin the recording is of (REFERENCES.md, `OpenSim-Tranquillity`).
const SAVE_APPEARANCE_PIN: &str = "7dbaf74dd6d4c520d31875b7e37a31fade29323a";

/// The longest the replay waits for the frame's answer and its last note.
const SAVE_APPEARANCE_WAIT: Duration = Duration::from_secs(60);

/// The part and the item the replay drives, on this row's own id block. The
/// oracle rezzes with the item id its own harness draws, which the recording
/// does not carry; the part's UUID is what the region start's owner resolves to.
const SAVE_APPEARANCE_PART: u128 = 0x5150_0001;
const SAVE_APPEARANCE_ITEM: u128 = 0x5150_0011;

/// The part uuid the frame stores nothing under, which the gone-host test
/// addresses: the pin's `m_host == null` half (`LSLSystemAPI.cs` 13266) is the
/// addressed part no longer resolving, and a call can only ask for a part the
/// store does not hold.
const SAVE_APPEARANCE_GONE_PART: u128 = 0x5150_0002;

/// The ids the oracle's sections seat and name (SaveAppearance.cs), which the
/// replay seats or leaves out by name and never draws for itself. Each is
/// asserted to appear in the recording's `seated` lines, and the absent one is
/// asserted to appear in none.
const SAVE_APPEARANCE_OWNER: &str = "00000000-0000-0000-0000-000005150b01";
const SAVE_APPEARANCE_AVATAR: &str = "00000000-0000-0000-0000-000005150a01";
const SAVE_APPEARANCE_OTHER: &str = "00000000-0000-0000-0000-000005150a02";
const SAVE_APPEARANCE_ABSENT: &str = "00000000-0000-0000-0000-000005150a03";

/// The all-zeros key text every refusal of the two bodies answers
/// (`UUID.Zero.ToString()`, `LSLSystemAPI.cs` 12202, 12204, 12206, 12208, 13266
/// and 13268).
const NULL_KEY_TEXT: &str = "00000000-0000-0000-0000-000000000000";

/// The two reasons `BotManager.SaveOutfitToDatabase` gives, verbatim (1599,
/// 1604). The first is unreachable in a one-region frame and the recording holds
/// no section for it; the second is what `owner-nopresence` records.
const OWNER_NOT_IN_REGION: &str = "osOwnerSaveAppearance: Owner not in region";
const NO_SUCH_AGENT: &str = "osAgentSaveAppearance: no such agent in this region";

/// The gate's refusals, each the pin's thrown text: the two threat levels' — the
/// two spaces after "denied" are the pin's (`OsslGate.cs` 211) — the
/// per-function line's, the estate-form line's bare one, and the master switch's
/// with the upstream "funtions" typo (`OsslGate.cs` 213, 241 and, for its two
/// `Check` overloads, 118 and 124).
const AGENT_THREAT_REFUSAL: &str = "OSSL Permission Error: osAgentSaveAppearance \
     permission denied.  Allowed threat level is VeryLow but function threat level is VeryHigh";
const OWNER_THREAT_REFUSAL: &str = "OSSL Permission Error: osOwnerSaveAppearance \
     permission denied.  Allowed threat level is VeryLow but function threat level is High";
const AGENT_DISABLED_REFUSAL: &str =
    "OSSL Permission Error: osAgentSaveAppearance disabled in region configuration";
const ROLE_REFUSAL_AGENT: &str = "OSSL Permission Error: osAgentSaveAppearance permission denied";
const ROLE_REFUSAL_OWNER: &str = "OSSL Permission Error: osOwnerSaveAppearance permission denied";
const SWITCH_REFUSAL: &str = "OSSL Permission Error: All unsafe OSSL funtions disabled";

/// The sections the gate refuses, and the text each refuses with.
const REFUSED: [(&str, &str); 6] = [
    ("agent-default", AGENT_THREAT_REFUSAL),
    ("owner-default", OWNER_THREAT_REFUSAL),
    ("agent-shipped-line", ROLE_REFUSAL_AGENT),
    ("owner-shipped-line", ROLE_REFUSAL_OWNER),
    ("agent-allow-false", AGENT_DISABLED_REFUSAL),
    ("owner-switch-off", SWITCH_REFUSAL),
];

/// One recorded section.
struct SaveAppearanceSection {
    name: String,
    engine: Option<String>,
    ossl: Vec<String>,
    bot_manager: Option<String>,
    prim_owner: Option<String>,
    seated: Vec<String>,
    script: Option<String>,
    asset: Option<String>,
    says: Vec<(i32, Vec<u8>)>,
    state: Option<String>,
    status: Option<String>,
    on_run_queue: Option<String>,
    queue: Option<usize>,
    outfits: Vec<(String, Vec<String>)>,
}

impl SaveAppearanceSection {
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

    /// One `tag=` said line's value, the reading the oracle's own assertions make
    /// (SaveAppearance.cs `SaveAppearanceSaid`).
    fn said(&self, tag: &str) -> Option<&str> {
        let prefix = format!("{tag}=");
        self.says.iter().find_map(|(channel, message)| {
            if *channel != 0 {
                return None;
            }
            let rest = message.strip_prefix(prefix.as_bytes())?;
            Some(std::str::from_utf8(rest).unwrap_or_else(|error| {
                panic!(
                    "the {} section said a line that is not text: {error}",
                    self.name
                )
            }))
        })
    }

    /// The DEBUG_CHANNEL lines the run's `ShoutError` calls made, in order
    /// (`LSLSystemAPI.cs` 658-663, SaveAppearance.cs `SaveAppearanceShouts`).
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

fn new_section() -> SaveAppearanceSection {
    SaveAppearanceSection {
        name: String::new(),
        engine: None,
        ossl: Vec::new(),
        bot_manager: None,
        prim_owner: None,
        seated: Vec::new(),
        script: None,
        asset: None,
        says: Vec::new(),
        state: None,
        status: None,
        on_run_queue: None,
        queue: None,
        outfits: Vec::new(),
    }
}

fn current(sections: &mut [SaveAppearanceSection]) -> &mut SaveAppearanceSection {
    sections
        .last_mut()
        .expect("a save-appearance.txt line before any section")
}

fn save_appearance_recording() -> Vec<SaveAppearanceSection> {
    let text = include_str!("../../../../../fixtures/script-oracle/save-appearance.txt");
    let digest = include_str!("../../../../../fixtures/script-oracle/save-appearance.sha256");
    assert_eq!(
        save_appearance_sha256(text.as_bytes()),
        digest.trim(),
        "the digest does not cover the recording"
    );

    let mut sections: Vec<SaveAppearanceSection> = Vec::new();
    for line in text.lines() {
        let (key, rest) = line
            .split_once(' ')
            .unwrap_or_else(|| panic!("a save-appearance.txt line has no key: {line}"));
        match key {
            "pin" => assert_eq!(
                rest, SAVE_APPEARANCE_PIN,
                "save-appearance.txt is not recorded at the pin"
            ),
            "section" => {
                sections.push(new_section());
                sections.last_mut().expect("a section was just pushed").name = rest.to_owned();
            }
            "engine" => {
                assert_eq!(
                    rest, "InWorldz.Phlox",
                    "save-appearance.txt was not recorded on the pinned Phlox engine"
                );
                current(&mut sections).engine = Some(rest.to_owned());
            }
            "ossl" => current(&mut sections).ossl.push(rest.to_owned()),
            "bot-manager" => current(&mut sections).bot_manager = Some(rest.to_owned()),
            "prim-owner" => current(&mut sections).prim_owner = Some(rest.to_owned()),
            "seated" => {
                if rest != "none" {
                    current(&mut sections).seated = rest.split(',').map(str::to_owned).collect();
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
            "outfits" => {
                let (owner, names) = rest
                    .split_once(' ')
                    .unwrap_or_else(|| panic!("an outfits line carries no names: {line}"));
                let names = if names == "none" {
                    Vec::new()
                } else {
                    names.split(',').map(str::to_owned).collect()
                };
                current(&mut sections)
                    .outfits
                    .push((owner.to_owned(), names));
            }
            other => panic!("save-appearance.txt holds an unrecognised {other} line: {line}"),
        }
    }
    sections
}

fn section_of<'a>(sections: &'a [SaveAppearanceSection], name: &str) -> &'a SaveAppearanceSection {
    sections
        .iter()
        .find(|section| section.name == name)
        .unwrap_or_else(|| panic!("the recording holds no {name} section"))
}

/// The script the oracle ran for one section, by name. The recording carries
/// only its SHA-256, so the mapping is here and `assert_section` checks the
/// section's recorded hash against this source.
fn script_for(name: &str) -> &'static str {
    match name {
        "agent-default" | "agent-shipped-line" | "agent-allow-false" => {
            include_str!("../../../../../fixtures/script-oracle/save-appearance-gated.lsl")
        }
        "owner-default" | "owner-shipped-line" | "owner-switch-off" => {
            include_str!("../../../../../fixtures/script-oracle/save-appearance-owner-gated.lsl")
        }
        "agent-full" => {
            include_str!("../../../../../fixtures/script-oracle/save-appearance-agent.lsl")
        }
        "owner-full" | "owner-nopresence" => {
            include_str!("../../../../../fixtures/script-oracle/save-appearance-owner.lsl")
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
/// `name = value` — the same reading `OsslGate::new` makes, written out so the
/// recording's `ossl` lines and the Rust config can be compared. An ini with no
/// `[OSSL]` key is the shipped stance, which is what the oracle records as
/// `(shipped)` and not as an empty list.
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

fn save_appearance_sha256(bytes: &[u8]) -> String {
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

// ── The frame the replay drives ──────────────────────────────────────────────

/// The replay's one part, owned by the id the section recorded and holding one
/// stored running LSL item.
fn save_appearance_part(owner: Uuid) -> ObjectPart {
    let mut part = crate::xml::blank_part();
    part.uuid = Uuid::from_u128(SAVE_APPEARANCE_PART);
    part.owner_id = owner;
    let mut row = crate::xml::blank_item(1);
    row.item_id = Uuid::from_u128(SAVE_APPEARANCE_ITEM);
    row.inv_type = INV_TYPE_LSL;
    row.running = true;
    part.items.push(row);
    part
}

/// A frame holding that part, opened on the region ini the section's gate reads.
/// `open_scene` builds the gate from this same config (`PhloxEngine.Initialise`,
/// `PhloxEngine.cs` 248-251), so the ini is the section's `[OSSL]` keys and
/// nothing else.
fn save_appearance_frame(ini: &str, owner: Uuid) -> TerrainFrame {
    TerrainFrame::with_object_settings(
        None,
        None,
        Arc::new(vec![ObjectGroup {
            from_item_id: Uuid::nil(),
            rez_parameter: None,
            parts: vec![save_appearance_part(owner)],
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

/// Attach a viewer and post the login pose, and stop there: the presence is on
/// the frame and carries the look `GenerateAgentData`'s two names give it, but
/// `CompleteMovement` has not run, so the pin's `IsChildAgent` still reads true
/// and the frame's `presence_is_root` still answers false.
///
/// `Request::Pose` posts the presence with its actor down, which is the pin's
/// `ScenePresence` constructor state (`ScenePresence.cs` 1185, `IsChildAgent =
/// true`) and not `MakeRootAgent`'s (1484). One test drives the handler from
/// here, for the refusal the recording's sections do not carry.
fn seat_at_the_login_pose(frame: &TerrainFrame, agent: Uuid) {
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
    login(frame, agent, pose_at([128.0, 128.0, 25.0]));
}

/// Seat one avatar on the frame: the presence the oracle's
/// `SceneHelpers.AddScenePresence` gives — a root agent, its `CompleteMovement`
/// run (`SceneHelpers.cs` 520-560, whose stage 3 is the call whose own comment
/// says it "converts the child agent into a root agent", 557-558). The handler
/// reads the seat's child-agent flag and its look, and nothing here depends on
/// the look's other fields.
///
/// The arrival is a step of its own and not a part of the login pose: without
/// it the seat is the pin's constructor state and the handler answers the
/// child-agent refusal instead of the write. `region_identity_replay.rs` runs
/// the same step for the same reason.
fn seat(frame: &TerrainFrame, agent: Uuid) {
    seat_at_the_login_pose(frame, agent);
    frame
        .arrive(agent, pose_at([128.0, 128.0, 25.0]), [1.0, 0.0, 0.0])
        .unwrap()
        .blocking_wait()
        .unwrap();
}

/// Seat one avatar carrying the look these bytes give it, arrived: the seat's
/// look is what `save_outfit` copies into the store, and the appearance
/// bound's test needs a look at the bound and one past it. The arrival runs
/// here for the same reason [`seat`] runs it, and a second call on the same
/// agent re-attaches the circuit with the new look, as a viewer's own
/// appearance update would.
fn seat_with_look(frame: &TerrainFrame, agent: Uuid, visual_params: Vec<u8>, texture: Vec<u8>) {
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
            visual_params,
            texture,
            height: 1.8,
            hover: 0.0,
        }),
        teleport_flags: Arc::new(AtomicU32::new(1 << 7)),
        rights: DeleteRights::default(),
        god: crate::GodController::default(),
    };
    frame.attach(agent, link).unwrap().blocking_wait().unwrap();
    login(frame, agent, pose_at([128.0, 128.0, 25.0]));
    frame
        .arrive(agent, pose_at([128.0, 128.0, 25.0]), [1.0, 0.0, 0.0])
        .unwrap()
        .blocking_wait()
        .unwrap();
}

struct SaveAppearanceRun {
    outcome: RegionScriptOutcome,
    notes: Vec<RegionNote>,
}

/// The region start of the replay's item through the frame, as the production
/// region start runs it, with the notes the sink carried until it went quiet.
fn start_save_appearance(frame: &TerrainFrame, asset: &str, source: &str) -> SaveAppearanceRun {
    let item = RegionScriptItem {
        item_id: Uuid::from_u128(SAVE_APPEARANCE_ITEM),
        part_id: Uuid::from_u128(SAVE_APPEARANCE_PART),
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
    let mut wait = SAVE_APPEARANCE_WAIT;
    while let Ok(note) = rx.recv_timeout(wait) {
        notes.push(note);
        wait = Duration::from_millis(250);
    }
    SaveAppearanceRun { outcome, notes }
}

/// The say lines the sink carried, in order. The pin's kill shout and the
/// `ShoutError` lines ride here too, as the says they are.
fn sink_says(notes: &[RegionNote]) -> Vec<HostSay> {
    notes
        .iter()
        .flat_map(|note| match note {
            RegionNote::Says(says) => says.clone(),
            _ => Vec::new(),
        })
        .collect()
}

/// Every said line against the recording's, byte for byte, channel and all.
fn assert_says(what: &str, got: &[HostSay], recorded: &SaveAppearanceSection) {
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

/// The store's names for one owner, through the frame's own request.
fn outfit_names(frame: &TerrainFrame, owner: Uuid) -> Vec<String> {
    frame
        .bot_outfit_names(owner)
        .expect("the frame is running")
        .blocking_wait()
        .expect("the frame answered the store")
}

/// Ferroan's own read-back of what the run left on its script thread: the held
/// region-start session's run state by name and its posted queue's depth, or
/// `None` when the run released the session. The pin's harness reads the same
/// three facts off its own scheduler (`SchedulerHarness.RunStateOf`, the posted
/// `EventQueue` count and `IsOnRunQueue`), and `grid_info_replay.rs` reads them
/// back for its six sections the same way. Ferroan answers the run-queue and
/// queued-events half with one fact rather than two counts: a released session
/// is off the run queue and holds no events, which is what the pin's `state
/// Killed`, `on-run-queue false` and `queue 0` death lines record, and a held
/// one is read between executes, so it rests off the queue too.
fn save_appearance_session(frame: &TerrainFrame) -> Option<(String, usize)> {
    let thread = frame
        .script_thread_handle()
        .expect("the frame is running")
        .blocking_wait()
        .expect("the frame answered")
        .expect("the frame's worker started no script thread");
    thread
        .session_state(Uuid::from_u128(SAVE_APPEARANCE_ITEM))
        .expect("the thread answers the read-back")
        .map(|state| (state.runstate.name().to_owned(), state.queue.len()))
}

/// The counter reading the limit-counter assertions takes, so a process-global
/// counter is read across the lock (`crate::parcels::limits_lock`), as `bot.rs`'s
/// own bound tests read it.
fn limit_hits(id: &str) -> u64 {
    let prefix = format!("ferroan_limit_hits_total{{limit=\"{id}\",action=\"refuse\"}} ");
    for line in ferroan_diag::metrics().lines() {
        if let Some(rest) = line.strip_prefix(&prefix) {
            return rest.parse().expect("the counter is a number");
        }
    }
    0
}

/// One section's full drive and compare: the frame on the section's own ini, the
/// recorded owner and seated avatars, the script the recording's hash names, the
/// says and then the state and status.
fn assert_section(sections: &[SaveAppearanceSection], name: &str) -> TerrainFrame {
    let section = section_of(sections, name);
    let source = script_for(name);
    assert_eq!(
        section.script.as_deref(),
        Some(save_appearance_sha256(source.as_bytes()).as_str()),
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
    let frame = save_appearance_frame(&ini, owner);
    for id in &section.seated {
        let agent = Uuid::parse_str(id).expect("a recorded seat is a key");
        seat(&frame, agent);
    }
    let run = start_save_appearance(&frame, section.asset_key(), source);
    if section.refused() {
        // The gate's refusal stops the region start itself: the outcome carries
        // the pin's thrown text and the last note is the pin's stop, the same two
        // the recording's `terminated=` field and its kill shout carry.
        let stop = section.terminated();
        let want = REFUSED
            .iter()
            .find(|(refused, _)| *refused == name)
            .map(|(_, refusal)| *refusal)
            .unwrap_or_else(|| {
                panic!("the {name} section stopped, and this replay does not know a refusal here")
            });
        assert_eq!(
            stop, want,
            "the {name} section's stop is not the gate's refusal"
        );
        assert_eq!(
            run.outcome,
            RegionScriptOutcome::Refused(stop.clone()),
            "the {name} stance did not stop the script with the gate's text"
        );
        assert!(
            matches!(run.notes.last(), Some(RegionNote::Killed { message }) if message == &stop),
            "the {name} stance's last note is not the pin's stop: {:?}",
            run.notes
        );
    } else {
        assert!(
            matches!(run.outcome, RegionScriptOutcome::Started { .. }),
            "the {name} section did not start: {:?}",
            run.outcome
        );
        assert!(
            REFUSED.iter().all(|(refused, _)| *refused != name),
            "the {name} section ran, and this replay compares it as refused"
        );
    }
    assert_says(name, &sink_says(&run.notes), section);
    // The run figures Ferroan can answer, read back off its own script thread
    // and compared with the recording's, as `grid_info_replay.rs` reads its six
    // back. A gate's kill releases the region-start session, so a refused
    // section's `state Killed`, `on-run-queue false` and `queue 0` death lines
    // answer as nothing held; a section that ran keeps its session, and the held
    // one answers the recorded run state by name and the leftover queue depth by
    // count. A run Ferroan left in a different state, or with an event still
    // posted, fails here rather than passing on the recording's own line below.
    if section.refused() {
        let held = save_appearance_session(&frame);
        assert!(
            held.is_none(),
            "the {name} section's recording says the script died and left nothing, \
             and Ferroan still holds it: {held:?}"
        );
    } else {
        let (runstate, queue) = save_appearance_session(&frame)
            .unwrap_or_else(|| panic!("the {name} section's Ferroan run left no held session"));
        assert_eq!(
            Some(runstate.as_str()),
            section.state.as_deref(),
            "the {name} section's Ferroan run state is not the recorded one"
        );
        assert_eq!(
            Some(queue),
            section.queue,
            "the {name} section's Ferroan run left a different queue depth"
        );
    }
    // The two figures Ferroan answers with the released-or-held fact above and
    // not with a count of its own — off the run queue, and nothing queued — are
    // the recording's, and so is the `status` record, which the pin's harness
    // builds and Ferroan does not. They are held to the section's own kind, so a
    // recording that carried a refused section's lines under an allowed name
    // fails here before any key is compared.
    assert_eq!(
        section.on_run_queue.as_deref(),
        Some("false"),
        "the {name} section's script is still on the run queue"
    );
    assert_eq!(
        section.queue,
        Some(0),
        "the {name} section left events queued"
    );
    if section.refused() {
        let status = section
            .status
            .as_deref()
            .unwrap_or_else(|| panic!("the {name} section records no status"));
        assert!(
            status.contains("RunState=Killed") && status.contains("GeneralEnable=False"),
            "the {name} section's stopped script is not killed: {status}"
        );
        assert!(
            !section
                .says
                .iter()
                .any(|(channel, message)| *channel == 0 && message.ends_with(b"done")),
            "the {name} section's refusal reached its done line"
        );
    } else {
        assert_eq!(
            section.state.as_deref(),
            Some("Waiting"),
            "the {name} section is not Waiting"
        );
        assert!(
            section
                .says
                .iter()
                .any(|(channel, message)| *channel == 0 && message.ends_with(b"done")),
            "the {name} section never reached its done line"
        );
    }
    frame
}

// ── The tests ────────────────────────────────────────────────────────────────

#[test]
fn the_recording_is_what_the_row_names() {
    let sections = save_appearance_recording();
    let names: Vec<&str> = sections
        .iter()
        .map(|section| section.name.as_str())
        .collect();
    assert_eq!(
        names,
        vec![
            "agent-default",
            "owner-default",
            "agent-shipped-line",
            "owner-shipped-line",
            "agent-allow-false",
            "owner-switch-off",
            "agent-full",
            "owner-full",
            "owner-nopresence",
        ],
        "the recording's sections are not the nine this row names"
    );
    for section in &sections {
        assert_eq!(
            section.engine.as_deref(),
            Some("InWorldz.Phlox"),
            "the {} section is not the pin's engine",
            section.name
        );
        assert!(
            !section.ossl.is_empty(),
            "the {} section records no stance",
            section.name
        );
        assert!(
            section.script.is_some(),
            "the {} section records no script hash",
            section.name
        );
        assert!(
            !section.says.is_empty(),
            "the {} section said nothing",
            section.name
        );
        assert!(
            section.status.is_some() && section.prim_owner.is_some(),
            "the {} section records no status or owner line",
            section.name
        );
        assert!(
            section.outfits.iter().all(|(owner, _)| !owner.is_empty()),
            "the {} section records an outfit store with no owner",
            section.name
        );
        assert_eq!(
            section.prim_owner.as_deref(),
            Some(SAVE_APPEARANCE_OWNER),
            "the {} section's prim owner is not the fixed id every section replaced \
             the harness's random one with",
            section.name
        );
    }
    // The refused sections are the six the two gates and the two stances give,
    // and the three allowed ones are the ones with a module and a seat.
    let refused: Vec<&str> = sections
        .iter()
        .filter(|section| section.refused())
        .map(|section| section.name.as_str())
        .collect();
    assert_eq!(
        refused,
        REFUSED.iter().map(|(name, _)| *name).collect::<Vec<&str>>(),
        "the recording's refusals are not the six this replay compares"
    );
    for section in &sections {
        assert_eq!(
            section.bot_manager.as_deref(),
            Some(if section.refused() { "no" } else { "yes" }),
            "the {} section's module line does not match its stance",
            section.name
        );
    }
    // Every asset key is distinct and on this row's block, so no two sections
    // rezzed on one bytecode-cache file: the loader's cache is keyed on the asset
    // id, and a section that rezzed on an earlier section's key would run the
    // earlier section's compiled script.
    let mut assets: Vec<&str> = sections.iter().map(|section| section.asset_key()).collect();
    let count = assets.len();
    assets.sort_unstable();
    assets.dedup();
    assert_eq!(assets.len(), count, "two sections rezzed on one asset key");
    for asset in &assets {
        assert!(
            asset.starts_with("00000000-0000-0000-0000-00000515"),
            "the asset {asset} is not on this row's block"
        );
    }
    // The three ids the sections seat are the three this replay names, and the
    // absent one is seated by nobody.
    let seated: Vec<&str> = sections
        .iter()
        .flat_map(|section| section.seated.iter())
        .map(String::as_str)
        .collect();
    for id in [
        SAVE_APPEARANCE_OWNER,
        SAVE_APPEARANCE_AVATAR,
        SAVE_APPEARANCE_OTHER,
    ] {
        assert!(
            seated.contains(&id),
            "the recording seats nobody as {id}, which this replay's keys assume"
        );
    }
    assert!(
        !seated.contains(&SAVE_APPEARANCE_ABSENT),
        "the recording seats the agent this replay's absent case names"
    );
}

#[test]
fn the_refused_sections_stop_with_the_gate_texts() {
    let sections = save_appearance_recording();
    for (name, refusal) in REFUSED {
        let section = section_of(&sections, name);
        let frame = assert_section(&sections, name);
        let status = section
            .status
            .as_deref()
            .unwrap_or_else(|| panic!("the {name} section records no status"));
        // The stop's own text is the pin's thrown string and Ferroan's is the same
        // string: the gate is a port of `OsslGate.cs`, so the two agree on every
        // word and the recording carries the pin's.
        assert!(
            status.contains(refusal),
            "the {name} section's stop does not carry the refusal: {status}"
        );
        // The refusal stored nothing, whatever the section's stance.
        for owner in [
            Uuid::parse_str(SAVE_APPEARANCE_OWNER).expect("the owner"),
            Uuid::parse_str(SAVE_APPEARANCE_AVATAR).expect("the avatar"),
        ] {
            assert!(
                outfit_names(&frame, owner).is_empty(),
                "the {name} section's refusal left an outfit behind"
            );
        }
    }
}

#[test]
fn the_agent_section_matches_the_phlox_recording() {
    let sections = save_appearance_recording();
    let section = section_of(&sections, "agent-full");
    let frame = assert_section(&sections, "agent-full");

    // The two refusals' answers, and the one shout the absent agent's call made.
    assert_eq!(
        section.said("absent"),
        Some(NULL_KEY_TEXT),
        "the absent agent's answer is not the all-zeros key"
    );
    assert_eq!(
        section.said("zero"),
        Some(NULL_KEY_TEXT),
        "NULL_KEY's answer is not the all-zeros key"
    );
    let shouts = section.shouts();
    assert_eq!(
        shouts.len(),
        1,
        "the agent section shouted {} times, not the one absent-agent shout: {shouts:?}",
        shouts.len()
    );
    assert_eq!(
        shouts[0],
        format!("Script error: {NO_SUCH_AGENT}"),
        "the absent agent's shout is not the pin's"
    );

    // The six keys, each the pin's own derivation over the recorded owner and
    // name. The set `Require`d these against `BotManagerModule.OutfitKey` before
    // writing them, so a Ferroan-only digest cannot have reached this file.
    let avatar = Uuid::parse_str(SAVE_APPEARANCE_AVATAR).expect("the avatar");
    let other = Uuid::parse_str(SAVE_APPEARANCE_OTHER).expect("the other");
    for (tag, owner, name) in [
        ("saved", avatar, "outfit"),
        ("saved-huds0", avatar, "outfit"),
        ("saved-huds1", avatar, "outfit"),
        ("upper", avatar, "OUTFIT"),
        ("other", other, "outfit"),
        ("again", avatar, "outfit"),
    ] {
        let want = crate::bot::outfit_key(owner, name).to_string();
        assert_eq!(
            section.said(tag),
            Some(want.as_str()),
            "the {tag} answer is not the pin's key for {owner} and [{name}]"
        );
    }
    // The relations the row's cases turn on, so a recording that carried one key
    // for all six would fail here even though every compare above passes. The
    // fold is an equality, not a difference: `OutfitKey` lowercases the name
    // before it hashes it (`BotManager.cs` 326), so an upper-case name is the
    // same key as the lower-case one and the store's one entry takes the name the
    // last write gave it. An implementation that keyed on the raw name answers a
    // second key and leaves two entries.
    assert_eq!(
        section.said("saved"),
        section.said("upper"),
        "the case fold is not applied, or the name is not in the key"
    );
    assert_ne!(
        section.said("saved"),
        section.said("other"),
        "the key is not scoped to the argument's owner"
    );
    assert_eq!(
        section.said("saved"),
        section.said("saved-huds0"),
        "the two-argument form and includeHuds 0 answer differently"
    );
    assert_eq!(
        section.said("saved"),
        section.said("saved-huds1"),
        "the two-argument form and includeHuds 1 answer differently"
    );
    assert_eq!(
        section.said("saved"),
        section.said("again"),
        "a second save under one name answers a different key"
    );

    // The store the write left, read back through the frame, and the recording's
    // own `outfits` lines against it: the set asked the module the same question
    // and wrote the answer down. One entry, because the fold makes "outfit" and
    // "OUTFIT" one key, and its name is the last write's — `again`'s "outfit",
    // not `upper`'s "OUTFIT".
    assert_eq!(
        outfit_names(&frame, avatar),
        vec!["outfit".to_owned()],
        "the avatar's store is not the one name the script's last write left"
    );
    assert_eq!(
        outfit_names(&frame, other),
        vec!["outfit".to_owned()],
        "the second avatar's store is not the one name the script saved"
    );
    assert!(
        outfit_names(
            &frame,
            Uuid::parse_str(SAVE_APPEARANCE_ABSENT).expect("the absent")
        )
        .is_empty(),
        "the absent agent left an outfit behind"
    );
    // The prim owner is seated in no agent section, so its entry stays empty.
    assert!(
        outfit_names(
            &frame,
            Uuid::parse_str(SAVE_APPEARANCE_OWNER).expect("the owner")
        )
        .is_empty(),
        "the agent section stored an outfit under the prim owner"
    );
    for (owner, names) in &section.outfits {
        let agent = Uuid::parse_str(owner).expect("the recorded store owner");
        assert_eq!(
            &outfit_names(&frame, agent),
            names,
            "the {} store is not what the pin recorded for {owner}",
            section.name
        );
    }
}

#[test]
fn the_owner_sections_match_the_phlox_recording() {
    let sections = save_appearance_recording();

    // The seated owner: three keys, no shout, and the store's two names.
    let full = section_of(&sections, "owner-full");
    let frame = assert_section(&sections, "owner-full");
    assert_eq!(
        full.seated,
        vec![SAVE_APPEARANCE_OWNER],
        "the owner-full section did not seat the prim's owner"
    );
    assert!(
        full.shouts().is_empty(),
        "the seated owner's section shouted {:?}",
        full.shouts()
    );
    let owner = Uuid::parse_str(SAVE_APPEARANCE_OWNER).expect("the owner");
    for (tag, name) in [
        ("owner", "outfit"),
        ("owner-huds0", "outfit"),
        ("upper", "OUTFIT"),
    ] {
        let want = crate::bot::outfit_key(owner, name).to_string();
        assert_eq!(
            full.said(tag),
            Some(want.as_str()),
            "the {tag} answer is not the pin's key for the prim's owner and [{name}]"
        );
    }
    // The same fold on the owner's path: one key for the three calls, and the
    // entry's name is the last write's, "OUTFIT" here where the agent section's
    // is "outfit". The two sections together tell apart an implementation that
    // kept the first name it saw under a key.
    assert_eq!(
        full.said("owner"),
        full.said("upper"),
        "the case fold is not applied on the owner's path"
    );
    assert_eq!(
        outfit_names(&frame, owner),
        vec!["OUTFIT".to_owned()],
        "the owner's store is not the one name the script's last write left"
    );
    // The owner's key is not the agent pair's for the same name: the two doors
    // key on different owners, and a handler that read the script's argument
    // instead of `m_host.OwnerID` would answer the agent section's key here.
    let avatar = Uuid::parse_str(SAVE_APPEARANCE_AVATAR).expect("the avatar");
    let avatar_key = crate::bot::outfit_key(avatar, "outfit").to_string();
    assert_ne!(
        full.said("owner"),
        Some(avatar_key.as_str()),
        "the owner's path answered the avatar's key, so it did not read the prim's owner"
    );
    for (recorded, names) in &full.outfits {
        let agent = Uuid::parse_str(recorded).expect("the recorded store owner");
        assert_eq!(
            &outfit_names(&frame, agent),
            names,
            "the owner-full store is not what the pin recorded for {recorded}"
        );
    }

    // The unseated owner: the reason the write's own presence test answers, and
    // nothing stored.
    let absent = section_of(&sections, "owner-nopresence");
    let frame = assert_section(&sections, "owner-nopresence");
    assert!(
        absent.seated.is_empty(),
        "the owner-nopresence section seated {:?}",
        absent.seated
    );
    assert_eq!(
        absent.said("owner"),
        Some(NULL_KEY_TEXT),
        "the unseated owner's answer is not the all-zeros key"
    );
    assert_eq!(
        absent.said("owner-huds0"),
        Some(NULL_KEY_TEXT),
        "the unseated owner's second call is not the all-zeros key"
    );
    // Three calls, three refusals, and the script reaches its `done` line: a
    // refusal that also stopped the script would carry one shout and no `done`,
    // which `assert_section` refuses from the other side.
    let shouts = absent.shouts();
    assert_eq!(
        shouts.len(),
        3,
        "the unseated owner's section shouted {} times: {shouts:?}",
        shouts.len()
    );
    let want = format!("Script error: {OWNER_NOT_IN_REGION}");
    for (index, shout) in shouts.iter().enumerate() {
        assert_eq!(
            shout, &want,
            "the unseated owner's shout {index} is not the pin's reason"
        );
    }
    assert!(
        outfit_names(&frame, owner).is_empty(),
        "the unseated owner left an outfit behind"
    );
}

#[test]
fn the_recording_holds_no_moduleless_section() {
    // The pin's `NpcMgr() == null` answer (`LSLSystemAPI.cs` 12205-12206, 13266)
    // has no Ferroan counterpart: the frame holds its bot session
    // unconditionally, so there is no state in which the module is absent and the
    // call answers zero silently. The recording therefore holds nine sections and
    // none of them is that case, and this is the row's record of what the nine
    // claim: a module line of `no` belongs to a section the gate refused before
    // the body ran, never to one that reached the write.
    let sections = save_appearance_recording();
    assert_eq!(
        sections.len(),
        9,
        "the recording holds {} sections",
        sections.len()
    );
    for section in &sections {
        assert!(
            !section.name.contains("nomgr") && !section.name.contains("no-module"),
            "the {} section claims a moduleless case the pin's null branch does \
             not have here",
            section.name
        );
        let module = section.bot_manager.as_deref();
        let want = if section.refused() { "no" } else { "yes" };
        assert_eq!(
            module,
            Some(want),
            "the {} section's module line does not say {want}",
            section.name
        );
    }
}

#[test]
fn the_long_name_is_refused_before_the_write() {
    // The one comparison the pin cannot make: `BotManager.cs` 1594-1625 hashes
    // the name into the key (1609) and keeps it as a map key (1611-1622) with no
    // length test, so a script can grow a hash input and two dictionaries without
    // limit. Ferroan charges the create door's bound — 255 bytes,
    // `region.bot-outfit-name-bytes` — before the fold or the write, under this
    // row's own diagnostics route, and answers the all-zeros key when the name is
    // past it (`docs/found/Q515.md`, `docs/LIMITS.md`). Both sides of the bound
    // are driven here, because a bound that refused everything would pass the
    // upper half alone.
    //
    // The documented number as a literal beside the bound it documents: both
    // names below derive from the constant, so the test stays green at every
    // value of it and the LIMITS.md row drifts silently. The pin makes a change
    // to either redden this test — the self-review's check 4.
    assert_eq!(
        crate::bot::OUTFIT_NAME_BYTES,
        255,
        "the name bound is not the number `docs/LIMITS.md`'s \
         `region.bot-outfit-name-bytes` row documents"
    );
    let ini = "[Startup]\nphysics = Jolt\n[OSSL]\nOSFunctionThreatLevel = VeryHigh\n\n\n[InWorldz.Phlox]\nChatThrottle = false\n";
    let owner = Uuid::parse_str(SAVE_APPEARANCE_OWNER).expect("the owner");
    let avatar = Uuid::parse_str(SAVE_APPEARANCE_AVATAR).expect("the avatar");
    let frame = save_appearance_frame(ini, owner);
    // The agent pair keys on the argument, not on the prim's owner, so the seat
    // the bound is charged against is the argument's.
    seat(&frame, avatar);

    // Two hundred and fifty-five bytes, the bound: stored and answered. The last
    // byte is a two-byte character, so the bound is charged on bytes and not on
    // characters and this name is over the bound in characters and not in bytes.
    let at = "a".repeat(crate::bot::OUTFIT_NAME_BYTES - 2) + "é";
    assert_eq!(
        at.len(),
        crate::bot::OUTFIT_NAME_BYTES,
        "the test's own name is not the bound in bytes"
    );
    assert!(
        at.chars().count() < crate::bot::OUTFIT_NAME_BYTES,
        "the test's own name is not under the bound in characters"
    );
    let answer = save_appearance_call(&frame, SAVE_APPEARANCE_AVATAR, &at);
    assert!(
        matches!(answer, SceneAnswer::Value(SceneValue::Key(_))),
        "the bound-length name answered {answer:?}, not a key"
    );
    assert_eq!(
        outfit_names(&frame, avatar).len(),
        1,
        "the bound-length name did not store exactly one entry"
    );

    // Two hundred and fifty-six: refused before the fold, the all-zeros key, and
    // nothing stored — the one name the previous call did not store.
    let over = "a".repeat(crate::bot::OUTFIT_NAME_BYTES + 1);
    let answer = save_appearance_call(&frame, SAVE_APPEARANCE_AVATAR, &over);
    match answer {
        SceneAnswer::Value(SceneValue::Key(key)) => assert_eq!(
            String::from_utf8_lossy(&key),
            NULL_KEY_TEXT,
            "the over-bound name answered a key of its own"
        ),
        other => panic!("the over-bound name answered {other:?}, not the all-zeros key"),
    }
    assert_eq!(
        outfit_names(&frame, avatar).len(),
        1,
        "the over-bound name stored a name of its own"
    );
}

#[test]
fn a_presence_that_has_not_arrived_is_the_pins_child_agent() {
    // The one seat the recording cannot carry. `SceneHelpers.AddScenePresence`
    // runs `CompleteMovement` as its stage 3 (`SceneHelpers.cs` 557-558), so
    // every section it seats is a root agent and the pin's child-agent refusal
    // never appears in `save-appearance.txt`. Ferroan's login pose is the pin's
    // constructor state — `ScenePresence.cs` 1185 sets `IsChildAgent = true` and
    // `MakeRootAgent` clears it at 1484 — so the window between the two is
    // reachable on the frame thread, and in it both bodies answer the pin's
    // refusal and not the all-zeros key with no shout. A handler that tested the
    // culled-child bit alone reads this presence as root, falls through to the
    // look, finds none and answers silently; `docs/found/Q515.md` records it.
    let ini = "[Startup]\nphysics = Jolt\n[OSSL]\nOSFunctionThreatLevel = VeryHigh\n\n\n[InWorldz.Phlox]\nChatThrottle = false\n";
    let owner = Uuid::parse_str(SAVE_APPEARANCE_OWNER).expect("the owner");
    let frame = save_appearance_frame(ini, owner);
    seat_at_the_login_pose(&frame, owner);

    // The agent pair, which keys on the argument: the shout at 12204 and the
    // all-zeros key, with nothing stored.
    let expected = format!("Script error: {NO_SUCH_AGENT}");
    let (key, shout, sleep_ms) = delayed(
        save_appearance_call(&frame, SAVE_APPEARANCE_OWNER, "outfit"),
        "the not-arrived agent",
    );
    assert_eq!(
        key, NULL_KEY_TEXT,
        "the not-arrived agent answered a key of its own"
    );
    assert_eq!(
        shout.as_deref(),
        Some(expected.as_str()),
        "the not-arrived agent's shout is not the pin's"
    );
    assert_eq!(sleep_ms, 0, "the pin's shout leaves no pause behind it");
    assert_eq!(
        outfit_names(&frame, owner).len(),
        0,
        "the not-arrived agent stored an outfit"
    );

    // The owner pair, which tests no presence of its own and reaches the write
    // (13266): the store's own reason on the same frame state, the `IsChildAgent`
    // half of 1602 that the recording's `owner-nopresence` section reaches
    // through its null half.
    let expected = format!("Script error: {OWNER_NOT_IN_REGION}");
    let (key, shout, sleep_ms) = delayed(
        owner_save_appearance_call(&frame, "outfit"),
        "the not-arrived owner",
    );
    assert_eq!(
        key, NULL_KEY_TEXT,
        "the not-arrived owner answered a key of its own"
    );
    assert_eq!(
        shout.as_deref(),
        Some(expected.as_str()),
        "the not-arrived owner's shout is not the pin's"
    );
    assert_eq!(sleep_ms, 0, "the pin's shout leaves no pause behind it");
    assert_eq!(
        outfit_names(&frame, owner).len(),
        0,
        "the not-arrived owner stored an outfit"
    );

    // The same two calls once the seat has arrived answer the pin's other half,
    // so the refusals above are the window and not a frame that cannot write:
    // both store, under one folded key carrying the last name written.
    frame
        .arrive(owner, pose_at([128.0, 128.0, 25.0]), [1.0, 0.0, 0.0])
        .unwrap()
        .blocking_wait()
        .unwrap();
    let answer = save_appearance_call(&frame, SAVE_APPEARANCE_OWNER, "outfit");
    assert!(
        matches!(answer, SceneAnswer::Value(SceneValue::Key(_))),
        "the arrived agent answered {answer:?}, not a key"
    );
    let answer = owner_save_appearance_call(&frame, "OUTFIT");
    assert!(
        matches!(answer, SceneAnswer::Value(SceneValue::Key(_))),
        "the arrived owner answered {answer:?}, not a key"
    );
    assert_eq!(
        outfit_names(&frame, owner),
        vec!["OUTFIT".to_owned()],
        "the arrived seat's two writes did not leave the fold's last name"
    );
}

#[test]
fn an_unparseable_agent_key_answers_the_all_zeros_key_with_no_shout() {
    // The pin's first refusal is `!UUID.TryParse(avatarKey, out agentId)`, which
    // answers `UUID.Zero.ToString()` with no shout (`LSLSystemAPI.cs`
    // 12201-12202). A script cannot reach it — the first argument is declared
    // `key` (`Defaults.cs` 6859, read through `ConvToString` at
    // `SyscallShim.cs` 7414) so LSL hands the body a UUID-formatted text or the
    // engine's own nil — but Ferroan's binding reads the argument as text and its
    // handler parses it, so the branch is reachable from a direct drive and is
    // driven here rather than left as an untested refusal. The undelayed shape is
    // what tells it from the presence refusal beside it: an agent that parses and
    // is not seated answers `ValueDelayed` with the shout at 12204.
    let ini = "[Startup]\nphysics = Jolt\n[OSSL]\nOSFunctionThreatLevel = VeryHigh\n\n\n[InWorldz.Phlox]\nChatThrottle = false\n";
    let owner = Uuid::parse_str(SAVE_APPEARANCE_OWNER).expect("the owner");
    let avatar = Uuid::parse_str(SAVE_APPEARANCE_AVATAR).expect("the avatar");
    let frame = save_appearance_frame(ini, owner);
    seat(&frame, avatar);

    for text in ["not-a-key", "", "00000000-0000-0000-0000-00000000000"] {
        match save_appearance_call(&frame, text, "outfit") {
            SceneAnswer::Value(SceneValue::Key(key)) => assert_eq!(
                String::from_utf8_lossy(&key),
                NULL_KEY_TEXT,
                "the unparseable key {text:?} answered a key of its own"
            ),
            other => panic!(
                "the unparseable key {text:?} answered {other:?}, not the undelayed all-zeros key"
            ),
        }
    }
    assert_eq!(
        outfit_names(&frame, avatar).len(),
        0,
        "an unparseable key stored an outfit"
    );
}

#[test]
fn the_gone_host_answers_the_all_zeros_key_with_no_shout() {
    // The pin's owner body refuses a call whose host is gone — `var mgr =
    // NpcMgr(); if (mgr == null || m_host == null) return UUID.Zero.ToString();`
    // (`LSLSystemAPI.cs` 13266) — with the all-zeros key and no shout. The
    // module half has no counterpart here, the frame always holding its bot
    // session (`docs/found/Q515.md`); the gone-host half is the addressed part
    // no longer resolving, the same rule `scene_make_notecard` runs and one the
    // crate README names among the refusals. No recording can carry it — every
    // section's script lives on a part the harness holds for the whole run — so
    // the handler's two resolution arms are driven through the request channel
    // here, as the unparseable agent key is driven beside them, and the
    // undelayed shape is what tells them from the write's own shouted refusal.
    let ini = "[Startup]\nphysics = Jolt\n[OSSL]\nOSFunctionThreatLevel = VeryHigh\n\n\n[InWorldz.Phlox]\nChatThrottle = false\n";
    let owner = Uuid::parse_str(SAVE_APPEARANCE_OWNER).expect("the owner");
    let frame = save_appearance_frame(ini, owner);

    // The part uuid the store holds nothing under: `scene_owner_local`'s
    // `local_id_of_uuid` answers None, and the call dies there.
    let answer = scene_call_owned(
        &frame,
        ferroan_scripting::scene_ids::SCENE_OWNER_SAVE_APPEARANCE,
        SceneOwner::Part(Uuid::from_u128(SAVE_APPEARANCE_GONE_PART)),
        vec![b"outfit".to_vec()],
    );
    match answer {
        SceneAnswer::Value(SceneValue::Key(key)) => assert_eq!(
            String::from_utf8_lossy(&key),
            NULL_KEY_TEXT,
            "the gone part answered a key of its own"
        ),
        other => panic!("the gone part answered {other:?}, not the undelayed all-zeros key"),
    }

    // A local id no stored part carries: the id resolves and
    // `objects.script_part` answers None. `u32::MAX` is past every id a
    // one-part frame can allocate.
    let answer = scene_call_owned(
        &frame,
        ferroan_scripting::scene_ids::SCENE_OWNER_SAVE_APPEARANCE,
        SceneOwner::Local(u64::from(u32::MAX)),
        vec![b"outfit".to_vec()],
    );
    match answer {
        SceneAnswer::Value(SceneValue::Key(key)) => assert_eq!(
            String::from_utf8_lossy(&key),
            NULL_KEY_TEXT,
            "the partless local id answered a key of its own"
        ),
        other => {
            panic!("the partless local id answered {other:?}, not the undelayed all-zeros key")
        }
    }

    // An id past u32's range: `u32::try_from` refuses it, so
    // `scene_owner_local` answers None as it does for the gone part.
    let answer = scene_call_owned(
        &frame,
        ferroan_scripting::scene_ids::SCENE_OWNER_SAVE_APPEARANCE,
        SceneOwner::Local(u64::MAX),
        vec![b"outfit".to_vec()],
    );
    match answer {
        SceneAnswer::Value(SceneValue::Key(key)) => assert_eq!(
            String::from_utf8_lossy(&key),
            NULL_KEY_TEXT,
            "the out-of-range local id answered a key of its own"
        ),
        other => {
            panic!("the out-of-range local id answered {other:?}, not the undelayed all-zeros key")
        }
    }

    assert_eq!(
        outfit_names(&frame, owner).len(),
        0,
        "a gone-host call stored an outfit"
    );
}

#[test]
fn the_missing_look_answers_the_all_zeros_key_with_no_shout() {
    // The pin cannot hold the state this arm refuses: `ownerSP.Appearance` is
    // a property and is never null, so `SaveOutfitToDatabase` (BotManager.cs
    // 1610) always copies a look. Ferroan's frame can hold one — a root
    // presence with neither a viewer entry nor an NPC seat — and the create
    // door's own answer to the same gap is `empty_appearance` (Q631), while
    // this door refuses with the pin's zero-key shape and no shout, because
    // the pin's reason vocabulary has no "no look" reason to shout. The arm
    // logs its reach under the row's route (`docs/found/Q515.md`), and the
    // state is built here through `Request::Arrive`'s `or_insert_with`,
    // because every production presence arrives carrying a look: the viewer
    // flow attaches its circuit's look first, the NPC create seats its own,
    // and `Request::Remove` takes viewer and presence together.
    let ini = "[Startup]\nphysics = Jolt\n[OSSL]\nOSFunctionThreatLevel = VeryHigh\n\n\n[InWorldz.Phlox]\nChatThrottle = false\n";
    let owner = Uuid::parse_str(SAVE_APPEARANCE_OWNER).expect("the owner");
    let frame = save_appearance_frame(ini, owner);

    // The owner's presence, arrived with no viewer circuit and no NPC seat:
    // root, so the presence test answers, and look-less, so the write's own
    // no-look arm is what answers.
    frame
        .arrive(owner, pose_at([128.0, 128.0, 25.0]), [1.0, 0.0, 0.0])
        .unwrap()
        .blocking_wait()
        .unwrap();

    // The owner door, whose part resolves to this owner.
    let answer = owner_save_appearance_call(&frame, "outfit");
    match answer {
        SceneAnswer::Value(SceneValue::Key(key)) => assert_eq!(
            String::from_utf8_lossy(&key),
            NULL_KEY_TEXT,
            "the look-less owner answered a key of its own"
        ),
        other => panic!("the look-less owner answered {other:?}, not the undelayed all-zeros key"),
    }

    // The agent door, which keys on the same arrived presence.
    let answer = save_appearance_call(&frame, SAVE_APPEARANCE_OWNER, "outfit");
    match answer {
        SceneAnswer::Value(SceneValue::Key(key)) => assert_eq!(
            String::from_utf8_lossy(&key),
            NULL_KEY_TEXT,
            "the look-less agent answered a key of its own"
        ),
        other => panic!("the look-less agent answered {other:?}, not the undelayed all-zeros key"),
    }

    assert_eq!(
        outfit_names(&frame, owner).len(),
        0,
        "the look-less save stored an outfit"
    );
}

#[test]
fn the_look_past_its_bound_is_refused_before_the_write() {
    // The store's third growth dimension, and the last one the self-review's
    // rounds left open: every stored entry owns a copy of the owner's look
    // (`look_appearance`'s two byte vectors), the pin's own write copies the
    // whole `AvatarAppearance` per entry (`BotManager.cs` 1610) and reads no
    // cap on any of it, and the entry cap counts entries and not their bytes.
    // The NPC doors charge exactly this quantity —
    // `region.npc-appearance-bytes`, 1 MiB — and this door now charges the
    // copied look the same way, under its own id and this row's route,
    // refusing with the all-zeros key the pin answers on its own reason. Both
    // sides are driven, because a bound that refused everything would pass
    // the upper half alone.
    let _lock = crate::parcels::limits_lock();
    // The documented number as a literal, for the reason the other two
    // bounds' pins give: the names below derive from the constant.
    assert_eq!(
        crate::bot::OUTFIT_APPEARANCE_BYTES,
        1024 * 1024,
        "the appearance bound is not the number `docs/LIMITS.md`'s \
         `region.bot-outfit-appearance-bytes` row documents"
    );

    let ini = "[Startup]\nphysics = Jolt\n[OSSL]\nOSFunctionThreatLevel = VeryHigh\n\n\n[InWorldz.Phlox]\nChatThrottle = false\n";
    let owner = Uuid::parse_str(SAVE_APPEARANCE_OWNER).expect("the owner");
    let frame = save_appearance_frame(ini, owner);
    let before = limit_hits(ferroan_diag::BOT_OUTFIT_APPEARANCE_BYTES);

    // One MiB exactly, the bound: the visual parameters carry all of it and
    // the texture is empty. Stored and answered, silently.
    seat_with_look(
        &frame,
        owner,
        vec![0; crate::bot::OUTFIT_APPEARANCE_BYTES],
        Vec::new(),
    );
    let answer = owner_save_appearance_call(&frame, "outfit");
    assert!(
        matches!(answer, SceneAnswer::Value(SceneValue::Key(_))),
        "the bound-length look answered {answer:?}, not a key"
    );
    assert_eq!(
        outfit_names(&frame, owner).len(),
        1,
        "the bound-length look did not store exactly one entry"
    );
    assert_eq!(
        limit_hits(ferroan_diag::BOT_OUTFIT_APPEARANCE_BYTES),
        before,
        "the bound's own look reported"
    );

    // One byte past: the re-seat carries the look over it, and the write is
    // refused before it happens — the all-zeros key, the report once, and the
    // store as it was.
    seat_with_look(
        &frame,
        owner,
        vec![0; crate::bot::OUTFIT_APPEARANCE_BYTES],
        vec![0; 1],
    );
    match owner_save_appearance_call(&frame, "outfit-2") {
        SceneAnswer::Value(SceneValue::Key(key)) => assert_eq!(
            String::from_utf8_lossy(&key),
            NULL_KEY_TEXT,
            "the over-bound look answered a key of its own"
        ),
        other => panic!("the over-bound look answered {other:?}, not the undelayed all-zeros key"),
    }
    assert_eq!(
        limit_hits(ferroan_diag::BOT_OUTFIT_APPEARANCE_BYTES),
        before + 1,
        "the breach reports once"
    );
    assert_eq!(
        outfit_names(&frame, owner),
        vec!["outfit".to_owned()],
        "the over-bound write stored an entry"
    );
}

#[test]
fn the_entry_cap_refuses_at_the_door_and_reports_it() {
    // The pin reads no count cap: `BotManager.cs` 1611-1622 inserts under the
    // owner's entry for the folded key with no test on how many it already
    // holds, so a script that varies the name grows both maps and a copy of the
    // owner's look with every entry. Ferroan charges `region.bot-outfit-entries`
    // before the write, under this door's route, and the refusal is the
    // all-zeros key the pin answers on its own reason. Driven through the door
    // and not through the store, because the claim is about the call a script can
    // make: the cap's own entries are silent and stored, the one past it answers
    // the all-zeros key, reports once, and leaves the store as it was.
    //
    // The documented number as a literal beside the bound it documents, for the
    // reason the name bound's pin gives: the loop below derives from the
    // constant, so only this pin reddens when the constant or the LIMITS.md row
    // moves. The self-review's check 4.
    assert_eq!(
        crate::bot::OUTFIT_ENTRIES_CAP,
        1024,
        "the entry cap is not the number `docs/LIMITS.md`'s \
         `region.bot-outfit-entries` row documents"
    );
    let ini = "[Startup]\nphysics = Jolt\n[OSSL]\nOSFunctionThreatLevel = VeryHigh\n\n\n[InWorldz.Phlox]\nChatThrottle = false\n";
    let owner = Uuid::parse_str(SAVE_APPEARANCE_OWNER).expect("the owner");
    let avatar = Uuid::parse_str(SAVE_APPEARANCE_AVATAR).expect("the avatar");
    let frame = save_appearance_frame(ini, owner);
    seat(&frame, avatar);
    let _lock = crate::parcels::limits_lock();
    let before = limit_hits(ferroan_diag::BOT_OUTFIT_ENTRIES);

    let cap = crate::bot::OUTFIT_ENTRIES_CAP;
    for index in 0..cap {
        let name = format!("outfit-{index}");
        let answer = save_appearance_call(&frame, SAVE_APPEARANCE_AVATAR, &name);
        assert!(
            matches!(answer, SceneAnswer::Value(SceneValue::Key(_))),
            "entry {index} of {cap} answered {answer:?}, not a key"
        );
    }
    assert_eq!(
        limit_hits(ferroan_diag::BOT_OUTFIT_ENTRIES),
        before,
        "the cap's own entries are silent"
    );
    assert_eq!(outfit_names(&frame, avatar).len(), cap);

    let over = format!("outfit-{cap}");
    match save_appearance_call(&frame, SAVE_APPEARANCE_AVATAR, &over) {
        SceneAnswer::Value(SceneValue::Key(key)) => assert_eq!(
            String::from_utf8_lossy(&key),
            NULL_KEY_TEXT,
            "the entry past the cap answered a key of its own"
        ),
        other => {
            panic!("the entry past the cap answered {other:?}, not the undelayed all-zeros key")
        }
    }
    assert_eq!(
        limit_hits(ferroan_diag::BOT_OUTFIT_ENTRIES),
        before + 1,
        "the breach reports once"
    );
    assert_eq!(
        outfit_names(&frame, avatar).len(),
        cap,
        "the refused write stored an entry"
    );
}

/// One `osAgentSaveAppearance` call on the frame's request channel — the
/// bridge's own shape (`FrameBridge::deliver`) — and the answer the frame's loop
/// gave. The recording cannot carry these paths: the oracle's scripts run under
/// the region start, and the inputs driven here are the two the pin answers
/// without recording, a name past the bound and an agent that has not arrived.
fn save_appearance_call(frame: &TerrainFrame, agent: &str, name: &str) -> SceneAnswer {
    scene_call(
        frame,
        ferroan_scripting::scene_ids::SCENE_AGENT_SAVE_APPEARANCE,
        vec![agent.as_bytes().to_vec(), name.as_bytes().to_vec()],
    )
}

/// The same call for `osOwnerSaveAppearance`, which takes the outfit name alone
/// and reads its owner off the calling prim (`LSLSystemAPI.cs` 13267).
fn owner_save_appearance_call(frame: &TerrainFrame, name: &str) -> SceneAnswer {
    scene_call(
        frame,
        ferroan_scripting::scene_ids::SCENE_OWNER_SAVE_APPEARANCE,
        vec![name.as_bytes().to_vec()],
    )
}

fn scene_call(frame: &TerrainFrame, func: i32, texts: Vec<Vec<u8>>) -> SceneAnswer {
    scene_call_owned(
        frame,
        func,
        SceneOwner::Part(Uuid::from_u128(SAVE_APPEARANCE_PART)),
        texts,
    )
}

/// [`scene_call`] addressed at a part of the drive's choosing, which the
/// gone-host refusals need: every other drive here addresses the stored part,
/// and the pin's `m_host == null` (13266) answers only a call whose part the
/// store no longer resolves.
fn scene_call_owned(
    frame: &TerrainFrame,
    func: i32,
    owner: SceneOwner,
    texts: Vec<Vec<u8>>,
) -> SceneAnswer {
    let args = SceneArgs {
        texts,
        ..SceneArgs::default()
    };
    let (tx, rx) = mpsc::channel();
    frame
        .request(Request::ScriptScene {
            call: SceneCall {
                func,
                session: SessionId::Item(Uuid::from_u128(SAVE_APPEARANCE_ITEM)),
                owner,
                item: None,
                args,
            },
            reply: tx,
        })
        .expect("the frame is running");
    rx.recv_timeout(SAVE_APPEARANCE_WAIT)
        .expect("the frame did not answer")
}

/// The key text, the shout and the pause a delayed answer carries, naming `what`
/// in the panic for any other shape. Both refusals a save-appearance body gives
/// after its gate rode this one: `ShoutError` inside the call and
/// `UUID.Zero.ToString()` after it (`LSLSystemAPI.cs` 12204, 12208, 13268), and
/// the pin's shout leaves no sleep behind it (658-663).
fn delayed(answer: SceneAnswer, what: &str) -> (String, Option<String>, u32) {
    match answer {
        SceneAnswer::ValueDelayed {
            value,
            sleep_ms,
            shout,
        } => {
            let key = match value {
                SceneValue::Key(bytes) => String::from_utf8_lossy(&bytes).into_owned(),
                other => panic!("{what} answered {other:?}, not a key"),
            };
            (key, shout, sleep_ms)
        }
        SceneAnswer::Value(value) => {
            panic!("{what} answered the undelayed {value:?}, so no shout rode it")
        }
        other => panic!("{what} answered {other:?}, not the shape the pin's shout rides"),
    }
}
