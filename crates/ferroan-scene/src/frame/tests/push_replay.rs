// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

//! Q468 (P4.G8.5) — `llPushObject` replayed against the pin's own recording.
//!
//! `fixtures/script-oracle/push.txt` is the `push` set at Pin10
//! `7dbaf74dd6d4c520d31875b7e37a31fade29323a`: every case in seven
//! sections, each one an object or an avatar pushing something, each carrying
//! the forces the pin's recorder actor held when `llPushObject` returned. This
//! file runs every case through [`Scene::scene_push_object`] and compares what
//! the frame handed the worker — the target and the force bits in
//! [`Scene::push_forwarded`] — against those lines, bit for bit. A case the pin
//! refused is witnessed by its `forces 0` and an empty record.
//!
//! The script leg is witnessed elsewhere and named here so neither file carries
//! both: `crates/ferroan-scripting/tests/push_object_bindings.rs` runs a real
//! script through the engine and captures the call the bridge posts, and this
//! file builds that same call by hand — the target's key as its text, the
//! impulse and the never-read angular impulse as the two vectors, the `local`
//! flag as the integer. The `script <sha256>` lines below are checked against
//! the `fixtures/script-oracle/push-*.lsl` inputs, so the call this
//! file drives is the one the recorded script posted.
//!
//! The scene is a direct one and the worker a test-started one. The handler
//! reads an avatar's handle from the scene's character seat map,
//! [`Scene::characters`], which P3.15c (Q153c) writes in production for a
//! walking avatar under `[Startup] physics = Jolt`; a `TerrainFrame`-owned test
//! scene builds no such seats, so the replay writes the handle the worker
//! answered — which is the read this row's handler makes — and the two motion
//! tests at the end take a delivered push from there into a real heartbeat.
//!
//! The pin's `PhySleep()` (`LSLSystemAPI.cs` 6694) is not modelled, so nothing
//! here reads or writes a sleep state. docs/found/Q468.md carries that finding
//! and the rest of the gaps the recording leaves open.

use super::*;

use std::collections::HashMap;
use std::sync::Arc;

use sha2::{Digest, Sha256};

use ferroan_physics::{
    DEFAULT_AVATAR_SIZE, MarkerRequest, Physics, marker_descriptor, mass_for, stand_half_for,
};
use ferroan_scripting::SceneArgs;

use crate::frame::character::CharacterSeat;
use crate::frame::run::sync_prim_bodies;
use crate::frame::scene_push::PushTarget;
use crate::prim_flags::{PHANTOM, PHYSICS};

/// The revision the recording was made at. Its first line carries the same
/// string and [`PushRecording::pin`] is compared against it, so a fixture
/// regenerated at another pin fails here rather than quietly.
const PUSH_PIN: &str = "7dbaf74dd6d4c520d31875b7e37a31fade29323a";

/// The recording and its digest, taken the way the other recording replays take
/// theirs.
const PUSH_RECORDING: &str = include_str!("../../../../../fixtures/script-oracle/push.txt");
const PUSH_RECORDING_SHA256: &str =
    include_str!("../../../../../fixtures/script-oracle/push.sha256");

/// The seven sections and the case keys each carries, in the recording's own
/// order. This is the census `fixtures/script-oracle/entries/push.md` and
/// `tools/script-oracle/entries/push.md` describe; a case the set grows without
/// one here fails the shape test rather than going unwitnessed.
const PUSH_SECTIONS: &[(&str, &[&str])] = &[
    (
        "axes",
        &[
            "ax-av-local",
            "ax-av-region",
            "ax-obj-local",
            "ax-obj-region",
            "ax-av-ang",
        ],
    ),
    ("attenuation", &["att-edge17", "att-ramp20"]),
    (
        "no-push",
        &[
            "np-owner-parcel",
            "np-owner-region",
            "np-attwearer-parcel",
            "np-attwearer-region",
            "np-other-parcel",
            "np-other-region",
            "np-attother-parcel",
            "np-attother-region",
            "np-landowner-parcel",
            "np-landowner-region",
            "np-estate-parcel",
            "np-estate-region",
            "np-manager-parcel",
            "np-manager-region",
            "np-noparcel-restrict",
        ],
    ),
    ("god", &["god-other", "god-self"]),
    ("free", &["free-other", "free-nullland"]),
    (
        "guards",
        &["gd-nil-id", "gd-absent-id", "gd-noactor", "gd-phantom"],
    ),
    ("attachment", &["at-wearer", "at-wearer-local"]),
];

/// The script inputs, by case key. The paths are literals because
/// `include_str!` needs them at compile time, and the shape test compares this
/// table's keys against [`PUSH_SECTIONS`]'s, so the two cannot drift.
macro_rules! push_scripts {
    ($($key:literal),* $(,)?) => {
        [$((
            $key,
            include_str!(concat!(
                "../../../../../fixtures/script-oracle/push-", $key, ".lsl"
            )),
        )),*]
    };
}

const PUSH_SCRIPTS: &[(&str, &str)] = &push_scripts!(
    "ax-av-local",
    "ax-av-region",
    "ax-obj-local",
    "ax-obj-region",
    "ax-av-ang",
    "att-edge17",
    "att-ramp20",
    "np-owner-parcel",
    "np-owner-region",
    "np-attwearer-parcel",
    "np-attwearer-region",
    "np-other-parcel",
    "np-other-region",
    "np-attother-parcel",
    "np-attother-region",
    "np-landowner-parcel",
    "np-landowner-region",
    "np-estate-parcel",
    "np-estate-region",
    "np-manager-parcel",
    "np-manager-region",
    "np-noparcel-restrict",
    "god-other",
    "god-self",
    "free-other",
    "free-nullland",
    "gd-nil-id",
    "gd-absent-id",
    "gd-noactor",
    "gd-phantom",
    "at-wearer",
    "at-wearer-local",
);

/// The terrain height the worker is given, which is the `z` every row of the
/// recording carries. The pin's own push tests ran on a `BasicScene` — an empty
/// physics scene with no terrain at all
/// (`Tests/OpenSim.Tests.Common/Helpers/SceneHelpers.cs` 331-337) — so the
/// recording's positions say nothing about a ground; the worker always has one.
const TERRAIN: f32 = 25.0;

/// One heartbeat's length, the rate the other physics replays step at.
const HEARTBEAT_SECONDS: f32 = 1.0 / 11.0;

/// The heartbeats the two motion tests run after the push: one second at the
/// worker's step.
const MOTION_HEARTBEATS: usize = 11;

/// The heartbeats the avatar motion test runs before the push, so the position
/// it measures from is one the worker has already stepped the character through
/// — the shape the prim test's single settling step takes.
const SETTLE_HEARTBEATS: usize = 4;

/// The push speed the pin's own harness asks of a character
/// (`Tests/JoltPhysicsHarness/Harness.cs` 786, `PushAvatarSpeed`), which
/// `JoltCharacter.AddForce` (477-482) divides the character's mass back out of,
/// and the figure both motion tests ask instead of the recording's own. The
/// recording's impulses are 3 N, which on a character of [`mass_for`]'s 1.95 kg
/// is a 1.5 m/s push and carries it under two metres over the eleven
/// heartbeats; the ask is about four times that speed, so the displacement the
/// tests measure is one only a push delivered at the asked speed reaches. It is
/// the only constant they take from anywhere. The pin's harness has no prim
/// push, so the prim test asks the same speed of a placed prim, on that body's
/// own mass read out of the worker.
const PUSH_ASK_SPEED: f32 = 6.0;

/// The floor the avatar motion test asserts, against its own measured
/// 6.000015 m along +x over the eleven heartbeats, with no drift along y: half
/// the measurement, so a push that never arrived, one that arrived at a fraction
/// of the ask and one that went to another character all fail here. The margin
/// is for the last bits an eleven-step accumulation can move between profiles —
/// the worker steps at the `dt` the test gives it, so no wall-clock number
/// enters the figure.
const PUSH_AVATAR_FLOOR: f32 = 3.0;

/// The floor the prim motion test asserts, against its own measured 5.716629 m
/// over the same eleven heartbeats: the same half-the-measurement margin, the
/// placed body having lost a little of the ask's speed across the window rather
/// than none of it.
const PUSH_PRIM_FLOOR: f32 = 3.0;

/// The `user_data` every character this file creates carries, so the state
/// readout answers for the rig's own character and not for another scene's.
const PUSH_CHARACTER_USER_DATA: u32 = 1;

/// The attachment point the seated rows carry. The handler reads neither the
/// point nor the seated pose in any recorded case — no case seats its pushee —
/// so the point is the one the attachment tests use.
const ATTACHMENT_POINT: u8 = 1;

/// One `host`, `target` or wearer row of a case.
#[derive(Clone, Debug)]
struct PushEntity {
    uuid: Uuid,
    position: [f32; 3],
    rotation: [f32; 4],
    /// The `owner` the host row carries; nil on the rows that carry none.
    owner: Uuid,
    /// `actor PushRecorder`, the pin's test actor, rather than `none`.
    actor: bool,
    attachment: bool,
    /// `worn <uuid>`, `None` where the row carries the nil UUID.
    worn: Option<Uuid>,
    /// The avatar row's `god <0|1>`.
    god: bool,
    /// The prim row's `phantom <0|1>`.
    phantom: bool,
}

/// The `target` row: an avatar, a prim, or `none` — the id the call carries
/// names nothing the scene holds.
#[derive(Clone, Debug)]
enum PushPushee {
    Avatar(PushEntity),
    Prim(PushEntity),
    None,
}

impl PushPushee {
    /// The pushee's own row, when the target is an object.
    fn prim(&self) -> Option<&PushEntity> {
        match self {
            PushPushee::Prim(entity) => Some(entity),
            PushPushee::Avatar(_) | PushPushee::None => None,
        }
    }
}

/// The call the case posted.
#[derive(Clone, Copy, Debug)]
struct PushCall {
    target: Uuid,
    impulse: [f32; 3],
    /// The angular impulse, which the pin never reads: `llPushObject`'s
    /// `ang_impulse` is not in the body at 6588-6695, and `ax-av-ang` posts a
    /// 5 N·s one to witness that.
    ang_impulse: [f32; 3],
    local: i32,
}

/// One recorded case, as the grammar in
/// `fixtures/script-oracle/entries/push.md` describes it.
#[derive(Clone, Debug)]
struct PushCase {
    section: String,
    key: String,
    host: PushEntity,
    target: PushPushee,
    /// The wearer row, which only an attached prim target carries.
    wearer: Option<PushEntity>,
    /// The `land` row: the owner and the parcel flags, or no parcel at all.
    land: Option<(Uuid, u32)>,
    region_restrict: bool,
    estate_owner: Uuid,
    estate_managers: Vec<Uuid>,
    call: PushCall,
    script: String,
    /// The `said` row's channel and text, the text decoded from its hex.
    said_channel: i32,
    said: String,
    /// The `forces` row's count, which the shape test compares against the
    /// number of `force` lines that follow.
    force_count: usize,
    forces: Vec<[f32; 3]>,
    angular: i32,
    queue: i32,
    run_state: String,
}

/// A recording: its pin line and its cases, in order.
#[derive(Clone, Debug)]
struct PushRecording {
    pin: String,
    cases: Vec<PushCase>,
}

/// A case being parsed. Every field the grammar requires is an `Option` so a
/// row the recording omits fails [`PushOpen::finish`] by name rather than
/// defaulting to something the case never said.
#[derive(Default)]
struct PushOpen {
    section: String,
    key: String,
    host: Option<PushEntity>,
    target: Option<PushPushee>,
    wearer: Option<PushEntity>,
    land: Option<Option<(Uuid, u32)>>,
    region_restrict: Option<bool>,
    estate_owner: Option<Uuid>,
    estate_managers: Option<Vec<Uuid>>,
    call: Option<PushCall>,
    script: Option<String>,
    said_channel: Option<i32>,
    said: Option<String>,
    force_count: Option<usize>,
    forces: Vec<[f32; 3]>,
    angular: Option<i32>,
    queue: Option<i32>,
    run_state: Option<String>,
}

impl PushOpen {
    /// The finished case, or the panic naming the row the recording left out.
    fn finish(self) -> PushCase {
        PushCase {
            section: self.section,
            key: self.key,
            host: self.host.expect("a case with no host row"),
            target: self.target.expect("a case with no target row"),
            wearer: self.wearer,
            land: self.land.expect("a case with no land row"),
            region_restrict: self
                .region_restrict
                .expect("a case with no region-restrict row"),
            estate_owner: self.estate_owner.expect("a case with no estate row"),
            estate_managers: self.estate_managers.expect("a case with no estate row"),
            call: self.call.expect("a case with no call row"),
            script: self.script.expect("a case with no script row"),
            said_channel: self.said_channel.expect("a case with no said row"),
            said: self.said.expect("a case with no said row"),
            force_count: self.force_count.expect("a case with no forces row"),
            forces: self.forces,
            angular: self.angular.expect("a case with no angular row"),
            queue: self.queue.expect("a case with no queue row"),
            run_state: self.run_state.expect("a case with no run-state row"),
        }
    }
}

/// The recording, with its digest checked first: the text parsed here is the
/// text the oracle recorded, and a fixture regenerated at another pin fails at
/// the digest or at [`PUSH_PIN`] rather than at a comparison three tests later.
fn push_recording() -> PushRecording {
    assert_eq!(
        push_sha256(PUSH_RECORDING.as_bytes()),
        PUSH_RECORDING_SHA256.trim(),
        "fixtures/script-oracle/push.txt is not the file its digest names"
    );
    let recording = parse_push_recording(PUSH_RECORDING);
    assert_eq!(
        recording.pin, PUSH_PIN,
        "the recording was made at another revision"
    );
    recording
}

/// One recorded case by key, for the two motion tests.
fn push_case(key: &str) -> PushCase {
    let recording = push_recording();
    recording
        .cases
        .iter()
        .find(|case| case.key == key)
        .cloned()
        .unwrap_or_else(|| panic!("the recording carries no case `{key}`"))
}

fn push_sha256(bytes: &[u8]) -> String {
    Sha256::digest(bytes)
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect()
}

/// The next line of the recording, or the panic naming what was due.
fn take(lines: &[&'static str], at: &mut usize, want: &str) -> &'static str {
    let line = lines
        .get(*at)
        .copied()
        .unwrap_or_else(|| panic!("the push recording ended where {want} was due"));
    *at += 1;
    line
}

/// A line's leading word and the rest of it.
fn split_line(line: &'static str) -> (&'static str, &'static str) {
    match line.split_once(' ') {
        Some((head, rest)) => (head, rest),
        None => (line, ""),
    }
}

/// A line's non-empty words. The grammar is fixed-width apart from the estate
/// row's manager list, so a short or long row is a defect in the fixture and
/// this panics rather than answering gracefully.
fn words(line: &'static str, want: usize, what: &str) -> Vec<&'static str> {
    let found: Vec<&'static str> = line.split(' ').filter(|word| !word.is_empty()).collect();
    assert_eq!(
        found.len(),
        want,
        "{what} carries {} words where the grammar gives it {want}: {line}",
        found.len()
    );
    found
}

/// One of the recording's hex words: the f32's four bytes, most significant
/// first, as the set's `PushFloatHex` writes them.
fn push_float(word: &str, line: &'static str, what: &str) -> f32 {
    let bits = u32::from_str_radix(word, 16).unwrap_or_else(|error| {
        panic!("{what} carries `{word}`, which is not a hex float ({error}): {line}")
    });
    f32::from_bits(bits.swap_bytes())
}

fn push_vec(row: &[&'static str], at: usize, line: &'static str, what: &str) -> [f32; 3] {
    [
        push_float(row[at], line, what),
        push_float(row[at + 1], line, what),
        push_float(row[at + 2], line, what),
    ]
}

fn push_quat(row: &[&'static str], at: usize, line: &'static str, what: &str) -> [f32; 4] {
    [
        push_float(row[at], line, what),
        push_float(row[at + 1], line, what),
        push_float(row[at + 2], line, what),
        push_float(row[at + 3], line, what),
    ]
}

/// A uuid row. The recording writes the canonical hyphenated form, which is the
/// form the binding sends and the form `crate::omv_uuid` parses.
fn push_uuid(word: &str, line: &'static str, what: &str) -> Uuid {
    Uuid::parse_str(word).unwrap_or_else(|error| {
        panic!("{what} carries `{word}`, which is not a uuid ({error}): {line}")
    })
}

/// A `worn` uuid. The nil UUID is the recording's way of saying nothing wears
/// it, so it reads as `None` and every other text as a uuid.
fn push_worn(word: &str, line: &'static str, what: &str) -> Option<Uuid> {
    let uuid = push_uuid(word, line, what);
    if uuid.is_nil() { None } else { Some(uuid) }
}

fn push_bit(word: &str, line: &'static str, what: &str) -> bool {
    match word {
        "0" => false,
        "1" => true,
        other => panic!("{what} carries `{other}` where the grammar gives a 0 or a 1: {line}"),
    }
}

/// A decimal count row's number — the estate manager count (`Sets/Push.cs`
/// 871) and the `forces` count (915), each the count itself in decimal.
fn push_count(word: &str, line: &'static str, what: &str) -> usize {
    word.parse().unwrap_or_else(|error| {
        panic!("{what} carries `{word}`, which is not a count ({error}): {line}")
    })
}

/// The `land` row's `flags`, the one word in the grammar written in a base other
/// than decimal: eight hex digits, the writer's `LandFlags.ToString("x8")`
/// (`Sets/Push.cs` 867). The base is the whole of it — read in decimal,
/// `00200000` becomes 200000, a word whose bit 21 is clear, so every
/// restricted-parcel refusal in the recording answers as an allowed push and the
/// comparison below reports a force the pin never delivered.
fn push_land_flags(word: &str, line: &'static str) -> u32 {
    assert_eq!(
        word.len(),
        8,
        "the land row's flags are not eight hex digits: {line}"
    );
    u32::from_str_radix(word, 16).unwrap_or_else(|error| {
        panic!("the land row's flags carry `{word}`, which is not a hex word ({error}): {line}")
    })
}

/// The open case, or the panic naming a row that arrived outside one.
fn open_case<'a>(open: &'a mut Option<PushOpen>, line: &'static str) -> &'a mut PushOpen {
    open.as_mut()
        .unwrap_or_else(|| panic!("{line} arrived outside a case"))
}

/// The grammar of `fixtures/script-oracle/entries/push.md`, line by line. An
/// unknown word is a panic: the point of a strict parse is that a row this file
/// does not understand cannot pass unnoticed.
fn parse_push_recording(text: &'static str) -> PushRecording {
    let lines: Vec<&'static str> = text.lines().collect();
    let mut at = 0usize;
    let mut pin = String::new();
    let mut section = String::new();
    let mut cases: Vec<PushCase> = Vec::new();
    let mut open: Option<PushOpen> = None;

    while at < lines.len() {
        let line = take(&lines, &mut at, "a line of the recording");
        let (head, rest) = split_line(line);
        match head {
            "pin" => {
                assert!(
                    pin.is_empty(),
                    "the recording carries a second pin line: {line}"
                );
                pin = rest.to_string();
            }
            "section" => {
                if let Some(open) = open.take() {
                    cases.push(open.finish());
                }
                assert!(!rest.is_empty(), "a section line carries no name: {line}");
                section = rest.to_string();
            }
            "engine" => assert_eq!(
                rest, "InWorldz.Phlox",
                "the recording's engine is not the pin's: {line}"
            ),
            "physics" => assert_eq!(
                rest, "BasicScene",
                "the recording's physics is not the pin's harness scene: {line}"
            ),
            "case" => {
                if let Some(open) = open.take() {
                    cases.push(open.finish());
                }
                assert!(!rest.is_empty(), "a case line carries no key: {line}");
                open = Some(PushOpen {
                    section: section.clone(),
                    key: rest.to_string(),
                    ..PushOpen::default()
                });
            }
            "host" => {
                let row = words(line, 19, "the host row");
                assert_eq!(
                    row[2], "pos",
                    "the host row's third word is not `pos`: {line}"
                );
                assert_eq!(
                    row[6], "rot",
                    "the host row's seventh word is not `rot`: {line}"
                );
                assert_eq!(
                    row[11], "owner",
                    "the host row's twelfth word is not `owner`: {line}"
                );
                assert_eq!(
                    row[13], "actor",
                    "the host row's fourteenth word is not `actor`: {line}"
                );
                assert_eq!(
                    row[15], "attachment",
                    "the host row's sixteenth word is not `attachment`: {line}"
                );
                assert_eq!(
                    row[17], "worn",
                    "the host row's eighteenth word is not `worn`: {line}"
                );
                open_case(&mut open, line).host = Some(PushEntity {
                    uuid: push_uuid(row[1], line, "the host row's uuid"),
                    position: push_vec(&row, 3, line, "the host row's position"),
                    rotation: push_quat(&row, 7, line, "the host row's rotation"),
                    owner: push_uuid(row[12], line, "the host row's owner"),
                    actor: push_actor(row[14], line),
                    attachment: push_bit(row[16], line, "the host row's attachment flag"),
                    worn: push_worn(row[18], line, "the host row's worn"),
                    god: false,
                    phantom: false,
                });
            }
            "target" => {
                let kind = line
                    .split(' ')
                    .nth(1)
                    .unwrap_or_else(|| panic!("the target row names no kind: {line}"));
                match kind {
                    "avatar" => {
                        let row = words(line, 16, "the target row");
                        open_case(&mut open, line).target = Some(PushPushee::Avatar(PushEntity {
                            uuid: push_uuid(row[2], line, "the target row's uuid"),
                            position: push_vec(&row, 4, line, "the target row's position"),
                            rotation: push_quat(&row, 8, line, "the target row's rotation"),
                            owner: Uuid::nil(),
                            actor: push_actor(row[13], line),
                            attachment: false,
                            worn: None,
                            god: push_bit(row[15], line, "the target row's god flag"),
                            phantom: false,
                        }));
                    }
                    "prim" => {
                        let row = words(line, 20, "the target row");
                        open_case(&mut open, line).target = Some(PushPushee::Prim(PushEntity {
                            uuid: push_uuid(row[2], line, "the target row's uuid"),
                            position: push_vec(&row, 4, line, "the target row's position"),
                            rotation: push_quat(&row, 8, line, "the target row's rotation"),
                            owner: Uuid::nil(),
                            actor: push_actor(row[13], line),
                            attachment: push_bit(row[15], line, "the target row's attachment flag"),
                            worn: push_worn(row[17], line, "the target row's worn"),
                            god: false,
                            phantom: push_bit(row[19], line, "the target row's phantom flag"),
                        }));
                    }
                    "none" => {
                        assert_eq!(
                            words(line, 2, "the target row").len(),
                            2,
                            "the target row's `none` carries nothing: {line}"
                        );
                        open_case(&mut open, line).target = Some(PushPushee::None);
                    }
                    other => panic!("the target row names `{other}`, which is not a kind: {line}"),
                }
            }
            "avatar" => {
                let row = words(line, 13, "the wearer row");
                assert_eq!(
                    row[2], "pos",
                    "the wearer row's third word is not `pos`: {line}"
                );
                assert_eq!(
                    row[6], "rot",
                    "the wearer row's seventh word is not `rot`: {line}"
                );
                assert_eq!(
                    row[11], "actor",
                    "the wearer row's twelfth word is not `actor`: {line}"
                );
                let case = open_case(&mut open, line);
                assert!(
                    case.wearer.is_none(),
                    "{}: a case carries a second wearer row: {line}",
                    case.key
                );
                case.wearer = Some(PushEntity {
                    uuid: push_uuid(row[1], line, "the wearer row's uuid"),
                    position: push_vec(&row, 3, line, "the wearer row's position"),
                    rotation: push_quat(&row, 7, line, "the wearer row's rotation"),
                    owner: Uuid::nil(),
                    actor: push_actor(row[12], line),
                    attachment: false,
                    worn: None,
                    god: false,
                    phantom: false,
                });
            }
            "land" => {
                let row = words(
                    line,
                    if rest.starts_with("owner ") { 5 } else { 2 },
                    "the land row",
                );
                let land = match row[1] {
                    "owner" => {
                        assert_eq!(
                            row[3], "flags",
                            "the land row's fourth word is not `flags`: {line}"
                        );
                        Some((
                            push_uuid(row[2], line, "the land row's owner"),
                            push_land_flags(row[4], line),
                        ))
                    }
                    "none" => None,
                    other => panic!("the land row names `{other}`, which is not a kind: {line}"),
                };
                open_case(&mut open, line).land = Some(land);
            }
            "region-restrict" => {
                let row = words(line, 2, "the region-restrict row");
                open_case(&mut open, line).region_restrict =
                    Some(push_bit(row[1], line, "the region-restrict row"));
            }
            "estate" => {
                let row: Vec<&str> = line.split(' ').filter(|word| !word.is_empty()).collect();
                assert!(row.len() >= 5, "the estate row carries too little: {line}");
                assert_eq!(row[0], "estate", "the estate row's first word: {line}");
                assert_eq!(
                    row[1], "owner",
                    "the estate row's second word is not `owner`: {line}"
                );
                assert_eq!(
                    row[3], "managers",
                    "the estate row's fourth word is not `managers`: {line}"
                );
                let count = push_count(row[4], line, "the estate row's manager count");
                assert_eq!(
                    row.len(),
                    5 + count,
                    "the estate row names {count} managers and carries {}",
                    row.len() - 5
                );
                let case = open_case(&mut open, line);
                case.estate_owner = Some(push_uuid(row[2], line, "the estate row's owner"));
                case.estate_managers = Some(
                    row[5..]
                        .iter()
                        .map(|word| push_uuid(word, line, "the estate row's manager"))
                        .collect(),
                );
            }
            "call" => {
                let row = words(line, 12, "the call row");
                assert_eq!(
                    row[2], "impulse",
                    "the call row's third word is not `impulse`: {line}"
                );
                assert_eq!(
                    row[6], "ang",
                    "the call row's seventh word is not `ang`: {line}"
                );
                assert_eq!(
                    row[10], "local",
                    "the call row's eleventh word is not `local`: {line}"
                );
                open_case(&mut open, line).call = Some(PushCall {
                    target: push_uuid(row[1], line, "the call row's uuid"),
                    impulse: push_vec(&row, 3, line, "the call row's impulse"),
                    ang_impulse: push_vec(&row, 7, line, "the call row's angular impulse"),
                    local: row[11].parse().unwrap_or_else(|error| {
                        panic!("the call row's local flag is not an integer ({error}): {line}")
                    }),
                });
            }
            "script" => {
                let row = words(line, 2, "the script row");
                open_case(&mut open, line).script = Some(row[1].to_string());
            }
            "said" => {
                let row = words(line, 3, "the said row");
                let channel = row[1].parse().unwrap_or_else(|error| {
                    panic!("the said row's channel is not an integer ({error}): {line}")
                });
                let bytes: Vec<u8> = (0..row[2].len())
                    .step_by(2)
                    .map(|at| {
                        u8::from_str_radix(&row[2][at..at + 2], 16).unwrap_or_else(|error| {
                            panic!(
                                "the said row's text carries `{}` ({error}): {line}",
                                &row[2][at..at + 2]
                            )
                        })
                    })
                    .collect();
                let text = String::from_utf8(bytes).unwrap_or_else(|error| {
                    panic!("the said row's text is not utf-8 ({error}): {line}")
                });
                let case = open_case(&mut open, line);
                case.said_channel = Some(channel);
                case.said = Some(text);
            }
            "forces" => {
                let row = words(line, 2, "the forces row");
                open_case(&mut open, line).force_count =
                    Some(push_count(row[1], line, "the forces row"));
            }
            "force" => {
                let row = words(line, 4, "the force row");
                let case = open_case(&mut open, line);
                case.forces.push(push_vec(&row, 1, line, "the force row"));
            }
            "angular" => {
                let row = words(line, 2, "the angular row");
                open_case(&mut open, line).angular = Some(row[1].parse().unwrap_or_else(|error| {
                    panic!("the angular row's count is not an integer ({error}): {line}")
                }));
            }
            "queue" => {
                let row = words(line, 2, "the queue row");
                open_case(&mut open, line).queue = Some(row[1].parse().unwrap_or_else(|error| {
                    panic!("the queue row's count is not an integer ({error}): {line}")
                }));
            }
            "run-state" => {
                let row = words(line, 2, "the run-state row");
                open_case(&mut open, line).run_state = Some(row[1].to_string());
            }
            other => panic!("the recording carries the unknown row `{other}`: {line}"),
        }
    }
    if let Some(open) = open.take() {
        cases.push(open.finish());
    }
    assert!(!pin.is_empty(), "the recording carries no pin line");
    PushRecording { pin, cases }
}

/// `actor PushRecorder` — the pin's test recorder
/// (`Tests/InWorldz.Phlox.Tests/PushObjectTests.cs` 56-70, copied into the set)
/// — or `none`, the pin's null actor. Any other name is a set change this file
/// has not read.
fn push_actor(word: &str, line: &'static str) -> bool {
    match word {
        "none" => false,
        "PushRecorder" => true,
        other => {
            panic!("the recording's actor is `{other}`, which is not the pin's recorder: {line}")
        }
    }
}

/// A scene and a worker built for one recorded case.
struct PushRig {
    scene: Scene,
    physics: Physics,
    /// Every group's root local id, by its uuid.
    roots: HashMap<Uuid, u32>,
    /// The uuid of every root local id.
    root_uuids: HashMap<u32, Uuid>,
    /// Every character handle, by agent.
    handles: HashMap<Uuid, u32>,
}

/// The uuid a forwarded push must name for this case: the pushee for an avatar
/// target, its wearer for an attached prim (3630-3631) and the target's own root
/// for a placed one (3635-3639). The recording carries uuids and the handler
/// resolves handles and local ids, so comparing the two ways round is what makes
/// the witness non-circular.
fn expected_target_uuid(case: &PushCase) -> Uuid {
    match &case.target {
        PushPushee::Avatar(entity) => entity.uuid,
        PushPushee::Prim(entity) => match entity.worn {
            Some(wearer) if entity.attachment => wearer,
            _ => entity.uuid,
        },
        // `target none`: the call names nothing, so no push is delivered and
        // this is never read.
        PushPushee::None => Uuid::nil(),
    }
}

/// The uuid a forwarded target reads back as, out of the rig's own maps.
fn resolved_target_uuid(target: PushTarget, rig: &PushRig) -> Uuid {
    match target {
        PushTarget::Avatar(handle) => rig
            .scene
            .characters
            .iter()
            .find_map(|(agent, seat)| (seat.handle == handle).then_some(*agent))
            .unwrap_or_else(|| panic!("the frame forwarded a push to a handle no seat holds")),
        PushTarget::Prim(root) => *rig.root_uuids.get(&root).unwrap_or_else(|| {
            panic!("the frame forwarded a push to root {root}, which no group holds")
        }),
    }
}

fn push_rig(case: &PushCase) -> PushRig {
    push_rig_with(case, &[])
}

/// [`push_rig`] over a case that also puts groups in the scene. The pin's
/// `ParentPart` is any part in the region and not one the recording names, so
/// the seated-push test seats its pushee on a part of its own; the recording
/// carries no row for it and the rig builds the extra group the same way it
/// builds the recording's.
fn push_rig_with(case: &PushCase, extra: &[PushEntity]) -> PushRig {
    let mut group_uuids = vec![case.host.uuid];
    let mut groups = vec![push_group(&case.host)];
    for entity in extra {
        group_uuids.push(entity.uuid);
        groups.push(push_group(entity));
    }
    if let Some(entity) = case.target.prim() {
        group_uuids.push(entity.uuid);
        groups.push(push_group(entity));
    }
    let mut scene = object_scene(groups, crate::culling::settings(false, false, 5000.0, 32.0));

    // The presences the recording names: the pushee when it is an avatar, and
    // the wearer of an attached prim.
    let mut rows: Vec<(Uuid, PushEntity)> = Vec::new();
    if let PushPushee::Avatar(entity) = &case.target {
        rows.push((entity.uuid, entity.clone()));
    }
    if let Some(wearer) = &case.wearer {
        rows.push((wearer.uuid, wearer.clone()));
    }
    for (agent, entity) in &rows {
        scene.presences.insert(
            *agent,
            Avatar::new(
                *agent,
                push_pose(entity.position, entity.rotation),
                false,
                serials(),
            ),
        );
    }

    let config =
        ferroan_config::Config::parse("[Startup]\nphysics = Jolt\n[Jolt]\nPhysicsStepRate = 0\n\n\n[InWorldz.Phlox]\nChatThrottle = false\n")
            .expect("the ini the other physics replays parse");
    let physics = Physics::start(&config, HEARTBEAT_SECONDS).expect("the worker started");
    physics
        .set_scene_terrain(&vec![TERRAIN; (REGION_SIZE[0] * REGION_SIZE[1]) as usize])
        .expect("the terrain");
    sync_prim_bodies(&physics, &mut scene, true);

    // The characters, which is what the handler reads and what the pin's 6605
    // guard reads. A Jolt character is a controller, so it is created standing
    // on the terrain rather than at the row's `z`: the pin's recorder actor holds
    // the position the case gave it, and the handler reads the scene's pose and
    // not the actor's, so the stand half between the two is read by nobody.
    let mut handles = HashMap::new();
    for (agent, entity) in &rows {
        if !entity.actor {
            continue;
        }
        let centre = [
            entity.position[0],
            entity.position[1],
            TERRAIN + stand_half_for(DEFAULT_AVATAR_SIZE) + 0.01,
        ];
        let handle = physics
            .add_scene_character(marker_descriptor(MarkerRequest {
                position: centre,
                orientation: entity.rotation,
                size: DEFAULT_AVATAR_SIZE,
                jump_speed: 0.0,
                subscribed_ms: 100,
                user_data: PUSH_CHARACTER_USER_DATA,
            }))
            .expect("the worker took the character");
        // The seat the worker answered. A seat's `local_id` is the descriptor's
        // user data, which this rig posts as [`PUSH_CHARACTER_USER_DATA`], and
        // its handle is what `CreateAvatar` returned — so the pair is the placed
        // seat `placed_character` reads, where `CharacterSeat::asked` on its own
        // would be the create still unpaid and refuse at 6605.
        let mut seat = CharacterSeat::asked(PUSH_CHARACTER_USER_DATA, centre, 0);
        seat.handle = handle;
        scene.characters.insert(*agent, seat);
        handles.insert(*agent, handle);
    }

    let mut roots = HashMap::new();
    let mut root_uuids = HashMap::new();
    for uuid in &group_uuids {
        let root = scene
            .objects
            .local_id_of_uuid(*uuid)
            .unwrap_or_else(|| panic!("the scene holds no group for {uuid}"));
        roots.insert(*uuid, root);
        root_uuids.insert(root, *uuid);
    }

    // The attachment marks, both halves of them where a wearer is a presence in
    // the scene and the registry's byte alone where one is not.
    if case.host.attachment {
        seat_attachment(&mut scene, case.host.worn, case.host.uuid, &roots);
    }
    if let Some(entity) = case.target.prim()
        && entity.attachment
    {
        seat_attachment(&mut scene, entity.worn, entity.uuid, &roots);
    }

    // The land, the region's own setting and the estate.
    scene.parcels = case
        .land
        .map(|(owner, flags)| Arc::new(crate::parcels::test_parcel_cover(owner, flags)));
    scene.region_info.settings.restrict_pushing = case.region_restrict;
    scene.region_info.estate.owner = case.estate_owner;
    scene.region_info.estate.managers = case.estate_managers.clone();

    // The god flag, which lives on the viewer's link and not on the presence.
    if let PushPushee::Avatar(entity) = &case.target
        && entity.god
    {
        let (_feed, _circuit_open) = open_viewer_god(&mut scene, entity.uuid, true);
    }

    PushRig {
        scene,
        physics,
        roots,
        root_uuids,
        handles,
    }
}

fn push_pose(position: [f32; 3], rotation: [f32; 4]) -> Presence {
    Presence {
        position,
        rotation,
        velocity: [0.0, 0.0, 0.0],
        control_flags: 0,
        draw_distance: 255.0,
    }
}

/// The part's flags: physical when the row carries an actor, phantom when the
/// row says so and nothing else, and unplaced otherwise — which is the state
/// 6618's `PhysActor == null` test reads and `gd-phantom` witnesses.
fn push_flags(entity: &PushEntity) -> u32 {
    if entity.actor {
        PHYSICS
    } else if entity.phantom {
        PHANTOM
    } else {
        0
    }
}

fn push_group(entity: &PushEntity) -> crate::ObjectGroup {
    let mut part = crate::xml::blank_part();
    part.uuid = entity.uuid;
    part.owner_id = entity.owner;
    part.group_position = entity.position;
    part.rotation = entity.rotation;
    // A box the worker can place: `blank_part`'s shape is a zero-scale primitive
    // with no physics shape, which the sync would refuse.
    part.shape.pcode = 1;
    part.shape.scale = [1.0, 1.0, 1.0];
    part.flags = push_flags(entity);
    crate::ObjectGroup {
        from_item_id: Uuid::nil(),
        rez_parameter: None,
        parts: vec![part],
    }
}

/// An attachment's two halves, as the pin's own route writes them: the wearer's
/// list when the wearer is a presence in the region, and the registry's byte
/// either way (`Scene::add_attachment` 33425-33447, which writes the list and
/// then the byte, and `StoredScene::set_attachment` 9028). A case whose wearer is
/// not a presence — the pin's own `np-attother` host, whose wearer has left the
/// region — leaves the byte and no list entry, as a group whose wearer has gone
/// does at the pin.
fn seat_attachment(scene: &mut Scene, worn: Option<Uuid>, uuid: Uuid, roots: &HashMap<Uuid, u32>) {
    let Some(agent) = worn else {
        panic!("a case marks an attachment whose worn uuid is nil");
    };
    let root = *roots
        .get(&uuid)
        .unwrap_or_else(|| panic!("the scene holds no group for {uuid}"));
    if scene
        .add_attachment(agent, root, ATTACHMENT_POINT)
        .is_none()
    {
        scene.objects.set_attachment(root, ATTACHMENT_POINT);
    }
}

/// The call the bridge posts for the case, in the shape
/// `crates/ferroan-scripting/tests/push_object_bindings.rs` captures: the target's
/// key as the first text, the impulse and the never-read angular impulse as the
/// two vectors, the `local` flag as the first integer. `impulse` is the case's
/// own unless a motion test asks for a measurable push instead.
fn push_call(case: &PushCase, host_root: u32, impulse: [f32; 3]) -> SceneCall {
    SceneCall {
        func: ferroan_scripting::scene_ids::SCENE_PUSH_OBJECT,
        owner: SceneOwner::Local(host_root as u64),
        session: SessionId::Item(Uuid::nil()),
        item: None,
        args: SceneArgs {
            texts: vec![case.call.target.hyphenated().to_string().into_bytes()],
            ints: vec![case.call.local],
            floats: Vec::new(),
            vectors: vec![impulse, case.call.ang_impulse],
            rotations: Vec::new(),
            lists: Vec::new(),
        },
    }
}

/// The character's position out of the worker's state readout. One character per
/// rig, so the single state is it, and its `user_data` is checked so a state
/// from another scene cannot answer.
fn push_character_position(physics: &Physics) -> [f32; 3] {
    let states = physics
        .scene_character_states()
        .expect("the character readout");
    assert_eq!(states.len(), 1, "the rig holds one character");
    assert_eq!(
        states[0].user_data, PUSH_CHARACTER_USER_DATA,
        "the readout answered for another scene's character"
    );
    states[0].position
}

/// The recording is the census, the grammar and the set's scripts agree on.
#[test]
fn the_push_recording_is_the_census_the_entries_describe() {
    let recording = push_recording();

    let recorded: Vec<&str> = recording
        .cases
        .iter()
        .map(|case| case.key.as_str())
        .collect();
    let censed: Vec<&str> = PUSH_SECTIONS
        .iter()
        .flat_map(|(_, keys)| keys.iter().copied())
        .collect();
    assert_eq!(
        recorded, censed,
        "the recording's cases are not the census in order"
    );
    // The sections, each one a run of its cases in the census's order.
    let mut seen: Vec<&str> = Vec::new();
    for case in &recording.cases {
        if seen.last().copied() != Some(case.section.as_str()) {
            seen.push(case.section.as_str());
        }
    }
    assert_eq!(
        seen,
        PUSH_SECTIONS
            .iter()
            .map(|(name, _)| *name)
            .collect::<Vec<&str>>(),
        "the recording's sections are not the census's, in order"
    );
    // A section's cases are contiguous and in order, which the flat comparison
    // above already proves; what it cannot prove is that a case sits under the
    // section the census puts it in.
    for (name, keys) in PUSH_SECTIONS {
        for key in *keys {
            let case = recording
                .cases
                .iter()
                .find(|case| case.key == *key)
                .unwrap_or_else(|| panic!("the census names `{key}`, the recording does not"));
            assert_eq!(
                case.section, *name,
                "`{key}` sits under the section the census does not give it"
            );
        }
    }

    // The script table and the census agree, and every case's `script` line is
    // the digest of the input on disk.
    let scripts: Vec<&str> = PUSH_SCRIPTS.iter().map(|(key, _)| *key).collect();
    assert_eq!(
        scripts, censed,
        "the script table is not the census in order"
    );
    assert_eq!(PUSH_SCRIPTS.len(), recording.cases.len());
    for case in &recording.cases {
        let (_, script) = PUSH_SCRIPTS
            .iter()
            .find(|(key, _)| *key == case.key)
            .unwrap_or_else(|| panic!("no script input for {}", case.key));
        assert_eq!(
            push_sha256(script.as_bytes()),
            case.script,
            "{}: the recording's script line is not the digest of its input",
            case.key
        );
    }

    for case in &recording.cases {
        assert_eq!(case.said_channel, 0, "{}: the said row's channel", case.key);
        assert_eq!(
            case.said, case.key,
            "{}: the case's `said` text is not its key",
            case.key
        );
        assert_eq!(
            case.forces.len(),
            case.force_count,
            "{}: the forces row says {} and {} force lines follow",
            case.key,
            case.force_count,
            case.forces.len()
        );
        // The pin's `AddAngularForce` is inert on a character (483) and the
        // body never reads `ang_impulse`, so no case records a torque, and the
        // script's queue is empty at the end of every case.
        assert_eq!(case.angular, 0, "{}: the angular row", case.key);
        assert_eq!(case.queue, 0, "{}: the queue row", case.key);
        assert_eq!(case.run_state, "Waiting", "{}: the run-state row", case.key);
        // A wearer row belongs to an attached prim target and to nothing else.
        assert_eq!(
            case.wearer.is_some(),
            matches!(&case.target, PushPushee::Prim(entity) if entity.attachment),
            "{}: a wearer row and an attached prim target are not both optional",
            case.key
        );
    }
}

/// Every recorded case, driven through the handler, landing on the force the pin
/// recorded — or on nothing at all, for the cases the pin refused.
#[test]
fn every_recorded_push_lands_on_the_force_the_pin_recorded() {
    let recording = push_recording();
    assert_eq!(recording.cases.len(), PUSH_SCRIPTS.len());

    for case in &recording.cases {
        let mut rig = push_rig(case);
        let host_root = *rig
            .roots
            .get(&case.host.uuid)
            .unwrap_or_else(|| panic!("{}: no group for the host", case.key));
        let answer = rig.scene.scene_call(
            &push_call(case, host_root, case.call.impulse),
            None,
            Some(&rig.physics),
        );
        assert_eq!(
            answer,
            SceneAnswer::Value(SceneValue::Void),
            "{}: the handler answered something but the pin's void",
            case.key
        );

        let forwarded = rig.scene.push_forwarded.clone();
        assert_eq!(
            forwarded.len(),
            case.forces.len(),
            "{}: the pin recorded {} force(s) and the frame forwarded {}",
            case.key,
            case.forces.len(),
            forwarded.len()
        );
        let want = expected_target_uuid(case);
        for (index, (got, force)) in forwarded.iter().zip(&case.forces).enumerate() {
            assert_eq!(
                resolved_target_uuid(got.target, &rig),
                want,
                "{}: force {index} went somewhere else than the recording's pushee",
                case.key
            );
            assert_eq!(
                got.force.map(f32::to_bits),
                force.map(f32::to_bits),
                "{}: force {index} is not the bits the pin's recorder held ({force:?} against {:?})",
                case.key,
                got.force
            );
        }
        drop(rig);
    }
}

/// The set's own Z90, `PushHostRotQuat` at `tools/script-oracle/Sets/Push.cs`
/// 231: (0, 0, √2/2, √2/2), which turns (1, 0, 0) to (0, 1, 0) and is not its
/// own inverse. Written as the standard constant because the lint on literal
/// precision reads the two as the same number: `std::f32::consts::FRAC_1_SQRT_2`
/// measures bit-identical to the set's `0.7071067811865476f` literal, both
/// 0x3F3504F3, and `restored_parts_make_the_bodies_apply_physics_would` in
/// `stored_scene.rs` writes the same quarter-Z rotation the same way. The
/// recording carries those bits for the host's own Z90 turn — `f304353f` on the
/// `ax-av-local` host line of `fixtures/script-oracle/push.txt` — so the
/// substitution changes nothing the set recorded.
const PUSH_TURN_Z90: [f32; 4] = [
    0.0,
    0.0,
    std::f32::consts::FRAC_1_SQRT_2,
    std::f32::consts::FRAC_1_SQRT_2,
];

/// The bits [`crate::obb::rotate_vec`] makes of (3, 0, 0) under
/// [`PUSH_TURN_Z90`] — the matrix form of `Vector3 * Quaternion`, its own
/// residue and rounding included, so both turn tests below compare against them
/// rather than against a band. `1 - 2s²` is not exactly zero at `s = √2/2` in
/// `f32`, which leaves 0x34400000 (1.7881393e-07) on X, and Y rounds one ULP
/// under 3.0 to 0x403fffff. The polynomial rewrite
/// [`crate::motion::rotate_by_quat`] answers `[0x0, 0x40400000, 0x0]` for the
/// same input: the same direction to within an ULP and different bits, which is
/// what separates the two forms and what the pin's operator is.
const PUSH_TURN_Z90_BITS: [u32; 3] = [0x3440_0000, 0x403f_ffff, 0x0000_0000];

/// The `local` turn is by the target's rotation and not by its inverse, which
/// the recording cannot witness on its own. All four of its `local 1` cases turn
/// by (0, 1, 0, 0), a rotation that is its own inverse — the `ax-av-local` target
/// line of `fixtures/script-oracle/push.txt` reads `0000803f`, 0x3F800000, a Y of
/// 1.0 — so OpenMetaverse's doubling form of `Vector3 * Quaternion`
/// (`Vector3.cs` 1557-1583) and every other form agree on the bits: the fact
/// `fixtures/script-oracle/entries/push.md` records for the axes section, and the
/// reason a conjugate in `scene_push.rs` would pass every recorded case and both
/// motion tests below. This case turns a Z90 instead, and the two forms separate
/// there.
///
/// The expectation is the pin's own operator applied by hand: `appliedImpulse
/// *= pusheeAv.GetWorldRotation()` at 6686 for the avatar and `impulse *=
/// GetWorldRotation()` at 2235 for the part, each rotating the vector by the
/// target's world rotation. So (3, 0, 0) under a Z90 becomes what
/// [`PUSH_TURN_Z90_BITS`] holds — not (0, 3, 0) exactly, and not (0, -3, 0) as
/// the inverse would make it. The attenuation is 1 at this case's distance,
/// which is why `ax-av-region` delivers the impulse's own 3.0 and `ax-av-local`
/// delivers the turned impulse as the entry records, so the delivered force here
/// is the turned impulse and nothing else.
#[test]
fn the_local_turn_is_by_the_targets_rotation_and_not_by_its_inverse() {
    let mut case = push_case("ax-av-local");
    match &mut case.target {
        PushPushee::Avatar(entity) => entity.rotation = PUSH_TURN_Z90,
        other => panic!("the case this test turns is not an avatar target: {other:?}"),
    }
    let mut rig = push_rig(&case);
    let host_root = *rig
        .roots
        .get(&case.host.uuid)
        .unwrap_or_else(|| panic!("{}: no group for the host", case.key));
    let impulse = [3.0, 0.0, 0.0];
    let answer = rig.scene.scene_call(
        &push_call(&case, host_root, impulse),
        None,
        Some(&rig.physics),
    );
    assert_eq!(
        answer,
        SceneAnswer::Value(SceneValue::Void),
        "{}: the handler answered something but the pin's void",
        case.key
    );

    let forwarded = rig.scene.push_forwarded.clone();
    assert_eq!(
        forwarded.len(),
        1,
        "{}: one push and the frame forwarded {}",
        case.key,
        forwarded.len()
    );
    // The witness is the pin's own operator to the bit, over the bits
    // [`PUSH_TURN_Z90`] makes. The inverse answers -Y, a conjugate answers -Y,
    // and the polynomial rewrite answers Y one ULP over with nothing on X, so
    // each of the three wrong turns this site can take fails here and the band
    // this test used to ask of fails none of them honestly.
    let force = forwarded[0].force;
    let turned = [force[0].to_bits(), force[1].to_bits(), force[2].to_bits()];
    assert_eq!(
        turned, PUSH_TURN_Z90_BITS,
        "{}: a Z90 target turned the (3, 0, 0) it was posted to {force:?}, whose \
         bits are {turned:x?} and not the {:x?} `Vector3 * Quaternion` makes at \
         6686",
        case.key, PUSH_TURN_Z90_BITS
    );
    drop(rig);
}

/// The prim-side twin, over the handler's second turn site. An object target is
/// not turned at the call: 6692 hands the attenuated impulse and the `local`
/// flag to `pusheeOb.ApplyImpulse`, and `SceneObjectPart.cs` 2234-2235 turns it
/// by the addressed part's own `GetWorldRotation` before 2237 passes it on to
/// the group. Ferroan reads the same number in its prim branch, through
/// `PartPose::world_rotation`, which for a root is the part's own rotation
/// (`SceneObjectPart.cs` 2760).
///
/// The recording witnesses neither half of that. Both of its `local 1` prim
/// cases — the placed `ax-obj-local` and the attached `at-wearer-local` — turn
/// by (0, 1, 0, 0), and a half turn about Y is its own inverse rotation, so a
/// conjugate at this site delivers the same bits in both and passes every
/// recorded case and both motion tests below. This case turns a placed prim
/// by the same Z90 the avatar twin uses and asks the same bits: the inverse puts
/// the mass in -Y here as it does there.
///
/// What the handler forwards is the turned impulse and nothing else. Two metres
/// apart the attenuation is 1, and the placed body's mass division happens in
/// the worker behind the seam, not in this number — which is why the expectation
/// is the impulse's own turned bits and not a mass-scaled ask.
#[test]
fn the_placed_prim_turn_is_by_the_targets_rotation_and_not_by_its_inverse() {
    let mut case = push_case("ax-obj-local");
    match &mut case.target {
        PushPushee::Prim(entity) => entity.rotation = PUSH_TURN_Z90,
        other => panic!("the case this test turns is not a placed prim target: {other:?}"),
    }
    let mut rig = push_rig(&case);
    let host_root = *rig
        .roots
        .get(&case.host.uuid)
        .unwrap_or_else(|| panic!("{}: no group for the host", case.key));
    let root = *rig
        .roots
        .get(&case.call.target)
        .unwrap_or_else(|| panic!("{}: no group for the target", case.key));
    // The case's own impulse, `00004040` on its `call` line.
    let impulse = [3.0, 0.0, 0.0];
    let answer = rig.scene.scene_call(
        &push_call(&case, host_root, impulse),
        None,
        Some(&rig.physics),
    );
    assert_eq!(
        answer,
        SceneAnswer::Value(SceneValue::Void),
        "{}: the handler answered something but the pin's void",
        case.key
    );

    let forwarded = rig.scene.push_forwarded.clone();
    assert_eq!(
        forwarded.len(),
        1,
        "{}: one push and the frame forwarded {}",
        case.key,
        forwarded.len()
    );
    assert_eq!(
        forwarded[0].target,
        PushTarget::Prim(root),
        "{}: the push went to the placed target's own root and not to a wearer, \
         which is the branch 3635-3639 delivers and the one the attached case \
         cannot witness",
        case.key
    );
    // The same bits as the avatar twin, over the same operator: 2235 is
    // `impulse *= GetWorldRotation()`, the same `Vector3 * Quaternion`.
    let force = forwarded[0].force;
    let turned = [force[0].to_bits(), force[1].to_bits(), force[2].to_bits()];
    assert_eq!(
        turned, PUSH_TURN_Z90_BITS,
        "{}: a Z90 target turned the (3, 0, 0) it was posted to {force:?}, whose \
         bits are {turned:x?} and not the {:x?} `Vector3 * Quaternion` makes at \
         2235",
        case.key, PUSH_TURN_Z90_BITS
    );
    drop(rig);
}

/// The bits the seated turn makes: [`PUSH_TURN_Z90`] composed with itself, then
/// (3, 0, 0) turned by the product. `quat_mul` of the two is (0, 0, 0x3f7fffff,
/// 0) — `s²` rounds to 0x3effffff, so the sum is one ULP under 1 — and
/// `rotate_vec` under it answers 0xc03ffffd, one ULP over -3. Neither factor
/// alone answers this: a handler that read no seat, or the seat alone, answers
/// [`PUSH_TURN_Z90_BITS`].
const PUSH_SEATED_TURN_BITS: [u32; 3] = [0xc03f_fffd, 0x0, 0x0];

/// Post the case's own call at `impulse` over the rig's worker, and answer.
fn push_post(rig: &mut PushRig, case: &PushCase, impulse: [f32; 3]) -> SceneAnswer {
    let host_root = *rig
        .roots
        .get(&case.host.uuid)
        .unwrap_or_else(|| panic!("{}: no group for the host", case.key));
    let call = push_call(case, host_root, impulse);
    rig.scene.scene_call(&call, None, Some(&rig.physics))
}

/// A part to seat a pushee on, standing in for the pin's `ParentPart`, which
/// (`ScenePresence.cs` 1066) is any part in the region and not one the
/// recording names. It sits at the pushee's own position, so 6610-6612's
/// `AbsolutePosition` is the number the unseated case reads and the attenuation
/// stays 1, and it carries whatever rotation the test gives it. The uuid is the
/// test's own and cannot collide with a recorded one.
fn push_seat(pushee: &PushEntity, rotation: [f32; 4]) -> PushEntity {
    PushEntity {
        uuid: Uuid::from_u128(u128::from_be_bytes(*b"ferroan-seats-01")),
        position: pushee.position,
        rotation,
        owner: pushee.owner,
        actor: false,
        attachment: false,
        worn: None,
        god: false,
        phantom: false,
    }
}

/// 6685-6686's seat composition, which no recorded case can carry: every one of
/// them stands its pushee up, so `ParentPart` is null and the product
/// `ScenePresence.GetWorldRotation` (1062-1073) takes is never formed. The
/// handler reads the seat the stand reads — [`Scene::seated_stand_seat`],
/// over both of Ferroan's doors — and turns by the seat part's `GetWorldRotation`
/// times the presence's own, and this is the arrangement in which the three
/// readings answer differently.
///
/// Both rotations are the same Z90, so the product is a half turn about Z and
/// [`PUSH_SEATED_TURN_BITS`] holds its bits. Reading no seat or the seat alone
/// answers [`PUSH_TURN_Z90_BITS`], which is the unseated twin's witness.
///
/// The arrangement is the one the pin can reach with a seat and an actor
/// together: an avatar carried in as a root agent, which `MakeRootAgent`
/// (`ScenePresence.cs` 1470-1471) parents and then adds to the physical scene.
/// The ordinary sit path cannot get here — `HandleAgentSit` nulls the actor at
/// 3738 and `StandUp` clears the parent at 3358-3359 before it re-adds one — and
/// a seated presence does not step, so [`Body::steps`] leaves it without a seat
/// in the first place.
#[test]
fn a_seated_avatar_turns_by_the_seat_part_s_rotation_times_its_own() {
    let mut case = push_case("ax-av-local");
    let pushee = match &mut case.target {
        PushPushee::Avatar(entity) => {
            entity.rotation = PUSH_TURN_Z90;
            entity.clone()
        }
        other => panic!("the case this test seats is not an avatar target: {other:?}"),
    };
    let seat = push_seat(&pushee, PUSH_TURN_Z90);
    let mut rig = push_rig_with(&case, std::slice::from_ref(&seat));

    // The viewer's door, `avatar.seat`, the one `clear_seat` releases; the body's
    // `set_sit` door reads the same `seated_stand_seat` and answers the same way.
    let seat_root = *rig
        .roots
        .get(&seat.uuid)
        .unwrap_or_else(|| panic!("the rig holds no group for the seat"));
    rig.scene
        .presences
        .get_mut(&pushee.uuid)
        .unwrap_or_else(|| panic!("{}: no presence for the pushee", case.key))
        .seat = Some(crate::sit::ObjectSeat {
        part: seat.uuid,
        root_local: seat_root,
        offset: [0.0; 3],
    });
    let handle = *rig
        .handles
        .get(&pushee.uuid)
        .unwrap_or_else(|| panic!("{}: the pushee holds no character", case.key));

    let answer = push_post(&mut rig, &case, [3.0, 0.0, 0.0]);
    assert_eq!(
        answer,
        SceneAnswer::Value(SceneValue::Void),
        "{}: the handler answered something but the pin's void",
        case.key
    );
    let forwarded = rig.scene.push_forwarded.clone();
    assert_eq!(
        forwarded.len(),
        1,
        "{}: one push and the frame forwarded {}",
        case.key,
        forwarded.len()
    );
    assert_eq!(
        forwarded[0].target,
        PushTarget::Avatar(handle),
        "{}: the push went to the pushee's own character",
        case.key
    );
    let force = forwarded[0].force;
    let turned = [force[0].to_bits(), force[1].to_bits(), force[2].to_bits()];
    assert_eq!(
        turned, PUSH_SEATED_TURN_BITS,
        "{}: a pushee seated on a Z90 part and turned Z90 itself posted (3, 0, \
         0) and the frame forwarded {force:?}, whose bits are {turned:x?} and \
         not the {:x?} the seat's rotation times its own makes at 6686",
        case.key, PUSH_SEATED_TURN_BITS
    );
    drop(rig);
}

/// 6605's null actor, read where the frame thread holds it. The handler takes
/// the handle from [`Scene::characters`] and asks whether the worker placed the
/// seat; a create the worker has not answered carries the unplaced sentinel,
/// which is
/// the pin's `PhysicsActor == null`, and the push must not be delivered. A
/// handler that read the seat's handle without asking would forward `0` to
/// `add_scene_character_force`, and the worker would refuse it as an unknown
/// handle — but the test record takes the pair whether the seam accepted it or
/// not, so the record is what separates the two readings. The control is the
/// same rig before the seat is unpaid: it delivers, so the refusal below is the
/// seat's state and not the arrangement.
#[test]
fn an_avatar_whose_character_is_not_placed_takes_no_push() {
    let case = push_case("ax-av-local");
    let pushee = match &case.target {
        PushPushee::Avatar(entity) => entity.uuid,
        other => panic!("the case this test unplaces is not an avatar target: {other:?}"),
    };
    let mut rig = push_rig(&case);
    let impulse = [3.0, 0.0, 0.0];

    let answer = push_post(&mut rig, &case, impulse);
    assert_eq!(
        answer,
        SceneAnswer::Value(SceneValue::Void),
        "{}: the handler answered something but the pin's void",
        case.key
    );
    assert_eq!(
        rig.scene.push_forwarded.len(),
        1,
        "{}: the control push did not reach the frame's record, so the refusal \
         below would witness nothing",
        case.key
    );

    // Unplace the seat the rig just answered: the create still unpaid, which is
    // what a refused or unanswered post leaves behind for `forget_unplaced` to
    // drop on the next frame.
    let position = pushee_position(&rig, pushee);
    let centre = [
        position[0],
        position[1],
        TERRAIN + stand_half_for(DEFAULT_AVATAR_SIZE) + 0.01,
    ];
    *rig.scene
        .characters
        .get_mut(&pushee)
        .unwrap_or_else(|| panic!("{}: the pushee holds no seat", case.key)) =
        CharacterSeat::asked(PUSH_CHARACTER_USER_DATA, centre, 0);

    let answer = push_post(&mut rig, &case, impulse);
    assert_eq!(
        answer,
        SceneAnswer::Value(SceneValue::Void),
        "{}: the handler answered something but the pin's void",
        case.key
    );
    let forwarded = rig.scene.push_forwarded.clone();
    assert_eq!(
        forwarded.len(),
        1,
        "{}: an avatar whose character is not placed was pushed anyway — the \
         frame forwarded {forwarded:?} past the control's one, so the handler \
         read the seat's handle without asking whether the worker placed it",
        case.key
    );
    drop(rig);
}

/// 2231-2232, `ApplyImpulse`'s in-transit guard, which no recorded case can
/// carry: every prim case in the recording rests in its region. A crossing
/// marks every local id of the group and leaves the parts in the scene, and the
/// body is not taken for it, so 6618's placement guard still passes and this is
/// the one that drops the push — ahead of the turn at 2234-2235 and of
/// `applyImpulse` at 2237. The control is the same group before it crosses, so
/// the refusal below is the mark and not the arrangement.
#[test]
fn a_group_in_transit_takes_no_push() {
    let case = push_case("ax-obj-local");
    let mut rig = push_rig(&case);
    let root = *rig
        .roots
        .get(&case.call.target)
        .unwrap_or_else(|| panic!("{}: no group for the target", case.key));
    let impulse = [3.0, 0.0, 0.0];

    let answer = push_post(&mut rig, &case, impulse);
    assert_eq!(
        answer,
        SceneAnswer::Value(SceneValue::Void),
        "{}: the handler answered something but the pin's void",
        case.key
    );
    assert_eq!(
        rig.scene.push_forwarded.len(),
        1,
        "{}: the control push did not reach the frame's record, so the refusal \
         below would witness nothing",
        case.key
    );

    rig.scene.objects.begin_crossing(root).unwrap_or_else(|| {
        panic!(
            "{}: the group would not cross, so this witnesses nothing",
            case.key
        )
    });
    assert!(
        rig.scene.objects.in_transit(root),
        "{}: the crossing did not mark the root",
        case.key
    );

    let answer = push_post(&mut rig, &case, impulse);
    assert_eq!(
        answer,
        SceneAnswer::Value(SceneValue::Void),
        "{}: the handler answered something but the pin's void",
        case.key
    );
    let forwarded = rig.scene.push_forwarded.clone();
    assert_eq!(
        forwarded.len(),
        1,
        "{}: a group in transit was pushed anyway — the frame forwarded \
         {forwarded:?} past the control's one, so the handler did not read \
         2231-2232",
        case.key
    );
    drop(rig);
}

/// The pushee's pose position, out of the rig's own scene.
fn pushee_position(rig: &PushRig, agent: Uuid) -> [f32; 3] {
    rig.scene
        .presences
        .get(&agent)
        .unwrap_or_else(|| panic!("the rig holds no presence for {agent}"))
        .pose
        .position
}

/// 6620, the rule of the who-may-push family the recording cannot carry: a prim
/// is allowed at once, and those rules are the avatar's alone. All five of the
/// recording's prim cases sit on unrestricted land — `ax-obj-local`,
/// `ax-obj-region`, `at-wearer` and `at-wearer-local` each read `flags
/// 00000000` under an owner parcel and `region-restrict 0`, and `gd-phantom`
/// reads no parcel and `region-restrict 0` — so `push_allowed_for_avatar`
/// answers true for every one of them, and a handler that ran the avatar's
/// rules over the prim branch, or one that put the region's restriction over
/// prims, would leave every recorded case and both turn tests above green. The
/// pin refuses an avatar under exactly the arrangement built below:
/// `np-other-parcel` is a stranger host on a parcel its own owner restricts
/// (`flags 00200000`) and `np-other-region` is one under a region that
/// restricts (`region-restrict 1`), and both record `forces 0`. A prim under
/// either of them is delivered.
#[test]
fn a_placed_prim_is_pushed_under_a_restriction_that_refuses_an_avatar() {
    let mut case = push_case("ax-obj-region");
    // The parcel keeps the owner the recording put under it — 0x…00a1, which is
    // not the host's owner 0x…00a0 and not the estate's owner either, nil with
    // no managers — and its flags take the bit the pin reads at 6648, the
    // 1 << 21 bit `np-other-parcel` records as `flags 00200000`.
    case.land = case
        .land
        .map(|(owner, _flags)| (owner, crate::parcels::edit::flags::RESTRICT_PUSH_OBJECT));
    // 6633's region restriction, which refuses at once on a null land and puts
    // the same owner-or-estate test over one that is there.
    case.region_restrict = true;
    let mut rig = push_rig(&case);
    let host_root = *rig
        .roots
        .get(&case.host.uuid)
        .unwrap_or_else(|| panic!("{}: no group for the host", case.key));
    let root = *rig
        .roots
        .get(&case.call.target)
        .unwrap_or_else(|| panic!("{}: no group for the target", case.key));
    // The case's own impulse, `00004040` on its `call` line, and the same two
    // metres the recording puts between the host and the pushee.
    let impulse = [3.0, 0.0, 0.0];
    let answer = rig.scene.scene_call(
        &push_call(&case, host_root, impulse),
        None,
        Some(&rig.physics),
    );
    assert_eq!(
        answer,
        SceneAnswer::Value(SceneValue::Void),
        "{}: the handler answered something but the pin's void",
        case.key
    );
    let forwarded = rig.scene.push_forwarded.clone();
    assert_eq!(
        forwarded.len(),
        1,
        "{}: 6620 allows a prim at once, so both restrictions the avatar cases \
         are refused under forward nothing here and the frame forwarded {}",
        case.key,
        forwarded.len()
    );
    assert_eq!(
        forwarded[0].target,
        PushTarget::Prim(root),
        "{}: the push went to the placed target's own root and not to a wearer",
        case.key
    );
    // `local 0`, so no turn, and two metres apart the attenuation is 1: what
    // the restriction changes is who may push and not what the push carries, so
    // the delivered force is the impulse's own bits — the same `force
    // 00004040 00000000 00000000` this case records.
    assert_eq!(
        forwarded[0].force.map(f32::to_bits),
        impulse.map(f32::to_bits),
        "{}: the restriction changed the rules and not the impulse",
        case.key
    );
    drop(rig);
}

/// A push the frame delivered moves the avatar it was delivered to, under the
/// worker's own heartbeat.
#[test]
fn a_pushed_avatar_moves_under_the_workers_heartbeat() {
    let case = push_case("ax-av-region");
    let mut rig = push_rig(&case);
    let handle = *rig
        .handles
        .get(&case.call.target)
        .expect("the pushee carries a character");

    for _ in 0..SETTLE_HEARTBEATS {
        rig.physics
            .heartbeat(HEARTBEAT_SECONDS as f64)
            .expect("the settling step");
    }
    let start = push_character_position(&rig.physics);

    // The pin harness's own ask: `PushAvatarSpeed` times the character's mass,
    // which `JoltCharacter.AddForce` (477-482) divides the mass back out of, so
    // the step the push lands in asks for 6 m/s.
    let ask = [PUSH_ASK_SPEED * mass_for(DEFAULT_AVATAR_SIZE), 0.0, 0.0];
    let host_root = *rig.roots.get(&case.host.uuid).expect("the host's group");
    let answer = rig
        .scene
        .scene_call(&push_call(&case, host_root, ask), None, Some(&rig.physics));
    assert_eq!(
        answer,
        SceneAnswer::Value(SceneValue::Void),
        "the handler answered something but the pin's void"
    );
    assert_eq!(
        rig.scene.push_forwarded.len(),
        1,
        "the recorded case delivers one push"
    );
    assert_eq!(
        rig.scene.push_forwarded[0].target,
        PushTarget::Avatar(handle),
        "the push went to the pushee's character"
    );
    assert_eq!(
        rig.scene.push_forwarded[0].force.map(f32::to_bits),
        ask.map(f32::to_bits),
        "two metres apart, the pin records no attenuation on this ask"
    );

    for _ in 0..MOTION_HEARTBEATS {
        rig.physics
            .heartbeat(HEARTBEAT_SECONDS as f64)
            .expect("the heartbeat");
    }
    let end = push_character_position(&rig.physics);
    let moved = end[0] - start[0];
    assert!(
        moved > PUSH_AVATAR_FLOOR,
        "the pushed avatar moved {moved} m along +x in {MOTION_HEARTBEATS} heartbeats, under the {PUSH_AVATAR_FLOOR} m floor"
    );
    assert!(
        (end[1] - start[1]).abs() < 0.05,
        "the push was along +x and the avatar drifted {} m along y",
        end[1] - start[1]
    );
}

/// A push the frame delivered moves a placed prim, under the worker's own
/// heartbeat.
#[test]
fn a_pushed_placed_prim_moves_under_its_force() {
    let case = push_case("ax-obj-region");
    let mut rig = push_rig(&case);
    let root = *rig
        .roots
        .get(&case.call.target)
        .expect("the pushee's group");

    // One step before the push, so the body is placed and awake and the figure
    // below is read from the worker rather than from the placement's claim.
    rig.physics
        .heartbeat(HEARTBEAT_SECONDS as f64)
        .expect("the settling step");
    let before = rig
        .physics
        .scene_prim_state(root)
        .expect("the prim readout")
        .unwrap_or_else(|| panic!("the worker holds no state for the placed prim {root}"));

    // The same ask the avatar test makes, on the prim's own mass: the seam's
    // `push` flag false divides the force by the last stored step
    // (`JoltPrim.cs` 2185-2197), so the step gives the prim
    // `PUSH_ASK_SPEED` m/s whatever its mass.
    let ask = [PUSH_ASK_SPEED * before.mass, 0.0, 0.0];
    let host_root = *rig.roots.get(&case.host.uuid).expect("the host's group");
    let answer = rig
        .scene
        .scene_call(&push_call(&case, host_root, ask), None, Some(&rig.physics));
    assert_eq!(
        answer,
        SceneAnswer::Value(SceneValue::Void),
        "the handler answered something but the pin's void"
    );
    assert_eq!(
        rig.scene.push_forwarded.len(),
        1,
        "the recorded case delivers one push"
    );
    assert_eq!(
        rig.scene.push_forwarded[0].target,
        PushTarget::Prim(root),
        "the push went to the pushee's root"
    );
    assert_eq!(
        rig.scene.push_forwarded[0].force.map(f32::to_bits),
        ask.map(f32::to_bits),
        "the handler forwarded the ask, on the placed body's own mass"
    );

    for _ in 0..MOTION_HEARTBEATS {
        rig.physics
            .heartbeat(HEARTBEAT_SECONDS as f64)
            .expect("the heartbeat");
    }
    let after = rig
        .physics
        .scene_prim_state(root)
        .expect("the prim readout")
        .unwrap_or_else(|| panic!("the worker holds no state for the placed prim {root}"));
    let moved = after.position[0] - before.position[0];
    assert!(
        moved > PUSH_PRIM_FLOOR,
        "the pushed prim moved {moved} m along +x in {MOTION_HEARTBEATS} heartbeats, under the {PUSH_PRIM_FLOOR} m floor"
    );
    assert!(
        after.velocity[0] > 0.0,
        "the prim's own velocity along +x is {} after the push",
        after.velocity[0]
    );
}
