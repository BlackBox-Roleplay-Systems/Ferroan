// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

//! Q533's (P4.G18.4) speed and float-on-water recording against the pin:
//! `fixtures/script-oracle/speed.txt`, written by `tools/script-oracle` from a
//! real Phlox engine on the Tranquillity pin with the pin's own Jolt module
//! attached, replayed here on the Ferroan frame through the region-start path
//! — the entry the production region start runs and the entry the bridge's
//! part owner serves (D39: the frame owns the scene state, and the writes the
//! calls make run here, in frame order).
//!
//! The recording holds thirteen sections in three groups. The three kill
//! sections run the two Moderate bodies under the shipped VeryLow ceiling and
//! the per-function `Allow_osSetSpeed = true` line: the stop's shout carries
//! the pin's threat text, the refused call wrote nothing — the speed lines
//! beside it hold every seated avatar's default — and the allow-line section's
//! one landed write (2.5 on the avatar its call named) stands beside the kill
//! its sibling call still takes, so a binding that read the wrong function's
//! gate key fails by name.
//!
//! The four threat sections run under `OSFunctionThreatLevel = Moderate`, the
//! ceiling the two bodies need, and read every seated presence's
//! `SpeedModifier` back after the run: the targeted call's argument rules in
//! one run (A takes 2.5 and then 8.0 — the uncapped store of the last call,
//! B takes -1.5, the unparseable text and the absent avatar are the two silent
//! returns), the owner call's strict `>` cap (8.0 in, 4 out), its passthrough
//! (-1.25 lands as it is) and its null-presence guard (the owner-absent
//! section's unseated owner reads `none`). An implementation that capped
//! `osSetSpeed`, capped nothing on `osSetOwnerSpeed`, wrote the wrong presence
//! or every presence, or answered a refusal loudly fails one of those lines.
//!
//! The six water sections read the script part's flag bits and its `PhysActor`
//! around the run: the conversion's true case on a physical root, the three
//! false cases the strict `== 1` makes (0, 2 and -1), the linkset child whose
//! command routes to the group root, and the master-switch kill on a physical
//! root. The pin's setter stores the flag nowhere (P3.88, Q575), so the
//! recording carries the measured nothing — every section's bits and actor
//! stand as they stood — and Ferroan's counterpart is the forward its handler
//! makes to the worker's seam, which this replay reads back through the frame:
//! `(root, on)` with `on` true for 1 and false for 0, 2 and -1, the root's
//! local id for the child's call, and nothing at all for the killed section.
//!
//! The rules the recording cannot carry are tested beside the replay, on the
//! frame's own request channel — the bridge's shape: the gone part's nothing
//! on the two host-targeted calls and the argument-targeted call's ungated
//! body, in both owner shapes, the call without its argument
//! refused in the shape the generated arm's counts check cannot produce, the
//! key the pin's `UUID.TryParse` refuses silently, the owner a function's
//! `Allow_` UUID line reads (the gate context the pin's `Test` builds from
//! `m_host.OwnerID`), the child's call routing to the root, the cap's strict
//! `>` at its boundary and the NaN it lets through, and the conversion's four
//! integers in one run.
//!
//! `speed-*.lsl` and `water-*.lsl` are the ten scripts the recording is of;
//! each section's `script` line ties it to its file, and `speed.sha256`
//! covers the recording.

use super::*;
use ferroan_scripting::{RegionNote, SceneArgs};

/// The pin the recording is of (REFERENCES.md, `OpenSim-Tranquillity`).
const SPEED_PIN: &str = "7dbaf74dd6d4c520d31875b7e37a31fade29323a";

/// The longest the replay waits for the frame's answer and the sink's last
/// note. The start answer itself is the region start's own wait; the notes
/// ride the same channel.
const SPEED_WAIT: Duration = Duration::from_secs(30);
const SPEED_SETTLE: Duration = Duration::from_millis(500);

/// The replay's part, child, item and the recording's fixed ids, the same
/// numbers the oracle's rig carries (`tools/script-oracle/Sets/Speed.cs`).
const SPEED_PART: u128 = 0x533_0001;
const SPEED_AVATAR_A: u128 = 0x533_0002;
const SPEED_AVATAR_B: u128 = 0x533_0003;
const SPEED_OWNER: u128 = 0x533_0005;
const SPEED_UNSEATED: u128 = 0x533_0006;
/// The water-child linkset's own ids: the recording's linkset parts carry the
/// ids the scene assigned them, which no line names, so the replay's pair is
/// its own and distinct from every other test's.
const SPEED_ROOT: u128 = 0x533_0008;
const SPEED_CHILD: u128 = 0x533_0009;
const SPEED_ITEM: u128 = 0x533_0010;
/// The creators the gate's item tests carry (Q533's review round): the
/// script item row's own creator, and the uuid a grant names beside it.
const SPEED_CREATOR: u128 = 0x533_0011;
const SPEED_GRANT_OTHER: u128 = 0x533_0012;

/// The seated avatars' look, as the object-details replay's seat gives them.
const SPEED_AVATAR_HEIGHT: f32 = 1.93;
const SPEED_SHAPE_MALE: usize = 31;

/// The recording's sections, in the order the oracle runs them.
const SPEED_SECTIONS: [&str; 13] = [
    "speed-default",
    "owner-default",
    "allow-speed-line",
    "speed-targets",
    "owner-cap",
    "owner-passthrough",
    "owner-absent",
    "water-1",
    "water-zero",
    "water-two",
    "water-neg",
    "water-child",
    "water-disabled",
];

/// The four sections the pin's gate stops: the three speed kills and the
/// master-switch kill.
fn speed_is_kill(name: &str) -> bool {
    matches!(
        name,
        "speed-default" | "owner-default" | "allow-speed-line" | "water-disabled"
    )
}

/// The sections whose part, avatar and speed lines the recording carries.
fn speed_wants_speeds(name: &str) -> bool {
    !name.starts_with("water-")
}

/// The section's gate stance, as the recording's `ossl` lines carry it: the
/// shipped stance has no line at all.
fn speed_stance(name: &str) -> &'static [&'static str] {
    match name {
        "allow-speed-line" => &["Allow_osSetSpeed = true"],
        "speed-targets" | "owner-cap" | "owner-passthrough" | "owner-absent" => {
            &["OSFunctionThreatLevel = Moderate"]
        }
        "water-disabled" => &["AllowOSFunctions = false"],
        _ => &[],
    }
}

/// The section the parse is filling: every line but the header's belongs to
/// the section above it, and a line before any section fails the test.
fn current_section(sections: &mut [SpeedSection]) -> &mut SpeedSection {
    sections
        .last_mut()
        .expect("a speed.txt line before any section")
}

/// One recorded section: its name, its stance, its script hash, the kill
/// asset, the part and seated avatars' identity lines, the says in order, the
/// speed reads, the water sections' flag and actor reads, and the state lines.
struct SpeedSection {
    name: String,
    stance: Vec<String>,
    script: Option<String>,
    asset: Option<String>,
    part: Option<(String, String, [f32; 3])>,
    avatars: Vec<(String, Option<[f32; 3]>)>,
    says: Vec<HostSay>,
    speeds: Vec<(String, Option<f32>)>,
    flags_before: Vec<(String, PartFlagState)>,
    flags_after: Vec<(String, PartFlagState)>,
    actors_before: Vec<(String, String)>,
    actors_after: Vec<(String, String)>,
    run_state: Option<String>,
    queue: Option<usize>,
    status: Option<String>,
    on_run_queue: Option<String>,
}

impl SpeedSection {
    fn new(name: &str) -> Self {
        Self {
            name: name.to_owned(),
            stance: Vec::new(),
            script: None,
            asset: None,
            part: None,
            avatars: Vec::new(),
            says: Vec::new(),
            speeds: Vec::new(),
            flags_before: Vec::new(),
            flags_after: Vec::new(),
            actors_before: Vec::new(),
            actors_after: Vec::new(),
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

    /// The actor read of one part and moment, by the recording's word.
    fn actor(&self, what: &str, before: bool) -> &str {
        let entries = if before {
            &self.actors_before
        } else {
            &self.actors_after
        };
        entries
            .iter()
            .find(|(name, _)| name == what)
            .unwrap_or_else(|| {
                panic!(
                    "the {} section records no {what} {} actor",
                    self.name,
                    if before { "before" } else { "after" }
                )
            })
            .1
            .as_str()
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
/// engine, the attached physics module, the stance lines per section, the
/// script hash per section, the section order, and the state lines each
/// section's shape requires.
fn speed_recording() -> Vec<SpeedSection> {
    let text = include_str!("../../../../../fixtures/script-oracle/speed.txt");
    let digest = include_str!("../../../../../fixtures/script-oracle/speed.sha256");
    assert_eq!(
        speed_sha256(text.as_bytes()),
        digest.trim(),
        "the digest does not cover the recording"
    );
    let mut sections: Vec<SpeedSection> = Vec::new();
    for line in text.lines() {
        let mut words = line.split(' ');
        match words.next() {
            Some("pin") => {
                assert_eq!(
                    words.next(),
                    Some(SPEED_PIN),
                    "speed.txt is not the recording at the pin"
                );
                assert!(words.next().is_none(), "a pin line has extra words");
            }
            Some("engine") => {
                assert_eq!(
                    words.next(),
                    Some("InWorldz.Phlox"),
                    "speed.txt was not recorded on the pinned Phlox engine"
                );
                assert!(words.next().is_none(), "an engine line has extra words");
            }
            Some("physics") => {
                assert_eq!(
                    words.next(),
                    Some("JoltScene"),
                    "speed.txt was not recorded with the pin's Jolt module attached"
                );
                assert!(words.next().is_none(), "a physics line has extra words");
            }
            Some("section") => {
                let name = words
                    .next()
                    .unwrap_or_else(|| panic!("a section line has no name"));
                assert!(words.next().is_none(), "a section line has extra words");
                sections.push(SpeedSection::new(name));
            }
            Some("ossl") => {
                // The stance line carries spaces of its own: everything after
                // the first word is the record.
                let rest = line
                    .strip_prefix("ossl ")
                    .unwrap_or_else(|| panic!("an ossl line has no value"));
                current_section(&mut sections).stance.push(rest.to_owned());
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
            Some("part") => {
                let uuid = words
                    .next()
                    .unwrap_or_else(|| panic!("a part line has no uuid"));
                assert_eq!(words.next(), Some("owner"), "a part line has no owner");
                let owner = words
                    .next()
                    .unwrap_or_else(|| panic!("a part line has no owner id"));
                assert_eq!(words.next(), Some("at"), "a part line has no position");
                let at = speed_position(&mut words);
                current_section(&mut sections).part = Some((uuid.to_owned(), owner.to_owned(), at));
            }
            Some("avatar") => {
                let uuid = words
                    .next()
                    .unwrap_or_else(|| panic!("an avatar line has no uuid"));
                let at = match words.next() {
                    Some("at") => Some(speed_position(&mut words)),
                    Some("none") => None,
                    other => panic!("unknown avatar state {other:?} in speed.txt"),
                };
                current_section(&mut sections)
                    .avatars
                    .push((uuid.to_owned(), at));
            }
            Some("said") => {
                let channel: i32 = words
                    .next()
                    .expect("a said line has no channel")
                    .parse()
                    .expect("the said channel is a number");
                let bytes = speed_hex_decode(words.next().expect("a said line has no hex"));
                assert!(words.next().is_none(), "a said line has extra words");
                current_section(&mut sections).says.push(HostSay {
                    channel,
                    message: bytes,
                });
            }
            Some("speed") => {
                let uuid = words
                    .next()
                    .unwrap_or_else(|| panic!("a speed line has no uuid"));
                let text = words
                    .next()
                    .unwrap_or_else(|| panic!("a speed line has no value"));
                let value = if text == "none" {
                    None
                } else {
                    Some(
                        text.parse::<f32>()
                            .unwrap_or_else(|_| panic!("a speed value is not a float: {text}")),
                    )
                };
                assert!(words.next().is_none(), "a speed line has extra words");
                current_section(&mut sections)
                    .speeds
                    .push((uuid.to_owned(), value));
            }
            Some("flags") => {
                let what = words
                    .next()
                    .unwrap_or_else(|| panic!("a flags line has no part"));
                let when = words
                    .next()
                    .unwrap_or_else(|| panic!("a flags line has no before or after"));
                let state = speed_flag_state(&mut words);
                let section = current_section(&mut sections);
                match when {
                    "before" => section.flags_before.push((what.to_owned(), state)),
                    "after" => section.flags_after.push((what.to_owned(), state)),
                    other => panic!("unknown flags moment {other} in speed.txt"),
                }
            }
            Some("actor") => {
                let what = words
                    .next()
                    .unwrap_or_else(|| panic!("an actor line has no part"));
                let when = words
                    .next()
                    .unwrap_or_else(|| panic!("an actor line has no before or after"));
                let text = words
                    .next()
                    .unwrap_or_else(|| panic!("an actor line has no type"));
                assert!(words.next().is_none(), "an actor line has extra words");
                let section = current_section(&mut sections);
                match when {
                    "before" => section
                        .actors_before
                        .push((what.to_owned(), text.to_owned())),
                    "after" => section
                        .actors_after
                        .push((what.to_owned(), text.to_owned())),
                    other => panic!("unknown actor moment {other} in speed.txt"),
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
                // The status line carries the termination text with spaces in
                // it: everything after the first word is the record.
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
            _ => panic!("unknown line in speed.txt: {line}"),
        }
    }

    let names: Vec<&str> = sections
        .iter()
        .map(|section| section.name.as_str())
        .collect();
    assert_eq!(
        names, SPEED_SECTIONS,
        "the recording's sections are not the thirteen of the plan"
    );
    for section in &sections {
        let script = speed_script(&section.name);
        assert_eq!(
            section.script.as_deref(),
            Some(speed_sha256(script.as_bytes()).as_str()),
            "the {} section is not the recording of its script",
            section.name
        );
        let stance: Vec<&str> = section.stance.iter().map(String::as_str).collect();
        assert_eq!(
            stance,
            speed_stance(&section.name),
            "the {} section's stance lines are not its harness's",
            section.name
        );
        assert!(
            !section.says.is_empty(),
            "the {} section said nothing",
            section.name
        );
        assert!(
            section.queue.is_some(),
            "the {} section records no queue",
            section.name
        );
        if speed_is_kill(&section.name) {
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
                section.run_state.is_none(),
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
        if speed_wants_speeds(&section.name) {
            let (uuid, owner, at) = section
                .part
                .as_ref()
                .unwrap_or_else(|| panic!("the {} section records no part", section.name));
            assert_eq!(
                uuid,
                &Uuid::from_u128(SPEED_PART).to_string(),
                "the {} section's part is not the rig's",
                section.name
            );
            // The rig writes `group.AbsolutePosition = PrimAt`, but the part's
            // own getter masks that write: the root-part `GroupPosition`
            // (SceneObjectPart.cs 877-882) reads the part's physics actor over
            // `m_groupPosition`, every part in the rig holds a
            // `NullPhysicsActor` — the very actors the water sections record —
            // and that actor's `Position` is `Vector3.Zero` (PhysicsActor.cs
            // 670-674). So the recording carries `at 0 0 0` on every speed
            // section's part line; this tie asserts the measured state, and no
            // function on this row reads a part's position.
            assert_eq!(
                at,
                &[0.0f32, 0.0, 0.0],
                "the {} section's part is elsewhere",
                section.name
            );
            let expected_owner = if section.name == "owner-absent" {
                SPEED_UNSEATED
            } else {
                SPEED_OWNER
            };
            assert_eq!(
                Uuid::parse_str(owner),
                Ok(Uuid::from_u128(expected_owner)),
                "the {} section's part owner is not the rig's",
                section.name
            );
            let expected: [u128; 3] = [SPEED_AVATAR_A, SPEED_AVATAR_B, expected_owner];
            assert_eq!(
                section.avatars.len(),
                3,
                "the {} section seats {} avatars, not three",
                section.name,
                section.avatars.len()
            );
            assert_eq!(
                section.speeds.len(),
                3,
                "the {} section reads {} speeds, not three",
                section.name,
                section.speeds.len()
            );
            for index in 0..3 {
                let (avatar, at) = &section.avatars[index];
                assert_eq!(
                    Uuid::parse_str(avatar),
                    Ok(Uuid::from_u128(expected[index])),
                    "the {} section's avatar {index} is not the rig's",
                    section.name
                );
                assert_eq!(
                    Uuid::parse_str(&section.speeds[index].0),
                    Ok(Uuid::from_u128(expected[index])),
                    "the {} section's speed line {index} is not the rig's",
                    section.name
                );
                match (section.name == "owner-absent" && index == 2, at) {
                    (true, None) => {}
                    (false, Some(position)) => {
                        let wanted: [f32; 3] = match index {
                            0 => [12.5, 46.0, 23.0],
                            1 => [12.5, 54.0, 23.0],
                            _ => [12.5, 62.0, 23.0],
                        };
                        assert_eq!(
                            *position, wanted,
                            "the {} section's avatar {index} is not where the rig seats it",
                            section.name
                        );
                    }
                    _ => panic!(
                        "the {} section's avatar {index} state does not match the rig",
                        section.name
                    ),
                }
            }
            assert!(
                section.flags_before.is_empty()
                    && section.flags_after.is_empty()
                    && section.actors_before.is_empty()
                    && section.actors_after.is_empty(),
                "the {} section reads parts it has no business reading",
                section.name
            );
        } else {
            assert!(
                section.part.is_none() && section.avatars.is_empty() && section.speeds.is_empty(),
                "the {} section records speed lines it has no business reading",
                section.name
            );
            let wants_child = section.name == "water-child";
            assert_eq!(
                section.flags_before.len(),
                usize::from(wants_child) + 1,
                "the {} section does not read every part's flags before its run",
                section.name
            );
            assert_eq!(
                section.flags_after.len(),
                section.flags_before.len(),
                "the {} section does not read every part's flags after its run",
                section.name
            );
            assert_eq!(
                section.actors_before.len(),
                section.flags_before.len(),
                "the {} section does not read every part's actor before its run",
                section.name
            );
            assert_eq!(
                section.actors_after.len(),
                section.actors_before.len(),
                "the {} section does not read every part's actor after its run",
                section.name
            );
            for (what, _) in &section.flags_before {
                // The call can leave nothing on a part: the recording's own
                // before and after stand equal, which is the measured fact
                // Ferroan's forward answers for.
                assert_eq!(
                    section.flag(what, true),
                    section.flag(what, false),
                    "the {} section's {what} flags moved around the run",
                    section.name
                );
                assert_eq!(
                    section.actor(what, true),
                    section.actor(what, false),
                    "the {} section's {what} actor moved around the run",
                    section.name
                );
            }
        }
    }
    sections
}

/// The script the section is the recording of, by name.
fn speed_script(name: &str) -> &'static str {
    match name {
        "speed-default" => {
            include_str!("../../../../../fixtures/script-oracle/speed-kill-agent.lsl")
        }
        "owner-default" => {
            include_str!("../../../../../fixtures/script-oracle/speed-kill-owner.lsl")
        }
        "allow-speed-line" => {
            include_str!("../../../../../fixtures/script-oracle/speed-allow-line.lsl")
        }
        "speed-targets" => include_str!("../../../../../fixtures/script-oracle/speed-targets.lsl"),
        "owner-cap" | "owner-absent" => {
            include_str!("../../../../../fixtures/script-oracle/speed-owner.lsl")
        }
        "owner-passthrough" => {
            include_str!("../../../../../fixtures/script-oracle/speed-owner-negative.lsl")
        }
        "water-1" | "water-child" | "water-disabled" => {
            include_str!("../../../../../fixtures/script-oracle/water-on.lsl")
        }
        "water-zero" => include_str!("../../../../../fixtures/script-oracle/water-off.lsl"),
        "water-two" => include_str!("../../../../../fixtures/script-oracle/water-two.lsl"),
        "water-neg" => include_str!("../../../../../fixtures/script-oracle/water-neg.lsl"),
        other => panic!("unknown section {other}"),
    }
}

/// The region ini the section runs under: the startup line every section
/// carries, and the [OSSL] lines the stance names.
fn speed_ini(name: &str) -> String {
    let mut ini =
        String::from("[Startup]\nphysics = Jolt\n\n\n[InWorldz.Phlox]\nChatThrottle = false\n");
    let stance = speed_stance(name);
    if !stance.is_empty() {
        ini.push_str("[OSSL]\n");
        for line in stance {
            ini.push_str(line);
            ini.push('\n');
        }
    }
    ini
}

/// One stored part for the replay: a blank part with the given uuid, owner
/// and flags, holding one running LSL item when it names one.
fn speed_part(uuid: Uuid, owner: Uuid, flags: u32, item: Option<u128>) -> ObjectPart {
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

/// One stored part holding the script item row the OSSL gate's item facts
/// come off (Q533's review round): the row the pin's `OsslItem` names —
/// `m_host?.Inventory?.GetInventoryItem(m_itemID)`, `LSLSystemAPI.cs` 11746
/// at Pin10 — with its `CreatorIdentification` text, owner and current
/// permissions set as the pin's `TaskInventoryItem` carries them
/// (`OsslGate.cs` 216, 224-245), and the part's own creator a decoy uuid
/// beside the row's, so a read of the part instead of the row fails the
/// tests.
fn speed_gated_part(
    uuid: Uuid,
    part_owner: Uuid,
    part_creator: Uuid,
    item_id: Uuid,
    item_creator: Uuid,
    item_owner: Uuid,
    current_permissions: u32,
) -> ObjectPart {
    let mut part = crate::xml::blank_part();
    part.uuid = uuid;
    part.owner_id = part_owner;
    part.creator_id = part_creator.to_string();
    let mut row = crate::xml::blank_item(1);
    row.item_id = item_id;
    row.inv_type = INV_TYPE_LSL;
    row.creator_id = item_creator.to_string();
    row.owner_id = item_owner;
    row.current_permissions = current_permissions;
    row.running = true;
    part.items.push(row);
    part
}

/// A frame holding the given groups on the section's ini.
fn speed_frame(ini: &str, groups: Vec<ObjectGroup>) -> TerrainFrame {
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
fn speed_group(parts: Vec<ObjectPart>) -> ObjectGroup {
    ObjectGroup {
        from_item_id: Uuid::nil(),
        rez_parameter: None,
        parts,
    }
}

/// The speed sections' frame: the recorded part with its recorded owner, the
/// script's item aboard.
fn speed_speed_frame(section: &SpeedSection) -> TerrainFrame {
    let (uuid, owner, _) = section
        .part
        .as_ref()
        .expect("the speed sections record their part");
    speed_frame(
        &speed_ini(&section.name),
        vec![speed_group(vec![speed_part(
            Uuid::parse_str(uuid).expect("the part line's uuid"),
            Uuid::parse_str(owner).expect("the part line's owner"),
            0,
            Some(SPEED_ITEM),
        )])],
    )
}

/// The water sections' frames: the solo sections' one part, flagged as the
/// section's rig carries it, and the linkset's root and child.
fn speed_water_frame(name: &str) -> TerrainFrame {
    let owner = Uuid::from_u128(SPEED_OWNER);
    let flags = if name == "water-zero" || name == "water-two" || name == "water-neg" {
        0
    } else {
        crate::prim_flags::PHYSICS
    };
    let groups = if name == "water-child" {
        vec![speed_group(vec![
            speed_part(
                Uuid::from_u128(SPEED_ROOT),
                owner,
                crate::prim_flags::PHYSICS,
                None,
            ),
            speed_part(Uuid::from_u128(SPEED_CHILD), owner, 0, Some(SPEED_ITEM)),
        ])]
    } else {
        vec![speed_group(vec![speed_part(
            Uuid::from_u128(SPEED_PART),
            owner,
            flags,
            Some(SPEED_ITEM),
        )])]
    };
    speed_frame(&speed_ini(name), groups)
}

/// Seat one agent on the frame, as the object-details replay's seat does.
fn speed_seat(frame: &TerrainFrame, agent: Uuid, pose: Presence) {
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
            visual_params: (0..40)
                .map(|slot| if slot == SPEED_SHAPE_MALE { 2 } else { 0 })
                .collect(),
            texture: Vec::new(),
            height: SPEED_AVATAR_HEIGHT,
            hover: 0.0,
        }),
        teleport_flags: Arc::new(AtomicU32::new(1 << 7)),
        rights: DeleteRights::default(),
        god: crate::GodController::default(),
    };
    frame.attach(agent, link).unwrap().blocking_wait().unwrap();
    login(frame, agent, pose);
}

/// Seat every avatar the section's recording seats, at its recorded position.
/// A `none` line is the presence the region does not hold: the replay does not
/// seat it either.
fn speed_seat_avatars(frame: &TerrainFrame, section: &SpeedSection) {
    for (id, at) in &section.avatars {
        let Some(at) = at else { continue };
        let agent = Uuid::parse_str(id).expect("an avatar line's id is a uuid");
        speed_seat(frame, agent, pose_at(*at));
    }
}

/// The region start of one stored item through the frame, as the ossl-info
/// replay's start runs it: the outcome and the sink's notes.
fn speed_start(
    frame: &TerrainFrame,
    part: Uuid,
    asset: Uuid,
    source: &str,
) -> (RegionScriptOutcome, Vec<RegionNote>) {
    let item = RegionScriptItem {
        item_id: Uuid::from_u128(SPEED_ITEM),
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
    let mut wait = SPEED_WAIT;
    while let Ok(note) = rx.recv_timeout(wait) {
        notes.push(note);
        wait = SPEED_SETTLE;
    }
    (outcome, notes)
}

/// The sink's says, in order, the kill shout included.
fn speed_says(notes: &[RegionNote]) -> Vec<HostSay> {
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

/// Every recorded speed line against the frame's read: the bits of the float
/// the presence holds, `None` for the presence the region does not hold.
fn speed_assert_speeds(what: &str, frame: &TerrainFrame, section: &SpeedSection) {
    for (id, want) in &section.speeds {
        let agent = Uuid::parse_str(id).expect("a speed line's id is a uuid");
        let got = frame.speed_bits(agent).unwrap().blocking_wait().unwrap();
        match want {
            Some(want) => {
                let bits = got.unwrap_or_else(|| {
                    panic!(
                        "the {what} section: Ferroan holds no presence for {agent}, the pin recorded {want}"
                    )
                });
                assert_eq!(
                    bits,
                    want.to_bits(),
                    "the {what} section's {agent} speed is {}, the pin recorded {want}",
                    f32::from_bits(bits)
                );
            }
            None => assert!(
                got.is_none(),
                "the {what} section: Ferroan holds a presence for {agent} the pin does not"
            ),
        }
    }
}

/// One part's flag state through the frame, as the ossl-info replay reads it.
fn speed_flags(frame: &TerrainFrame, uuid: Uuid) -> PartFlagState {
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

/// Every forward the frame's osSetPrimFloatOnWater handler made, read on the
/// frame thread after the run.
fn speed_forwarded(frame: &TerrainFrame) -> Vec<(u32, bool)> {
    frame
        .float_on_water_forwarded()
        .unwrap()
        .blocking_wait()
        .unwrap()
}

/// One scene call on the frame's request channel — the bridge's own shape
/// (`FrameBridge::deliver`) — and the answer the frame's loop gave.
fn speed_scene_call(frame: &TerrainFrame, call: SceneCall) -> SceneAnswer {
    let (tx, rx) = mpsc::channel();
    frame
        .request(Request::ScriptScene { call, reply: tx })
        .expect("the frame is running");
    rx.recv_timeout(SPEED_WAIT)
        .expect("the frame did not answer")
}

/// The three speed sections the pin's gate stops under the stances that
/// produce a stop: the stop's refusal, the shout's bytes and the kill note all
/// the pin's, the speed lines showing the refused call wrote nothing — and the
/// allow-line section's one landed write standing beside its sibling's kill.
#[test]
fn the_kill_sections_match_the_phlox_recording() {
    let recording = speed_recording();
    for name in ["speed-default", "owner-default", "allow-speed-line"] {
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
        let frame = speed_speed_frame(section);
        speed_seat_avatars(&frame, section);
        let part = Uuid::parse_str(&section.part.as_ref().expect("the part line").0)
            .expect("the part line's uuid");
        let (outcome, notes) = speed_start(&frame, part, asset, speed_script(name));
        assert_eq!(
            outcome,
            RegionScriptOutcome::Refused(terminated.clone()),
            "{name}: the start did not refuse with the pin's stop"
        );
        assert_says(name, &speed_says(&notes), &section.says);
        assert!(
            matches!(
                notes.last(),
                Some(RegionNote::Killed { message }) if *message == terminated
            ),
            "{name}: the last note is not the pin's stop: {notes:?}"
        );
        speed_assert_speeds(name, &frame, section);
    }
}

/// The four threat sections: the run finishes, the says are the pin's, and
/// every seated presence's speed is the number the recording reads — the
/// uncapped 8 on A, the -1.5 on B, the capped 4 and the passthrough -1.25 on
/// the part's owner, the default on everyone else, and `none` for the owner
/// the region does not hold.
#[test]
fn the_speed_sections_match_the_phlox_recording() {
    let recording = speed_recording();
    for name in [
        "speed-targets",
        "owner-cap",
        "owner-passthrough",
        "owner-absent",
    ] {
        let section = recording
            .iter()
            .find(|section| section.name == name)
            .expect("the recording holds the section");
        let frame = speed_speed_frame(section);
        speed_seat_avatars(&frame, section);
        let part = Uuid::parse_str(&section.part.as_ref().expect("the part line").0)
            .expect("the part line's uuid");
        let (outcome, notes) = speed_start(&frame, part, Uuid::nil(), speed_script(name));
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
        assert_says(&format!("{name} sink"), &speed_says(&notes), &section.says);
        assert!(
            !notes
                .iter()
                .any(|note| matches!(note, RegionNote::Killed { .. } | RegionNote::Fault(_))),
            "{name}: the pin's script ran on: {notes:?}"
        );
        speed_assert_speeds(name, &frame, section);
    }
}

/// The five finishing water sections: the run goes on past the call, the says
/// are the pin's, the parts' flags stand as the recording's before and after,
/// and the handler's forward to the worker carries the root's local id with
/// the bit the pin's strict `== 1` converts — true for water-1 and the
/// linkset's water-child, false for water-zero, water-two and water-neg, the
/// child's call routing to the root whatever part the script runs on.
#[test]
fn the_water_sections_match_the_phlox_recording() {
    let recording = speed_recording();
    for name in [
        "water-1",
        "water-zero",
        "water-two",
        "water-neg",
        "water-child",
    ] {
        let section = recording
            .iter()
            .find(|section| section.name == name)
            .expect("the recording holds the section");
        let frame = speed_water_frame(name);
        let child = name == "water-child";
        let run_part = Uuid::from_u128(if child { SPEED_CHILD } else { SPEED_PART });
        let root = Uuid::from_u128(if child { SPEED_ROOT } else { SPEED_PART });
        let (outcome, notes) = speed_start(&frame, run_part, Uuid::nil(), speed_script(name));
        match &outcome {
            RegionScriptOutcome::Started {
                ran_state_entry,
                finished,
                says,
                ..
            } => {
                assert!(ran_state_entry, "{name}: state_entry did not run");
                assert!(finished, "{name}: the region start did not finish");
                assert_says(name, says, &section.says);
            }
            other => panic!("{name}: the section did not start: {other:?}"),
        }
        assert_says(&format!("{name} sink"), &speed_says(&notes), &section.says);
        assert!(
            !notes
                .iter()
                .any(|note| matches!(note, RegionNote::Killed { .. } | RegionNote::Fault(_))),
            "{name}: the pin's script ran on: {notes:?}"
        );
        assert_eq!(
            speed_flags(&frame, root),
            section.flag("root", false),
            "{name}: the root's flags after the run are not the recording's"
        );
        if child {
            assert_eq!(
                speed_flags(&frame, Uuid::from_u128(SPEED_CHILD)),
                section.flag("child", false),
                "{name}: the child's flags after the run are not the recording's"
            );
        }
        let local = frame
            .objects
            .local_id_of_uuid(root)
            .expect("the frame holds the root");
        assert_eq!(
            speed_forwarded(&frame),
            vec![(local, name == "water-1" || child)],
            "{name}: the handler's forward is not the pin's command"
        );
    }
}

/// The master-switch kill: the VeryLow call's stop before the write — the
/// start's refusal, the shout's bytes and the kill note the pin's — the
/// part's bits standing as they stood, and no forward at all.
#[test]
fn the_water_disabled_section_matches_the_phlox_recording() {
    let recording = speed_recording();
    let section = recording
        .iter()
        .find(|section| section.name == "water-disabled")
        .expect("the recording holds the section");
    let terminated = section.terminated();
    let asset = Uuid::parse_str(
        section
            .asset
            .as_deref()
            .expect("the recording holds the kill asset"),
    )
    .expect("the kill asset is a uuid");
    let frame = speed_water_frame("water-disabled");
    let root = Uuid::from_u128(SPEED_PART);
    let (outcome, notes) = speed_start(&frame, root, asset, speed_script("water-disabled"));
    assert_eq!(
        outcome,
        RegionScriptOutcome::Refused(terminated.clone()),
        "the start did not refuse with the pin's stop"
    );
    assert_says("water-disabled", &speed_says(&notes), &section.says);
    assert!(
        matches!(
            notes.last(),
            Some(RegionNote::Killed { message }) if *message == terminated
        ),
        "the last note is not the pin's stop: {notes:?}"
    );
    assert_eq!(
        speed_flags(&frame, root),
        section.flag("root", false),
        "the killed script's call moved the part's flags"
    );
    assert!(
        speed_forwarded(&frame).is_empty(),
        "the killed call reached the worker: {:?}",
        speed_forwarded(&frame)
    );
}

/// The pin's null-host rule (D181) that no recording can carry, on all three
/// calls in both owner shapes — and the one call whose body is not host-gated.
/// `osSetOwnerSpeed` and `osSetPrimFloatOnWater` read the host for their
/// target (`m_host.OwnerID`, `m_host?.ParentGroup?.RootPart`), so a gone part
/// resolves no target and runs nothing: no write, no forward. `osSetSpeed`'s
/// body reads no host for its write — the target is the key argument
/// (12663-12669, where the null-conditional chain of its siblings is absent)
/// — so the named presence takes the value even from a gone part's call: the
/// pin cannot reach that state (a script whose part is gone stops before its
/// next statement), and Ferroan's mapping runs the body as written rather than
/// adding a guard the pin has no counterpart of. The live part beside the gone
/// one stands untouched either way, and the ini carries the Moderate ceiling
/// so the gate lets the calls through to the guards they test.
#[test]
fn a_gone_part_guards_the_host_targets_only() {
    let ini = "[Startup]\nphysics = Jolt\n[OSSL]\nOSFunctionThreatLevel = Moderate\n\n\n[InWorldz.Phlox]\nChatThrottle = false\n";
    let live = Uuid::from_u128(SPEED_PART);
    let gone = Uuid::from_u128(SPEED_CHILD);
    let frame = speed_frame(
        ini,
        vec![speed_group(vec![speed_part(
            live,
            Uuid::from_u128(SPEED_OWNER),
            crate::prim_flags::PHYSICS,
            None,
        )])],
    );
    let avatar = Uuid::from_u128(SPEED_AVATAR_A);
    let owner = Uuid::from_u128(SPEED_OWNER);
    speed_seat(&frame, avatar, pose_at([12.5, 46.0, 23.0]));
    speed_seat(&frame, owner, pose_at([12.5, 62.0, 23.0]));

    for gone_owner in [SceneOwner::Part(gone), SceneOwner::Local(4242)] {
        let answer = speed_scene_call(
            &frame,
            SceneCall {
                func: SCENE_SET_SPEED,
                session: ferroan_scripting::SessionId::Item(Uuid::nil()),
                owner: gone_owner,
                item: None,
                args: SceneArgs {
                    texts: vec![avatar.to_string().into_bytes()],
                    floats: vec![2.5],
                    ..SceneArgs::default()
                },
            },
        );
        assert_eq!(
            answer,
            SceneAnswer::Value(SceneValue::Void),
            "the gone part's speed call did not answer the pin's nothing"
        );
        let answer = speed_scene_call(
            &frame,
            SceneCall {
                func: SCENE_SET_OWNER_SPEED,
                session: ferroan_scripting::SessionId::Item(Uuid::nil()),
                owner: gone_owner,
                item: None,
                args: SceneArgs {
                    floats: vec![2.5],
                    ..SceneArgs::default()
                },
            },
        );
        assert_eq!(
            answer,
            SceneAnswer::Value(SceneValue::Void),
            "the gone part's owner write is not the pin's null host"
        );
        let answer = speed_scene_call(
            &frame,
            SceneCall {
                func: SCENE_SET_PRIM_FLOAT_ON_WATER,
                session: ferroan_scripting::SessionId::Item(Uuid::nil()),
                owner: gone_owner,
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
            "the gone part's water call is not the pin's null host"
        );
    }

    // The body's own target: the named presence took the value, from both
    // gone shapes alike.
    assert_eq!(
        frame.speed_bits(avatar).unwrap().blocking_wait().unwrap(),
        Some(2.5f32.to_bits()),
        "the gone part's speed call did not write the presence its key named"
    );
    // The host-targeted calls wrote nothing: the owner the gone part names no
    // more stands at its default.
    assert_eq!(
        frame.speed_bits(owner).unwrap().blocking_wait().unwrap(),
        Some(1.0f32.to_bits()),
        "the gone part's owner call touched the seated owner"
    );
    assert!(
        speed_forwarded(&frame).is_empty(),
        "the gone part's water call reached the worker"
    );
    assert_eq!(
        speed_flags(&frame, live),
        PartFlagState {
            physics: true,
            phantom: false,
            volume_detect: false,
        },
        "the gone part's call moved the live part"
    );
}

/// The calls the generated arm's counts check cannot produce: each without
/// its argument is refused on the frame's own request channel rather than
/// read as zero, the key the pin's `UUID.TryParse` refuses answers nothing
/// silently in the pin's order (the refusal rides before the float), and none
/// of the four wrote anything.
#[test]
fn a_call_without_its_argument_is_refused() {
    let ini = "[Startup]\nphysics = Jolt\n[OSSL]\nOSFunctionThreatLevel = Moderate\n\n\n[InWorldz.Phlox]\nChatThrottle = false\n";
    let live = Uuid::from_u128(SPEED_PART);
    let frame = speed_frame(
        ini,
        vec![speed_group(vec![speed_part(
            live,
            Uuid::from_u128(SPEED_OWNER),
            0,
            Some(SPEED_ITEM),
        )])],
    );
    let avatar = Uuid::from_u128(SPEED_AVATAR_A);
    speed_seat(&frame, avatar, pose_at([12.5, 46.0, 23.0]));

    let answer = speed_scene_call(
        &frame,
        SceneCall {
            func: SCENE_SET_SPEED,
            session: ferroan_scripting::SessionId::Item(Uuid::nil()),
            owner: SceneOwner::Part(live),
            item: None,
            args: SceneArgs {
                texts: vec![avatar.to_string().into_bytes()],
                ..SceneArgs::default()
            },
        },
    );
    assert_eq!(
        answer,
        SceneAnswer::Failed("osSetSpeed arrived without its speed".into()),
        "the speed call without its float was not refused"
    );

    // The pin's order: the id's refusal answers before the float is read, so
    // an unparseable key with no float is the silent return, not the refusal.
    let answer = speed_scene_call(
        &frame,
        SceneCall {
            func: SCENE_SET_SPEED,
            session: ferroan_scripting::SessionId::Item(Uuid::nil()),
            owner: SceneOwner::Part(live),
            item: None,
            args: SceneArgs {
                texts: vec![b"not a key".to_vec()],
                ..SceneArgs::default()
            },
        },
    );
    assert_eq!(
        answer,
        SceneAnswer::Value(SceneValue::Void),
        "the unparseable key was not the pin's silent return"
    );

    let answer = speed_scene_call(
        &frame,
        SceneCall {
            func: SCENE_SET_OWNER_SPEED,
            session: ferroan_scripting::SessionId::Item(Uuid::nil()),
            owner: SceneOwner::Part(live),
            item: None,
            args: SceneArgs::default(),
        },
    );
    assert_eq!(
        answer,
        SceneAnswer::Failed("osSetOwnerSpeed arrived without its speed".into()),
        "the owner call without its float was not refused"
    );

    let answer = speed_scene_call(
        &frame,
        SceneCall {
            func: SCENE_SET_PRIM_FLOAT_ON_WATER,
            session: ferroan_scripting::SessionId::Item(Uuid::nil()),
            owner: SceneOwner::Part(live),
            item: None,
            args: SceneArgs::default(),
        },
    );
    assert_eq!(
        answer,
        SceneAnswer::Failed("osSetPrimFloatOnWater arrived without its integer".into()),
        "the water call without its integer was not refused"
    );

    assert_eq!(
        frame.speed_bits(avatar).unwrap().blocking_wait().unwrap(),
        Some(1.0f32.to_bits()),
        "a refused call wrote the avatar"
    );
    assert!(
        speed_forwarded(&frame).is_empty(),
        "a refused call reached the worker"
    );
}

/// The gate context the pin's `Test` builds from `m_host.OwnerID` (Q533, as
/// Q531 proved for the read functions): the owner a function's `Allow_` line
/// names as a UUID is read from the calling part. A grant naming the part's
/// own owner lets the Moderate call run under the shipped ceiling and the
/// write lands; a grant naming another fails the list, the ceiling refuses,
/// and the script's call is stopped — a handler that passes a nil owner fails
/// the first, one that ignores the gate fails the second.
#[test]
fn the_owner_uuid_grant_reads_the_calling_part() {
    let owner = Uuid::from_u128(SPEED_OWNER);
    let other = Uuid::from_u128(SPEED_UNSEATED);
    let avatar = Uuid::from_u128(SPEED_AVATAR_A);
    let root = Uuid::from_u128(SPEED_PART);

    let call = |frame: &TerrainFrame| {
        speed_scene_call(
            frame,
            SceneCall {
                func: SCENE_SET_SPEED,
                session: ferroan_scripting::SessionId::Item(Uuid::nil()),
                owner: SceneOwner::Part(root),
                item: None,
                args: SceneArgs {
                    texts: vec![avatar.to_string().into_bytes()],
                    floats: vec![2.5],
                    ..SceneArgs::default()
                },
            },
        )
    };
    let frame = |line: Uuid| {
        let ini = format!(
            "[Startup]\nphysics = Jolt\n[OSSL]\nAllow_osSetSpeed = {line}\n\n\n[InWorldz.Phlox]\nChatThrottle = false\n"
        );
        let frame = speed_frame(
            &ini,
            vec![speed_group(vec![speed_part(
                root,
                owner,
                0,
                Some(SPEED_ITEM),
            )])],
        );
        speed_seat(&frame, avatar, pose_at([12.5, 46.0, 23.0]));
        frame
    };

    // The grant names the part's own owner: the call runs and the write lands.
    let granted = frame(owner);
    assert_eq!(
        call(&granted),
        SceneAnswer::Value(SceneValue::Void),
        "the granted call did not run"
    );
    assert_eq!(
        granted.speed_bits(avatar).unwrap().blocking_wait().unwrap(),
        Some(2.5f32.to_bits()),
        "the granted call's write did not land"
    );

    // The grant names another uuid: the ceiling refuses the Moderate call and
    // the script's stop carries the pin's threat text.
    let refused = frame(other);
    match call(&refused) {
        SceneAnswer::Failed(message) => assert!(
            message.contains("osSetSpeed permission denied"),
            "the refusal is not the pin's threat text: {message}"
        ),
        other => panic!("the other-uuid grant did not refuse: {other:?}"),
    }
    assert_eq!(
        refused.speed_bits(avatar).unwrap().blocking_wait().unwrap(),
        Some(1.0f32.to_bits()),
        "the refused call wrote the avatar"
    );
}

/// The pin's `OsslItem` read on the gate (Q533's review round):
/// `m_host?.Inventory?.GetInventoryItem(m_itemID)` (`LSLSystemAPI.cs` 11746
/// at Pin10) — a `Creators_` grant reads the script's own inventory row's
/// creator, owner and permissions at the call (`OsslGate.cs` 216, 224-245),
/// off the row the drive's item names. The grant naming the row's creator
/// lets the Moderate call run with no ceiling line at all — the creator
/// control stands the threat test aside, as the pin's does — and the write
/// lands; a grant naming another refuses with the pin's list text; the row's
/// creator past the prim's owner and holding Modify refuses with the pin's
/// second text, and the same creator without the bit runs — the oracle's
/// `creator-not-prim-owner` and `creator-not-owner-no-modify` cases driven
/// through the frame. The call without its item — the rezzed drive's shape —
/// and the call naming a row the part does not hold both read the pin's null
/// item and refuse with the list text. A handler that kept `item: None`
/// fails the first, one that read the part's own creator fails it too, and
/// one that dropped the permissions field fails the third.
#[test]
fn the_creators_grant_reads_the_calling_parts_item_row() {
    let creator = Uuid::from_u128(SPEED_CREATOR);
    let other = Uuid::from_u128(SPEED_GRANT_OTHER);
    let owner = Uuid::from_u128(SPEED_OWNER);
    let item_owner = Uuid::from_u128(SPEED_UNSEATED);
    let root = Uuid::from_u128(SPEED_PART);
    let avatar = Uuid::from_u128(SPEED_AVATAR_A);
    let item = Uuid::from_u128(SPEED_ITEM);

    let call = |frame: &TerrainFrame, item_id: Option<Uuid>| {
        speed_scene_call(
            frame,
            SceneCall {
                func: SCENE_SET_SPEED,
                session: ferroan_scripting::SessionId::Item(Uuid::nil()),
                owner: SceneOwner::Part(root),
                item: item_id,
                args: SceneArgs {
                    texts: vec![avatar.to_string().into_bytes()],
                    floats: vec![2.5],
                    ..SceneArgs::default()
                },
            },
        )
    };
    // The pin's list text, verbatim (`OsslGate.cs` 242-243; the gate
    // oracle's `creator-not-in-list` and `creators-no-item` cases).
    let not_in_list = concat!(
        "osSetSpeed permission denied. Script creator is not in the list of users ",
        "allowed to execute this function and prim owner also has no permission",
    );
    let frame = |line: Uuid, row_creator: Uuid, row_owner: Uuid, perms: u32| {
        let ini = format!(
            "[Startup]\nphysics = Jolt\n[OSSL]\nCreators_osSetSpeed = {line}\n\n\n[InWorldz.Phlox]\nChatThrottle = false\n"
        );
        let frame = speed_frame(
            &ini,
            vec![speed_group(vec![speed_gated_part(
                root,
                owner,
                other,
                item,
                row_creator,
                row_owner,
                perms,
            )])],
        );
        speed_seat(&frame, avatar, pose_at([12.5, 46.0, 23.0]));
        frame
    };
    let refused_with = |answer: SceneAnswer, want: &str, what: &str| match answer {
        SceneAnswer::Failed(message) => assert!(
            message.contains(want),
            "the {what} refusal is not the pin's text: {message}"
        ),
        other => panic!("the {what} call did not refuse: {other:?}"),
    };

    // The grant names the row's creator, the row's owner its creator: the
    // call runs and the write lands.
    let granted = frame(creator, creator, creator, 0);
    assert_eq!(
        call(&granted, Some(item)),
        SceneAnswer::Value(SceneValue::Void),
        "the granted call did not run"
    );
    assert_eq!(
        granted.speed_bits(avatar).unwrap().blocking_wait().unwrap(),
        Some(2.5f32.to_bits()),
        "the granted call's write did not land"
    );

    // The grant names another uuid: the row's creator fails the list.
    let refused = frame(other, creator, creator, 0);
    refused_with(
        call(&refused, Some(item)),
        not_in_list,
        "creator-not-in-list",
    );
    assert_eq!(
        refused.speed_bits(avatar).unwrap().blocking_wait().unwrap(),
        Some(1.0f32.to_bits()),
        "the refused call wrote the avatar"
    );

    // The row's creator past the prim's owner and holding Modify: the pin's
    // second refusal (16384 is `PermissionMask.Modify`, the oracle's
    // `creator-not-prim-owner` row).
    let not_owner = frame(creator, creator, item_owner, 1 << 14);
    refused_with(
        call(&not_owner, Some(item)),
        "osSetSpeed permission denied. Script creator is not prim owner",
        "creator-not-prim-owner",
    );
    assert_eq!(
        not_owner
            .speed_bits(avatar)
            .unwrap()
            .blocking_wait()
            .unwrap(),
        Some(1.0f32.to_bits()),
        "the refused call wrote the avatar"
    );

    // The same row without the Modify bit: the call runs (the oracle's
    // `creator-not-owner-no-modify` row).
    let no_modify = frame(creator, creator, item_owner, 0);
    assert_eq!(
        call(&no_modify, Some(item)),
        SceneAnswer::Value(SceneValue::Void),
        "the no-modify grant did not run"
    );
    assert_eq!(
        no_modify
            .speed_bits(avatar)
            .unwrap()
            .blocking_wait()
            .unwrap(),
        Some(2.5f32.to_bits()),
        "the no-modify grant's write did not land"
    );

    // The rezzed drive's shape — the call without its item — and a row the
    // part does not hold: the pin's null item, the list text's refusal.
    let itemless = frame(creator, creator, creator, 0);
    refused_with(call(&itemless, None), not_in_list, "item-less");
    refused_with(
        call(&itemless, Some(Uuid::from_u128(0x533_0099))),
        not_in_list,
        "unknown-row",
    );
    assert_eq!(
        itemless
            .speed_bits(avatar)
            .unwrap()
            .blocking_wait()
            .unwrap(),
        Some(1.0f32.to_bits()),
        "a refused call wrote the avatar"
    );
}

/// The pin's `OsslItem` end to end (Q533's review round): the region start
/// — the production path, the drive's context carrying the item (Q476) —
/// under a `Creators_` line naming the stored row's creator. The kill
/// section's script runs to its end instead of stopping: both says land, the
/// avatar takes the value and no kill note rides the sink, where the same
/// script under the shipped ceiling is stopped (the recording's
/// `speed-default` section, replayed above). A handler that kept `item:
/// None` fails this: the null item refuses the creator grant exactly as the
/// pin's null item does, and the script stops with the gate's text.
#[test]
fn the_creators_grant_runs_the_kills_script_end_to_end() {
    let creator = Uuid::from_u128(SPEED_CREATOR);
    let owner = Uuid::from_u128(SPEED_OWNER);
    let root = Uuid::from_u128(SPEED_PART);
    let avatar = Uuid::from_u128(SPEED_AVATAR_A);
    let ini = format!(
        "[Startup]\nphysics = Jolt\n[OSSL]\nCreators_osSetSpeed = {creator}\n\n\n[InWorldz.Phlox]\nChatThrottle = false\n"
    );
    let frame = speed_frame(
        &ini,
        vec![speed_group(vec![speed_gated_part(
            root,
            owner,
            Uuid::nil(),
            Uuid::from_u128(SPEED_ITEM),
            creator,
            creator,
            0,
        )])],
    );
    speed_seat(&frame, avatar, pose_at([12.5, 46.0, 23.0]));

    let (outcome, notes) = speed_start(&frame, root, Uuid::nil(), speed_script("speed-default"));
    match &outcome {
        RegionScriptOutcome::Started {
            ran_state_entry,
            finished,
            says,
            ..
        } => {
            assert!(ran_state_entry, "state_entry did not run");
            assert!(finished, "the region start did not finish");
            assert_eq!(
                says.len(),
                2,
                "the granted run said {} lines, not the script's two",
                says.len()
            );
        }
        other => panic!("the granted script did not run: {other:?}"),
    }
    assert!(
        !notes
            .iter()
            .any(|note| matches!(note, RegionNote::Killed { .. } | RegionNote::Fault(_))),
        "the granted script was stopped: {notes:?}"
    );
    assert_eq!(
        frame.speed_bits(avatar).unwrap().blocking_wait().unwrap(),
        Some(2.5f32.to_bits()),
        "the granted call's write did not land"
    );
}

/// The conversion's four integers in one run on a physical root: the pin's
/// strict `== 1` stores true for 1 alone — 0, 2 and -1 are false exactly as
/// each other, where a `!= 0` test (the volume-detect rule, not this call's)
/// would store true for 2 and -1. The forwards are read as one list: every
/// call carried the root, and only the one carried true.
#[test]
fn the_float_conversion_stores_only_the_one() {
    let frame = speed_frame(
        &speed_ini("water-1"),
        vec![speed_group(vec![speed_part(
            Uuid::from_u128(SPEED_PART),
            Uuid::from_u128(SPEED_OWNER),
            crate::prim_flags::PHYSICS,
            Some(SPEED_ITEM),
        )])],
    );
    let root = Uuid::from_u128(SPEED_PART);
    let local = frame
        .objects
        .local_id_of_uuid(root)
        .expect("the frame holds the part");

    for flag in [1, 0, 2, -1] {
        let answer = speed_scene_call(
            &frame,
            SceneCall {
                func: SCENE_SET_PRIM_FLOAT_ON_WATER,
                session: ferroan_scripting::SessionId::Item(Uuid::nil()),
                owner: SceneOwner::Part(root),
                item: None,
                args: SceneArgs {
                    ints: vec![flag],
                    ..SceneArgs::default()
                },
            },
        );
        assert_eq!(
            answer,
            SceneAnswer::Value(SceneValue::Void),
            "the water call for {flag} did not run on"
        );
    }
    assert_eq!(
        speed_forwarded(&frame),
        vec![
            (local, true),
            (local, false),
            (local, false),
            (local, false),
        ],
        "the conversion is not the pin's strict `== 1`"
    );
}

/// The linkset's routing on the frame's own channel: the script's call in the
/// child forwards the ROOT's local id, and a call from the root itself
/// forwards the same root — `m_host?.ParentGroup?.RootPart` whatever part the
/// script runs on.
#[test]
fn a_child_scripts_call_routes_to_the_root() {
    let frame = speed_water_frame("water-child");
    let root = Uuid::from_u128(SPEED_ROOT);
    let child = Uuid::from_u128(SPEED_CHILD);
    let root_local = frame
        .objects
        .local_id_of_uuid(root)
        .expect("the frame holds the root");

    let answer = speed_scene_call(
        &frame,
        SceneCall {
            func: SCENE_SET_PRIM_FLOAT_ON_WATER,
            session: ferroan_scripting::SessionId::Item(Uuid::nil()),
            owner: SceneOwner::Part(child),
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
        "the child's call did not run on"
    );
    assert_eq!(
        speed_forwarded(&frame),
        vec![(root_local, true)],
        "the child's call did not route to the root"
    );

    speed_scene_call(
        &frame,
        SceneCall {
            func: SCENE_SET_PRIM_FLOAT_ON_WATER,
            session: ferroan_scripting::SessionId::Item(Uuid::nil()),
            owner: SceneOwner::Part(root),
            item: None,
            args: SceneArgs {
                ints: vec![0],
                ..SceneArgs::default()
            },
        },
    );
    assert_eq!(
        speed_forwarded(&frame),
        vec![(root_local, true), (root_local, false)],
        "the root's own call did not carry the root's flag"
    );
}

/// The cap at its boundary and past it, and the NaN the strict `>` lets
/// through: 4 is not past 4, 5 is, -1.25 is under, and the comparison a NaN
/// fails stores the NaN as it is (`LSLSystemAPI.cs` 12675). `osSetSpeed`'s
/// sibling carries no cap at all — 8.0's uncapped store is the recording's
/// speed-targets line, and the huge value here is the same rule read on the
/// frame's own channel.
#[test]
fn the_owner_cap_is_strict_and_a_nan_passes() {
    let ini = "[Startup]\nphysics = Jolt\n[OSSL]\nOSFunctionThreatLevel = Moderate\n\n\n[InWorldz.Phlox]\nChatThrottle = false\n";
    let root = Uuid::from_u128(SPEED_PART);
    let owner = Uuid::from_u128(SPEED_OWNER);
    let frame = speed_frame(
        ini,
        vec![speed_group(vec![speed_part(
            root,
            owner,
            0,
            Some(SPEED_ITEM),
        )])],
    );
    speed_seat(&frame, owner, pose_at([12.5, 62.0, 23.0]));

    let set_owner = |modifier: f32| {
        speed_scene_call(
            &frame,
            SceneCall {
                func: SCENE_SET_OWNER_SPEED,
                session: ferroan_scripting::SessionId::Item(Uuid::nil()),
                owner: SceneOwner::Part(root),
                item: None,
                args: SceneArgs {
                    floats: vec![modifier],
                    ..SceneArgs::default()
                },
            },
        )
    };
    let read_owner = || frame.speed_bits(owner).unwrap().blocking_wait().unwrap();

    for (given, stored) in [
        (4.0f32, 4.0f32),
        (5.0, 4.0),
        (-1.25, -1.25),
        (f32::NAN, f32::NAN),
    ] {
        assert_eq!(
            set_owner(given),
            SceneAnswer::Value(SceneValue::Void),
            "the owner call for {given} did not run on"
        );
        assert_eq!(
            read_owner(),
            Some(stored.to_bits()),
            "osSetOwnerSpeed({given}) stored {}, not {stored}",
            f32::from_bits(read_owner().unwrap_or(u32::MAX))
        );
    }

    // The sibling has no cap: a value the owner call would clamp, osSetSpeed
    // stores as it is.
    let avatar = Uuid::from_u128(SPEED_AVATAR_A);
    speed_seat(&frame, avatar, pose_at([12.5, 46.0, 23.0]));
    speed_scene_call(
        &frame,
        SceneCall {
            func: SCENE_SET_SPEED,
            session: ferroan_scripting::SessionId::Item(Uuid::nil()),
            owner: SceneOwner::Part(root),
            item: None,
            args: SceneArgs {
                texts: vec![avatar.to_string().into_bytes()],
                floats: vec![8.0],
                ..SceneArgs::default()
            },
        },
    );
    assert_eq!(
        frame.speed_bits(avatar).unwrap().blocking_wait().unwrap(),
        Some(8.0f32.to_bits()),
        "osSetSpeed capped the value the pin stores uncapped"
    );
}

/// Three words of a position line.
fn speed_position<'a>(words: &mut impl Iterator<Item = &'a str>) -> [f32; 3] {
    let mut position = [0.0f32; 3];
    for (index, slot) in position.iter_mut().enumerate() {
        *slot = words
            .next()
            .unwrap_or_else(|| panic!("a position line has no value {index}"))
            .parse()
            .unwrap_or_else(|_| panic!("a position value is not a float"));
    }
    assert!(words.next().is_none(), "a position line has extra words");
    position
}

/// One `flags` line's three bits.
fn speed_flag_state<'a>(words: &mut impl Iterator<Item = &'a str>) -> PartFlagState {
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

fn speed_hex_decode(text: &str) -> Vec<u8> {
    assert!(
        text.len().is_multiple_of(2),
        "the hex in the recording has a half byte"
    );
    (0..text.len() / 2)
        .map(|i| u8::from_str_radix(&text[2 * i..2 * i + 2], 16).unwrap())
        .collect()
}

fn speed_sha256(bytes: &[u8]) -> String {
    use sha2::{Digest, Sha256};
    Sha256::digest(bytes)
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect()
}
