// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

//! Q618's estate ban delta against the live estate model
//! (`EstateManagementModule.cs` 1067-1157 and 1159-1200 at Pin10
//! 7dbaf74dd6d4c520d31875b7e37a31fade29323a): the commit, the alerts, the
//! flush's allow-and-ban reply and the send-home leg, tested on the scene the
//! ban branch runs against and once end to end through the frame's request
//! door, the way Q617's manager delta is.
//!
//! The scene tests drive [`Scene::estate_ban_delta`] directly with the wall
//! seam at the fixture's second, so the committed row's `BanTime` is exact
//! (`Util.UnixTimeSinceEpoch`, 1143-1148), and with a recording sink on the
//! server-teleport door, so the send-home leg's three shapes — root sent
//! home, child left, nobody home — are read where they land. The frame test
//! carries the same delta through `estate_access_delta`: the alerts and the
//! two list packets on the requesting viewer's feed, the model moved for the
//! floater's next read, and the sink on the frame's own door.
//!
//! The reply's packet shape is not rebuilt here — the `estate-list` rows of
//! `fixtures/estate-delta` pin `SendEstateList`'s packets on the pin's own
//! method, and `the_estate_list_packets_match_the_recorded_reply` replays
//! them. What these tests read is which ids reach which packet: the allow
//! list unfiltered, the ban list through `SendBannedUserList`'s zero-id drop
//! (6621-6633), and the counts as the code's bit selects them (6533-6553).

use super::*;
use crate::estate::{
    BAN_ADMIN_ALERT, BAN_ALREADY_ALERT, BAN_FULL_ALERT, BAN_NOT_LIST_ALERT, ESTATE_BAN_LIMIT,
    EstateBansDelta,
};
use crate::estate_store::EstateBan;
use crate::region_info::EstateInfo;
use std::sync::Arc;

/// The fixture's roles, the ids `fixtures/estate-delta` names, so a reader
/// carries one set of words between the recording and these tests.
const OWNER: Uuid = Uuid::from_u128(0x2a);
const MANAGER: Uuid = Uuid::from_u128(0x2b);
const STRANGER: Uuid = Uuid::from_u128(0x2c);
const ADDED: Uuid = Uuid::from_u128(0x2d);
const INVOICE: Uuid = Uuid::from_u128(0x77);

/// The wall seam's second: `REF * 1_000_000_000` nanos is the fixed instant
/// Q510's seam carries, and `unix_seconds` reduces it to the i32 the pin's
/// `UnixTimeSinceEpoch` answers.
const REF: i64 = 1_700_000_000;

/// The recording sink's log: what the send-home door was asked to carry.
type BanSinkSeen = Arc<std::sync::Mutex<Vec<(Uuid, ServerTeleport)>>>;

/// The scene the ban branch runs against: the live model installed the way
/// the region's startup installs it, the wall seam at `REF`, and a recording
/// sink on the server-teleport door.
fn ban_scene() -> (Scene, BanSinkSeen) {
    let mut scene = object_scene(
        Vec::new(),
        crate::culling::settings(false, false, 5000.0, 32.0),
    );
    scene.region_info = crate::region_info::RegionInfoModel {
        estate: EstateInfo {
            estate_id: 120,
            owner: OWNER,
            managers: vec![MANAGER],
            ..Default::default()
        },
        ..Default::default()
    };
    *scene.wall_override.lock().unwrap() = Some(REF * 1_000_000_000);
    let seen = Arc::new(std::sync::Mutex::new(Vec::new()));
    let recording = Arc::clone(&seen);
    scene.server_teleport_out = Some(Arc::new(move |agent, spec| {
        recording
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .push((agent, spec));
        true
    }));
    (scene, seen)
}

/// One ban delta the gate would have routed: the flags and the target the
/// delta carries, with the permissions read at its clear and the reply asked
/// for.
fn ban_delta(add: bool, remove: bool, target: Uuid) -> EstateBansDelta {
    EstateBansDelta {
        invoice: INVOICE,
        target,
        add,
        remove,
        target_is_admin: false,
        need_reply: true,
    }
}

/// Seeded ban rows: the store's shape, banner the owner, the host columns
/// the pin pins (the Ferroan row does not carry them), a fixed stamp.
fn seeded_bans(ids: &[Uuid]) -> Vec<EstateBan> {
    ids.iter()
        .map(|id| EstateBan {
            banned: *id,
            banner: OWNER,
            time: 1000,
        })
        .collect()
}

/// A seat the target holds: the presence the send-home leg reads, `child`
/// standing for the raw `IsChildAgent` flag (1140-1146).
fn seat(scene: &mut Scene, target: Uuid, child: bool) {
    scene.presences.insert(
        target,
        Avatar::new(target, pose_at([128.0, 128.0, 25.0]), false, serials()),
    );
    scene
        .presences
        .get_mut(&target)
        .unwrap()
        .body
        .set_child(child);
}

/// One reply packet's six header blocks and its id blocks: the estate id and
/// the code as text, the four count blocks as text (the code's own bit
/// carries the count, 6533-6553), and the ids as the raw bytes the id blocks
/// carry (6555-6560).
fn reply_parts(
    packet: &ferroan_protocol::msgs::EstateOwnerMessage,
) -> (String, String, [String; 4], Vec<Vec<u8>>) {
    let text = |index: usize| -> String {
        let bytes = &packet.param_list[index].parameter;
        // The block's trailing NUL terminator (`Utils.StringToBytes`'s one
        // argument form, 6521): every byte up to the last non-NUL.
        let end = bytes
            .iter()
            .rposition(|byte| *byte != 0)
            .map_or(0, |pos| pos + 1);
        String::from_utf8(bytes[..end].to_vec()).unwrap()
    };
    let counts = [text(2), text(3), text(4), text(5)];
    let ids = packet.param_list[6..]
        .iter()
        .map(|block| block.parameter.clone())
        .collect();
    assert_eq!(packet.method_data.method, b"setaccess\0");
    (text(0), text(1), counts, ids)
}

/// One ban delta run the way the frame's arm runs it (Q619's reshape): the
/// branch, then — only where the branch answered `queued` — the flush's pair
/// built off the live model the way the arm builds it (845, 877–884). The
/// branch answers the flag and not the packets, because the pin's dictionary
/// holds one entry per client and a delta can carry the allow bits beside
/// them, so these read the pair here and the frame reads it there.
struct BanRun {
    alerts: Vec<String>,
    queued: bool,
    replies: Vec<ferroan_protocol::msgs::EstateOwnerMessage>,
}

fn run_ban(scene: &mut Scene, agent: Uuid, delta: &EstateBansDelta) -> BanRun {
    let sends = scene.estate_ban_delta(agent, delta);
    let replies = if sends.queued {
        let estate = &scene.region_info.estate;
        crate::estate::estate_allowed_or_ban_packets(
            agent,
            delta.invoice,
            estate.estate_id,
            &estate.allowed,
            &estate.bans,
        )
    } else {
        Vec::new()
    };
    BanRun {
        alerts: sends.alerts,
        queued: sends.queued,
        replies,
    }
}

/// The new add: the row the pin builds at 1126-1133 with the stamp the wall
/// seam carries, the two lists the flush answers at 877-884, and no alert.
#[test]
fn the_ban_add_commits_the_row_and_answers_the_two_lists() {
    let (mut scene, seen) = ban_scene();
    let sends = run_ban(&mut scene, OWNER, &ban_delta(true, false, STRANGER));
    assert!(sends.alerts.is_empty(), "a new add answers no alert");
    assert_eq!(
        scene.region_info.estate.bans,
        vec![EstateBan {
            banned: STRANGER,
            banner: OWNER,
            time: REF as i32,
        }],
        "the row the pin builds (1126-1133): target, banner, wall stamp"
    );
    assert_eq!(sends.replies.len(), 2, "the flush's two lists");
    let (estate, code, counts, ids) = reply_parts(&sends.replies[0]);
    assert_eq!((estate.as_str(), code.as_str()), ("120", "1"));
    assert_eq!(counts, ["0", "0", "0", "0"], "the allow list is empty");
    assert!(ids.is_empty(), "the allow list carries no ids");
    let (estate, code, counts, ids) = reply_parts(&sends.replies[1]);
    assert_eq!((estate.as_str(), code.as_str()), ("120", "4"));
    assert_eq!(
        counts,
        ["0", "0", "1", "0"],
        "the bans code's bit carries the count"
    );
    assert_eq!(ids, vec![STRANGER.as_bytes().to_vec()]);
    for packet in &sends.replies {
        assert_eq!(packet.agent_data.agent_id, OWNER);
        assert_eq!(packet.method_data.invoice, INVOICE);
    }
    // The target holds no presence: the send-home leg stops before the door
    // (1139, `GetScenePresence` null).
    assert!(seen.lock().unwrap().is_empty());
}

/// The allow entry goes with the add whatever `AddBan` stored (1134): the
/// target on the access list is taken off it, and the fold's `HasAccess`
/// read (455-461) stores the row while the deny bit is set.
#[test]
fn the_ban_add_takes_the_target_off_the_allow_list() {
    let (mut scene, _seen) = ban_scene();
    scene.region_info.estate.deny_anonymous = true;
    scene.region_info.estate.allowed = vec![STRANGER];
    let sends = run_ban(&mut scene, OWNER, &ban_delta(true, false, STRANGER));
    assert!(sends.alerts.is_empty());
    assert!(
        scene.region_info.estate.allowed.is_empty(),
        "RemoveEstateUser (333-336) ran whatever the fold stored"
    );
    assert_eq!(
        scene.region_info.estate.bans.len(),
        1,
        "HasAccess stored the row"
    );
    let (_, _, _, ids) = reply_parts(&sends.replies[1]);
    assert_eq!(ids, vec![STRANGER.as_bytes().to_vec()]);
}

/// The duplicate (1084-1092, 1152): the alert, the reply still queued (the
/// `needReply` at 1155-1156 sits outside the duplicate test), and nothing
/// else moved — no row added, no allow entry taken, no send-home.
#[test]
fn the_duplicate_alerts_and_still_answers() {
    let (mut scene, seen) = ban_scene();
    scene.region_info.estate.bans = seeded_bans(&[STRANGER]);
    scene.region_info.estate.allowed = vec![STRANGER];
    seat(&mut scene, STRANGER, false);
    let sends = run_ban(&mut scene, OWNER, &ban_delta(true, false, STRANGER));
    assert_eq!(sends.alerts, vec![BAN_ALREADY_ALERT]);
    assert_eq!(
        scene.region_info.estate.bans.len(),
        1,
        "the list is untouched"
    );
    assert_eq!(
        scene.region_info.estate.allowed,
        vec![STRANGER],
        "the allow entry stays: the removal runs inside the not-duplicate branch only"
    );
    assert_eq!(
        sends.replies.len(),
        2,
        "the reply queues on the duplicate too"
    );
    let (_, _, _, ids) = reply_parts(&sends.replies[1]);
    assert_eq!(ids, vec![STRANGER.as_bytes().to_vec()]);
    assert!(
        seen.lock().unwrap().is_empty(),
        "the duplicate does not reach the send-home leg"
    );
}

/// The cap (1074-1081): `EstateBansCount() >= 500` alerts once and answers
/// no reply, and the boundary below it commits. The pin's batch deduplicates
/// the alert across its run; one delta answers one alert here
/// (docs/found/Q618.md records the divergence). The refusal reports under
/// `estate.max-bans` — the reproduced pin cap's readout (AGENTS §6) — and
/// the committing add below the cap reports nothing.
#[test]
fn the_cap_alerts_at_the_fiftieth_and_stores_nothing() {
    // Held for the whole test: `ferroan_limit_hits_total` is
    // process-global and cargo runs one binary's tests in parallel, so the
    // counts below are only this test's while the lock held is.
    let _limits = crate::parcels::limits_lock();
    let (mut scene, seen) = ban_scene();
    let ids: Vec<Uuid> = (0..ESTATE_BAN_LIMIT)
        .map(|index| Uuid::from_u128(0x10_000 + index as u128))
        .collect();
    scene.region_info.estate.bans = seeded_bans(&ids);
    seat(&mut scene, STRANGER, false);
    let before = crate::parcels::limit_hits(ferroan_diag::ESTATE_MAX_BANS, "refuse");
    let sends = run_ban(&mut scene, OWNER, &ban_delta(true, false, STRANGER));
    let after = crate::parcels::limit_hits(ferroan_diag::ESTATE_MAX_BANS, "refuse");
    assert_eq!(sends.alerts, vec![BAN_FULL_ALERT]);
    assert!(sends.replies.is_empty(), "the cap answers no reply");
    assert_eq!(scene.region_info.estate.bans.len(), ESTATE_BAN_LIMIT);
    assert!(seen.lock().unwrap().is_empty());
    assert_eq!(
        after,
        before + 1,
        "the cap refusal reports estate.max-bans once"
    );

    // One below the cap: the add commits and the list answers — as the
    // pin's batches, 63 ids a packet (6509-6513), so the 500-id list is
    // seven full packets and a last one of 59.
    let (mut scene, _seen) = ban_scene();
    scene.region_info.estate.bans = seeded_bans(&ids[..ESTATE_BAN_LIMIT - 1]);
    let before = crate::parcels::limit_hits(ferroan_diag::ESTATE_MAX_BANS, "refuse");
    let sends = run_ban(&mut scene, OWNER, &ban_delta(true, false, STRANGER));
    let after = crate::parcels::limit_hits(ferroan_diag::ESTATE_MAX_BANS, "refuse");
    assert!(sends.alerts.is_empty());
    assert_eq!(after, before, "the committing add reports nothing");
    assert_eq!(scene.region_info.estate.bans.len(), ESTATE_BAN_LIMIT);
    assert_eq!(
        sends.replies.len(),
        9,
        "the allow packet then the eight ban batches"
    );
    let (_, code, counts, _) = reply_parts(&sends.replies[1]);
    assert_eq!((code.as_str(), counts[2].as_str()), ("4", "63"));
    let last = sends.replies.last().unwrap();
    let (_, _, counts, last_ids) = reply_parts(last);
    assert_eq!(counts[2], "59");
    assert_eq!(last_ids.len(), 59);
    assert_eq!(
        last_ids.last().unwrap(),
        &STRANGER.as_bytes().to_vec(),
        "the new row is the list's last"
    );
}

/// The administrator refusal (1068-1072): the gate's answer arrives as the
/// flag, the branch alerts and answers nothing at all — no reply, no row, no
/// send-home.
#[test]
fn the_admin_refusal_alerts_and_answers_nothing() {
    let (mut scene, seen) = ban_scene();
    scene.region_info.estate.allowed = vec![STRANGER];
    seat(&mut scene, STRANGER, false);
    let mut delta = ban_delta(true, false, STRANGER);
    delta.target_is_admin = true;
    let sends = run_ban(&mut scene, OWNER, &delta);
    assert_eq!(sends.alerts, vec![BAN_ADMIN_ALERT]);
    assert!(sends.replies.is_empty());
    assert!(scene.region_info.estate.bans.is_empty());
    assert_eq!(
        scene.region_info.estate.allowed,
        vec![STRANGER],
        "the refusal runs before the allow removal"
    );
    assert!(seen.lock().unwrap().is_empty());
}

/// The remove branch (1159-1200): the hit takes every matching row
/// (`RemoveBan`, 448-452, iterates a copy and removes each), the miss alerts
/// `User is not on the region ban list`, and the reply queues on the branch
/// either way (1198-1199).
#[test]
fn the_remove_takes_every_row_and_a_miss_alerts_and_still_answers() {
    let (mut scene, seen) = ban_scene();
    // Two rows with one id: the store can carry them (D145's load keeps
    // every row), and the pin's removal takes both.
    scene.region_info.estate.bans = vec![
        EstateBan {
            banned: STRANGER,
            banner: OWNER,
            time: 1000,
        },
        EstateBan {
            banned: STRANGER,
            banner: MANAGER,
            time: 2000,
        },
        EstateBan {
            banned: ADDED,
            banner: OWNER,
            time: 3000,
        },
    ];
    seat(&mut scene, STRANGER, false);
    let sends = run_ban(&mut scene, OWNER, &ban_delta(false, true, STRANGER));
    assert!(sends.alerts.is_empty(), "the hit answers no alert");
    assert_eq!(
        scene.region_info.estate.bans,
        vec![EstateBan {
            banned: ADDED,
            banner: OWNER,
            time: 3000,
        }],
        "every matching row went, the other stayed as it was"
    );
    assert_eq!(sends.replies.len(), 2, "the reply queues on the hit");
    let (_, _, counts, ids) = reply_parts(&sends.replies[1]);
    assert_eq!(counts[2], "1");
    assert_eq!(ids, vec![ADDED.as_bytes().to_vec()]);
    assert!(
        seen.lock().unwrap().is_empty(),
        "the remove branch has no send-home leg"
    );

    // The miss: the alert, the reply still queued, the list untouched.
    let (mut scene, _seen) = ban_scene();
    scene.region_info.estate.bans = seeded_bans(&[ADDED]);
    let sends = run_ban(&mut scene, OWNER, &ban_delta(false, true, STRANGER));
    assert_eq!(sends.alerts, vec![BAN_NOT_LIST_ALERT]);
    assert_eq!(scene.region_info.estate.bans.len(), 1);
    assert_eq!(sends.replies.len(), 2);
}

/// TB213's runtime shape (D145): with `DenyAnonymous` stored and the target
/// neither staff nor on the access list, `IsBanned(target, 32)` (399-428)
/// answers true through the `(32 & 4) == 0` arm and `AddBan` (435-441) stores
/// nothing — while the handler carries on exactly the same: the allow
/// removal, the send-home leg and the reply all run as they do on a stored
/// add. The reply's ban list simply does not carry the row.
#[test]
fn the_deny_anonymous_fold_stores_nothing_but_the_rest_runs() {
    let (mut scene, seen) = ban_scene();
    scene.region_info.estate.deny_anonymous = true;
    seat(&mut scene, STRANGER, false);
    let sends = run_ban(&mut scene, OWNER, &ban_delta(true, false, STRANGER));
    assert!(sends.alerts.is_empty(), "the fold is silent");
    assert!(
        scene.region_info.estate.bans.is_empty(),
        "AddBan stored nothing (435-441)"
    );
    assert_eq!(sends.replies.len(), 2, "the reply queues either way");
    let (_, _, counts, ids) = reply_parts(&sends.replies[1]);
    assert_eq!(counts[2], "0");
    assert!(ids.is_empty());
    assert_eq!(
        seen.lock().unwrap().as_slice(),
        &[(STRANGER, ServerTeleport::Home)],
        "the send-home leg runs whether or not the row was stored (1138)"
    );
}

/// The fold's other three shapes: `HasAccess` stores the row while the deny
/// bit is set; `DenyMinors` never refuses (the flag word is 32 and
/// `(32 & 32) != 0`, 411-417 — what the row's wording loose-ends and
/// D145's own text carries); and the `DoDeny*` factors fold with the stored
/// bits (155-159, 235-239).
#[test]
fn the_fold_stores_for_access_staff_and_a_clear_factor() {
    // With access: stored.
    let (mut scene, _seen) = ban_scene();
    scene.region_info.estate.deny_anonymous = true;
    scene.region_info.estate.allowed = vec![STRANGER];
    let sends = run_ban(&mut scene, OWNER, &ban_delta(true, false, STRANGER));
    assert!(sends.alerts.is_empty());
    assert_eq!(scene.region_info.estate.bans.len(), 1);

    // Staff: the `IsEstateManagerOrOwner` short-circuit (388-396) answers
    // false before any deny read, owner and manager alike.
    for target in [OWNER, MANAGER] {
        let (mut scene, _seen) = ban_scene();
        scene.region_info.estate.deny_anonymous = true;
        scene.region_info.estate.deny_minors = true;
        let sends = run_ban(&mut scene, OWNER, &ban_delta(true, false, target));
        assert!(sends.alerts.is_empty());
        assert_eq!(
            scene.region_info.estate.bans.len(),
            1,
            "{target:?} is staff"
        );
    }

    // DenyMinors alone never refuses (411-417).
    let (mut scene, _seen) = ban_scene();
    scene.region_info.estate.deny_minors = true;
    let sends = run_ban(&mut scene, OWNER, &ban_delta(true, false, STRANGER));
    assert!(sends.alerts.is_empty());
    assert_eq!(
        scene.region_info.estate.bans.len(),
        1,
        "the minors bit cannot refuse a 32-flag add"
    );

    // The config factor clears the getter (155-159): stored bit, ignored
    // factor.
    let (mut scene, _seen) = ban_scene();
    scene.region_info.estate.deny_anonymous = true;
    scene.region_info.estate.do_deny_anonymous = false;
    let sends = run_ban(&mut scene, OWNER, &ban_delta(true, false, STRANGER));
    assert!(sends.alerts.is_empty());
    assert_eq!(
        scene.region_info.estate.bans.len(),
        1,
        "the ignored factor cannot refuse"
    );
}

/// The `needReply` bit (1024, 919): silent on both branches — the add
/// commits without answering, the remove miss alerts without answering.
#[test]
fn the_no_reply_bit_silences_the_lists_on_both_branches() {
    let (mut scene, _seen) = ban_scene();
    let mut delta = ban_delta(true, false, STRANGER);
    delta.need_reply = false;
    let sends = run_ban(&mut scene, OWNER, &delta);
    assert!(!sends.queued, "919: the bit clear answers nothing");
    assert_eq!(scene.region_info.estate.bans.len(), 1, "the commit stands");

    let mut delta = ban_delta(false, true, ADDED);
    delta.need_reply = false;
    let sends = run_ban(&mut scene, OWNER, &delta);
    assert!(!sends.queued, "the miss answers nothing");
}

/// Both ban bits in one delta (192): the add runs, then the remove finds the
/// row the add just committed — the pin's order — so the list ends empty, no
/// alert answers, the reply queues once, and the send-home leg ran on the
/// add.
#[test]
fn the_both_bits_run_add_then_remove() {
    let (mut scene, seen) = ban_scene();
    seat(&mut scene, STRANGER, false);
    let sends = run_ban(&mut scene, OWNER, &ban_delta(true, true, STRANGER));
    assert!(sends.alerts.is_empty(), "the remove found the add's row");
    assert!(scene.region_info.estate.bans.is_empty());
    assert_eq!(sends.replies.len(), 2, "one answer for the delta");
    let (_, _, counts, ids) = reply_parts(&sends.replies[1]);
    assert_eq!(counts[2], "0");
    assert!(ids.is_empty());
    assert_eq!(
        seen.lock().unwrap().as_slice(),
        &[(STRANGER, ServerTeleport::Home)]
    );
}

/// A nil target: the circuit's `UUID(string)` carries the zero id, the fold
/// stores the row (nothing refuses it with the deny bits clear), and the
/// reply's ban list drops it — `SendBannedUserList`'s zero test (6624-6631)
/// — while the allow list stays unfiltered.
#[test]
fn the_zero_id_ban_is_dropped_from_the_reply() {
    let (mut scene, _seen) = ban_scene();
    let sends = run_ban(&mut scene, OWNER, &ban_delta(true, false, Uuid::nil()));
    assert!(sends.alerts.is_empty());
    assert_eq!(scene.region_info.estate.bans.len(), 1, "the row is stored");
    let (_, _, counts, ids) = reply_parts(&sends.replies[1]);
    assert_eq!(
        counts[2], "0",
        "the zero id is dropped from the code-4 list"
    );
    assert!(ids.is_empty());
}

/// The send-home leg's three shapes (1138-1150): the root agent rides the
/// door as `ServerTeleport::Home`, the child agent is left, and an absent
/// target never reaches the door.
#[test]
fn the_send_home_sends_the_root_and_leaves_the_child() {
    let (mut scene, seen) = ban_scene();
    seat(&mut scene, STRANGER, false);
    scene.estate_ban_delta(OWNER, &ban_delta(true, false, STRANGER));
    assert_eq!(
        seen.lock().unwrap().as_slice(),
        &[(STRANGER, ServerTeleport::Home)],
        "the root agent is sent home through the door"
    );

    let (mut scene, seen) = ban_scene();
    seat(&mut scene, STRANGER, true);
    scene.estate_ban_delta(OWNER, &ban_delta(true, false, STRANGER));
    assert!(
        seen.lock().unwrap().is_empty(),
        "the child agent is left (1141)"
    );
    assert_eq!(
        scene.region_info.estate.bans.len(),
        1,
        "the ban commits for the child too"
    );

    // No presence: the leg stops before the door (covered by the add test's
    // sink reading; repeated here with the door installed and a stranger's
    // seat removed, so the reading names the absence).
    let (mut scene, seen) = ban_scene();
    scene.estate_ban_delta(OWNER, &ban_delta(true, false, ADDED));
    assert!(seen.lock().unwrap().is_empty());
}

/// Q617's manager delta carried the same two lists; the ban delta's end to
/// end: the request door answers the alerts and the flush's two lists onto
/// the requesting viewer's feed, in the pin's order, moves the live model
/// the floater reads, and carries the target's send-home through the frame's
/// own server-teleport install.
#[test]
fn the_estate_ban_delta_answers_the_feed_and_sends_the_root_home() {
    let frame = TerrainFrame::start_region(
        None,
        Some(crate::parcels::test_parcel_cover(Uuid::from_u128(1), 0)),
    )
    .unwrap();
    let requester = Uuid::from_u128(7);
    let target = Uuid::from_u128(9);
    let (_, feed, _) = attach(&frame, requester);
    login(&frame, target, pose_at([128.0, 128.0, 25.0]));
    // The target is the root the send-home leg reads. `post_login` is the stage
    // before `CompleteMovement` (`SceneHelpers.cs` 546-560), where the
    // constructor's `IsChildAgent` at `ScenePresence.cs` 1185 still stands and
    // `MakeRootAgent` has not cleared it at 1484, so the flag has to be written
    // and drained before the delta runs.
    frame.set_child(target, false).unwrap();
    wait_frames(&frame, 1);
    feed.take_avatar_packets(usize::MAX);
    let model = crate::region_info::RegionInfoModel {
        estate: EstateInfo {
            estate_id: 120,
            owner: OWNER,
            managers: vec![MANAGER],
            ..Default::default()
        },
        ..Default::default()
    };
    frame
        .set_region_info_model(model)
        .unwrap()
        .blocking_wait()
        .unwrap();
    let seen = Arc::new(std::sync::Mutex::new(Vec::<(Uuid, ServerTeleport)>::new()));
    let recording = Arc::clone(&seen);
    frame
        .set_server_teleport_sender(Arc::new(move |agent, spec| {
            recording
                .lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner())
                .push((agent, spec));
            true
        }))
        .unwrap()
        .blocking_wait()
        .unwrap();

    let before = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_secs();
    frame
        .estate_access_delta(
            requester,
            crate::estate::EstateDeltaSend {
                fan_out: None,
                groups: None,
                alert: None,
                access: None,
                managers: None,
                bans: Some(EstateBansDelta {
                    invoice: INVOICE,
                    target,
                    add: true,
                    remove: false,
                    target_is_admin: false,
                    need_reply: true,
                }),
            },
        )
        .unwrap()
        .blocking_wait()
        .unwrap();
    let after = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_secs();

    let queued = feed.take_avatar_packets(usize::MAX);
    let alerts: Vec<&str> = queued
        .iter()
        .filter_map(|packet| match packet {
            AvatarPacket::Alert(text) => Some(text.as_str()),
            _ => None,
        })
        .collect();
    assert!(alerts.is_empty(), "a new add answers no alert");
    let lists: Vec<&ferroan_protocol::msgs::EstateOwnerMessage> = queued
        .iter()
        .filter_map(|packet| match packet {
            AvatarPacket::EstateAccessList(packet) => Some(&**packet),
            _ => None,
        })
        .collect();
    assert_eq!(lists.len(), 2, "the allow list then the ban list");
    let (_, code, _, _) = reply_parts(lists[0]);
    assert_eq!(code, "1");
    let (_, code, counts, ids) = reply_parts(lists[1]);
    assert_eq!(code, "4");
    assert_eq!(counts[2], "1");
    assert_eq!(ids, vec![target.as_bytes().to_vec()]);
    for packet in lists.iter().copied() {
        assert_eq!(packet.agent_data.agent_id, requester);
        assert_eq!(packet.method_data.invoice, INVOICE);
    }

    // The live model carries the row, stamped between the two readings.
    let (model, _) = frame.region_info_state().unwrap().blocking_wait().unwrap();
    let bans = &model.estate.bans;
    assert_eq!(bans.len(), 1);
    assert_eq!(bans[0].banned, target);
    assert_eq!(bans[0].banner, requester);
    assert!(
        (before as i64..=after as i64 + 1).contains(&(bans[0].time as i64)),
        "the stamp is the frame's wall reading, {}/{before}/{after}",
        bans[0].time
    );

    // The frame's own door carried the target home.
    assert_eq!(
        seen.lock().unwrap().as_slice(),
        &[(target, ServerTeleport::Home)]
    );
}

/// The four send groups' order on one feed (Q618): the request arm carries a
/// ban delta's ban alerts, the owner-only gate's alert, the flush's
/// allow-and-ban replies and the manager list, and the pin's order is every
/// inline alert first — the ban branch's (1071, 1078, 1152, 1195) and the
/// owner-only gate's (1208), both raised while the request is still being
/// processed — and the flush's two sends after it, the allow-and-ban lists
/// (877–884) then the manager list (886–889), the flush running only in the
/// `req == null` arm the worker reaches when its queue drains (861–866, the
/// loop's exit at 905).
///
/// The recording cannot witness that. `fixtures/estate-delta`'s `bans` rows
/// carry `alerts=[…]` and `lists=[…]` as two separate sequences, so a frame
/// that reordered the arm's four blocks would still match every row, and the
/// scene tests above drive `estate_ban_delta` itself rather than the arm.
/// These four deltas are the shapes the pin produces with more than one group
/// populated, and each is a row the fixture records at bits 320 with the same
/// actor and target its case runs: `bans enforce manager-ban-and-manager-add`,
/// the owner-only refusal beside a committed ban; `bans bypass
/// manager-ban-and-manager-add`, the administrator refusal beside a manager
/// list; `bans enforce ban-and-manager-duplicate`, the duplicate alert beside
/// a manager reply; and `bans enforce manager-ban-and-manager-duplicate`, the
/// duplicate beside the owner-only refusal — the only ban row whose recorded
/// `alerts=[…]` sequence pairs a ban-branch alert with the gate's, in the
/// pin's order. Each case reads the whole feed as one
/// sequence and the lists' ids with it, so an adjacent swap of the arm's
/// blocks turns it red; and each mirrored row's own alert text, alert order
/// and manager-list presence is asserted before the cases run, so a case
/// cannot drift from the row it mirrors.
///
/// The gate never hands the arm an `alert` beside a `managers` reply: the
/// owner-only refusal (1206–1210) `continue`s before the manager add runs,
/// and the cap's alert (1219) commits nothing, so the two are `None` each
/// time the other is `Some`. No reachable delta therefore distinguishes the
/// manager group's place relative to the owner-only alert's, and no case here
/// claims to.
#[test]
fn the_ban_delta_sends_the_four_groups_in_the_pin_order() {
    let frame = TerrainFrame::start_region(
        None,
        Some(crate::parcels::test_parcel_cover(Uuid::from_u128(1), 0)),
    )
    .unwrap();
    let requester = Uuid::from_u128(7);
    let (_, feed, _) = attach(&frame, requester);
    // The arrival's own packets are not what these cases read.
    feed.take_avatar_packets(usize::MAX);

    // The owner-only gate's alert (1208), the ban branch's administrator
    // refusal (1071) and its duplicate (1152), the texts the cases answer
    // with. The region's gate carries the first as a private constant
    // (`ferroan-region/src/staff.rs` 99), so the literals are tied to the
    // recording rather than to it: each row a case mirrors records the alert
    // it answers with and whether a manager list rode — the gate's refusal at
    // 1206–1210 continues before the manager add runs.
    const PERMISSIONS: &str = "Method EstateAccess Failed, you don't have permissions";
    let cases = include_str!("../../../../../fixtures/estate-delta/cases.txt");
    let recorded = |row: &str| -> String {
        let prefix = format!("bans {row} ");
        cases
            .lines()
            .find(|line| line.starts_with(prefix.as_str()))
            .unwrap_or_else(|| panic!("the fixture records no {row} row"))
            .to_owned()
    };
    let enforce_row = recorded("enforce manager-ban-and-manager-add");
    let bypass_row = recorded("bypass manager-ban-and-manager-add");
    assert!(
        enforce_row.contains(PERMISSIONS),
        "case A answers the alert `bans enforce manager-ban-and-manager-add` recorded"
    );
    assert!(
        !enforce_row.contains("code=8"),
        "case A's row answers no manager list, the gate having refused the add"
    );
    assert!(
        bypass_row.contains(BAN_ADMIN_ALERT),
        "case B answers the alert `bans bypass manager-ban-and-manager-add` recorded"
    );
    assert!(
        bypass_row.contains("code=8"),
        "case B's row answers the manager list the gate committed"
    );
    let owner_dup_row = recorded("enforce ban-and-manager-duplicate");
    let manager_dup_row = recorded("enforce manager-ban-and-manager-duplicate");
    assert!(
        owner_dup_row.contains(BAN_ALREADY_ALERT),
        "case C answers the alert `bans enforce ban-and-manager-duplicate` recorded"
    );
    assert!(
        owner_dup_row.contains("code=8"),
        "case C's row answers the manager list the gate committed"
    );
    assert!(
        manager_dup_row.contains(BAN_ALREADY_ALERT) && manager_dup_row.contains(PERMISSIONS),
        "case D answers the alerts `bans enforce manager-ban-and-manager-duplicate` recorded"
    );
    assert!(
        !manager_dup_row.contains("code=8"),
        "case D's row answers no manager list, the gate having refused the add"
    );
    // The pair's recorded order: the ban branch's duplicate before the
    // gate's refusal, the order case D's feed assertion reads back.
    let duplicate_at = manager_dup_row
        .find(BAN_ALREADY_ALERT)
        .expect("the row asserted above carries the duplicate alert");
    let gate_at = manager_dup_row
        .find(PERMISSIONS)
        .expect("the row asserted above carries the gate's alert");
    assert!(
        duplicate_at < gate_at,
        "the row records the ban branch's alert before the owner-only gate's"
    );

    // The model one case seeds: the estate the fixture's ban rows seed — the
    // owner, the one manager — and the ban list the case's duplicate or its
    // absence reads. Re-installed between cases, because case A's add commits
    // a row the next case's duplicate would then read.
    let reset = |bans: &[Uuid]| {
        frame
            .set_region_info_model(crate::region_info::RegionInfoModel {
                estate: EstateInfo {
                    estate_id: 120,
                    owner: OWNER,
                    managers: vec![MANAGER],
                    bans: seeded_bans(bans),
                    ..Default::default()
                },
                ..Default::default()
            })
            .unwrap()
            .blocking_wait()
            .unwrap();
    };

    // One delta through the request door, and the requesting viewer's feed
    // read back as one sequence: every alert and every `setaccess` list in
    // the order the frame sent them, the list carrying its codex code, with
    // the ids its blocks carry collected beside it. The frame's own periodic
    // sends share the feed, so only the two variants this delta answers are
    // read.
    let run = |send: crate::estate::EstateDeltaSend| -> (Vec<String>, Vec<Vec<Vec<u8>>>) {
        frame
            .estate_access_delta(requester, send)
            .unwrap()
            .blocking_wait()
            .unwrap();
        let queued = feed.take_avatar_packets(usize::MAX);
        let lists: Vec<&ferroan_protocol::msgs::EstateOwnerMessage> = queued
            .iter()
            .filter_map(|packet| match packet {
                AvatarPacket::EstateAccessList(packet) => Some(&**packet),
                _ => None,
            })
            .collect();
        let order: Vec<String> = queued
            .iter()
            .filter_map(|packet| match packet {
                AvatarPacket::Alert(text) => Some(format!("alert:{}", text)),
                AvatarPacket::EstateAccessList(packet) => {
                    let (_, code, _, _) = reply_parts(packet);
                    Some(format!("list:{}", code))
                }
                _ => None,
            })
            .collect();
        let ids: Vec<Vec<Vec<u8>>> = lists.iter().map(|packet| reply_parts(packet).3).collect();
        (order, ids)
    };

    // A. The owner-only refusal beside a committed ban — the pin's
    //    `bans enforce manager-ban-and-manager-add` (bits 320, the manager
    //    actor, `seed_bans=none`): the ban commits and queues the flush's two
    //    lists, the gate then refuses the manager add, and no code-8 entry
    //    rides. The alert precedes both lists.
    reset(&[]);
    let (order, ids) = run(crate::estate::EstateDeltaSend {
        fan_out: None,
        groups: None,
        alert: Some(PERMISSIONS.to_owned()),
        access: None,
        managers: None,
        bans: Some(EstateBansDelta {
            invoice: INVOICE,
            target: ADDED,
            add: true,
            remove: false,
            target_is_admin: false,
            need_reply: true,
        }),
    });
    assert_eq!(
        order,
        vec![
            format!("alert:{}", PERMISSIONS),
            "list:1".to_owned(),
            "list:4".to_owned(),
        ],
        "the owner-only alert precedes the flush's two lists"
    );
    assert_eq!(
        ids,
        vec![vec![], vec![ADDED.as_bytes().to_vec()]],
        "the allow list then the ban list the add committed"
    );

    // B. The administrator refusal beside a manager reply — the pin's
    //    `bans bypass manager-ban-and-manager-add` (bits 320, the manager
    //    actor, the target read answering true in the handler-less worlds):
    //    the ban add is refused and queues nothing (1155–1156 sits inside the
    //    not-admin, not-full `else`), the manager add commits, and the
    //    code-8 entry is the only list the feed carries.
    reset(&[]);
    let (order, ids) = run(crate::estate::EstateDeltaSend {
        fan_out: None,
        groups: None,
        alert: None,
        access: None,
        managers: Some(crate::estate::EstateManagersReply {
            invoice: INVOICE,
            managers: vec![MANAGER, ADDED],
        }),
        bans: Some(EstateBansDelta {
            invoice: INVOICE,
            target: ADDED,
            add: true,
            remove: false,
            target_is_admin: true,
            need_reply: true,
        }),
    });
    assert_eq!(
        order,
        vec![format!("alert:{}", BAN_ADMIN_ALERT), "list:8".to_owned()],
        "the ban branch's refusal alert precedes the manager list"
    );
    assert_eq!(
        ids,
        vec![vec![MANAGER.as_bytes().to_vec(), ADDED.as_bytes().to_vec()]],
        "the one list is the manager reply, and the refused add queues none"
    );

    // C. The duplicate beside a manager reply — the pin's
    //    `bans enforce ban-and-manager-duplicate` (bits 64|256 with the owner
    //    actor and a target already on the list): the duplicate alerts (1152)
    //    and still queues the reply (1155–1156 sits outside the duplicate
    //    test), the gate passes for the owner, and the manager add's code-8
    //    entry follows both. The recorded row carries the alert and the three
    //    lists; the alerts-before-lists order is the flush's own — the worker
    //    raises every alert while it processes the request and sends the
    //    lists when the queue drains (866, 905) — which the recording's two
    //    separate sequences cannot interleave.
    reset(&[STRANGER]);
    let (order, ids) = run(crate::estate::EstateDeltaSend {
        fan_out: None,
        groups: None,
        alert: None,
        access: None,
        managers: Some(crate::estate::EstateManagersReply {
            invoice: INVOICE,
            managers: vec![MANAGER, STRANGER],
        }),
        bans: Some(EstateBansDelta {
            invoice: INVOICE,
            target: STRANGER,
            add: true,
            remove: false,
            target_is_admin: false,
            need_reply: true,
        }),
    });
    assert_eq!(
        order,
        vec![
            format!("alert:{}", BAN_ALREADY_ALERT),
            "list:1".to_owned(),
            "list:4".to_owned(),
            "list:8".to_owned(),
        ],
        "the ban alert, then the flush's two lists, then the manager list"
    );
    assert_eq!(
        ids,
        vec![
            vec![],
            vec![STRANGER.as_bytes().to_vec()],
            vec![MANAGER.as_bytes().to_vec(), STRANGER.as_bytes().to_vec()],
        ],
        "the duplicate adds no row, so the ban list is the seeded one"
    );

    // D. The duplicate beside the owner-only refusal — the pin's
    //    `bans enforce manager-ban-and-manager-duplicate` (bits 64|256 with
    //    the manager actor and a target already on the list): the ban branch
    //    alerts the duplicate and queues its two lists, then the gate refuses
    //    the manager add (1208) and never reaches the manager commit. The two
    //    inline alerts go in the pin's order, ban branch first — the
    //    recorded row's own `alerts=[…]` sequence carries that order, and the
    //    tie above reads it back.
    reset(&[STRANGER]);
    let (order, ids) = run(crate::estate::EstateDeltaSend {
        fan_out: None,
        groups: None,
        alert: Some(PERMISSIONS.to_owned()),
        access: None,
        managers: None,
        bans: Some(EstateBansDelta {
            invoice: INVOICE,
            target: STRANGER,
            add: true,
            remove: false,
            target_is_admin: false,
            need_reply: true,
        }),
    });
    assert_eq!(
        order,
        vec![
            format!("alert:{}", BAN_ALREADY_ALERT),
            format!("alert:{}", PERMISSIONS),
            "list:1".to_owned(),
            "list:4".to_owned(),
        ],
        "the ban branch's alert precedes the owner-only alert, both precede the lists"
    );
    assert_eq!(
        ids,
        vec![vec![], vec![STRANGER.as_bytes().to_vec()]],
        "the refused manager add answers no code-8 entry"
    );
}

/// The pin's recorded ban rows replay through the frame half (Q618): every
/// `bans` row of [fixtures/estate-delta](../../../../../fixtures/estate-delta/README.md)
/// re-seeds the live model the way the row's seed fields name, runs the
/// delta the gate routes — the administrator flag from the recorded alert,
/// the only read the permissions side holds, and the bits' add/remove/
/// needReply — and compares the commits, the alerts and the two lists
/// against the recording. The gate's own routing, the god world's target
/// read and the owner-only interaction replay through `StaffGate` in the
/// region's test; the packet shapes replay against the pin's methods in
/// the estate's test. The store rows are what the P2.0e4.w4 swap arrives
/// against — the frame writes none, and the recorded `stored=` field is
/// the live lists this test already compares.
#[test]
fn the_recorded_ban_rows_replay_through_the_frame() {
    assert_eq!(
        include_str!("../../../../../fixtures/estate-delta/revision.txt").trim(),
        "7dbaf74dd6d4c520d31875b7e37a31fade29323a"
    );
    let text = include_str!("../../../../../fixtures/estate-delta/cases.txt");

    fn id(text: &str) -> Uuid {
        Uuid::parse_str(text).unwrap()
    }
    /// One recorded ban entry: `<banned>by<banner>@<host>/<mask>`, the pin's
    /// host columns asserted, or the base/count form the seeded 500-row
    /// list records (banner the owner, as the seed carries).
    fn ban_field(field: &str, line: &str) -> Vec<(Uuid, Option<Uuid>)> {
        if field.is_empty() {
            return Vec::new();
        }
        if let Some(rest) = field.strip_prefix("base=") {
            let (base, count) = rest
                .split_once(",count=")
                .unwrap_or_else(|| panic!("{line}: the base form"));
            let base =
                u128::from_str_radix(base, 16).unwrap_or_else(|error| panic!("{line}: {error}"));
            let count: usize = count
                .parse()
                .unwrap_or_else(|error| panic!("{line}: {error}"));
            return (0..count)
                .map(|index| (Uuid::from_u128(base + index as u128), None))
                .collect();
        }
        field
            .split(',')
            .map(|entry| {
                let (banned, rest) = entry.split_at(36);
                let rest = rest
                    .strip_prefix("by")
                    .unwrap_or_else(|| panic!("{line}: the entry carries no banner"));
                let (banner, hosts) = rest.split_at(36);
                assert!(
                    hosts.starts_with("@0.0.0.0/0.0.0.0"),
                    "{line}: the pin's host columns stay 0.0.0.0"
                );
                (id(banned), Some(id(banner)))
            })
            .collect()
    }
    /// The frame's reply packet: the estate id and code as text, the ids as
    /// the raw bytes the id blocks carry.
    fn packet_parts(
        packet: &ferroan_protocol::msgs::EstateOwnerMessage,
    ) -> (u32, i32, Vec<Vec<u8>>) {
        let text = |index: usize| -> String {
            let bytes = &packet.param_list[index].parameter;
            let end = bytes
                .iter()
                .rposition(|byte| *byte != 0)
                .map_or(0, |pos| pos + 1);
            String::from_utf8(bytes[..end].to_vec()).unwrap()
        };
        assert_eq!(packet.method_data.method, b"setaccess\0");
        (
            text(0).parse().unwrap(),
            text(1).parse().unwrap(),
            packet.param_list[6..]
                .iter()
                .map(|block| block.parameter.clone())
                .collect(),
        )
    }

    let owner = id("00000000-0000-0000-0000-00000000002a");
    let manager = id("00000000-0000-0000-0000-00000000002b");
    let stranger = id("00000000-0000-0000-0000-00000000002c");
    let added = id("00000000-0000-0000-0000-00000000002d");
    let invoice = id("00000000-0000-0000-0000-000000000077");
    let ban_alerts = [
        BAN_ADMIN_ALERT,
        BAN_FULL_ALERT,
        BAN_ALREADY_ALERT,
        BAN_NOT_LIST_ALERT,
    ];

    let mut replayed = 0;
    let mut skipped_gate = 0;
    for line in text.lines() {
        let Some(rest) = line.strip_prefix("bans ") else {
            continue;
        };
        let (head, result) = rest
            .split_once(" -> ")
            .unwrap_or_else(|| panic!("{line} carries no result"));
        let fields: Vec<&str> = head.split(' ').collect();
        assert_eq!(fields.len(), 9, "{line}");
        let named = |prefix: &str| -> &str {
            fields
                .iter()
                .copied()
                .find_map(|field| field.strip_prefix(prefix))
                .unwrap_or_else(|| panic!("{line} names no {prefix}"))
        };
        let bits: i32 = named("bits=").parse().unwrap();
        let actor = match named("actor=") {
            "owner" => owner,
            "manager" => manager,
            "stranger" => stranger,
            other => panic!("{line}: the row names no actor {other}"),
        };
        let target = match named("user=") {
            "stranger" => stranger,
            "added" => added,
            "manager" => manager,
            "zero" => Uuid::nil(),
            "target-a" => id("00000000-0000-0000-0000-000000000030"),
            "target-b" => id("00000000-0000-0000-0000-000000000031"),
            "target-c" => id("00000000-0000-0000-0000-000000000032"),
            "target-d" => id("00000000-0000-0000-0000-000000000033"),
            other => panic!("{line}: the row names no target {other}"),
        };
        let seed_bans: Vec<Uuid> = match named("seed_bans=") {
            "none" => Vec::new(),
            "stranger" => vec![stranger],
            "500" => (0..500)
                .map(|index| Uuid::from_u128(0x300 + index as u128))
                .collect(),
            other => panic!("{line}: the row names no ban seed {other}"),
        };
        let seed_access: Vec<Uuid> = match named("seed_access=") {
            "none" => Vec::new(),
            "stranger" => vec![stranger],
            other => panic!("{line}: the row names no access seed {other}"),
        };
        let deny_anonymous = named("deny_anonymous=") == "true";
        let deny_minors = named("deny_minors=") == "true";

        if result == "gate=false" {
            // The outer gate refused: the handler never ran, the frame is
            // never asked, and the row carries no fields at all. The
            // gate-side test asserts the drop.
            skipped_gate += 1;
            continue;
        }

        // The result's two unbracketed fields, read after the `stored=[…]`
        // bracket they follow: `bans=` up to ` users=`, and `users=` up to
        // the presence rows' ` teleport-home=` or the line's end.
        let after_stored = &result[result.find("stored=[").unwrap_or_else(|| panic!("{line}"))..];
        let stored_end = after_stored
            .find(']')
            .unwrap_or_else(|| panic!("{line}: the stored bracket never closes"));
        let tail = &after_stored[stored_end + 1..];
        let bans_field = |stop: &str| -> String {
            let start = tail
                .find("bans=")
                .unwrap_or_else(|| panic!("{line}: the result carries no bans field"))
                + "bans=".len();
            let end = tail[start..]
                .find(stop)
                .map_or(tail.len(), |pos| start + pos);
            tail[start..end].to_owned()
        };
        let bans_recorded = ban_field(&bans_field(" users="), line);
        let users_start = tail
            .find(" users=")
            .unwrap_or_else(|| panic!("{line}: the result carries no users field"))
            + " users=".len();
        let users_end = tail[users_start..]
            .find(" teleport-home=")
            .map_or(tail.len(), |pos| users_start + pos);
        let users_field = &tail[users_start..users_end];
        let users: Vec<Uuid> = if users_field.is_empty() {
            Vec::new()
        } else {
            users_field.split(',').map(id).collect()
        };

        // The alerts the frame half owns: the four ban-branch sentences in
        // the pin's order. The permissions alert the owner-only gate raises
        // is the gate's, and the gate-side test compares it.
        let alerts: Vec<String> = {
            let start =
                result.find("alerts=[").unwrap_or_else(|| panic!("{line}")) + "alerts=[".len();
            let end = start + result[start..].find(']').unwrap();
            let body = &result[start..end];
            if body.is_empty() {
                Vec::new()
            } else {
                body.split('|').map(str::to_owned).collect()
            }
        };
        let expected_alerts: Vec<String> = alerts
            .iter()
            .filter(|text| ban_alerts.contains(&text.as_str()))
            .cloned()
            .collect();

        // The scene the row seeded, and the delta the gate routes: the
        // administrator flag is the pin's recorded answer for the target,
        // the bits carry add, remove and needReply.
        let mut scene = object_scene(
            Vec::new(),
            crate::culling::settings(false, false, 5000.0, 32.0),
        );
        scene.region_info = crate::region_info::RegionInfoModel {
            estate: EstateInfo {
                // The oracle scene's live estate id: the flush records it
                // as `estate=0` on every list entry.
                estate_id: 0,
                owner,
                managers: vec![manager],
                allowed: seed_access.clone(),
                bans: seeded_bans(&seed_bans),
                deny_anonymous,
                deny_minors,
                ..Default::default()
            },
            ..Default::default()
        };
        let sends = run_ban(
            &mut scene,
            actor,
            &EstateBansDelta {
                invoice,
                target,
                add: bits & 64 != 0,
                remove: bits & 128 != 0,
                target_is_admin: alerts.iter().any(|text| text == BAN_ADMIN_ALERT),
                need_reply: bits & 1024 == 0,
            },
        );

        // The alerts, in the pin's order.
        assert_eq!(sends.alerts, expected_alerts, "{line}: the alerts");

        // The committed list: every recorded row, its banner, and the host
        // columns the entry form asserts. The base/count form's rows are
        // the seed's, whose banner the seed carries.
        let committed = &scene.region_info.estate.bans;
        assert_eq!(
            committed.len(),
            bans_recorded.len(),
            "{line}: the commit's length"
        );
        for (row, (banned, banner)) in committed.iter().zip(&bans_recorded) {
            assert_eq!(row.banned, *banned, "{line}: the row's id");
            assert_eq!(
                row.banner,
                banner.unwrap_or(owner),
                "{line}: the row's banner"
            );
        }
        // The access list the row left: the `users=` field, and with it
        // the allow entry the add took off (1134).
        assert_eq!(
            scene.region_info.estate.allowed, users,
            "{line}: the allow list"
        );

        // The reply: the flush's allow and ban entries in order, the ban
        // entry through `SendBannedUserList`'s zero-id drop (6624-6631),
        // the manager entry (code 8) the gate's payload carries and the ban
        // delta never answers.
        let lists: Vec<String> = {
            let start =
                result.find("lists=[").unwrap_or_else(|| panic!("{line}")) + "lists=[".len();
            let end = start + result[start..].find(']').unwrap();
            let body = &result[start..end];
            if body.is_empty() {
                Vec::new()
            } else {
                body.split('|').map(str::to_owned).collect()
            }
        };
        let mut expected: Vec<(i32, u32, Vec<Vec<u8>>)> = Vec::new();
        for entry in &lists {
            let (head, estate_part) = entry
                .split_once(" estate=")
                .unwrap_or_else(|| panic!("{line}: the entry carries no estate"));
            let estate: u32 = estate_part
                .parse()
                .unwrap_or_else(|error| panic!("{line}: {error}"));
            let invoice_part = head
                .strip_prefix("invoice=")
                .and_then(|rest| rest.split(' ').next())
                .unwrap_or_else(|| panic!("{line}: the entry names no invoice"));
            assert_eq!(
                invoice_part,
                invoice.to_string(),
                "{line}: the echoed invoice"
            );
            if let Some((_, rest)) = head.split_once(" code=") {
                let (code_text, ids_text) =
                    rest.split_once(" ids=").unwrap_or_else(|| panic!("{line}"));
                let code: i32 = code_text.parse().unwrap();
                if code == 8 {
                    continue;
                }
                let ids: Vec<Vec<u8>> = if ids_text.is_empty() {
                    Vec::new()
                } else {
                    ids_text
                        .split(',')
                        .map(|text| id(text).as_bytes().to_vec())
                        .collect()
                };
                expected.push((code, estate, ids));
            } else {
                let (_, bans_part) = head
                    .split_once(" bans=")
                    .unwrap_or_else(|| panic!("{line}: the entry is neither list"));
                let ids: Vec<Vec<u8>> = ban_field(bans_part, line)
                    .into_iter()
                    .map(|(banned, _)| banned)
                    .filter(|banned| !banned.is_nil())
                    .map(|banned| banned.as_bytes().to_vec())
                    .collect();
                expected.push((4, estate, ids));
            }
        }
        assert_eq!(
            sends.replies.len(),
            expected.len(),
            "{line}: the reply count"
        );
        for (packet, (code, estate, ids)) in sends.replies.iter().zip(&expected) {
            let (packet_estate, packet_code, packet_ids) = packet_parts(packet);
            assert_eq!(packet.agent_data.agent_id, actor, "{line}: the requester");
            assert_eq!(packet.method_data.invoice, invoice, "{line}: the invoice");
            assert_eq!(packet_estate, *estate, "{line}: the estate");
            assert_eq!(packet_code, *code, "{line}: the code");
            assert_eq!(packet_ids, *ids, "{line}: the ids");
        }
        replayed += 1;
    }
    // The fixture's ban rows: twenty-one cases in three worlds, the god
    // world's two and the presence rows' four; one row the outer gate
    // dropped before the handler ran.
    assert_eq!(replayed + skipped_gate, 69, "the fixture's ban rows");
    assert_eq!(skipped_gate, 1, "the enforce stranger row the gate drops");
    assert_eq!(replayed, 68, "the rows the frame replays");
}
