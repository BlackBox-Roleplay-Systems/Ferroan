// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

//! Q472's vehicle-parameter recording against the pin:
//! `fixtures/script-oracle/vehicle.txt`, written by `tools/script-oracle`
//! from a real Phlox engine on the Tranquillity pin, replayed here on the
//! Ferroan frame through the region-start path — the entry the production
//! region start runs and the entry the bridge's part owner serves (D39: the
//! frame owns the scene state, and the script thread blocks for the answer
//! while this frame thread answers its own request loop).
//!
//! Every case is self-contained: each opens by nulling the part's store with
//! `llSetVehicleType(0)`, and all but eleven then make a car — the seven type
//! cases whose own type is not a car, and the four a non-vehicle part refuses
//! — so each runs on a part of its own. The recording's `script` line is the
//! SHA-256 of the case's source and `vehicle-scripts.lsl` holds every source
//! behind a `// == <name> ==` marker, so the replay runs the source the
//! recording hashed and not a copy of the tool's builder, and asserts the hash.
//!
//! What the recording holds is the whole store the engine left on the part —
//! all 43 fields of `VehicleData` (VehicleConstants.cs 191-265 at Pin10),
//! each float as the eight hex digits of its IEEE-754 bits — and not only the
//! field the case touched. A case that wrote another field, a clamp or a
//! floor that binds one code too many, or a type's preset row read from the
//! wrong table therefore fails here and not only in the case that meant to
//! test it. Every case also says the word `llGetVehicleFlags()` reads back,
//! which is the one figure of the store a script can see (LSLSystemAPI.cs
//! 22346-22353), and every `said` line is compared including the
//! DEBUG_CHANNEL refusals the pin's `LSLError` (277) shouts: a recording that
//! dropped those could not tell a refused call from one that stored nothing.
//!
//! All three sections replay, the linkset one including: the pin's bodies
//! reach `m_host.ParentGroup.RootPart`, so a child's script writes the ROOT's
//! store and the child holds none, which the recording carries as a
//! `child-store` line beside the root's store.
//!
//! One thing no recording can carry is the forward to the physics worker. The
//! pin's harness makes no actor for a part — the scene never sees one — so
//! `PhysActor?.` is a null-conditional no-op on both sides and the store is
//! all either engine leaves. Ferroan's frame loop always holds a worker
//! (`run`'s `Some(&physics)`), so the handlers do forward, and
//! [`TerrainFrame::vehicle_forwarded`] is the only observation of the record.
//! Three tests carry it, and each holds a different half of it:
//! `the_forward_reaches_a_worker_for_a_placed_root_whether_or_not_it_is_physical`
//! drives the six calls on two frames — one physical root and one plain — and
//! compares the whole list, because the pin's gate is `_parentID == 0 &&
//! PhysActor != null` and a non-physical part has an actor;
//! `a_none_type_reaches_the_worker_and_stores_nothing` says which code the none
//! branch hands over; and
//! `a_script_vehicle_on_a_nonphysical_root_reaches_the_worker_and_survives_the_toggle`
//! makes the same call on a real `Physics` and reads the worker's own
//! `vehiclestatus`, which is the only place a controller's survival of the
//! physics toggle can be seen.
//! [docs/found/Q472.md](../../../../../docs/found/Q472.md) names the
//! gap and the divergence the physical section records.

use super::*;

/// The pin the recording is of (REFERENCES.md, `OpenSim-Tranquillity`).
const VEHICLE_PIN: &str = "7dbaf74dd6d4c520d31875b7e37a31fade29323a";

/// The longest the replay waits for the frame's say note.
const VEHICLE_WAIT: Duration = Duration::from_secs(30);

/// The silence a parked start's last drive must leave after the recording's
/// own say count. Paid only by the nine cases the pin refuses, because only
/// they have a later drive to wait out: `finished` is "no pending event, no
/// handler in flight and no sleep", so a start that ran to its end has no
/// note after its first.
const VEHICLE_SILENCE: Duration = Duration::from_millis(1000);

/// The part ids of the replay, distinct per section.
const VEHICLE_ROOT_UUID: u128 = 0x4720_0001;
const VEHICLE_PHYSICAL_UUID: u128 = 0x4720_0002;
const VEHICLE_LINK_ROOT_UUID: u128 = 0x4720_0003;
const VEHICLE_LINK_CHILD_UUID: u128 = 0x4720_0004;

/// An owner no live part carries, in both shapes the pin's null host turns on:
/// a UUID and a local id. No recording carries one — the oracle's harness
/// always holds a group — so `a_gone_part_answers_the_null_host_on_all_seven`
/// is the only thing that measures the order below.
const VEHICLE_GONE_OWNER: u128 = 0x4720_0099;
const VEHICLE_GONE_LOCAL: u64 = 0x4720_0099;

/// The item id base of the replay, distinct per case.
const VEHICLE_ITEM_BASE: u128 = 0x4720_0100;

/// The 43 field names of a `store` line, in the order the set writes them:
/// `VehicleData`'s own declaration order (VehicleConstants.cs 191-265 at
/// Pin10), which [`crate::Vehicle`] follows field for field. The names are for
/// the failure message and for the count the parse checks; nothing here reads
/// a field by name, so a list reordered against the record would show up as a
/// value mismatch on the field it moved and not as a silent pass.
const VEHICLE_FIELDS: [&str; 43] = [
    "kind",
    "flags",
    "linear_motor_direction",
    "linear_friction_timescale",
    "linear_motor_decay_timescale",
    "linear_motor_timescale",
    "linear_motor_offset",
    "angular_motor_direction",
    "angular_motor_timescale",
    "angular_motor_decay_timescale",
    "angular_friction_timescale",
    "angular_deflection_efficiency",
    "angular_deflection_timescale",
    "linear_deflection_efficiency",
    "linear_deflection_timescale",
    "banking_efficiency",
    "banking_mix",
    "banking_timescale",
    "hover_height",
    "hover_efficiency",
    "hover_timescale",
    "buoyancy",
    "vertical_attraction_efficiency",
    "vertical_attraction_timescale",
    "reference_frame",
    "linear_motor_timescale_axes",
    "linear_motor_decay_timescale_axes",
    "angular_motor_timescale_axes",
    "angular_motor_decay_timescale_axes",
    "mouselook_azimuth",
    "mouselook_altitude",
    "banking_azimuth",
    "disable_motors_above",
    "disable_motors_after",
    "inverted_banking_modifier",
    "linear_wind_efficiency",
    "angular_wind_efficiency",
    "linear_motor_run_age",
    "linear_motor_run_direction",
    "linear_motor_run_target",
    "angular_motor_run_age",
    "angular_motor_run_direction",
    "angular_motor_run_target",
];

/// One recorded case: its name, the hash of the source the pin ran, every
/// line it said, the store the part carries after it (`None` is the pin's
/// `store none`) and, in the linkset section, what the child holds.
#[derive(Debug)]
struct RecordedCase {
    name: String,
    script: String,
    says: Vec<HostSay>,
    store: Option<Vec<String>>,
    child_store: Option<bool>,
}

/// One recorded section.
#[derive(Debug)]
struct RecordedSection {
    name: String,
    cases: Vec<RecordedCase>,
}

/// The recording and the case list, every tie checked: the digest over the
/// recording, the pin, the field count of every `store` line, the section and
/// case order, and the source of every case against the case list and its
/// hash.
fn vehicle_recording() -> (Vec<RecordedSection>, Vec<(String, String)>) {
    let text = include_str!("../../../../../fixtures/script-oracle/vehicle.txt");
    let digest = include_str!("../../../../../fixtures/script-oracle/vehicle.sha256");
    assert_eq!(
        vehicle_sha256(text.as_bytes()),
        digest.trim(),
        "the digest does not cover the recording"
    );
    let listed: Vec<(String, String)> =
        include_str!("../../../../../fixtures/script-oracle/vehicle-cases.txt")
            .lines()
            .map(|line| {
                let (name, body) = line
                    .split_once('\t')
                    .unwrap_or_else(|| panic!("a case line has no tab: {line}"));
                (name.to_owned(), body.to_owned())
            })
            .collect();
    assert!(!listed.is_empty(), "the case list is empty");
    let sources = vehicle_sources();
    assert_eq!(
        sources.len(),
        listed.len(),
        "the script fixture holds {} sources, the case list {} cases",
        sources.len(),
        listed.len()
    );
    for (name, _) in &listed {
        assert!(
            sources.contains_key(name),
            "the script fixture holds no source for the case {name}"
        );
    }

    let mut sections: Vec<RecordedSection> = Vec::new();
    let mut case: Option<RecordedCase> = None;
    for line in text.lines() {
        let mut words = line.split(' ');
        let key = words
            .next()
            .unwrap_or_else(|| panic!("a recording line is empty"));
        match key {
            "pin" => assert_eq!(
                words.next(),
                Some(VEHICLE_PIN),
                "the recording is of another pin"
            ),
            "section" => {
                vehicle_push(&mut sections, &mut case);
                sections.push(RecordedSection {
                    name: words
                        .next()
                        .unwrap_or_else(|| panic!("a section line has no name"))
                        .to_string(),
                    cases: Vec::new(),
                });
            }
            // The engine's name and the leftover queue are the pin's own: the
            // harness's engine and the queue its last tap left, neither of
            // which a Ferroan frame reproduces, as the keyframed replay's
            // comment on the same two lines says.
            "engine" | "queue" => {}
            "case" => {
                vehicle_push(&mut sections, &mut case);
                case = Some(RecordedCase {
                    name: words
                        .next()
                        .unwrap_or_else(|| panic!("a case line has no name"))
                        .to_string(),
                    script: String::new(),
                    says: Vec::new(),
                    store: None,
                    child_store: None,
                });
            }
            // Each arm names the case it is filling before it borrows it
            // mutably, so a panic inside the arm can still say which case.
            "script" => {
                let open = case
                    .as_mut()
                    .unwrap_or_else(|| panic!("a script line before any case"));
                let name = open.name.clone();
                open.script = words
                    .next()
                    .unwrap_or_else(|| panic!("case {name}: a script line has no hash"))
                    .to_owned();
            }
            "said" => {
                let open = case
                    .as_mut()
                    .unwrap_or_else(|| panic!("a said line before any case"));
                let name = open.name.clone();
                let channel: i32 = words
                    .next()
                    .unwrap_or_else(|| panic!("case {name}: a said line has no channel"))
                    .parse()
                    .unwrap_or_else(|_| panic!("case {name}: the said channel is not a number"));
                let message = vehicle_hex(
                    words
                        .next()
                        .unwrap_or_else(|| panic!("case {name}: a said line has no hex")),
                );
                open.says.push(HostSay { channel, message });
            }
            "store" => {
                let open = case
                    .as_mut()
                    .unwrap_or_else(|| panic!("a store line before any case"));
                let name = open.name.clone();
                let first = words
                    .next()
                    .unwrap_or_else(|| panic!("case {name}: a store line has nothing after it"));
                open.store = if first == "none" {
                    None
                } else {
                    let mut fields = vec![first.to_owned()];
                    fields.extend(words.map(str::to_owned));
                    assert_eq!(
                        fields.len(),
                        VEHICLE_FIELDS.len(),
                        "case {name}: a store line holds {} fields, the record has {}",
                        fields.len(),
                        VEHICLE_FIELDS.len()
                    );
                    Some(fields)
                };
            }
            "child-store" => {
                let open = case
                    .as_mut()
                    .unwrap_or_else(|| panic!("a child-store line before any case"));
                let name = open.name.clone();
                let held = match words.next() {
                    Some("none") => false,
                    Some("set") => true,
                    other => {
                        panic!("case {name}: a child-store line says {other:?}, not none or set")
                    }
                };
                open.child_store = Some(held);
            }
            other => panic!("the recording holds an unhandled line: {other}"),
        }
    }
    vehicle_push(&mut sections, &mut case);
    assert_eq!(
        sections.len(),
        3,
        "the recording holds {} sections, the set writes three",
        sections.len()
    );
    for section in &sections {
        assert!(
            !section.cases.is_empty(),
            "the {} section holds no case",
            section.name
        );
        for case in &section.cases {
            assert!(
                listed.iter().any(|(name, _)| *name == case.name),
                "the recording holds a case {} the case list does not",
                case.name
            );
            let source = sources
                .get(&case.name)
                .unwrap_or_else(|| panic!("the script fixture holds no source for {}", case.name));
            assert_eq!(
                vehicle_sha256(source.as_bytes()),
                case.script,
                "case {}: the replay's source is not the source the pin hashed",
                case.name
            );
        }
    }
    (sections, listed)
}

/// Close the open case, if any, into its section.
fn vehicle_push(sections: &mut [RecordedSection], case: &mut Option<RecordedCase>) {
    let Some(filled) = case.take() else { return };
    sections
        .last_mut()
        .unwrap_or_else(|| panic!("a case before any section"))
        .cases
        .push(filled);
}

/// Every case's source, each behind its `// == <name> ==` marker.
fn vehicle_sources() -> std::collections::BTreeMap<String, String> {
    let scripts = include_str!("../../../../../fixtures/script-oracle/vehicle-scripts.lsl");
    let mut sources = std::collections::BTreeMap::new();
    let mut name: Option<String> = None;
    let mut buffer = String::new();
    for line in scripts.lines() {
        if let Some(rest) = line.strip_prefix("// == ") {
            if let Some(open) = name.take() {
                sources.insert(open, std::mem::take(&mut buffer));
            }
            name = Some(
                rest.strip_suffix(" ==")
                    .unwrap_or_else(|| panic!("a marker line has no closing ==: {line}"))
                    .to_owned(),
            );
            continue;
        }
        buffer.push_str(line);
        buffer.push('\n');
    }
    if let Some(open) = name {
        sources.insert(open, buffer);
    }
    sources
}

/// Lowercase hex, the case the tool's `Hex` writes (Program.cs 256).
fn vehicle_hex(text: &str) -> Vec<u8> {
    assert!(
        text.len().is_multiple_of(2),
        "a hex figure has an odd length: {text}"
    );
    (0..text.len() / 2)
        .map(|index| {
            u8::from_str_radix(&text[index * 2..index * 2 + 2], 16)
                .unwrap_or_else(|_| panic!("a hex figure is not hex: {text}"))
        })
        .collect()
}

fn vehicle_sha256(bytes: &[u8]) -> String {
    use sha2::{Digest, Sha256};
    let mut hasher = Sha256::new();
    hasher.update(bytes);
    hasher
        .finalize()
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect()
}

// ── The store, encoded the way the recording spells it ────────────────────────

/// One float as the eight uppercase hex digits of its IEEE-754 bits, so a
/// `-0` is told from a `0` and a `NaN` from any other NaN.
fn vehicle_bits(value: f32) -> String {
    format!("{:08X}", value.to_bits())
}

fn vehicle_triple(value: &[f32; 3]) -> String {
    format!(
        "{}{}{}",
        vehicle_bits(value[0]),
        vehicle_bits(value[1]),
        vehicle_bits(value[2])
    )
}

fn vehicle_quad(value: &[f32; 4]) -> String {
    format!(
        "{}{}{}{}",
        vehicle_bits(value[0]),
        vehicle_bits(value[1]),
        vehicle_bits(value[2]),
        vehicle_bits(value[3])
    )
}

fn vehicle_option_triple(value: Option<&[f32; 3]>) -> String {
    value
        .map(vehicle_triple)
        .unwrap_or_else(|| "none".to_owned())
}

fn vehicle_option_bits(value: Option<f32>) -> String {
    value.map(vehicle_bits).unwrap_or_else(|| "none".to_owned())
}

/// One record as the 43 fields of a `store` line, in [`VEHICLE_FIELDS`]'s
/// order.
fn vehicle_tokens(record: &crate::Vehicle) -> Vec<String> {
    vec![
        record.kind.to_string(),
        record.flags.to_string(),
        vehicle_triple(&record.linear_motor_direction),
        vehicle_triple(&record.linear_friction_timescale),
        vehicle_bits(record.linear_motor_decay_timescale),
        vehicle_bits(record.linear_motor_timescale),
        vehicle_triple(&record.linear_motor_offset),
        vehicle_triple(&record.angular_motor_direction),
        vehicle_bits(record.angular_motor_timescale),
        vehicle_bits(record.angular_motor_decay_timescale),
        vehicle_triple(&record.angular_friction_timescale),
        vehicle_bits(record.angular_deflection_efficiency),
        vehicle_bits(record.angular_deflection_timescale),
        vehicle_bits(record.linear_deflection_efficiency),
        vehicle_bits(record.linear_deflection_timescale),
        vehicle_bits(record.banking_efficiency),
        vehicle_bits(record.banking_mix),
        vehicle_bits(record.banking_timescale),
        vehicle_bits(record.hover_height),
        vehicle_bits(record.hover_efficiency),
        vehicle_bits(record.hover_timescale),
        vehicle_bits(record.buoyancy),
        vehicle_bits(record.vertical_attraction_efficiency),
        vehicle_bits(record.vertical_attraction_timescale),
        vehicle_quad(&record.reference_frame),
        vehicle_option_triple(record.linear_motor_timescale_axes.as_ref()),
        vehicle_option_triple(record.linear_motor_decay_timescale_axes.as_ref()),
        vehicle_option_triple(record.angular_motor_timescale_axes.as_ref()),
        vehicle_option_triple(record.angular_motor_decay_timescale_axes.as_ref()),
        vehicle_bits(record.mouselook_azimuth),
        vehicle_bits(record.mouselook_altitude),
        vehicle_bits(record.banking_azimuth),
        vehicle_bits(record.disable_motors_above),
        vehicle_bits(record.disable_motors_after),
        vehicle_bits(record.inverted_banking_modifier),
        vehicle_option_triple(record.linear_wind_efficiency.as_ref()),
        vehicle_option_triple(record.angular_wind_efficiency.as_ref()),
        vehicle_option_bits(record.linear_motor_run_age),
        vehicle_option_triple(record.linear_motor_run_direction.as_ref()),
        vehicle_option_triple(record.linear_motor_run_target.as_ref()),
        vehicle_option_bits(record.angular_motor_run_age),
        vehicle_option_triple(record.angular_motor_run_direction.as_ref()),
        vehicle_option_triple(record.angular_motor_run_target.as_ref()),
    ]
}

/// Compare one recorded store against Ferroan's, field by field and by name.
fn assert_store(what: &str, name: &str, want: &Option<Vec<String>>, got: Option<&crate::Vehicle>) {
    let Some(want) = want else {
        assert!(
            got.is_none(),
            "{what} case {name}: Ferroan holds a vehicle record, the pin recorded none"
        );
        return;
    };
    let Some(got) = got else {
        panic!(
            "{what} case {name}: the pin recorded {} fields, Ferroan holds no vehicle record",
            want.len()
        );
    };
    let tokens = vehicle_tokens(got);
    assert_eq!(
        tokens.len(),
        VEHICLE_FIELDS.len(),
        "{what} case {name}: Ferroan encoded {} fields, the record has {}",
        tokens.len(),
        VEHICLE_FIELDS.len()
    );
    assert_eq!(
        want.len(),
        tokens.len(),
        "{what} case {name}: the recording holds {} fields",
        want.len()
    );
    for (index, field) in VEHICLE_FIELDS.iter().enumerate() {
        assert_eq!(
            tokens[index], want[index],
            "{what} case {name}, field {index} ({field}): Ferroan holds {}, the pin recorded {}",
            tokens[index], want[index]
        );
    }
}

/// Every said line against the recording: the channel, the bytes and the
/// order are all the pin's, the DEBUG_CHANNEL refusals included.
fn assert_says(what: &str, got: &[HostSay], recorded: &[HostSay]) {
    assert_eq!(
        got.len(),
        recorded.len(),
        "the {what} said {} lines, the pin recorded {}",
        got.len(),
        recorded.len()
    );
    for (index, (say, want)) in got.iter().zip(recorded).enumerate() {
        assert_eq!(
            say.channel, want.channel,
            "the {what}'s line {index} is on channel {}, the pin recorded {}",
            say.channel, want.channel
        );
        assert_eq!(
            &say.message,
            &want.message,
            "the {what}'s line {index}: Ferroan says {:?}, the pin recorded {:?}",
            String::from_utf8_lossy(&say.message),
            String::from_utf8_lossy(&want.message)
        );
    }
}

// ── The frame and the run ─────────────────────────────────────────────────────

/// The part one case runs on: a blank part with the given uuid and flags,
/// holding one running LSL item.
fn vehicle_part(uuid: Uuid, flags: u32, item: u128) -> ObjectPart {
    let mut part = crate::xml::blank_part();
    part.uuid = uuid;
    part.flags = flags;
    let mut row = crate::xml::blank_item(1);
    row.item_id = Uuid::from_u128(item);
    row.inv_type = INV_TYPE_LSL;
    row.running = true;
    part.items.push(row);
    part
}

/// The stock ini the vehicle replays run on, a copy of the config
/// `TerrainFrame::with_objects` hands its worker (`default_jolt_config`,
/// `crates/ferroan-scene/src/frame.rs` 14931-14936): `[Startup] physics = Jolt`
/// and `[InWorldz.Phlox] ChatThrottle = false`.
///
/// The chat switch is off, and that is a choice of this file's and not the
/// pin's: the pin ran the recording with it on, because `SchedulerHarness`'s
/// `[InWorldz.Phlox]` carries `Enabled` alone (Pin10,
/// `Tests/InWorldz.Phlox.Tests/SchedulerHarness.cs` 73-78) and the key then
/// reads its default `true` (`PhloxEngine.cs` 185 and 304). The default is
/// witnessed by `EngineThrottles::defaults` at
/// `crates/ferroan-scripting/src/throttles.rs` 46-53, and a test there fails if
/// it moves. The replays below drive a `state_entry` whose says
/// and stored state are what the section compares, and the recording carries no
/// sleep figure, so the switch buys them nothing there and costs them the
/// readout: every case speaks, `llSay` parks under it (`LSLSystemAPI.cs`
/// 257-261 at Pin10), and no start finishes on its first drive. The runs in
/// this file that witness the pause build on [`VEHICLE_INI_THROTTLED`] and pair
/// it against this one, as
/// `a_refusal_pauses_under_the_chat_throttle_and_not_otherwise` does.
const VEHICLE_INI_STOCK: &str =
    "[Startup]\nphysics = Jolt\n\n[InWorldz.Phlox]\nChatThrottle = false\n";

/// The same ini with `[InWorldz.Phlox] ChatThrottle` at the pin's own default,
/// `true` (`PhloxEngine.cs` 185, read at 304; `EngineThrottles::defaults` at
/// `crates/ferroan-scripting/src/throttles.rs` 46-53) — the stance the pin's own
/// harness ran the recording under.
///
/// The runs that witness a `ChatSleep` build on this one and not on
/// [`VEHICLE_INI_STOCK`]: the recording replays compare says and stored state
/// and the recording carries no figure of the pause, and these compare the
/// pause. A key written here rather than left out is the point —
/// `ChatThrottle`'s default is witnessed from the four literals in
/// `ferroan_scripting::throttles`, and a frame built on an ini that names it
/// cannot pass by accident of an absent section.
const VEHICLE_INI_THROTTLED: &str =
    "[Startup]\nphysics = Jolt\n\n[InWorldz.Phlox]\nChatThrottle = true\n";

/// A frame holding one group per entry, each with its own parts, on the stock
/// ini.
fn vehicle_groups(groups: Vec<Vec<ObjectPart>>) -> TerrainFrame {
    vehicle_groups_with_ini(VEHICLE_INI_STOCK, groups)
}

/// The same frame on an ini the caller names. This is how the refusal tests
/// reach the region's `ChatThrottle`: `EngineThrottles::from_config`
/// (`crates/ferroan-scripting/src/throttles.rs` 61-77) reads
/// `[InWorldz.Phlox] ChatThrottle` and answers the pin's default `true` when
/// the section is absent, and the frame holds that reading as
/// `chat_throttle` (`crates/ferroan-scene/src/frame/scene_state.rs`).
fn vehicle_groups_with_ini(ini: &str, groups: Vec<Vec<ObjectPart>>) -> TerrainFrame {
    TerrainFrame::with_object_settings(
        None,
        None,
        Arc::new(
            groups
                .into_iter()
                .map(|parts| ObjectGroup {
                    from_item_id: Uuid::nil(),
                    rez_parameter: None,
                    parts,
                })
                .collect(),
        ),
        None,
        crate::PhysicsScaleLimits::default(),
        true,
        true,
        String::new(),
        ferroan_config::Config::parse(ini).unwrap(),
    )
    .unwrap()
}

/// What one case's run left behind: what the region start of its source into
/// the part produced, and what the case read back off the frame afterwards.
///
/// A struct and not the tuple it was: its first two fields are both `bool`, so
/// a positional six-tuple reads as `true, false` with nothing at either end to
/// say which is which, and clippy's `type_complexity` refuses the tuple in a
/// signature under `-D warnings` however it is written. Both call sites take it
/// apart with a pattern, which binds the same names they bound before.
struct VehicleRun {
    /// `RegionScriptOutcome::Started`'s `ran_state_entry`: the `state_entry`
    /// ran to completion.
    ran_state_entry: bool,
    /// `finished`: no pending event, no handler in flight and no sleep.
    finished: bool,
    /// The engine's remaining sleep, `Script::getSleep`'s figure read at the
    /// end of the drive, and not the handler's own.
    sleep: f32,
    /// Every note the sink was handed, drained to the recording's own count.
    /// The answer's own says are not a field: `run_case` ties this list to them
    /// as a prefix before it returns, and no caller reads the answer's alone.
    says: Vec<HostSay>,
    /// The store the part carries after the case, `None` for the pin's
    /// `store none`.
    store: Option<Option<crate::Vehicle>>,
}

/// One case's run: the region start of its source into the part, the says the
/// sink was handed, and the store the part carries after it. The answer's own
/// says are not returned: they are tied to the sink's as a prefix below.
///
/// The two lists are not the same list and must not be compared as equal. The
/// contract (`crates/ferroan-scene/src/region_start.rs` 152-157) is that the
/// answer carries the start's **first drive's** says, stopped after
/// [`ferroan_scripting::START_SAYS`] of them, and that the sink is handed
/// those *and every later drive's* — so the answer is a prefix of the sink's,
/// and the sink is the whole of what the script said. The replay compares the
/// sink against the recording for that reason, as `scale_replay.rs` 459 does,
/// and asserts the prefix here.
///
/// Every case in this set says its lines inside one `state_entry`: three on
/// channel 0, and one more on DEBUG_CHANNEL ahead of them where the pin
/// refuses the call. The recording holds ninety-five cases, eighty-six of
/// them three lines and nine four — `type-invalid-six`,
/// `type-invalid-negative`, `float-invalid-code`, `float-nan`,
/// `float-infinite`, `vector-18-nan`, `vector-invalid-code`,
/// `rotation-invalid-code` and `rotation-nan` — because `Set/Vehicle.cs`
/// 81-85 records every `said` line, the DEBUG_CHANNEL refusals included:
/// `LSLError` (Pin10 `LSLSystemAPI.cs` 277) runs `ScriptShoutError`
/// (269-272), which runs `ShoutError` (658-662), and that puts
/// `Script error: LSL Runtime Error: ...` on DEBUG_CHANNEL, 2147483647
/// (`SlConst.cs` 77), and lets the script run on. A recording that dropped
/// those lines could not tell a refused call from one that stored nothing, so
/// the prefix is asserted against four as well as three, and
/// [`ferroan_scripting::START_SAYS`] is 128, past both counts: on an unloaded
/// host the two lists read equal and the prefix is all of it. Under a loaded
/// one the start's drives split and the answer comes up short — the main-side
/// replay family that shape belongs to, and not a difference between these
/// two lists. An earlier draft of this test compared them for equality and
/// went red three runs in five at load average 78 on the same test binary
/// hash, green on the retry (`.scratch/test-vehicle8.log`,
/// `.scratch/retry1.log`, `.scratch/retry2.log`, `.scratch/retry3.log`).
/// The sink's says arrive over as many drives as the script needs, so this
/// drains them up to `expected` — the recording's own count for the case — and
/// a parked start, the nine the pin refuses, must then leave [`VEHICLE_SILENCE`]
/// of nothing. A refused call pauses the script inside its `state_entry` for
/// `ChatSleep`'s 15 ms (`LSLSystemAPI.cs` 258-261, through `ScriptShoutError`
/// 269-272 and `LSLError` 277), so its shout is the first drive's whole note
/// and the three channel-0 lines come from the drive the scheduler runs when it
/// serves the wake; the pin's own harness pumps past that pause the same way
/// (`Set/Vehicle.cs`'s section runs "pumps to its says"). A start that ran to
/// its end has one drive and one note, as it always had.
fn run_case(
    frame: &TerrainFrame,
    part: Uuid,
    item: u128,
    source: &str,
    expected: usize,
    what: &str,
) -> VehicleRun {
    let item = RegionScriptItem {
        item_id: Uuid::from_u128(item),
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
    let (ran_state_entry, finished, sleep, answered, truncated) = match outcome {
        RegionScriptOutcome::Started {
            says,
            ran_state_entry,
            finished,
            sleep,
            says_truncated,
            ..
        } => (ran_state_entry, finished, sleep, says, says_truncated),
        other => panic!("the case did not start: {other:?}"),
    };
    let mut notes: Vec<HostSay> = Vec::new();
    while notes.len() < expected {
        let note = rx.recv_timeout(VEHICLE_WAIT).unwrap_or_else(|error| {
            panic!(
                "{what}: the run delivered {} of the {expected} says the pin recorded: {error}",
                notes.len()
            )
        });
        match note {
            ferroan_scripting::RegionNote::Says(more) => notes.extend(more),
            other => panic!("{what}: the sink got {other:?}"),
        }
    }
    if !finished
        && let Ok(ferroan_scripting::RegionNote::Says(more)) = rx.recv_timeout(VEHICLE_SILENCE)
    {
        panic!(
            "{what}: {} says arrived after the recording's {expected}: {:?}",
            more.len(),
            more.iter()
                .map(|say| String::from_utf8_lossy(&say.message).into_owned())
                .collect::<Vec<_>>()
        );
    }
    assert!(
        !truncated,
        "the start's says were cut at the cap, so the sink's are not the script's"
    );
    assert!(
        notes.starts_with(&answered),
        "the answer's says are not the sink's first: the answer said {:?}, the sink said {:?}",
        answered
            .iter()
            .map(|say| String::from_utf8_lossy(&say.message).into_owned())
            .collect::<Vec<_>>(),
        notes
            .iter()
            .map(|say| String::from_utf8_lossy(&say.message).into_owned())
            .collect::<Vec<_>>(),
    );
    let local = frame
        .objects
        .local_id_of_uuid(part)
        .unwrap_or_else(|| panic!("no live part carries {part}"));
    let store = frame.part_vehicle(local).unwrap().blocking_wait().unwrap();
    VehicleRun {
        ran_state_entry,
        finished,
        sleep,
        says: notes,
        store,
    }
}

/// Every forward the frame's vehicle handlers made, read on the frame thread
/// after the run.
fn vehicle_forwarded(frame: &TerrainFrame) -> Vec<(u32, VehicleForward)> {
    frame.vehicle_forwarded().unwrap().blocking_wait().unwrap()
}

/// Replay one section: every case on a part of its own, its source from the
/// script fixture, its says and its store against the recording.
fn replay_section(section: &RecordedSection, uuid: u128, flags: u32) {
    assert!(
        !section.cases.is_empty(),
        "the {} section holds no case",
        section.name
    );
    let sources = vehicle_sources();
    for (index, case) in section.cases.iter().enumerate() {
        let source = sources
            .get(&case.name)
            .unwrap_or_else(|| panic!("the script fixture holds no source for {}", case.name));
        let part_uuid = Uuid::from_u128(uuid);
        let item = VEHICLE_ITEM_BASE + index as u128;
        let frame = vehicle_groups(vec![vec![vehicle_part(part_uuid, flags, item)]]);
        let what = format!("{} case {}", section.name, case.name);
        let VehicleRun {
            ran_state_entry,
            finished,
            sleep,
            says: notes,
            store,
            ..
        } = run_case(&frame, part_uuid, item, source, case.says.len(), &what);
        // Every case runs to its end on one drive here, and the switch is off
        // for that reason and not because the pin ran it off.
        //
        // The pin ran it on. `SchedulerHarness`'s own `[InWorldz.Phlox]`
        // section carries `Enabled` alone (Pin10,
        // `Tests/InWorldz.Phlox.Tests/SchedulerHarness.cs` 73-78), so
        // `ChatThrottle` reads its default `true` at `PhloxEngine.cs` 304, and
        // `Set/Vehicle.cs`'s `VehicleHarness` adds only the `[Chat]` section its
        // `ChatModule` needs (425). Every case parked at the pin too:
        // `vehicle-scripts.lsl` ends each one with `llSay(0, "done")` and the
        // recording carries that line on every case (`said 0 646f6e65`), and
        // `llSay` leaves `ChatSleep`'s 15 ms under the switch
        // (`LSLSystemAPI.cs` 257-261 through `ScriptSleep` 248-249, the handler
        // parked by the run-state check after the tick at
        // `PhloxExecutionScheduler.cs` 1458 and its Sleeping arm at
        // 1492-1495). The pin's harness pumped past each pause to its says, and
        // so does this replay: `run_case` drains the sink to the recording's own
        // count over as many drives as the script needs.
        //
        // The switch is off in the replay because the recording carries no sleep
        // figure — only the says and the stored state, and those two are the
        // same on either side of the switch — and its subject is those two and
        // not the pause. An earlier draft of this test split the cases on the
        // recording's nine four-line DEBUG_CHANNEL shouts and read the split as
        // the refusal's park; that split held only while `llSay` carried no
        // pause of its own, and with a pause at every say it separates nothing.
        // The park is witnessed where it is produced instead, on the answer's
        // `sleep_ms` where no wall clock enters: the refusal pause test below,
        // `a_refusal_pauses_under_the_chat_throttle_and_not_otherwise`, and the
        // two refusal tests beside it, each on an ini that names the key at
        // `true`; and `frame/tests/sleeps_run.rs`'s `say` pair, which drives the
        // recorded script with the switch on and off against `sleeps.txt`.
        assert!(ran_state_entry, "{what}: state_entry did not run");
        assert!(finished, "{what}: the region start did not finish");
        // The control half of the same pause, on the recording's own cases: with
        // the switch off no case leaves a sleep at all, which is what
        // `sleeps::chat_sleep(false)` states and the mirror of the 15 the three
        // throttled runs below measure on the answer's `sleep_ms`. The recording
        // carries no figure of its own for any of this, and the number read here
        // is the engine's remaining sleep at the end of the drive
        // (`executor.cpp` 10654-10656, `Script::getSleep`) and not the
        // handler's, so it reads zero rather than a count of milliseconds.
        assert_eq!(
            sleep, 0.0,
            "{what}: the start left {sleep} s of sleep on a case the switch off should leave \
             none on"
        );
        // The sink's says are the whole of what the script said, which is what
        // the recording holds; the answer's are the first drive's alone and the
        // prefix check inside `run_case` ties the two together.
        assert_says(&what, &notes, &case.says);
        assert_store(
            &section.name,
            &case.name,
            &case.store,
            store.flatten().as_ref(),
        );
        // Every case's part is placed, physical or not, and a placed root
        // forwards: the pin's gate is the actor's presence and not the physics
        // flag (`SceneObjectPart.cs` 2350-2360 and 5158-5165, and
        // `JoltPrim.VehicleType`'s `EnsureVehicle` with no flag test), and
        // Ferroan places a non-physical part on the pin's own admission
        // condition with `place_prim`'s static layer. Every case opens with a
        // type call the handler accepts, so no section's list is empty. What
        // the list carries beyond that is the exact-forward test's, and the
        // recording cannot show either half: the pin's harness makes no actor.
        // The distinction this used to draw — a nonphysical root forwarding
        // nothing — was Ferroan's own gate and not the pin's, and the exact
        // forward test below is what turns the gate red when it comes back.
        let forwarded = vehicle_forwarded(&frame);
        assert!(
            !forwarded.is_empty(),
            "{what}: a placed root forwarded nothing to the worker"
        );
    }
}

#[test]
fn the_root_section_matches_the_phlox_recording() {
    let (sections, _listed) = vehicle_recording();
    let section = sections
        .iter()
        .find(|section| section.name == "root")
        .expect("the recording holds no root section");
    replay_section(section, VEHICLE_ROOT_UUID, 0);
}

#[test]
fn the_physical_section_matches_the_phlox_recording() {
    let (sections, _listed) = vehicle_recording();
    let section = sections
        .iter()
        .find(|section| section.name == "physical")
        .expect("the recording holds no physical section");
    // The store is all the pin leaves on a physical part too: no body of the
    // row consults a physics flag, and the harness makes no actor. What the
    // section carries that the root's does not is the forward, which
    // `the_forward_reaches_a_worker_for_a_placed_root_whether_or_not_it_is_physical`
    // checks directly on a physical root and a plain one alike, and the
    // recording cannot show.
    replay_section(section, VEHICLE_PHYSICAL_UUID, crate::prim_flags::PHYSICS);
}

#[test]
fn the_linkset_section_matches_the_phlox_recording() {
    let (sections, _listed) = vehicle_recording();
    let section = sections
        .iter()
        .find(|section| section.name == "linkset")
        .expect("the recording holds no linkset section");
    assert!(
        !section.cases.is_empty(),
        "the linkset section holds no case"
    );
    let sources = vehicle_sources();
    for (index, case) in section.cases.iter().enumerate() {
        let source = sources
            .get(&case.name)
            .unwrap_or_else(|| panic!("the script fixture holds no source for {}", case.name));
        // What the recording says about the child, tied before the run: the
        // pin's bodies reach the root's record and never the part the script
        // runs on, so the child holds no store of its own.
        assert_eq!(
            case.child_store,
            Some(false),
            "linkset case {}: the pin recorded the child holding {}",
            case.name,
            match case.child_store {
                Some(true) => "a store",
                Some(false) => "no store",
                None => "nothing",
            }
        );

        let child = Uuid::from_u128(VEHICLE_LINK_CHILD_UUID);
        let root = Uuid::from_u128(VEHICLE_LINK_ROOT_UUID);
        let item = VEHICLE_ITEM_BASE + index as u128;
        let mut root_part = vehicle_part(root, 0, 0);
        root_part.link_num = 1;
        let mut child_part = vehicle_part(child, 0, item);
        child_part.link_num = 2;
        let frame = vehicle_groups(vec![vec![root_part, child_part]]);
        let what = format!("linkset case {}", case.name);
        // Both of the linkset section's cases run to their end on one drive, as
        // every case in all three sections does here: this file's replays run
        // `ChatThrottle` off, so no say and no refusal parks the handler that
        // spoke it. `replay_section`'s own comment names the pin's stance and
        // why this one differs.
        let VehicleRun {
            ran_state_entry,
            finished,
            says: notes,
            ..
        } = run_case(&frame, child, item, source, case.says.len(), &what);
        assert!(ran_state_entry, "{what}: state_entry did not run");
        assert!(finished, "{what}: the region start did not finish");
        assert_says(&what, &notes, &case.says);

        // The child's own store, read back: the pin's `child-store none`.
        let child_local = frame
            .objects
            .local_id_of_uuid(child)
            .expect("the frame holds the child");
        let child_store = frame
            .part_vehicle(child_local)
            .unwrap()
            .blocking_wait()
            .unwrap();
        assert!(
            child_store.flatten().is_none(),
            "{what}: Ferroan left a store on the child, the pin recorded none"
        );
        // The root's store, the one the calls wrote.
        let root_local = frame
            .objects
            .local_id_of_uuid(root)
            .expect("the frame holds the root");
        let root_store = frame
            .part_vehicle(root_local)
            .unwrap()
            .blocking_wait()
            .unwrap();
        assert_store(
            "linkset",
            &case.name,
            &case.store,
            root_store.flatten().as_ref(),
        );
        let forwarded = vehicle_forwarded(&frame);
        assert!(
            !forwarded.is_empty(),
            "{what}: a placed root forwarded nothing to the worker"
        );
        // The pin's bodies call `m_host.ParentGroup.RootPart`, so a child's
        // script hands the worker the ROOT's local id and not the child's, and
        // the physics flag is not the gate on either side.
        assert!(
            forwarded.iter().all(|(root, _)| *root == root_local),
            "{what}: the worker was handed {forwarded:?}, not the root's {root_local}"
        );
    }
}

// ── The forward to the worker, which no recording can carry ───────────────────

/// One scene call on the frame's request channel — the bridge's own shape
/// (`FrameBridge::deliver`) — and the answer the frame's loop gave, for an
/// owner in either shape the pin's null host turns on.
fn vehicle_call_owner(
    frame: &TerrainFrame,
    owner: ferroan_scripting::SceneOwner,
    func: i32,
    args: ferroan_scripting::SceneArgs,
) -> SceneAnswer {
    let call = SceneCall {
        func,
        owner,
        session: ferroan_scripting::SessionId::Item(Uuid::nil()),
        item: None,
        args,
    };
    let (tx, rx) = mpsc::channel();
    frame
        .request(Request::ScriptScene { call, reply: tx })
        .expect("the frame is running");
    rx.recv_timeout(VEHICLE_WAIT).expect("the frame answered")
}

/// The same call on a part's own local id, the shape a rezzed script's bridge
/// posts (`SceneObjectPartInventory.cs` 557-558).
fn vehicle_call(
    frame: &TerrainFrame,
    local: u32,
    func: i32,
    args: ferroan_scripting::SceneArgs,
) -> SceneAnswer {
    vehicle_call_owner(
        frame,
        ferroan_scripting::SceneOwner::Local(local as u64),
        func,
        args,
    )
}

fn vehicle_args(
    ints: Vec<i32>,
    floats: Vec<f32>,
    vectors: Vec<[f32; 3]>,
    rotations: Vec<[f32; 4]>,
) -> ferroan_scripting::SceneArgs {
    ferroan_scripting::SceneArgs {
        ints,
        floats,
        vectors,
        rotations,
        ..Default::default()
    }
}

/// The six calls a placed root forwards, whether or not it is physical, each in
/// the shape the pin hands `PhysActor` (SceneObjectPart.cs 3880-3884,
/// 3917-3921, 3929-3933, 3942-3946 and 3955-3959): the code and the value the
/// script sent, for the type, the float, the vector, the rotation and the two
/// flag arms. The store those calls write is the recording's business and the
/// sections above carry it; this is the wiring they cannot show, because the
/// pin's harness makes no actor and so records no forward of its own.
///
/// The physics flag is not the gate, and the two frames are what says so. The
/// pin's gate is `_parentID == 0 && PhysActor != null`, and a non-physical part
/// has an actor: `ApplyPhysics` admits one on
/// `(!isPhantom || isPhysical || _VolumeDetectActive) && !IsAttachmentCheckFull()
/// && Shape.PathCurve != Flexible` (2350-2360) and hands the flag to
/// `AddPrimShape` as the body's own `isPhysical` (5039-5060), and
/// `RemoveFromPhysics`'s remark says the quiet part out loud — "This isn't the
/// same as turning off physical, since even without being physical the prim has
/// a physics representation for collision detection" (5158-5165). Ferroan
/// places that part on the pin's own condition (`actor_clamps_scale`,
/// `crates/ferroan-scene/src/stored_scene.rs` 322-342) and with `place_prim`'s
/// static layer, so the plain root on the second frame forwards the same six as
/// the physical one on the first. The two roots are two frames and not two
/// parts of one group, so the rule under test is the group's own.
///
/// What the worker makes of a forward is a second claim, and it is measured
/// where the worker is reachable: the test after this one.
#[test]
fn the_forward_reaches_a_worker_for_a_placed_root_whether_or_not_it_is_physical() {
    // Two frames, one physical root and one plain, so the rule under test is
    // the group's own and not a second part's inside one group.
    let physical = Uuid::from_u128(VEHICLE_PHYSICAL_UUID);
    let plain = Uuid::from_u128(VEHICLE_ROOT_UUID);
    let frame = vehicle_groups(vec![vec![vehicle_part(
        physical,
        crate::prim_flags::PHYSICS,
        0,
    )]]);
    let quiet = vehicle_groups(vec![vec![vehicle_part(plain, 0, 0)]]);
    let physical_local = frame
        .objects
        .local_id_of_uuid(physical)
        .expect("the physical root");
    let plain_local = quiet
        .objects
        .local_id_of_uuid(plain)
        .expect("the plain root");

    // Each entry: the call, its four argument lists, and the forward the pin
    // hands `PhysActor` for it. The first is the type, which makes the store
    // the four parameter calls need.
    //
    // The float and the vector carry their argument through untouched on both
    // sides: the pin's `SetVehicleFloatParam` and `SetVehicleVectorParam` process
    // the value into the store and hand the *same* `value` to `PhysActor`
    // (`SceneObjectPart.cs` 3930 and 3934, 3943 and 3947), so there is no clamp
    // or cap on the hand-off for a figure to move under, and expecting a clamped
    // one here would ask for a rule the pin does not have. The store's clamped
    // figure is what the read-back below reaches, and that read is the flags
    // word. The rotation is the other story, and its entry says why.
    let calls = [
        (
            ferroan_scripting::scene_ids::SCENE_SET_VEHICLE_FLOAT_PARAM,
            vec![24],
            vec![1.25],
            Vec::new(),
            Vec::new(),
            VehicleForward::Float(24, 1.25),
        ),
        (
            ferroan_scripting::scene_ids::SCENE_SET_VEHICLE_VECTOR_PARAM,
            vec![18],
            Vec::new(),
            vec![[1.0, 2.0, 3.0]],
            Vec::new(),
            VehicleForward::Vector(18, [1.0, 2.0, 3.0]),
        ),
        (
            ferroan_scripting::scene_ids::SCENE_SET_VEHICLE_ROTATION_PARAM,
            vec![44],
            Vec::new(),
            Vec::new(),
            // Not the identity. `normalized_rot` maps the identity to itself, so
            // an identity argument reads the same whether the handler forwards
            // the argument or the normalized one, and this test is the only one
            // in the tree that compares a whole forward list. The pin normalizes
            // before the hand-off: `LSLSystemAPI.cs` 2613 calls
            // `SetVehicleRotationParam(param, NormalizedRot(rot))`, and
            // `NormalizedRot` at 2028-2032 divides by the length, answering the
            // identity for a length under `1e-6` or a NaN one. Length 2 halves
            // every component exactly in `f32`, so the expected figure below is
            // the pin's arithmetic and not a restatement of the handler's.
            vec![[0.0, 0.0, 2.0, 0.0]],
            VehicleForward::Rotation(44, [0.0, 0.0, 1.0, 0.0]),
        ),
        (
            ferroan_scripting::scene_ids::SCENE_SET_VEHICLE_FLAGS,
            vec![97],
            Vec::new(),
            Vec::new(),
            Vec::new(),
            VehicleForward::Flags(97, false),
        ),
        (
            ferroan_scripting::scene_ids::SCENE_REMOVE_VEHICLE_FLAGS,
            vec![1],
            Vec::new(),
            Vec::new(),
            Vec::new(),
            VehicleForward::Flags(1, true),
        ),
    ];
    let mut want = Vec::new();
    for (target, local) in [(&frame, physical_local), (&quiet, plain_local)] {
        want.clear();
        // A type makes the store the four parameter calls need, on both roots.
        let answer = vehicle_call(
            target,
            local,
            ferroan_scripting::scene_ids::SCENE_SET_VEHICLE_TYPE,
            vehicle_args(vec![2], Vec::new(), Vec::new(), Vec::new()),
        );
        assert_eq!(
            answer,
            SceneAnswer::Value(SceneValue::Void),
            "llSetVehicleType on {local} did not answer the pin's void"
        );
        want.push((local, VehicleForward::Type(2)));
        for (func, ints, floats, vectors, rotations, forward) in &calls {
            let answer = vehicle_call(
                target,
                local,
                *func,
                vehicle_args(
                    ints.clone(),
                    floats.clone(),
                    vectors.clone(),
                    rotations.clone(),
                ),
            );
            assert_eq!(
                answer,
                SceneAnswer::Value(SceneValue::Void),
                "the call {func} on {local} did not answer the pin's void"
            );
            want.push((local, *forward));
        }
        assert_eq!(
            vehicle_forwarded(target),
            want,
            "the forwards on {local} are not the calls the pin hands PhysActor"
        );
    }
    let before_read = vehicle_forwarded(&frame).len();

    // The read answers the word the two flag calls left and forwards nothing: a
    // read is not a command. The expected figure is the pin's arithmetic and
    // not the store this test just wrote, so a read that answered another field
    // of the same record fails here too. A car's row ORs NO_DEFLECTION_UP (1),
    // LIMIT_ROLL_ONLY (2), HOVER_UP_ONLY (32) and LIMIT_MOTOR_UP (64) onto the
    // none row's 0 for 99 (`VehicleFlag`, `VehicleConstants.cs` 165-172, and
    // the recording's car cases carry the same word); `llSetVehicleFlags(97)`
    // ORs 64|32|1 into it and changes nothing; and `llRemoveVehicleFlags(1)`
    // clears bit 0 for 98 (`SOPVehicle.ProcessVehicleFlags`, 340-350).
    let answer = vehicle_call(
        &frame,
        physical_local,
        ferroan_scripting::scene_ids::SCENE_GET_VEHICLE_FLAGS,
        vehicle_args(Vec::new(), Vec::new(), Vec::new(), Vec::new()),
    );
    assert_eq!(
        answer,
        SceneAnswer::Value(SceneValue::Int(98)),
        "llGetVehicleFlags did not read back the word the two flag calls left"
    );
    assert_eq!(
        vehicle_forwarded(&frame).len(),
        before_read,
        "a read forwarded to the worker"
    );
}

/// The two halves of the review's second FIX, on the worker itself rather than
/// on the record of what the frame sent: the frame's own request path, a real
/// `Physics` and the real re-place a physics toggle makes.
///
/// The test above proves `forward_vehicle` sends the six on a placed root
/// whether or not it is physical, and the record it reads is the frame's own
/// (`vehicle_forwarded`), so it cannot show what the worker makes of a forward.
/// Here the worker is the one the frame's loop holds, and the observation is
/// its `vehiclestatus` (`JoltScene.VehicleStatus`, 854-866): a local with no
/// controller reads `None`, and a local with one reads its drive and its step
/// attachment.
///
/// The pin's order, on a part that is **not** physical:
///
/// * `llSetVehicleType(2)` reaches the actor, because the gate is
///   `_parentID == 0 && PhysActor != null` (`SceneObjectPart.cs` 3880-3884) and
///   a non-physical part has an actor (`ApplyPhysics` 2350-2360; the remark at
///   5158-5165 says the quiet part out loud). `JoltPrim.VehicleType`'s setter
///   calls `EnsureVehicle` with no flag test at all (`JoltPrim.cs` 2588-2614 at
///   Pin10), so the controller is built on the part's static body.
/// * The owner then turns physics on through the flag path, which is a
///   **re-place** and not a new actor: `DoPhysicsPropertyUpdate` sets
///   `IsPhysical` on the actor that is already there
///   (`SceneObjectPart.cs` 2494-2541), `JoltPrim.IsPhysical` recreates the body
///   and leaves `_vehicle` in place (`JoltPrim.cs` 1368-1399 and 1412-1436), and
///   `CreateBodyInternal` re-asserts the vehicle's own body parameters on the
///   fresh one (645-648).
/// * Nothing calls `SOPVehicle.SetVehicle` on that path. `AddToPhysics` does,
///   when an actor is *created* (`SceneObjectPart.cs` 5091-5094), and a toggle
///   creates none (`SOPVehicle.cs` 592-597 is the setter it would have reached).
///
/// So the controller and every figure the script put in it have to be the same
/// controller afterwards, and the scene store answering `llGetVehicleFlags` is
/// not a substitute for it: the store is on the frame thread and the drive is on
/// the worker's. Before the FIX this test goes red twice — the call registered
/// nothing at all, because the frame's own gate turned it away, and a
/// registration made by hand would have been dropped with the static body by
/// `remove_prim`.
///
/// The body's mass is the witness that the toggle really did replace it: a
/// static body has none, and the dynamic one the flag makes carries the part's
/// density (`blank_part`'s 1000). The shape and the pose are the same either
/// way, which is what makes this the re-place and not a re-cook —
/// `shape_only` (`crates/ferroan-scene/src/frame.rs` 9361-9374) compares every
/// field but the shape, and the flag change moves `dynamics`.
#[test]
fn a_script_vehicle_on_a_nonphysical_root_reaches_the_worker_and_survives_the_toggle() {
    let config =
        ferroan_config::Config::parse("[Startup]\nphysics = Jolt\n[Jolt]\nPhysicsStepRate = 0\n\n\n[InWorldz.Phlox]\nChatThrottle = false\n")
            .unwrap();
    // The recording's heartbeat, 1/11 s, not the frame's 0.0909.
    let physics = Physics::start(&config, 1.0 / 11.0).unwrap();
    let cells = REGION_SIZE[0] as usize * REGION_SIZE[1] as usize;
    physics.set_scene_terrain(&vec![25.0; cells]).unwrap();

    // A plain box root and nothing else: `blank_part` carries no flags, so
    // `actor_clamps_scale`'s `!phantom` half admits it and the worker places it
    // on the static layer (`place_prim`, native.rs 4175-4183). High enough that
    // one heartbeat leaves it airborne, as the Q138 test's group is.
    let owner = Uuid::from_u128(0x4720_0201);
    let group = named_group(0x4720_0202, "Q472 worker root", owner, [64.5, 96.5, 120.0]);
    let mut scene = object_scene(
        vec![group],
        crate::culling::CullSettings {
            enabled: false,
            interval_ms: 5000.0,
            distance: 32.0,
            region_x: 256,
            region_y: 256,
            viewer_cache: true,
        },
    );
    sync_prim_bodies(&physics, &mut scene, true);
    let root = scene.objects.physics_roots()[0];
    assert_eq!(
        physics_flag(&scene, root),
        0,
        "the root starts not physical, which is the whole point of the test"
    );
    let placed = physics
        .scene_prim_state(root)
        .expect("the worker answers")
        .expect("a placed root has an actor");
    assert!(
        placed.body,
        "the non-physical root is placed on the static layer"
    );
    assert_eq!(
        placed.body_mass, 0.0,
        "a static body has no mass: {placed:?}"
    );

    // The script's type call, in the shape the bridge posts: a local owner, the
    // item's session, and the frame's worker. `TYPE_CAR` is 2.
    let call = SceneCall {
        func: ferroan_scripting::scene_ids::SCENE_SET_VEHICLE_TYPE,
        owner: ferroan_scripting::SceneOwner::Local(root as u64),
        session: ferroan_scripting::SessionId::Item(Uuid::nil()),
        item: None,
        args: vehicle_args(vec![2], Vec::new(), Vec::new(), Vec::new()),
    };
    assert_eq!(
        scene.scene_call(&call, None, Some(&physics)),
        SceneAnswer::Value(SceneValue::Void),
        "llSetVehicleType on a non-physical root did not answer the pin's void"
    );
    let before = physics
        .scene_vehicle_status(root)
        .expect("the worker answers")
        .unwrap_or_else(|| {
            panic!(
                "llSetVehicleType(2) on a placed non-physical root registered no \
                 controller on the worker"
            )
        });
    assert_eq!(
        before.drive.branch,
        ferroan_physics::VehicleBranch::Skip,
        "a vehicle on a static body is skipped by the drive, as the pin's own \
         physical-flag guard skips it: {before:?}"
    );

    // The owner turns physics on through the real flag path, and the frame
    // carries it to the worker the way its loop does.
    let effect = scene.objects.apply_flag_edit(&crate::PrimFlagEdit::Flags {
        local_id: root,
        use_physics: true,
        temporary: false,
        phantom: false,
        extra: None,
    });
    // `FlagEffect.physics` is "valid extra physics, queue properties for the
    // requester" and so stays false with `extra: None`; `stored` is
    // `HasGroupChanged`, and the flag bit is what moves it.
    assert!(effect.stored, "the toggle is stored: {effect:?}");
    assert_eq!(physics_flag(&scene, root), 1, "the flag is on");
    sync_prim_bodies(&physics, &mut scene, false);
    physics.heartbeat(1.0 / 11.0).unwrap();

    let swapped = physics
        .scene_prim_state(root)
        .expect("the worker answers")
        .expect("the root still has an actor");
    assert!(
        swapped.body_mass > 0.0,
        "the toggle did not replace the static body with a dynamic one: {swapped:?}"
    );
    let after = physics
        .scene_vehicle_status(root)
        .expect("the worker answers")
        .unwrap_or_else(|| {
            panic!(
                "the controller did not survive the re-place the physics toggle \
                 makes; nothing calls SOPVehicle.SetVehicle on that path"
            )
        });
    assert!(
        after.attached,
        "the controller survived but the drive did not attach its step provider \
         to the new body: {after:?}"
    );
    assert_ne!(
        after.drive.branch,
        ferroan_physics::VehicleBranch::Skip,
        "the physical-flag guard now passes, so the drive steps it: {after:?}"
    );
}

/// The none type reaches the worker, which is the pin's rule and the reason
/// this row's two citations of `SetVehicleType` are one block read two ways
/// rather than a conflict: 3876 nulls `m_vehicleParams`, and the branch at
/// 3878-3886 carries its own hand-off at 3880-3884 —
/// `PhysActor.VehicleType = (int)Vehicle.TYPE_NONE` and
/// `StopTargetsForVehicleType` — gated on `_parentID == 0 && PhysActor != null`,
/// before it returns at 3885.
///
/// The replay drives the none code and cannot measure it. Every one of the
/// eighty-five scripts in `fixtures/script-oracle/vehicle-scripts.lsl` opens
/// with `llSetVehicleType(0);`, so the physical section's part — a root with
/// physics — takes the none code eight times, and the replay asks only that the
/// section's forward list is not empty, because the recording carries no worker
/// forward and so holds no expectation for which code went. The forward test
/// sends code 2 and asserts the exact list, and the discard test's frame has no
/// physics. This is the test that says which code the none branch hands the
/// worker: `Type(0)` must arrive and the part must store nothing. A handler
/// that returned before `forward_vehicle` on the none code — the divergence the
/// self-review's first remedy would have introduced — goes red here and nowhere
/// else in the module, which is what mutation `M2` measures.
#[test]
fn a_none_type_reaches_the_worker_and_stores_nothing() {
    let physical = Uuid::from_u128(VEHICLE_PHYSICAL_UUID);
    let frame = vehicle_groups(vec![vec![vehicle_part(
        physical,
        crate::prim_flags::PHYSICS,
        0,
    )]]);
    let local = frame
        .objects
        .local_id_of_uuid(physical)
        .expect("the physical root");
    let car = crate::vehicle::TYPE_CAR;
    let none = crate::vehicle::TYPE_NONE;

    // A car first, so the none call nulls a store that exists and this is not
    // green on a part that never held one.
    let answer = vehicle_call(
        &frame,
        local,
        ferroan_scripting::scene_ids::SCENE_SET_VEHICLE_TYPE,
        vehicle_args(vec![car], Vec::new(), Vec::new(), Vec::new()),
    );
    assert_eq!(
        answer,
        SceneAnswer::Value(SceneValue::Void),
        "llSetVehicleType(TYPE_CAR) on a physical root did not answer the pin's void"
    );
    assert_eq!(
        vehicle_forwarded(&frame),
        vec![(local, VehicleForward::Type(car))],
        "the car's type call did not reach the worker"
    );
    assert!(
        frame
            .part_vehicle(local)
            .unwrap()
            .blocking_wait()
            .unwrap()
            .flatten()
            .is_some(),
        "the car left no store for the none call to null"
    );

    // Then the none type: the store goes, and the actor still takes the code.
    let answer = vehicle_call(
        &frame,
        local,
        ferroan_scripting::scene_ids::SCENE_SET_VEHICLE_TYPE,
        vehicle_args(vec![none], Vec::new(), Vec::new(), Vec::new()),
    );
    assert_eq!(
        answer,
        SceneAnswer::Value(SceneValue::Void),
        "llSetVehicleType(TYPE_NONE) on a physical root did not answer the pin's void"
    );
    assert_eq!(
        vehicle_forwarded(&frame),
        vec![
            (local, VehicleForward::Type(2)),
            (local, VehicleForward::Type(none))
        ],
        "a TYPE_NONE call did not hand the worker the pin's VehicleType = TYPE_NONE (3880-3884)"
    );
    assert!(
        frame
            .part_vehicle(local)
            .unwrap()
            .blocking_wait()
            .unwrap()
            .flatten()
            .is_none(),
        "a TYPE_NONE call left a store where the pin nulls m_vehicleParams (3876)"
    );
}

/// A part that is not a vehicle refuses the four parameter calls and stores
/// nothing, and `TYPE_NONE` nulls the store a car left: the pin's null-store
/// rule (SceneObjectPart.cs 3914-3915, 3927-3928, 3940-3941, 3953-3954 and
/// SOPVehicle.cs 90-94), on the call itself rather than through a script, so a
/// wrong gate fails here with the call that made it.
#[test]
fn a_part_that_is_not_a_vehicle_stores_nothing() {
    let plain = Uuid::from_u128(VEHICLE_ROOT_UUID);
    let frame = vehicle_groups(vec![vec![vehicle_part(plain, 0, 0)]]);
    let local = frame.objects.local_id_of_uuid(plain).expect("the root");

    let refusals = [
        (
            ferroan_scripting::scene_ids::SCENE_SET_VEHICLE_FLOAT_PARAM,
            vehicle_args(vec![24], vec![1.25], Vec::new(), Vec::new()),
        ),
        (
            ferroan_scripting::scene_ids::SCENE_SET_VEHICLE_VECTOR_PARAM,
            vehicle_args(vec![18], Vec::new(), vec![[1.0, 2.0, 3.0]], Vec::new()),
        ),
        (
            ferroan_scripting::scene_ids::SCENE_SET_VEHICLE_ROTATION_PARAM,
            vehicle_args(vec![44], Vec::new(), Vec::new(), vec![[0.0, 0.0, 0.0, 1.0]]),
        ),
        (
            ferroan_scripting::scene_ids::SCENE_SET_VEHICLE_FLAGS,
            vehicle_args(vec![97], Vec::new(), Vec::new(), Vec::new()),
        ),
    ];
    for (func, args) in refusals {
        let answer = vehicle_call(&frame, local, func, args);
        assert_eq!(
            answer,
            SceneAnswer::Value(SceneValue::Void),
            "the call {func} on a part with no store did not answer the pin's void"
        );
    }
    assert!(
        frame
            .part_vehicle(local)
            .unwrap()
            .blocking_wait()
            .unwrap()
            .flatten()
            .is_none(),
        "a call a part that is not a vehicle refuses left a store on it"
    );
    assert!(
        vehicle_forwarded(&frame).is_empty(),
        "a refused call forwarded to the worker"
    );

    // `TYPE_NONE` nulls the store a car left.
    for code in [2, 0] {
        let answer = vehicle_call(
            &frame,
            local,
            ferroan_scripting::scene_ids::SCENE_SET_VEHICLE_TYPE,
            vehicle_args(vec![code], Vec::new(), Vec::new(), Vec::new()),
        );
        assert_eq!(answer, SceneAnswer::Value(SceneValue::Void));
        let store = frame
            .part_vehicle(local)
            .unwrap()
            .blocking_wait()
            .unwrap()
            .flatten();
        if code == 2 {
            assert!(store.is_some(), "llSetVehicleType(2) left no store");
        } else {
            assert!(
                store.is_none(),
                "llSetVehicleType(0) did not null the store"
            );
        }
    }
}

/// A type change over a store that is already there discards it, and the new
/// record is the type's own row over the none row and not the old record with
/// the new row run over it. The pin's `SetVehicleType` nulls `m_vehicleParams`
/// on every path before it builds anything (`SceneObjectPart.cs` 3874-3888:
/// 3876 nulls it, 3878-3886 returns for `TYPE_NONE` with the store still null,
/// and 3887-3888 is `new SOPVehicle()` — whose constructor runs the none row,
/// `SOPVehicle.cs` 90-94 — and then the new type's row), so a script's earlier
/// writes are gone and not carried into the new type.
///
/// No case of the recording reaches that: each opens with `llSetVehicleType(0)`
/// on a part that holds nothing yet and then makes one type, so the pin is
/// never asked to change type over a store, and `vehicle.rs`'s own
/// `a_type_change_clears_what_the_previous_type_held` calls `process_type_change`
/// directly rather than this handler. The plausible wrong implementation — take
/// the part's record and run the new type's row over it, the shape every other
/// `Process*` arm in the pin has — passes every test the row held when this was
/// written, all thirteen of them and the first draft of this one too, which
/// measured a car and a boat. What makes a pair of types measure it is narrow,
/// and the test below says which: the second type's row and `process_type_change`'s
/// common head together have to leave out a field the first type's row names. A
/// car and a boat do not — the boat's row names everything the car's does apart
/// from the two disable-motor fields, which the head resets — while the sled's
/// row names neither vertical-attraction field, the same gap the none-row
/// finding in [docs/found/Q472.md](../../../../../docs/found/Q472.md) records.
///
/// The whole-record expectation is the pin's own and not the code's. The
/// recording's root section carries the `type-sled` case — `llSetVehicleType(0)`
/// on a part that holds nothing yet, then `llSetVehicleType(1)` — and the
/// null-then-build path above makes the state that case recorded the state a
/// type change over a store must leave, so the comparison below reads the
/// sled's forty-three tokens off that recorded line. The first draft took the
/// expectation from `crate::vehicle::fresh(TYPE_SLED)`, the implementation the
/// handler itself calls: a `fresh` wrong together with the handler stayed green
/// against it, and an expectation has to come from the reference, a fixture or
/// a capture and not from the code under test.
///
/// This drives the calls on the frame's request channel, so the handler is what
/// is measured and not the port beside it.
#[test]
fn a_type_change_over_a_store_discards_it() {
    let plain = Uuid::from_u128(VEHICLE_ROOT_UUID);
    let frame = vehicle_groups(vec![vec![vehicle_part(plain, 0, 0)]]);
    let local = frame.objects.local_id_of_uuid(plain).expect("the root");
    let store = || {
        frame
            .part_vehicle(local)
            .unwrap()
            .blocking_wait()
            .unwrap()
            .flatten()
    };
    let set_type = |code: i32| {
        let answer = vehicle_call(
            &frame,
            local,
            ferroan_scripting::scene_ids::SCENE_SET_VEHICLE_TYPE,
            vehicle_args(vec![code], Vec::new(), Vec::new(), Vec::new()),
        );
        assert_eq!(
            answer,
            SceneAnswer::Value(SceneValue::Void),
            "llSetVehicleType({code}) did not answer the pin's void"
        );
    };

    // The pair that measures the discard is a car and then a sled, and the
    // field is the vertical attraction the sled's row does not name. The car's
    // row sets both of them (1.0 and 10.0), the script writes the efficiency,
    // and neither `process_type_change`'s common head nor the sled's row touches
    // either, so a fresh sled carries the none row's 0.0 and 1000.0 while a
    // reused store carries the car's and the script's. A car and a boat would
    // not have measured it: the boat's row names every field the car's does
    // apart from the two disable-motor ones, and the head resets those, so the
    // two implementations agree on all forty-three tokens there. This is the
    // same pair and the same two fields the none-row finding in
    // [docs/found/Q472.md](../../../../../docs/found/Q472.md) names, reached
    // here through the handler and not through the port.
    set_type(crate::vehicle::TYPE_CAR);
    let answer = vehicle_call(
        &frame,
        local,
        ferroan_scripting::scene_ids::SCENE_SET_VEHICLE_FLOAT_PARAM,
        vehicle_args(vec![36], vec![0.3], Vec::new(), Vec::new()),
    );
    assert_eq!(
        answer,
        SceneAnswer::Value(SceneValue::Void),
        "llSetVehicleFloatParam(36, 0.3) did not answer the pin's void"
    );
    let car = store().expect("llSetVehicleType(2) left no store");
    assert_eq!(
        (
            car.vertical_attraction_efficiency,
            car.vertical_attraction_timescale
        ),
        (0.3, 10.0),
        "the car's row and the script's write did not land together"
    );

    set_type(crate::vehicle::TYPE_SLED);
    let sled = store().expect("llSetVehicleType(1) left no store");
    assert_ne!(
        vehicle_tokens(&car),
        vehicle_tokens(&sled),
        "the car and the sled records are identical, so no comparison below \
         could detect a reused store"
    );
    assert_eq!(
        (
            sled.vertical_attraction_efficiency,
            sled.vertical_attraction_timescale
        ),
        (0.0, 1000.0),
        "the sled's vertical attraction is not the none row's: the car's {} \
         and {} survived the type change, so the handler ran the sled's row \
         over the store instead of building a fresh one",
        car.vertical_attraction_efficiency,
        car.vertical_attraction_timescale
    );
    // The whole record against the pin's own `type-sled` line, through the
    // field-naming comparison the recording sections use. The pin nulls the
    // store before it builds anything (`SceneObjectPart.cs` 3876), so the
    // state the recorded case left — `llSetVehicleType(0)` on a part holding
    // nothing, then `llSetVehicleType(1)`, the none row and the sled's row over
    // a fresh record — is the state a type change over a car's store must
    // leave, and that line is the expectation. It is not
    // `crate::vehicle::fresh(TYPE_SLED)`, which is the implementation the
    // handler itself calls and would keep a `fresh` wrong together with the
    // handler green.
    let (sections, _listed) = vehicle_recording();
    let recorded = sections
        .iter()
        .find(|section| section.name == "root")
        .and_then(|section| section.cases.iter().find(|case| case.name == "type-sled"))
        .and_then(|case| case.store.clone())
        .expect("the recording's root section holds no type-sled store");
    assert_store("root", "type-sled", &Some(recorded), Some(&sled));
    // The three calls this test made, in order, are what the worker was handed:
    // a placed root forwards whether or not it is physical, and this solo was
    // placed by the frame's startup sync. The list is exact, so a handler that
    // forwarded another code, or dropped one, goes red here as well as in the
    // forward test.
    assert_eq!(
        vehicle_forwarded(&frame),
        vec![
            (local, VehicleForward::Type(crate::vehicle::TYPE_CAR)),
            (local, VehicleForward::Float(36, 0.3)),
            (local, VehicleForward::Type(crate::vehicle::TYPE_SLED)),
        ],
        "the forwards are not the calls this test made on a nonphysical root"
    );
}

/// A type the validity gate refuses is shouted on DEBUG_CHANNEL and leaves no
/// store, and the shout is the pin's `LSLError` text (LSLSystemAPI.cs 277):
/// `Script error: LSL Runtime Error: ...`. The recording's root section carries
/// the same rule through a script; this is the call's own shape, so a changed
/// message fails on the text and not only on a count. The text compared below is
/// the recording's own bytes for `type-invalid-six`, read at run time by
/// [`vehicle_recorded_shout`] the way the four guarding calls' refusals are, and
/// not a literal restated from the handler: a hand-copied sentence moves with
/// the sentence it copied, which is how the four siblings came to be tied to the
/// fixture in the first place.
#[test]
fn an_invalid_type_is_shouted_and_stores_nothing() {
    let plain = Uuid::from_u128(VEHICLE_ROOT_UUID);
    let frame = vehicle_groups_with_ini(
        VEHICLE_INI_THROTTLED,
        vec![vec![vehicle_part(plain, 0, 0)]],
    );
    let local = frame.objects.local_id_of_uuid(plain).expect("the root");
    let answer = vehicle_call(
        &frame,
        local,
        ferroan_scripting::scene_ids::SCENE_SET_VEHICLE_TYPE,
        vehicle_args(vec![6], Vec::new(), Vec::new(), Vec::new()),
    );
    let recorded = vehicle_recorded_shout("type-invalid-six");
    match answer {
        SceneAnswer::ValueDelayed {
            value,
            sleep_ms,
            shout,
        } => {
            assert_eq!(value, SceneValue::Void);
            // The pin's own figure, not Ferroan's constant: `ChatSleep`
            // (`LSLSystemAPI.cs` 258-261) is `ScriptSleep(15)`, and `LSLError`
            // (277) reaches it through `ScriptShoutError` (269-272). This frame
            // names `ChatThrottle` at the pin's own default, true
            // (`PhloxEngine.cs` 185, read at 304) on `VEHICLE_INI_THROTTLED`
            // rather than inheriting it, so the pause is the 15 and not nothing.
            assert_eq!(
                sleep_ms, 15,
                "the refusal did not leave the pin's ChatSleep pause of 15 ms"
            );
            assert_eq!(
                shout.as_deref(),
                Some(recorded.as_str()),
                "the refusal is not the pin's shout"
            );
        }
        other => panic!("an invalid type answered {other:?}, not a shouted void"),
    }
    assert!(
        frame
            .part_vehicle(local)
            .unwrap()
            .blocking_wait()
            .unwrap()
            .flatten()
            .is_none(),
        "a refused type left a store"
    );
    assert!(
        vehicle_forwarded(&frame).is_empty(),
        "a refused call forwarded to the worker"
    );
}

/// The shout the recording carries for one named case, read out of
/// `vehicle.txt` through the same parse the section replays use: the case's
/// first `said` line on DEBUG_CHANNEL, 2147483647 (`SlConst.cs` 77), where the
/// pin's `ShoutError` (`LSLSystemAPI.cs` 658-662) puts `"Script error: " +
/// errorText` and `tools/script-oracle/Sets/Vehicle.cs` 81-85 records it.
///
/// A panic names the case and what the recording lacks, which is the fixture's
/// defect and not this test's: the four cases below are recorded, each with
/// exactly one DEBUG_CHANNEL line ahead of its channel-0 lines.
fn vehicle_recorded_shout(case_name: &str) -> String {
    const DEBUG_CHANNEL: i32 = 2147483647;
    let (sections, _listed) = vehicle_recording();
    let mut found: Option<&HostSay> = None;
    for section in &sections {
        for case in &section.cases {
            if case.name != case_name {
                continue;
            }
            for say in &case.says {
                if say.channel != DEBUG_CHANNEL {
                    continue;
                }
                assert!(
                    found.is_none(),
                    "case {case_name} carries a DEBUG_CHANNEL line in more than one section"
                );
                found = Some(say);
            }
        }
    }
    let say = found.unwrap_or_else(|| {
        panic!(
            "no case {case_name} in the recording carries a said line on DEBUG_CHANNEL, \
             so its refusal has no fixture-backed text"
        )
    });
    String::from_utf8(say.message.clone()).unwrap_or_else(|error| {
        panic!("case {case_name}'s DEBUG_CHANNEL line is not UTF-8: {error}")
    })
}

/// One call whose value the pin's guard refuses, with the arguments the
/// recording's own case sends and the shout the recording carries for it: the
/// row's four guarding calls. Both halves come from the fixture and not from
/// here. The shout is [`vehicle_recorded_shout`]'s, read out of `vehicle.txt`
/// at run time rather than written down, so the comparison below is against
/// the pin's own bytes and a spelling this file restated wrongly cannot stay
/// green; the inputs are what `vehicle-scripts.lsl` sends for
/// `type-invalid-six`, `float-nan`, `vector-18-nan` and `rotation-nan`, and
/// those four stay literals — one integer, one NaN float, one NaN vector and
/// one NaN rotation each, with no fixture parse behind them. The section
/// replays tie the handler's own says to the recording's for the same four
/// cases, so an input that stopped matching the script would go red there.
fn vehicle_refusal_cases() -> Vec<(&'static str, i32, ferroan_scripting::SceneArgs, String)> {
    vec![
        (
            "llSetVehicleType",
            ferroan_scripting::scene_ids::SCENE_SET_VEHICLE_TYPE,
            vehicle_args(vec![6], Vec::new(), Vec::new(), Vec::new()),
            vehicle_recorded_shout("type-invalid-six"),
        ),
        (
            "llSetVehicleFloatParam",
            ferroan_scripting::scene_ids::SCENE_SET_VEHICLE_FLOAT_PARAM,
            vehicle_args(vec![24], vec![f32::NAN], Vec::new(), Vec::new()),
            vehicle_recorded_shout("float-nan"),
        ),
        (
            "llSetVehicleVectorParam",
            ferroan_scripting::scene_ids::SCENE_SET_VEHICLE_VECTOR_PARAM,
            vehicle_args(vec![18], Vec::new(), vec![[f32::NAN, 0.0, 0.0]], Vec::new()),
            vehicle_recorded_shout("vector-18-nan"),
        ),
        (
            "llSetVehicleRotationParam",
            ferroan_scripting::scene_ids::SCENE_SET_VEHICLE_ROTATION_PARAM,
            vehicle_args(
                vec![44],
                Vec::new(),
                Vec::new(),
                vec![[f32::NAN, 0.0, 0.0, 1.0]],
            ),
            vehicle_recorded_shout("rotation-nan"),
        ),
    ]
}

/// The refusal's pause is `ChatSleep`'s, and it follows the region's
/// `ChatThrottle` rather than a constant of its own. All four refusals are
/// `LSLError` (2561, 2578, 2594 and 2610); `LSLError` (277) is
/// `ScriptShoutError("LSL Runtime Error: " + msg)`; `ScriptShoutError`
/// (269-272) shouts and then calls `ChatSleep`; and `ChatSleep` (258-261) is
/// `ScriptSleep(15)` while `ChatThrottle` is on and nothing when it is off.
/// The switch defaults to true (`PhloxEngine.cs` 185) and is read from
/// `[InWorldz.Phlox] ChatThrottle` at 304.
///
/// Neither figure comes from a fixture, and that is stated rather than hidden:
/// no recording in this set carries a refusal's pause. The vehicle harness
/// leaves the switch at its default (`SchedulerHarness.cs` 73-78 sets `Enabled`
/// alone and `Set/Vehicle.cs` 425 adds only `[Chat]`), so the pause was on when
/// `vehicle.txt` was taken — but the recording carries says and stored state and
/// no timing at all, and the set that does turn it off is `simulator-data.txt`'s
/// (`Sets/SimulatorData.cs` 240 and 468, the same ini
/// `simulator_data_replay.rs` 199-200 uses). 15 is `ScriptSleep(15)` at 259 and
/// 0 is the same line's `if`. `PhySleep` is not measured here and cannot be: the
/// four refusals `return` before the `try`, so the three `finally { PhySleep(); }`
/// bodies (2569, 2586 and 2602) never run it on this path.
///
/// Both surfaces are here because one figure alone cannot tell the wrong
/// implementations apart: a refusal that slept nothing fails the first frame,
/// and one that slept 15 whatever the switch says fails the second. The shout
/// is the recording's own on both, so the pause is read off an answer whose
/// text is already tied to the pin.
#[test]
fn a_refusal_pauses_under_the_chat_throttle_and_not_otherwise() {
    for (ini, want) in [(VEHICLE_INI_THROTTLED, 15u32), (VEHICLE_INI_STOCK, 0u32)] {
        let plain = Uuid::from_u128(VEHICLE_ROOT_UUID);
        let frame = vehicle_groups_with_ini(ini, vec![vec![vehicle_part(plain, 0, 0)]]);
        let local = frame.objects.local_id_of_uuid(plain).expect("the root");
        for (name, func, args, shout) in vehicle_refusal_cases() {
            let answer = vehicle_call(&frame, local, func, args);
            match answer {
                SceneAnswer::ValueDelayed {
                    value,
                    sleep_ms,
                    shout: raised,
                } => {
                    assert_eq!(
                        value,
                        SceneValue::Void,
                        "{name} on a ChatThrottle-ini answered {value:?}"
                    );
                    assert_eq!(
                        sleep_ms,
                        want,
                        "{name} paused {sleep_ms} ms on an ini whose ChatThrottle leaves {}",
                        if want == 0 {
                            "no pause at all"
                        } else {
                            "the pin's 15 ms pause"
                        }
                    );
                    assert_eq!(
                        raised.as_deref(),
                        Some(shout.as_str()),
                        "{name} did not refuse with the text the recording carries"
                    );
                }
                other => panic!("{name} answered {other:?}, not a shouted void"),
            }
        }
    }
}

/// A call whose part is gone answers the pin's null host on all seven, and the
/// order that makes it so is the row's own: every guarding body carries the
/// group-present test as its first condition (2559, 2575-2576 and
/// 2591-2592) or is preceded by the group test (2607, 2619 and 2625, and the
/// read's at 22350), so a call whose owner names no live part never reaches a
/// guard, never shouts and stores nothing — the float and vector bodies
/// included, which is the claim this row's own comments had backwards.
///
/// The second surface is what makes the test a test of the order and not of
/// the void: the same call on the live part refuses with the recording's own
/// text, so a guard moved ahead of the owner lookup turns the gone owner's
/// line red instead of leaving both green. The two flag calls, which guard
/// nothing, and the read are on the gone owner alone, answering the void and
/// the 0 the pin answers there.
///
/// No recording carries the gone owner — the oracle's harness always holds a
/// group — which is why the claim could stand unmeasured until a review read
/// the pin's lines against the comments.
#[test]
fn a_gone_part_answers_the_null_host_on_all_seven() {
    let live = Uuid::from_u128(VEHICLE_ROOT_UUID);
    let gone_uuid = Uuid::from_u128(VEHICLE_GONE_OWNER);
    let frame = vehicle_groups_with_ini(
        VEHICLE_INI_THROTTLED,
        vec![vec![vehicle_part(live, 0, 0)]],
    );
    let local = frame.objects.local_id_of_uuid(live).expect("the root");
    let gone_owners = [
        ferroan_scripting::SceneOwner::Part(gone_uuid),
        ferroan_scripting::SceneOwner::Local(VEHICLE_GONE_LOCAL),
    ];

    // The four guarding calls, on both surfaces: silent for a part the scene
    // no longer holds, and the pin's shout for the one it does.
    for (name, func, args, shout) in vehicle_refusal_cases() {
        for owner in gone_owners {
            let answer = vehicle_call_owner(&frame, owner, func, args.clone());
            assert_eq!(
                answer,
                SceneAnswer::Value(SceneValue::Void),
                "{name} on a gone part answered {answer:?}. The pin's guard carries the group test, so a call it cannot resolve answers silently and shouts nothing"
            );
        }
        let answer = vehicle_call(&frame, local, func, args);
        match answer {
            SceneAnswer::ValueDelayed {
                value,
                sleep_ms,
                shout: raised,
            } => {
                assert_eq!(
                    value,
                    SceneValue::Void,
                    "{name} answered {value:?} on the live part"
                );
                assert_eq!(
                    sleep_ms, 15,
                    "{name} on the live part did not leave the pin's ChatSleep pause of 15 ms \
                     (`LSLSystemAPI.cs` 258-261 through 269-272 and 277). The frame names \
                     `ChatThrottle` at the pin's own default, true (`PhloxEngine.cs` 185, read \
                     at 304), on `VEHICLE_INI_THROTTLED`"
                );
                assert_eq!(
                    raised.as_deref(),
                    Some(shout.as_str()),
                    "{name} on the live part did not refuse with the text the recording \
                     carries for its case on DEBUG_CHANNEL"
                );
            }
            other => panic!("{name} on the live part answered {other:?}, not a shouted void"),
        }
    }

    // The two flag calls, which guard nothing, and the read.
    for (name, func) in [
        (
            "llSetVehicleFlags",
            ferroan_scripting::scene_ids::SCENE_SET_VEHICLE_FLAGS,
        ),
        (
            "llRemoveVehicleFlags",
            ferroan_scripting::scene_ids::SCENE_REMOVE_VEHICLE_FLAGS,
        ),
    ] {
        for owner in gone_owners {
            let answer = vehicle_call_owner(
                &frame,
                owner,
                func,
                vehicle_args(vec![-1], Vec::new(), Vec::new(), Vec::new()),
            );
            assert_eq!(
                answer,
                SceneAnswer::Value(SceneValue::Void),
                "{name} on a gone part answered {answer:?}, not the pin's void"
            );
        }
    }
    for owner in gone_owners {
        let answer = vehicle_call_owner(
            &frame,
            owner,
            ferroan_scripting::scene_ids::SCENE_GET_VEHICLE_FLAGS,
            vehicle_args(Vec::new(), Vec::new(), Vec::new(), Vec::new()),
        );
        assert_eq!(
            answer,
            SceneAnswer::Value(SceneValue::Int(0)),
            "the gone part's read answered {answer:?}, not the pin's 0 (22350)"
        );
    }

    // Nothing stored on the live part and nothing forwarded: the gone calls
    // wrote past it and the refusals stopped where the pin stops.
    assert!(
        frame
            .part_vehicle(local)
            .unwrap()
            .blocking_wait()
            .unwrap()
            .flatten()
            .is_none(),
        "a gone part's call left a store on the live part"
    );
    let forwarded = vehicle_forwarded(&frame);
    assert!(
        forwarded.is_empty(),
        "a gone part's call forwarded {forwarded:?} to the worker"
    );
}
