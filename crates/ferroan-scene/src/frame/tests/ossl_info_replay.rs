// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

//! Q531's (P4.G18.2) engine-identity and volume-detect recording against the
//! pin: `fixtures/script-oracle/ossl-info.txt`, written by `tools/script-oracle`
//! from a real Phlox engine on the Tranquillity pin with the pin's own Jolt
//! module attached, replayed here on the Ferroan frame through the
//! region-start path — the entry the production region start runs and the
//! entry the bridge's part owner serves (D39: the frame owns the scene state,
//! and the writes the calls make run here, in frame order).
//!
//! The recording holds eighteen sections in three groups. The engine
//! sections say the type, the name and `osCheckODE` under the three gate
//! stances the pin's own configuration can turn (the shipped ceiling, the
//! function's Allow line, the threat ceiling), so a handler that answers the
//! type from a constant without the gate, that throws where the pin's
//! non-throwing body answers `""`, or that reads the name or the ODE test at
//! the wrong level, fails the compare. The disabled sections run the same
//! four bindings under `AllowOSFunctions = false`: the non-throwing one runs
//! on and says the empty answer, and the three bare `OsslCheck()` bindings
//! stop the script with the pin's text — the start's refusal, the kill note
//! and the shout's bytes are all compared, and the volume section's flags
//! stand as they stood, the write never having run. The volume sections read
//! the parts' physics, phantom and volume-detect bits around each run, so
//! the phantom rules (on forces phantom, off clears the phantom its own on
//! set, off keeps a phantom the script never volume-detected), the `detect
//! != 0` reading (two and negative are on), the child's root-flags rule, the
//! group's volume-detect guard, the attachment guard and the physical root
//! all fail the compare when Ferroan answers differently.
//!
//! The rules the recording cannot carry are tested beside the replay, on the
//! frame's own request channel — the bridge's shape: the gone part's
//! null-host answer (a part derezzed before its script rezzes never runs the
//! script at all, as the scale replay's doc records), the call without its
//! integer (the shape the generated arm's counts check cannot produce), and
//! the owner a `OWNERUUID` grant line reads — the gate context the pin's
//! `Test` builds from `m_host`, which no recorded section varies.
//!
//! `ossl-info-*.lsl` are the nine scripts the recording is of; each
//! section's `script` line ties it to its file, and `ossl-info.sha256`
//! covers the recording.

use super::*;
use ferroan_scripting::{RegionNote, SceneArgs};

/// The pin the recording is of (REFERENCES.md, `OpenSim-Tranquillity`).
const OSSL_INFO_PIN: &str = "7dbaf74dd6d4c520d31875b7e37a31fade29323a";

/// The longest the replay waits for the frame's answer and the sink's last
/// note. The start answer itself is the region start's own wait; the notes
/// ride the same channel.
const OSSL_INFO_WAIT: Duration = Duration::from_secs(30);
const OSSL_INFO_SETTLE: Duration = Duration::from_millis(500);

/// The replay's part, item and owner ids, distinct from every other test's.
const OSSL_INFO_ROOT: u128 = 0x531_0001;
const OSSL_INFO_CHILD: u128 = 0x531_0002;
const OSSL_INFO_ITEM: u128 = 0x531_0010;
const OSSL_INFO_OWNER: u128 = 0x531_0020;
/// The creator the gate's item test carries (Q533's review round): the
/// script item row's own creator, and the uuid a grant names beside it.
const OSSL_INFO_CREATOR: u128 = 0x531_0030;
const OSSL_INFO_GRANT_OTHER: u128 = 0x531_0031;

/// The recording's sections, in the order the oracle runs them.
const OSSL_INFO_SECTIONS: [&str; 18] = [
    "engine-default",
    "engine-allow",
    "engine-threat",
    "disabled-type",
    "disabled-name",
    "disabled-ode",
    "disabled-volume",
    "volume-root-on",
    "volume-root-off",
    "volume-off-keeps-phantom",
    "volume-off-clears-phantom",
    "volume-two",
    "volume-neg",
    "volume-zero",
    "volume-child",
    "volume-child-rootvd",
    "volume-attachment",
    "volume-physical-root",
];

/// The three sections the pin's gate stops: the killing ones.
fn ossl_info_is_kill(name: &str) -> bool {
    matches!(name, "disabled-name" | "disabled-ode" | "disabled-volume")
}

/// The sections whose flag reads the recording carries.
fn ossl_info_wants_flags(name: &str) -> bool {
    name.starts_with("volume-") || name == "disabled-volume"
}

/// The section the parse is filling: every line but the header's belongs to
/// the section above it, and a line before any section fails the test.
fn current_section(sections: &mut [OsslInfoSection]) -> &mut OsslInfoSection {
    sections
        .last_mut()
        .expect("an ossl-info.txt line before any section")
}

/// One recorded section: its name, its script hash, the kill asset, the
/// says in order, the flag reads before and after, and the state lines.
struct OsslInfoSection {
    name: String,
    script: Option<String>,
    asset: Option<String>,
    says: Vec<HostSay>,
    flags_before: Vec<(String, PartFlagState)>,
    flags_after: Vec<(String, PartFlagState)>,
    run_state: Option<String>,
    queue: Option<usize>,
    status: Option<String>,
    on_run_queue: Option<String>,
}

impl OsslInfoSection {
    fn new(name: &str) -> Self {
        Self {
            name: name.to_owned(),
            script: None,
            asset: None,
            says: Vec::new(),
            flags_before: Vec::new(),
            flags_after: Vec::new(),
            run_state: None,
            queue: None,
            status: None,
            on_run_queue: None,
        }
    }

    /// The flag read of one part and moment, by the recording's word.
    fn flag(&self, what: &str, before: bool) -> PartFlagState {
        let entries = if before {
            &self.flags_before
        } else {
            &self.flags_after
        };
        let (_, state) = entries
            .iter()
            .find(|(name, _)| name == what)
            .unwrap_or_else(|| {
                panic!(
                    "the {} section records no {what} {} flags",
                    self.name,
                    if before { "before" } else { "after" }
                )
            });
        *state
    }

    /// The pin's stop text, from the status line.
    fn terminated(&self) -> String {
        self.status
            .as_deref()
            .and_then(|status| {
                status
                    .split_once("terminated=")
                    .map(|(_, text)| text.to_owned())
            })
            .unwrap_or_else(|| panic!("the {} section's status records no termination", self.name))
    }
}

/// The recording and every tie it holds: the digest over it, the pin, the
/// engine, the attached physics module, the script hash per section, the
/// section order, and the state lines each section's shape requires.
fn ossl_info_recording() -> Vec<OsslInfoSection> {
    let text = include_str!("../../../../../fixtures/script-oracle/ossl-info.txt");
    let digest = include_str!("../../../../../fixtures/script-oracle/ossl-info.sha256");
    assert_eq!(
        ossl_info_sha256(text.as_bytes()),
        digest.trim(),
        "the digest does not cover the recording"
    );
    let mut sections: Vec<OsslInfoSection> = Vec::new();
    for line in text.lines() {
        let mut words = line.split(' ');
        match words.next() {
            Some("pin") => {
                assert_eq!(
                    words.next(),
                    Some(OSSL_INFO_PIN),
                    "ossl-info.txt is not the recording at the pin"
                );
                assert!(words.next().is_none(), "a pin line has extra words");
            }
            Some("engine") => {
                assert_eq!(
                    words.next(),
                    Some("InWorldz.Phlox"),
                    "ossl-info.txt was not recorded on the pinned Phlox engine"
                );
                assert!(words.next().is_none(), "an engine line has extra words");
            }
            Some("physics") => {
                assert_eq!(
                    words.next(),
                    Some("JoltScene"),
                    "ossl-info.txt was not recorded with the pin's Jolt module attached"
                );
                assert!(words.next().is_none(), "a physics line has extra words");
            }
            Some("section") => {
                let name = words
                    .next()
                    .unwrap_or_else(|| panic!("a section line has no name"));
                assert!(words.next().is_none(), "a section line has extra words");
                sections.push(OsslInfoSection::new(name));
            }
            Some("script") => {
                current_section(&mut sections).script = Some(
                    words
                        .next()
                        .unwrap_or_else(|| panic!("a script line has no hash"))
                        .to_owned(),
                );
                assert!(words.next().is_none(), "a script line has extra words");
            }
            Some("asset") => {
                current_section(&mut sections).asset = Some(
                    words
                        .next()
                        .unwrap_or_else(|| panic!("an asset line has no id"))
                        .to_owned(),
                );
                assert!(words.next().is_none(), "an asset line has extra words");
            }
            Some("said") => {
                let channel: i32 = words
                    .next()
                    .expect("a said line has no channel")
                    .parse()
                    .expect("the said channel is a number");
                let bytes = ossl_info_hex_decode(words.next().expect("a said line has no hex"));
                assert!(words.next().is_none(), "a said line has extra words");
                current_section(&mut sections).says.push(HostSay {
                    channel,
                    message: bytes,
                });
            }
            Some("flags") => {
                let what = words
                    .next()
                    .unwrap_or_else(|| panic!("a flags line has no part"));
                let when = words
                    .next()
                    .unwrap_or_else(|| panic!("a flags line has no before or after"));
                let state = ossl_info_flag_state(&mut words);
                let section = current_section(&mut sections);
                match when {
                    "before" => section.flags_before.push((what.to_owned(), state)),
                    "after" => section.flags_after.push((what.to_owned(), state)),
                    other => panic!("unknown flags moment {other} in ossl-info.txt"),
                }
            }
            Some("run-state") => {
                current_section(&mut sections).run_state = Some(
                    words
                        .next()
                        .unwrap_or_else(|| panic!("a run-state line has no state"))
                        .to_owned(),
                );
                assert!(words.next().is_none(), "a run-state line has extra words");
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
            Some("status") => {
                // The status line carries the termination text with spaces
                // in it: everything after the first word is the record.
                let rest = line
                    .split_once(' ')
                    .map(|(_, rest)| rest.to_owned())
                    .expect("a status line has no value");
                current_section(&mut sections).status = Some(rest);
            }
            Some("on-run-queue") => {
                current_section(&mut sections).on_run_queue = Some(
                    words
                        .next()
                        .unwrap_or_else(|| panic!("an on-run-queue line has no value"))
                        .to_owned(),
                );
                assert!(
                    words.next().is_none(),
                    "an on-run-queue line has extra words"
                );
            }
            _ => panic!("unknown line in ossl-info.txt: {line}"),
        }
    }

    let names: Vec<&str> = sections
        .iter()
        .map(|section| section.name.as_str())
        .collect();
    assert_eq!(
        names, OSSL_INFO_SECTIONS,
        "the recording's sections are not the eighteen of the plan"
    );
    for section in &sections {
        let script = ossl_info_script(&section.name);
        assert_eq!(
            section.script.as_deref(),
            Some(ossl_info_sha256(script.as_bytes()).as_str()),
            "the {} section is not the recording of its script",
            section.name
        );
        assert!(
            !section.says.is_empty(),
            "the {} section said nothing",
            section.name
        );
        if ossl_info_is_kill(&section.name) {
            let status = section
                .status
                .as_deref()
                .unwrap_or_else(|| panic!("the {} section records no status", section.name));
            assert!(
                status.contains("RunState=Killed") && status.contains("GeneralEnable=False"),
                "the {} section's status is {status}",
                section.name
            );
            assert_eq!(
                section.on_run_queue.as_deref(),
                Some("false"),
                "the {} section's script is on the run queue",
                section.name
            );
            assert!(
                section.asset.is_some(),
                "the {} section records no kill asset",
                section.name
            );
            assert!(
                section.run_state.is_none() && section.queue.is_none(),
                "a killing section carries a finish state"
            );
        } else {
            assert_eq!(
                section.run_state.as_deref(),
                Some("Waiting"),
                "the {} section did not finish waiting",
                section.name
            );
            assert_eq!(
                section.queue,
                Some(0),
                "the {} section left events in the queue",
                section.name
            );
            assert!(
                section.asset.is_none()
                    && section.on_run_queue.is_none()
                    && section.status.is_none(),
                "a finishing section carries a kill record"
            );
        }
        if ossl_info_wants_flags(&section.name) {
            assert!(
                section.flags_before.iter().any(|(what, _)| what == "root")
                    && section.flags_after.iter().any(|(what, _)| what == "root"),
                "the {} section does not record the root's flags around its run",
                section.name
            );
        } else {
            assert!(
                section.flags_before.is_empty() && section.flags_after.is_empty(),
                "the {} section records flags it has no business reading",
                section.name
            );
        }
        if matches!(
            section.name.as_str(),
            "volume-child" | "volume-child-rootvd"
        ) {
            for entries in [&section.flags_before, &section.flags_after] {
                assert!(
                    entries.iter().any(|(what, _)| what == "child"),
                    "the {} section does not record the child's flags",
                    section.name
                );
            }
        }
    }
    sections
}

/// The script the section is the recording of, by name.
fn ossl_info_script(name: &str) -> &'static str {
    match name {
        "engine-default" | "engine-allow" | "engine-threat" => {
            include_str!("../../../../../fixtures/script-oracle/ossl-info-engine.lsl")
        }
        "disabled-type" => {
            include_str!("../../../../../fixtures/script-oracle/ossl-info-gate-type.lsl")
        }
        "disabled-name" => {
            include_str!("../../../../../fixtures/script-oracle/ossl-info-gate-name.lsl")
        }
        "disabled-ode" => {
            include_str!("../../../../../fixtures/script-oracle/ossl-info-gate-ode.lsl")
        }
        "disabled-volume"
        | "volume-root-on"
        | "volume-child"
        | "volume-child-rootvd"
        | "volume-attachment"
        | "volume-physical-root" => {
            include_str!("../../../../../fixtures/script-oracle/ossl-info-volume-1.lsl")
        }
        "volume-root-off" | "volume-off-clears-phantom" => {
            include_str!("../../../../../fixtures/script-oracle/ossl-info-volume-off.lsl")
        }
        "volume-off-keeps-phantom" | "volume-zero" => {
            include_str!("../../../../../fixtures/script-oracle/ossl-info-volume-zero.lsl")
        }
        "volume-two" => {
            include_str!("../../../../../fixtures/script-oracle/ossl-info-volume-two.lsl")
        }
        "volume-neg" => {
            include_str!("../../../../../fixtures/script-oracle/ossl-info-volume-neg.lsl")
        }
        other => panic!("unknown section {other}"),
    }
}

/// The region ini the section runs under: the startup line every section
/// carries, and the [OSSL] lines the gate stances need.
fn ossl_info_ini(name: &str) -> String {
    let mut ini =
        String::from("[Startup]\nphysics = Jolt\n\n\n[InWorldz.Phlox]\nChatThrottle = false\n");
    match name {
        "engine-allow" => ini.push_str("[OSSL]\nAllow_osGetPhysicsEngineType = true\n"),
        "engine-threat" => ini.push_str("[OSSL]\nOSFunctionThreatLevel = High\n"),
        "disabled-type" | "disabled-name" | "disabled-ode" | "disabled-volume" => {
            ini.push_str("[OSSL]\nAllowOSFunctions = false\n");
        }
        _ => {}
    }
    ini
}

/// The stored flags the section's part carries before its run, as the
/// recording's setup lines name them: the phantom presets, the physical
/// child, the physical root and the volume-detecting root of the guard
/// section.
fn ossl_info_setup_flags(name: &str, child: bool) -> u32 {
    match (name, child) {
        ("volume-off-keeps-phantom" | "volume-off-clears-phantom", false) => {
            crate::prim_flags::PHANTOM
        }
        ("volume-child", true) => crate::prim_flags::PHYSICS,
        ("volume-child-rootvd", false) => crate::prim_flags::VOLUME_DETECT,
        ("volume-physical-root", false) => crate::prim_flags::PHYSICS,
        _ => 0,
    }
}

/// One stored part for the replay: a blank part with the given uuid, owner
/// and flags, holding one running LSL item when it names one.
fn ossl_info_part(uuid: Uuid, owner: Uuid, flags: u32, item: Option<u128>) -> ObjectPart {
    let mut part = crate::xml::blank_part();
    part.uuid = uuid;
    part.owner_id = owner;
    part.flags = flags;
    if let Some(item) = item {
        let mut row = crate::xml::blank_item(1);
        row.item_id = Uuid::from_u128(item);
        row.inv_type = INV_TYPE_LSL;
        row.running = true;
        part.items.push(row);
    }
    part
}

/// One stored part whose script item row carries the creator the OSSL gate's
/// `Creators_` grant reads (Q533's review round): the row the pin's
/// `OsslItem` names — `m_host?.Inventory?.GetInventoryItem(m_itemID)`,
/// `LSLSystemAPI.cs` 11746 at Pin10 — with its `CreatorIdentification` text
/// set as the pin's `TaskInventoryItem.CreatorID` carries it, and the row's
/// owner its creator, as the gate oracle's `creators-ok` row carries it
/// (`fixtures/ossl-gate/cases.txt`): the creator-equals-owner pair the
/// pin's `creator != owner && Modify` branch then stands aside for.
fn ossl_info_gated_part(uuid: Uuid, owner: Uuid, item: u128, creator: Uuid) -> ObjectPart {
    let mut part = crate::xml::blank_part();
    part.uuid = uuid;
    part.owner_id = owner;
    let mut row = crate::xml::blank_item(1);
    row.item_id = Uuid::from_u128(item);
    row.inv_type = INV_TYPE_LSL;
    row.creator_id = creator.to_string();
    row.owner_id = creator;
    row.running = true;
    part.items.push(row);
    part
}

/// A frame holding the given groups on the section's ini.
fn ossl_info_frame(ini: &str, groups: Vec<ObjectGroup>) -> TerrainFrame {
    TerrainFrame::with_object_settings(
        None,
        None,
        Arc::new(groups),
        None,
        crate::PhysicsScaleLimits::default(),
        true,
        true,
        String::new(),
        ferroan_config::Config::parse(ini).unwrap(),
    )
    .unwrap()
}

/// One group of the given parts.
fn ossl_info_group(parts: Vec<ObjectPart>) -> ObjectGroup {
    ObjectGroup {
        from_item_id: Uuid::nil(),
        rez_parameter: None,
        parts,
    }
}

/// The region start of one stored item through the frame, as the scale
/// replay's start runs it: the outcome and the sink's notes. The start is
/// the production path's — the frame's `StartRegionScript` handler, the
/// script thread's region-start command with the part's owner as the scene
/// context, and the scene calls answered on the frame thread, in frame
/// order (D39).
fn ossl_info_start(
    frame: &TerrainFrame,
    part: Uuid,
    asset: Uuid,
    source: &str,
) -> (RegionScriptOutcome, Vec<RegionNote>) {
    let item = RegionScriptItem {
        item_id: Uuid::from_u128(OSSL_INFO_ITEM),
        part_id: part,
        asset_id: asset,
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
    let mut notes = Vec::new();
    let mut wait = OSSL_INFO_WAIT;
    while let Ok(note) = rx.recv_timeout(wait) {
        notes.push(note);
        wait = OSSL_INFO_SETTLE;
    }
    (outcome, notes)
}

/// One part's flag state, through the frame: the stored scene's own read,
/// on the frame thread, after the run's writes landed.
fn ossl_info_flags(frame: &TerrainFrame, uuid: Uuid) -> PartFlagState {
    let local = frame
        .objects
        .local_id_of_uuid(uuid)
        .unwrap_or_else(|| panic!("no live part carries {uuid}"));
    frame
        .part_flag_state(local)
        .unwrap()
        .blocking_wait()
        .unwrap()
        .unwrap_or_else(|| panic!("the part {uuid} is not live"))
}

/// The sink's says, in order, the kill shout included.
fn ossl_info_says(notes: &[RegionNote]) -> Vec<HostSay> {
    notes
        .iter()
        .flat_map(|note| match note {
            RegionNote::Says(says) => says.clone(),
            _ => Vec::new(),
        })
        .collect()
}

/// Every said line against the recording, byte for byte: the answer, the
/// channel and the order are all the pin's.
fn assert_says(what: &str, got: &[HostSay], recorded: &[HostSay]) {
    assert_eq!(
        got.len(),
        recorded.len(),
        "the {what} section said {} lines, the pin recorded {}",
        got.len(),
        recorded.len()
    );
    for (index, (say, want)) in got.iter().zip(recorded).enumerate() {
        assert_eq!(
            say.channel, want.channel,
            "the {what} section's line {index} is on channel {}, the pin recorded {}",
            say.channel, want.channel
        );
        assert_eq!(
            &say.message,
            &want.message,
            "the {what} section's line {index}: Ferroan says {:?}, the pin recorded {:?}",
            String::from_utf8_lossy(&say.message),
            String::from_utf8_lossy(&want.message)
        );
    }
}

/// The engine sections: the three answers under the three gate stances the
/// pin's configuration can turn. A handler that answers the type from the
/// constant without the gate fails `engine-default`, one that throws where
/// the pin's non-throwing body answers `""` fails it with a dead script, and
/// one that gates the name or the ODE test at the High level fails every
/// section here, the pin answering both under the shipped ceiling.
#[test]
fn the_engine_sections_match_the_phlox_recording() {
    let recording = ossl_info_recording();
    for name in ["engine-default", "engine-allow", "engine-threat"] {
        let section = recording
            .iter()
            .find(|section| section.name == name)
            .expect("the recording holds the section");
        let root = Uuid::from_u128(OSSL_INFO_ROOT);
        let frame = ossl_info_frame(
            &ossl_info_ini(name),
            vec![ossl_info_group(vec![ossl_info_part(
                root,
                Uuid::nil(),
                0,
                Some(OSSL_INFO_ITEM),
            )])],
        );
        let (outcome, notes) = ossl_info_start(&frame, root, Uuid::nil(), ossl_info_script(name));
        let says = match &outcome {
            RegionScriptOutcome::Started {
                ran_state_entry,
                finished,
                says,
                ..
            } => {
                assert!(ran_state_entry, "{name}: state_entry did not run");
                assert!(finished, "{name}: the region start did not finish");
                says.clone()
            }
            other => panic!("{name}: the section did not start: {other:?}"),
        };
        assert_says(name, &says, &section.says);
        assert_says(
            &format!("{name} sink"),
            &ossl_info_says(&notes),
            &section.says,
        );
        assert!(
            !notes
                .iter()
                .any(|note| matches!(note, RegionNote::Killed { .. } | RegionNote::Fault(_))),
            "{name}: the pin's script ran on: {notes:?}"
        );
    }
}

/// The disabled sections: the master switch off, each binding its own shape.
/// The non-throwing one runs on and says the empty answer; the three bare
/// `OsslCheck()` ones stop the script with the pin's text — the start's
/// refusal, the shout's bytes and the kill note all the pin's — and the
/// volume section's part stands as it stood, the write never having run.
#[test]
fn the_disabled_sections_match_the_phlox_recording() {
    let recording = ossl_info_recording();

    // disabled-type: the script runs on past the call.
    let name = "disabled-type";
    let section = recording
        .iter()
        .find(|section| section.name == name)
        .expect("the recording holds the section");
    let root = Uuid::from_u128(OSSL_INFO_ROOT);
    let frame = ossl_info_frame(
        &ossl_info_ini(name),
        vec![ossl_info_group(vec![ossl_info_part(
            root,
            Uuid::nil(),
            0,
            Some(OSSL_INFO_ITEM),
        )])],
    );
    let (outcome, notes) = ossl_info_start(&frame, root, Uuid::nil(), ossl_info_script(name));
    match &outcome {
        RegionScriptOutcome::Started {
            ran_state_entry,
            finished,
            ..
        } => {
            assert!(ran_state_entry, "{name}: state_entry did not run");
            assert!(finished, "{name}: the region start did not finish");
        }
        other => panic!("{name}: the non-throwing binding stopped the script: {other:?}"),
    }
    assert_says(name, &ossl_info_says(&notes), &section.says);

    // The three kills.
    for name in ["disabled-name", "disabled-ode", "disabled-volume"] {
        let section = recording
            .iter()
            .find(|section| section.name == name)
            .expect("the recording holds the section");
        let terminated = section.terminated();
        let asset = Uuid::parse_str(
            section
                .asset
                .as_deref()
                .expect("the recording holds the kill asset"),
        )
        .expect("the kill asset is a uuid");
        let root = Uuid::from_u128(OSSL_INFO_ROOT);
        let frame = ossl_info_frame(
            &ossl_info_ini(name),
            vec![ossl_info_group(vec![ossl_info_part(
                root,
                Uuid::nil(),
                0,
                Some(OSSL_INFO_ITEM),
            )])],
        );
        let before = if name == "disabled-volume" {
            Some(ossl_info_flags(&frame, root))
        } else {
            None
        };
        let (outcome, notes) = ossl_info_start(&frame, root, asset, ossl_info_script(name));
        assert_eq!(
            outcome,
            RegionScriptOutcome::Refused(terminated.clone()),
            "{name}: the start did not refuse with the pin's stop"
        );
        assert_says(name, &ossl_info_says(&notes), &section.says);
        assert!(
            matches!(
                notes.last(),
                Some(RegionNote::Killed { message }) if *message == terminated
            ),
            "{name}: the last note is not the pin's stop: {notes:?}"
        );
        if let Some(before) = before {
            let after = ossl_info_flags(&frame, root);
            assert_eq!(
                before,
                section.flag("root", true),
                "{name}: the part's flags before the run are not the recording's"
            );
            assert_eq!(
                after,
                section.flag("root", false),
                "{name}: the killed script's write landed on the part"
            );
        }
    }
}

/// The volume sections on a single part: the on and off pair, the `detect
/// != 0` readings, the phantom rules and the physical root. Every section
/// compares the says and the root's flags before and after, so a write that
/// lands nowhere, on the wrong bit, or with the wrong phantom rule fails by
/// name.
#[test]
fn the_volume_root_sections_match_the_phlox_recording() {
    let recording = ossl_info_recording();
    let names = [
        "volume-root-on",
        "volume-root-off",
        "volume-off-keeps-phantom",
        "volume-off-clears-phantom",
        "volume-two",
        "volume-neg",
        "volume-zero",
        "volume-physical-root",
    ];
    for name in names {
        let section = recording
            .iter()
            .find(|section| section.name == name)
            .expect("the recording holds the section");
        let root = Uuid::from_u128(OSSL_INFO_ROOT);
        let frame = ossl_info_frame(
            &ossl_info_ini(name),
            vec![ossl_info_group(vec![ossl_info_part(
                root,
                Uuid::nil(),
                ossl_info_setup_flags(name, false),
                Some(OSSL_INFO_ITEM),
            )])],
        );
        let before = ossl_info_flags(&frame, root);
        assert_eq!(
            before,
            section.flag("root", true),
            "{name}: the part's flags before the run are not the recording's"
        );
        let (outcome, notes) = ossl_info_start(&frame, root, Uuid::nil(), ossl_info_script(name));
        let says = match &outcome {
            RegionScriptOutcome::Started {
                ran_state_entry,
                finished,
                says,
                ..
            } => {
                assert!(ran_state_entry, "{name}: state_entry did not run");
                assert!(finished, "{name}: the region start did not finish");
                says.clone()
            }
            other => panic!("{name}: the section did not start: {other:?}"),
        };
        assert_says(name, &says, &section.says);
        assert_says(
            &format!("{name} sink"),
            &ossl_info_says(&notes),
            &section.says,
        );
        let after = ossl_info_flags(&frame, root);
        assert_eq!(
            after,
            section.flag("root", false),
            "{name}: the part's flags after the run are not the recording's"
        );
    }
}

/// The linkset sections: the script in the child. The child's call runs its
/// own `UpdatePrimFlags` under the ROOT's flags — a physical child of a
/// non-physical root takes the root's state, its own physics bit going — and
/// under a volume-detecting root it is the group's guard's no-op. The root's
/// flags are read too: a child call that touched the group fails here, and
/// one that read the child's own flags fails the physical child's compare.
#[test]
fn the_volume_linkset_sections_match_the_phlox_recording() {
    let recording = ossl_info_recording();
    for name in ["volume-child", "volume-child-rootvd"] {
        let section = recording
            .iter()
            .find(|section| section.name == name)
            .expect("the recording holds the section");
        let root = Uuid::from_u128(OSSL_INFO_ROOT);
        let child = Uuid::from_u128(OSSL_INFO_CHILD);
        let frame = ossl_info_frame(
            &ossl_info_ini(name),
            vec![ossl_info_group(vec![
                ossl_info_part(root, Uuid::nil(), ossl_info_setup_flags(name, false), None),
                ossl_info_part(
                    child,
                    Uuid::nil(),
                    ossl_info_setup_flags(name, true),
                    Some(OSSL_INFO_ITEM),
                ),
            ])],
        );
        let root_before = ossl_info_flags(&frame, root);
        assert_eq!(
            root_before,
            section.flag("root", true),
            "{name}: the root's flags before the run are not the recording's"
        );
        let child_before = ossl_info_flags(&frame, child);
        assert_eq!(
            child_before,
            section.flag("child", true),
            "{name}: the child's flags before the run are not the recording's"
        );
        let (outcome, notes) = ossl_info_start(&frame, child, Uuid::nil(), ossl_info_script(name));
        let says = match &outcome {
            RegionScriptOutcome::Started {
                ran_state_entry,
                finished,
                says,
                ..
            } => {
                assert!(ran_state_entry, "{name}: state_entry did not run");
                assert!(finished, "{name}: the region start did not finish");
                says.clone()
            }
            other => panic!("{name}: the section did not start: {other:?}"),
        };
        assert_says(name, &says, &section.says);
        assert_says(
            &format!("{name} sink"),
            &ossl_info_says(&notes),
            &section.says,
        );
        assert_eq!(
            ossl_info_flags(&frame, root),
            section.flag("root", false),
            "{name}: the child's call moved the root"
        );
        assert_eq!(
            ossl_info_flags(&frame, child),
            section.flag("child", false),
            "{name}: the child's flags after the run are not the recording's"
        );
    }
}

/// The attachment guard: the worn group's call runs nothing and the script
/// goes on, so the says complete and the flags stand.
#[test]
fn the_volume_attachment_section_matches_the_phlox_recording() {
    let recording = ossl_info_recording();
    let section = recording
        .iter()
        .find(|section| section.name == "volume-attachment")
        .expect("the recording holds the section");
    let root = Uuid::from_u128(OSSL_INFO_ROOT);
    let frame = ossl_info_frame(
        &ossl_info_ini("volume-attachment"),
        vec![ossl_info_group(vec![ossl_info_part(
            root,
            Uuid::nil(),
            0,
            Some(OSSL_INFO_ITEM),
        )])],
    );
    let local = frame
        .objects
        .local_id_of_uuid(root)
        .expect("the frame holds the part");
    frame.objects.set_attachment(local, 1);
    let before = ossl_info_flags(&frame, root);
    assert_eq!(
        before,
        section.flag("root", true),
        "the attachment's flags before the run are not the recording's"
    );
    let (outcome, notes) = ossl_info_start(
        &frame,
        root,
        Uuid::nil(),
        ossl_info_script("volume-attachment"),
    );
    match &outcome {
        RegionScriptOutcome::Started {
            ran_state_entry,
            finished,
            ..
        } => {
            assert!(ran_state_entry, "state_entry did not run");
            assert!(finished, "the region start did not finish");
        }
        other => panic!("the attachment guard stopped the script: {other:?}"),
    }
    assert_says("volume-attachment", &ossl_info_says(&notes), &section.says);
    assert_eq!(
        ossl_info_flags(&frame, root),
        section.flag("root", false),
        "the attachment's call wrote the flags"
    );
}

/// The pin's null-host rule (D181) that no recording can carry, on the
/// volume write: a scene call whose part is gone — the owner names no live
/// part, in either owner shape — runs nothing, as the pin's null host,
/// deleted group and hidden part do (`LSLSystemAPI.cs` 12699), and the live
/// part beside it stands untouched.
#[test]
fn a_gone_part_runs_no_write() {
    let live = Uuid::from_u128(OSSL_INFO_ROOT);
    let gone = Uuid::from_u128(OSSL_INFO_CHILD);
    let frame = ossl_info_frame(
        &ossl_info_ini("volume-root-on"),
        vec![ossl_info_group(vec![ossl_info_part(
            live,
            Uuid::nil(),
            0,
            None,
        )])],
    );

    let answer = ossl_info_scene_call(
        &frame,
        SceneCall {
            func: SCENE_VOLUME_DETECT,
            session: ferroan_scripting::SessionId::Item(Uuid::nil()),
            owner: SceneOwner::Part(gone),
            item: None,
            args: SceneArgs {
                ints: vec![1],
                ..SceneArgs::default()
            },
        },
    );
    assert_eq!(
        answer,
        SceneAnswer::Value(SceneValue::Void),
        "the gone part's write is not the pin's null host"
    );

    let answer = ossl_info_scene_call(
        &frame,
        SceneCall {
            func: SCENE_VOLUME_DETECT,
            session: ferroan_scripting::SessionId::Item(Uuid::nil()),
            owner: SceneOwner::Local(4242),
            item: None,
            args: SceneArgs {
                ints: vec![1],
                ..SceneArgs::default()
            },
        },
    );
    assert_eq!(
        answer,
        SceneAnswer::Value(SceneValue::Void),
        "the gone local id's write is not the pin's null host"
    );
    assert_eq!(
        ossl_info_flags(&frame, live),
        PartFlagState {
            physics: false,
            phantom: false,
            volume_detect: false,
        },
        "the gone part's write touched the live part"
    );
}

/// The call without its integer: the shape the generated arm's counts check
/// cannot produce (the marker's `args=i` rides every call), refused on the
/// frame's own request channel rather than read as zero — the same internal
/// shape `llSetScale`'s missing vector answers.
#[test]
fn a_call_without_its_integer_is_refused() {
    let live = Uuid::from_u128(OSSL_INFO_ROOT);
    let frame = ossl_info_frame(
        &ossl_info_ini("volume-root-on"),
        vec![ossl_info_group(vec![ossl_info_part(
            live,
            Uuid::nil(),
            0,
            None,
        )])],
    );
    let answer = ossl_info_scene_call(
        &frame,
        SceneCall {
            func: SCENE_VOLUME_DETECT,
            session: ferroan_scripting::SessionId::Item(Uuid::nil()),
            owner: SceneOwner::Part(live),
            item: None,
            args: SceneArgs::default(),
        },
    );
    assert_eq!(
        answer,
        SceneAnswer::Failed("osVolumeDetect arrived without its integer".into()),
        "the call without its integer was not refused"
    );
    assert_eq!(
        ossl_info_flags(&frame, live),
        PartFlagState {
            physics: false,
            phantom: false,
            volume_detect: false,
        },
        "the refused call wrote the flags"
    );
}

/// The gate context the pin's `Test` builds from `m_host` (Q531): the
/// owner a function's `Allow_` line names as a UUID list is read from the
/// calling part. No recorded section varies the owner, so this drives the
/// frame's own request channel twice: a grant naming the part's owner
/// answers the engine, and a grant naming another answers the empty string
/// — a handler that passes a nil owner fails the first, one that ignores
/// the gate fails the second.
#[test]
fn the_owner_uuid_grant_reads_the_calling_part() {
    let owner = Uuid::from_u128(OSSL_INFO_OWNER);
    let other = Uuid::from_u128(OSSL_INFO_OWNER + 1);
    let source = "default\n\
        {\n\
            state_entry()\n\
            {\n\
                llSay(0, \"type [\" + osGetPhysicsEngineType() + \"]\");\n\
            }\n\
        }\n";

    let grant = |line: Uuid| {
        format!(
            "[Startup]\nphysics = Jolt\n[OSSL]\nAllow_osGetPhysicsEngineType = {line}\n\n\n[InWorldz.Phlox]\nChatThrottle = false\n"
        )
    };
    let frame = |ini: String| {
        ossl_info_frame(
            &ini,
            vec![ossl_info_group(vec![ossl_info_part(
                Uuid::from_u128(OSSL_INFO_ROOT),
                owner,
                0,
                Some(OSSL_INFO_ITEM),
            )])],
        )
    };

    // The grant names the part's own owner: the High test passes under the
    // ALL control the line gives, and the type is the engine's.
    let root = Uuid::from_u128(OSSL_INFO_ROOT);
    let (outcome, notes) = ossl_info_start(&frame(grant(owner)), root, Uuid::nil(), source);
    assert!(
        matches!(outcome, RegionScriptOutcome::Started { .. }),
        "the granted call was stopped: {outcome:?}"
    );
    let says = ossl_info_says(&notes);
    assert_eq!(
        says.len(),
        1,
        "the granted run said {} lines, not one",
        says.len()
    );
    assert_eq!(
        says[0].message, b"type [Jolt]",
        "the granted call did not answer the engine's type"
    );

    // The grant names another uuid: the caller fails the list, the ceiling
    // refuses the High test, and the answer is the empty string.
    let (outcome, notes) = ossl_info_start(&frame(grant(other)), root, Uuid::nil(), source);
    assert!(
        matches!(outcome, RegionScriptOutcome::Started { .. }),
        "the refused call was stopped: {outcome:?}"
    );
    let says = ossl_info_says(&notes);
    assert_eq!(
        says.len(),
        1,
        "the refused run said {} lines, not one",
        says.len()
    );
    assert_eq!(
        says[0].message, b"type []",
        "the refused call did not answer the empty string"
    );
}

/// The pin's `OsslItem` on the engine-type read (Q533's review round, on
/// Q531's handler): the gate's creator grant reads the script's own
/// inventory row through the region start — the production path, the drive's
/// context carrying the item (Q476) — so a `Creators_` line naming the row's
/// creator answers the engine's type, and one naming another answers the
/// empty string exactly as the pin's refusal does (`LSLSystemAPI.cs` 11829-
/// 11835, `OsslGate.cs` 242-243 at Pin10). A handler that kept `item: None`
/// fails the first: the null item refuses the creator grant, and the pin's
/// own `Test` reads `item.CreatorID` where Ferroan would read nothing.
#[test]
fn the_creators_grant_reads_the_scripts_item_end_to_end() {
    let creator = Uuid::from_u128(OSSL_INFO_CREATOR);
    let other = Uuid::from_u128(OSSL_INFO_GRANT_OTHER);
    let source = "default\n\
        {\n\
            state_entry()\n\
            {\n\
                llSay(0, \"type [\" + osGetPhysicsEngineType() + \"]\");\n\
            }\n\
        }\n";
    let root = Uuid::from_u128(OSSL_INFO_ROOT);
    let owner = Uuid::from_u128(OSSL_INFO_OWNER);

    let frame = |line: Uuid| {
        let ini = format!(
            "[Startup]\nphysics = Jolt\n[OSSL]\nCreators_osGetPhysicsEngineType = {line}\n\n\n[InWorldz.Phlox]\nChatThrottle = false\n"
        );
        ossl_info_frame(
            &ini,
            vec![ossl_info_group(vec![ossl_info_gated_part(
                root,
                owner,
                OSSL_INFO_ITEM,
                creator,
            )])],
        )
    };

    // The grant names the row's creator: the call runs and answers the type.
    let (outcome, notes) = ossl_info_start(&frame(creator), root, Uuid::nil(), source);
    assert!(
        matches!(outcome, RegionScriptOutcome::Started { .. }),
        "the granted call was stopped: {outcome:?}"
    );
    let says = ossl_info_says(&notes);
    assert_eq!(
        says.len(),
        1,
        "the granted run said {} lines, not one",
        says.len()
    );
    assert_eq!(
        says[0].message, b"type [Jolt]",
        "the granted call did not answer the engine's type"
    );

    // The grant names another uuid: the row's creator fails the list and
    // the non-throwing refusal answers the empty string.
    let (outcome, notes) = ossl_info_start(&frame(other), root, Uuid::nil(), source);
    assert!(
        matches!(outcome, RegionScriptOutcome::Started { .. }),
        "the refused call was stopped: {outcome:?}"
    );
    let says = ossl_info_says(&notes);
    assert_eq!(
        says.len(),
        1,
        "the refused run said {} lines, not one",
        says.len()
    );
    assert_eq!(
        says[0].message, b"type []",
        "the refused call did not answer the empty string"
    );
}

/// One scene call on the frame's request channel — the bridge's own shape
/// (`FrameBridge::deliver`) — and the answer the frame's loop gave.
fn ossl_info_scene_call(frame: &TerrainFrame, call: SceneCall) -> SceneAnswer {
    let (tx, rx) = mpsc::channel();
    frame
        .request(Request::ScriptScene { call, reply: tx })
        .expect("the frame is running");
    rx.recv_timeout(OSSL_INFO_WAIT)
        .expect("the frame did not answer")
}

/// One `flags` line's three bits.
fn ossl_info_flag_state<'a>(words: &mut impl Iterator<Item = &'a str>) -> PartFlagState {
    let mut state = PartFlagState {
        physics: false,
        phantom: false,
        volume_detect: false,
    };
    for index in 0..3 {
        let word = words
            .next()
            .unwrap_or_else(|| panic!("a flags line has no value {index}"));
        let (key, value) = word
            .split_once('=')
            .unwrap_or_else(|| panic!("a flags value has no key: {word}"));
        let bit = match value {
            "0" => false,
            "1" => true,
            other => panic!("a flags value is not a bit: {other}"),
        };
        match key {
            "physics" => state.physics = bit,
            "phantom" => state.phantom = bit,
            "volume" => state.volume_detect = bit,
            other => panic!("unknown flags key {other}"),
        }
    }
    assert!(words.next().is_none(), "a flags line has extra words");
    state
}

fn ossl_info_hex_decode(text: &str) -> Vec<u8> {
    assert!(
        text.len().is_multiple_of(2),
        "the hex in the recording has a half byte"
    );
    (0..text.len() / 2)
        .map(|i| u8::from_str_radix(&text[2 * i..2 * i + 2], 16).unwrap())
        .collect()
}

fn ossl_info_sha256(bytes: &[u8]) -> String {
    use sha2::{Digest, Sha256};
    Sha256::digest(bytes)
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect()
}
