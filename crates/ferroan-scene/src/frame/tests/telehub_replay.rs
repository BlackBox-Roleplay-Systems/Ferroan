// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

//! Q743's (P5.22) telehub replay: the thirty-four commands and the
//! twenty-five conversions `fixtures/telehub/observations.json` recorded from
//! the pin's own `EstateManagementModule.HandleOnEstateManageTelehub`
//! (1573-1616), `SendTelehubInfo` (2413-2443), `TelehubManager` (48-91) and
//! `RegionSettings` (38-70 and 481-517), at the revision Pin10 names.
//!
//! Every expectation in this file is the fixture's and nothing here predicts an
//! answer. The command cases build a real [`TerrainFrame`] over the stored group
//! the rig describes, install the state the case starts from, run its prelude,
//! apply its `after`, and then compare the four fields of the answer with the
//! four the pin recorded and the [`AvatarPacket::TelehubInfo`] on the viewer's
//! feed with the `TelehubInfo` block it recorded. The conversion cases call
//! [`set_location`] and [`get_location`] directly and compare all six numbers.
//!
//! The comparisons are by bit pattern and not by tolerance, which is the point
//! of the fixture: `Vector3.Normalize()`'s SSE4.1 path divides by the square
//! root where its scalar path multiplies by the reciprocal, the two differ in
//! the last bit, and the negation at `RegionSettings.cs` 55 leaves a pitch that
//! is a **negative zero** — which `==` would call equal to a positive one.
//! [`bits`] is what says so.
//!
//! The one thing the rig does not name is the linked child's uuid: the pin's
//! oracle leaves `SceneObjectPart`'s default on the arm and records only the
//! root's, because no telehub path reads a child's uuid. [`ARM`] stands in for
//! it and its local id is resolved through the store the same way the root's
//! is. The same stands for the second object's child, [`BEACON_ARM`].
//!
//! The rig names a second object, [`Rig::beacon`], which the three
//! `spawn-add-other-object*` cases build beside the telehub and which is **not**
//! linked to it. Those three are the only cases whose addressed part stands in
//! another linkset, and they are what makes the frame
//! `TelehubManager.AddSpawnPoint` (73-78) measures in observable: the connected
//! telehub's root, and not the addressed part's own.
//!
//! Two runs here are not the fixture's.
//! [`the_spawn_point_bound_is_the_settings_rows_and_one_past`] witnesses
//! Ferroan's own bound, which the pin has none of — `l_SpawnPoints.Add`
//! (`RegionSettings.cs` 495-498) is an unconditional `List.Add` — so there is
//! nothing to record; the run witnesses the refusal and the counter it reports
//! under, and [docs/found/Q743.md](../../../../../docs/found/Q743.md) records
//! the divergence. [`a_runtime_connect_is_the_install_the_set_home_arm_reads`]
//! closes the other half of the row: the set-home allow Q658b froze as a fact
//! and left to this item, witnessed here on one frame through the command that
//! fills the field and not through the setter the region's startup runs.

use super::*;

use crate::avatars::AvatarPacket;
use crate::settings::SpawnPoint;
use crate::telehub::{
    TelehubCommand, TelehubInput, TelehubOutcome, TelehubStop, get_location, set_location,
};
use base64::{Engine as _, engine::general_purpose::STANDARD};

/// The revision the recording was made at, and the only one
/// [REFERENCES.md](../../../../../REFERENCES.md) names for this row.
const PIN10: &str = "7dbaf74dd6d4c520d31875b7e37a31fade29323a";

/// The linked child's uuid, which the fixture does not name. It collides with
/// nothing the rig carries and with no uuid the other frame replays use.
const ARM: u128 = 0x743a_0002;

/// The second object's child's uuid, for the same reason as [`ARM`].
const BEACON_ARM: u128 = 0x743a_0003;

/// `Quaternion.Identity`, the rotation a group carries while the case says
/// `Group: "rest"` and the one `SendTelehubInfo` 2426 passes to `GetLocation`.
const UNTURNED: [f32; 4] = [0.0, 0.0, 0.0, 1.0];

/// [`MAX_SPAWN_POINTS`](crate::settings::MAX_SPAWN_POINTS) as a list length,
/// resolved the way [`spawn_points_overflow`](crate::telehub::spawn_points_overflow)
/// resolves it.
fn bound() -> usize {
    usize::try_from(crate::settings::MAX_SPAWN_POINTS).expect("256 fits a usize")
}

// The fixture types. Only the fields these runs read are declared; the rig's
// `region_name`, `region` and `invoice` describe the oracle's own region and
// the invoice id `LLClientView.cs` 11286 passes and the handler never reads,
// and `serde_json` skips what a struct does not declare.

#[derive(serde::Deserialize)]
struct Rig {
    agent: String,
    telehub: String,
    hub_name: String,
    arm_name: String,
    /// A local id no part carries: the pin's null part at 1585 and 1600.
    absent_part: u32,
    /// Where the telehub's root stands at rest, and where `After: "move"`
    /// carries it.
    at_rest: [f32; 3],
    moved: [f32; 3],
    /// The linked child's offset from the root.
    arm: [f32; 3],
    /// The second object, the one whose root and child the three
    /// `spawn-add-other-object*` cases address. It stands at `beacon_at`, is
    /// **not** linked to the telehub, and carries its own child at
    /// `beacon_arm`.
    beacon: String,
    beacon_name: String,
    beacon_arm_name: String,
    beacon_at: [f32; 3],
    beacon_arm: [f32; 3],
    /// A yaw of 0.7 radians, as the four components `CreateFromEulers`
    /// produced: the port rebuilds a rotation from four numbers and has to
    /// start from the same ones.
    turned: [f32; 4],
}

#[derive(serde::Deserialize)]
struct Offset {
    yaw: f32,
    pitch: f32,
    distance: f32,
}

impl Offset {
    fn spawn(&self) -> SpawnPoint {
        SpawnPoint {
            yaw: self.yaw,
            pitch: self.pitch,
            distance: self.distance,
        }
    }
}

/// One `TelehubInfo` the pin sent, as `LLClientView.SendTelehubInfo` (6727-6742)
/// put it on the wire: the four block fields and the spawn-point blocks it
/// turned each stored row into.
///
/// These keys are camelCase and the `expected` columns beside them are not:
/// the oracle records this one as a C# class whose properties the serializer's
/// naming policy camel-cases, and the columns as an anonymous object whose
/// snake_case names the policy leaves alone (`Program.cs` 745-754).
#[derive(serde::Deserialize)]
#[serde(rename_all = "camelCase")]
struct Info {
    object_id: String,
    object_name: String,
    /// `Utils.StringToBytes`: UTF-8 plus one trailing NUL, base64 — and a
    /// **zero-length** array for the empty string 2439 passes.
    object_name_bytes: String,
    pos: [f32; 3],
    rot: [f32; 4],
    spawn_points: Vec<[f32; 3]>,
}

#[derive(serde::Deserialize)]
struct CaseInput {
    name: String,
    command: String,
    /// Whether the rig holds a telehub group, and whether it starts turned.
    group: String,
    /// Whether `RegionSettings.TelehubObject` names the telehub beforehand.
    stored: String,
    /// What `param1` is: the telehub's root's local id, its linked child's, the
    /// second object's root's or its child's, or an absent one.
    part: String,
    /// The `param1` a `spawnpoint remove` reads as an int at 1607.
    index: u32,
    /// The commands that run before the recorded one.
    prelude: String,
    /// What the pin does to the group after the prelude and before the command.
    after: String,
    #[serde(rename = "spawnPoints")]
    spawn_points: Option<Vec<Offset>>,
}

#[derive(serde::Deserialize)]
struct CaseExpected {
    replied: bool,
    infos: Vec<Info>,
    /// How many `RegionSettings.Save()` ran. The store write the pin makes
    /// through it (120-123) is what Ferroan's region worker performs, so the
    /// count is recorded beside the columns and not inferred from them.
    saves: u32,
    telehub_object: String,
    spawn_points: Vec<Offset>,
    thrown: Option<String>,
}

#[derive(serde::Deserialize)]
struct Case {
    input: CaseInput,
    expected: CaseExpected,
}

#[derive(serde::Deserialize)]
struct ConversionInput {
    name: String,
    pos: [f32; 3],
    rot: [f32; 4],
    point: [f32; 3],
    /// The stored row the `GetLocation` direction starts from. A `set-*` row
    /// carries zeros, which is what a fresh `SpawnPoint` holds.
    yaw: f32,
    pitch: f32,
    distance: f32,
}

#[derive(serde::Deserialize)]
struct ConversionExpected {
    set: Offset,
    get: [f32; 3],
}

#[derive(serde::Deserialize)]
struct Conversion {
    input: ConversionInput,
    expected: ConversionExpected,
}

#[derive(serde::Deserialize)]
struct Fixture {
    revision: String,
    rig: Rig,
    cases: Vec<Case>,
    conversions: Vec<Conversion>,
}

fn fixture() -> Fixture {
    let fixture: Fixture = serde_json::from_str(include_str!(
        "../../../../../fixtures/telehub/observations.json"
    ))
    .expect("the telehub fixture parses");
    assert_eq!(
        fixture.revision, PIN10,
        "the recording is from the pin docs/REFERENCES.md names"
    );
    fixture
}

fn uuid(text: &str) -> Uuid {
    Uuid::parse_str(text).unwrap_or_else(|error| panic!("{text} is not a uuid: {error}"))
}

/// Two floats are the same observation when their bit patterns are.
fn bits(what: &str, got: f32, recorded: f32) {
    assert_eq!(
        got.to_bits(),
        recorded.to_bits(),
        "{what}: the pin answered {recorded:?}, this port answers {got:?}"
    );
}

fn vector(what: &str, got: [f32; 3], recorded: [f32; 3]) {
    for axis in 0..3 {
        bits(&format!("{what}[{axis}]"), got[axis], recorded[axis]);
    }
}

fn quaternion(what: &str, got: [f32; 4], recorded: [f32; 4]) {
    for axis in 0..4 {
        bits(&format!("{what}[{axis}]"), got[axis], recorded[axis]);
    }
}

/// `38-56` and `58-69`, the two directions the spawn point travels, over every
/// row the pin recorded.
///
/// The two directions are recorded independently — `ObserveConversion` sets a
/// fresh `SpawnPoint` from the position and reads the `GetLocation` back from a
/// second one seeded with the row's own three numbers — so this compares the
/// port's `SetLocation` against the first and its `GetLocation` against the
/// second, and neither against the other's output.
#[test]
fn the_recorded_conversions_are_the_transcriptions_own() {
    let fixture = fixture();
    assert_eq!(
        fixture.conversions.len(),
        25,
        "the recording has twenty-five conversions"
    );
    for row in &fixture.conversions {
        let input = &row.input;
        let expected = &row.expected;
        let name = &input.name;
        let stored = set_location(input.pos, input.rot, input.point);
        bits(
            &format!("{name}: SetLocation yaw"),
            stored.yaw,
            expected.set.yaw,
        );
        bits(
            &format!("{name}: SetLocation pitch"),
            stored.pitch,
            expected.set.pitch,
        );
        bits(
            &format!("{name}: SetLocation distance"),
            stored.distance,
            expected.set.distance,
        );
        let seed = SpawnPoint {
            yaw: input.yaw,
            pitch: input.pitch,
            distance: input.distance,
        };
        vector(
            &format!("{name}: GetLocation"),
            get_location(&seed, input.pos, input.rot),
            expected.get,
        );
    }
}

/// The stored group the rig describes: the telehub's root and its linked child,
/// both standing at [`Rig::at_rest`], the root turned by [`Rig::turned`] when
/// the case says `Group: "turned"`.
///
/// The child carries [`Rig::arm`] as its offset. Its own `GroupPosition` is the
/// root's — `SceneObjectPart.GroupPosition`'s getter (894-895) answers
/// `ParentGroup.RootPart.GroupPosition` for a member — which is what makes
/// `part_pose`'s `root_position` the group's position after a move and leaves a
/// spawn point added from the child at the same distance whether the group is
/// at rest, turned or moved. `admit` (`stored_scene.rs` 2538-2703) assigns the
/// local ids and the `parent_id` itself, root first, so the link numbers below
/// are the only link facts this sets.
fn hub_group(rig: &Rig, turned: bool) -> ObjectGroup {
    let mut root = crate::xml::blank_part();
    root.uuid = uuid(&rig.telehub);
    root.name = rig.hub_name.clone();
    root.group_position = rig.at_rest;
    root.rotation = if turned { rig.turned } else { UNTURNED };
    root.link_num = 0;
    let mut arm = crate::xml::blank_part();
    arm.uuid = Uuid::from_u128(ARM);
    arm.name = rig.arm_name.clone();
    arm.group_position = rig.at_rest;
    arm.rotation = UNTURNED;
    arm.link_num = 1;
    arm.offset = rig.arm;
    ObjectGroup {
        from_item_id: Uuid::nil(),
        rez_parameter: None,
        parts: vec![root, arm],
    }
}

/// The rig's second object: a group of its own at [`Rig::beacon_at`], with a
/// child of its own at [`Rig::beacon_arm`], and **not** linked to the telehub.
/// The three `spawn-add-other-object*` cases address it, which is what puts an
/// addressed part in a linkset the stored object does not name.
fn beacon_group(rig: &Rig) -> ObjectGroup {
    let mut root = crate::xml::blank_part();
    root.uuid = uuid(&rig.beacon);
    root.name = rig.beacon_name.clone();
    root.group_position = rig.beacon_at;
    root.rotation = UNTURNED;
    root.link_num = 0;
    let mut arm = crate::xml::blank_part();
    arm.uuid = Uuid::from_u128(BEACON_ARM);
    arm.name = rig.beacon_arm_name.clone();
    arm.group_position = rig.beacon_at;
    arm.rotation = UNTURNED;
    arm.link_num = 1;
    arm.offset = rig.beacon_arm;
    ObjectGroup {
        from_item_id: Uuid::nil(),
        rez_parameter: None,
        parts: vec![root, arm],
    }
}

/// A frame holding the groups the rig describes — or none, for a case whose
/// `Group:` is `none` — with one viewer attached on the fixture's agent, and
/// whatever the attach queued already read off the feed.
fn telehub_frame(rig: &Rig, groups: Vec<ObjectGroup>) -> (TerrainFrame, Arc<ViewerFeed>) {
    let frame = TerrainFrame::with_objects(None, Arc::new(groups), None).expect("the frame starts");
    let feed = frame.new_feed();
    frame
        .attach(
            uuid(&rig.agent),
            ViewerLink {
                feed: Arc::clone(&feed),
                seeds_sent: Arc::new(AtomicBool::new(false)),
                circuit_open: Arc::new(AtomicBool::new(true)),
                look: Arc::new(AvatarLook {
                    outfit: Default::default(),
                    // `SceneHelpers.GenerateAgentData`'s two names, as the other
                    // frame replays give their viewer.
                    first_name: "telehub".to_owned(),
                    last_name: "replay".to_owned(),
                    title: String::new(),
                    visual_params: Vec::new(),
                    texture: Vec::new(),
                    height: 1.8,
                    hover: 0.0,
                }),
                teleport_flags: Arc::new(AtomicU32::new(1 << 7)),
                rights: DeleteRights::default(),
                god: crate::GodController::default(),
            },
        )
        .expect("the frame takes the attach")
        .blocking_wait()
        .expect("the attach answers");
    drain(&feed);
    (frame, feed)
}

/// Read every packet the feed holds and drop it: the attach's own, and the
/// prelude's replies, neither of which is what the recorded command answers.
fn drain(feed: &ViewerFeed) {
    feed.take_avatar_packets(usize::MAX);
}

/// The local ids the rig's parts hold: the two of the telehub's group, and the
/// two of the second object when the case builds it. None where the case holds
/// no group at all.
struct Seats {
    root: Option<u32>,
    arm: Option<u32>,
    beacon: Option<u32>,
    beacon_child: Option<u32>,
}

fn seats(frame: &TerrainFrame, rig: &Rig, present: bool) -> Seats {
    if !present {
        return Seats {
            root: None,
            arm: None,
            beacon: None,
            beacon_child: None,
        };
    }
    Seats {
        root: Some(local_id(frame, &uuid(&rig.telehub))),
        arm: Some(local_id(frame, &Uuid::from_u128(ARM))),
        // The second object is built only for the cases that address it, so its
        // seat is read and not required: a case that does not address it holds
        // no part under that uuid.
        beacon: held(frame, &uuid(&rig.beacon)),
        beacon_child: held(frame, &Uuid::from_u128(BEACON_ARM)),
    }
}

/// The local id a uuid the frame may or may not hold resolves to, unlike
/// [`local_id`], which panics for one it must hold.
fn held(frame: &TerrainFrame, value: &Uuid) -> Option<u32> {
    frame.objects.local_id_of_uuid(*value)
}

fn local_id(frame: &TerrainFrame, value: &Uuid) -> u32 {
    frame
        .objects
        .local_id_of_uuid(*value)
        .expect("the stored scene holds the part")
}

/// The `param1` the packet case converted (`LLClientView.cs` 11276-11285), and
/// the id the oracle handed the handler for the same case (`Program.cs`
/// 728-733).
///
/// `info ui` converts nothing. `param1` is declared `0u` at 11276 and the
/// `if (command != "info ui")` at 11278 is its only writer, so the pin hands
/// the handler a zero whatever the viewer put in the second block, and the
/// handler's `case "info ui": break;` at 1579-1580 reads none. The oracle's
/// ternary does hand `info ui` a part id, and the same `break` is why the two
/// agree: nothing reads it.
///
/// Every other word converts `ParamList[1]` inside a `try` whose `catch` is
/// empty, so a word that will not convert leaves the zero. `connect` and
/// `spawnpoint add` read it as a local prim id (`Scene.GetSceneObjectPart
/// ((uint)param1)`, 1584 and 1599), `spawnpoint remove` as a list index
/// (`RemoveSpawnPoint((int)param1)`, 1607) — which is why a recorded
/// `4294967295` arrives as `-1` — and `delete` and the unknown word's `default`
/// at 1610-1611 read neither.
fn param1_of(row: &CaseInput, seats: &Seats, absent: u32) -> u32 {
    if row.command == "info ui" {
        return 0;
    }
    if row.command == "spawnpoint remove" {
        return row.index;
    }
    // The rig's answer for a part it holds no group in is zero, which is the
    // oracle's own `hub?.RootPart.LocalId ?? 0` (702-705) and, on the wire, the
    // id `GetSceneObjectPart` answers nothing for. `Part: "absent"` is the
    // pin's null part proper: a local id recorded in the fixture that no scene
    // holds. `"beacon"` and `"beacon-child"` are the second object's two parts,
    // and the zero is the same rig's answer for a case that built no group.
    match row.part.as_str() {
        "root" => seats.root.unwrap_or(0),
        "arm" => seats.arm.unwrap_or(0),
        "beacon" => seats.beacon.unwrap_or(0),
        "beacon-child" => seats.beacon_child.unwrap_or(0),
        "absent" => absent,
        other => panic!("{}: the fixture names an unknown part {other}", row.name),
    }
}

/// One command through the frame, in the shape the circuit hands it: the word
/// parsed and `param1` as `LLClientView.cs` 11276-11285 converted it.
fn run(frame: &TerrainFrame, rig: &Rig, word: &str, param1: u32) -> TelehubOutcome {
    frame
        .telehub_command(TelehubInput {
            agent: uuid(&rig.agent),
            command: TelehubCommand::parse(word),
            param1,
        })
        .expect("the frame takes the request")
        .blocking_wait()
        .expect("the frame answers")
}

/// The commands a case runs before its recorded one, and for each whether it
/// addresses the linked child rather than the root — the pin's `PreludeWords`
/// (`tools/telehub-oracle/Program.cs` 762-768). Their replies and their saves
/// are thrown away, as the recording throws them away.
fn prelude(row: &CaseInput) -> Vec<(&'static str, bool)> {
    match row.prelude.as_str() {
        "none" => Vec::new(),
        "connect" => vec![("connect", false)],
        "connect-add-arm" => vec![("connect", false), ("spawnpoint add", true)],
        other => panic!("{}: the fixture names an unknown prelude {other}", row.name),
    }
}

/// Move or turn the stored root between two checks, through the production edit
/// path with the **group** kinds set: `apply_change` with `GROUP | POSITION |
/// ROTATION`, the decision a full edit, and the scale untouched at the identity.
///
/// The group branch is the one the recording's move is. The oracle writes
/// `hub.RootPart.GroupPosition` and `hub.RootPart.RotationOffset` directly
/// (`tools/telehub-oracle/Program.cs` 716-719), which are the pin's rigid field
/// writes — `SceneObjectPart.UpdateGroupPosition` (4779-4787) and the two
/// setters at 899-923 and 1012-1016, which store the value and touch physics,
/// and nothing else. The children's offsets and rotations are left alone, so
/// the whole linkset rides along and a child's `AbsolutePosition` follows its
/// root. `object_change::GROUP` (0x08) is that branch: `apply_group` runs
/// `set_root_position` (434-444) and `update_rotation` (460-473), both of which
/// write the root and only the root.
///
/// The part kinds alone would be a different write and would not reproduce it.
/// `POSITION | ROTATION` without `GROUP` addresses the root of a linkset, so
/// `apply` takes `apply_root` and runs `update_root_position` (416-429) — the
/// pin's `SceneObjectGroup.UpdateRootPosition` (5927-5947), which shifts every
/// child's offset by `(old - new) * inverse(rotation)` and so leaves the
/// children exactly where they stood in world space while the root moves out
/// from under them. `targets_replay.rs`'s `targets_move_part` runs that write,
/// for the reason that row gives: `SceneObjectGroup.AbsolutePosition`'s setter
/// (935-955) starts a crossing and returns without setting when the pose is
/// outside the region, so a group write is a no-op the part write is not. The
/// pose this item's rig writes is inside the region, so the group write is not
/// a no-op here, and `apply_group` asks `CanObjectEntry` for the position, which
/// the decision below grants.
fn move_root(frame: &TerrainFrame, root: u32, position: [f32; 3], rotation: [f32; 4]) {
    let change = crate::object_change::Change {
        kind: crate::object_change::GROUP
            | crate::object_change::POSITION
            | crate::object_change::ROTATION,
        position,
        rotation,
        scale: [1.0, 1.0, 1.0],
    };
    let decision = crate::object_change::EditDecision {
        can_edit: true,
        can_move: true,
        can_entry: true,
    };
    assert!(
        frame.objects.apply_change(root, change, decision).changed,
        "the edit did not move the root to {position:?} {rotation:?}"
    );
}

/// `ferroan_limit_hits_total{limit="<id>",action="refuse"}`.
fn refusals(id: &str) -> u64 {
    let prefix = format!("ferroan_limit_hits_total{{limit=\"{id}\",action=\"refuse\"}} ");
    for line in ferroan_diag::metrics().lines() {
        if let Some(rest) = line.strip_prefix(&prefix) {
            return rest.parse().expect("the counter is a number");
        }
    }
    0
}

/// The thirty-four recorded commands, replayed through a real frame.
#[test]
fn the_recorded_commands_are_the_pins_answers() {
    let fixture = fixture();
    let rig = &fixture.rig;
    let telehub = uuid(&rig.telehub);
    assert_eq!(
        fixture.cases.len(),
        34,
        "the recording has thirty-four cases"
    );

    for case in &fixture.cases {
        let row = &case.input;
        let expected = &case.expected;
        let name = &row.name;
        let present = row.group != "none";
        // The rig holds one object or two, in the order the oracle builds them,
        // because the graph hands out the local ids in that order and `Seats`
        // reads them back by uuid.
        let mut groups = Vec::new();
        if present {
            groups.push(hub_group(rig, row.group == "turned"));
        }
        if matches!(row.part.as_str(), "beacon" | "beacon-child") {
            groups.push(beacon_group(rig));
        }
        let (frame, feed) = telehub_frame(rig, groups);
        let seats = seats(&frame, rig, present);

        // The state the case starts from, as `Stored:` and `spawnPoints:` say.
        frame
            .set_telehub_object(if row.stored == "hub" {
                telehub
            } else {
                Uuid::nil()
            })
            .expect("the frame takes the install")
            .blocking_wait()
            .expect("the install answers");
        let seed: Vec<SpawnPoint> = row
            .spawn_points
            .iter()
            .flatten()
            .map(Offset::spawn)
            .collect();
        frame
            .set_telehub_spawn_points(seed)
            .expect("the frame takes the list")
            .blocking_wait()
            .expect("the list answers");

        for (word, from_arm) in prelude(row) {
            let param1 = if from_arm {
                seats.arm.expect("the prelude addresses the child")
            } else {
                seats.root.expect("the prelude addresses the root")
            };
            run(&frame, rig, word, param1);
        }
        drain(&feed);

        // What the pin does to the group after the prelude. The rotation a
        // `move` leaves is the one the group started with, and the position a
        // `turn` leaves is the one it started at, because the oracle writes the
        // one field its `After:` names (`Program.cs` 716-719).
        let start = if row.group == "turned" {
            rig.turned
        } else {
            UNTURNED
        };
        let moving = row.after == "move" || row.after == "move-turn";
        let turning = row.after == "turn" || row.after == "move-turn";
        match row.after.as_str() {
            "none" => {}
            "move" | "turn" | "move-turn" => move_root(
                &frame,
                seats.root.expect("the case moves a root"),
                if moving { rig.moved } else { rig.at_rest },
                if turning { rig.turned } else { start },
            ),
            // The same graph removal a delete performs (`Scene.cs` 2971): the
            // group is marked deleted, so the uuid and the local-id lookups
            // both answer null afterwards and the stored object goes stale.
            "remove" => assert!(
                frame
                    .objects
                    .remove_group(seats.root.expect("the case removes a root")),
                "{name}: the group did not leave the scene"
            ),
            other => panic!("{name}: the fixture names an unknown after {other}"),
        }
        drain(&feed);

        let outcome = run(
            &frame,
            rig,
            &row.command,
            param1_of(row, &seats, rig.absent_part),
        );

        // The pin's two ways of answering nothing: the `return` at 1586 or 1601,
        // and the `ArgumentOutOfRangeException` the unchecked `RemoveAt`
        // (`RegionSettings.cs` 503) throws. A stop is not a throw, so the
        // recorded `thrown` names only the second.
        match expected.thrown.as_deref() {
            Some("ArgumentOutOfRangeException") => assert_eq!(
                outcome.stopped,
                Some(TelehubStop::SpawnPointIndex),
                "{name}: the pin's RemoveAt threw and this port answered"
            ),
            None => assert_ne!(
                outcome.stopped,
                Some(TelehubStop::SpawnPointIndex),
                "{name}: this port refused the index where the pin removed it"
            ),
            Some(other) => {
                panic!("{name}: the pin threw {other}, which is not an outcome this replay matches")
            }
        }
        assert_eq!(
            outcome.replied, expected.replied,
            "{name}: the handler reached 1614 or it did not"
        );
        assert_eq!(
            outcome.stopped.is_none(),
            expected.replied,
            "{name}: a command that answered nothing answered nothing for one reason"
        );
        assert_eq!(
            outcome.saved,
            expected.saves == 1,
            "{name}: the pin ran {} Save() and this port ran {}",
            expected.saves,
            u8::from(outcome.saved)
        );
        assert_eq!(
            uuid(&expected.telehub_object),
            outcome.state.telehub_object,
            "{name}: the stored telehub object"
        );
        assert_eq!(
            expected.spawn_points.len(),
            outcome.state.spawn_points.len(),
            "{name}: the stored list holds {} rows and the pin stored {}",
            outcome.state.spawn_points.len(),
            expected.spawn_points.len()
        );
        for (stored, recorded) in outcome
            .state
            .spawn_points
            .iter()
            .zip(&expected.spawn_points)
        {
            bits(&format!("{name}: the stored yaw"), stored.yaw, recorded.yaw);
            bits(
                &format!("{name}: the stored pitch"),
                stored.pitch,
                recorded.pitch,
            );
            bits(
                &format!("{name}: the stored distance"),
                stored.distance,
                recorded.distance,
            );
        }

        // The reply the viewer got. `replied` is whether one went out, so the
        // feed carries exactly as many packets as `infos` names and every one
        // of them is a `TelehubInfo`.
        let packets = feed.take_avatar_packets(usize::MAX);
        let infos: Vec<&ferroan_protocol::msgs::TelehubInfo> = packets
            .iter()
            .map(|packet| match packet {
                AvatarPacket::TelehubInfo(info) => info.as_ref(),
                _ => panic!("{name}: a telehub command sends a TelehubInfo and nothing else"),
            })
            .collect();
        assert_eq!(
            infos.len(),
            expected.infos.len(),
            "{name}: the viewer got {} packets and the pin sent {}",
            infos.len(),
            expected.infos.len()
        );
        for (got, recorded) in infos.iter().zip(&expected.infos) {
            assert_eq!(
                got.telehub_block.object_id,
                uuid(&recorded.object_id),
                "{name}: the packet's object"
            );
            let bytes = STANDARD
                .decode(&recorded.object_name_bytes)
                .unwrap_or_else(|error| panic!("{name}: the recorded name is not base64: {error}"));
            assert_eq!(
                got.telehub_block.object_name, bytes,
                "{name}: the packet's name bytes, which `Utils.StringToBytes` wrote with one trailing NUL and the empty string with none"
            );
            let text = String::from_utf8(bytes)
                .unwrap_or_else(|error| panic!("{name}: the recorded name is not UTF-8: {error}"));
            let name = match text.strip_suffix('\0') {
                Some(stripped) => stripped,
                None => text.as_str(),
            };
            assert_eq!(
                name, recorded.object_name,
                "{name}: the name behind the bytes"
            );
            quaternion(
                &format!("{name}: TelehubRot"),
                got.telehub_block.telehub_rot.to_array(),
                recorded.rot,
            );
            vector(
                &format!("{name}: TelehubPos"),
                got.telehub_block.telehub_pos.to_array(),
                recorded.pos,
            );
            assert_eq!(
                got.spawn_point_block.len(),
                recorded.spawn_points.len(),
                "{name}: the packet carries {} spawn-point blocks and the pin sent {}",
                got.spawn_point_block.len(),
                recorded.spawn_points.len()
            );
            for (block, point) in got.spawn_point_block.iter().zip(&recorded.spawn_points) {
                vector(
                    &format!("{name}: a spawn-point block"),
                    block.spawn_point_pos.to_array(),
                    *point,
                );
            }
        }
    }
}

/// The bound a `spawnpoint add` runs into, which the pin does not have.
///
/// `l_SpawnPoints.Add` (`RegionSettings.cs` 495-498) is an unconditional
/// `List.Add`, so a viewer could fill the region's rows without limit and every
/// store write would then read them back. [`spawn_points_overflow`]
/// (`telehub.rs` 375-377) refuses at [`MAX_SPAWN_POINTS`] rows, reports under
/// `region.spawn-points` — the id the row reader and the settings writer already
/// bound — and still answers, because the pin's `AddSpawnPoint` returns to the
/// `break` at 1603 and the reply at 1614 runs.
#[test]
fn the_spawn_point_bound_is_the_settings_rows_and_one_past() {
    let fixture = fixture();
    let rig = &fixture.rig;
    let telehub = uuid(&rig.telehub);
    let (frame, feed) = telehub_frame(rig, vec![hub_group(rig, false)]);
    let root = local_id(&frame, &telehub);

    // A connected telehub with the list already at the bound. `connect` clears
    // it (50-53), so the install runs after and the list the bound test reads
    // is the one this row puts there.
    frame
        .telehub_command(TelehubInput {
            agent: uuid(&rig.agent),
            command: TelehubCommand::Connect,
            param1: root,
        })
        .expect("the frame takes the request")
        .blocking_wait()
        .expect("the connect answers");
    let bound = bound();
    let full: Vec<SpawnPoint> = (0..bound)
        .map(|index| SpawnPoint {
            yaw: 0.0,
            pitch: 0.0,
            distance: index as f32,
        })
        .collect();
    frame
        .set_telehub_spawn_points(full)
        .expect("the frame takes the list")
        .blocking_wait()
        .expect("the list answers");
    drain(&feed);

    let before = refusals(ferroan_diag::REGION_SPAWN_POINTS);
    let outcome = run(&frame, rig, "spawnpoint add", root);
    let refused = refusals(ferroan_diag::REGION_SPAWN_POINTS) - before;

    assert_eq!(
        refused, 1,
        "the refusal past the bound reports once under region.spawn-points"
    );
    assert_eq!(
        outcome.state.spawn_points.len(),
        bound,
        "the list kept the first {bound} rows and refused the 257th"
    );
    assert!(
        outcome.replied && !outcome.saved,
        "the reply at 1614 still runs and no Save() does: {:?} {}",
        outcome.stopped,
        outcome.saved
    );
    assert!(
        outcome
            .state
            .spawn_points
            .iter()
            .all(|spawn| spawn.distance >= 0.0),
        "the refused row left the stored ones alone"
    );
}

/// The job the frame thread admits next, polled to a deadline the way
/// `set_home.rs`'s own reader does: the frame drains its inbound on its own
/// tick, so one `try_recv` could read the queue before the tick that fills it.
fn admitted_job(inbox: &mut crate::set_home::SetHomeInbox) -> crate::set_home::SetHomeJob {
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(5);
    loop {
        match inbox.try_recv() {
            Ok(job) => return job,
            Err(tokio::sync::mpsc::error::TryRecvError::Empty) => {
                assert!(
                    std::time::Instant::now() < deadline,
                    "the frame admitted no set-home job"
                );
                std::thread::sleep(std::time::Duration::from_millis(20));
            }
            Err(tokio::sync::mpsc::error::TryRecvError::Disconnected) => {
                panic!("the set-home queue closed under the test")
            }
        }
    }
}

/// The other half of row P5.22: the set-home allow Q658b froze as a fact in
/// `apply_set_home` (`scene_set_home.rs` 93-100) and left to this item to fill.
/// `frame/tests/set_home.rs` witnesses the arm twice already — with the field
/// written by hand, and with the two posts the region's startup runs
/// (`set_telehub_object`) — and this witnesses the third writer, the (260)
/// `telehub` `connect`, on one frame with nothing else changed between the two
/// requests.
///
/// The parcel is owned by an avatar that is neither the requester nor the
/// telehub's owner and carries no group, so the telehub is the only arm that
/// can admit the request: before the connect the pin's `IsNotZero` refusal
/// (2659-2660) is what answers, and after it the group arm at 2673 fires. The
/// position is the one inside the 256 m cover `set_home.rs` uses, and the rig's
/// telehub stands at `at_rest`, which the same cover holds.
#[test]
fn a_runtime_connect_is_the_install_the_set_home_arm_reads() {
    let fixture = fixture();
    let rig = &fixture.rig;
    let agent = uuid(&rig.agent);
    let telehub = uuid(&rig.telehub);
    let inside: [f32; 3] = [128.0, 128.0, 22.0];
    let look: [f32; 3] = [64.0, 72.0, 1.57];

    let config =
        Config::parse("[Startup]\nphysics = Jolt\n\n\n[InWorldz.Phlox]\nChatThrottle = false\n")
            .unwrap();
    let frame = TerrainFrame::with_object_settings(
        None,
        Some(crate::parcels::test_parcel_cover(
            Uuid::from_u128(0x743b_0001),
            0,
        )),
        Arc::new(vec![hub_group(rig, false)]),
        None,
        PhysicsScaleLimits::default(),
        true,
        true,
        String::new(),
        config,
    )
    .expect("the frame starts");
    let (_seat, feed, _seeds) = attach(&frame, agent);
    let mut inbox = frame
        .set_home_inbox()
        .expect("the region takes the queue once");

    // Nothing installed: the scene opens on the nil uuid, which is the state a
    // region holding no telehub row stays in.
    frame.set_home(agent, inside, look).unwrap();
    assert!(
        !admitted_job(&mut inbox).telehub_here,
        "a frame that has connected no telehub answers the pin's refusal"
    );

    // The connect the packet carries, through the frame's own leg and not
    // through the setter: `TelehubManager.Connect` (48-54) assigns the group's
    // root uuid, which is the field `apply_set_home` reads.
    let outcome = run(&frame, rig, "connect", local_id(&frame, &telehub));
    assert!(
        outcome.saved,
        "the connect saved, so the region's write worker has a row to store"
    );
    assert_eq!(
        outcome.state.telehub_object, telehub,
        "the column the reply and the set-home arm both read"
    );
    drain(&feed);

    frame.set_home(agent, inside, look).unwrap();
    let job = admitted_job(&mut inbox);
    assert!(
        job.telehub_here,
        "the group arm at 2673 fires off the field the connect wrote"
    );
    assert_eq!(job.agent, agent, "the request's own actor");
    assert_eq!(job.position, inside, "and the packet's own position");
}
