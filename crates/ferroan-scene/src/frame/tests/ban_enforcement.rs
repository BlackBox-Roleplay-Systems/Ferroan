// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

//! Q653's ban and access enforcement against the pin
//! (`LandManagementModule.cs` 358-432, 434-447, 449-465, 469-489, 522-529
//! and `LandObject.cs` 786-986 at Pin10
//! 7dbaf74dd6d4c520d31875b7e37a31fade29323a): the three alerts, the forced
//! position, the height gate, the god rule, the ban-line properties packet,
//! the entry leg, the owned-NPC judgement Q798 moved onto this row, and the
//! group-access collection five cases drive through the membership map.
//!
//! The scene cases drive [`Scene::ban_enforcement_movement`] and the
//! judgement functions directly, the way Q618's estate-ban cases drive
//! [`Scene::estate_ban_delta`]: one covered parcel with the flags the case
//! names, the wall seam at the fixture's second so an expiry is exact, and a
//! recording sink on the parcel door so the properties packet is read as the
//! bytes the merged element builder wrote.
//!
//! Every case lands its avatar the way a login does — [`arrive_in`], the
//! `CompleteMovement` port, which stamps `currentParcelUUID` (frame.rs
//! 16711-16742) — because the pin's entry leg compares against that stamp
//! (459-464) and a case that never set it would fire the leg on a move the
//! pin answers with one enforcement. The two anchors are then written by
//! hand: `posLastMove` five metres back opens the 0.25 m squared leg
//! (4741-4744), and `posLastSignificantMove` five metres back opens the
//! 16 m one (4747-4751) beside it. A case that wants only the first leg
//! leaves the significant anchor at the pose.
//!
//! The packet's shape is not rebuilt here — the merged `ParcelProperties`
//! element builder carries these bytes and the parcel-properties rows pin
//! them; what these cases read is the status, the sequence and the snap the
//! line send passes (469-489, 510-519).

use super::*;
use crate::frame::scene_ban_enforcement::{
    BAN_LEAVE_OWN_WILL_ALERT, BANNED_ALERT, COLLISION_BANNED, COLLISION_NOT_ON_ACCESS_LIST,
    NO_ACCESS_ALERT, PresenceFacts, is_banned_from_land, is_banned_from_land_inner,
    is_in_land_access_list, is_restricted_from_land, is_restricted_from_land_inner,
    march_to_held_cell,
};
use crate::npc::{NpcRecord, PresenceType};
use crate::parcels::LandAccess;
use crate::parcels::access::{ACCESS, BAN};
use crate::parcels::edit::flags::{USE_ACCESS_GROUP, USE_ACCESS_LIST, USE_BAN_LIST};
use std::sync::{Arc, Mutex};

/// The estate owner, the estate manager, the stranger, an NPC's owner, the NPC
/// itself and the parcel group the group-access cases name, the ids these
/// cases use.
const OWNER: Uuid = Uuid::from_u128(0x0006_5301);
const ESTATE_MANAGER: Uuid = Uuid::from_u128(0x0006_5302);
const STRANGER: Uuid = Uuid::from_u128(0x0006_5303);
const NPC_OWNER: Uuid = Uuid::from_u128(0x0006_5304);
const NPC: Uuid = Uuid::from_u128(0x0006_5305);
const GROUP: Uuid = Uuid::from_u128(0x0006_5306);

/// The wall seam's second, the instant Q510's seam carries and `unix_seconds`
/// reduces to the i32 every expiry comparison reads (431-433).
const REF: i64 = 1_700_000_000;

/// One parcel covering a 256 m region with `flags`, the estate owner installed
/// and `access` seeded. The builder's own estate row is what
/// [`crate::parcels::ParcelMap::exempts`] reads, so a stranger is exempt in
/// none of these cases and the estate owner is exempt in all of them. The box
/// is stored the way [`two_bands`] stores it.
fn one_parcel(flags: u32, access: Vec<LandAccess>) -> Arc<crate::parcels::ParcelMap> {
    let map = crate::parcels::test_parcel_cover(OWNER, flags);
    let mut parcel = map.parcels()[0].clone();
    parcel.access = access;
    let mut next = map
        .replaced(parcel.local_id, parcel)
        .expect("the seeded parcel");
    next.update_geometry(None);
    Arc::new(next)
}

/// One cover parcel naming `group`, for the cases that drive the group-access
/// collection through the frame: [`one_parcel`]'s parcel carries the builder's
/// nil group (parcels.rs 207), and 834's gate reads the membership map only
/// when the parcel names a group.
fn group_parcel(flags: u32, group: Uuid) -> Arc<crate::parcels::ParcelMap> {
    let map = crate::parcels::test_parcel_cover(OWNER, flags);
    let mut parcel = map.parcels()[0].clone();
    parcel.group = group;
    let mut next = map
        .replaced(parcel.local_id, parcel)
        .expect("the seeded parcel");
    next.update_geometry(None);
    Arc::new(next)
}

/// The viewer's login membership map takes `group`: the state the region
/// installs at attach (frame.rs 1767-1768), the map the group gate reads —
/// 841's client list, Ferroan's fold of it. Powers stay zero; the read is a
/// membership test, not a powers one.
fn member(scene: &mut Scene, agent: Uuid, group: Uuid) {
    scene
        .viewers
        .get_mut(&agent)
        .unwrap()
        .link
        .rights
        .groups
        .insert(group, 0);
}

/// Two bands over a 256 m region, the west one carrying `west_flags` and the
/// east nothing, with `access` seeded on the west. The band builder marks the
/// cells by metre, so the west covers x < 128 and the east x >= 128.
///
/// The box is stored the way region open stores it: `scene_open.rs` 136 hands
/// `update_geometry` the heightmap, and `None` stands in here because these
/// cases carry no terrain. The band builder marks cells and leaves
/// `aabb_min`/`aabb_max` at zero, the march's clip (205-206, 231-232) reads
/// the stored pair, and a case that reaches the walk needs the sample a
/// loaded region carries.
fn two_bands(west_flags: u32, access: Vec<LandAccess>) -> Arc<crate::parcels::ParcelMap> {
    let bands = [
        crate::parcels::ParcelBand {
            min_x: 0,
            max_x: 128,
            owner: OWNER,
            group: Uuid::nil(),
            flags: west_flags,
            name: "west".to_owned(),
        },
        crate::parcels::ParcelBand {
            min_x: 128,
            max_x: 256,
            owner: OWNER,
            group: Uuid::nil(),
            flags: 0,
            name: "east".to_owned(),
        },
    ];
    let map = crate::parcels::test_parcel_bands(&bands);
    let mut west = map.parcels()[0].clone();
    west.access = access;
    let mut next = map.replaced(west.local_id, west).expect("the west band");
    next.update_geometry(None);
    Arc::new(next)
}

/// The corner fixture the march guards need, over [`test_dwell_map`]'s cell
/// rectangles: an L-shaped allowed parcel — the bottom bar x 24..35 over
/// y 24..27 and the left column x 24..27 over y 28..35, in cells — whose
/// bounding box holds the 8×8 corner x 28..35, y 28..35 that the parcel
/// does not, and a banned parcel sitting in that corner at x 30..33,
/// y 30..33. The avatar lands at cell (31, 31): on the banned parcel,
/// inside the allowed parcel's box and unheld by it — the one position from
/// which the clip (205-254) lets a degenerate direction through to the march
/// on rectangular tiles as well, a neighbour's box never holding the
/// avatar's own cell. `update_geometry` samples both parcels' boxes the way
/// region open does, as [`two_bands`] records.
fn corner_l() -> Arc<crate::parcels::ParcelMap> {
    let map = crate::parcels::test_dwell_map(&[
        crate::parcels::DwellCase {
            local_id: 1,
            dwell: 0.0,
            rects: vec![(24, 24, 35, 27), (24, 28, 27, 35)],
        },
        crate::parcels::DwellCase {
            local_id: 2,
            dwell: 0.0,
            rects: vec![(30, 30, 33, 33)],
        },
    ]);
    let mut banned = map.parcels()[1].clone();
    banned.flags = USE_BAN_LIST;
    banned.access = vec![live(STRANGER, BAN)];
    let mut next = map
        .replaced(banned.local_id, banned)
        .expect("the banned corner");
    next.update_geometry(None);
    Arc::new(next)
}

/// The three-band region the joined-slave case ranks: a clean band over
/// x 0..64, the banned master over x 64..192 and the slave over x 192..256,
/// one owner, with `Join` (1347-1414) having run over (64, 0)-(256, 256).
/// Both sampled bands are in the selection, the master is the larger of the
/// two (1381-1382's largest-by-area rule, the slave's cells being a third of
/// the master's), and `performFinalLandJoin` (916) has dropped the slave: its
/// cells moved to the master's local id and its slot's local id zeroed while
/// the slot itself stays in the vector (`parcels::join`'s 916 comment).
///
/// `update_geometry` samples the three boxes the march's clip reads the way
/// region open stores them, before the join; the join then refreshes the
/// master's over the union and leaves the zeroed slot's alone.
fn joined_master_and_slave() -> Arc<crate::parcels::ParcelMap> {
    let bands = [
        crate::parcels::ParcelBand {
            min_x: 0,
            max_x: 64,
            owner: OWNER,
            group: Uuid::nil(),
            flags: 0,
            name: "clean".to_owned(),
        },
        crate::parcels::ParcelBand {
            min_x: 64,
            max_x: 192,
            owner: OWNER,
            group: Uuid::nil(),
            flags: USE_BAN_LIST,
            name: "master".to_owned(),
        },
        crate::parcels::ParcelBand {
            min_x: 192,
            max_x: 256,
            owner: OWNER,
            group: Uuid::nil(),
            flags: 0,
            name: "slave".to_owned(),
        },
    ];
    let mut map = crate::parcels::test_parcel_bands(&bands);
    // `test_parcel_bands` marks the cells and leaves `LandData.Area` at zero,
    // and `Join`'s largest-by-area rule (1381-1382) reads that field: with
    // every parcel at zero no master is chosen, `max_index` stays negative and
    // the join answers nothing. Each band's area is its own cells times
    // sixteen square metres, the count `ParcelMap::insert` and the join's own
    // recount both make of a grid.
    let (_, rows) = map.extents();
    for (index, band) in bands.iter().enumerate() {
        let mut parcel = map.parcels()[index].clone();
        let columns = (band.max_x - band.min_x) / 4;
        parcel.area = columns * rows * 16;
        if index == 1 {
            parcel.access = vec![live(STRANGER, BAN)];
        }
        map = map.replaced(parcel.local_id, parcel).expect("the band");
    }
    map.update_geometry(None);
    let memberships = |_agent: Uuid| -> Option<u64> { None };
    let join = map
        .joined(
            64,
            0,
            256,
            256,
            &crate::parcels::divide::DivideContext {
                agent: OWNER,
                memberships: &memberships,
                administrator: false,
                permissions: crate::client_flags::PermissionMode::Enforce,
                estate_staff: false,
                // The region's own setting on, the state every case that is
                // not about the gate starts from.
                allow_land_join_divide: true,
            },
        )
        .expect("the join");
    // The witness the case turns on: the slave's slot is still in the vector,
    // with no cell of the grid reading it and its local id at zero.
    assert_eq!(join.removed, vec![3], "the slave's local id");
    assert_eq!(join.map.parcels()[2].local_id, 0, "the zeroed slot");
    Arc::new(join.map)
}

/// The scene the enforcement runs against: the parcels above, the wall seam
/// at `REF`, and a recording sink on the parcel door.
fn ban_scene(parcels: &Arc<crate::parcels::ParcelMap>) -> (Scene, Arc<Mutex<Vec<Vec<u8>>>>) {
    let mut scene = scene_with(parcels);
    *scene.wall_override.lock().unwrap() = Some(REF * 1_000_000_000);
    let sent = Arc::new(Mutex::new(Vec::new()));
    let record = Arc::clone(&sent);
    scene.parcel_out = Some(Arc::new(move |_agent, element| {
        record
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .push(element.to_vec());
    }));
    (scene, sent)
}

/// An avatar landed at `position` with its viewer open and its initial data
/// run, so the tick's two gates admit it, and both the feed and the parcel
/// sink emptied of everything the login itself sent. Returns the feed.
fn landed(
    scene: &mut Scene,
    sent: &Arc<Mutex<Vec<Vec<u8>>>>,
    agent: Uuid,
    position: [f32; 3],
) -> Arc<ViewerFeed> {
    let (feed, _) = open_viewer_flags(scene, agent, true, 1 << 7);
    arrive_in(scene, agent, position);
    arm_initial(scene, agent);
    feed.take_avatar_packets(usize::MAX);
    sent.lock().unwrap().clear();
    feed
}

/// The 0.5 m leg's anchor only: `posLastMove` five metres west of where the
/// avatar stands, `posLastSignificantMove` left at the pose so the 16 m leg
/// stays closed.
fn first_leg(scene: &mut Scene, agent: Uuid, position: [f32; 3]) {
    let west = [position[0] - 5.0, position[1], position[2]];
    let avatar = scene.presences.get_mut(&agent).unwrap();
    avatar.last_move = west;
    avatar.pos_last_significant_move = position;
}

/// Both legs' anchors five metres west, so the 16 m squared gate
/// (4747-4751) opens beside the 0.25 m one.
fn both_legs(scene: &mut Scene, agent: Uuid, position: [f32; 3]) {
    let west = [position[0] - 5.0, position[1], position[2]];
    let avatar = scene.presences.get_mut(&agent).unwrap();
    avatar.last_move = west;
    avatar.pos_last_significant_move = west;
}

/// The alerts one feed received, in order, and nothing else it received.
fn alert_texts(feed: &Arc<ViewerFeed>) -> Vec<String> {
    feed.take_avatar_packets(usize::MAX)
        .into_iter()
        .filter_map(|packet| match packet {
            AvatarPacket::Alert(text) => Some(text),
            _ => None,
        })
        .collect()
}

/// An access row, `expires` the stamp 982-983 and 897-898 compare.
fn entry(agent: Uuid, flags: u32, expires: i32) -> LandAccess {
    LandAccess {
        agent,
        flags,
        expires,
    }
}

/// A live row: `Expires == 0` never expires (981, 897).
fn live(agent: Uuid, flags: u32) -> LandAccess {
    entry(agent, flags, 0)
}

/// The facts an NPC presence carries, with no group access unless the case
/// says otherwise.
fn npc_facts(owner: Option<Uuid>) -> PresenceFacts {
    PresenceFacts {
        present: true,
        is_npc: true,
        npc_owner: owner,
        group_access: false,
    }
}

/// The facts a served stranger's presence carries.
fn stranger_facts() -> PresenceFacts {
    PresenceFacts {
        present: true,
        is_npc: false,
        npc_owner: None,
        group_access: false,
    }
}

/// The restricted parcel's alert and the lift, the row's first closure
/// (358-432): a stranger over an access-list parcel they are not on, 2 m
/// below the 100 m safe height and so within the 4 m the lift branch covers,
/// is alerted `You do not have access to the parcel` (372) and lifted to
/// `h + 4` (400-406) with the forced set taking it (446).
///
/// One enforcement only: the lift leaves the avatar over the same parcel, so
/// the stamp the entry leg compares against (459-464) still names it and the
/// leg stays closed.
#[test]
fn the_restricted_parcel_alerts_and_lifts_the_avatar() {
    let parcels = one_parcel(USE_ACCESS_LIST, Vec::new());
    let (mut scene, sent) = ban_scene(&parcels);
    let feed = landed(&mut scene, &sent, STRANGER, [128.0, 128.0, 98.0]);
    first_leg(&mut scene, STRANGER, [128.0, 128.0, 98.0]);

    scene.ban_enforcement_movement(None);

    assert_eq!(
        alert_texts(&feed),
        [NO_ACCESS_ALERT.to_owned()],
        "374's sentence"
    );
    let avatar = scene.presences.get(&STRANGER).unwrap();
    assert_eq!(
        avatar.pose.position,
        [128.0, 128.0, 104.0],
        "the lift to h + 4 (400-406); the ground is zero without a heightmap"
    );
    assert_eq!(
        avatar.last_known_allowed,
        [128.0, 128.0, 104.0],
        "442: the forced position becomes the last allowed one"
    );
    assert!(avatar.forced, "446: the forced set takes the avatar");
    assert!(
        sent.lock().unwrap().is_empty(),
        "the enforcement itself sends no properties packet"
    );
}

/// The same enforcement through the frame's own tick, the path the frame
/// thread drives (`run.rs` 316 calls `tick`, and `tick` runs this pass at
/// 507 beside `note_parcel_crossings` at 510). Deleting the call from `tick`
/// is the one wiring change no case above would catch, so this one drives the
/// loop's frame and reads the alert.
///
/// The assertion is the alert and not the position: `tick` steps the avatars
/// first (464), and a step over a region with no heightmap can move the
/// avatar's Z, which changes which branch of `enforce_bans` answers — the
/// lift at 400-406 when the avatar stays within 4 m of the safe height, the
/// deep-ban walk at 408-419 when it does not. Both send the same alert at
/// 397-399, and the alert is what the row closes on.
#[test]
fn the_frame_tick_enforces_the_ban() {
    let parcels = one_parcel(USE_BAN_LIST, vec![live(STRANGER, BAN)]);
    let (mut scene, sent) = ban_scene(&parcels);
    let feed = landed(&mut scene, &sent, STRANGER, [128.0, 128.0, 98.0]);
    first_leg(&mut scene, STRANGER, [128.0, 128.0, 98.0]);

    let _ = tick(&mut scene, None, 0);

    assert_eq!(
        alert_texts(&feed),
        [BANNED_ALERT.to_owned()],
        "the tick's pass alerted the banned stranger"
    );
    let avatar = scene.presences.get(&STRANGER).unwrap();
    assert!(
        avatar.forced || avatar.pose.position != [128.0, 128.0, 98.0],
        "the tick's pass moved the avatar or took it: {:?}",
        avatar.pose.position
    );
}

/// The banned parcel's alert with forceful bans on (378-383, 397-399): a
/// stranger on the ban list is alerted `You are banned from parcel` and
/// lifted. The parcel carries no access-list flag, so the restricted
/// judgement answers false at 921-923 and the ban's reason is the one that
/// fires; with both flags on, 382's assignment overwrites the restricted
/// reason, which the case below covers.
#[test]
fn the_banned_parcel_alerts_with_forceful_bans_on() {
    let parcels = one_parcel(USE_BAN_LIST, vec![live(STRANGER, BAN)]);
    let (mut scene, sent) = ban_scene(&parcels);
    let feed = landed(&mut scene, &sent, STRANGER, [128.0, 128.0, 98.0]);
    first_leg(&mut scene, STRANGER, [128.0, 128.0, 98.0]);

    scene.ban_enforcement_movement(None);

    assert_eq!(
        alert_texts(&feed),
        [BANNED_ALERT.to_owned()],
        "382's sentence"
    );
    let avatar = scene.presences.get(&STRANGER).unwrap();
    assert_eq!(avatar.pose.position, [128.0, 128.0, 104.0]);
    assert!(avatar.forced);
}

/// Both flags on and the avatar on the access list as well: 372's reason is
/// written first and 379's overwrites it, so the ban's sentence is the one
/// that reaches the viewer and the alert is sent once (397-399).
#[test]
fn the_ban_reason_overwrites_the_restricted_reason() {
    let parcels = one_parcel(USE_BAN_LIST | USE_ACCESS_LIST, vec![live(STRANGER, BAN)]);
    let (mut scene, sent) = ban_scene(&parcels);
    let feed = landed(&mut scene, &sent, STRANGER, [128.0, 128.0, 98.0]);
    first_leg(&mut scene, STRANGER, [128.0, 128.0, 98.0]);

    scene.ban_enforcement_movement(None);

    assert_eq!(
        alert_texts(&feed),
        [BANNED_ALERT.to_owned()],
        "372 then 379"
    );
}

/// Forceful bans off (384-392): a banned-and-not-restricted avatar who is
/// already in the forced set is alerted `You are banned from parcel, please
/// leave by your own will` (391), the set is cleared (393), the position is
/// taken as it stands (394) and nothing is enforced. The set is seeded the
/// way an earlier restricted enforcement leaves it (446).
#[test]
fn forceful_bans_off_alerts_the_forced_and_leaves_the_avatar() {
    let parcels = one_parcel(USE_BAN_LIST, vec![live(STRANGER, BAN)]);
    let (mut scene, sent) = ban_scene(&parcels);
    let feed = landed(&mut scene, &sent, STRANGER, [128.0, 128.0, 98.0]);
    first_leg(&mut scene, STRANGER, [128.0, 128.0, 98.0]);
    scene.ban_lines.forceful = false;
    scene.presences.get_mut(&STRANGER).unwrap().forced = true;

    scene.ban_enforcement_movement(None);

    assert_eq!(
        alert_texts(&feed),
        [BAN_LEAVE_OWN_WILL_ALERT.to_owned()],
        "388's sentence, once the forced set holds the avatar"
    );
    let avatar = scene.presences.get(&STRANGER).unwrap();
    assert!(!avatar.forced, "389: the set is cleared");
    assert_eq!(
        avatar.pose.position,
        [128.0, 128.0, 98.0],
        "387-391: the avatar is left where it stands"
    );
    assert_eq!(
        avatar.last_known_allowed,
        [128.0, 128.0, 98.0],
        "390: the position is taken as it stands"
    );
}

/// The same avatar with the forced set clear takes no alert and is not
/// enforced either (387-388: the alert is the set's, and the leg returns at
/// 395). The position is still taken as it stands, the one write this branch
/// makes.
#[test]
fn forceful_bans_off_without_the_forced_set_enforces_nothing() {
    let parcels = one_parcel(USE_BAN_LIST, vec![live(STRANGER, BAN)]);
    let (mut scene, sent) = ban_scene(&parcels);
    let feed = landed(&mut scene, &sent, STRANGER, [128.0, 128.0, 98.0]);
    first_leg(&mut scene, STRANGER, [128.0, 128.0, 98.0]);
    scene.ban_lines.forceful = false;

    scene.ban_enforcement_movement(None);

    assert!(
        alert_texts(&feed).is_empty(),
        "387-388: the forced set is the alert's mark"
    );
    let avatar = scene.presences.get(&STRANGER).unwrap();
    assert_eq!(avatar.pose.position, [128.0, 128.0, 98.0], "395");
    assert!(!avatar.forced);
    assert_eq!(
        avatar.last_known_allowed,
        [128.0, 128.0, 98.0],
        "390: the position is taken as it stands"
    );
}

/// The height gate (361-368): an avatar above the ground plus the safe
/// height is cleared of the forced set, its `lastKnownAllowedPosition` takes
/// its position and nothing is enforced, however the lists stand.
#[test]
fn above_the_safe_height_is_cleared_and_not_enforced() {
    let parcels = one_parcel(USE_BAN_LIST, vec![live(STRANGER, BAN)]);
    let (mut scene, sent) = ban_scene(&parcels);
    let feed = landed(&mut scene, &sent, STRANGER, [128.0, 128.0, 150.0]);
    first_leg(&mut scene, STRANGER, [128.0, 128.0, 150.0]);
    scene.presences.get_mut(&STRANGER).unwrap().forced = true;

    scene.ban_enforcement_movement(None);

    assert!(alert_texts(&feed).is_empty(), "364-368 enforces nothing");
    let avatar = scene.presences.get(&STRANGER).unwrap();
    assert!(!avatar.forced, "365: the forced set is cleared");
    assert_eq!(avatar.pose.position, [128.0, 128.0, 150.0]);
    assert_eq!(
        avatar.last_known_allowed,
        [128.0, 128.0, 150.0],
        "366: the position is taken as it stands"
    );
}

/// The god rule, as the pin has it. `Scene.Permissions.IsGod` and
/// `IsAdministrator` are one fold — both read `OnIsAdministrator`
/// (`Scene.Permissions.cs` 883-895 and 911-923) — and
/// `LandObject.m_scenePermissions` is that same instance, so the
/// administrator the ban and access exemptions read (873-885, 904-916) is the
/// god 436 would refuse to move. A god is therefore **exempt**: no alert, no
/// move, the set cleared.
///
/// The row's sentence "A god still gets the alert and is not moved (436)" is
/// not the pin's behaviour, and `ForceAvatarToPosition`'s early return is
/// unreachable from this caller for a god; docs/found/Q653.md records it, and
/// the port keeps the check at 436 as the pin writes it.
#[test]
fn a_god_is_exempt_and_neither_alerted_nor_moved() {
    let map = one_parcel(USE_BAN_LIST, vec![live(STRANGER, BAN)]);
    map.set_administrator(Arc::new(|agent| agent == STRANGER));
    let (mut scene, sent) = ban_scene(&map);
    let feed = landed(&mut scene, &sent, STRANGER, [128.0, 128.0, 98.0]);
    first_leg(&mut scene, STRANGER, [128.0, 128.0, 98.0]);
    scene.presences.get_mut(&STRANGER).unwrap().forced = true;
    assert!(scene.is_god(STRANGER), "the installed god rule");

    scene.ban_enforcement_movement(None);

    assert!(alert_texts(&feed).is_empty(), "873-888 exempts the god");
    let avatar = scene.presences.get(&STRANGER).unwrap();
    assert_eq!(
        avatar.pose.position,
        [128.0, 128.0, 98.0],
        "the god is left where they stand"
    );
    assert!(!avatar.forced, "426-431 clears the set");
}

/// The ban-line packet (469-489, 522-529): a root that is not an NPC, past
/// the 16 m squared anchor, with the show flag on and the estate not
/// `TaxFree`, receives one properties element at the banned parcel's
/// [`COLLISION_BANNED`] status. 480 passes the status as the `sequence_id`
/// argument, so the element carries it at `SequenceID` — a non-snap send
/// stores its own sequence (510-519) and the field is `LLClientView.cs` 6828
/// — while `RequestResult` stays `ParcelResult.Single`, the fixed zero at
/// 6824 that the merged builder writes as an empty integer. The snap is 480's
/// `false`.
///
/// The avatar stands at 128 m, above the 100 m safe height, so the first leg
/// clears it (364-368) and the only send is the line's.
#[test]
fn the_ban_line_packet_carries_the_collision_status() {
    let parcels = one_parcel(USE_BAN_LIST, vec![live(STRANGER, BAN)]);
    let (mut scene, sent) = ban_scene(&parcels);
    let feed = landed(&mut scene, &sent, STRANGER, [128.0, 128.0, 128.0]);
    both_legs(&mut scene, STRANGER, [128.0, 128.0, 128.0]);

    scene.ban_enforcement_movement(None);

    assert!(
        alert_texts(&feed).is_empty(),
        "the height gate answers the first leg"
    );
    let sent = sent.lock().unwrap();
    assert_eq!(sent.len(), 1, "481: only send one");
    let element = String::from_utf8_lossy(&sent[0]).into_owned();
    assert!(
        element.contains("<key>RequestResult</key><integer />"),
        "480's `(int)ParcelResult.Single` is the fixed zero, not the status: \
         {element}"
    );
    assert!(
        element.contains(&format!(
            "<key>SequenceID</key><integer>{COLLISION_BANNED}</integer>"
        )),
        "510-519: the non-snap send stores its own sequence"
    );
    assert!(
        element.contains("<key>SnapSelection</key><boolean>0</boolean>"),
        "480's false snap: {element}"
    );
    assert!(
        element.contains("<key>LocalID</key><integer>1</integer>"),
        "the banned parcel's own local id: {element}"
    );
}

/// The restricted line's packet (483-487): an access-list parcel the avatar
/// is not on answers [`COLLISION_NOT_ON_ACCESS_LIST`], at the same
/// `sequence_id` argument and the same fixed `RequestResult`. The ban test
/// runs first within one parcel (478-482 before 483-487); this parcel carries
/// no ban row, so the restricted status is the one that fires.
#[test]
fn the_restricted_line_packet_carries_its_status() {
    let parcels = one_parcel(USE_ACCESS_LIST, Vec::new());
    let (mut scene, sent) = ban_scene(&parcels);
    landed(&mut scene, &sent, STRANGER, [128.0, 128.0, 128.0]);
    both_legs(&mut scene, STRANGER, [128.0, 128.0, 128.0]);

    scene.ban_enforcement_movement(None);

    let sent = sent.lock().unwrap();
    assert_eq!(sent.len(), 1, "486: only send one");
    let element = String::from_utf8_lossy(&sent[0]).into_owned();
    assert!(
        element.contains(&format!(
            "<key>SequenceID</key><integer>{COLLISION_NOT_ON_ACCESS_LIST}</integer>"
        )),
        "485's status at the sequence argument: {element}"
    );
    assert!(
        element.contains("<key>RequestResult</key><integer />"),
        "485's `(int)ParcelResult.Single` is the fixed zero: {element}"
    );
}

/// The order inside one parcel (478-487): a parcel carrying both list bits,
/// a live ban row for the avatar and no access row answers the line leg at
/// [`COLLISION_BANNED`] — the ban test runs first (480 before 485), so the
/// restricted answer never leaves on this parcel. The two single-list line
/// tests cannot see the order: each carries one list, so the other check's
/// gate stays closed either way, and the oracle's only both-flags row
/// (`ban-reason-overwrites-restricted`) drives `enforce`, not `line`. This
/// case, and its recorded row
/// `the-both-flags-parcel-answers-collision-banned`, kill the swap: the
/// restricted check first would answer [`COLLISION_NOT_ON_ACCESS_LIST`] here.
///
/// The avatar stands at 128 m, above the 100 m safe height, so the first leg
/// clears it (364-368) and the only send is the line's.
#[test]
fn the_both_flags_parcel_answers_collision_banned() {
    let parcels = one_parcel(USE_BAN_LIST | USE_ACCESS_LIST, vec![live(STRANGER, BAN)]);
    let (mut scene, sent) = ban_scene(&parcels);
    landed(&mut scene, &sent, STRANGER, [128.0, 128.0, 128.0]);
    both_legs(&mut scene, STRANGER, [128.0, 128.0, 128.0]);

    scene.ban_enforcement_movement(None);

    let sent = sent.lock().unwrap();
    assert_eq!(sent.len(), 1, "481: only send one");
    let element = String::from_utf8_lossy(&sent[0]).into_owned();
    assert!(
        element.contains(&format!(
            "<key>SequenceID</key><integer>{COLLISION_BANNED}</integer>"
        )),
        "480's status, not 485's, on the parcel that answers both: {element}"
    );
    assert!(
        element.contains("<key>LocalID</key><integer>1</integer>"),
        "the parcel's own local id: {element}"
    );
}

/// Lines stay off (522-529): `TaxFree` and the show flag each answer the
/// walk before it runs, so neither sends a packet however the lists stand.
/// The estate flag is the live model's, read at the pin's 528 gate, and the
/// show flag is the module's field the ini read writes, which is Q704's row.
#[test]
fn the_lines_stay_off_when_tax_free_or_the_show_flag_is_off() {
    let parcels = one_parcel(USE_BAN_LIST, vec![live(STRANGER, BAN)]);

    // TaxFree, through the estate model the gate reads (527).
    let (mut scene, sent) = ban_scene(&parcels);
    landed(&mut scene, &sent, STRANGER, [128.0, 128.0, 128.0]);
    both_legs(&mut scene, STRANGER, [128.0, 128.0, 128.0]);
    scene.region_info.estate.tax_free = true;

    scene.ban_enforcement_movement(None);
    assert!(
        sent.lock().unwrap().is_empty(),
        "528: a TaxFree estate sends no line"
    );

    // The show flag off, the estate back at its default.
    let (mut scene, sent) = ban_scene(&parcels);
    landed(&mut scene, &sent, STRANGER, [128.0, 128.0, 128.0]);
    both_legs(&mut scene, STRANGER, [128.0, 128.0, 128.0]);
    scene.ban_lines.show_lines = false;

    scene.ban_enforcement_movement(None);
    assert!(
        sent.lock().unwrap().is_empty(),
        "528: the show flag off sends no line"
    );
}

/// The NPC gate (525) is the **second** leg's: an NPC is answered there,
/// so it never receives a line packet, while the first leg still runs for it
/// — `EventManagerOnClientMovement` (538-539) checks the child flag alone.
/// The NPC lands below the safe height over a parcel that bans it, so the
/// first leg lifts it (400-406, 446) and the second sends nothing. Its alert
/// reaches no feed: an NPC has no viewer and `Scene::send` drops for one
/// (frame.rs 14118-14122). The pin's NPC does alert — the fixture's
/// `an-npc-is-enforced-but-gets-no-line` records `You are banned from
/// parcel` with `npcClientNull: false` — so this is a Ferroan-side gap and
/// not a match on the pin; `docs/found/Q653.md` records it.
#[test]
fn an_npc_gets_no_line_packet_but_is_enforced() {
    let parcels = one_parcel(USE_BAN_LIST, vec![live(NPC, BAN)]);
    let (mut scene, sent) = ban_scene(&parcels);
    // An NPC carries no viewer, so it lands without one: `landed` would open
    // a circuit for it, and the case is about a presence the tick admits with
    // no viewer behind it.
    arrive_in(&mut scene, NPC, [128.0, 128.0, 98.0]);
    sent.lock().unwrap().clear();
    // Both anchors open, so the NPC check at 525 is the only thing between
    // this presence and the line send: a walk that lost the check would
    // answer with a packet here.
    both_legs(&mut scene, NPC, [128.0, 128.0, 98.0]);
    scene.presences.get_mut(&NPC).unwrap().presence = PresenceType::Npc;
    scene.npcs.insert(
        NPC,
        NpcRecord {
            first_name: String::new(),
            last_name: String::new(),
            owner: NPC_OWNER,
            sense_as_agent: true,
            born_ms: 0,
            circuit_code: 0,
            active_group_id: Uuid::nil(),
            profile_about: String::new(),
            profile_image: Uuid::nil(),
        },
    );

    scene.ban_enforcement_movement(None);

    assert!(
        sent.lock().unwrap().is_empty(),
        "525: an NPC is answered before the walk"
    );
    let avatar = scene.presences.get(&NPC).unwrap();
    assert_eq!(
        avatar.pose.position,
        [128.0, 128.0, 104.0],
        "538-539: the first leg still runs for an NPC"
    );
    assert!(avatar.forced, "446");
}

/// The owned-NPC judgement Q798 moved onto this row
/// (`LandObject.cs` 955-974): a zero owner is restricted (968-969), a null
/// NPC client is restricted (962-964), the parcel owner's own entry allows
/// (971-972), and an owned NPC otherwise answers `!IsInLandAccessList(owner)`
/// (974) — the owner on the access list allows, the owner off it restricts.
/// The NPC branch sits behind the two earlier answers: group access (947) and
/// the NPC's own membership (952) each allow before it runs.
#[test]
fn the_owned_npc_is_judged_by_its_owner() {
    let now = REF as i32;
    let parcel_of = |flags: u32, access: Vec<LandAccess>| {
        let map = one_parcel(flags, access);
        map.parcels()[0].clone()
    };
    let bare = parcel_of(USE_ACCESS_LIST, Vec::new());
    // 968-969: a zero owner is restricted.
    assert!(
        is_restricted_from_land_inner(&bare, NPC, now, &npc_facts(Some(Uuid::nil()))),
        "968-969"
    );
    // 962-964: a null NPC client answers restricted.
    assert!(
        is_restricted_from_land_inner(&bare, NPC, now, &npc_facts(None)),
        "962-964"
    );
    // 971-972: the parcel owner's own NPC is allowed.
    assert!(
        !is_restricted_from_land_inner(&bare, NPC, now, &npc_facts(Some(OWNER))),
        "971-972"
    );
    // 974: an owned NPC off the access list is restricted.
    assert!(
        is_restricted_from_land_inner(&bare, NPC, now, &npc_facts(Some(NPC_OWNER))),
        "974 with the owner off the list"
    );
    // 974 with the owner on the list: allowed.
    let listed_owner = parcel_of(USE_ACCESS_LIST, vec![live(NPC_OWNER, ACCESS)]);
    assert!(
        !is_restricted_from_land_inner(&listed_owner, NPC, now, &npc_facts(Some(NPC_OWNER))),
        "974 with the owner on the list"
    );
    // 952: the NPC itself on the list allows, ahead of the owner's branch.
    let listed_npc = parcel_of(USE_ACCESS_LIST, vec![live(NPC, ACCESS)]);
    assert!(
        !is_restricted_from_land_inner(&listed_npc, NPC, now, &npc_facts(Some(NPC_OWNER))),
        "952: the NPC itself on the list"
    );
    // 949-950: group access allows ahead of both.
    let grouped = PresenceFacts {
        group_access: true,
        ..npc_facts(Some(NPC_OWNER))
    };
    assert!(
        !is_restricted_from_land_inner(&bare, NPC, now, &grouped),
        "949-950: group access"
    );
    // 957-960: a presence that is not an NPC is restricted off the list, and
    // no presence at all is restricted.
    assert!(
        is_restricted_from_land_inner(&bare, STRANGER, now, &stranger_facts()),
        "959-960"
    );
    assert!(
        is_restricted_from_land_inner(
            &bare,
            STRANGER,
            now,
            &PresenceFacts {
                present: false,
                is_npc: false,
                npc_owner: None,
                group_access: false,
            }
        ),
        "956-957"
    );
    // 921-923: with the access-list flag off the parcel answers not
    // restricted whatever the presence is, which is why a ban-only parcel
    // never fires 374's sentence.
    let ban_only = parcel_of(USE_BAN_LIST, Vec::new());
    assert!(
        !is_restricted_from_land_inner(&ban_only, STRANGER, now, &stranger_facts()),
        "921-923"
    );
}

/// The expiry (982-983, 897-898): the first row for the agent decides, and
/// an expired one answers as expired — `Expires == 0` never expires and
/// `Expires > now` is the only survival.
#[test]
fn an_expired_row_answers_as_the_pins_expiry_reads_it() {
    let now = REF as i32;
    let parcel_of = |flags: u32, access: Vec<LandAccess>| {
        let map = one_parcel(flags, access);
        map.parcels()[0].clone()
    };
    assert!(
        is_restricted_from_land_inner(
            &parcel_of(USE_ACCESS_LIST, vec![entry(STRANGER, ACCESS, now - 1)]),
            STRANGER,
            now,
            &stranger_facts()
        ),
        "982-983: an expired access row answers restricted"
    );
    assert!(
        !is_restricted_from_land_inner(
            &parcel_of(USE_ACCESS_LIST, vec![entry(STRANGER, ACCESS, now + 1)]),
            STRANGER,
            now,
            &stranger_facts()
        ),
        "982-983: a live one allows"
    );
    assert!(
        !is_banned_from_land_inner(
            &parcel_of(USE_BAN_LIST, vec![entry(STRANGER, BAN, now - 1)]),
            STRANGER,
            now
        ),
        "897-898: an expired ban row does not ban"
    );
    assert!(
        is_banned_from_land_inner(
            &parcel_of(USE_BAN_LIST, vec![live(STRANGER, BAN)]),
            STRANGER,
            now
        ),
        "897-898: `Expires == 0` never expires"
    );
    // The first row decides: an expired row ahead of a live one for the same
    // agent answers as the expired one, as 981's in-loop return does, and the
    // same for the ban side at 897.
    assert!(
        !is_in_land_access_list(
            &parcel_of(
                USE_ACCESS_LIST,
                vec![entry(STRANGER, ACCESS, now - 1), live(STRANGER, ACCESS)]
            ),
            STRANGER,
            now
        ),
        "982-983: the first row for the agent decides"
    );
    assert!(
        !is_banned_from_land_inner(
            &parcel_of(
                USE_BAN_LIST,
                vec![entry(STRANGER, BAN, now - 1), live(STRANGER, BAN)]
            ),
            STRANGER,
            now
        ),
        "897-898: the first ban row decides"
    );
}

/// The exemptions (873-885, 904-916), each of which answers the judgement
/// false before any list is read: `TaxFree`, the administrator, the estate
/// owner or manager, and the parcel owner. The agent is on both lists in
/// every case, so a judgement that reads them answers restricted.
#[test]
fn the_exemptions_answer_before_the_lists() {
    let now = REF as i32;
    let map = one_parcel(USE_BAN_LIST | USE_ACCESS_LIST, vec![live(STRANGER, BAN)]);
    let parcel = map.parcels()[0].clone();
    assert!(
        is_restricted_from_land_inner(&parcel, STRANGER, now, &stranger_facts()),
        "the stranger is restricted off the list"
    );
    assert!(
        is_banned_from_land_inner(&parcel, STRANGER, now),
        "and banned"
    );
    // The parcel owner is exempt (915-916 / 884-885).
    assert!(
        !is_restricted_from_land(&map, &parcel, OWNER, now, &stranger_facts()),
        "the parcel owner is exempt"
    );
    assert!(
        !is_banned_from_land(&map, &parcel, OWNER, now),
        "on the ban side too"
    );
    // A parcel someone else owns, so the estate's own rows are what exempt.
    let mut foreign = parcel.clone();
    foreign.owner = NPC_OWNER;
    let map = Arc::new(map.replaced(foreign.local_id, foreign.clone()).unwrap());
    assert!(
        !is_restricted_from_land(&map, &foreign, OWNER, now, &stranger_facts()),
        "the estate owner is exempt"
    );
    map.set_managers(vec![ESTATE_MANAGER]);
    assert!(
        !is_restricted_from_land(&map, &foreign, ESTATE_MANAGER, now, &stranger_facts()),
        "an estate manager is exempt"
    );
    assert!(
        !is_banned_from_land(&map, &foreign, ESTATE_MANAGER, now),
        "on the ban side too"
    );
    // The administrator is exempt (909-910 / 878-879).
    map.set_administrator(Arc::new(|agent| agent == NPC_OWNER));
    assert!(
        !is_banned_from_land(&map, &foreign, NPC_OWNER, now),
        "an administrator is exempt"
    );
    // TaxFree answers the whole region's access control (906-907 / 875-876).
    map.set_estate(Some(OWNER), Vec::new(), true);
    assert!(
        !is_restricted_from_land(&map, &foreign, STRANGER, now, &stranger_facts()),
        "TaxFree exempts everyone"
    );
    assert!(
        !is_banned_from_land(&map, &foreign, STRANGER, now),
        "on the ban side too"
    );
}

/// The deep ban's forced position (408-419): an avatar more than 4 m below
/// the safe height whose last allowed position is inside the banned parcel
/// takes the walk's answer. With the only parcel in the region banned the
/// walk finds no allowed parcel and answers the region edge (6196-6200), at
/// avatar height or ground height and never below the avatar's own Z
/// (6289-6302): the 128 m avatar at 50 m goes to the far horizontal edge at
/// the same height, 0.5 m inside it.
///
/// The pin's `pos is null` leg (412-416) — the teleport home the row names —
/// never runs: `Scene.GetNearestAllowedPosition` returns a non-nullable
/// `Vector3` at both of its definitions, so the walk always answers.
/// docs/found/Q653.md and the bug entry record it.
#[test]
fn the_deep_ban_forces_to_the_region_edge_when_no_parcel_is_allowed() {
    let parcels = one_parcel(USE_BAN_LIST, vec![live(STRANGER, BAN)]);
    let (mut scene, sent) = ban_scene(&parcels);
    let feed = landed(&mut scene, &sent, STRANGER, [128.0, 128.0, 50.0]);
    first_leg(&mut scene, STRANGER, [128.0, 128.0, 50.0]);
    scene
        .presences
        .get_mut(&STRANGER)
        .unwrap()
        .last_known_allowed = [128.0, 128.0, 50.0];

    scene.ban_enforcement_movement(None);

    let avatar = scene.presences.get(&STRANGER).unwrap();
    assert_eq!(alert_texts(&feed), [BANNED_ALERT.to_owned()]);
    assert_eq!(
        avatar.pose.position,
        [128.0, 255.5, 50.0],
        "6196-6200 and 6279-6286: the far horizontal edge, 0.5 m inside it"
    );
    assert_eq!(
        avatar.last_known_allowed, avatar.pose.position,
        "442: the forced position becomes the last allowed one"
    );
    assert!(avatar.forced, "446");
}

/// The deep ban outside the parcel (420-423): a two-band region whose west
/// half bans the avatar and whose east half is clean, an avatar in the west
/// whose last allowed position is in the east. `ContainsPoint` (408-409)
/// answers false for the west parcel, so the avatar is forced back to that
/// position rather than to the walk — and the entry leg then enforces on the
/// east parcel it entered, which is clean, so the forced set is cleared at
/// 430-431 exactly as the pin's second `EnforceBans` clears it (545-552 into
/// 449-465).
#[test]
fn the_deep_ban_outside_the_parcel_forces_back_to_the_last_allowed() {
    let map = two_bands(USE_BAN_LIST, vec![live(STRANGER, BAN)]);
    let (mut scene, sent) = ban_scene(&map);
    let feed = landed(&mut scene, &sent, STRANGER, [50.0, 128.0, 50.0]);
    first_leg(&mut scene, STRANGER, [50.0, 128.0, 50.0]);
    scene
        .presences
        .get_mut(&STRANGER)
        .unwrap()
        .last_known_allowed = [200.0, 128.0, 50.0];

    scene.ban_enforcement_movement(None);

    let avatar = scene.presences.get(&STRANGER).unwrap();
    assert_eq!(alert_texts(&feed), [BANNED_ALERT.to_owned()]);
    assert_eq!(
        avatar.pose.position,
        [200.0, 128.0, 50.0],
        "420-423: back to the last allowed position"
    );
    assert_eq!(
        avatar.last_known_allowed,
        [200.0, 128.0, 50.0],
        "442, then 429 on the clean parcel the entry leg enforces"
    );
    assert!(
        !avatar.forced,
        "430-431: the entry leg's enforcement on the clean east parcel clears \
         the set, as the pin's second EnforceBans does"
    );
}

/// The walk the other branch never reaches. With the last allowed position
/// inside the banned parcel, 408-409 passes and `EnforceBans` asks
/// `GetNearestAllowedPosition` (411) instead of forcing straight back (422):
/// the nearest allowed parcel is the clean east band, the avatar stands in
/// neither, and the march over the east band's own cells (256-268) answers
/// its first cell, snapped on the dominant axis (270-317) to `[128.5, 128.5]`.
/// With the box left at the zero the band builder writes, the clip (209-254)
/// answers null on every path and the walk falls to the ultimate backup
/// (6184-6191) — the avatar's own position, the answer 422 gives by another
/// route and wrong by the pin's.
#[test]
fn the_walk_answers_the_nearest_point_of_the_allowed_parcel() {
    let map = two_bands(USE_BAN_LIST, vec![live(STRANGER, BAN)]);
    let (mut scene, sent) = ban_scene(&map);
    let feed = landed(&mut scene, &sent, STRANGER, [50.0, 128.0, 50.0]);
    first_leg(&mut scene, STRANGER, [50.0, 128.0, 50.0]);
    // 408-409: the last allowed position is inside the banned west band, so
    // the walk runs rather than the 420-423 branch.
    scene
        .presences
        .get_mut(&STRANGER)
        .unwrap()
        .last_known_allowed = [50.0, 128.0, 50.0];

    scene.ban_enforcement_movement(None);

    let avatar = scene.presences.get(&STRANGER).unwrap();
    assert_eq!(alert_texts(&feed), [BANNED_ALERT.to_owned()]);
    assert_eq!(
        avatar.pose.position,
        [128.5, 128.5, 50.0],
        "417-418 into 6174-6181: the first cell of the east band, at the \
         avatar's own height because 50 m is above the ground point"
    );
    assert!(
        !avatar.forced,
        "428-429: the entry leg's enforcement on the clean east band clears \
         the set, as the pin's second EnforceBans does"
    );
}

/// A parcel a join removed is not in the list the walk ranks (`Scene.cs`
/// 6221 over `AllParcels` 327-332, with `performFinalLandJoin`'s
/// `removeLandObject` 916 into 855 having taken the slave's key out of the
/// dictionary). Ferroan's slot stays in the vector with its local id zeroed,
/// and a slot the access-list and ban-list flags are both off is neither
/// restricted nor banned — 316-317 and 288-289 answer false, and the
/// exemption at 385 reads the estate's owner, not the avatar — so ranking it
/// anyway puts the cell-less parcel's `[0, 0]` centre (`centre_points`' empty
/// arm) into a strict `<` ranking it wins from 66 m east of the origin: 4756
/// against the clean band's 12820. The march then never finds `local_id` 0 in
/// the grid (`cell_holds`), the clip answers null on the tombstone's own box,
/// the walk falls to the ultimate backup (6184-6191) — the last allowed
/// position, which 701-706 has already established is inside the banned
/// master — and the force writes a point the avatar is banned from.
///
/// The pin's walk has only the clean band, so it marches to it: from (66, 20)
/// toward the band's centre (32, 128) the clip pulls the test cell back from
/// 16.5 to the box's 15, the march stands on it at once, and the snap on the
/// dominant axis (270-317) takes y — `5 * 4 + 0.5` is 20.5, and the x the same
/// ray reaches is 65.84, past the cell's far edge at `60 + 3.5`, so it clamps
/// to 63.5: `[63.5, 20.5]` at the avatar's own 50 m. The entry leg then
/// enforces on the clean band the force landed on and clears the set at
/// 428-429.
#[test]
fn a_joined_away_parcel_is_not_ranked_by_the_nearest_allowed_walk() {
    let parcels = joined_master_and_slave();
    let (mut scene, sent) = ban_scene(&parcels);
    let feed = landed(&mut scene, &sent, STRANGER, [66.0, 20.0, 50.0]);
    first_leg(&mut scene, STRANGER, [66.0, 20.0, 50.0]);
    // 408-409: the last allowed position is inside the banned master, so the
    // walk runs rather than the 420-423 branch.
    scene
        .presences
        .get_mut(&STRANGER)
        .unwrap()
        .last_known_allowed = [66.0, 20.0, 50.0];

    scene.ban_enforcement_movement(None);

    let avatar = scene.presences.get(&STRANGER).unwrap();
    assert_eq!(alert_texts(&feed), [BANNED_ALERT.to_owned()], "398, once");
    assert_eq!(
        avatar.pose.position,
        [63.5, 20.5, 50.0],
        "417-418 into 6174-6181: the clean band's first cell from the avatar, \
         snapped on the dominant axis, at the avatar's own height"
    );
    assert!(
        !avatar.forced,
        "428-429: the entry leg's enforcement on the clean band clears the \
         set, which only happens if the walk left the banned master"
    );
}

/// The walk's velocity branch (6170-6174), which the zero-velocity cases above
/// never reach: a reverse velocity over 1 m long walks toward where the avatar
/// came from instead of toward the parcel's centre. The pin's own row is
/// `deep-ban-walks-along-the-reverse-velocity` — an avatar at 200 m inside the
/// banned east band moving east at 8 m/s, with its last allowed position inside
/// that band, so 408-409 passes and the march runs along −velocity. The clip
/// (216-222) pulls the test cell back from 50 to `maxx - 1`, 31, the march
/// stands on the west band's first cell and the snap on the dominant axis
/// (273-294) lands `[127.5, 128.5]` at the avatar's own 70 m; 443 zeroes the
/// velocity and the entry leg's enforcement on the clean west band clears the
/// forced set, which is the recorded row's whole `after`.
#[test]
fn the_walk_follows_the_reverse_velocity() {
    let map = two_bands(0, vec![live(STRANGER, BAN)]);
    // The ban sits on the east band, so the west stays clean and the walk has
    // somewhere to put the avatar.
    let mut east = map.parcels()[1].clone();
    east.flags = USE_BAN_LIST;
    east.access = vec![live(STRANGER, BAN)];
    let map = Arc::new(map.replaced(east.local_id, east).expect("the east band"));
    let (mut scene, sent) = ban_scene(&map);
    let feed = landed(&mut scene, &sent, STRANGER, [200.0, 128.0, 70.0]);
    first_leg(&mut scene, STRANGER, [200.0, 128.0, 70.0]);
    {
        let avatar = scene.presences.get_mut(&STRANGER).unwrap();
        avatar.last_known_allowed = [200.0, 128.0, 70.0];
        avatar.pose.velocity = [8.0, 0.0, 0.0];
    }

    scene.ban_enforcement_movement(None);

    assert_eq!(alert_texts(&feed), [BANNED_ALERT.to_owned()], "398, once");
    let avatar = scene.presences.get(&STRANGER).unwrap();
    assert_eq!(
        avatar.pose.position,
        [127.5, 128.5, 70.0],
        "6172-6174 into 256-294: along the reverse velocity into the west \
         band's first cell, at the avatar's own height"
    );
    assert_eq!(
        avatar.pose.velocity, [0.0; 3],
        "443: the force zeroes the velocity"
    );
    assert!(
        !avatar.forced,
        "428-429: the entry leg's enforcement on the clean west band clears \
         the set, as the pin's second EnforceBans does"
    );
}

/// The march's direction guard on the rectangular layout (Q653's
/// first-pass review): an infinite velocity is outside input the movement
/// path carries, and 6170-6174's `dirlen > 1.0` admits it — the length the
/// normalisation computes is infinite, the division leaves the direction
/// NaN, and on a port without the guard the clip's zero-direction arm is
/// what answers here (the avatar's cell 50 is outside the west band's box,
/// so this layout does not spin; the corner case below does). The guard
/// refuses the direction under `region.ban-march-direction` and the walk
/// falls to the centre leg the pin's own `nearestPoint ??=` (Scene.cs
/// 6176-6177) provides — the same [-1, 0] the finite reverse velocity
/// normalises to, so the answer is the reverse-velocity test's, and the
/// counter is the only thing this layout tells the two ports apart by.
#[test]
fn an_infinite_velocity_refuses_the_march_and_the_centre_leg_answers() {
    let _limits = crate::parcels::limits_lock();
    let map = two_bands(0, vec![live(STRANGER, BAN)]);
    // The ban sits on the east band, so the west stays clean and the walk has
    // somewhere to put the avatar.
    let mut east = map.parcels()[1].clone();
    east.flags = USE_BAN_LIST;
    east.access = vec![live(STRANGER, BAN)];
    let map = Arc::new(map.replaced(east.local_id, east).expect("the east band"));
    let (mut scene, sent) = ban_scene(&map);
    let feed = landed(&mut scene, &sent, STRANGER, [200.0, 128.0, 70.0]);
    first_leg(&mut scene, STRANGER, [200.0, 128.0, 70.0]);
    {
        let avatar = scene.presences.get_mut(&STRANGER).unwrap();
        avatar.last_known_allowed = [200.0, 128.0, 70.0];
        avatar.pose.velocity = [f32::INFINITY, 0.0, 0.0];
    }
    let before = crate::parcels::limit_hits(ferroan_diag::REGION_BAN_MARCH_DIRECTION, "refuse");

    scene.ban_enforcement_movement(None);

    let after = crate::parcels::limit_hits(ferroan_diag::REGION_BAN_MARCH_DIRECTION, "refuse");
    assert_eq!(
        after,
        before + 1,
        "the velocity march's infinite length refuses the direction once, \
         and the centre leg's finite direction does not"
    );
    assert_eq!(alert_texts(&feed), [BANNED_ALERT.to_owned()], "398, once");
    let avatar = scene.presences.get(&STRANGER).unwrap();
    assert_eq!(
        avatar.pose.position,
        [127.5, 128.5, 70.0],
        "6176-6177 into the centre leg: the same answer the finite reverse \
         velocity gives, both directions normalising to [-1, 0]"
    );
    assert_eq!(
        avatar.pose.velocity, [0.0; 3],
        "443: the force zeroes the velocity"
    );
    assert!(
        !avatar.forced,
        "428-429: the entry leg's enforcement on the clean west band clears \
         the set"
    );
}

/// The guard on the layout that spins (Q653's first-pass review, the
/// review's own example): the avatar at cell (31, 31) stands on the banned
/// corner parcel inside the L's bounding box and unheld by it, so the clip's
/// zero-direction arm — the only arm a NaN direction takes (223-229, 248-254) — lets
/// the march start, and without the guard the NaN step changes neither the
/// test point nor any bounds test, the loop's only exits, and the region
/// thread spins. The pre-fix port — no guard and no cap — hangs on this
/// case and the gate's timeout is its red; a port that drops only the guard
/// is caught by the cap, which refuses the spin after the corner box's
/// 2 × 144 + 8 steps and leaves this case red on the counter instead — the
/// battery's M1 and M2, measured. On this one the guard refuses the
/// direction under `region.ban-march-direction` and the centre leg answers.
///
/// The centre leg's march runs the diagonal from (31, 31) down-left, five
/// steps through the corner's unheld cells to the bar's (27, 27), and the
/// snap's Y-dominant arm (295-316) — the centre direction is exactly
/// diagonal, the L's centroid symmetric about it — adds 3.5 m to the found
/// point: 113.36 m, the fixture's corner hole at cell (28, 28), the cell a
/// real region's parcel would hold there. The pin's snap does the same in
/// this geometry; the entry leg's null answer (548-551's crash leg, which
/// Ferroan answers with no entry as the handler's null test at 459 would)
/// therefore leaves the forced set taken.
#[test]
fn the_march_refuses_a_direction_that_would_spin_the_loop() {
    let _limits = crate::parcels::limits_lock();
    let parcels = corner_l();
    let (mut scene, sent) = ban_scene(&parcels);
    let feed = landed(&mut scene, &sent, STRANGER, [124.0, 124.0, 50.0]);
    first_leg(&mut scene, STRANGER, [124.0, 124.0, 50.0]);
    {
        let avatar = scene.presences.get_mut(&STRANGER).unwrap();
        avatar.last_known_allowed = [124.0, 124.0, 50.0];
        avatar.pose.velocity = [f32::INFINITY, 0.0, 0.0];
    }
    let before = crate::parcels::limit_hits(ferroan_diag::REGION_BAN_MARCH_DIRECTION, "refuse");

    scene.ban_enforcement_movement(None);

    let after = crate::parcels::limit_hits(ferroan_diag::REGION_BAN_MARCH_DIRECTION, "refuse");
    assert_eq!(
        after,
        before + 1,
        "the velocity march's NaN direction refuses once"
    );
    assert_eq!(alert_texts(&feed), [BANNED_ALERT.to_owned()], "398, once");
    let avatar = scene.presences.get(&STRANGER).unwrap();
    assert_eq!(
        avatar.pose.velocity, [0.0; 3],
        "443: the force zeroes the velocity"
    );
    assert_eq!(
        avatar.pose.position,
        [113.35785, 113.35785, 50.0],
        "6176-6177 into the centre leg: the diagonal march's snap at the \
         avatar's own height, 50 m being above the ground point"
    );
    assert!(
        avatar.forced,
        "the snapped cell is the fixture's corner hole, so the entry leg's \
         null answer (548-551's shape) leaves the set taken at 446"
    );
}

/// The underflow path of the same guard, the zero-pair half of its test
/// (Q653's first-pass review): a velocity of `[1e-25, 1e-25, 2]` passes
/// 6172's `dirlen > 1.0` on its Z, the march's squared XY flushes to zero
/// in f32, and the normalisation's else arm writes the zero pair. The
/// re-test refuses it under `region.ban-march-direction`; a port that drops
/// the zero-pair half lets the still march run — the zero pair takes the
/// clip's zero arm, the test point already sitting inside the corner's box,
/// and a step of zero changes neither the test point nor any bounds test —
/// where the cap refuses the spin after the corner box's steps and this
/// case is red on the counter instead, the battery's M3, measured. The
/// centre leg's answer is the infinite-velocity case's, the same fixture at
/// the same position with the same refused velocity branch.
#[test]
fn the_march_refuses_an_underflowed_direction() {
    let _limits = crate::parcels::limits_lock();
    let parcels = corner_l();
    let (mut scene, sent) = ban_scene(&parcels);
    let feed = landed(&mut scene, &sent, STRANGER, [124.0, 124.0, 50.0]);
    first_leg(&mut scene, STRANGER, [124.0, 124.0, 50.0]);
    {
        let avatar = scene.presences.get_mut(&STRANGER).unwrap();
        avatar.last_known_allowed = [124.0, 124.0, 50.0];
        // The squared XY (1e-50) flushes to zero in f32; the Z is what
        // carries 6172's test over 1.0.
        avatar.pose.velocity = [1e-25, 1e-25, 2.0];
    }
    let before = crate::parcels::limit_hits(ferroan_diag::REGION_BAN_MARCH_DIRECTION, "refuse");

    scene.ban_enforcement_movement(None);

    let after = crate::parcels::limit_hits(ferroan_diag::REGION_BAN_MARCH_DIRECTION, "refuse");
    assert_eq!(after, before + 1, "the underflowed pair refuses once");
    assert_eq!(alert_texts(&feed), [BANNED_ALERT.to_owned()], "398, once");
    let avatar = scene.presences.get(&STRANGER).unwrap();
    assert_eq!(
        avatar.pose.velocity, [0.0; 3],
        "443: the force zeroes the velocity"
    );
    assert_eq!(
        avatar.pose.position,
        [113.35785, 113.35785, 50.0],
        "6176-6177 into the centre leg: the same answer the infinite \
         velocity's case gives"
    );
    assert!(
        avatar.forced,
        "the corner hole's null answer leaves the set taken at 446"
    );
}

/// The march's iteration cap, driven directly: the loop the guards make
/// unreachable from `nearest_point_along_direction` is the shipped loop, and
/// a cap whose check a future refactor deletes or inverts is invisible to
/// every test above — so this case calls it with the zero direction the
/// guards refuse upstream. The held parcel answers the first `cell_holds`
/// and takes no step; the ghost id no cell carries never holds, the test
/// point never moves, and past the cap — twice the 64 × 64 box's cells plus
/// eight, 8,200 steps — the march refuses under `region.ban-march-steps`
/// with the cap configured and the step count observed. Deleting the cap
/// check leaves this case spinning to the gate's timeout.
#[test]
fn the_march_cap_refuses_a_direction_that_never_arrives() {
    let _limits = crate::parcels::limits_lock();
    let map = one_parcel(0, Vec::new());
    let mut ghost = map.parcels()[0].clone();
    ghost.local_id = 999;
    let parcel = &map.parcels()[0];
    let before = crate::parcels::limit_hits(ferroan_diag::REGION_BAN_MARCH_STEPS, "refuse");

    let held = march_to_held_cell(&map, parcel, 1.5, 1.5, [0.0, 0.0]);
    let mid = crate::parcels::limit_hits(ferroan_diag::REGION_BAN_MARCH_STEPS, "refuse");
    assert_eq!(held, Some([1.5, 1.5]), "197-198: already here");
    assert_eq!(mid, before, "a march that starts held takes no step");

    let refused = march_to_held_cell(&map, &ghost, 1.5, 1.5, [0.0, 0.0]);
    let after = crate::parcels::limit_hits(ferroan_diag::REGION_BAN_MARCH_STEPS, "refuse");
    assert_eq!(refused, None, "256-268's exits, none of them fired");
    assert_eq!(
        after,
        before + 1,
        "the cap refusal reports region.ban-march-steps once"
    );
}

/// The entry leg on a crossing into a banned parcel (545-552 into
/// 449-465), and the pin's own quirk it lands on: the first enforcement lifts
/// the avatar to `h + 4`, the stamp still names the parcel it left, so the
/// leg runs and `EnforceBans` reads the lifted position — 4 m above the safe
/// height, which is **above** the gate at 363 — and clears the forced set at
/// 365 while keeping the position 410 wrote. The alert is sent once, at 401.
#[test]
fn a_crossing_into_a_banned_parcel_lifts_then_clears_the_forced_set() {
    let map = two_bands(0, vec![live(STRANGER, BAN)]);
    // The ban sits on the east band instead, so the west stays clean.
    let mut east = map.parcels()[1].clone();
    east.flags = USE_BAN_LIST;
    east.access = vec![live(STRANGER, BAN)];
    let map = Arc::new(map.replaced(east.local_id, east).expect("the east band"));
    let (mut scene, sent) = ban_scene(&map);
    let feed = landed(&mut scene, &sent, STRANGER, [50.0, 128.0, 98.0]);
    // The clean west parcel enforces nothing and takes the position as it
    // stands, which is the state the crossing starts from.
    first_leg(&mut scene, STRANGER, [50.0, 128.0, 98.0]);
    scene.ban_enforcement_movement(None);
    let crossed = [130.0, 128.0, 98.0];
    {
        let avatar = scene.presences.get_mut(&STRANGER).unwrap();
        avatar.pose.position = crossed;
        avatar.last_move = [50.0, 128.0, 98.0];
        avatar.pos_last_significant_move = crossed;
    }
    feed.take_avatar_packets(usize::MAX);

    scene.ban_enforcement_movement(None);

    assert_eq!(alert_texts(&feed), [BANNED_ALERT.to_owned()], "398, once");
    let avatar = scene.presences.get(&STRANGER).unwrap();
    assert_eq!(
        avatar.pose.position,
        [130.0, 128.0, 104.0],
        "410's lift survives the second enforcement"
    );
    assert!(
        !avatar.forced,
        "365: the second enforcement reads 4 m above the safe height and \
         clears the set"
    );
    assert_eq!(
        avatar.last_known_allowed,
        [130.0, 128.0, 104.0],
        "366: the lifted position is taken as it stands"
    );
}

/// The 0.5 m anchor stays the pre-force position across the tick's crossing
/// pass (`ScenePresence.cs` 4738 and 4743): the pin read the position once at
/// the top of `CheckForSignificantMovement` and wrote it to `posLastMove`
/// *ahead of* the trigger that may force the avatar, and nothing else writes
/// it — the `AbsolutePosition` setter (824-848) does not, and `CompleteMovement`
/// is not this path. The next frame's gate is therefore the distance from the
/// pre-force position, so a 4 m lift opens `EnforceBans` again and 363-367
/// clears the forced set at the lifted height.
///
/// Ferroan's crossing pass runs after the ban pass (`run.rs` 507, then 510)
/// and wrote the lifted pose into the anchor, so the second frame's gate
/// closed on an avatar standing still — `force_avatar_to_position` (756) had
/// zeroed its velocity — the same-tick entry leg does not run either (541-543
/// compares the stamp, and a lift does not change the parcel), `forced` stayed
/// taken (762) and the pin's next-frame clear never happened. A later entry
/// then suppressed its alert at 684-686.
///
/// The two passes run in `tick`'s order and not `tick` itself: the tick steps
/// the avatars first and a step over a region with no heightmap can move the
/// avatar's Z, which chooses the branch of `enforce_bans`. The case that
/// drives `tick` itself records that and asserts the alert instead, and this
/// one is about which branch the second frame reaches.
#[test]
fn the_second_frame_re_enters_enforcement_after_a_lift() {
    let parcels = one_parcel(USE_BAN_LIST, vec![live(STRANGER, BAN)]);
    let (mut scene, sent) = ban_scene(&parcels);
    let feed = landed(&mut scene, &sent, STRANGER, [128.0, 128.0, 98.0]);
    first_leg(&mut scene, STRANGER, [128.0, 128.0, 98.0]);

    // The first frame: 98 m is 2 m under the 100 m safe height, so 400-406's
    // lift answers and 446 takes the forced set.
    scene.ban_enforcement_movement(None);
    crate::frame::note_parcel_crossings(&mut scene);
    assert!(
        scene.presences.get(&STRANGER).unwrap().forced,
        "446: the first frame took the set"
    );

    // The second frame: the gate has to measure the 6 m the lift made, which
    // is only true of an anchor that never took the lifted pose.
    scene.ban_enforcement_movement(None);
    crate::frame::note_parcel_crossings(&mut scene);

    assert_eq!(
        alert_texts(&feed),
        [BANNED_ALERT.to_owned()],
        "398, once: the second frame answers at 363-368, above the alert"
    );
    let avatar = scene.presences.get(&STRANGER).unwrap();
    assert!(
        !avatar.forced,
        "365: the second frame reads 4 m above the safe height and clears the \
         set, which only happens if its gate opened on the lift"
    );
    assert_eq!(
        avatar.last_known_allowed,
        [128.0, 128.0, 104.0],
        "366: the lifted position is taken as it stands"
    );
}

/// The group gate's positive leg, through the real path: a parcel whose group
/// the viewer holds answers the restricted judgement before the access list
/// (949-950 ahead of 952), so the access-list parcel never restricts it — no
/// alert, 374's sentence never running, no lift, the forced set untouched. The
/// membership is the viewer's own login map (841's client list, Ferroan's fold
/// of it at attach), not a hand-supplied fact: `member` installs it the way
/// the region does, and a collection that read a different map, or answered
/// false for a member, restricts here and fails on the alert.
#[test]
fn the_parcel_group_member_is_not_restricted_by_the_access_list() {
    let parcels = group_parcel(USE_ACCESS_LIST | USE_ACCESS_GROUP, GROUP);
    let (mut scene, sent) = ban_scene(&parcels);
    let feed = landed(&mut scene, &sent, STRANGER, [128.0, 128.0, 98.0]);
    first_leg(&mut scene, STRANGER, [128.0, 128.0, 98.0]);
    member(&mut scene, STRANGER, GROUP);

    scene.ban_enforcement_movement(None);

    assert!(
        alert_texts(&feed).is_empty(),
        "949-950: group access answers before the access list (952), so the \
         restricted judgement allows"
    );
    let avatar = scene.presences.get(&STRANGER).unwrap();
    assert_eq!(
        avatar.pose.position,
        [128.0, 128.0, 98.0],
        "no enforcement moves the avatar"
    );
    assert!(!avatar.forced, "446's set stays untouched");
    assert!(
        sent.lock().unwrap().is_empty(),
        "the allowed judgement sends nothing"
    );
}

/// The group gate's negative leg: the same parcel and the same viewer without
/// the membership, so both halves of 834's gate pass and the read itself
/// answers false; the parcel restricts through the access-list path (952's
/// list empty) and the enforcement runs as the nil-group parcel's case runs
/// it — 374's sentence, the lift to h + 4 (400-406), the forced set taking it
/// (446). What this case is not: that case's parcel carries a nil group and
/// the gate answers at 834's first half before any map is read.
#[test]
fn the_parcel_group_non_member_is_restricted_and_lifted() {
    let parcels = group_parcel(USE_ACCESS_LIST | USE_ACCESS_GROUP, GROUP);
    let (mut scene, sent) = ban_scene(&parcels);
    let feed = landed(&mut scene, &sent, STRANGER, [128.0, 128.0, 98.0]);
    first_leg(&mut scene, STRANGER, [128.0, 128.0, 98.0]);

    scene.ban_enforcement_movement(None);

    assert_eq!(
        alert_texts(&feed),
        [NO_ACCESS_ALERT.to_owned()],
        "374's sentence"
    );
    let avatar = scene.presences.get(&STRANGER).unwrap();
    assert_eq!(
        avatar.pose.position,
        [128.0, 128.0, 104.0],
        "the lift to h + 4 (400-406); the ground is zero without a heightmap"
    );
    assert!(avatar.forced, "446: the forced set takes the avatar");
}

/// The gate's flag half: 834 reads `UseAccessGroup` before any membership, so
/// a viewer holding a group answers false on a parcel carrying no group gate,
/// and the access-list parcel restricts as usual. Deleting the flag test from
/// the gate leaves this case red on the lift — the membership would read and
/// allow.
#[test]
fn the_access_group_flag_gates_the_membership_read() {
    let parcels = group_parcel(USE_ACCESS_LIST, GROUP);
    let (mut scene, sent) = ban_scene(&parcels);
    let feed = landed(&mut scene, &sent, STRANGER, [128.0, 128.0, 98.0]);
    first_leg(&mut scene, STRANGER, [128.0, 128.0, 98.0]);
    member(&mut scene, STRANGER, GROUP);

    scene.ban_enforcement_movement(None);

    assert_eq!(
        alert_texts(&feed),
        [NO_ACCESS_ALERT.to_owned()],
        "834's flag gate: without UseAccessGroup the membership is never read"
    );
    assert_eq!(
        scene.presences.get(&STRANGER).unwrap().pose.position,
        [128.0, 128.0, 104.0],
        "the restricted judgement lifts as it does off the group path"
    );
}

/// The gate's nil half: 834's `IsNotZero` answers before the map is read, so
/// a parcel whose group is nil never restricts through a membership naming no
/// group. No login installs a nil key, so the case pins the gate itself the
/// way the cap case pins the cap; deleting the nil test from the gate leaves
/// it red on the lift — the nil-key membership would read and allow.
#[test]
fn the_nil_group_guard_answers_before_the_membership_read() {
    let parcels = group_parcel(USE_ACCESS_LIST | USE_ACCESS_GROUP, Uuid::nil());
    let (mut scene, sent) = ban_scene(&parcels);
    let feed = landed(&mut scene, &sent, STRANGER, [128.0, 128.0, 98.0]);
    first_leg(&mut scene, STRANGER, [128.0, 128.0, 98.0]);
    member(&mut scene, STRANGER, Uuid::nil());

    scene.ban_enforcement_movement(None);

    assert_eq!(
        alert_texts(&feed),
        [NO_ACCESS_ALERT.to_owned()],
        "834's IsNotZero gate: a nil-group parcel never reads the map"
    );
    assert_eq!(
        scene.presences.get(&STRANGER).unwrap().pose.position,
        [128.0, 128.0, 104.0],
        "the nil-key membership does not answer"
    );
}

/// The collection's NPC leg, the difference docs/found/Q653.md records: the
/// NPC lands without a viewer — the shape
/// `an_npc_gets_no_line_packet_but_is_enforced` uses — so there is no
/// membership map to read and the gate answers false however the group is
/// set — where the pin asks the NPC's own client (841), which the oracle's
/// harness answers with the parcel's group. The NPC is owned by an id off the
/// parcel's access list, so the false answer falls through to the owned-NPC
/// branch (974) and restricts: lifted and forced. A shape that granted group
/// access to a viewerless id, or read membership from the presence, is not
/// restricted and fails here on the lift.
#[test]
fn the_viewerless_npc_answers_false_to_the_group_gate() {
    let parcels = group_parcel(USE_ACCESS_LIST | USE_ACCESS_GROUP, GROUP);
    let (mut scene, sent) = ban_scene(&parcels);
    arrive_in(&mut scene, NPC, [128.0, 128.0, 98.0]);
    sent.lock().unwrap().clear();
    first_leg(&mut scene, NPC, [128.0, 128.0, 98.0]);
    scene.presences.get_mut(&NPC).unwrap().presence = PresenceType::Npc;
    scene.npcs.insert(
        NPC,
        NpcRecord {
            first_name: String::new(),
            last_name: String::new(),
            owner: NPC_OWNER,
            sense_as_agent: true,
            born_ms: 0,
            circuit_code: 0,
            active_group_id: Uuid::nil(),
            profile_about: String::new(),
            profile_image: Uuid::nil(),
        },
    );

    scene.ban_enforcement_movement(None);

    let avatar = scene.presences.get(&NPC).unwrap();
    assert_eq!(
        avatar.pose.position,
        [128.0, 128.0, 104.0],
        "949-950 answers false for a viewerless id and 974 restricts: an \
         owner off the access list lifts the NPC"
    );
    assert!(avatar.forced, "446");
}
