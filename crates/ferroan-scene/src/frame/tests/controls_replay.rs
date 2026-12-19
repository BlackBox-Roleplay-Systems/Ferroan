// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

//! Q475's controls recording against the pin:
//! `fixtures/script-oracle/controls.txt`, written by `tools/script-oracle`
//! from a real Phlox engine on the Tranquillity pin, replayed here on the
//! Ferroan frame through the region-start path — the entry the production
//! region start runs (D39: the frame owns the scene state, and the script
//! thread blocks for the answer while this frame thread answers its own
//! request loop).
//!
//! The recording holds eight sections of one grant story around the row's
//! pass — a take with and without the grant, the pass-on takes, the control
//! events for a held key and a released key, and the release: no-grant (the
//! zero granter and the empty mask, the pin's refusal shout and the zero key),
//! grant-no-presence (the take bit with the granter named but absent, the
//! pin's silent return), ignore-only, taken, pass-on, pass-on-remove (the
//! removal re-take over a live take), yaw (the take word outside both masks
//! the mapping rides, tied through the yaw leg and the engine's own post) and
//! release (the take, `llReleaseControls` inside the same `state_entry`, the
//! key read after, the grant zeroed with the bit).
//!
//! The fires are the recording's and the replay's shared spine: each
//! `fire <word>` line is a raw `AgentManager.ControlFlags` word the pin's rig
//! passed to `SendControlsToScripts` on the granter's presence
//! (`ScenePresence.cs` 6679-6741), and the replay drives the same word
//! through the frame's own `agent_update` — the call site FIX 1 rebuilt
//! (`LLClientView.HandleAgentUpdate` 8833-8844's drop rules, the raw-word
//! significance against the stored raw word 8872, and the send only when the
//! movement half ran, 2859/3027) — so the events the handler says are the
//! events the real update path produces, not a reflection of the fan-out
//! alone. The says are the pin's exact text: the agent key and the held and
//! changed words `TriggerControlEvent` carried (6725-6731), byte for byte.
//!
//! The recording's state lines tie the presence's control state the run left:
//! `take-reg`/`final-reg` per registration (the item key and the two words
//! the pin's `ScriptControllers` stores, 61-67), `take-ign`/`final-ign` for
//! `IgnoredControls` (305) and `take-last`/`final-last` for `LastCommands`
//! (306), read back here through the frame's test-only request after the
//! calls and the fires landed in frame order; `final-grant` is the stored
//! item's grant after the run, read back through the part's grant row — the
//! release section's is the pin's `EndPermissions` zeroing (3472-3501,
//! `PermsChange` 3201-3222), every other section's is the grant the rig
//! wrote, untouched.
//!
//! The ids are the recording's fixed ones: the granter every granted section
//! hangs its grant off and each section's own item and asset pair (the
//! bytecode-cache rule the tool's README carries), asserted here at the parse
//! so a regenerated recording that moved an id fails beside the compare. The
//! part is the replay's own — the pin's harness prim carries a random UUID
//! and the recording carries no part line — and the owner is the tool's
//! `Owner`, as the frame tests' part carries it.
//!
//! The rules the recording cannot carry are tested beside the replay, in
//! `controls_state`: the drop shapes (a child, an in-transit agent, a stale
//! sequence move nothing and post nothing), the camera-only and stale updates
//! that send no event, and the held ignored key that keeps posting while the
//! movement half filters it — FIX 1's own cases.

use super::*;
use crate::motion::clock_ms;
use ferroan_scripting::{DEBUG_CHANNEL, RanEvent, RegionNote, ScriptThread};
use std::sync::Arc;
use std::time::{Duration, Instant};
use uuid::Uuid;

/// The pin the recording is of (REFERENCES.md, `OpenSim-Tranquillity`).
const CTL_PIN: &str = "7dbaf74dd6d4c520d31875b7e37a31fade29323a";

/// The longest the replay waits for the frame's say note, the start's drain
/// or a state read. It is also the whole bound on the settle loop: every
/// later fire's note has to arrive inside it, since a slow host splits a run
/// over several drives (`script.region-start-slices`).
const CTL_WAIT: Duration = Duration::from_secs(30);

/// The part the replay stores, under the replay's own uuid: the pin's harness
/// prim carries a random UUID and the recording carries no part line, and no
/// answer here reads the part's uuid — the grant hangs off the item and the
/// fan-out over the presence.
const CTL_REPLAY_PART: u128 = 0x4750_0001;

/// The owner every part carries (Program.cs `Owner`), as the frame tests'
/// part carries it.
const CTL_OWNER: u128 = 0x2222;

/// The granter every granted section hangs its grant off — the tool's
/// `CtlGranter` — and the key the fan-out's posts name.
const CTL_GRANTER: u128 = 0x4750_0021;

/// The section names, in recording order.
const CTL_SECTIONS: [&str; 8] = [
    "no-grant",
    "grant-no-presence",
    "ignore-only",
    "taken",
    "pass-on",
    "pass-on-remove",
    "yaw",
    "release",
];

/// Whether each section runs with the granter's presence in the scene — the
/// two sections whose take the pin's presence gate refuses (the zero mask
/// refuses before the lookup, the absent presence returns silently) run
/// without one, and the fan-out the rig fires lives on a presence, so those
/// two sections carry no fire and no state line.
const CTL_PRESENCE: [bool; 8] = [false, false, true, true, true, true, true, true];

/// The fire words each section drives, in order, as
/// `(raw word, whether the run expects the fire to post)` — the tool's table
/// beside the pin's `AgentManager.ControlFlags`: forward (1 << 0), zero, and
/// yaw-pos (1 << 8). Pinned here so a regenerated recording that moved the
/// words cannot silently drive different ones: the replay drives what the pin
/// fired.
const CTL_FIRES: [&[(u32, bool)]; 8] = [
    &[],
    &[],
    &[(1, false), (0, false)],
    &[(1, true), (0, true)],
    &[(1, true), (0, true)],
    &[(1, false), (0, false)],
    &[(256, true), (0, true)],
    &[(1, false)],
];

/// The channel-0 say counts each section's run holds: the key read and the
/// marker (the release section's marker is "after-release" and it adds the
/// second key read), and one line per firing fire — the held edge and the
/// released edge. The recorder asserts the same counts at record time; these
/// pin the recording's own shape here.
const CTL_SAYS: [usize; 8] = [2, 2, 2, 4, 4, 2, 4, 3];

/// The DEBUG_CHANNEL shout counts each section's run holds: the no-grant
/// section's refusal alone — `ShoutError`'s whole prefixed line
/// (`LSLSystemAPI.cs` 3427). Unlike the animation replay's, these are
/// compared: the take refusal rides the frame's answer as the shout the
/// bridge's `ValueDelayed` carries, and the shim speaks it before the value
/// (`ferroan-scripting` `scene.rs` 299-328), so the sink carries it as the
/// say the recording's `error` line holds — the creation replay compares its
/// spoken shouts the same way.
const CTL_ERRORS: [usize; 8] = [1, 0, 0, 0, 0, 0, 0, 0];

/// One recorded section: the grant it ran under, the presence it ran with,
/// the ids and script it tied to, the state the take and the run left, and
/// the says and shouts in order.
struct CtlSection {
    name: String,
    presence: bool,
    presence_at: [f32; 3],
    grant_granter: Uuid,
    grant_mask: i32,
    item: Uuid,
    script: &'static str,
    take_regs: Vec<(Uuid, u32, u32)>,
    take_ign: Option<u32>,
    take_last: Option<u32>,
    fires: Vec<(u32, bool)>,
    final_regs: Vec<(Uuid, u32, u32)>,
    final_ign: Option<u32>,
    final_last: Option<u32>,
    final_grant_granter: Uuid,
    final_grant_mask: i32,
    says: Vec<Vec<u8>>,
    errors: Vec<Vec<u8>>,
}

/// The whole recording: the eight sections in the order the oracle runs them.
struct CtlRecording {
    sections: Vec<CtlSection>,
}

impl CtlRecording {
    fn section(&self, name: &str) -> &CtlSection {
        self.sections
            .iter()
            .find(|section| section.name == name)
            .unwrap_or_else(|| panic!("the recording holds no {name} section"))
    }
}

/// The recording and its six script inputs, every tie checked: the digest over
/// the recording, the pin, the engine name, the per-section script hash tied
/// to one of the six inputs, the section names and order, the presence shape,
/// the fire words, the derived item and asset ids, the granter and the
/// final-grant semantics, and the say and shout counts.
fn ctl_recording() -> CtlRecording {
    let text = include_str!("../../../../../fixtures/script-oracle/controls.txt");
    let digest = include_str!("../../../../../fixtures/script-oracle/controls.sha256");
    assert_eq!(
        ctl_sha256(text.as_bytes()),
        digest.trim(),
        "the digest does not cover the recording"
    );
    // The six inputs and the hash each ties to: the recording carries the
    // script hash per section and not the file name, so the sections tie to
    // their source through the hash — every distinct source hashes distinctly
    // (they differ), and a section whose hash matches none fails here.
    let sources: [(&'static str, &str); 6] = [
        (
            include_str!("../../../../../fixtures/script-oracle/controls-take.lsl"),
            "controls-take.lsl",
        ),
        (
            include_str!("../../../../../fixtures/script-oracle/controls-ignore.lsl"),
            "controls-ignore.lsl",
        ),
        (
            include_str!("../../../../../fixtures/script-oracle/controls-passon.lsl"),
            "controls-passon.lsl",
        ),
        (
            include_str!("../../../../../fixtures/script-oracle/controls-retake.lsl"),
            "controls-retake.lsl",
        ),
        (
            include_str!("../../../../../fixtures/script-oracle/controls-yaw.lsl"),
            "controls-yaw.lsl",
        ),
        (
            include_str!("../../../../../fixtures/script-oracle/controls-release.lsl"),
            "controls-release.lsl",
        ),
    ];

    let mut sections: Vec<CtlSection> = Vec::new();
    let mut current: Option<CtlPartial> = None;
    let mut index = 0usize;
    let mut pin_seen = false;
    for line in text.lines() {
        let mut words = line.split(' ');
        match words.next() {
            Some("pin") => {
                assert!(!pin_seen, "the recording holds two pin lines");
                pin_seen = true;
                assert_eq!(
                    words.next(),
                    Some(CTL_PIN),
                    "controls.txt is not the recording at the pin"
                );
                assert!(words.next().is_none(), "a pin line has extra words");
            }
            Some("section") => {
                let name = words
                    .next()
                    .unwrap_or_else(|| panic!("a section line has no name"));
                assert!(words.next().is_none(), "a section line has extra words");
                assert!(
                    index < CTL_SECTIONS.len(),
                    "controls.txt holds a {index}th section"
                );
                assert_eq!(
                    name, CTL_SECTIONS[index],
                    "the sections are not in the recording order"
                );
                if let Some(section) = current.take() {
                    // The section being closed is the one `index - 1` names:
                    // `index` counts the sections the lines have opened.
                    sections.push(ctl_finish(section, index - 1, &sources));
                }
                current = Some(ctl_blank(name.to_owned()));
                index += 1;
            }
            Some(prefix) => {
                let section = current
                    .as_mut()
                    .unwrap_or_else(|| panic!("a {prefix} line before any section"));
                match prefix {
                    "engine" => {
                        let name = words
                            .next()
                            .unwrap_or_else(|| panic!("an engine line has no name"));
                        assert_eq!(
                            name, "InWorldz.Phlox",
                            "the recording ran on {name}, not the shipped Phlox engine"
                        );
                        assert!(words.next().is_none(), "an engine line has extra words");
                        section.engine_seen = true;
                    }
                    "script" => {
                        let hash = words
                            .next()
                            .unwrap_or_else(|| panic!("a script line has no hash"));
                        assert!(words.next().is_none(), "a script line has extra words");
                        section.script_hash = Some(hash.to_owned());
                    }
                    "grant" | "final-grant" => {
                        let granter = ctl_uuid(&mut words, &format!("a {prefix} line"));
                        let mask = ctl_word::<i32>(&mut words, &format!("a {prefix} mask"));
                        assert!(words.next().is_none(), "a {prefix} line has extra words");
                        if prefix == "grant" {
                            section.grant_granter = Some(granter);
                            section.grant_mask = Some(mask);
                        } else {
                            section.final_grant_granter = Some(granter);
                            section.final_grant_mask = Some(mask);
                        }
                    }
                    "item" => {
                        section.item = Some(ctl_uuid(&mut words, "an item line"));
                        let asset_word = words
                            .next()
                            .unwrap_or_else(|| panic!("an item line has no asset word"));
                        assert_eq!(asset_word, "asset", "an item line does not carry its asset");
                        section.asset = Some(ctl_uuid(&mut words, "an item line"));
                        assert!(words.next().is_none(), "an item line has extra words");
                    }
                    "presence" => {
                        section.presence = true;
                        section.presence_id = Some(ctl_uuid(&mut words, "a presence line"));
                        let at_word = words
                            .next()
                            .unwrap_or_else(|| panic!("a presence line has no at word"));
                        assert_eq!(at_word, "at", "a presence line does not carry its position");
                        section.presence_at = Some(ctl_triple(&mut words, "a presence line"));
                        assert!(words.next().is_none(), "a presence line has extra words");
                    }
                    "take-reg" | "final-reg" => {
                        let key = ctl_uuid(&mut words, &format!("a {prefix} line"));
                        let event = ctl_word::<u32>(&mut words, &format!("a {prefix} event word"));
                        let ignore =
                            ctl_word::<u32>(&mut words, &format!("a {prefix} ignore word"));
                        assert!(words.next().is_none(), "a {prefix} line has extra words");
                        if prefix == "take-reg" {
                            section.take_regs.push((key, event, ignore));
                        } else {
                            section.final_regs.push((key, event, ignore));
                        }
                    }
                    "take-ign" | "final-ign" => {
                        let value = ctl_word::<u32>(&mut words, &format!("a {prefix} line"));
                        assert!(words.next().is_none(), "a {prefix} line has extra words");
                        if prefix == "take-ign" {
                            section.take_ign = Some(value);
                        } else {
                            section.final_ign = Some(value);
                        }
                    }
                    "take-last" | "final-last" => {
                        let value = ctl_word::<u32>(&mut words, &format!("a {prefix} line"));
                        assert!(words.next().is_none(), "a {prefix} line has extra words");
                        if prefix == "take-last" {
                            section.take_last = Some(value);
                        } else {
                            section.final_last = Some(value);
                        }
                    }
                    "fire" => {
                        let word = ctl_word::<u32>(&mut words, "a fire line");
                        let posts = words
                            .next()
                            .unwrap_or_else(|| panic!("a fire line carries no post flag"));
                        assert!(
                            posts == "posts" || posts == "silent",
                            "a fire line carries {posts}, not posts or silent"
                        );
                        assert!(words.next().is_none(), "a fire line has extra words");
                        section.fires.push((word, posts == "posts"));
                    }
                    "said" => {
                        let channel = words
                            .next()
                            .unwrap_or_else(|| panic!("a said line has no channel"));
                        assert_eq!(channel, "0", "a said line carries channel {channel}, not 0");
                        let hex = words
                            .next()
                            .unwrap_or_else(|| panic!("a said line has no hex"));
                        assert!(words.next().is_none(), "a said line has extra words");
                        section.says.push(ctl_hex_decode(hex));
                    }
                    "error" => {
                        let hex = words
                            .next()
                            .unwrap_or_else(|| panic!("an error line has no hex"));
                        assert!(words.next().is_none(), "an error line has extra words");
                        section.errors.push(ctl_hex_decode(hex));
                    }
                    other => {
                        panic!("controls.txt holds an unrecognised line: {line} (from {other})")
                    }
                }
            }
            None => {}
        }
    }
    assert!(pin_seen, "controls.txt holds no pin line");
    let Some(last) = current.take() else {
        panic!("controls.txt holds no section");
    };
    sections.push(ctl_finish(last, index.saturating_sub(1), &sources));
    assert_eq!(
        sections.len(),
        CTL_SECTIONS.len(),
        "the recording holds {} sections, not {}",
        sections.len(),
        CTL_SECTIONS.len()
    );
    CtlRecording { sections }
}

/// A section under construction: every tie the finish checks starts unset.
struct CtlPartial {
    name: String,
    engine_seen: bool,
    script_hash: Option<String>,
    grant_granter: Option<Uuid>,
    grant_mask: Option<i32>,
    item: Option<Uuid>,
    asset: Option<Uuid>,
    presence: bool,
    presence_id: Option<Uuid>,
    presence_at: Option<[f32; 3]>,
    take_regs: Vec<(Uuid, u32, u32)>,
    take_ign: Option<u32>,
    take_last: Option<u32>,
    fires: Vec<(u32, bool)>,
    final_regs: Vec<(Uuid, u32, u32)>,
    final_ign: Option<u32>,
    final_last: Option<u32>,
    final_grant_granter: Option<Uuid>,
    final_grant_mask: Option<i32>,
    says: Vec<Vec<u8>>,
    errors: Vec<Vec<u8>>,
}

fn ctl_blank(name: String) -> CtlPartial {
    CtlPartial {
        name,
        engine_seen: false,
        script_hash: None,
        grant_granter: None,
        grant_mask: None,
        item: None,
        asset: None,
        presence: false,
        presence_id: None,
        presence_at: None,
        take_regs: Vec::new(),
        take_ign: None,
        take_last: None,
        fires: Vec::new(),
        final_regs: Vec::new(),
        final_ign: None,
        final_last: None,
        final_grant_granter: None,
        final_grant_mask: None,
        says: Vec::new(),
        errors: Vec::new(),
    }
}

/// One section's ties, checked whole: the engine ran the shipped Phlox, the
/// script hash ties to one of the six inputs, the item and asset are the
/// derived pair for the section's ordinal (the tool's fixed numbering), the
/// granter is the section's expected one, the presence shape and the fire
/// words are the pinned tables, the state lines are present exactly where the
/// section ran with a presence, the final grant follows the run's semantics,
/// and the say and shout counts are the recording's own shape.
fn ctl_finish(partial: CtlPartial, index: usize, sources: &[(&'static str, &str)]) -> CtlSection {
    let name = partial.name;
    assert!(
        partial.engine_seen,
        "the {name} section holds no engine line"
    );
    let script_hash = partial
        .script_hash
        .unwrap_or_else(|| panic!("the {name} section holds no script line"));
    let found = sources
        .iter()
        .find(|(source, _)| ctl_sha256(source.as_bytes()) == script_hash)
        .unwrap_or_else(|| {
            panic!("the {name} section's script hash matches none of the six inputs")
        });
    // Through the reference's field, so the script keeps its `'static` life:
    // the section replays the very input the digest covers.
    let script: &'static str = found.0;
    // The tool's fixed numbering: the section's ordinal (1-based) under the
    // item and asset prefixes.
    let ordinal = index + 1;
    let item = partial
        .item
        .unwrap_or_else(|| panic!("the {name} section holds no item line"));
    let asset = partial
        .asset
        .unwrap_or_else(|| panic!("the {name} section holds no asset line"));
    assert_eq!(
        item,
        Uuid::from_u128(0x4750_0100 + ordinal as u128),
        "the {name} section's item is not the derived pair"
    );
    assert_eq!(
        asset,
        Uuid::from_u128(0x4750_0200 + ordinal as u128),
        "the {name} section's asset is not the derived pair"
    );
    let grant_granter = partial
        .grant_granter
        .unwrap_or_else(|| panic!("the {name} section holds no grant line"));
    let grant_mask = partial
        .grant_mask
        .unwrap_or_else(|| panic!("the {name} section holds no grant line"));
    let expected_granter = if index == 0 {
        Uuid::nil()
    } else {
        Uuid::from_u128(CTL_GRANTER)
    };
    assert_eq!(
        grant_granter, expected_granter,
        "the {name} section ran under a different granter than the pinned one"
    );
    assert!(
        partial.presence == CTL_PRESENCE[index],
        "the {name} section's presence shape changed"
    );
    if partial.presence {
        let presence_id = partial
            .presence_id
            .unwrap_or_else(|| panic!("the {name} section's presence line carries no id"));
        assert!(
            partial.presence_at.is_some(),
            "the {name} section's presence line carries no position"
        );
        assert_eq!(
            presence_id, grant_granter,
            "the {name} section logged in an agent that is not its granter"
        );
        assert!(
            partial.take_ign.is_some() && partial.take_last.is_some(),
            "the {name} section holds no take-phase state lines"
        );
    } else {
        assert!(
            partial.take_regs.is_empty()
                && partial.take_ign.is_none()
                && partial.take_last.is_none(),
            "the {} section holds state lines but ran without a presence",
            name
        );
    }
    assert_eq!(
        partial.fires,
        CTL_FIRES[index].to_vec(),
        "the {name} section's fires changed"
    );
    assert_eq!(
        partial.says.len(),
        CTL_SAYS[index],
        "the {name} section recorded {} says, not {}",
        partial.says.len(),
        CTL_SAYS[index]
    );
    assert_eq!(
        partial.errors.len(),
        CTL_ERRORS[index],
        "the {name} section recorded {} shouts, not {}",
        partial.errors.len(),
        CTL_ERRORS[index]
    );
    // The final grant: the release section's run ends with the pin's
    // EndPermissions zeroing the granter and the bit; every other section's
    // take writes no grant, so the run leaves what the rig wrote.
    let final_grant_granter = partial
        .final_grant_granter
        .unwrap_or_else(|| panic!("the {name} section holds no final-grant line"));
    let final_grant_mask = partial
        .final_grant_mask
        .unwrap_or_else(|| panic!("the {name} section holds no final-grant line"));
    if CTL_SECTIONS[index] == "release" {
        assert_eq!(
            (final_grant_granter, final_grant_mask),
            (Uuid::nil(), 0),
            "the release section's run did not zero the grant"
        );
    } else {
        assert_eq!(
            (final_grant_granter, final_grant_mask),
            (grant_granter, grant_mask),
            "the {name} section's run moved the grant"
        );
    }
    CtlSection {
        name,
        presence: partial.presence,
        presence_at: partial.presence_at.unwrap_or([0.0; 3]),
        grant_granter,
        grant_mask,
        item,
        script,
        take_regs: partial.take_regs,
        take_ign: partial.take_ign,
        take_last: partial.take_last,
        fires: partial.fires,
        final_regs: partial.final_regs,
        final_ign: partial.final_ign,
        final_last: partial.final_last,
        final_grant_granter,
        final_grant_mask,
        says: partial.says,
        errors: partial.errors,
    }
}

/// One stored part for the replay: the replay's own part uuid under the
/// recorded item id with the section's recorded grant, the script row carrying
/// the LSL types the gates read (as the frame tests' part does), and the tool's
/// owner.
fn ctl_part(section: &CtlSection) -> ObjectPart {
    let mut part = crate::xml::blank_part();
    part.uuid = Uuid::from_u128(CTL_REPLAY_PART);
    part.owner_id = Uuid::from_u128(CTL_OWNER);
    let mut script = crate::xml::blank_item(1);
    script.item_id = section.item;
    script.inv_type = crate::region_start::INV_TYPE_LSL;
    script.asset_type = crate::stored_scene::ASSET_TYPE_LSL_TEXT;
    script.running = true;
    script.perms_granter = section.grant_granter;
    script.perms_mask = section.grant_mask;
    part.items.push(script);
    part
}

/// A frame holding one group with the section's part, as the animation
/// replay's.
fn ctl_frame(section: &CtlSection) -> TerrainFrame {
    TerrainFrame::with_objects(
        None,
        Arc::new(vec![ObjectGroup {
            from_item_id: Uuid::nil(),
            rez_parameter: None,
            parts: vec![ctl_part(section)],
        }]),
        None,
    )
    .expect("the frame starts")
}

/// The region start of the section's script through the frame, and the notes
/// channel the fires' says arrive on: the answer's says, the whole run's says
/// through the `state_entry` completion, and the script thread the fires' pump
/// runs.
///
/// The wait is the animation replay's: a drive is bounded
/// (`script.region-start-slices`), so on a slow host the first drive stops
/// with `state_entry` still in flight and the session goes back to the script
/// thread's run queue; every drive hands its says before its ran list, which
/// leaves the run whole by the time the completion arrives.
fn start_ctl_script(
    frame: &TerrainFrame,
    section: &CtlSection,
) -> (
    Vec<HostSay>,
    Vec<HostSay>,
    std::sync::mpsc::Receiver<RegionNote>,
    Arc<ScriptThread>,
) {
    let item = RegionScriptItem {
        item_id: section.item,
        part_id: Uuid::from_u128(CTL_REPLAY_PART),
        asset_id: Uuid::nil(),
    };
    let (tx, rx) = std::sync::mpsc::channel();
    let sink: RegionSink = Box::new(move |note| {
        let _ = tx.send(note);
    });
    let outcome = frame
        .start_region_script(
            item,
            section.script.as_bytes(),
            true,
            sink,
            shipped_layout(),
        )
        .expect("the frame is running")
        .blocking_wait()
        .expect("the script started");
    let answer = match outcome {
        RegionScriptOutcome::Started { says, .. } => says,
        other => panic!("the {} section did not start: {other:?}", section.name),
    };
    let mut run: Vec<HostSay> = Vec::new();
    let mut finished = false;
    let deadline = Instant::now() + CTL_WAIT;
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
                "the {} section's start did not finish within {CTL_WAIT:?}: {error}, \
                 after {} said lines",
                section.name,
                run.len()
            ),
        }
    }
    let thread = frame
        .script_thread_handle()
        .expect("the frame is running")
        .blocking_wait()
        .expect("the handle was read")
        .expect("the frame's worker started no script thread");
    (answer, run, rx, thread)
}

/// Every note the sink has already handed over, the controls frame tests'
/// read: a synchronous drive leaves its notes in the channel before its reply.
fn drain_ready_notes(rx: &std::sync::mpsc::Receiver<RegionNote>) -> Vec<HostSay> {
    let mut says = Vec::new();
    while let Ok(note) = rx.try_recv() {
        match note {
            RegionNote::Says(batch) => says.extend(batch),
            RegionNote::Ran(_) => {}
            other => panic!("the sink got {other:?}"),
        }
    }
    says
}

/// Drive the section's fires through the frame's own agent-update path — the
/// call site the recording's `fire` lines stand for — and collect the run's
/// says. Each fire is the granter's next update: a distinct raw word, so the
/// pin's change rule keeps every one significant regardless of the spacing,
/// and the first is the presence's first, so the force gap keeps it. A fire
/// the run expects to post gets its pump right after the update; every fire
/// gets one, so a post that came late still lands before the next fire's
/// compare. After the last fire the settle loop waits for the recording's
/// whole channel-0 list, then one more window, so an extra post lands where
/// the compare below refuses it.
fn drive_fires(
    frame: &TerrainFrame,
    section: &CtlSection,
    rx: &std::sync::mpsc::Receiver<RegionNote>,
    thread: &Arc<ScriptThread>,
    run: &mut Vec<HostSay>,
) {
    let agent = section.grant_granter;
    let base = clock_ms(Instant::now());
    for (index, &(word, _posts)) in section.fires.iter().enumerate() {
        frame
            .agent_update(
                agent,
                walking_update(base + 10 * index as u64, index as u32 + 1, word),
            )
            .expect("the frame is running");
        wait_frames(frame, 2);
        let report = thread.set_region_clock(None).expect("the clock was set");
        assert!(
            !report.capped,
            "the pump hit a cap after fire {} of the {} section",
            index + 1,
            section.name
        );
        run.extend(drain_ready_notes(rx));
    }
    let want = section.says.len();
    let deadline = Instant::now() + CTL_WAIT;
    loop {
        let delivered = run.iter().filter(|say| say.channel == 0).count();
        if delivered >= want {
            break;
        }
        assert!(
            Instant::now() < deadline,
            "the {} section delivered {delivered} channel-0 says of the recorded {want} \
             within {CTL_WAIT:?}",
            section.name
        );
        wait_frames(frame, 2);
        thread.set_region_clock(None).expect("the clock was set");
        run.extend(drain_ready_notes(rx));
    }
    // One settle window past the last recorded say.
    wait_frames(frame, 2);
    thread.set_region_clock(None).expect("the clock was set");
    run.extend(drain_ready_notes(rx));
}

/// The presence's control state, read back on the frame thread after the
/// calls, the fires and the drains landed in frame order.
fn ctl_state(frame: &TerrainFrame, agent: Uuid) -> Option<AgentControlState> {
    frame
        .control_state(agent)
        .expect("the frame is running")
        .blocking_wait()
        .expect("the state was read")
}

/// The stored item's grant, read back after the run.
fn ctl_grant(frame: &TerrainFrame, item: Uuid) -> (Uuid, i32) {
    let local = frame
        .local_id_of_uuid(Uuid::from_u128(CTL_REPLAY_PART))
        .expect("the stored part resolved");
    frame
        .objects
        .part_item_grant(local, item)
        .expect("the item carries a grant row")
}

/// Every said line against the recording, byte for byte, by position: the
/// channel and the order are all the pin's.
fn assert_ctl_says(what: &str, got: &[Vec<u8>], recorded: &[Vec<u8>]) {
    assert_eq!(
        got.len(),
        recorded.len(),
        "the {what} section said {} channel-0 lines, the pin recorded {}",
        got.len(),
        recorded.len()
    );
    for (index, (say, want)) in got.iter().zip(recorded).enumerate() {
        assert_eq!(
            say,
            want,
            "line {index} of the {what} section: Ferroan says {:?}, the pin recorded {:?}",
            String::from_utf8_lossy(say),
            String::from_utf8_lossy(want)
        );
    }
}

/// One section's whole replay: the part under the recorded grant, the
/// granter logged in and at rest when the section ran with a presence, the
/// script run through the region-start path, the take-phase state against the
/// recording, the fires driven through the frame's agent-update path, the
/// final state and the final grant against the recording, and every
/// channel-0 say byte for byte.
fn run_ctl_section(recording: &CtlRecording, name: &str) {
    let section = recording.section(name);
    let frame = ctl_frame(section);
    if section.presence {
        login(&frame, section.grant_granter, pose_at(section.presence_at));
        reuse(&frame, section.grant_granter);
    }
    let (answer, mut run, rx, thread) = start_ctl_script(&frame, section);
    // The answer is the run's head: the first drive's says, in order. A host
    // whose first drive finishes the start holds the whole recording's head in
    // both; a slow one holds the head in the answer and all of it in the run.
    assert!(
        run.starts_with(&answer),
        "the {} section's answer is not the head of its run: the answer holds {} lines, the run {}",
        name,
        answer.len(),
        run.len()
    );
    // The take-phase state: the registrations, the ignore union and the last
    // commands the take left, read where the run reads them — after the
    // state_entry settled and before any fire. The read-out carries the two
    // words in the pin's `ScriptControllers` declaration order (frame.rs maps
    // `ignore_controls` before `event_controls`, 61-67), while the recording's
    // `reg` lines carry them event first then ignore — the order the fan-out's
    // two reads take — so the compare maps one onto the other by name.
    if section.presence {
        let state = ctl_state(&frame, section.grant_granter).expect("the state");
        let regs: Vec<(Uuid, u32, u32)> = state
            .registrations
            .iter()
            .map(|(item, ignore, event)| (*item, *event, *ignore))
            .collect();
        assert_eq!(
            regs, section.take_regs,
            "the {} section's take left different registrations",
            name
        );
        assert_eq!(
            state.ignored_controls,
            section.take_ign.expect("the parse holds the take-ign line"),
            "the {} section's take left a different ignore union",
            name
        );
        assert_eq!(
            state.last_commands,
            section
                .take_last
                .expect("the parse holds the take-last line"),
            "the {} section's take left different last commands",
            name
        );
    }
    drive_fires(&frame, section, &rx, &thread, &mut run);
    // The final state: what the fires and the take left, read out and mapped
    // as the take-phase state is.
    if section.presence {
        let state = ctl_state(&frame, section.grant_granter).expect("the state");
        let regs: Vec<(Uuid, u32, u32)> = state
            .registrations
            .iter()
            .map(|(item, ignore, event)| (*item, *event, *ignore))
            .collect();
        assert_eq!(
            regs, section.final_regs,
            "the {} section left different registrations",
            name
        );
        assert_eq!(
            state.ignored_controls,
            section
                .final_ign
                .expect("the parse holds the final-ign line"),
            "the {} section left a different ignore union",
            name
        );
        assert_eq!(
            state.last_commands,
            section
                .final_last
                .expect("the parse holds the final-last line"),
            "the {} section left different last commands",
            name
        );
    }
    let (granter, mask) = ctl_grant(&frame, section.item);
    assert_eq!(
        (granter, mask),
        (section.final_grant_granter, section.final_grant_mask),
        "the {} section left a different final grant",
        name
    );
    // The channel-0 says, in order, byte for byte: the key reads, the markers
    // and the control events the handler said.
    let got: Vec<Vec<u8>> = run
        .iter()
        .filter(|say| say.channel == 0)
        .map(|say| say.message.clone())
        .collect();
    assert_ctl_says(name, &got, &section.says);
    // The spoken shouts, in order: the no-grant section's refusal rides the
    // frame's answer as the `ValueDelayed` shout the shim speaks before the
    // value, and every other section's take and run speaks none. The recording
    // keeps them as `error` lines beside the `said` lines, each stream in its
    // own order, and the compare runs per stream.
    let shouted: Vec<Vec<u8>> = run
        .iter()
        .filter(|say| say.channel == DEBUG_CHANNEL)
        .map(|say| say.message.clone())
        .collect();
    assert_eq!(
        shouted, section.errors,
        "the {} section shouted different DEBUG_CHANNEL lines",
        name
    );
}

/// The no-grant section: the zero granter and the empty mask. The take is the
/// pin's refusal — the `ShoutError` line held as the section's recorded count
/// — the key read answers the zero key, nothing registers, and there is no
/// presence for the fan-out to run on.
#[test]
fn the_no_grant_section_matches_the_phlox_recording() {
    let recording = ctl_recording();
    run_ctl_section(&recording, "no-grant");
}

/// The grant-no-presence section: the take-controls bit with the granter
/// named on the item but no presence in the scene. The gate passes and
/// `World.GetScenePresence` answers null, so the take is the pin's silent
/// return (LSLSystemAPI.cs 3430-3432): the grant line stays what the rig
/// wrote and a presence-blind registration would show a `take-reg` line here.
#[test]
fn the_grant_no_presence_section_matches_the_phlox_recording() {
    let recording = ctl_recording();
    run_ctl_section(&recording, "grant-no-presence");
}

/// The ignore-only section: the (pass_on 0, accept 0) take leg (6474-6478) —
/// the word registers as ignore alone and the event word stays zero, so both
/// fires post nothing: `localHeld` and `localChange` are both zero against a
/// zero event word (6725-6731), and a fan-out that posted for any
/// registration would say here.
#[test]
fn the_ignore_only_section_matches_the_phlox_recording() {
    let recording = ctl_recording();
    run_ctl_section(&recording, "ignore-only");
}

/// The taken section: the wiki's default take, (pass_on 0, accept 1)
/// (6481-6485). The fires are the held and the released edge of
/// `AGENT_CONTROL_AT_POS`: the held edge posts held 1 changed 1, the released
/// edge posts held 0 changed 1 (6717-6735), and `LastCommands` rides the
/// mapped word between them.
#[test]
fn the_taken_section_matches_the_phlox_recording() {
    let recording = ctl_recording();
    run_ctl_section(&recording, "taken");
}

/// The pass-on section: the (pass_on 1, accept 1) leg (6487-6490) — the whole
/// ignore word clears and the event word carries the take. The fires post the
/// same held and released edges as `taken`; the ignore word is what tells the
/// two sections apart.
#[test]
fn the_pass_on_section_matches_the_phlox_recording() {
    let recording = ctl_recording();
    run_ctl_section(&recording, "pass-on");
}

/// The pass-on-remove section: the (pass_on 1, accept 0) re-take over a live
/// take (6495-6503) — the registration is removed and its bits come out of
/// the ignore word, so the fires post nothing: the dictionary is empty and
/// the fan-out's own `Count <= 0` return (6683-6685) ends the call.
#[test]
fn the_pass_on_remove_section_matches_the_phlox_recording() {
    let recording = ctl_recording();
    run_ctl_section(&recording, "pass-on-remove");
}

/// The yaw section: the take word is `AGENT_CONTROL_YAW_POS` (1 << 8), which
/// the fan-out's yaw leg maps onto `CONTROL_ROT_LEFT` (6711-6718) — the bit
/// is outside both masks the mapping rides, so without the yaw leg the mapped
/// word is zero and the fires post nothing. The held edge posts held 256
/// changed 256 and the released edge held 0 changed 256 (`localChange =
/// localHeld ^ localLast` against the stored word), tying the yaw mapping
/// through the engine's own post and the script's handler.
#[test]
fn the_yaw_section_matches_the_phlox_recording() {
    let recording = ctl_recording();
    run_ctl_section(&recording, "yaw");
}

/// The release section: the take, then `llReleaseControls` inside the same
/// `state_entry` — `EndPermissions` (3472-3501) drops the Control record,
/// unregisters, ends the grant bit and zeroes the granter with it
/// (`PermsChange`, 3201-3222). The key read after answers the zero key, the
/// final grant carries zero and 0, and the fire posts nothing: the
/// registration is gone, and `SendControlsToScripts` returns before it moves
/// `LastCommands` (6683-6685).
#[test]
fn the_release_section_matches_the_phlox_recording() {
    let recording = ctl_recording();
    run_ctl_section(&recording, "release");
}

fn ctl_uuid<'a>(words: &mut impl Iterator<Item = &'a str>, what: &str) -> Uuid {
    let word = words.next().unwrap_or_else(|| panic!("{what} has no UUID"));
    Uuid::parse_str(word).unwrap_or_else(|error| panic!("{what} carries no UUID: {word}: {error}"))
}

fn ctl_word<'a, T: std::str::FromStr>(words: &mut impl Iterator<Item = &'a str>, what: &str) -> T
where
    T::Err: std::fmt::Display,
{
    let word = words
        .next()
        .unwrap_or_else(|| panic!("{what} has no value"));
    word.parse()
        .unwrap_or_else(|error| panic!("{what} is not a number: {word}: {error}"))
}

/// The three values of one position line, as the tool's `V` writes them (the
/// .NET round-trip text, invariant), every one parsing back to the float it
/// names.
fn ctl_triple<'a>(words: &mut impl Iterator<Item = &'a str>, what: &str) -> [f32; 3] {
    let mut value = [0f32; 3];
    for (index, slot) in value.iter_mut().enumerate() {
        let word = words
            .next()
            .unwrap_or_else(|| panic!("{what} has no value {index}"));
        *slot = word
            .parse()
            .unwrap_or_else(|error| panic!("{what} value is not a number: {word}: {error}"));
    }
    value
}

fn ctl_hex_decode(text: &str) -> Vec<u8> {
    assert!(
        text.len().is_multiple_of(2),
        "the hex in the recording has a half byte"
    );
    (0..text.len() / 2)
        .map(|i| u8::from_str_radix(&text[2 * i..2 * i + 2], 16).expect("the hex is not hex"))
        .collect()
}

fn ctl_sha256(bytes: &[u8]) -> String {
    use sha2::{Digest, Sha256};
    Sha256::digest(bytes)
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect()
}
