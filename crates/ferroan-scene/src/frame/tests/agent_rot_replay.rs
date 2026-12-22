// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

//! Q482's agent-rotation recording against the pin:
//! `fixtures/script-oracle/agent-rot.txt`, written by `tools/script-oracle`
//! from a real Phlox engine on the Tranquillity pin, replayed here on the
//! Ferroan frame through the region-start path — the entry the production
//! region start runs and the entry the bridge's part owner serves (D39: the
//! frame owns the scene state, and the script thread blocks for the answer
//! while this frame thread answers its own request loop).
//!
//! The recording holds five sections, one per grant state of the script's own
//! inventory item: fresh, mask-no-granter, notrigger, trigger and absent. The
//! same script runs under all five, so the sections' answers tell the five
//! grant states apart by name — the mask refusal before the granter-zero
//! check (fresh shouts where mask-no-granter is silent), the read that
//! checks no permission at all (notrigger reads the baseline the rig wrote),
//! and the write that lands on the granter and nowhere else: the part's owner
//! is a UUID no presence carries and the watcher is seated in every section,
//! so a port that wrote the calling agent or the owner moves neither presence
//! and the granter's `rot1` does not move.
//!
//! The recording's rotation lines carry the exact f32 bits the pin's presence
//! held — the baseline the rig wrote, the rotation after the run and the
//! watcher's — and the replay compares them bit for bit through the frame's
//! own seat read, so a store that normalized, rounded or reordered anything
//! fails the compare. The script's twelve read-backs say the same values
//! through the engine's own quaternion and the exact-float formatter, byte
//! for byte against the pin's says, so the whole path — the bridge's rotation
//! argument, the handler's write and read, the answer's rotation — is
//! compared, not only the stored state. The sequence the script runs is the
//! row's arithmetic: the absolute store, the relative multiply that tells
//! `sp.Rotation * rot` from `rot * sp.Rotation` (the two orders differ in the
//! Z sign, measured on the pinned assembly), the identity short-circuit band
//! above the pin's 0.999999f threshold, the setter's `IsUsableRotation`
//! refusals (the zero, the 1e-4, the 0.0009 under the 1e-6 squared-length
//! bound and the infinite component) against the accepted 0.001 over it, and
//! the huge-but-finite 3e38 store against the relative product of two 3e38
//! rotations whose components overflow and are refused.
//!
//! The pin's rig wrote the seated granter's baseline through the presence's
//! own `Rotation` setter (`sp.Rotation = RotBaseline`), the same setter the
//! binding ports; the notrigger section's mask would refuse the binding, so
//! the replay cannot seed through the script item there. Both seated sections
//! therefore seed through a second, never-started script item on the same
//! part whose grant carries the trigger bit — a Ferroan fixture value, tied
//! before the run by the frame's own seat read against the recorded baseline
//! bits, and tied again after the run against the recorded `rot1`. What the
//! tie compares is the pin's recorded bits against what Ferroan stores
//! through the handler's write path; the rig's setter and the binding are the
//! same `turn_to` shape (usable gate plus the two writes), so the seed and
//! the run exercise one path against the pin's one path.
//!
//! The watcher is seated the way the pin's `SceneHelpers.AddScenePresence`
//! seats it: `CompleteMovement` turns a client whose `CameraAtAxis` the test
//! rig never sets — zero — to its fallback look `(0.99, 0.042, 0)`
//! (`ScenePresence.cs` 2354-2366, then `RotateToLookAt` at 2415, whose
//! yaw-only shape [`look_rotation`] ports), so the replay arrives the watcher
//! at that same direction and ties the stored bits to the recorded `rotw`
//! before and after the run.
//!
//! The recording's `terse` lines carry the entity updates both seated clients
//! receive — one per write that reaches the granter, `SendTerseUpdateToAllClients`
//! included on the writes the setter refused, the granter's own entity to
//! every active client (`ScenePresence.cs` 4199-4216). The replay's
//! observation of them is the feed, whose queue merges repeated offers for
//! one avatar into its waiting slot (`EntityUpdateQueue::enqueue`,
//! `entity_queue.rs` 389-426): with nothing dequeuing mid-run, the run's
//! eleven sends leave one waiting granter block per client, and the
//! zero-fire sections leave empty feeds. The per-write fan-out — every write
//! that reaches the granter sends, refused writes included — is drained one
//! write at a time in
//! `every_write_that_reaches_the_granter_fans_out_to_every_open_viewer`. The
//! frame's periodic pass cannot pad either observation: `LastSent::due` is
//! content-gated with no time term (`terse.rs` 206-228), the immediate send
//! stores the moved avatar's state as sent, and the feeds are drained to
//! quiescence before the run. The DEBUG_CHANNEL shouts the pin makes where
//! the mask lacks the trigger bit are recorded as `error` lines in emission
//! order beside the `said` lines, and this replay compares Ferroan's own
//! shouts against them byte for byte — channel, text and order together —
//! through the same region-start path, so a handler that refused silently,
//! shouted the wrong text, shouted on the wrong channel, or moved a shout off
//! the write that earned it fails the compare. The pin's gate order behind
//! the shout is `docs/found/Q482.md`'s.
//!
//! The rules the recording cannot carry are tested beside the replay: the
//! child granter's silence and the root's answer once the flag drops, the
//! gone part, the null item and the item the part does not hold, the
//! refused-missing-argument branches, and a granter with no viewer entry —
//! the pin's `LocalId` has no counterpart in Ferroan's model for an avatar
//! that is neither a viewer's nor an NPC's, so the write lands and the send
//! is skipped (`docs/found/Q482.md` records the gap).

use super::*;
use ferroan_scripting::{RanEvent, RegionNote, SceneArgs, SessionId};

/// The pin the recording is of (REFERENCES.md, `OpenSim-Tranquillity`).
const AGENT_ROT_PIN: &str = "7dbaf74dd6d4c520d31875b7e37a31fade29323a";

/// The longest the replay waits for the frame's say note, a feed's quiescence
/// or a fire's arrival. It is also the whole bound on a start's drain: every
/// later drive's note has to arrive inside it, since a slow host splits one
/// start over several drives (`script.region-start-slices`).
const AGENT_ROT_WAIT: Duration = Duration::from_secs(30);

/// The script item's id in the replay's stored part. The recording carries
/// none: the pin's rez posts a random item id (the tool's `RezScriptInto`),
/// and nothing in the answers depends on it — the grant hangs off it, and
/// the replay writes the section's recorded grant onto the row under this
/// id, so the compare runs under the state the pin ran.
const AGENT_ROT_SCRIPT_ITEM: u128 = 0x482_0011;

/// The seed item's id: a second script row on the same part, never started,
/// whose only use is the seated sections' baseline seed (the module doc).
const AGENT_ROT_SEED_ITEM: u128 = 0x482_0012;

/// An owner no stored part carries: the pin's null host.
const AGENT_ROT_GONE_OWNER: u128 = 0x482_0099;
/// An item the stored part does not hold: the pin's null item.
const AGENT_ROT_UNKNOWN_ITEM: u128 = 0x482_0077;

/// The section names, in recording order.
const AGENT_ROT_SECTIONS: [&str; 5] =
    ["fresh", "mask-no-granter", "notrigger", "trigger", "absent"];

/// The channel-0 say count every section's run holds: the script's twelve
/// read-backs and its done line. The script is fixed and every section runs
/// it whole — the refused sections answer the refusals through the same
/// says — so one count serves all five.
const AGENT_ROT_SAYS: usize = 13;

/// The DEBUG_CHANNEL shout counts each section's run holds: the eleven
/// writes' mask refusals, each "llSetAgentRot: script does not have
/// PERMISSION_TRIGGER_ANIMATION" through the pin's `ShoutError`
/// (`LSLSystemAPI.cs` 21150-21153), in the two sections whose mask lacks the
/// bit. The handler answers that refusal through `SceneAnswer::ValueDelayed`'s
/// shout — the pin's gate order tests the mask before the granter, so the
/// fresh section's zero granter under the empty mask still shouts — and
/// `assert_agent_rot_lines` holds Ferroan's shouted text against the
/// recording's `error` lines byte for byte, in emission order. These counts
/// are the recording's, asserted as the shape each run must hold.
const AGENT_ROT_ERRORS: [usize; 5] = [11, 0, 11, 0, 0];

/// The entity updates each seated client receives: one per write that
/// reaches the granter, the trigger section's eleven. The refused sections'
/// writes never reach the send, and the watcher's client receives the same
/// count as the granter's, `SendTerseUpdateToAllClients` walking every
/// presence (`ScenePresence.cs` 4234-4245).
const AGENT_ROT_FIRES: [usize; 5] = [0, 0, 0, 11, 0];

/// The direction the pin's `CompleteMovement` falls back to for a client
/// whose camera the test rig never set (`ScenePresence.cs` 2366: the zero
/// look and the zero velocity both fail the horizontal test, and the look
/// becomes `(0.99f, 0.042f, 0)`); `RotateToLookAt` (2298-2314) turns it to
/// the yaw-only rotation the recorded `rotw` carries. Ferroan's
/// [`look_rotation`] is that port, and the replay ties the seeded watcher's
/// stored bits to the recorded `rotw`, so a drift on either side of the
/// port fails the tie instead of passing silently.
const AGENT_ROT_WATCHER_LOOK: [f32; 3] = [0.99, 0.042, 0.0];

/// One recorded section: the grant the run ran under, the seated viewers,
/// the rotations as f32 bits, the says and shouts in order, the entity
/// updates and the queue. The part's owner and position and the section's
/// script hash are checked in the parse and not kept: the hash tie is the
/// line's own compare, and neither the owner nor the position enters an
/// answer.
struct AgentRotSection {
    name: String,
    part: Uuid,
    grant_granter: Uuid,
    grant_mask: i32,
    /// The section seats the granter: the baseline, rot1 and the granter's
    /// viewer line are there, and the replay seeds the presence from them.
    seated: bool,
    granter_at: [f32; 3],
    watcher_at: [f32; 3],
    watcher: Uuid,
    baseline: Option<[u32; 4]>,
    rot1: Option<[u32; 4]>,
    rotw: [u32; 4],
    says: Vec<Vec<u8>>,
    errors: Vec<Vec<u8>>,
    /// The channel-0 says and the DEBUG_CHANNEL shouts together, in the
    /// recording's own emission order, as `(channel, bytes)`. `says` and
    /// `errors` carry the two streams apart for the count assertions; this
    /// one carries the interleaving, so `assert_agent_rot_lines` can hold
    /// Ferroan's whole run against the pin's line by line — channel, text and
    /// order together — rather than each stream on its own.
    lines: Vec<(i32, Vec<u8>)>,
    fires: Vec<(Uuid, Uuid, u32)>,
    queue: Option<usize>,
}

/// The recording and its script input, every tie checked: the digest over
/// the recording, the pin, the engine, the script hash per section, and the
/// shape — five sections in the order the oracle runs them, each with its
/// say, shout and fire counts, an empty queue, the seated sections'
/// baseline-and-rot1 pair and every section's watcher rotation.
struct AgentRotRecording {
    script: &'static str,
    sections: Vec<AgentRotSection>,
}

impl AgentRotRecording {
    fn section(&self, name: &str) -> &AgentRotSection {
        self.sections
            .iter()
            .find(|section| section.name == name)
            .unwrap_or_else(|| panic!("the recording holds no {name} section"))
    }
}

fn agent_rot_recording() -> AgentRotRecording {
    let text = include_str!("../../../../../fixtures/script-oracle/agent-rot.txt");
    let digest = include_str!("../../../../../fixtures/script-oracle/agent-rot.sha256");
    assert_eq!(
        agent_rot_sha256(text.as_bytes()),
        digest.trim(),
        "the digest does not cover the recording"
    );
    let script = include_str!("../../../../../fixtures/script-oracle/agent-rot.lsl");
    let script_hash = agent_rot_sha256(script.as_bytes());

    let mut sections: Vec<AgentRotSection> = Vec::new();
    for line in text.lines() {
        let mut words = line.split(' ');
        match words.next() {
            Some("pin") => {
                assert_eq!(
                    words.next(),
                    Some(AGENT_ROT_PIN),
                    "agent-rot.txt is not the recording at the pin"
                );
                assert!(words.next().is_none(), "a pin line has extra words");
            }
            Some("section") => {
                let name = words
                    .next()
                    .unwrap_or_else(|| panic!("a section line has no name"));
                assert!(words.next().is_none(), "a section line has extra words");
                sections.push(AgentRotSection {
                    name: name.to_owned(),
                    part: Uuid::nil(),
                    grant_granter: Uuid::nil(),
                    grant_mask: 0,
                    seated: false,
                    granter_at: [0.0; 3],
                    watcher_at: [0.0; 3],
                    watcher: Uuid::nil(),
                    baseline: None,
                    rot1: None,
                    rotw: [0; 4],
                    says: Vec::new(),
                    errors: Vec::new(),
                    lines: Vec::new(),
                    fires: Vec::new(),
                    queue: None,
                });
            }
            Some("engine") => {
                assert_eq!(
                    words.next(),
                    Some("InWorldz.Phlox"),
                    "agent-rot.txt was not recorded on the pinned Phlox engine"
                );
                assert!(words.next().is_none(), "an engine line has extra words");
            }
            Some("script") => {
                let hash = words
                    .next()
                    .unwrap_or_else(|| panic!("a script line has no hash"));
                assert_eq!(
                    hash, script_hash,
                    "an agent-rot.txt section is not the recording of agent-rot.lsl"
                );
                assert!(words.next().is_none(), "a script line has extra words");
            }
            Some("part") => {
                let section = current_agent_rot_section(&mut sections);
                section.part = agent_rot_uuid(&mut words, "a part line");
                assert_eq!(words.next(), Some("owner"), "a part line has no owner");
                let owner = agent_rot_uuid(&mut words, "a part line");
                assert_ne!(owner, Uuid::nil(), "the recording's part has no owner");
                assert_eq!(words.next(), Some("at"), "a part line has no position");
                agent_rot_triple(&mut words, "a part line");
            }
            Some("grant") => {
                let section = current_agent_rot_section(&mut sections);
                section.grant_granter = agent_rot_uuid(&mut words, "a grant line");
                let mask = words
                    .next()
                    .unwrap_or_else(|| panic!("a grant line has no mask"));
                section.grant_mask = mask.parse().unwrap_or_else(|error| {
                    panic!("a grant mask is not a number: {mask}: {error}")
                });
                assert!(words.next().is_none(), "a grant line has extra words");
            }
            Some("viewer") => {
                let section = current_agent_rot_section(&mut sections);
                let who = agent_rot_uuid(&mut words, "a viewer line");
                assert_eq!(words.next(), Some("at"), "a viewer line has no position");
                let at = agent_rot_triple(&mut words, "a viewer line");
                if section.watcher.is_nil() {
                    section.watcher = who;
                    section.watcher_at = at;
                } else {
                    // The granter's own viewer line, which the rig writes
                    // only where the section seats it.
                    assert!(!section.seated, "a section records a third viewer");
                    assert_ne!(
                        who, section.watcher,
                        "a section records the same viewer twice"
                    );
                    assert_eq!(
                        who, section.grant_granter,
                        "the seated viewer is not the grant's granter"
                    );
                    section.seated = true;
                    section.granter_at = at;
                }
            }
            Some("said") => {
                let channel: i32 = words
                    .next()
                    .expect("a said line has no channel")
                    .parse()
                    .expect("the said channel is a number");
                let bytes = agent_rot_hex_decode(words.next().expect("a said line has no hex"));
                assert!(words.next().is_none(), "a said line has extra words");
                assert_eq!(channel, 0, "the recording holds a say on channel {channel}");
                let section = current_agent_rot_section(&mut sections);
                section.lines.push((channel, bytes.clone()));
                section.says.push(bytes);
            }
            Some("error") => {
                let bytes = agent_rot_hex_decode(words.next().expect("an error line has no hex"));
                assert!(words.next().is_none(), "an error line has extra words");
                let section = current_agent_rot_section(&mut sections);
                section.lines.push((DEBUG_CHANNEL, bytes.clone()));
                section.errors.push(bytes);
            }
            Some("terse") => {
                let section = current_agent_rot_section(&mut sections);
                let client = agent_rot_uuid(&mut words, "a terse line");
                let entity = agent_rot_uuid(&mut words, "a terse line");
                let flags = words
                    .next()
                    .unwrap_or_else(|| panic!("a terse line has no flags"));
                let flags: u32 = flags.parse().unwrap_or_else(|error| {
                    panic!("a terse line's flags are not a number: {flags}: {error}")
                });
                assert!(words.next().is_none(), "a terse line has extra words");
                section.fires.push((client, entity, flags));
            }
            Some("baseline") => {
                let section = current_agent_rot_section(&mut sections);
                assert!(
                    section.baseline.is_none(),
                    "a section records two baselines"
                );
                section.baseline = Some(agent_rot_quat(&mut words, "a baseline line"));
            }
            Some("rot1") => {
                let section = current_agent_rot_section(&mut sections);
                assert!(section.rot1.is_none(), "a section records two rot1 lines");
                section.rot1 = Some(agent_rot_quat(&mut words, "a rot1 line"));
            }
            Some("rotw") => {
                let section = current_agent_rot_section(&mut sections);
                assert_eq!(section.rotw, [0; 4], "a section records two rotw lines");
                section.rotw = agent_rot_quat(&mut words, "a rotw line");
            }
            Some("queue") => {
                let count: usize = words
                    .next()
                    .expect("a queue line has no count")
                    .parse()
                    .expect("the queue count is a number");
                assert!(words.next().is_none(), "a queue line has extra words");
                current_agent_rot_section(&mut sections).queue = Some(count);
            }
            _ => panic!("unknown line in agent-rot.txt: {line}"),
        }
    }

    assert_eq!(
        sections.len(),
        AGENT_ROT_SECTIONS.len(),
        "the recording holds {} sections",
        sections.len()
    );
    let names: Vec<&str> = sections.iter().map(|s| s.name.as_str()).collect();
    assert_eq!(
        names, AGENT_ROT_SECTIONS,
        "the recording's sections are not the five grant states"
    );
    for (index, section) in sections.iter().enumerate() {
        assert_eq!(
            section.says.len(),
            AGENT_ROT_SAYS,
            "the {} section recorded {} says, not {}",
            section.name,
            section.says.len(),
            AGENT_ROT_SAYS
        );
        assert_eq!(
            section.errors.len(),
            AGENT_ROT_ERRORS[index],
            "the {} section recorded {} shouts, not {}",
            section.name,
            section.errors.len(),
            AGENT_ROT_ERRORS[index]
        );
        assert_eq!(
            section.queue,
            Some(0),
            "the {} section left events in the queue",
            section.name
        );
        assert!(
            !section.watcher.is_nil(),
            "the {} section seats no watcher",
            section.name
        );
        assert_ne!(
            section.rotw, [0; 4],
            "the {} section recorded no watcher rotation",
            section.name
        );
        // The entity updates: the granter's client first (a seated section
        // only), then the watcher's, each one per write that reached the
        // granter, and every fire about the granter's presence — the moved
        // avatar, `SendTerseUpdateToAgent`'s `this` (`ScenePresence.cs`
        // 4199-4216) — never the client's own unless the client is the
        // granter's.
        let fires = AGENT_ROT_FIRES[index];
        let granter_client_fires = section
            .fires
            .iter()
            .filter(|(client, _, _)| *client == section.grant_granter)
            .count();
        let watcher_client_fires = section
            .fires
            .iter()
            .filter(|(client, _, _)| *client == section.watcher)
            .count();
        assert_eq!(
            granter_client_fires,
            if section.seated { fires } else { 0 },
            "the {} section's granter client holds {} entity updates, not {}",
            section.name,
            granter_client_fires,
            if section.seated { fires } else { 0 }
        );
        assert_eq!(
            watcher_client_fires, fires,
            "the {} section's watcher client holds {} entity updates, not {}",
            section.name, watcher_client_fires, fires
        );
        assert_eq!(
            section.fires.len(),
            granter_client_fires + watcher_client_fires,
            "the {} section holds a fire from another client",
            section.name
        );
        assert!(
            section
                .fires
                .iter()
                .all(|(_, entity, _)| *entity == section.grant_granter),
            "the {} section's fires are not about the granter",
            section.name
        );
        // Every fire's flags are the pin's one update set, the same word on
        // every line of every section: `SendTerseUpdateToAgent`'s
        // Position|Rotation|Velocity|Acceleration|AngularVelocity
        // (`ScenePresence.cs` 4210-4213).
        let flag_sets: std::collections::HashSet<u32> =
            section.fires.iter().map(|(_, _, flags)| *flags).collect();
        assert!(
            flag_sets.len() <= 1,
            "the {} section's fires disagree on flags",
            section.name
        );
        // The seated sections' rotation trio: the baseline the rig wrote and
        // the rotation the run left; the unseated three answer neither line.
        match (section.seated, &section.baseline, &section.rot1) {
            (true, Some(_), Some(_)) => {}
            (false, None, None) => {}
            _ => panic!(
                "the {} section's seated state does not carry its rotation lines",
                section.name
            ),
        }
        if section.name == "notrigger" {
            assert_eq!(
                section.baseline, section.rot1,
                "the notrigger section's refused run moved the granter"
            );
        }
    }
    AgentRotRecording { script, sections }
}

/// The section the parse is filling: every line but `pin` belongs to the
/// section above it, and any other line before a section fails the test.
fn current_agent_rot_section(sections: &mut [AgentRotSection]) -> &mut AgentRotSection {
    sections
        .last_mut()
        .expect("an agent-rot.txt line before any section")
}

/// One stored part for the replay: the recorded part under the recorded
/// uuid, holding the script item under the replay's own id with the
/// section's recorded grant, and — where the section seeds one — the seed
/// item under the seed id with the trigger grant. The item's asset-type
/// column carries the pin's `GetInventorySelf` literal 10
/// (`TaskInventoryItem.Type`, `LSLSystemAPI.cs` 544 at Pin10, the one column
/// the grant gate reads, `stored_scene.rs`'s `script_item_grant`); the gate
/// reads no other column, so the inventory type stays the blank default and
/// the ids are the replay's own because the recording carries none (the
/// pin's rez posts random item ids). Nothing else here restates a pin value:
/// the seed item's grant is a fixture value the module doc ties.
fn agent_rot_part(section: &AgentRotSection, with_seed: bool) -> ObjectPart {
    let mut part = crate::xml::blank_part();
    part.uuid = section.part;
    let mut script = crate::xml::blank_item(1);
    script.item_id = Uuid::from_u128(AGENT_ROT_SCRIPT_ITEM);
    script.asset_type = 10;
    script.running = true;
    script.perms_granter = section.grant_granter;
    script.perms_mask = section.grant_mask;
    part.items.push(script);
    if with_seed {
        let mut seed = crate::xml::blank_item(1);
        seed.item_id = Uuid::from_u128(AGENT_ROT_SEED_ITEM);
        seed.asset_type = 10;
        seed.running = true;
        seed.perms_granter = section.grant_granter;
        seed.perms_mask = PERM_TRIGGER_ANIMATION;
        part.items.push(seed);
    }
    part
}

/// A frame holding one group with the given parts, as the animation
/// replay's.
fn agent_rot_frame(parts: Vec<ObjectPart>) -> TerrainFrame {
    TerrainFrame::with_objects(
        None,
        Arc::new(vec![ObjectGroup {
            from_item_id: Uuid::nil(),
            rez_parameter: None,
            parts,
        }]),
        None,
    )
    .unwrap()
}

/// The region start of the section's script through the frame, as the
/// animation replay's: the answer's says and the whole run's. The answer
/// carries the first drive's says, and a drive is bounded, so on a slow host
/// the run splits over several drives; this waits for the `state_entry`
/// completion rather than reading the first drive as the whole start.
fn start_agent_rot_script(
    frame: &TerrainFrame,
    part: Uuid,
    source: &str,
) -> (Vec<HostSay>, Vec<HostSay>) {
    let item = RegionScriptItem {
        item_id: Uuid::from_u128(AGENT_ROT_SCRIPT_ITEM),
        part_id: part,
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
    let answer = match outcome {
        RegionScriptOutcome::Started { says, .. } => says,
        other => panic!("the section did not start: {other:?}"),
    };
    let mut run: Vec<HostSay> = Vec::new();
    let mut finished = false;
    let deadline = Instant::now() + AGENT_ROT_WAIT;
    while !finished {
        let left = deadline.saturating_duration_since(Instant::now());
        match rx.recv_timeout(left) {
            Ok(RegionNote::Says(says)) => run.extend(says),
            Ok(RegionNote::Ran(ran)) => {
                finished = ran
                    .iter()
                    .any(|&(event, ran_ok)| event == RanEvent::StateEntry && ran_ok)
            }
            Ok(other) => panic!("the sink got {other:?}"),
            Err(error) => panic!(
                "the section's start did not finish within {AGENT_ROT_WAIT:?}: {error}, \
                 after {} said lines",
                run.len()
            ),
        }
    }
    (answer, run)
}

/// Ferroan's whole run against the recording's emission order, line by line:
/// the channel, the text and the order are all the pin's. A channel-0 say is
/// the pin's `said` line and a DEBUG_CHANNEL shout is its `error` line, so a
/// handler that refused the mask silently, shouted the wrong text, shouted on
/// the wrong channel, or moved a shout off the write that earned it fails
/// here by position. The recording's lines are self-describing (the script's
/// own r-tags and the pin's `Script error: ` prefix), so the index names a
/// failure well enough to read.
fn assert_agent_rot_lines(what: &str, got: &[HostSay], recorded: &[(i32, Vec<u8>)]) {
    assert_eq!(
        got.len(),
        recorded.len(),
        "the {what} section said and shouted {} lines, the pin recorded {}",
        got.len(),
        recorded.len()
    );
    for (index, (say, (want_channel, want))) in got.iter().zip(recorded).enumerate() {
        assert_eq!(
            say.channel, *want_channel,
            "line {index} of the {what} section: Ferroan said on channel {}, the pin recorded channel {}",
            say.channel, want_channel
        );
        assert_eq!(
            &say.message,
            want,
            "line {index} of the {what} section: Ferroan says {:?}, the pin recorded {:?}",
            String::from_utf8_lossy(&say.message),
            String::from_utf8_lossy(want)
        );
    }
}

/// One scene call on the frame's request channel — the bridge's own shape —
/// and the answer the frame's loop gave, as the animation replay's.
fn agent_rot_scene_call(frame: &TerrainFrame, call: SceneCall) -> SceneAnswer {
    let (tx, rx) = mpsc::channel();
    frame
        .request(Request::ScriptScene { call, reply: tx })
        .expect("the frame is running");
    rx.recv_timeout(AGENT_ROT_WAIT)
        .expect("the frame did not answer")
}

/// A gated call under the given part and item, with the function and the
/// argument block the handler reads.
fn agent_rot_call(
    func: i32,
    part: Uuid,
    item: Option<Uuid>,
    rotations: Vec<[f32; 4]>,
    ints: Vec<i32>,
) -> SceneCall {
    SceneCall {
        func,
        session: SessionId::Item(Uuid::nil()),
        owner: SceneOwner::Part(part),
        item,
        args: SceneArgs {
            rotations,
            ints,
            ..SceneArgs::default()
        },
    }
}

/// The seat read of one agent's pose, through the frame's request channel.
/// The return type is named by path: the tests module carries a `Seat` of
/// its own (the sit-target record), and a bare `Seat` here resolves to that
/// one, not to the frame's.
fn agent_rot_seat(frame: &TerrainFrame, agent: Uuid, what: &str) -> super::super::Seat {
    frame
        .seated(agent)
        .unwrap()
        .blocking_wait()
        .unwrap()
        .unwrap_or_else(|| panic!("the replay holds no presence for {what}"))
}

/// The rotation a tie expects: the recorded bits read back as floats.
fn agent_rot_bits(bits: [u32; 4]) -> [f32; 4] {
    bits.map(f32::from_bits)
}

/// The feeds drained to quiescence before the run: the arrival burst and the
/// seed's own offer leave the feeds first, so what the run leaves is the
/// run's alone. Two consecutive empty drains end the wait, under the shared
/// bound — a single drain pass is not a sync point.
fn agent_rot_quiesce(frame: &TerrainFrame, feeds: &[&ViewerFeed], deadline: Instant) {
    let mut quiet = 0;
    while quiet < 2 {
        wait_frames(frame, 2);
        let drained: usize = feeds.iter().map(|feed| feed.take_terse(0).len()).sum();
        quiet = if drained == 0 { quiet + 1 } else { 0 };
        assert!(
            Instant::now() < deadline,
            "the feeds never went quiet: the last round drained {drained} blocks"
        );
    }
}

/// One agent's terse blocks in a feed, counted: the feed is drained in a
/// bounded loop until the wanted count is present or the wait bound hits.
/// Every block a feed holds in the replay is about the granter — the send
/// names the moved avatar, and the granter is the only mover — so the filter
/// is the granter's local id in both feeds.
fn wait_agent_rot_blocks(
    feed: &ViewerFeed,
    local_id: u32,
    want: usize,
    what: &str,
) -> Vec<[u8; crate::terse::AVATAR_TERSE_LEN]> {
    let mut mine = Vec::new();
    let deadline = Instant::now() + AGENT_ROT_WAIT;
    while mine.len() < want {
        for block in feed.take_terse(0) {
            if local_ids(&[block]) == [local_id] {
                mine.push(block);
            }
        }
        if mine.len() >= want {
            return mine;
        }
        assert!(
            Instant::now() < deadline,
            "the {what} feed held {} granter terse blocks, not {want}",
            mine.len()
        );
        std::thread::sleep(Duration::from_millis(5));
    }
    mine
}

/// One section's whole replay: the part under the recorded grant, the
/// watcher seated the way the pin's rig seats it and tied to the recorded
/// `rotw`, the granter seated and seeded where the section seats one, the
/// feeds quiesced, the script run through the region-start path, the says
/// against the recording, the granter's and the watcher's rotations bit for
/// bit against the recorded lines, and the one merged waiting block each
/// feed holds against the recorded fires.
fn run_agent_rot_section(recording: &AgentRotRecording, name: &str) {
    let section = recording.section(name);
    let index = AGENT_ROT_SECTIONS
        .iter()
        .position(|s| *s == name)
        .unwrap_or_else(|| panic!("{name} is not a recording section"));
    let fires = AGENT_ROT_FIRES[index];
    let deadline = Instant::now() + AGENT_ROT_WAIT;
    let frame = agent_rot_frame(vec![agent_rot_part(section, section.seated)]);

    // The watcher, as every section seats it: attached, logged in at its
    // recorded position, arrived at the pin rig's fallback look, and tied to
    // the recorded rotation before the run.
    let (_, watcher_feed) = {
        let (local_id, feed, _) = attach(&frame, section.watcher);
        login(&frame, section.watcher, pose_at(section.watcher_at));
        frame
            .arrive(
                section.watcher,
                pose_at(section.watcher_at),
                AGENT_ROT_WATCHER_LOOK,
            )
            .unwrap()
            .blocking_wait()
            .unwrap();
        assert_eq!(
            agent_rot_seat(&frame, section.watcher, "the watcher")
                .pose
                .rotation,
            agent_rot_bits(section.rotw),
            "the {} section's watcher seed does not carry the recorded rotw",
            name
        );
        (local_id, feed)
    };

    // The seated granter: attached, logged in and rooted, then seeded to the
    // recorded baseline through the seed item — the module doc's tie.
    let granter = if section.seated {
        let baseline = section
            .baseline
            .expect("a seated section carries its baseline");
        let (local_id, feed) = {
            let (local_id, feed, _) = attach(&frame, section.grant_granter);
            login(&frame, section.grant_granter, pose_at(section.granter_at));
            reuse(&frame, section.grant_granter);
            (local_id, feed)
        };
        let seed = agent_rot_scene_call(
            &frame,
            agent_rot_call(
                SCENE_SET_AGENT_ROT,
                section.part,
                Some(Uuid::from_u128(AGENT_ROT_SEED_ITEM)),
                vec![agent_rot_bits(baseline)],
                vec![0],
            ),
        );
        assert_eq!(
            seed,
            SceneAnswer::Value(SceneValue::Void),
            "the {} section's seed was not answered",
            name
        );
        assert_eq!(
            agent_rot_seat(&frame, section.grant_granter, "the granter")
                .pose
                .rotation,
            agent_rot_bits(baseline),
            "the {} section's seed does not carry the recorded baseline",
            name
        );
        (local_id, feed)
    } else {
        // The unseated sections hold no presence under the granter UUID;
        // that is the section's point.
        (0, frame.new_feed())
    };

    // The arrival burst and the seed's offer, drained to quiescence.
    let feeds: &[&ViewerFeed] = if section.seated {
        &[&granter.1, &watcher_feed]
    } else {
        &[&watcher_feed]
    };
    agent_rot_quiesce(&frame, feeds, deadline);

    let (answer, run) = start_agent_rot_script(&frame, section.part, recording.script);
    // The answer is the run's head: the first drive's says, in order.
    assert!(
        run.starts_with(&answer),
        "the {name} section's answer is not the head of its run: the answer holds {} lines, the run {}",
        answer.len(),
        run.len()
    );
    assert_agent_rot_lines(name, &run, &section.lines);

    if section.seated {
        assert_eq!(
            agent_rot_seat(&frame, section.grant_granter, "the granter")
                .pose
                .rotation,
            agent_rot_bits(section.rot1.expect("a seated section carries rot1")),
            "the {} section left a different granter rotation",
            name
        );
    }
    assert_eq!(
        agent_rot_seat(&frame, section.watcher, "the watcher")
            .pose
            .rotation,
        agent_rot_bits(section.rotw),
        "the {} section's watcher rotation moved during the run",
        name
    );

    // The fires: the feed's queue merges repeated offers for one avatar into
    // its waiting slot (`EntityUpdateQueue::enqueue`, `entity_queue.rs`
    // 389-426), and nothing dequeues mid-run, so the run's sends leave one
    // waiting granter block per client where the recording carries fires,
    // and an empty feed where it does not. The per-write fan-out — every
    // write that reaches the granter sends, refused writes included — is
    // drained one write at a time in
    // `every_write_that_reaches_the_granter_fans_out_to_every_open_viewer`.
    let expect = usize::from(fires > 0);
    if section.seated {
        let blocks = granter.1.take_terse(0);
        assert_eq!(
            blocks.len(),
            expect,
            "the {} section's granter feed holds {} blocks, the recording's fires leave {}",
            name,
            blocks.len(),
            expect
        );
        if expect > 0 {
            assert_eq!(
                local_ids(&blocks),
                vec![granter.0],
                "the {} section's granter feed holds a block that is not the granter's",
                name
            );
        }
    }
    let blocks = watcher_feed.take_terse(0);
    assert_eq!(
        blocks.len(),
        expect,
        "the {} section's watcher feed holds {} blocks, the recording's fires leave {}",
        name,
        blocks.len(),
        expect
    );
    if expect > 0 {
        assert_eq!(
            local_ids(&blocks),
            vec![granter.0],
            "the {} section's watcher feed holds a block that is not about the granter",
            name
        );
    }
}

/// The five sections, one test each, so a failure names its grant state.
#[test]
fn the_fresh_section_matches_the_phlox_recording() {
    let recording = agent_rot_recording();
    run_agent_rot_section(&recording, "fresh");
}

#[test]
fn the_mask_no_granter_section_matches_the_phlox_recording() {
    let recording = agent_rot_recording();
    run_agent_rot_section(&recording, "mask-no-granter");
}

#[test]
fn the_notrigger_section_matches_the_phlox_recording() {
    let recording = agent_rot_recording();
    run_agent_rot_section(&recording, "notrigger");
}

#[test]
fn the_trigger_section_matches_the_phlox_recording() {
    let recording = agent_rot_recording();
    run_agent_rot_section(&recording, "trigger");
}

#[test]
fn the_absent_section_matches_the_phlox_recording() {
    let recording = agent_rot_recording();
    run_agent_rot_section(&recording, "absent");
}

// ── The rules the recording cannot carry ─────────────────────────────────────

/// The child granter (the pin's `IsChildAgent` checks at `LSLSystemAPI.cs`
/// 21158-21159 and 22320-22321): every call answers the pin's silent branch
/// or the identity, the granter's rotation stands still and no entity update
/// goes out — while the same write on the same part answers the root once
/// the flag drops. The trigger section is the rig on purpose: its mask
/// carries the trigger bit, so the calls reach their own child gates instead
/// of dying at the mask gate first.
#[test]
fn a_child_granter_answers_the_pins_silence() {
    let recording = agent_rot_recording();
    let section = recording.section("trigger");
    let deadline = Instant::now() + AGENT_ROT_WAIT;
    let frame = agent_rot_frame(vec![agent_rot_part(section, true)]);
    let baseline = agent_rot_bits(section.baseline.expect("seated"));
    let (granter_local, granter_feed) = {
        let (local_id, feed, _) = attach(&frame, section.grant_granter);
        login(&frame, section.grant_granter, pose_at(section.granter_at));
        reuse(&frame, section.grant_granter);
        let seed = agent_rot_scene_call(
            &frame,
            agent_rot_call(
                SCENE_SET_AGENT_ROT,
                section.part,
                Some(Uuid::from_u128(AGENT_ROT_SEED_ITEM)),
                vec![baseline],
                vec![0],
            ),
        );
        assert_eq!(seed, SceneAnswer::Value(SceneValue::Void));
        assert_eq!(
            agent_rot_seat(&frame, section.grant_granter, "the granter")
                .pose
                .rotation,
            baseline,
            "the seed does not carry the recorded baseline"
        );
        (local_id, feed)
    };
    let (_, watcher_feed, _) = attach(&frame, section.watcher);
    login(&frame, section.watcher, pose_at(section.watcher_at));
    frame
        .arrive(
            section.watcher,
            pose_at(section.watcher_at),
            AGENT_ROT_WATCHER_LOOK,
        )
        .unwrap()
        .blocking_wait()
        .unwrap();
    agent_rot_quiesce(&frame, &[&granter_feed, &watcher_feed], deadline);

    let item = Uuid::from_u128(AGENT_ROT_SCRIPT_ITEM);
    let call = |func: i32| agent_rot_call(func, section.part, Some(item), vec![baseline], vec![0]);

    frame.set_child(section.grant_granter, true).unwrap();
    assert_eq!(
        agent_rot_scene_call(&frame, call(SCENE_SET_AGENT_ROT)),
        SceneAnswer::Value(SceneValue::Void),
        "the child granter's set did not answer the pin's silence"
    );
    assert_eq!(
        agent_rot_scene_call(&frame, call(SCENE_GET_AGENT_ROT)),
        SceneAnswer::Value(SceneValue::Rotation([0.0, 0.0, 0.0, 1.0])),
        "the child granter's read did not answer the identity"
    );
    assert_eq!(
        agent_rot_seat(&frame, section.grant_granter, "the granter")
            .pose
            .rotation,
        baseline,
        "the child's refused write moved the granter"
    );
    assert!(
        granter_feed.take_terse(0).is_empty() && watcher_feed.take_terse(0).is_empty(),
        "the child's refused writes sent entity updates"
    );

    frame.set_child(section.grant_granter, false).unwrap();
    let turned = [0.0_f32, 0.0, 0.5, 0.866_025_4];
    assert_eq!(
        agent_rot_scene_call(
            &frame,
            agent_rot_call(
                SCENE_SET_AGENT_ROT,
                section.part,
                Some(item),
                vec![turned],
                vec![0],
            ),
        ),
        SceneAnswer::Value(SceneValue::Void),
        "the root's set did not answer"
    );
    assert_eq!(
        agent_rot_scene_call(
            &frame,
            agent_rot_call(
                SCENE_GET_AGENT_ROT,
                section.part,
                Some(item),
                vec![],
                vec![]
            ),
        ),
        SceneAnswer::Value(SceneValue::Rotation(turned)),
        "the root's read did not answer the stored rotation"
    );
    assert_eq!(
        agent_rot_seat(&frame, section.grant_granter, "the granter")
            .pose
            .rotation,
        turned,
        "the root's write did not land"
    );
    let blocks = wait_agent_rot_blocks(&granter_feed, granter_local, 1, "the root write");
    assert_eq!(
        blocks.len(),
        1,
        "the root's write sent extra entity updates"
    );
    assert_eq!(
        wait_agent_rot_blocks(&watcher_feed, granter_local, 1, "the root write").len(),
        1,
        "the root's write did not reach the watcher"
    );
}

/// The pin's null host, null item and absent presence, on the frame's own
/// request channel: the set answers the pin's silent branch and changes
/// nothing, the read answers the identity. The gone part is the null host —
/// no stored part under the owner's uuid — and the unknown item is the item
/// the part does not hold. The granter is seated and seeded first, so the
/// identity answers come from the gates and not from a missing presence, and
/// the tie says the refusals moved nothing.
#[test]
fn the_gone_part_and_the_unknown_item_answer_the_pins_refusals() {
    let recording = agent_rot_recording();
    let section = recording.section("trigger");
    let deadline = Instant::now() + AGENT_ROT_WAIT;
    let frame = agent_rot_frame(vec![agent_rot_part(section, true)]);
    let baseline = agent_rot_bits(section.baseline.expect("seated"));
    let (_, granter_feed) = {
        let (_, feed, _) = attach(&frame, section.grant_granter);
        login(&frame, section.grant_granter, pose_at(section.granter_at));
        reuse(&frame, section.grant_granter);
        let seed = agent_rot_scene_call(
            &frame,
            agent_rot_call(
                SCENE_SET_AGENT_ROT,
                section.part,
                Some(Uuid::from_u128(AGENT_ROT_SEED_ITEM)),
                vec![baseline],
                vec![0],
            ),
        );
        assert_eq!(seed, SceneAnswer::Value(SceneValue::Void));
        assert_eq!(
            agent_rot_seat(&frame, section.grant_granter, "the granter")
                .pose
                .rotation,
            baseline,
            "the seed does not carry the recorded baseline"
        );
        (0, feed)
    };
    agent_rot_quiesce(&frame, &[&granter_feed], deadline);
    let item = Uuid::from_u128(AGENT_ROT_SCRIPT_ITEM);
    let gone_owner = Uuid::from_u128(AGENT_ROT_GONE_OWNER);
    let unknown_item = Uuid::from_u128(AGENT_ROT_UNKNOWN_ITEM);

    // The gone part: an owner no stored part carries. The pin's `item` is
    // null on the missing part's own lookup (21144-21147).
    assert_eq!(
        agent_rot_scene_call(
            &frame,
            SceneCall {
                owner: SceneOwner::Part(gone_owner),
                ..agent_rot_call(
                    SCENE_SET_AGENT_ROT,
                    section.part,
                    Some(item),
                    vec![[1.0_f32, 0.0, 0.0, 0.0]],
                    vec![0],
                )
            },
        ),
        SceneAnswer::Value(SceneValue::Void),
        "the gone part's set did not answer the pin's silence"
    );
    assert_eq!(
        agent_rot_scene_call(
            &frame,
            SceneCall {
                owner: SceneOwner::Part(gone_owner),
                ..agent_rot_call(
                    SCENE_GET_AGENT_ROT,
                    section.part,
                    Some(item),
                    vec![],
                    vec![]
                )
            },
        ),
        SceneAnswer::Value(SceneValue::Rotation([0.0, 0.0, 0.0, 1.0])),
        "the gone part's read did not answer the identity"
    );

    // The item the part does not hold: the pin's null item.
    assert_eq!(
        agent_rot_scene_call(
            &frame,
            agent_rot_call(
                SCENE_SET_AGENT_ROT,
                section.part,
                Some(unknown_item),
                vec![[1.0_f32, 0.0, 0.0, 0.0]],
                vec![0],
            ),
        ),
        SceneAnswer::Value(SceneValue::Void),
        "the unknown item's set did not answer the pin's silence"
    );
    assert_eq!(
        agent_rot_scene_call(
            &frame,
            agent_rot_call(
                SCENE_GET_AGENT_ROT,
                section.part,
                Some(unknown_item),
                vec![],
                vec![],
            ),
        ),
        SceneAnswer::Value(SceneValue::Rotation([0.0, 0.0, 0.0, 1.0])),
        "the unknown item's read did not answer the identity"
    );

    // The rezzed drive's null item: the handler reads `None` as the pin's
    // null item, the animation handlers' silent branch.
    assert_eq!(
        agent_rot_scene_call(
            &frame,
            agent_rot_call(
                SCENE_SET_AGENT_ROT,
                section.part,
                None,
                vec![[1.0_f32, 0.0, 0.0, 0.0]],
                vec![0]
            ),
        ),
        SceneAnswer::Value(SceneValue::Void),
        "the null item's set did not answer the pin's silence"
    );
    assert_eq!(
        agent_rot_scene_call(
            &frame,
            agent_rot_call(SCENE_GET_AGENT_ROT, section.part, None, vec![], vec![]),
        ),
        SceneAnswer::Value(SceneValue::Rotation([0.0, 0.0, 0.0, 1.0])),
        "the null item's read did not answer the identity"
    );

    // The stored rotation never moved under any of the three refusals, and
    // no feed holds a block any of them sent.
    assert_eq!(
        agent_rot_seat(&frame, section.grant_granter, "the granter")
            .pose
            .rotation,
        baseline,
        "a refusal moved the granter's stored rotation"
    );
    assert!(
        granter_feed.take_terse(0).is_empty(),
        "a refusal sent an entity update"
    );
}

/// The two refused-missing-argument branches: the trampoline cannot produce
/// them (the marker's `args=ri` rides every call, and the engine's own type
/// check answers a wrong-typed argument), so the handler refuses them on the
/// frame's request channel rather than read a zero — the same internal shape
/// `llStartAnimation`'s missing name answers. No presence is needed: the
/// refusals come after the gate and the mask, both of which the trigger
/// section's part carries.
#[test]
fn a_call_without_its_arguments_is_refused() {
    let recording = agent_rot_recording();
    let section = recording.section("trigger");
    let frame = agent_rot_frame(vec![agent_rot_part(section, false)]);
    let item = Uuid::from_u128(AGENT_ROT_SCRIPT_ITEM);
    assert_eq!(
        agent_rot_scene_call(
            &frame,
            agent_rot_call(
                SCENE_SET_AGENT_ROT,
                section.part,
                Some(item),
                vec![],
                vec![0]
            ),
        ),
        SceneAnswer::Failed("llSetAgentRot arrived without its rotation".into()),
        "the call without its rotation was not refused"
    );
    assert_eq!(
        agent_rot_scene_call(
            &frame,
            agent_rot_call(
                SCENE_SET_AGENT_ROT,
                section.part,
                Some(item),
                vec![[0.0; 4]],
                vec![],
            ),
        ),
        SceneAnswer::Failed("llSetAgentRot arrived without its relative flag".into()),
        "the call without its relative flag was not refused"
    );
}

/// A granter with no viewer entry and no NPC seat: the pin's presence has a
/// `LocalId` every send names, and Ferroan's model gives an avatar one only
/// through its viewer or its seat (`docs/found/Q482.md` records the gap), so
/// the write lands on the stored pose and the send is skipped — no feed
/// holds an offer for it. The watcher beside the granter proves the skip is
/// the granter's and not a stopped fan-out.
#[test]
fn a_granter_without_a_viewer_takes_the_write_and_sends_nothing() {
    let recording = agent_rot_recording();
    let section = recording.section("trigger");
    let deadline = Instant::now() + AGENT_ROT_WAIT;
    let frame = agent_rot_frame(vec![agent_rot_part(section, false)]);
    // The watcher, attached, so a fan-out would reach it.
    let (_, watcher_feed, _) = attach(&frame, section.watcher);
    login(&frame, section.watcher, pose_at(section.watcher_at));
    frame
        .arrive(
            section.watcher,
            pose_at(section.watcher_at),
            AGENT_ROT_WATCHER_LOOK,
        )
        .unwrap()
        .blocking_wait()
        .unwrap();
    // The granter: rooted, but never attached.
    login(&frame, section.grant_granter, pose_at(section.granter_at));
    reuse(&frame, section.grant_granter);
    agent_rot_quiesce(&frame, &[&watcher_feed], deadline);
    let item = Uuid::from_u128(AGENT_ROT_SCRIPT_ITEM);
    let turned = [0.0_f32, 0.0, 0.5, 0.866_025_4];
    assert_eq!(
        agent_rot_scene_call(
            &frame,
            agent_rot_call(
                SCENE_SET_AGENT_ROT,
                section.part,
                Some(item),
                vec![turned],
                vec![0],
            ),
        ),
        SceneAnswer::Value(SceneValue::Void),
        "the viewerless granter's set did not answer"
    );
    assert_eq!(
        agent_rot_seat(&frame, section.grant_granter, "the granter")
            .pose
            .rotation,
        turned,
        "the viewerless granter's write did not land"
    );
    assert_eq!(
        agent_rot_scene_call(
            &frame,
            agent_rot_call(
                SCENE_GET_AGENT_ROT,
                section.part,
                Some(item),
                vec![],
                vec![]
            ),
        ),
        SceneAnswer::Value(SceneValue::Rotation(turned)),
        "the viewerless granter's read did not answer the stored rotation"
    );
    assert!(
        watcher_feed.take_terse(0).is_empty(),
        "the viewerless granter's write reached the watcher's feed"
    );
}

/// Every write that reaches the granter fans out to every open viewer —
/// and the feeds' queues merge repeated offers for one avatar into the
/// waiting slot, so the drain between writes is what makes the per-write
/// observation: one granter block in each feed per write, the recording's
/// per-client fires read one at a time. The middle write is the pin's
/// refused-value send: the zero rotation fails the setter's usability gate,
/// the stored rotation stands, and `SendTerseUpdateToAllClients` runs
/// anyway — the pin's send is not gated on the setter's answer
/// (`ScenePresence.cs` 4234-4245). The last write is the relative one: the
/// stored rotation on the left, the argument on the right, as the pin's
/// `sp.Rotation * rot` multiplies. This test holds the write's answer and
/// its fan-out; the compose itself is tied by the trigger section's replay,
/// whose recorded says carry the pin's own relative products bit for bit
/// (r2's order, r4's short circuit, r11's overflow refusal).
#[test]
fn every_write_that_reaches_the_granter_fans_out_to_every_open_viewer() {
    let recording = agent_rot_recording();
    let section = recording.section("trigger");
    let deadline = Instant::now() + AGENT_ROT_WAIT;
    let frame = agent_rot_frame(vec![agent_rot_part(section, false)]);
    let (granter_local, granter_feed) = {
        let (local_id, feed, _) = attach(&frame, section.grant_granter);
        login(&frame, section.grant_granter, pose_at(section.granter_at));
        reuse(&frame, section.grant_granter);
        (local_id, feed)
    };
    let watcher_feed = {
        let (_, feed, _) = attach(&frame, section.watcher);
        login(&frame, section.watcher, pose_at(section.watcher_at));
        frame
            .arrive(
                section.watcher,
                pose_at(section.watcher_at),
                AGENT_ROT_WATCHER_LOOK,
            )
            .unwrap()
            .blocking_wait()
            .unwrap();
        feed
    };
    agent_rot_quiesce(&frame, &[&granter_feed, &watcher_feed], deadline);
    let item = Uuid::from_u128(AGENT_ROT_SCRIPT_ITEM);
    let write = |rotations: Vec<[f32; 4]>, ints: Vec<i32>| {
        agent_rot_scene_call(
            &frame,
            agent_rot_call(
                SCENE_SET_AGENT_ROT,
                section.part,
                Some(item),
                rotations,
                ints,
            ),
        )
    };
    let drain = |what: &str| {
        for (feed, who) in [(&granter_feed, "granter"), (&watcher_feed, "watcher")] {
            let blocks = feed.take_terse(0);
            assert_eq!(
                local_ids(&blocks),
                vec![granter_local],
                "the {what} write left {} blocks in the {who} feed, not one granter block",
                blocks.len()
            );
        }
    };

    // The accepted absolute write: the rotation lands, one block per feed.
    let turned = [0.0_f32, 0.0, 0.5, 0.866_025_4];
    assert_eq!(
        write(vec![turned], vec![0]),
        SceneAnswer::Value(SceneValue::Void)
    );
    assert_eq!(
        agent_rot_seat(&frame, section.grant_granter, "the granter")
            .pose
            .rotation,
        turned,
        "the absolute write did not land"
    );
    drain("first");

    // The refused write: the setter keeps the previous rotation and the
    // send runs anyway.
    assert_eq!(
        write(vec![[0.0; 4]], vec![0]),
        SceneAnswer::Value(SceneValue::Void)
    );
    assert_eq!(
        agent_rot_seat(&frame, section.grant_granter, "the granter")
            .pose
            .rotation,
        turned,
        "the refused write moved the granter"
    );
    drain("refused");

    // The relative write: its answer and its fan-out are this test's; the
    // compose the handler performs is tied by the trigger section's recorded
    // says, which carry the pin's own relative products.
    let second = [0.5_f32, 0.5, 0.5, 0.5];
    assert_eq!(
        write(vec![second], vec![1]),
        SceneAnswer::Value(SceneValue::Void)
    );
    drain("relative");
}

/// One UUID word of a recording line.
fn agent_rot_uuid<'a>(words: &mut impl Iterator<Item = &'a str>, what: &str) -> Uuid {
    let word = words.next().unwrap_or_else(|| panic!("{what} has no UUID"));
    Uuid::parse_str(word).unwrap_or_else(|error| panic!("{what} carries no UUID: {word}: {error}"))
}

/// The three values of one position line, as the tool's `V` writes them
/// (the .NET round-trip text, invariant), every one parsing back to the
/// float it names.
fn agent_rot_triple<'a>(words: &mut impl Iterator<Item = &'a str>, what: &str) -> [f32; 3] {
    let mut value = [0f32; 3];
    for (index, slot) in value.iter_mut().enumerate() {
        let word = words
            .next()
            .unwrap_or_else(|| panic!("{what} has no value {index}"));
        *slot = word
            .parse()
            .unwrap_or_else(|error| panic!("{what} value is not a number: {word}: {error}"));
    }
    assert!(words.next().is_none(), "{what} has extra words");
    value
}

/// One rotation as the recording's four hex words: the exact f32 bits of X,
/// Y, Z and W.
fn agent_rot_quat<'a>(words: &mut impl Iterator<Item = &'a str>, what: &str) -> [u32; 4] {
    let mut value = [0u32; 4];
    for (index, slot) in value.iter_mut().enumerate() {
        let word = words
            .next()
            .unwrap_or_else(|| panic!("{what} has no component {index}"));
        *slot = u32::from_str_radix(word, 16)
            .unwrap_or_else(|error| panic!("{what} component is not hex: {word}: {error}"));
    }
    assert!(words.next().is_none(), "{what} has extra words");
    value
}

fn agent_rot_hex_decode(text: &str) -> Vec<u8> {
    assert!(
        text.len().is_multiple_of(2),
        "the hex in the recording has a half byte"
    );
    (0..text.len() / 2)
        .map(|i| u8::from_str_radix(&text[2 * i..2 * i + 2], 16).unwrap())
        .collect()
}

fn agent_rot_sha256(bytes: &[u8]) -> String {
    use sha2::{Digest, Sha256};
    Sha256::digest(bytes)
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect()
}
