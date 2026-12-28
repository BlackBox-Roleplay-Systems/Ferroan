// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

//! Q464's recording replayed: the seven force and torque calls the pin recorded
//! at `7dbaf74dd6` answered by this frame, section by section.
//!
//! [`crate::frame::tests::forces`] drives the seven through the scene bridge and
//! compares the frame's own store and forwarded records against readings taken
//! from the pin's C# bodies. That is the row's unit evidence. This file is the
//! other half: it takes the recording the script oracle made at the pin
//! (`fixtures/script-oracle/forces-and-torque.txt`, three sections over one
//! script run three times) and runs the **same script** through the region-start
//! path on a frame whose worker runs, so what is compared is what a script on
//! this server would see and not what a test asked the frame for.
//!
//! The three sections are the three cases the row's brief named. `physical` is a
//! prim that is physical: the frame gives its root the `PHYSICS` bit and the
//! five writes store, forward and reach the worker. `nonphys` is a prim that is
//! not physical: the same script, a part carrying `PHANTOM` instead, and the
//! recording's answer is that the four guarded writes store and forward nothing
//! while the two reads still answer — the stored pair, which is zero. `linkset`
//! is a child prim: the script runs in a part whose `parent_id` is 1, and the
//! recording's answer is that the child's twelve writes land on the root's
//! stored pair and the root's actor while the child's own two private vectors
//! stay at zero.
//!
//! Three things the recording carries have no counterpart on this side, and each
//! is asserted as the structural fact that replaces it rather than skipped:
//!
//! - The `actor` line names what the harness's root held before the recording
//!   replaced it (`BasicPhysicsPrim` on the two sections that build one and
//!   `none` on the part that does not). This frame holds no stand-in actor and
//!   the recording's actor is the C# harness's, so the replay compares the line
//!   against the constant above and compares nothing else to it. What the frame
//!   does answer is the guard the actor's absence makes: a part that is not
//!   physical forwards nothing, which is the `nonphys` section's empty log.
//! - The `state force-stored` and `state torque-stored` lines on the `linkset`
//!   section are the **child's** private `m_force` and `m_torque`, read by
//!   reflection, and both are zero. [`StoredScene`] keys the pair by the group
//!   root and a child has no field of its own, so there is nothing here to read
//!   as zero; the replay asserts the fact that makes the child's zero
//!   unrepresentable instead — the child resolves to the root, every forwarded
//!   record names the root, and a read addressed to the child answers the root's
//!   pair, as `forces.rs`'s child case already shows.
//! - The `write AddForce ... false` and `write AddAngularForce ... false` flags
//!   are the pin's own constant: `SceneObjectGroup.applyImpulse` (3638-3639) and
//!   `ApplyAngularImpulse` (3651-3652) both pass `false` for the push flag
//!   whatever the script asked, because the script's `local` flag turns the
//!   vector upstream (`LSLSystemAPI.cs` 2279 and 2303) and is not the push flag.
//!   [`ForceForward::Impulse`] and `ForceForward::AngularImpulse` therefore
//!   carry no flag at all, and the renderer writes the constant the pin's two
//!   call sites fix. The flag the *store* calls carry is real and is compared:
//!   `ForceForward::Force` and `ForceForward::Torque` each name one, and the
//!   recording's `true` on the two local writes is a value the frame forwarded.
//!
//! Every float in the recording is eight lowercase hex digits of its bits, so
//! every compare here is on `to_bits()` and the NaN the script makes at run time
//! with `llSqrt(-1.0)` compares as `ffc00000` rather than as a float that is not
//! equal to itself. The platform line is checked because that NaN's sign is the
//! host's: this is the third platform-recording set after `expr-bits` (Q335) and
//! `move-hover-buoyancy` (Q466a), and `generate` on another host keeps the
//! committed pair while `verify` skips the comparison there.

use super::*;
use crate::stored_scene::{ForceForward, ForceSeam};
use ferroan_scripting::RegionNote;
use std::sync::mpsc;

// ── What the recording is ─────────────────────────────────────────────────────

/// The pin the recording is of (`REFERENCES.md`, `OpenSim-Tranquillity`), the
/// engine it names, the platform its bits were taken on, and the two waits: the
/// longest a drive may take, and the quiet that ends a batch of says.
const FT_PIN: &str = "7dbaf74dd6d4c520d31875b7e37a31fade29323a";
const FT_ENGINE: &str = "InWorldz.Phlox";
const FT_PLATFORM: &str = "linux-x86_64";
const FT_WAIT: Duration = Duration::from_secs(90);
const FT_SETTLE: Duration = Duration::from_millis(500);

/// The frozen clock reading the pump drives at. The row's script never reads the
/// clock; the freeze only makes the drain deterministic, as the targets and
/// move-hover replays' do.
const FT_BASE_MS: u64 = 4096;

/// The replay's root, child and item ids, drawn from the row's number and in no
/// line of the recording.
const FT_ROOT_UUID: u128 = 0x464A_0001;
const FT_CHILD_UUID: u128 = 0x464A_0002;
const FT_ITEM: u128 = 0x464A_0011;

/// Where the part starts and its rotation, as the C# set's `ForcesAndTorqueAt`
/// and the identity: round and binary-exact, so every vector the script sends is
/// an exact float on both engines and the two `local` writes turn by an identity
/// and arrive unchanged.
const FT_AT: [f32; 3] = [100.0, 100.0, 20.0];
const FT_ROT: [f32; 4] = [0.0, 0.0, 0.0, 1.0];

/// The one script all three sections run, the recording's `Inputs`.
const FT_SCRIPT: &str = include_str!("../../../../../fixtures/script-oracle/forces-and-torque.lsl");

/// The nineteen markers the script says, in its own call order: the two reads
/// before anything is stored (`r1`, `r2`), the three forces and the torque pair
/// between them, the one call that stores both halves (`p1`), the four impulses
/// and the two rotational ones.
const FT_MARKERS: [&str; 19] = [
    "r1", "r2", "f1", "r3", "f2", "r4", "f3", "t1", "r5", "t2", "p1", "r6", "r7", "i1", "i2", "i3",
    "i4", "a1", "a2",
];

/// The ten line families the recording is allowed to hold, and the count each
/// carries over all three sections: one pin and one platform line, three sections
/// each with an engine, an actor and a script line, 57 says (19 per section), the
/// 24 writes the two recording sections' logs hold, the 12 state lines (four per
/// section) and 3 queue lines — 110 lines in all. A family the parse does not
/// know fails at the parse; a family renamed or dropped fails the census; a line
/// added to any family fails its count.
const FT_FAMILIES: [(&str, usize); 10] = [
    ("pin", 1),
    ("platform", 1),
    ("section", 3),
    ("engine", 3),
    ("actor", 3),
    ("script", 3),
    ("said", 57),
    ("write", 24),
    ("state", 12),
    ("queue", 3),
];

/// The `actor` line each section recorded: what its root's physics actor was
/// before the recording replaced it. The two sections that build a part carrying
/// the `PHYSICS` bit before it is admitted get the harness's basic prim, and the
/// part that carries `PHANTOM` gets none — `SceneObjectPart.cs` 2356's condition
/// refuses a phantom that is not physical and 2365 nulls the actor.
const FT_ACTORS: [(&str, &str); 3] = [
    ("physical", "BasicPhysicsPrim"),
    ("nonphys", "none"),
    ("linkset", "BasicPhysicsPrim"),
];

/// The write log each section's recorder holds: twelve on the two sections whose
/// root has an actor, and none on the part that has no actor at all, where the
/// flag guard (2276, 2300, 2325, 2341) refuses every store and the group's
/// `pa is not null` (3636, 3647) would have refused the forwards anyway.
const FT_WRITES: [(&str, usize); 3] = [("physical", 12), ("nonphys", 0), ("linkset", 12)];

/// One section's stored pair, as the bits the recording writes.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
struct StoredPair {
    force: [u32; 3],
    torque: [u32; 3],
}

/// One section of the recording, parsed.
struct Section {
    name: String,
    actor: String,
    says: Vec<Vec<u8>>,
    writes: Vec<String>,
    /// `state force` and `state torque`: the root's stored pair through its
    /// public getters, which is what `llGetForce` and `llGetTorque` answer.
    read: StoredPair,
    /// `state force-stored` and `state torque-stored`: the part the script ran
    /// in's own private `m_force` and `m_torque`. On the two single-part sections
    /// that is the same field the root's getter answers; on the linkset it is the
    /// child's, and stays at zero.
    stored: StoredPair,
    queue: usize,
}

/// A section being parsed, before its four state lines are complete. The four
/// halves hold four slots and not two pairs: `state force` and `state torque`
/// carry one vector each, and folding them into one `StoredPair` as they arrive
/// would leave the second line overwriting the first's zero half.
#[derive(Default)]
struct Open {
    name: String,
    actor: Option<String>,
    says: Vec<Vec<u8>>,
    writes: Vec<String>,
    force: Option<[u32; 3]>,
    torque: Option<[u32; 3]>,
    force_stored: Option<[u32; 3]>,
    torque_stored: Option<[u32; 3]>,
    queue: Option<usize>,
    engine_seen: bool,
    script_seen: bool,
}

/// The recording, parsed and checked: the digest over every byte of it, the pin,
/// the platform, and per section the engine, the script's own hash and the four
/// state lines. A line in an unknown family, a missing state line or a section
/// that does not close fails here rather than in a compare below.
fn ft_recording() -> Vec<Section> {
    let text = include_str!("../../../../../fixtures/script-oracle/forces-and-torque.txt");
    let digest = include_str!("../../../../../fixtures/script-oracle/forces-and-torque.sha256");
    assert_eq!(
        ft_sha256(text.as_bytes()),
        digest.trim(),
        "the digest does not cover the recording"
    );

    let mut families: Vec<(&str, usize)> = Vec::new();
    let mut sections: Vec<Section> = Vec::new();
    let mut open = Open::default();

    for line in text.lines() {
        let mut words = line.split(' ');
        let family = words
            .next()
            .unwrap_or_else(|| panic!("a blank line in forces-and-torque.txt"));
        assert!(
            FT_FAMILIES.iter().any(|(name, _)| *name == family),
            "unknown line {family:?} in forces-and-torque.txt"
        );
        match families.iter_mut().find(|(name, _)| *name == family) {
            Some(slot) => slot.1 += 1,
            None => families.push((family, 1)),
        }
        match family {
            "pin" => {
                assert_eq!(
                    words.next(),
                    Some(FT_PIN),
                    "forces-and-torque.txt is not the recording at the pin"
                );
                assert!(words.next().is_none(), "a pin line has extra words");
            }
            "platform" => {
                assert_eq!(
                    words.next(),
                    Some(FT_PLATFORM),
                    "the bits recording is not of this platform"
                );
                assert!(words.next().is_none(), "a platform line has extra words");
            }
            "section" => {
                if !open.name.is_empty() {
                    finish(&mut sections, &mut open);
                }
                open = Open {
                    name: words.next().expect("a section line has no name").to_owned(),
                    ..Open::default()
                };
                assert!(words.next().is_none(), "a section line has extra words");
            }
            "engine" => {
                require_open(&open, family);
                assert_eq!(
                    words.next(),
                    Some(FT_ENGINE),
                    "forces-and-torque.txt was not recorded on the pinned Phlox engine"
                );
                assert!(words.next().is_none(), "an engine line has extra words");
                open.engine_seen = true;
            }
            "actor" => {
                require_open(&open, family);
                open.actor = Some(words.next().expect("an actor line has no name").to_owned());
                assert!(words.next().is_none(), "an actor line has extra words");
            }
            "script" => {
                require_open(&open, family);
                let hash = words.next().expect("a script line has no hash");
                assert_eq!(
                    hash,
                    ft_sha256(FT_SCRIPT.as_bytes()),
                    "the {} section is not the recording of the shared script",
                    open.name
                );
                assert!(words.next().is_none(), "a script line has extra words");
                open.script_seen = true;
            }
            "said" => {
                require_open(&open, family);
                let channel = words.next().expect("a said line has no channel");
                assert_eq!(
                    channel, "0",
                    "the {} section said on channel {channel}",
                    open.name
                );
                open.says
                    .push(ft_hex_decode(words.next().expect("a said line has no hex")));
                assert!(words.next().is_none(), "a said line has extra words");
            }
            "write" => {
                require_open(&open, family);
                open.writes.push(words.collect::<Vec<_>>().join(" "));
            }
            "state" => {
                require_open(&open, family);
                let half = words.next().expect("a state line has no half");
                let vector = ft_vector(&mut words, "state");
                assert!(words.next().is_none(), "a state line has extra words");
                let held = match half {
                    "force" => open.force.is_some(),
                    "torque" => open.torque.is_some(),
                    "force-stored" => open.force_stored.is_some(),
                    "torque-stored" => open.torque_stored.is_some(),
                    other => panic!("unknown state half {other:?} in forces-and-torque.txt"),
                };
                assert!(!held, "the {} section holds two `{half}` lines", open.name);
                match half {
                    "force" => open.force = Some(vector),
                    "torque" => open.torque = Some(vector),
                    "force-stored" => open.force_stored = Some(vector),
                    "torque-stored" => open.torque_stored = Some(vector),
                    _ => unreachable!("the check above admitted this half"),
                }
            }
            "queue" => {
                require_open(&open, family);
                open.queue = Some(
                    words
                        .next()
                        .unwrap_or_else(|| panic!("a queue line has no count"))
                        .parse()
                        .unwrap_or_else(|error| panic!("a queue count is not a number: {error}")),
                );
                assert!(words.next().is_none(), "a queue line has extra words");
            }
            _ => unreachable!("the family census above admitted this line"),
        }
    }
    if !open.name.is_empty() {
        finish(&mut sections, &mut open);
    }

    // The census, then the per-section shape. A count that moved is a line the
    // recording gained or lost, and both fail here with the family named.
    for (want_name, want) in FT_FAMILIES {
        let got = families
            .iter()
            .find(|(name, _)| *name == want_name)
            .map(|(_, count)| *count)
            .unwrap_or(0);
        assert_eq!(
            got, want,
            "the recording holds {got} {want_name} lines and the census expects {want}"
        );
    }
    assert_eq!(
        families.len(),
        FT_FAMILIES.len(),
        "the recording holds a family the census does not name"
    );

    assert_eq!(
        sections.len(),
        3,
        "the recording holds {} sections and the census expects three",
        sections.len()
    );
    for section in &sections {
        assert_eq!(
            section.says.len(),
            FT_MARKERS.len(),
            "the {} section says {} lines and the script has {} markers",
            section.name,
            section.says.len(),
            FT_MARKERS.len()
        );
        for (want, say) in FT_MARKERS.iter().zip(&section.says) {
            let said = String::from_utf8_lossy(say).into_owned();
            assert!(
                said == *want || said.starts_with(&format!("{want} ")),
                "the {} section's say is {said:?}, which is not the marker {want:?}",
                section.name
            );
        }
        let writes = FT_WRITES
            .iter()
            .find(|(name, _)| *name == section.name)
            .unwrap_or_else(|| panic!("the census names no write count for {}", section.name))
            .1;
        assert_eq!(
            section.writes.len(),
            writes,
            "the {} section's write log holds {} lines and the census expects {writes}",
            section.name,
            section.writes.len()
        );
        let actor = FT_ACTORS
            .iter()
            .find(|(name, _)| *name == section.name)
            .unwrap_or_else(|| panic!("the census names no actor for {}", section.name))
            .1;
        assert_eq!(
            section.actor, actor,
            "the {} section's root held no actor where the harness answers one",
            section.name
        );
    }
    sections
}

/// A line that belongs to a section arrives after one has opened.
fn require_open(open: &Open, family: &str) {
    assert!(
        !open.name.is_empty(),
        "a {family} line before any section in forces-and-torque.txt"
    );
}

/// Close the section being parsed and check every line it owed.
fn finish(sections: &mut Vec<Section>, open: &mut Open) {
    let name = std::mem::take(&mut open.name);
    assert!(open.engine_seen, "the {name} section holds no engine line");
    assert!(open.script_seen, "the {name} section holds no script line");
    let read = StoredPair {
        force: take_vector(open.force.take(), &name, "state force"),
        torque: take_vector(open.torque.take(), &name, "state torque"),
    };
    let stored = StoredPair {
        force: take_vector(open.force_stored.take(), &name, "state force-stored"),
        torque: take_vector(open.torque_stored.take(), &name, "state torque-stored"),
    };
    let queue = open
        .queue
        .take()
        .unwrap_or_else(|| panic!("the {name} section holds no queue line"));
    sections.push(Section {
        name,
        actor: open.actor.take().unwrap_or_default(),
        says: std::mem::take(&mut open.says),
        writes: std::mem::take(&mut open.writes),
        read,
        stored,
        queue,
    });
    *open = Open::default();
}

/// One of the four state vectors, with the section named when it is missing.
fn take_vector(found: Option<[u32; 3]>, name: &str, what: &str) -> [u32; 3] {
    found.unwrap_or_else(|| panic!("the {name} section holds no `{what}` line"))
}

// ── The recording's text ──────────────────────────────────────────────────────

/// Three floats as the recording writes them: eight lowercase hex digits each.
fn ft_vector<'a>(words: &mut impl Iterator<Item = &'a str>, what: &str) -> [u32; 3] {
    let mut out = [0; 3];
    for slot in out.iter_mut() {
        *slot = ft_bits(words, what);
    }
    out
}

/// One float as eight lowercase hex digits of its bits.
fn ft_bits<'a>(words: &mut impl Iterator<Item = &'a str>, what: &str) -> u32 {
    let word = words
        .next()
        .unwrap_or_else(|| panic!("a {what} value is missing"));
    assert_eq!(
        word.len(),
        8,
        "a {what} value is not eight hex digits: {word}"
    );
    u32::from_str_radix(word, 16)
        .unwrap_or_else(|error| panic!("a {what} value is not hex: {word}: {error}"))
}

/// One float as the recording writes it: eight lowercase hex digits of its bits.
fn ft_bits_text(value: f32) -> String {
    format!("{:08x}", value.to_bits())
}

/// A stored pair as the bits the recording writes.
fn ft_pair(force: [f32; 3], torque: [f32; 3]) -> StoredPair {
    StoredPair {
        force: force.map(f32::to_bits),
        torque: torque.map(f32::to_bits),
    }
}

fn ft_hex_decode(text: &str) -> Vec<u8> {
    assert!(
        text.len().is_multiple_of(2),
        "the hex in the recording has a half byte"
    );
    (0..text.len() / 2)
        .map(|i| u8::from_str_radix(&text[2 * i..2 * i + 2], 16).expect("the hex is a byte"))
        .collect()
}

fn ft_sha256(bytes: &[u8]) -> String {
    use sha2::{Digest, Sha256};
    Sha256::digest(bytes)
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect()
}

// ── The frame and its run ─────────────────────────────────────────────────────

/// The region ini all three sections run under: the startup line that builds the
/// frame's worker, as the move-hover replay's does. The worker is needed to run
/// the script at all, and the write handlers ask it now: each asks
/// `Physics::scene_prim_states` per call whether the root holds a body and drops
/// the call for one it holds none for, so the physical and linkset roots must be
/// placed — which the region start does when it rezzes them — for the recording's
/// write log to appear. The root's flag word is no longer the whole guard.
const FT_INI: &str = "[Startup]\nphysics = Jolt\n\n\n[InWorldz.Phlox]\nChatThrottle = false\n";

/// One stored part at the section's start pose, carrying the running LSL item the
/// region start rezzes when `with_item` is set. The linkset's child is the part
/// the script runs in and its root is not, so only the child takes one.
fn ft_part(uuid: u128, flags: u32, with_item: bool) -> ObjectPart {
    let mut part = crate::xml::blank_part();
    part.uuid = Uuid::from_u128(uuid);
    part.group_position = FT_AT;
    part.rotation = FT_ROT;
    part.flags = flags;
    if with_item {
        let mut row = crate::xml::blank_item(1);
        row.item_id = Uuid::from_u128(FT_ITEM);
        row.inv_type = INV_TYPE_LSL;
        row.asset_type = crate::stored_scene::ASSET_TYPE_LSL_TEXT;
        row.running = true;
        part.items.push(row);
    }
    part
}

/// A frame holding one admitted group, with the parts the section names: the two
/// single-part sections a root carrying `PHYSICS` or `PHANTOM`, and the linkset a
/// physical root and a child at `parent_id` 1, as `forces.rs`'s linkset case
/// links two.
fn ft_frame(name: &str) -> TerrainFrame {
    let parts = match name {
        "physical" => vec![ft_part(FT_ROOT_UUID, crate::prim_flags::PHYSICS, true)],
        "nonphys" => vec![ft_part(FT_ROOT_UUID, crate::prim_flags::PHANTOM, true)],
        "linkset" => {
            let mut child = ft_part(FT_CHILD_UUID, 0, true);
            child.parent_id = 1;
            vec![
                ft_part(FT_ROOT_UUID, crate::prim_flags::PHYSICS, false),
                child,
            ]
        }
        other => panic!("the recording holds no {other} section to build a frame for"),
    };
    TerrainFrame::with_object_settings(
        None,
        None,
        Arc::new(vec![ObjectGroup {
            from_item_id: Uuid::nil(),
            rez_parameter: None,
            parts,
        }]),
        None,
        crate::PhysicsScaleLimits::default(),
        true,
        true,
        String::new(),
        ferroan_config::Config::parse(FT_INI).unwrap(),
    )
    .expect("the frame starts")
}

/// The part the section's script runs in: the child on the linkset, the root on
/// the two single-part sections.
fn ft_host_uuid(name: &str) -> u128 {
    if name == "linkset" {
        FT_CHILD_UUID
    } else {
        FT_ROOT_UUID
    }
}

/// The group root's local id — the id every forwarded record and every state read
/// in this row addresses. The recording carries no ids of its own, so nothing is
/// seeded.
fn ft_root(frame: &TerrainFrame) -> u32 {
    frame
        .objects
        .local_id_of_uuid(Uuid::from_u128(FT_ROOT_UUID))
        .expect("the stored scene holds no root for the uuid")
}

/// The region start of the shared script into the section's host part: the
/// answer's says and the sink's notes, in the shape the targets, vehicle and
/// move-hover replays' starts run.
fn start_script(frame: &TerrainFrame, host: u128) -> (Vec<HostSay>, mpsc::Receiver<RegionNote>) {
    let item = RegionScriptItem {
        item_id: Uuid::from_u128(FT_ITEM),
        part_id: Uuid::from_u128(host),
        asset_id: Uuid::nil(),
    };
    let (tx, rx) = mpsc::channel();
    let sink: RegionSink = Box::new(move |note| {
        let _ = tx.send(note);
    });
    let outcome = frame
        .start_region_script(item, FT_SCRIPT.as_bytes(), true, sink, shipped_layout())
        .expect("the start opens")
        .blocking_wait()
        .expect("the start answers");
    let says = match outcome {
        RegionScriptOutcome::Started {
            says,
            ran_state_entry,
            finished,
            ..
        } => {
            // The whole entry runs in one drive — nineteen calls and their
            // markers, no sleep and no event — so both completion readouts are
            // the run's own yes.
            assert_eq!(
                (ran_state_entry, finished),
                (true, true),
                "the region start's completion readouts are not what the run asked for"
            );
            says
        }
        other => panic!("the section did not start: {other:?}"),
    };
    (says, rx)
}

/// The pump: freeze at the reading and assert the session is held, as the targets
/// and move-hover replays' do. The row's script posts no event, so the pump only
/// witnesses that the run ended held and the drain deterministic.
fn pump(thread: &ScriptThread, item: Uuid) {
    let report = thread
        .set_region_clock(Some(FT_BASE_MS))
        .expect("the clock is frozen");
    assert!(
        !report.capped,
        "the drain hit a cap after {} passes and {} drives",
        report.passes, report.drives
    );
    assert!(
        thread
            .session_state(item)
            .expect("the session reads")
            .is_some(),
        "the session is not held at the pump"
    );
}

/// The frame's script thread, after the start.
fn ft_thread(frame: &TerrainFrame) -> Arc<ScriptThread> {
    frame
        .script_thread_handle()
        .expect("the frame takes the request")
        .blocking_wait()
        .expect("the frame answers")
        .expect("the frame's worker started no script thread")
}

/// Everything the sink carried, in order, as the said bytes: the batch the start
/// raised and then every later drive's. The notes are read to the quiet, so a run
/// that said nothing more has finished, and every note is checked — an event-trace
/// note passes over, and a fault or a kill fails the run by name rather than
/// showing up as a missing say.
fn drain_says(rx: &mpsc::Receiver<RegionNote>, what: &str) -> Vec<Vec<u8>> {
    let mut says = Vec::new();
    let mut wait = FT_WAIT;
    while let Ok(note) = rx.recv_timeout(wait) {
        wait = FT_SETTLE;
        match note {
            RegionNote::Says(batch) => {
                for say in batch {
                    assert_eq!(
                        say.channel, 0,
                        "the {what} run said on channel {}",
                        say.channel
                    );
                    says.push(say.message);
                }
            }
            RegionNote::Ran(_) => {}
            RegionNote::Fault(text) => panic!("the {what} run faulted: {text}"),
            RegionNote::Killed { message, .. } => panic!("the {what} run was killed: {message}"),
        }
    }
    says
}

// ── The compare ───────────────────────────────────────────────────────────────

/// The frame's forwarded records expanded into the recorder's vocabulary, one
/// line per actor call the pin's group made, in the order they were made. The
/// two impulse families carry no flag of their own because the pin's two group
/// methods pass `false` for the push flag whatever the script asked
/// (`SceneObjectGroup.cs` 3638-3639 and 3651-3652), so the renderer writes the
/// constant those two call sites fix; the two store families carry the script's
/// own flag and it is compared.
fn ft_render(forwards: &[ForceForward], root: u32, name: &str) -> Vec<String> {
    let mut out = Vec::new();
    for forward in forwards {
        let (member, vector, flag) = match forward {
            ForceForward::Force {
                root: forwarded_root,
                force,
                local,
            } => {
                assert_eq!(
                    *forwarded_root, root,
                    "the {name} section's force record names another root"
                );
                ("SetScriptForce", force, Some(*local))
            }
            ForceForward::Torque {
                root: forwarded_root,
                torque,
                local,
            } => {
                assert_eq!(
                    *forwarded_root, root,
                    "the {name} section's torque record names another root"
                );
                ("SetScriptTorque", torque, Some(*local))
            }
            ForceForward::Impulse {
                root: forwarded_root,
                force,
            } => {
                assert_eq!(
                    *forwarded_root, root,
                    "the {name} section's impulse record names another root"
                );
                ("AddForce", force, None)
            }
            ForceForward::AngularImpulse {
                root: forwarded_root,
                torque,
            } => {
                assert_eq!(
                    *forwarded_root, root,
                    "the {name} section's angular record names another root"
                );
                ("AddAngularForce", torque, None)
            }
        };
        let mut line = format!(
            "{member} {} {} {}",
            ft_bits_text(vector[0]),
            ft_bits_text(vector[1]),
            ft_bits_text(vector[2])
        );
        match flag {
            Some(true) => line.push_str(" true"),
            Some(false) | None => line.push_str(" false"),
        }
        out.push(line);
    }
    out
}

/// The replay of one section: the frame, the start, the says in both directions,
/// the write log against the forwarded records, the four state lines against the
/// stored scene, and the queue. Every compare names the section.
fn replay_section(name: &str) {
    let sections = ft_recording();
    let section = sections
        .iter()
        .find(|section| section.name == name)
        .unwrap_or_else(|| panic!("the recording holds no {name} section"));
    let frame = ft_frame(name);
    let root = ft_root(&frame);
    let (says, rx) = start_script(&frame, ft_host_uuid(name));
    let thread = ft_thread(&frame);
    let item = Uuid::from_u128(FT_ITEM);

    // The entry: the start's own answer against the recording's says, and the
    // sink's batch against that answer — the answer is the sink's prefix
    // (`region_start.rs` 152-157's contract) and with one drive the two are the
    // whole of the run.
    assert_eq!(
        says.len(),
        section.says.len(),
        "the {name} section started with {} says, the recording holds {}",
        says.len(),
        section.says.len()
    );
    for (want, say) in section.says.iter().zip(&says) {
        assert_eq!(
            &say.message,
            want,
            "the {name} section: Ferroan says {:?}, the pin recorded {:?}",
            String::from_utf8_lossy(&say.message),
            String::from_utf8_lossy(want)
        );
    }
    assert_eq!(
        says.iter().map(|say| say.channel).collect::<Vec<_>>(),
        vec![0; says.len()],
        "the {name} section said on a channel other than zero"
    );
    let initial = drain_says(&rx, name);
    assert_eq!(
        initial.len(),
        says.len(),
        "the {name} section's sink carried {} says, the start's answer {} of them",
        initial.len(),
        says.len()
    );
    for (a, b) in initial.iter().zip(&says) {
        assert_eq!(
            a, &b.message,
            "the {name} section's sink and answer disagree"
        );
    }
    for (a, b) in initial.iter().zip(&section.says) {
        assert_eq!(
            a,
            b,
            "the {name} section: the sink says {:?}, the pin recorded {:?}",
            String::from_utf8_lossy(a),
            String::from_utf8_lossy(b)
        );
    }

    pump(&thread, item);

    // The write log: the frame's forwarded records rendered against the
    // recording's, in the order they were made. The nonphys section's records and
    // the recording's log are both empty, and the empty compare is the witness
    // that the guards refused every store and every forward.
    let forwards = frame.objects.script_force_forwards();
    assert_eq!(
        forwards.len(),
        section.writes.len(),
        "the {name} section forwarded {} records and the recording holds {} writes",
        forwards.len(),
        section.writes.len()
    );
    assert_eq!(
        ft_render(&forwards, root, name),
        section.writes,
        "the {name} section's write log"
    );

    // The delivery behind that log. The records above are the handlers'
    // decisions, pushed before the seam each one is about, so they would stand
    // for a delivery that never happened: a handler that stopped calling the
    // worker, or a frame handing `None` for it, would leave every section above
    // green and the header's "reach the worker" untrue. The seam answers are one
    // per decision the frame went on to hand a worker, and each is the answer
    // the recording's own line implies.
    let seams = frame.objects.script_force_seams();
    assert_eq!(
        seams.len(),
        forwards.len(),
        "the {name} section forwarded {} records and the seams answered {}",
        forwards.len(),
        seams.len()
    );
    for (forward, seam) in forwards.iter().zip(&seams) {
        assert_eq!(
            *seam,
            ft_seam_expect(forward),
            "the {name} section's write log and the worker's answer disagree"
        );
    }

    // The state read-back. `state force` and `state torque` are the root's
    // stored pair, which is what the two reads answer; the two `*-stored` lines
    // are the part the script ran in's own private vectors.
    assert_eq!(
        ft_pair(
            frame.objects.root_script_force(root),
            frame.objects.root_script_torque(root)
        ),
        section.read,
        "the {name} section's stored pair"
    );
    if name == "linkset" {
        // The recording's two stored lines are the child's own private vectors and
        // both are zero: the pin's `SetForce` forwarded the child's write to the
        // root (3811-3815) and never touched the child's field. This frame's store
        // keys the pair by the group root, so a child has no field to hold a zero
        // and the replay asserts the fact that replaces the line — the child
        // resolves to the root, no record names the child, and a read addressed to
        // the child answers the root's pair.
        assert_eq!(
            section.stored,
            StoredPair::default(),
            "the linkset section's child holds a pair of its own"
        );
        let child = frame
            .objects
            .local_id_of_uuid(Uuid::from_u128(FT_CHILD_UUID))
            .expect("the stored scene holds no child for the uuid");
        assert_ne!(child, root, "the two parts resolved to one local id");
        assert_eq!(
            frame.objects.root_local(child),
            Some(root),
            "the child's group root is not the root the records name"
        );
        for forward in &forwards {
            let named = match forward {
                ForceForward::Force { root, .. }
                | ForceForward::Torque { root, .. }
                | ForceForward::Impulse { root, .. }
                | ForceForward::AngularImpulse { root, .. } => *root,
            };
            assert_eq!(
                named, root,
                "the linkset section forwarded a record naming the child"
            );
        }
        assert_eq!(
            frame.objects.root_script_force(child),
            frame.objects.root_script_force(root),
            "a read addressed to the child does not answer the root's pair"
        );
    } else {
        // One part is its own root, so the recording's four state lines are two
        // values written twice, and the frame's one pair answers all four.
        assert_eq!(
            section.stored, section.read,
            "the {name} section's two single-part state families disagree"
        );
    }

    // The queue the recording left empty, read off the held session.
    assert_eq!(section.queue, 0, "the {} section left a queue behind", name);
    let queue = thread
        .session_state(item)
        .expect("the session reads")
        .expect("the session is held")
        .queue;
    assert!(
        queue.is_empty(),
        "the {name} section left {} events queued",
        queue.len()
    );
}

/// What one forwarded write's seam answered, read off the vector the recording
/// holds for it: a finite one is taken by the worker the root is in, and a
/// non-finite one is refused — on `Ok(false)` by the two setters, whose seam
/// carries the bool and counts the refusal on `physics.prim-finite`, and on `Err`
/// by the two impulses, which carry no bool and so refuse through their `Result`.
/// The recording's one non-finite line is the rotational impulse the script makes
/// with `llSqrt(-1.0)`; the pin's own guard drops that torque silently, which is
/// the divergence `scene_forces.rs`'s angular-impulse note records.
fn ft_seam_expect(forward: &ForceForward) -> ForceSeam {
    let vector = match forward {
        ForceForward::Force { force, .. } => *force,
        ForceForward::Torque { torque, .. } => *torque,
        ForceForward::Impulse { force, .. } => *force,
        ForceForward::AngularImpulse { torque, .. } => *torque,
    };
    if vector.iter().all(|component| component.is_finite()) {
        return ForceSeam::Took;
    }
    match forward {
        ForceForward::Force { .. } | ForceForward::Torque { .. } => ForceSeam::Refused,
        ForceForward::Impulse { .. } | ForceForward::AngularImpulse { .. } => ForceSeam::Stopped,
    }
}

#[test]
fn the_physical_section_matches_the_phlox_recording() {
    replay_section("physical");
}

#[test]
fn the_nonphys_section_matches_the_phlox_recording() {
    replay_section("nonphys");
}

#[test]
fn the_linkset_section_matches_the_phlox_recording() {
    replay_section("linkset");
}
