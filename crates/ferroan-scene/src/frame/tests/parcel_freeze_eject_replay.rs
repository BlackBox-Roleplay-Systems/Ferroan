// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

//! Q658a's parcel freeze and eject recording against the pin, replayed through
//! the frame's own scene.
//!
//! `tools/parcel-freeze-eject-oracle` drives the pin's own
//! `LandManagementModule.ClientOnParcelFreezeUser`, `OnEndParcelFrozen` and
//! `ClientOnParcelEjectUser` over real `ScenePresence`s behind a real
//! `DefaultPermissionsModule`, and records what they answered. This file reads
//! that record back and asks [`Scene::apply_parcel_freeze`],
//! [`Scene::apply_parcel_eject`] and [`Scene::freeze_due`] the same questions,
//! so a change to the port that moves an alert, a deadline, a position or a ban
//! row reddens here rather than in a viewer.
//!
//! The fixture is the evidence and nothing here rebuilds a decision: every
//! compared value is read off the port after the drive, and every expected
//! value is a field of `fixtures/parcel-freeze-eject/observations.json`. The
//! four numbers this row reads — `LandEjectAndFreeze`, `AccessList.Ban`,
//! `ParcelFlags.UseBanList` and the timer's delay — are recorded as the
//! assembly and the pin answer them and compared against the Rust constants, so
//! a wrong power bit reddens here as well.
//!
//! # The world the oracle builds, and this side's copy of it
//!
//! Two parcels on a 256 m region: west over cells 0..=31 (metres 0..128) and
//! east over 32..=63 (128..256), both owned by `ParcelOwner` because
//! `AddParcel` hardcodes `OwnerID` (435), with the estate owner and one manager
//! from `RegionInfo.EstateSettings` (230-231). The target stands at
//! `[64, 128, height]` with `LastAllowed` (92) beside it and no velocity; the
//! caller stands at `[64, 64, 20]` (284-285).
//!
//! Each case's `settings` block is the `[Permissions]` and `[Startup]` section
//! the pin's two modules were installed with, and this side builds the three
//! rules the region installs on the parcel map from it and from the case's two
//! account levels: [`ParcelMap::set_administrator`] folds the keys the way
//! `Permissions.IsAdministrator` does, [`ParcelMap::set_god_mode`] folds them
//! the way `ScenePresence.IsGod` does, and [`ParcelMap::set_user_level`]
//! answers the account level alone, which is what `GodController.UserLevel` is
//! (`GodController.cs` 66, filled at `ScenePresence.cs` 1208-1218). The three
//! disagree on purpose and the fixture carries a case for each disagreement: on
//! the shipped section the level rule refuses a grid god at 200 that the
//! god-mode rule lets through, and on the estate-owner case it freezes an agent
//! the other two admit.
//!
//! The ground is the pin's `TerrainChannel("flat", …)` (235), whose `FlatLand`
//! (TerrainChannel.cs 571-574) writes `TerrainData.DefaultTerrainHeight`
//! (TerrainData.cs 87) into every cell: 21.0, over which
//! `GetPositionAtAvatarHeightOrGroundHeight` (Scene.cs 6289-6302) adds
//! `AvatarHeight * 0.5`. The fixture records no terrain number of its own — the
//! ground is witnessed by the recorded Z, 21.95 for a case that lands on the
//! ground and 30 for the one that starts above it — and the height is
//! `AvatarAppearance`'s parameterless constructor (AvatarAppearance.cs 180-191,
//! whose 189 sets Z to 1.9 and whose 513 copies it into `m_avatarHeight`), the
//! number `look_of` already carries.
//!
//! # Four things the two sides do not meet on
//!
//! **The double freeze.** The pin's second `Timers.Add` (2574) throws an
//! `ArgumentException` and leaves the first timer running, with the second one
//! armed at 2573 orphaned and still due; `freeze-twice-throws-on-the-second-add`
//! records the throw and the four alerts. Ferroan overwrites the deadline and
//! returns, so the replay compares the four alerts, the one deadline and the
//! movement flag, and records that no throw happens here: a packet handler that
//! throws takes its circuit's thread with it, and a viewer sees the same
//! release either way. [TB435](../../../../../docs/tranquillity-bugs/tb435-a-second-parcel-freeze-throws-on-the-timer-key.md)
//! records the pin's half.
//!
//! **The null parcel.** With no parcel under the target the pin's
//! `GenericParcelOwnerPermission` dereferences a null `ILandObject`
//! (PermissionsModule.cs 1140) and faults; Ferroan refuses. No recorded
//! case reaches it, because `AddLandObject` (758-812) covers every cell of the
//! region. `docs/found/Q658a.md` records it.
//!
//! **The release alert's audience.** The pin's timer fires wherever it lands, so
//! an avatar that sat or went to another region still gets 2592's message.
//! [`Scene::freeze_due`] drops those two silently, and the tests below the
//! replay compare the drop.
//!
//! **The two feeds.** The pin records one send log and so knows the order
//! across both clients; Ferroan's two viewers hold two feeds and this replay
//! compares each feed's own order, which is the order the port sent to that
//! client. The text — the part a viewer sees — is compared word for word, and
//! the pin's order across the two (2570 before 2571, 2615 before 2616) is the
//! order this port writes.
//!
//! # The drive vocabulary
//!
//! - `Send` (313) is one `apply_parcel_freeze` or `apply_parcel_eject`, with
//!   the case's own flags.
//! - `Twice` (315-325) posts a second one with `secondFlags`.
//! - `EndTimer` (327-337) runs the pin's own `OnEndParcelFrozen` (514-527) on
//!   the target, which is [`Scene::freeze_due`] past the deadline.
//! - `WaitForTimer` (339-347) sleeps twenty seconds and reads the timer still
//!   running, then polls up to forty-five seconds for its entry to go. The
//!   replay does not sleep: it hands `freeze_due` the twenty seconds the
//!   oracle read at, and the thirty 2573 arms the timer for, which is the
//!   release the fixture bounds between those two readings and does not
//!   measure.
//!
//! `console` is the fixture's record of the five words the pin's module
//! installation writes through its console proxy (604-620) — three from
//! `DefaultPermissionsModule.Initialise` and two from `LandManagementModule`'s
//! own command table. Neither handler writes one and the port has no console,
//! so nothing compares it.

use super::*;
use crate::frame::scene_parcel_freeze_eject::FREEZE_MILLIS;
use crate::frame::scene_parcel_freeze_eject::GOD_USER_LEVEL;
use crate::height::Heightmap;
use crate::parcels::LandAccess;
use crate::parcels::ParcelRect;
use crate::parcels::edit::flags::USE_BAN_LIST;
use serde::Deserialize;
use std::collections::HashMap;
use std::path::Path;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

/// The pin the fixture records at: Pin10, the row's pin.
const PIN: &str = "7dbaf74dd6d4c520d31875b7e37a31fade29323a";

/// The region's side in metres, the fixture's `regionSize`, and the cell count
/// of the flat map it implies.
const REGION: i32 = 256;
const CELLS: usize = 65_536;

/// `TerrainData.DefaultTerrainHeight` (TerrainData.cs 87), which
/// `TerrainChannel.FlatLand` (571-574) writes into every cell.
const TERRAIN: f32 = 21.0;

/// `AvatarAppearance`'s parameterless constructor's Z (AvatarAppearance.cs 189),
/// which 513 copies into `m_avatarHeight` and Scene.cs 6293 halves.
const AVATAR_HEIGHT: f32 = 1.9;

/// The timer's delay, built from the port's own constant so the comparison
/// below reads the fixture against the port and not against a second copy.
const FREEZE: Duration = Duration::from_millis(FREEZE_MILLIS);

/// The twenty seconds the oracle sleeps before its first reading (Program.cs
/// 99), the instant `freeze_due` is handed for it.
const BEFORE_THE_TIMER: Duration = Duration::from_millis(20_000);

/// The cases the fixture carries and the counts across them. A regeneration
/// that dropped or added a case, or moved one of these, reddens here before it
/// can pass unnoticed.
const CASES: usize = 23;
const SENDS: usize = 36;
const MOVED: usize = 7;
/// The cases that end with a deadline still running: the three freezes that take
/// movement away — the resident, the administrator caller and the estate owner —
/// and the double freeze, whose first timer stays running under the throw.
const TIMERS_RUNNING: usize = 4;
const THROWN: usize = 1;
/// The two cases the oracle records a null target presence for.
const NO_TARGET: usize = 2;
/// The two the pin's `CanEditParcelProperties` answers false for, the whole of
/// the power refusal on this side.
const NO_POWER: usize = 2;
/// The two cases that end with a ban row on the west parcel — the one
/// `AddParcel` seeded and the one 2627 appended — and the one row each.
const BAN_CASES: usize = 2;
const BAN_ROWS: usize = 2;

/// A millimetre: the fixture writes the C# `Vector3` components and the port
/// answers in `f32`, and every value either side produces here is exact in both,
/// so this absorbs a last-bit difference and nothing a viewer could see.
const TOLERANCE: f64 = 1e-3;

fn fixture_path() -> std::path::PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../fixtures/parcel-freeze-eject/observations.json")
}

fn fixture() -> Fixture {
    let text = std::fs::read_to_string(fixture_path()).expect("the fixture reads");
    serde_json::from_str(&text).expect("the fixture parses")
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Fixture {
    revision: String,
    region_size: i32,
    users: HashMap<String, String>,
    numbers: Numbers,
    standing: Vec<f64>,
    last_allowed: Vec<f64>,
    cases: Vec<Case>,
}

/// The four numbers this row reads. The fixture records `AllowSetHome` beside
/// them; no handler on this row asks for it, so nothing deserialises it.
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Numbers {
    land_eject_and_freeze: Named,
    ban: Named,
    use_ban_list: Named,
    freeze_delay_ms: u64,
}

#[derive(Deserialize)]
struct Named {
    name: String,
    value: u64,
}

#[derive(Deserialize)]
struct Case {
    input: Input,
    observed: Observed,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Input {
    id: String,
    eject: bool,
    caller: String,
    /// Which identity the target is. Every case but one freezes the resident;
    /// the estate-owner case puts the estate owner in the seat, because 2562's
    /// level and 1731's fold answer differently for that agent.
    target_actor: String,
    caller_level: u32,
    target_level: u32,
    flags: u32,
    second_flags: u32,
    no_target: bool,
    no_caller_presence: bool,
    banned: bool,
    east: bool,
    vel_x: f64,
    vel_y: f64,
    vel_z: f64,
    height: f64,
    end_timer: bool,
    wait_for_timer: bool,
    twice: bool,
    expect_throw: bool,
    /// The `[Startup]` and `[Permissions]` keys the case was installed with,
    /// which the oracle resolves to its own defaults before recording and every
    /// case carries.
    settings: Settings,
}

/// The `[Permissions]` and `[Startup]` keys the case's section carries, which
/// the oracle hands `DefaultPermissionsModule.Initialise` (PermissionsModule.cs
/// 145-171) and the `GodController` constructor (GodController.cs 62-130). The
/// property names are the C# record's own: the fixture's camel-case policy
/// leaves a name that does not start with a capital alone.
#[derive(Deserialize)]
struct Settings {
    permissionmodules: String,
    serverside_object_permissions: bool,
    allow_grid_gods: bool,
    region_owner_is_god: bool,
    region_manager_is_god: bool,
    force_grid_gods_only: bool,
    automatic_gods: bool,
    implicit_gods: bool,
}

/// The section's flags after `force_grid_gods_only`, in the region's own order
/// (`StaffGate::fold_god_flags`), with the two mode keys beside them.
#[derive(Clone, Copy)]
struct Section {
    allow_grid_gods: bool,
    owner_god: bool,
    manager_god: bool,
    automatic_gods: bool,
    implicit_gods: bool,
}

impl Section {
    fn of(settings: &Settings) -> Section {
        let (allow_grid_gods, owner_god, manager_god) = if settings.force_grid_gods_only {
            (true, false, false)
        } else {
            (
                settings.allow_grid_gods,
                settings.region_owner_is_god,
                settings.region_manager_is_god,
            )
        };
        Section {
            allow_grid_gods,
            owner_god,
            manager_god,
            automatic_gods: settings.automatic_gods,
            implicit_gods: settings.implicit_gods,
        }
    }

    /// `GodController.CalcRightsGodLevel` (GodController.cs 135-154): the grid
    /// level when grid gods are allowed and the account reaches 200, else the
    /// estate identities' implicit levels — region owner 220, estate manager
    /// 210 — which need no account level.
    fn rights(&self, agent: Uuid, actors: Actors) -> i32 {
        let mut rights = 0;
        if self.allow_grid_gods
            && actors
                .level(agent)
                .is_some_and(|level| level >= GOD_USER_LEVEL)
        {
            rights = actors.level(agent).unwrap_or_default();
        }
        if rights >= IMPLICIT_REGION_OWNER {
            return rights;
        }
        if self.owner_god && agent == actors.owner {
            rights = IMPLICIT_REGION_OWNER;
        }
        if rights >= IMPLICIT_ESTATE_MANAGER {
            return rights;
        }
        if self.manager_god && actors.estate_staff(agent) {
            rights = IMPLICIT_ESTATE_MANAGER;
        }
        rights
    }

    /// `Permissions.IsAdministrator` (PermissionsModule.cs 617-632) with the
    /// module in the enforcement mode the oracle's default installs: the two
    /// estate paths before the grid one, and the grid one the cached account
    /// level (`IsGridAdministrator`, 640-660, which finds no presence for a
    /// stand-in and so reads the account service).
    fn administrator(&self, agent: Uuid, actors: Actors) -> bool {
        if agent.is_nil() {
            return false;
        }
        if self.owner_god && agent == actors.owner {
            return true;
        }
        if self.manager_god && actors.estate_staff(agent) {
            return true;
        }
        self.allow_grid_gods
            && actors
                .level(agent)
                .is_some_and(|level| level >= GOD_USER_LEVEL)
    }

    /// `ScenePresence.IsGod` at the `GodController`'s construction
    /// (GodController.cs 128): the rights level at 200 or above under either
    /// mode key, and false with both off — the shipped section.
    fn god_mode(&self, agent: Uuid, actors: Actors) -> bool {
        (self.automatic_gods || self.implicit_gods) && self.rights(agent, actors) >= GOD_USER_LEVEL
    }
}

/// `GodController.ImplicitGodLevels` (GodController.cs 38-42), the two
/// numbers the estate paths fill the rights level with. `ferroan-region`'s
/// `StaffGate` holds the same pair; this crate cannot reach it, so the fold here
/// carries its own copy, and the estate-owner case below reddens this one if the
/// owner's 220 stops answering as a god for 2398.
const IMPLICIT_ESTATE_MANAGER: i32 = 210;
const IMPLICIT_REGION_OWNER: i32 = 220;

/// The agents one case puts in the region: the two estate identities the folds
/// read, the two the account service answers, and the levels it answers for
/// them. A level the service does not answer is `None`, which 2562 reads as the
/// 0 a null account stores (`ScenePresence.cs` 1214-1217).
#[derive(Clone, Copy)]
struct Actors {
    owner: Uuid,
    manager: Uuid,
    target: Uuid,
    caller: Uuid,
    target_level: i32,
    caller_level: i32,
}

impl Actors {
    fn level(self, agent: Uuid) -> Option<i32> {
        if agent == self.target {
            Some(self.target_level)
        } else if agent == self.caller {
            Some(self.caller_level)
        } else {
            None
        }
    }

    fn estate_staff(self, agent: Uuid) -> bool {
        agent == self.owner || agent == self.manager
    }
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Observed {
    id: String,
    eject: bool,
    caller: String,
    flags: u32,
    can_edit: bool,
    is_administrator_caller: bool,
    is_administrator_target: bool,
    target_level: u32,
    caller_level: u32,
    timers_before: usize,
    allow_movement_before: Option<bool>,
    position_before: Vec<f64>,
    sends: Vec<Sent>,
    timers_after: usize,
    allow_movement_after: Option<bool>,
    position_after: Vec<f64>,
    moved: bool,
    frozen_at_twenty: Option<bool>,
    timer_fired: bool,
    access: Vec<AccessRow>,
    thrown: Option<String>,
    expect_throw: bool,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Sent {
    client: String,
    kind: String,
    text: String,
    /// `SendAgentAlertMessage`'s second argument, which the oracle records as
    /// the word its `bool` stringifies to.
    #[serde(default)]
    modal: Option<String>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct AccessRow {
    agent_id: String,
    flags: u32,
    expires: i32,
}

/// What one case contributed to the census.
struct Report {
    sends: usize,
    moved: bool,
    timers: usize,
    rows: usize,
    thrown: bool,
    no_target: bool,
    no_power: bool,
}

fn uuid(fixture: &Fixture, name: &str) -> Uuid {
    let text = fixture
        .users
        .get(name)
        .unwrap_or_else(|| panic!("the fixture's users carry {name}"));
    Uuid::parse_str(text).unwrap_or_else(|error| panic!("the fixture's {name} parses: {error}"))
}

fn close(actual: f32, expected: f64, what: &str) {
    assert!(
        (f64::from(actual) - expected).abs() < TOLERANCE,
        "{what}: the port answers {actual}, the pin recorded {expected}"
    );
}

/// One send as the port answers it.
fn sent_of(client: &str, packet: &AvatarPacket) -> Option<Sent> {
    let (kind, text, modal) = match packet {
        AvatarPacket::Alert(text) => ("alert", text, None),
        AvatarPacket::AgentAlert(text) => ("agent-alert", text, Some("false".to_owned())),
        AvatarPacket::AgentAlertModal(text, modal) => (
            "agent-alert",
            text,
            Some(if *modal { "true" } else { "false" }.to_owned()),
        ),
        _ => return None,
    };
    Some(Sent {
        client: client.to_owned(),
        kind: kind.to_owned(),
        text: text.clone(),
        modal,
    })
}

/// The world one case builds: the two parcels, the estate, the three agent
/// rules the region installs from the case's section and its two account
/// levels, the flat ground, and the presences the case names.
struct World {
    scene: Scene,
    terrain: Heightmap,
    parcels: Arc<crate::parcels::ParcelMap>,
    caller: Uuid,
    target: Uuid,
    eject: bool,
    caller_feed: Option<Arc<ViewerFeed>>,
    target_feed: Option<Arc<ViewerFeed>>,
    sent: Arc<Mutex<Vec<Vec<u8>>>>,
}

impl World {
    fn build(fixture: &Fixture, case: &Case) -> World {
        let input = &case.input;
        let target = match input.target_actor.as_str() {
            "target" => uuid(fixture, "target"),
            "owner" => uuid(fixture, "parcelOwner"),
            "estate-owner" => uuid(fixture, "estateOwner"),
            "manager" => uuid(fixture, "manager"),
            "stranger" => uuid(fixture, "stranger"),
            "god" => uuid(fixture, "godCaller"),
            other => panic!("the fixture's target actor {other} is not one ActorId names"),
        };
        let caller = match input.caller.as_str() {
            "owner" => uuid(fixture, "parcelOwner"),
            "estate-owner" => uuid(fixture, "estateOwner"),
            "manager" => uuid(fixture, "manager"),
            "stranger" => uuid(fixture, "stranger"),
            "god" => uuid(fixture, "godCaller"),
            other => panic!("the fixture's caller {other} is not one ActorId names"),
        };

        // The parcels, in the order `AddParcel` adds them (273-275), so the
        // local ids run 1 up as `AddLandObject` (746-828) assigns them.
        let mut rects = vec![ParcelRect {
            min_x: 0,
            min_y: 0,
            max_x: REGION / 2,
            max_y: REGION,
            owner: uuid(fixture, "parcelOwner"),
            group: Uuid::nil(),
            group_owned: false,
            name: "West".to_owned(),
        }];
        if input.east {
            rects.push(ParcelRect {
                min_x: REGION / 2,
                min_y: 0,
                max_x: REGION,
                max_y: REGION,
                owner: uuid(fixture, "parcelOwner"),
                group: Uuid::nil(),
                group_owned: false,
                name: "East".to_owned(),
            });
        }
        let mut map = crate::parcels::test_parcel_rects(&rects);
        map.set_estate(
            Some(uuid(fixture, "estateOwner")),
            vec![uuid(fixture, "manager")],
            false,
        );
        // Banning the target seeds one never-expiring ban row per parcel and
        // sets `UseBanList`, as `AddParcel` (436-440) does: 892 reads the list
        // only under that flag, so a parcel without it bans nobody.
        if input.banned {
            for index in 0..map.parcels().len() {
                let mut parcel = map.parcels()[index].clone();
                parcel.flags |= USE_BAN_LIST;
                parcel.access.push(LandAccess {
                    agent: target,
                    flags: crate::parcels::access::BAN,
                    expires: 0,
                });
                let next = map
                    .replaced(parcel.local_id, parcel)
                    .expect("the parcel just read out of it");
                map = next;
            }
        }
        // The march's clip reads each parcel's stored box, which
        // `test_parcel_rects` leaves at the origin and `update_geometry`
        // fills from the cell grid — the same stand-in
        // Q653's replay takes, with `None` for the heightmap because the clip
        // reads the box's X and Y and the ground the walk answers comes from
        // the `Heightmap` this world builds instead.
        map.update_geometry(None);
        let parcels = Arc::new(map);

        // The three rules the region installs, folded from the case's section
        // and the two levels the account service answers. They are not one
        // closure: 2562 reads the account level alone, 2603 reads
        // `Permissions.IsAdministrator`, and the god mark at 2398 reads
        // `ScenePresence.IsGod`, and the level answers differently from that
        // fold in both directions across the fixture's two god cases — each
        // carrying its own section, the shipped one with neither mode key on
        // and the estate-owner one with `region_owner_is_god` and
        // `implicit_gods`. The fixture records the pin's own
        // `isAdministratorCaller` and `isAdministratorTarget`, which cross-check
        // the first fold on every case, and the estate-owner case records that
        // the pin froze an agent the god-mark rule admits on the section that
        // case installs.
        let settings = &case.input.settings;
        assert!(
            settings.permissionmodules == "DefaultPermissionsModule"
                && settings.serverside_object_permissions,
            "{}: the replay's rules assume the permissions module the oracle's \
             settings install and the enforcement mode they put it in",
            input.id
        );
        let section = Section::of(settings);
        let actors = Actors {
            owner: uuid(fixture, "estateOwner"),
            manager: uuid(fixture, "manager"),
            target,
            caller,
            target_level: input.target_level as i32,
            caller_level: input.caller_level as i32,
        };
        parcels.set_administrator(Arc::new(move |agent| section.administrator(agent, actors)));
        parcels.set_god_mode(Arc::new(move |agent| section.god_mode(agent, actors)));
        parcels.set_user_level(Arc::new(move |agent| actors.level(agent)));

        let terrain = Heightmap::from_cells(REGION, REGION, vec![TERRAIN; CELLS]);
        let mut scene = scene_with(&parcels);
        let sent = Arc::new(Mutex::new(Vec::new()));
        let record = Arc::clone(&sent);
        scene.parcel_out = Some(Arc::new(move |_agent, element| {
            record
                .lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner())
                .push(element.to_vec());
        }));

        // A departure removes the presence and the viewer together, so the two
        // rows that name one leave neither behind. The pin's gates at
        // 2556-2559 and 2598-2600 test the presence, and this side's test reads
        // the same absence.
        let at_target = [
            fixture.standing[0] as f32,
            fixture.standing[1] as f32,
            input.height as f32,
        ];
        let target_feed =
            (!input.no_target).then(|| stand_in(&mut scene, target, "T", "Arboretum", at_target));
        let caller_feed = (!input.no_caller_presence)
            .then(|| stand_in(&mut scene, caller, "C", "Quimby", [64.0, 64.0, 20.0]));
        sent.lock().unwrap().clear();
        World {
            scene,
            terrain,
            parcels,
            caller,
            target,
            eject: input.eject,
            caller_feed,
            target_feed,
            sent,
        }
    }

    /// One `Send`, with the flags the case gives it.
    fn post(&mut self, flags: u32) {
        let (caller, target) = (self.caller, self.target);
        if self.eject {
            self.scene
                .apply_parcel_eject(caller, flags, target, Some(&self.terrain));
        } else {
            self.scene
                .apply_parcel_freeze(caller, flags, target, Instant::now());
        }
    }

    /// The case's whole drive, and the two readings `WaitForTimer` takes
    /// between its halves.
    fn drive(&mut self, input: &Input) -> (Option<bool>, bool) {
        let mut frozen_at_twenty = None;
        let mut timer_fired = false;
        self.post(input.flags);
        if input.twice {
            // The pin's second Add (2574) throws; this side overwrites the
            // deadline. The alerts and the one timer are what both answer.
            self.post(input.second_flags);
        }
        if input.end_timer {
            self.scene.freeze_due(Instant::now() + FREEZE);
        }
        if input.wait_for_timer {
            let start = Instant::now();
            self.scene
                .freeze_due(start.checked_add(BEFORE_THE_TIMER).expect("the clock"));
            frozen_at_twenty = Some(self.timers() != 0);
            self.scene
                .freeze_due(start.checked_add(FREEZE).expect("the clock"));
            timer_fired = self.timers() == 0;
        }
        (frozen_at_twenty, timer_fired)
    }

    /// The number of deadlines standing, which is the pin's `Timers.Count`
    /// (2551).
    fn timers(&self) -> usize {
        usize::from(
            self.scene
                .presences
                .get(&self.target)
                .is_some_and(|avatar| avatar.frozen_until.is_some()),
        )
    }

    /// `targetPresence.AllowMovement` (ScenePresence.cs 733), `None` when the
    /// case has no target presence.
    fn allow_movement(&self) -> Option<bool> {
        self.scene
            .presences
            .get(&self.target)
            .map(|avatar| avatar.body.allow_movement())
    }

    /// `targetPresence.AbsolutePosition` (ScenePresence.cs 788-795).
    fn position(&self) -> Option<[f32; 3]> {
        self.scene
            .presences
            .get(&self.target)
            .map(|avatar| avatar.pose.position)
    }

    /// The west parcel's access list, which is what `GetLandObject` (362) and
    /// `LandData.ParcelAccessList` (388) read. Re-read off the scene: the
    /// eject's ban replaces the map.
    fn access(&self) -> Vec<(Uuid, u32, i32)> {
        let parcels = self.scene.parcels.as_ref().expect("the region's land");
        let parcel = parcels
            .by_local_id(1)
            .expect("the west parcel the fixture seeds");
        parcel
            .access
            .iter()
            .map(|row| (row.agent, row.flags, row.expires))
            .collect()
    }

    /// The pin's `CanEditParcelProperties` (294-296) for the parcel under the
    /// position the case seeded.
    fn can_edit(&self, at: [f32; 3]) -> bool {
        let parcel = self
            .parcels
            .at_metres(at[0], at[1])
            .expect("a parcel under the target");
        self.scene.parcel_power(
            self.caller,
            &self.parcels,
            parcel,
            crate::parcels::edit::powers::LAND_EJECT_AND_FREEZE,
        )
    }

    /// Every send the two feeds took, each feed in its own order.
    /// One feed's sends, in the order the frame made them. Each feed is drained
    /// here, so a name is asked for once.
    fn sends(&self, name: &str) -> Vec<Sent> {
        let feed = if name == "caller" {
            self.caller_feed.as_ref()
        } else {
            self.target_feed.as_ref()
        };
        let Some(feed) = feed else { return Vec::new() };
        feed.take_avatar_packets(usize::MAX)
            .iter()
            .filter_map(|packet| sent_of(name, packet))
            .collect()
    }

    fn packets(&self) -> Vec<Vec<u8>> {
        self.sent
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .clone()
    }

    fn clear(&self) {
        self.sent.lock().unwrap().clear();
    }
}

/// A viewer that arrives with the look the pin's `StandIn` (489) gives it: the
/// appearance's default height, and the two name parts 2570, 2579, 2615 and
/// 2616 spell into their alerts.
fn stand_in(
    scene: &mut Scene,
    agent: Uuid,
    first: &str,
    last: &str,
    at: [f32; 3],
) -> Arc<ViewerFeed> {
    let (feed, _) = open_viewer_flags(scene, agent, true, 1 << 7);
    scene.viewers.get_mut(&agent).expect("the viewer").link.look = Arc::new(AvatarLook {
        outfit: Default::default(),
        first_name: first.to_owned(),
        last_name: last.to_owned(),
        title: String::new(),
        visual_params: vec![1, 2, 3],
        texture: vec![4, 5],
        height: AVATAR_HEIGHT,
        hover: 0.0,
    });
    arrive_in(scene, agent, at);
    let avatar = scene.presences.get_mut(&agent).expect("the presence");
    avatar.pose.position = at;
    avatar.pose.velocity = [0.0; 3];
    // `LastAllowed` (92), which the walk's ultimate backup (6184-6191) reads.
    avatar.last_known_allowed = [64.0, 128.0, 20.0];
    arm_initial(scene, agent);
    feed
}

#[test]
fn every_freeze_and_eject_case_matches_the_pin() {
    let fixture = fixture();
    assert_eq!(
        fixture.revision, PIN,
        "the fixture records a different pin than the row's"
    );
    assert_eq!(fixture.region_size, REGION, "the fixture's region");
    assert_eq!(fixture.standing.len(), 3, "the fixture's standing position");
    assert_eq!(
        fixture.last_allowed.len(),
        3,
        "the fixture's last allowed position"
    );
    // The four numbers the assembly answers and the port hardcodes.
    assert_eq!(
        fixture.numbers.land_eject_and_freeze.name,
        "LandEjectAndFreeze"
    );
    assert_eq!(
        fixture.numbers.land_eject_and_freeze.value,
        crate::parcels::edit::powers::LAND_EJECT_AND_FREEZE
    );
    assert_eq!(fixture.numbers.ban.name, "Ban");
    assert_eq!(
        fixture.numbers.ban.value,
        u64::from(crate::parcels::access::BAN)
    );
    assert_eq!(fixture.numbers.use_ban_list.name, "UseBanList");
    assert_eq!(fixture.numbers.use_ban_list.value, u64::from(USE_BAN_LIST));
    assert_eq!(
        fixture.numbers.freeze_delay_ms, FREEZE_MILLIS,
        "the timer's delay, which 2573 hands the pin"
    );

    let cases = &fixture.cases;
    assert_eq!(cases.len(), CASES, "the cases the oracle recorded");
    let mut sends = 0;
    let mut moved = 0;
    let mut timers_running = 0;
    let mut thrown = 0;
    let mut no_target = 0;
    let mut no_power = 0;
    let mut ban_rows = 0;
    let mut ban_cases = 0;
    for case in cases {
        let report = check_case(&fixture, case);
        sends += report.sends;
        moved += usize::from(report.moved);
        timers_running += report.timers;
        thrown += usize::from(report.thrown);
        no_target += usize::from(report.no_target);
        no_power += usize::from(report.no_power);
        ban_rows += report.rows;
        ban_cases += usize::from(report.rows != 0);
    }
    assert_eq!(sends, SENDS, "the sends across the cases");
    assert_eq!(moved, MOVED, "the cases the pin moved");
    assert_eq!(timers_running, TIMERS_RUNNING, "the cases that end frozen");
    assert_eq!(thrown, THROWN, "the case the pin faulted on");
    assert_eq!(no_target, NO_TARGET, "the cases with no target presence");
    assert_eq!(no_power, NO_POWER, "the cases the power refuses");
    assert_eq!(ban_rows, BAN_ROWS, "the ban rows the cases end with");
    assert_eq!(ban_cases, BAN_CASES, "the cases that end with a ban row");
}

/// The two cases that put the level apart from both folds, read back off the
/// rules the world installs rather than rebuilt here. 2562 tests
/// `GodController.UserLevel` alone, and the fixture carries a case for each
/// direction the disagreement runs: an estate owner whose account level is 0,
/// whom the god-mark and the administrator rules both admit on the section that
/// case installs — `region_owner_is_god` and `implicit_gods` — and whom the pin
/// freezes; and a grid god at level 200 on the shipped section, whose level
/// alone sits outside 2562's `< 200` test while the god-mark rule answers false
/// for them, and whom the pin therefore refuses. A gate that read either fold
/// reddens on one of the two here and on the replay above.
#[test]
fn the_level_and_the_two_folds_disagree_in_both_directions() {
    let fixture = fixture();
    let owner = fixture
        .cases
        .iter()
        .find(|case| case.input.id == "freeze-an-estate-owner-target-is-frozen")
        .expect("the fixture carries the estate-owner case");
    let world = World::build(&fixture, owner);
    assert_eq!(
        world.parcels.user_level(world.target),
        Some(owner.input.target_level as i32),
        "{}: the level rule answers the account level the case recorded",
        owner.input.id
    );
    assert!(
        world.scene.is_god_mode(world.target),
        "{}: region_owner_is_god and implicit_gods make the estate owner a god \
         for 2398, which is not the number 2562 reads",
        owner.input.id
    );
    assert!(
        world.scene.is_administrator(world.target),
        "{}: the same two keys make them an administrator for 2603",
        owner.input.id
    );
    assert_eq!(
        owner.observed.timers_after, 1,
        "{}: the pin froze them anyway, because their level is under the \
         threshold",
        owner.input.id
    );
    assert!(
        !owner.observed.moved,
        "{}: a freeze moves nobody",
        owner.input.id
    );

    let god = fixture
        .cases
        .iter()
        .find(|case| case.input.id == "freeze-a-god-target-is-refused")
        .expect("the fixture carries the grid-god case");
    let world = World::build(&fixture, god);
    assert!(
        world
            .parcels
            .user_level(world.target)
            .is_some_and(|level| level >= GOD_USER_LEVEL),
        "{}: the god case puts an account at or above the threshold in the seat",
        god.input.id
    );
    assert!(
        !world.scene.is_god_mode(world.target),
        "{}: the shipped section turns neither mode key on, so that level is \
         not a god for 2398",
        god.input.id
    );
    assert_eq!(
        god.observed.timers_after, 0,
        "{}: the pin refused them, which is the level alone answering",
        god.input.id
    );
}

fn check_case(fixture: &Fixture, case: &Case) -> Report {
    let input = &case.input;
    let observed = &case.observed;
    let label = input.id.as_str();
    assert_eq!(
        observed.id, input.id,
        "{label}: the case records its own id"
    );
    assert_eq!(observed.eject, input.eject, "{label}: freeze or eject");
    assert_eq!(observed.caller, input.caller, "{label}: the caller");
    assert_eq!(observed.flags, input.flags, "{label}: the flags");
    assert_eq!(
        (observed.caller_level, observed.target_level),
        (input.caller_level, input.target_level),
        "{label}: the two account levels"
    );
    assert_eq!(
        observed.expect_throw, input.expect_throw,
        "{label}: the case says whether the pin faults"
    );
    assert_eq!(
        (input.vel_x, input.vel_y, input.vel_z),
        (0.0, 0.0, 0.0),
        "{label}: a recorded case that carried a velocity would answer the \
         walk's 6168-6176 leg, which no case here does"
    );
    assert_eq!(
        observed.timers_before, 0,
        "{label}: no case starts with a timer running"
    );
    let at = [
        fixture.standing[0] as f32,
        fixture.standing[1] as f32,
        input.height as f32,
    ];
    // The oracle writes `height` as the double literal C# spells it and the
    // port reads a `Vector3` of floats, so the seeded position is compared at
    // the same tolerance as the destination rather than bit for bit.
    for (index, axis) in ["x", "y", "z"].into_iter().enumerate() {
        close(
            at[index],
            observed.position_before[index],
            &format!("{label}: `At(Standing, height)` (418) over `Standing` (84), {axis}"),
        );
    }

    let mut world = World::build(fixture, case);

    // The three readings the oracle takes before the handler runs (294-298 and
    // 306): the power, the administrator pair, and the target's movement flag.
    assert_eq!(
        observed.can_edit,
        world.can_edit(at),
        "{label}: 2565-2566 and 2608's power, read on the caller"
    );
    assert_eq!(
        observed.is_administrator_caller,
        world.scene.is_administrator(world.caller),
        "{label}: 2609's second disjunct, read on the caller"
    );
    assert_eq!(
        observed.is_administrator_target,
        world.scene.is_administrator(world.target),
        "{label}: 2603's test, read on the target"
    );
    match observed.allow_movement_before {
        Some(wanted) => assert_eq!(
            world.allow_movement(),
            Some(wanted),
            "{label}: `AllowMovement` before the drive"
        ),
        None => assert!(
            world.position().is_none(),
            "{label}: a null movement flag is the case with no target presence"
        ),
    }
    assert_eq!(world.timers(), observed.timers_before, "{label}: the timer");

    world.clear();
    let (frozen_at_twenty, timer_fired) = world.drive(input);

    // 2592's two readings, which only the waiting case takes.
    assert_eq!(
        observed.frozen_at_twenty, frozen_at_twenty,
        "{label}: still frozen at twenty seconds"
    );
    assert_eq!(
        observed.timer_fired,
        if input.wait_for_timer {
            timer_fired
        } else {
            false
        },
        "{label}: the timer gone by the deadline"
    );

    // Each feed against the entries the pin recorded for that client, in the
    // order that feed took them. The pin has one send log and so knows the
    // order the two clients saw; two feeds cannot recover it, and the header's
    // last note is what this comparison gives up. The totals, the channels and
    // the text are still compared word for word.
    let caller = world.sends("caller");
    let target = world.sends("target");
    assert_eq!(
        caller.len() + target.len(),
        observed.sends.len(),
        "{label}: the port sent {} alerts where the pin recorded {}",
        caller.len() + target.len(),
        observed.sends.len()
    );
    for (name, got) in [("caller", &caller), ("target", &target)] {
        let wanted: Vec<&Sent> = observed
            .sends
            .iter()
            .filter(|sent| sent.client == name)
            .collect();
        assert_eq!(
            got.len(),
            wanted.len(),
            "{label}: {name} got {} alerts where the pin recorded {}",
            got.len(),
            wanted.len()
        );
        for (sent, want) in got.iter().zip(&wanted) {
            assert_eq!(sent.kind, want.kind, "{label}: {name}'s channel");
            assert_eq!(
                sent.text, want.text,
                "{label}: {name}'s alert, word for word"
            );
            assert_eq!(
                sent.modal, want.modal,
                "{label}: {name}'s modal flag, where the channel carries one"
            );
        }
    }

    assert_eq!(
        world.timers(),
        observed.timers_after,
        "{label}: the timer after the drive"
    );
    match observed.allow_movement_after {
        Some(wanted) => assert_eq!(
            world.allow_movement(),
            Some(wanted),
            "{label}: `AllowMovement` after the drive"
        ),
        None => {
            assert!(
                world.position().is_none(),
                "{label}: the case has no target presence to answer for"
            );
            // 361: `targetPresence?.AbsolutePosition ?? before`, so the row
            // with no presence records the position it started at.
            assert_eq!(
                observed.position_after, observed.position_before,
                "{label}: a case with no target presence records its start"
            );
        }
    }
    if let Some(answered) = world.position() {
        for (index, axis) in ["x", "y", "z"].into_iter().enumerate() {
            close(
                answered[index],
                observed.position_after[index],
                &format!("{label}: AbsolutePosition {axis}, 2614's move"),
            );
        }
    }
    let moved = match world.position() {
        Some(answered) => (0..3).any(|index| {
            (f64::from(answered[index]) - observed.position_before[index]).abs() >= TOLERANCE
        }),
        None => false,
    };
    assert_eq!(moved, observed.moved, "{label}: whether the avatar moved");

    let wanted_rows: Vec<(Uuid, u32, i32)> = observed
        .access
        .iter()
        .map(|row| {
            (
                Uuid::parse_str(&row.agent_id).unwrap_or_else(|error| {
                    panic!("{label}: the fixture's ban agent parses: {error}")
                }),
                row.flags,
                row.expires,
            )
        })
        .collect();
    assert_eq!(
        world.access(),
        wanted_rows,
        "{label}: the west parcel's access list, 2618-2627's ban"
    );

    // 2618-2627's `Add` fires no `TriggerLandObjectUpdated`, because
    // `LandData.ParcelAccessList` (LandData.cs 574-584) is a getter and a
    // setter over one field, so neither side stores a row or sends a parcel
    // element for the ban.
    assert!(
        world.packets().is_empty(),
        "{label}: the ban stores nothing, so no parcel element goes out: {:?}",
        world.packets()
    );

    match &observed.thrown {
        Some(text) => {
            assert!(
                input.expect_throw,
                "{label}: the pin faulted and the case does not say it should"
            );
            assert!(
                text.starts_with("ArgumentException"),
                "{label}: 2574's duplicate key, recorded as {text}"
            );
            assert!(
                text.contains(&world.target.to_string()),
                "{label}: the throw names the target, recorded as {text}"
            );
        }
        None => assert!(
            !input.expect_throw,
            "{label}: the case expects a fault the pin did not take"
        ),
    }

    Report {
        sends: observed.sends.len(),
        moved: observed.moved,
        timers: observed.timers_after,
        rows: world.access().len(),
        thrown: observed.thrown.is_some(),
        no_target: input.no_target,
        no_power: !observed.can_edit,
    }
}

// ---------------------------------------------------------------------------
// The row's own words, which the fixture does not carry a case for: the avatar
// does not move while frozen and moves after, and a frozen avatar that logs
// out, sits or goes to another region leaves no timer behind.
// ---------------------------------------------------------------------------

/// The smallest world the three tests below need: one parcel over the whole
/// region, the flat ground, a parcel-owner caller and a resident target, both
/// arrived and neither administrator nor god — the shape
/// `freeze-a-resident-for-thirty-seconds` records.
fn frozen_world() -> (Scene, Heightmap, Uuid, Uuid, Arc<ViewerFeed>) {
    let caller = Uuid::from_u128(0xA1);
    let target = Uuid::from_u128(0xD1);
    let mut map = crate::parcels::test_parcel_rects(&[ParcelRect {
        min_x: 0,
        min_y: 0,
        max_x: REGION,
        max_y: REGION,
        owner: caller,
        group: Uuid::nil(),
        group_owned: false,
        name: "One".to_owned(),
    }]);
    map.update_geometry(None);
    let parcels = Arc::new(map);
    let terrain = Heightmap::from_cells(REGION, REGION, vec![TERRAIN; CELLS]);
    let mut scene = scene_with(&parcels);
    let feed = stand_in(&mut scene, target, "T", "Arboretum", [64.0, 128.0, 20.0]);
    let _caller = stand_in(&mut scene, caller, "C", "Quimby", [64.0, 64.0, 20.0]);
    (scene, terrain, caller, target, feed)
}

/// One walk control through the presence's own movement half, then the frame's
/// own step over it: the two halves [`Body::apply`] and
/// `step_avatars` already run per tick, and the actor is the arrival's own
/// because `step_physics` answers for one
/// and this harness has no physics scene to hand it.
///
/// The steps are a hundred milliseconds apart because `Body::apply` records the
/// control word before `handle_movement`'s `allow_movement` gate, so a second
/// step carrying the same word is filtered as insignificant unless the gap
/// `movement_significant` asks for has passed. The frame ticks at `FRAME_TIME`,
/// about ninety-one milliseconds, which
/// clears it.
fn step(scene: &mut Scene, terrain: &Heightmap, agent: Uuid, controls: u32, sequence: u32) {
    let now_ms = crate::motion::clock_ms(Instant::now()) + 100 * u64::from(sequence);
    let avatar = scene.presences.get_mut(&agent).expect("the presence");
    avatar.body.new_actor();
    avatar.body.apply(
        &walking_update(now_ms, sequence, controls),
        0,
        &mut avatar.pose,
    );
    step_avatars(
        scene.pose_owner,
        &mut scene.presences,
        Some(terrain),
        &scene.characters,
    );
}

/// The two horizontal axes. `walk::integrate` snaps Z to the
/// ground and zeroes its velocity on every step, frozen or not, so Z is the one
/// axis a walk control does not own here.
fn horizontal(position: [f32; 3]) -> [f32; 2] {
    [position[0], position[1]]
}

/// "The avatar does not move while frozen and moves after." The pin's gate
/// (`ScenePresence.cs` 2863) wraps the rotation write, the move-to-target
/// writes and the whole movement block, and the block's product is
/// `TargetVelocity` (4058), which the step integrates into the pose.
#[test]
fn a_frozen_avatar_does_not_move_and_moves_when_the_timer_ends() {
    let (mut scene, terrain, caller, target, feed) = frozen_world();
    let now = Instant::now();
    scene.apply_parcel_freeze(caller, 0, target, now);
    feed.take_avatar_packets(usize::MAX);
    let avatar = scene.presences.get(&target).expect("the presence");
    assert!(
        !avatar.body.allow_movement(),
        "2569 takes the movement away"
    );
    assert!(
        avatar.frozen_until.is_some(),
        "2572-2574 starts the deadline"
    );
    let before = horizontal(avatar.pose.position);

    step(
        &mut scene,
        &terrain,
        target,
        crate::motion::CONTROL_AT_POS,
        1,
    );
    let avatar = scene.presences.get(&target).expect("the presence");
    assert_eq!(
        horizontal(avatar.pose.position),
        before,
        "a frozen avatar takes no movement from a walk control"
    );
    assert_eq!(
        avatar.body.view().target_velocity,
        [0.0; 3],
        "and writes no velocity, which is what 2863's gate stops"
    );

    // The timer's end, 2589-2591: the deadline goes and the movement comes
    // back, and the same walk control now moves the avatar.
    scene.freeze_due(now + FREEZE);
    let avatar = scene.presences.get(&target).expect("the presence");
    assert!(avatar.frozen_until.is_none(), "the deadline is gone");
    assert!(avatar.body.allow_movement(), "2590 gives the movement back");
    step(
        &mut scene,
        &terrain,
        target,
        crate::motion::CONTROL_AT_POS,
        2,
    );
    let avatar = scene.presences.get(&target).expect("the presence");
    assert_ne!(
        horizontal(avatar.pose.position),
        before,
        "and the avatar moves after"
    );
    assert_eq!(
        agent_alert_texts(&feed),
        ["The freeze has worn off; you may go about your business."],
        "2592's release reaches the avatar that stayed put; the replay is what \
         pins the text to the pin"
    );

    // 2577's unfreeze branch gives the movement back inside the handler too.
    scene.apply_parcel_freeze(caller, 1, target, now);
    let avatar = scene.presences.get(&target).expect("the presence");
    assert!(avatar.body.allow_movement(), "2578 releases it");
    assert!(
        avatar.frozen_until.is_none(),
        "and 2581-2582 leaves no timer"
    );
}

/// "A frozen avatar that logs out … leaves no timer behind." The pin's timer is
/// module-level (2551) and its callback holds the presence (2573), so it fires
/// on an avatar that has gone; a deadline riding the presence cannot, because
/// the departure takes the presence and the viewer with
/// it.
#[test]
fn a_frozen_avatar_that_logs_out_leaves_no_timer() {
    let (mut scene, _terrain, caller, target, feed) = frozen_world();
    let now = Instant::now();
    scene.apply_parcel_freeze(caller, 0, target, now);
    feed.take_avatar_packets(usize::MAX);
    scene.presences.remove(&target);
    scene.viewers.remove(&target);

    scene.freeze_due(now + FREEZE);
    assert!(
        feed.take_avatar_packets(usize::MAX).is_empty(),
        "a departed avatar gets no alert, and the pin's orphaned timer would \
         have sent one"
    );
    // And the gate the departure leaves behind refuses a freeze for it.
    scene.apply_parcel_freeze(caller, 0, target, now + FREEZE);
    assert!(
        feed.take_avatar_packets(usize::MAX).is_empty(),
        "2556-2559's presence test sends nothing for an avatar that left"
    );
}

/// "…sits or crosses a border leaves no timer behind." Both ends of the second
/// one are the frame's own marks: `Body::is_sitting` is the pin's `IsSitting`
/// (1020), and `Body::child_agent` is away in another region. The pin's timer
/// fires on either and still sends 2592's message; [`Scene::freeze_due`] drops
/// the deadline and the message together, which is the divergence
/// `docs/found/Q658a.md` records. A parcel crossing inside the region is not
/// either mark, so the deadline stands and the alert goes — which is what
/// `freeze-the-timer-end-releases-the-avatar` records.
#[test]
fn a_frozen_avatar_that_sits_or_goes_away_leaves_no_timer() {
    for seated in [true, false] {
        let (mut scene, terrain, caller, target, feed) = frozen_world();
        let now = Instant::now();
        scene.apply_parcel_freeze(caller, 0, target, now);
        feed.take_avatar_packets(usize::MAX);
        if seated {
            // 2844-2845: SIT_ON_GROUND runs before the gate at 2863, so a
            // frozen avatar can still sit.
            step(
                &mut scene,
                &terrain,
                target,
                crate::motion::CONTROL_SIT_ON_GROUND,
                1,
            );
            assert!(
                scene
                    .presences
                    .get(&target)
                    .expect("the presence")
                    .body
                    .is_sitting(),
                "the frozen avatar sat"
            );
        } else {
            scene
                .presences
                .get_mut(&target)
                .expect("the presence")
                .body
                .set_child(true);
        }

        scene.freeze_due(now + FREEZE);
        let avatar = scene.presences.get(&target).expect("the presence");
        assert!(
            avatar.frozen_until.is_none(),
            "the deadline is gone at the tick past it"
        );
        assert!(
            avatar.body.allow_movement(),
            "2590 gives the movement back whatever the avatar did"
        );
        assert!(
            feed.take_avatar_packets(usize::MAX).is_empty(),
            "and 2592's release does not follow the pin's timer to an avatar \
             that sat or went away"
        );
    }
}

/// The west parcel's row count, read off the scene each time: the ban path
/// replaces the map, so a handle taken before the packet would answer for the
/// parcel the packet never wrote.
fn west_rows(scene: &Scene) -> usize {
    scene
        .parcels
        .as_ref()
        .expect("the region's land")
        .by_local_id(1)
        .expect("the west parcel the fixture seeds")
        .access
        .len()
}

/// The refusal count of `region.parcel-access-eject`, read off the diag
/// metrics. The counter is process global and libtest runs these tests in
/// parallel, so a delta is exact only while one test moves the id: the
/// reporting site is the eject's ban path and nothing else in the crate
/// refuses it, and only the test below fills a parcel to its cap.
/// `parcels/access.rs` reads its own id's delta the same way.
fn ban_refusals() -> u64 {
    let prefix = format!(
        "ferroan_limit_hits_total{{limit=\"{}\",action=\"refuse\"}} ",
        ferroan_diag::REGION_PARCEL_ACCESS_EJECT
    );
    ferroan_diag::metrics()
        .lines()
        .find_map(|line| line.strip_prefix(&prefix))
        .and_then(|count| count.trim().parse().ok())
        .unwrap_or(0)
}

/// `region.parcel-access-eject` (Q658a): 2618-2627 appends one row per packet
/// with no find and no replace, so a parcel already at `MAX_PARCEL_ACCESS`
/// takes no more — and the move at 2614 and the two alerts at 2615-2616 stand,
/// because the pin runs all three before the ban. The readout is counted too,
/// because a bound that refuses without reporting reads as zero.
///
/// The other side of the bound is the recorded ban case, whose appended row
/// `check_case` compares against the pin's own access list. This is the side
/// no case reaches: 65,536 rows filled by hand, since an oracle case carrying
/// that many would be a dump rather than a record.
#[test]
fn the_ban_bound_refuses_the_row_past_the_cap_and_leaves_the_move() {
    let fixture = fixture();
    let case = fixture
        .cases
        .iter()
        .find(|case| case.input.id == "eject-with-the-lowest-bit-set-bans-the-target")
        .expect("the fixture's ban case");
    let mut world = World::build(&fixture, case);

    // The stand-in rows count against the bound and nothing here reads one,
    // and their agents sit far above every id the fixture carries, so no row
    // below could answer for the target.
    let parcels = world.scene.parcels.as_ref().expect("the region's land");
    let mut parcel = parcels
        .by_local_id(1)
        .expect("the west parcel the fixture seeds")
        .clone();
    parcel.access = (0..crate::parcels::access::MAX_PARCEL_ACCESS)
        .map(|index| LandAccess {
            agent: Uuid::from_u128((1u128 << 100) | index as u128),
            flags: crate::parcels::access::BAN,
            expires: 0,
        })
        .collect();
    world.scene.parcels = Some(Arc::new(
        parcels
            .replaced(parcel.local_id, parcel)
            .expect("the parcel just read out of it"),
    ));
    let installed = Arc::clone(world.scene.parcels.as_ref().expect("the region's land"));
    assert_eq!(
        west_rows(&world.scene),
        crate::parcels::access::MAX_PARCEL_ACCESS,
        "the parcel stands at the cap before the packet"
    );

    let from = world.position().expect("the target's presence");
    let hits = ban_refusals();
    world.post(case.input.flags);

    // 2614: the move stands, to the point the recorded case answers.
    let to = world.position().expect("the target's presence");
    for index in 0..3 {
        close(
            to[index],
            case.observed.position_after[index],
            "the refused ban's destination",
        );
    }
    assert_ne!(from, to, "the target still moved out of its parcel");

    // 2615-2616: both alerts stand, text for text as the pin sent them.
    for client in ["target", "caller"] {
        let expected: Vec<String> = case
            .observed
            .sends
            .iter()
            .filter(|sent| sent.client == client)
            .map(|sent| sent.text.clone())
            .collect();
        let sent: Vec<String> = world
            .sends(client)
            .iter()
            .map(|sent| sent.text.clone())
            .collect();
        assert_eq!(sent, expected, "the {client}'s alert stands");
    }

    // The refusal: nothing stored, the map the handler found left in place,
    // and the readout counting the one packet.
    assert_eq!(
        west_rows(&world.scene),
        crate::parcels::access::MAX_PARCEL_ACCESS,
        "the refused ban stored nothing"
    );
    assert!(
        Arc::ptr_eq(
            world.scene.parcels.as_ref().expect("the region's land"),
            &installed
        ),
        "the refusal left the map alone rather than replacing it with one row \
         more"
    );
    assert_eq!(
        ban_refusals() - hits,
        1,
        "the refusal reported region.parcel-access-eject"
    );
}
