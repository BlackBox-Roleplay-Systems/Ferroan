// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

//! Q653's and Q704's ban and access enforcement rows, replayed from the
//! access-list oracle's fixture at the pin
//! 7dbaf74dd6d4c520d31875b7e37a31fade29323a.
//!
//! `tools/access-list-oracle` drives the pin's own `LandManagementModule` and
//! `LandObject` over real `ScenePresence`s and records what they answered.
//! This file reads that record back and asks [`Scene::ban_enforcement_movement`]
//! and the three judgement functions the same questions, so a change to the
//! port that moves an alert, a lift, a forced-set bit or a properties packet
//! reddens here rather than in a viewer.
//!
//! The fixture is the evidence and nothing here rebuilds a decision: every
//! compared value is read off the port after the drive, and every expected
//! value is a field of `fixtures/access-list/observations.json`.
//!
//! # What the drive vocabulary means on this side
//!
//! The oracle drives four module entry points, and Ferroan folds the pin's two
//! caller-side movement gates (`ScenePresence.cs` 4741-4744 and 4747-4751)
//! into [`Scene::ban_enforcement_movement`], which runs both legs for every
//! root the tick admits. So a row's drive is reproduced by opening the gate
//! the row's handler sits behind and closing the other:
//!
//! - `enforce` (536-554's first handler alone) and `movement`: the 0.25 m
//!   squared leg open, the 16 m one closed.
//! - `line` and `significant` (523-530): the reverse.
//! - `tick` (4736-4756's pair): both open.
//! - `judge`: no drive at all; the three judgement functions are called on the
//!   parcel under the case's own coordinates.
//!
//! The pin's handlers carry no distance gate of their own — 525 is the
//! child-and-NPC test and 538 the child test — so opening a caller gate is the
//! only way to reach a handler the pin reaches through `Update`. The two rows
//! that recorded nothing did so through 525 and 538, and both are replayed
//! through the tick's own child and NPC answers.
//!
//! # Four fields the replay does not compare on the way out
//!
//! `presenceSends` is the pin's harness `TestClient`, and it carries two
//! different sends: the ban-line properties the significant leg raises at
//! 528-529, and the entry leg's `SendLandUpdate` at 517. Ferroan splits them —
//! the first is `parcel_out`, compared below; the second is the
//! parcel-crossing pass's (`deliver_notify`, frame.rs 15406-15412), which this
//! replay does not run. The two counts are compared on the `line`,
//! `significant` and `tick` rows, where the entry leg is not what sends, and
//! the `enforce`, `movement` and `judge` rows are asked only that the port
//! sent nothing.
//!
//! `after.parcel` is the entry trigger's stamp: the pin's handler writes
//! `currentParcelUUID` (449-465) and Ferroan's parcel-crossing pass writes
//! `avatar.parcel` after this pass returns (frame.rs 32204-32205). The setup
//! side of it *is* compared, because the stamp is what the entry leg's 459
//! re-check reads and a replay that landed with a different stamp would be
//! answering a different question.
//!
//! An NPC's alert is not observable on this side, and the two sides differ on
//! it rather than meeting on a null client. The oracle's NPC carries the
//! harness `TestClient` and records `You are banned from parcel` on it —
//! `an-npc-is-enforced-but-gets-no-line` records that alert with
//! `npcClientNull: false` — while a Ferroan NPC carries no viewer and
//! `Scene::send` drops for one (frame.rs 14118-14122).
//! The NPC rows are therefore asked for the enforcement — the position, the
//! forced set and the absent line packet — and for no alert, and the drop is
//! recorded in this row's report rather than papered over with a viewer the
//! pin's NPC does not have.
//!
//! `godLevel` has no counterpart: Ferroan's administrator rule is the closure
//! [`crate::parcels::ParcelMap::set_administrator`] installs, and the fixture
//! records the pin's `sp.GodController.UserLevel` beside the two answers it
//! produces. The row's exemption is compared through `god`, which is the fold
//! both judgements read (`Scene.Permissions.IsGod` 883-895 and
//! `IsAdministrator` 911-923 are the same fold).
//!
//! # The group-access fact
//!
//! The judgement the pin asks is `LandObject.IsRestrictedFromLand`, which reads
//! `HasGroupAccess` off the presence's client (843). Ferroan's caller collects
//! that fact instead, off the viewer's rights map
//! ([`Scene::has_group_access`]), so an NPC — which carries no viewer — answers
//! false here where the pin's swapped client answers the parcel's own group.
//! The `judge` rows hand [`PresenceFacts`] to the judgement the way the port's
//! own caller does, which pins the judgement's use of the fact and not where
//! the fact is collected; the collection difference is recorded in this row's
//! report.
//!
//! # The two facts the row's prose gets wrong
//!
//! The teleport-home leg (`LandManagementModule.cs` 412-416) is dead code at
//! the pin, so every forced row records the walk's answer and never a teleport
//! home; and a god is exempt at `IsBannedFromLand` and `IsRestrictedFromLand`,
//! so the god row records no alert and no move. Both are recorded as the pin
//! answers them and both are what this replay compares. TB401 and
//! `docs/found/Q653.md` carry the pair.

use super::*;
use crate::frame::scene_ban_enforcement::{
    PresenceFacts, is_banned_from_land, is_either_banned_or_restricted, is_restricted_from_land,
};
use crate::height::Heightmap;
use crate::npc::{NpcRecord, PresenceType};
use crate::parcels::{LandAccess, ParcelBand};
use serde::Deserialize;
use std::collections::HashMap;
use std::path::Path;
use std::sync::{Arc, Mutex};

/// The pin the fixture records at: Pin10, the row's pin.
const PIN: &str = "7dbaf74dd6d4c520d31875b7e37a31fade29323a";

/// The fixed instant the replay seeds its expiry offsets from and the wall
/// seam reads, the same convention `parcels::access`'s replay uses.
const REF_SECS: i32 = 1_700_000_000;

/// The flat ground every case region carries. The oracle overwrites the
/// PinHead island `LoadWorldMap` (`Scene.cs` 2320-2382) generated with a
/// `TerrainChannel` at this height, and the enforcement ceiling is
/// `GetGroundHeight` plus `BanLineSafeHeight` (361-368), so a replay that left
/// the ground at the port's zero would answer every height-gated number 20 m
/// out.
const TERRAIN: f32 = 20.0;

/// The region's side in metres, the fixture's `regionSize`, and the cell count
/// of the flat map it implies.
const REGION: i32 = 256;
const CELLS: usize = 65_536;

/// The rows the fixture carries and the steps they hold. A row that stops being
/// recorded reddens here before it can pass unnoticed.
const ROWS: usize = 50;
const STEPS: usize = 59;
const JUDGE_STEPS: usize = 21;
const PROPERTY_RECORDS: usize = 4;
const PRESENCE_RECORDS: usize = 3;
/// The nineteen `enforce` steps' recorded `EnforceBans` return, split.
const ENFORCED_TRUE: usize = 8;
const ENFORCED_FALSE: usize = 11;

/// A millimetre: the fixture writes the C# `Vector3` components and the port
/// answers in `f32`, and every value either row produces here is exact in
/// both, so this only absorbs a last-bit difference and nothing a viewer could
/// see.
const TOLERANCE: f64 = 1e-3;

fn fixture_path() -> std::path::PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../fixtures/access-list/observations.json")
}

fn fixture() -> Fixture {
    let text = std::fs::read_to_string(fixture_path()).expect("the fixture reads");
    serde_json::from_str(&text).expect("the fixture parses")
}

#[derive(Deserialize)]
struct Fixture {
    revision: String,
    users: HashMap<String, String>,
    enforcement: Vec<Row>,
}

#[derive(Deserialize)]
struct Row {
    input: Input,
    observed: Observed,
}

/// The case's own seed. The fields the fixture records but this replay does not
/// need — `seedFlags`, `parcelOwner`, `groupId`, the per-band seed lists — are
/// already resolved in `Observed::parcels`, which carries the flags, the owner,
/// the group and the rows the pin's own `LandData` ended up holding.
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Input {
    id: String,
    agent: String,
    #[serde(default)]
    tax_free: bool,
    #[serde(default)]
    estate_managers: bool,
    #[serde(default)]
    disable_parcel_bans: bool,
    #[serde(default)]
    show_parcel_bans_lines: bool,
    #[serde(default)]
    ban_line_safe_height: f32,
    x: f64,
    y: f64,
    z: f64,
    #[serde(default)]
    velocity: Option<Vec<f64>>,
    #[serde(default)]
    forced: bool,
    #[serde(default)]
    last_allowed: Option<Vec<f64>>,
    #[serde(default)]
    npc: bool,
    #[serde(default)]
    npc_owner: Option<String>,
    #[serde(default)]
    npc_client_null: bool,
    #[serde(default)]
    group_member: bool,
    #[serde(default)]
    child_agent: bool,
    #[serde(default)]
    no_presence: bool,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Observed {
    agent: String,
    terrain: f32,
    safe_height: f32,
    forceful_bans: bool,
    show_lines: bool,
    god: bool,
    tax_free: bool,
    parcels: Vec<Option<Band>>,
    steps: Vec<Step>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Band {
    local_id: i32,
    global_id: String,
    flags: u32,
    owner: String,
    group: String,
    access: Vec<AccessRow>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct AccessRow {
    agent: String,
    expires_offset: Option<i32>,
    entry_flags: u32,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Step {
    drive: String,
    judgements: Option<Judgements>,
    alerts: Vec<String>,
    properties: Vec<Properties>,
    presence_sends: Vec<serde_json::Value>,
    /// `LandManagementModule.EnforceBans`'s own return (357's "returns true if
    /// enforced"). Only an `enforce` step has one; every other drive records
    /// `null`, and a row that records a bool outside the `enforce` drive is a
    /// fixture the replay would be reading wrong.
    enforced: Option<bool>,
    before: Option<State>,
    after: Option<State>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Judgements {
    banned: bool,
    restricted: bool,
    either: bool,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Properties {
    sequence_id: i32,
    snap_selection: bool,
    request_result: i32,
    land_local_id: i32,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct State {
    position: Vec<f64>,
    velocity: Vec<f64>,
    last_allowed: Vec<f64>,
    forced: bool,
    parcel: String,
}

/// The same five fields as the port answers them.
#[derive(Clone, Copy)]
struct Answered {
    position: [f32; 3],
    velocity: [f32; 3],
    last_allowed: [f32; 3],
    forced: bool,
    parcel: Option<Uuid>,
}

fn uuid(fixture: &Fixture, name: &str) -> Uuid {
    let text = fixture
        .users
        .get(name)
        .unwrap_or_else(|| panic!("the fixture's users carry {name}"));
    Uuid::parse_str(text).unwrap_or_else(|error| panic!("the fixture's {name} parses: {error}"))
}

fn parse(text: &str) -> Uuid {
    Uuid::parse_str(text).unwrap_or_else(|error| panic!("the fixture's id parses: {error}"))
}

/// The absolute expiry an offset stands for: the null offset is the absolute 0,
/// the never-expiring row (`LandObject.cs` 981, 897).
fn absolute(offset: Option<i32>) -> i32 {
    offset.map_or(0, |offset| REF_SECS + offset)
}

fn vector(values: &[f64]) -> [f32; 3] {
    assert_eq!(values.len(), 3, "a vector is three components");
    [values[0] as f32, values[1] as f32, values[2] as f32]
}

fn close(actual: f32, expected: f64, what: &str) {
    assert!(
        (f64::from(actual) - expected).abs() < TOLERANCE,
        "{what}: the port answers {actual}, the pin recorded {expected}"
    );
}

/// The world one row builds: the bands the fixture recorded, the estate and the
/// administrator rule the exemptions read, the flat ground, and the presence
/// the case lands — or no presence, for the two rows that name one.
struct World {
    scene: Scene,
    parcels: Arc<crate::parcels::ParcelMap>,
    terrain: Heightmap,
    sent: Arc<Mutex<Vec<Vec<u8>>>>,
    feed: Option<Arc<ViewerFeed>>,
    agent: Uuid,
}

impl World {
    fn build(fixture: &Fixture, row: &Row) -> World {
        let input = &row.input;
        let observed = &row.observed;
        let agent = uuid(fixture, &input.agent);

        // The bands, in the fixture's own order: one covers the region, two
        // split it at x = 128 m, the split the oracle's 64-cell bitmap carries.
        let bands: Vec<&Band> = observed.parcels.iter().flatten().collect();
        let two = bands.len() == 2;
        let stored: Vec<ParcelBand> = bands
            .iter()
            .enumerate()
            .map(|(index, band)| {
                let (min_x, max_x) = if two {
                    if index == 0 { (0, 128) } else { (128, REGION) }
                } else {
                    (0, REGION)
                };
                ParcelBand {
                    min_x,
                    max_x,
                    owner: parse(&band.owner),
                    group: parse(&band.group),
                    flags: band.flags,
                    name: format!("band{}", band.local_id),
                }
            })
            .collect();
        let mut map = crate::parcels::test_parcel_bands(&stored);
        // The case's rows go on after the box, as region open stores them.
        for (index, band) in bands.iter().enumerate() {
            let access: Vec<LandAccess> = band
                .access
                .iter()
                .map(|entry| LandAccess {
                    agent: uuid(fixture, &entry.agent),
                    flags: entry.entry_flags,
                    expires: absolute(entry.expires_offset),
                })
                .collect();
            let mut parcel = map.parcels()[index].clone();
            parcel.access = access;
            let mut next = map
                .replaced(parcel.local_id, parcel)
                .expect("the seeded band");
            next.update_geometry(None);
            map = next;
        }
        let parcels = Arc::new(map);

        // The estate the exemptions and the significant-movement gate read.
        let managers = if input.estate_managers {
            vec![uuid(fixture, "manager")]
        } else {
            Vec::new()
        };
        parcels.set_estate(
            Some(uuid(fixture, "estateOwner")),
            managers,
            observed.tax_free,
        );
        // The administrator rule is the pin's `Permissions.IsAdministrator`
        // fold, which is also `IsGod`, so one closure answers both and the god
        // row's exemption comes off it.
        let god = observed.god;
        let actor = agent;
        parcels.set_administrator(Arc::new(move |agent| god && agent == actor));

        let terrain = Heightmap::from_cells(REGION, REGION, vec![TERRAIN; CELLS]);
        let mut scene = scene_with(&parcels);
        *scene.wall_override.lock().unwrap() = Some(i64::from(REF_SECS) * 1_000_000_000);
        let sent = Arc::new(Mutex::new(Vec::new()));
        let record = Arc::clone(&sent);
        scene.parcel_out = Some(Arc::new(move |_agent, element| {
            record
                .lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner())
                .push(element.to_vec());
        }));
        // The three module fields the oracle reads back out of the module, and
        // the estate flag the significant-movement gate reads off the live
        // model (527).
        scene.region_info.estate.tax_free = observed.tax_free;
        scene.ban_lines.forceful = observed.forceful_bans;
        scene.ban_lines.show_lines = observed.show_lines;
        scene.ban_lines.safe_height = observed.safe_height;

        let feed = if input.no_presence {
            None
        } else if input.npc {
            // An NPC carries no viewer, so it lands without one: the sibling
            // case does the same, and `ban_enforcement_movement` admits a
            // presence with no viewer behind it.
            arrive_in(&mut scene, agent, [128.0, 128.0, input.z as f32]);
            let avatar = scene.presences.get_mut(&agent).expect("the NPC presence");
            avatar.presence = PresenceType::Npc;
            // The port reads the owner off the NPC record, and the pin's null
            // client (962-964) is a record that is not there.
            if let Some(owner) = input.npc_owner.as_ref().filter(|_| !input.npc_client_null) {
                scene.npcs.insert(
                    agent,
                    NpcRecord {
                        first_name: String::new(),
                        last_name: String::new(),
                        owner: uuid(fixture, owner),
                        sense_as_agent: true,
                        born_ms: 0,
                        circuit_code: 0,
                        active_group_id: Uuid::nil(),
                        profile_about: String::new(),
                        profile_image: Uuid::nil(),
                    },
                );
            }
            None
        } else {
            let (feed, _) = open_viewer_flags(&mut scene, agent, true, 1 << 7);
            // The arrival stamp is what the entry leg's 459 re-check reads, and
            // the oracle's presence lands at the harness client's own default
            // position before the case moves it: x = 128 m, which is the east
            // band of a two-band case and the only band of a one-band one. That
            // is the stamp every recorded row's `before.parcel` carries, and
            // the replay drives that setup rather than one where the stamp
            // agrees with the parcel under the avatar.
            arrive_in(&mut scene, agent, [128.0, 128.0, input.z as f32]);
            arm_initial(&mut scene, agent);
            Some(feed)
        };
        if input.child_agent
            && let Some(avatar) = scene.presences.get_mut(&agent)
        {
            avatar.body.set_child(true);
        }
        sent.lock().unwrap().clear();
        World {
            scene,
            parcels,
            terrain,
            sent,
            feed,
            agent,
        }
    }

    /// The case's own seed, written onto the presence the way the oracle writes
    /// it after the presence lands: the position, the velocity, the last
    /// allowed position and the forced set. The stamp is left where the arrival
    /// put it, because that is the value the row recorded.
    fn seed(&mut self, input: &Input) {
        let Some(avatar) = self.scene.presences.get_mut(&self.agent) else {
            return;
        };
        avatar.pose.position = [input.x as f32, input.y as f32, input.z as f32];
        avatar.pose.velocity = input
            .velocity
            .as_ref()
            .map(|velocity| vector(velocity))
            .unwrap_or([0.0; 3]);
        // A null `lastAllowed` leaves the pin's `Vector3.Zero`, which is the
        // `[0, 0, 0]` the rows record, so nothing is written and the port's own
        // default has to stand.
        if let Some(last) = input.last_allowed.as_ref() {
            avatar.last_known_allowed = vector(last);
        }
        avatar.forced = input.forced;
    }

    /// The two caller gates, opened and closed per the drive.
    fn anchors(&mut self, drive: &str) {
        let Some(avatar) = self.scene.presences.get_mut(&self.agent) else {
            return;
        };
        let position = avatar.pose.position;
        let behind = [position[0] - 5.0, position[1], position[2]];
        match drive {
            "enforce" | "movement" => {
                avatar.last_move = behind;
                avatar.pos_last_significant_move = position;
            }
            "line" | "significant" => {
                avatar.last_move = position;
                avatar.pos_last_significant_move = behind;
            }
            "tick" => {
                avatar.last_move = behind;
                avatar.pos_last_significant_move = behind;
            }
            other => panic!("unknown drive {other}"),
        }
    }

    /// The drive's run, and for an `enforce` step the port's own `EnforceBans`
    /// bool. The pin's oracle calls `EnforceBans(GetLandObject(x, y), avatar)`
    /// directly for that drive, so this does too and returns what it answered.
    /// Every other drive goes through `ban_enforcement_movement`, which the
    /// pin's two handlers reach through `CheckForSignificantMovement` and which
    /// answers nothing, as 464 and 545 discard the bool.
    fn run(&mut self, drive: &str, fixture: &Fixture, input: &Input) -> Option<bool> {
        self.anchors(drive);
        if drive != "enforce" {
            self.scene.ban_enforcement_movement(Some(&self.terrain));
            return None;
        }
        let facts = self.facts(fixture, input);
        let parcels = Arc::clone(&self.parcels);
        let parcel = parcels
            .at_metres(input.x as f32, input.y as f32)
            .unwrap_or_else(|| panic!("a parcel under ({}, {})", input.x, input.y));
        Some(self.scene.enforce_bans(
            self.agent,
            parcel,
            &parcels,
            Some(&self.terrain),
            REF_SECS,
            &facts,
        ))
    }

    /// The presence facts the port's caller collects for one agent, which the
    /// three judgements and `enforce_bans` both read.
    fn facts(&self, fixture: &Fixture, input: &Input) -> PresenceFacts {
        PresenceFacts {
            present: !input.no_presence,
            is_npc: input.npc,
            npc_owner: input
                .npc_owner
                .as_ref()
                .filter(|_| !input.npc_client_null)
                .map(|owner| uuid(fixture, owner)),
            group_access: input.group_member,
        }
    }

    /// The three judgements the `judge` rows record, on the parcel under the
    /// case's own coordinates and with the facts the port's caller collects.
    fn judge(&self, fixture: &Fixture, input: &Input) -> Judgements {
        let parcel = self
            .parcels
            .at_metres(input.x as f32, input.y as f32)
            .unwrap_or_else(|| panic!("a parcel under ({}, {})", input.x, input.y));
        let facts = self.facts(fixture, input);
        Judgements {
            banned: is_banned_from_land(&self.parcels, parcel, self.agent, REF_SECS),
            restricted: is_restricted_from_land(
                &self.parcels,
                parcel,
                self.agent,
                REF_SECS,
                &facts,
            ),
            either: is_either_banned_or_restricted(
                &self.parcels,
                parcel,
                self.agent,
                REF_SECS,
                &facts,
            ),
        }
    }

    /// The five fields a recorded state carries, in the port's own types.
    fn state(&self) -> Option<Answered> {
        let avatar = self.scene.presences.get(&self.agent)?;
        Some(Answered {
            position: avatar.pose.position,
            velocity: avatar.pose.velocity,
            last_allowed: avatar.last_known_allowed,
            forced: avatar.forced,
            parcel: avatar.parcel,
        })
    }

    /// The local id the stored parcel carries, or `None` when the stamp names
    /// no parcel this map holds.
    fn local_id(&self, stamp: Uuid) -> Option<i32> {
        self.parcels
            .parcels()
            .iter()
            .find(|parcel| parcel.id == stamp)
            .map(|parcel| parcel.local_id)
    }

    fn clear(&self) {
        self.sent.lock().unwrap().clear();
    }

    fn packets(&self) -> Vec<Vec<u8>> {
        self.sent
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .clone()
    }

    /// The alerts one feed received, in order, and nothing else it received.
    fn alerts(&self) -> Vec<String> {
        let Some(feed) = &self.feed else {
            return Vec::new();
        };
        feed.take_avatar_packets(usize::MAX)
            .into_iter()
            .filter_map(|packet| match packet {
                AvatarPacket::Alert(text) => Some(text),
                _ => None,
            })
            .collect()
    }
}

#[test]
fn every_enforcement_row_matches_the_pin() {
    let fixture = fixture();
    assert_eq!(
        fixture.revision, PIN,
        "the fixture records a different pin than the row's"
    );
    assert_eq!(
        fixture.enforcement.len(),
        ROWS,
        "the enforcement rows the oracle recorded"
    );

    let mut steps = 0;
    let mut judged = 0;
    let mut properties = 0;
    let mut presence = 0;
    let mut enforced = 0;
    let mut not_enforced = 0;
    let mut no_bool = 0;
    for row in &fixture.enforcement {
        check_row(&fixture, row);
        for step in &row.observed.steps {
            steps += 1;
            judged += usize::from(step.drive == "judge");
            properties += step.properties.len();
            presence += step.presence_sends.len();
            match step.enforced {
                Some(true) => enforced += 1,
                Some(false) => not_enforced += 1,
                None => no_bool += 1,
            }
        }
    }
    assert_eq!(steps, STEPS, "the steps across the rows");
    assert_eq!(judged, JUDGE_STEPS, "the judgement steps");
    assert_eq!(properties, PROPERTY_RECORDS, "the properties records");
    assert_eq!(presence, PRESENCE_RECORDS, "the presence sends");
    // 357's return on the nineteen `enforce` steps, and `null` on the
    // forty that are not. A regeneration that dropped the field would
    // read as forty more nulls and redden here.
    assert_eq!(enforced, ENFORCED_TRUE, "the rows EnforceBans enforced");
    assert_eq!(not_enforced, ENFORCED_FALSE, "the rows it did not");
    assert_eq!(
        no_bool,
        STEPS - ENFORCED_TRUE - ENFORCED_FALSE,
        "the null bools"
    );
}

fn check_row(fixture: &Fixture, row: &Row) {
    let input = &row.input;
    let observed = &row.observed;
    assert_eq!(observed.agent, input.agent, "the row records its own agent");
    assert!(
        (observed.terrain - TERRAIN).abs() < f32::EPSILON,
        "{}: the region's ground",
        input.id
    );
    assert!(
        (observed.safe_height - input.ban_line_safe_height).abs() < f32::EPSILON,
        "{}: the module's own BanLineSafeHeight, read back out of it",
        input.id
    );
    // 147-148: `DisableParcelBans` forces the show flag off beside the
    // forceful-bans fold, so the two the module reads back are not the two the
    // config carries.
    assert_eq!(
        observed.show_lines,
        input.show_parcel_bans_lines && !input.disable_parcel_bans,
        "{}: the show flag, after 147-148's fold",
        input.id
    );
    assert_eq!(
        observed.forceful_bans, !input.disable_parcel_bans,
        "{}: 147-148's DisableParcelBans fold",
        input.id
    );
    assert_eq!(
        observed.tax_free, input.tax_free,
        "{}: the estate's TaxFree",
        input.id
    );

    let mut world = World::build(fixture, row);
    for step in &observed.steps {
        let label = format!("{} / {}", input.id, step.drive);
        world.seed(input);
        world.clear();
        if let Some(recorded) = &step.before {
            let before = world
                .state()
                .unwrap_or_else(|| panic!("{label}: the case's presence is missing"));
            assert_state(&label, &before, recorded);
            // The stamp is compared by local id: the port's builder stores its
            // own parcel ids and the fixture records the pin's `LandData` ones,
            // and the two agree on the order the bands were added in.
            let stamp = world.local_id(before.parcel.unwrap_or_default());
            let wanted = observed
                .parcels
                .iter()
                .flatten()
                .find(|band| band.global_id == recorded.parcel)
                .map(|band| band.local_id)
                .unwrap_or_else(|| {
                    panic!(
                        "{}: the recorded stamp {} names one of the row's bands",
                        input.id, recorded.parcel
                    )
                });
            assert_eq!(
                stamp,
                Some(wanted),
                "{label}: the arrival stamp the entry leg's 459 re-check reads"
            );
        } else {
            assert!(
                world.scene.presences.is_empty(),
                "{label}: the row records no presence"
            );
        }

        let mut port_bool = None;
        if step.drive == "judge" {
            let answered = step
                .judgements
                .as_ref()
                .unwrap_or_else(|| panic!("{label}: a judgement row with no record"));
            let got = world.judge(fixture, input);
            assert_eq!(got.banned, answered.banned, "{label}: IsBannedFromLand");
            assert_eq!(
                got.restricted, answered.restricted,
                "{label}: IsRestrictedFromLand"
            );
            assert_eq!(
                got.either, answered.either,
                "{label}: IsEitherBannedOrRestricted"
            );
        } else {
            port_bool = world.run(&step.drive, fixture, input);
        }

        if input.npc {
            // The port's NPC has no viewer and `Scene::send` drops for one, as
            // the file header records.
            assert!(
                world.alerts().is_empty(),
                "{label}: an NPC's alert reaches no feed"
            );
        } else {
            assert_eq!(world.alerts(), step.alerts, "{label}: the alerts");
        }

        let after = world.state();
        if let Some(recorded) = &step.after {
            let answered = after.unwrap_or_else(|| panic!("{label}: the presence vanished"));
            assert_state(&label, &answered, recorded);
        } else {
            assert!(after.is_none(), "{label}: the presence appeared");
        }

        // 357's "returns true if enforced", which the `enforce` rows record and
        // every other drive records as `null`. The `enforce` drive calls the
        // port's own `enforce_bans` and compares that bool, as the pin's oracle
        // calls `EnforceBans(GetLandObject(x, y), avatar)`; the other drives
        // answer nothing and record nothing.
        //
        // The pin's structure makes the two agree independently of this
        // comparison, which is why an earlier shape of the replay could read
        // the bool off the forced set: every `return false` (367, 391, 430) is
        // preceded by `forcedPosition.Remove` (365, 389, 428), and every
        // `return true` (405, 424) is reached only after `ForceAvatarToPosition`,
        // whose add (446) sits above the god's early return (436). Two
        // exceptions exist and neither reaches a recorded row: a god that got to
        // a `true` path — impossible, since a god is exempt at both judgements
        // (873–888, 904–919) and 426–431 answers false — and the dead teleport
        // arm (412–416), which removes from the set and still returns true; it
        // never runs at the pin, and TB401 is why. The direct comparison is what
        // makes that argument a note rather than a load-bearing inference.
        if step.drive == "enforce" {
            let enforced = step
                .enforced
                .unwrap_or_else(|| panic!("{label}: an enforce row records its bool"));
            assert_eq!(
                port_bool,
                Some(enforced),
                "{label}: 357's return, read off the port's own enforce_bans"
            );
        } else {
            assert_eq!(
                port_bool, None,
                "{label}: the {} drive enforces nothing, so the port answers no bool",
                step.drive
            );
            assert!(
                step.enforced.is_none(),
                "{label}: the {} drive records no bool, so the field must be null",
                step.drive
            );
        }

        let sent = world.packets();
        match step.drive.as_str() {
            "line" => {
                assert_eq!(
                    sent.len(),
                    step.properties.len(),
                    "{label}: 481 and 486 send one properties packet"
                );
                for (packet, properties) in sent.iter().zip(&step.properties) {
                    assert_properties(&label, packet, properties);
                }
            }
            "significant" | "tick" => {
                // The same send the pin records on its harness client: the
                // significant leg raises it at 528-529, and the entry leg is
                // not what sends on either row.
                assert_eq!(
                    sent.len(),
                    step.presence_sends.len(),
                    "{label}: the line send, on the channel both sides share"
                );
            }
            _ => {
                // The entry leg's `SendLandUpdate` (517) is the
                // parcel-crossing pass's on this side, and neither leg of an
                // `enforce` or `movement` row sends properties of its own.
                assert!(sent.is_empty(), "{label}: no properties packet");
            }
        }
    }
}

/// The four fields a recorded state carries that this replay compares, less
/// the stamp: the stamp is compared on the way in and not on the way out, as
/// the file header records.
fn assert_state(label: &str, answered: &Answered, recorded: &State) {
    for (index, axis) in ["x", "y", "z"].into_iter().enumerate() {
        close(
            answered.position[index],
            recorded.position[index],
            &format!("{label}: AbsolutePosition {axis}"),
        );
        close(
            answered.velocity[index],
            recorded.velocity[index],
            &format!("{label}: Velocity {axis}"),
        );
        close(
            answered.last_allowed[index],
            recorded.last_allowed[index],
            &format!("{label}: lastKnownAllowedPosition {axis}"),
        );
    }
    assert_eq!(
        answered.forced, recorded.forced,
        "{label}: the forced set, written at 365, 389, 414, 428 and 446"
    );
}

/// One properties packet against the eight arguments `SendLandProperties`
/// passes (`LandObject.cs` 521-525) and the four the row records of them.
fn assert_properties(label: &str, packet: &[u8], recorded: &Properties) {
    let element = String::from_utf8_lossy(packet).into_owned();
    assert!(
        element.contains(&format!(
            "<key>SequenceID</key><integer>{}</integer>",
            recorded.sequence_id
        )),
        "{label}: 510-519's non-snap send stores its own sequence, so the \
         status the line send passes as the first argument (480, 485) lands at \
         SequenceID: {element}"
    );
    assert!(
        element.contains(&format!(
            "<key>LocalID</key><integer>{}</integer>",
            recorded.land_local_id
        )),
        "{label}: the parcel the line send answered: {element}"
    );
    assert!(
        element.contains("<key>SnapSelection</key><boolean>0</boolean>"),
        "{label}: 480 and 485 both pass a false snap: {element}"
    );
    // The third argument is `ParcelResult.Single`, the fixed zero
    // (`LLClientView.cs` 6824), and LLSD writes a zero integer as the empty
    // element. The status is not here: it is the first argument's.
    assert_eq!(recorded.request_result, 0, "{label}: ParcelResult.Single");
    assert!(
        element.contains("<key>RequestResult</key><integer />"),
        "{label}: the result stays Single and carries no status: {element}"
    );
    assert!(
        !recorded.snap_selection,
        "{label}: the recorded snap is false"
    );
}
