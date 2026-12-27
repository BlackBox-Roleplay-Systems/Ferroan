// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

//! Q619's estate allow list delta against the live estate model
//! (`EstateManagementModule.cs` 960-993 and 995-1013 at Pin10
//! 7dbaf74dd6d4c520d31875b7e37a31fade29323a): the commit, the cap's alert and
//! its refusal readout, the ban row the add takes away, the remove's silent
//! miss, the `needReply` bit and the flush's allow-and-ban pair — tested on
//! the scene the allow branch runs against and, for the two shapes a single
//! branch cannot show, once end to end through the frame's request door.
//!
//! The reply's packet shape is not rebuilt here: the `estate-list` rows of
//! `fixtures/estate-delta` pin `SendEstateList`'s packets on the pin's own
//! method and Q618's `the_estate_list_packets_match_the_recorded_reply`
//! replays them, so these tests read which ids reach which packet and how
//! many packets a full list answers (63 ids a packet, 6509-6513).
//!
//! The cap's two sides are recorded, and the row that commits the 500th entry
//! carries bit 1024 set (`needReply` clear): a recorded full list would put
//! 500 uuids on the `lists=` line, so that row queues no pair and its
//! `users=` field collapses to the `base=`/`count=` form the fixture's header
//! names. The refusal beside it (`seed_access=500`) records the alert with
//! nothing queued. Both sides are also built by hand below, where the
//! 500-id list costs nothing and the packet count is the claim.
//!
//! What the gate answers — who may change the estate at all, and the four
//! refusals — is `ferroan-region`'s: the `access` rows replay through
//! `StaffGate`'s own replay in `ferroan-region/src/staff.rs` beside the
//! manager, gate and ban rows, and the two `access bypass nil-actor-*` rows
//! are the divergence [docs/found/Q619.md](../../../../../docs/found/Q619.md)
//! records. This file replays the other sixty-six.

use super::*;
use crate::estate::{
    ALLOW_FULL_ALERT, BAN_ADMIN_ALERT, BAN_ALREADY_ALERT, BAN_FULL_ALERT, BAN_NOT_LIST_ALERT,
    ESTATE_ACCESS_LIMIT, EstateAccessEdit, EstateAccessListDelta, EstateBansDelta, EstateDeltaSend,
    EstateFanOut, EstateGroupsDelta,
};
use crate::estate_store::EstateBan;
use crate::region_info::EstateInfo;

/// The fixture's roles, the ids `fixtures/estate-delta` names, so a reader
/// carries one set of words between the recording and these tests.
const OWNER: Uuid = Uuid::from_u128(0x2a);
const MANAGER: Uuid = Uuid::from_u128(0x2b);
const STRANGER: Uuid = Uuid::from_u128(0x2c);
const ADDED: Uuid = Uuid::from_u128(0x2d);
const INVOICE: Uuid = Uuid::from_u128(0x77);

/// The live estate id the fixture's rows record as `estate=` on every list
/// entry, and the one the scene below installs.
const ESTATE_ID: u32 = 120;

/// The scene the allow branch runs against: the live model installed the way
/// the region's startup installs it, and nothing else — the branch reads no
/// wall clock, so unlike the ban branch it needs no seam.
fn access_scene() -> Scene {
    let mut scene = object_scene(
        Vec::new(),
        crate::culling::settings(false, false, 5000.0, 32.0),
    );
    scene.region_info = crate::region_info::RegionInfoModel {
        estate: EstateInfo {
            estate_id: ESTATE_ID,
            owner: OWNER,
            managers: vec![MANAGER],
            ..Default::default()
        },
        ..Default::default()
    };
    scene
}

/// One allow delta the gate would have routed: the flags and the target the
/// delta carries, with the reply asked for. The branch reads no permission of
/// the target's, so unlike [`EstateBansDelta`] there is no gate answer to
/// carry.
fn access_delta(add: bool, remove: bool, target: Uuid) -> EstateAccessListDelta {
    EstateAccessListDelta {
        invoice: INVOICE,
        target,
        add,
        remove,
        need_reply: true,
    }
}

/// Seeded ban rows: the store's shape, banner the owner, a fixed stamp. The
/// branch reads none of them but the id, and `RemoveBan` (448-452) takes
/// every row carrying the target whatever the rest holds.
fn seeded_bans(ids: &[Uuid]) -> Vec<EstateBan> {
    ids.iter()
        .map(|id| EstateBan {
            banned: *id,
            banner: OWNER,
            time: 1000,
        })
        .collect()
}

/// `ESTATE_ACCESS_LIMIT` distinct ids, the cap's own count: the shapes the
/// full list needs, which the fixture's rows do not carry.
fn full_list() -> Vec<Uuid> {
    (0..ESTATE_ACCESS_LIMIT)
        .map(|index| Uuid::from_u128(0x20_000 + index as u128))
        .collect()
}

/// One `setaccess` list's codex code and the ids its blocks carry, read the
/// way Q618's `reply_parts` reads them and for the same reason: the packet
/// shape is pinned by the recording and not rebuilt here.
fn list_parts(packet: &ferroan_protocol::msgs::EstateOwnerMessage) -> (String, Vec<Vec<u8>>) {
    assert_eq!(packet.method_data.method, b"setaccess\0");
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
    (
        text(1),
        packet.param_list[6..]
            .iter()
            .map(|block| block.parameter.clone())
            .collect(),
    )
}

/// One allow delta run the way the frame's arm runs it: the branch, then —
/// only where the branch answered `queued` — the flush's pair built off the
/// live model (845, 877-884). The branch answers the flag and not the
/// packets, because the pin's dictionary holds one entry per client and a
/// delta can carry the ban bits beside them, so these read the pair here and
/// the frame reads it there.
struct AccessRun {
    alerts: Vec<String>,
    queued: bool,
    replies: Vec<ferroan_protocol::msgs::EstateOwnerMessage>,
}

/// The flush's allow-and-ban pair (845, 877–884) built off the live model the
/// branches left. The frame builds it once after every branch has run
/// (9667–9684) because the second branch changes the lists the pair reads, and
/// a single-branch run needs the same builder — so it is its own function
/// rather than a body of either composition below.
fn flush_pair(
    scene: &Scene,
    agent: Uuid,
    invoice: Uuid,
) -> Vec<ferroan_protocol::msgs::EstateOwnerMessage> {
    let estate = &scene.region_info.estate;
    crate::estate::estate_allowed_or_ban_packets(
        agent,
        invoice,
        estate.estate_id,
        &estate.allowed,
        &estate.bans,
    )
}

fn run_access(scene: &mut Scene, agent: Uuid, delta: &EstateAccessListDelta) -> AccessRun {
    let sends = scene.estate_access_list_delta(delta);
    let replies = if sends.queued {
        flush_pair(scene, agent, delta.invoice)
    } else {
        Vec::new()
    };
    AccessRun {
        alerts: sends.alerts,
        queued: sends.queued,
        replies,
    }
}

/// One whole delta run the way the frame's arm runs it (9645–9684): the allow
/// branch, then the ban branch where the row carries its bits, then the flush's
/// pair once off the model both left. The recorded allow rows replay through
/// this and not through the frame, the way Q618's ban replay does — a row needs
/// no viewer for it, and the two end-to-end tests below read the arm's own
/// order through the arm.
fn run_delta(scene: &mut Scene, agent: Uuid, send: &EstateDeltaSend) -> AccessRun {
    let mut alerts = Vec::new();
    let mut queued = false;
    if let Some(access) = &send.access {
        let sends = run_access(scene, agent, access);
        alerts.extend(sends.alerts);
        queued |= sends.queued;
    }
    if let Some(bans) = &send.bans {
        let sends = scene.estate_ban_delta(agent, bans);
        alerts.extend(sends.alerts);
        queued |= sends.queued;
    }
    let replies = match (queued, send.invoice()) {
        (true, Some(invoice)) => flush_pair(scene, agent, invoice),
        _ => Vec::new(),
    };
    AccessRun {
        alerts,
        queued,
        replies,
    }
}

/// The new add (986): the entry on the live list, no alert, the pair queued
/// and carrying it on the code-1 list, and the code-4 list beside it as the
/// flush always sends both (877-884).
#[test]
fn the_allow_add_commits_the_entry_and_answers_the_pair() {
    let mut scene = access_scene();
    let sends = run_access(&mut scene, OWNER, &access_delta(true, false, STRANGER));
    assert!(sends.alerts.is_empty(), "a new add answers no alert");
    assert_eq!(
        scene.region_info.estate.allowed,
        vec![STRANGER],
        "`AddEstateUser` (324-331) at 986"
    );
    assert!(sends.queued, "990-991: the flush's pair queues");
    assert_eq!(sends.replies.len(), 2, "the allow list then the ban list");
    let (code, ids) = list_parts(&sends.replies[0]);
    assert_eq!(code, "1", "the allow list's codex code");
    assert_eq!(ids, vec![STRANGER.as_bytes().to_vec()]);
    let (code, ids) = list_parts(&sends.replies[1]);
    assert_eq!(code, "4");
    assert!(ids.is_empty(), "the ban list is empty");
}

/// The duplicate (`AddEstateUser`'s second test, 328-329): nothing added and
/// nothing taken, and still no alert and still a queued reply — the pin's
/// `changed` (988) and the dictionary entry (990-991) sit outside both of the
/// method's tests. This path carries no "already on the list" sentence, which
/// is the ban branch's (1084-1092) and not this one's.
#[test]
fn the_duplicate_add_commits_nothing_but_still_answers() {
    let mut scene = access_scene();
    scene.region_info.estate.allowed = vec![STRANGER];
    let sends = run_access(&mut scene, OWNER, &access_delta(true, false, STRANGER));
    assert!(
        sends.alerts.is_empty(),
        "the allow path raises no duplicate alert"
    );
    assert_eq!(
        scene.region_info.estate.allowed,
        vec![STRANGER],
        "one entry, not two"
    );
    assert!(
        sends.queued,
        "990-991 sit outside both of the method's tests"
    );
    let (_, ids) = list_parts(&sends.replies[0]);
    assert_eq!(ids, vec![STRANGER.as_bytes().to_vec()]);
}

/// The zero id (`AddEstateUser`'s first test, 326-327): the entry returns
/// before the cap and the duplicate are read, silently, and the reply still
/// queues. The list the entry left is the one the pair carries — the allow
/// list is unfiltered, unlike the ban list's zero-id drop (6624-6631).
#[test]
fn the_zero_id_add_is_skipped_and_still_answers() {
    let mut scene = access_scene();
    scene.region_info.estate.allowed = vec![ADDED];
    let sends = run_access(&mut scene, OWNER, &access_delta(true, false, Uuid::nil()));
    assert!(sends.alerts.is_empty());
    assert_eq!(
        scene.region_info.estate.allowed,
        vec![ADDED],
        "326-327 returns, and the entry already held stays"
    );
    assert!(sends.queued);
    let (_, ids) = list_parts(&sends.replies[0]);
    assert_eq!(ids, vec![ADDED.as_bytes().to_vec()]);
}

/// The cap (962-968): `EstateUsersCount() >= 500` alerts and answers nothing
/// at all, and the boundary below it commits. The pin's batch deduplicates
/// the alert across its run through `sentAllowedFull` (852); one delta
/// answers one alert here (docs/found/Q619.md records the divergence, as
/// docs/found/Q617.md and Q618.md record the same for the two caps before
/// it). The refusal reports under `estate.max-access` — the reproduced pin
/// cap's readout (AGENTS §6) — and the committing add below the cap reports
/// nothing.
#[test]
fn the_cap_alerts_at_the_fiftieth_and_stores_nothing() {
    // Held for the whole test: `ferroan_limit_hits_total` is
    // process-global and cargo runs one binary's tests in parallel, so the
    // counts below are only this test's while the lock held is.
    let _limits = crate::parcels::limits_lock();
    let mut scene = access_scene();
    scene.region_info.estate.allowed = full_list();
    let before = crate::parcels::limit_hits(ferroan_diag::ESTATE_MAX_ACCESS, "refuse");
    let sends = run_access(&mut scene, OWNER, &access_delta(true, false, STRANGER));
    let after = crate::parcels::limit_hits(ferroan_diag::ESTATE_MAX_ACCESS, "refuse");
    assert_eq!(sends.alerts, vec![ALLOW_FULL_ALERT], "967's text");
    assert!(!sends.queued, "990-991 sit inside the not-full `else`");
    assert!(sends.replies.is_empty(), "the cap answers no reply");
    assert_eq!(
        scene.region_info.estate.allowed.len(),
        ESTATE_ACCESS_LIMIT,
        "the 970-992 `else` holds the whole of the branch's work"
    );
    assert_eq!(
        after,
        before + 1,
        "the cap refusal reports estate.max-access once"
    );

    // One below the cap: the add commits and the pair answers — as the
    // pin's batches, 63 ids a packet (6509-6513), so the 500-id allow list
    // is eight packets and the empty ban list one more beside it (881-882).
    let mut scene = access_scene();
    scene.region_info.estate.allowed = full_list()[..ESTATE_ACCESS_LIMIT - 1].to_vec();
    let before = crate::parcels::limit_hits(ferroan_diag::ESTATE_MAX_ACCESS, "refuse");
    let sends = run_access(&mut scene, OWNER, &access_delta(true, false, STRANGER));
    let after = crate::parcels::limit_hits(ferroan_diag::ESTATE_MAX_ACCESS, "refuse");
    assert!(sends.alerts.is_empty());
    assert_eq!(after, before, "the committing add reports nothing");
    assert_eq!(
        scene.region_info.estate.allowed.len(),
        ESTATE_ACCESS_LIMIT,
        "the 499th add is the 500th entry"
    );
    assert_eq!(
        sends.replies.len(),
        9,
        "the eight allow batches then the empty ban packet"
    );
    // The allow list's own last batch: 500 ids at 63 a packet is seven full
    // batches and this one, and its last id is the entry the add committed.
    let (code, ids) = list_parts(&sends.replies[7]);
    assert_eq!(code, "1", "the allow list's codex code");
    assert_eq!(ids.len(), 59, "the last batch's own count");
    assert_eq!(
        ids.last().unwrap(),
        &STRANGER.as_bytes().to_vec(),
        "the new entry is the list's last"
    );
    // The ninth packet is the ban list beside it and empty, so the pair's
    // tail is not another allow batch: the flush sends the allow list then
    // the ban list (881-882), and a reader that took the last packet for the
    // allow list's tail reads the wrong code and the wrong ids.
    let (ban_code, ban_ids) = list_parts(&sends.replies[8]);
    assert_eq!(ban_code, "4", "the ban list's codex code");
    assert!(ban_ids.is_empty(), "the ban list is empty");
}

/// The edit door's cap (Q698's fix; the divergence is
/// [D-Q698-the-remote-admin-add-carries-the-cap](../../../../../docs/decisions/D-Q698-the-remote-admin-add-carries-the-cap.md)
/// and records it): the pin's remote-admin route grows the list without
/// bound, and this port carries `AddEstateUser`'s own count (324-331) onto
/// the append — an id the full list would not take is dropped, counted in
/// nothing, and the request reports once under `estate.max-access` with the
/// observed value the count the list would have reached, where the branch
/// above alerts. The duplicate rule reads before the cap, so an id the list
/// already holds costs no cap space at the cap.
#[test]
fn the_edit_door_drops_what_the_full_list_will_not_take() {
    // Held for the whole test, as the delta cap test's is: the counter is
    // process-global and the sibling door's cap test reports the same id.
    let _limits = crate::parcels::limits_lock();
    let hits = || crate::parcels::limit_hits(ferroan_diag::ESTATE_MAX_ACCESS, "refuse");

    // One below the cap: the first of three new ids takes the list to 500,
    // the other two are dropped, and the request reports once and not per id.
    let mut scene = access_scene();
    scene.region_info.estate.allowed = full_list()[..ESTATE_ACCESS_LIMIT - 1].to_vec();
    let before = hits();
    let added = scene.estate_access_edit(&EstateAccessEdit::Add(vec![
        Uuid::from_u128(0x30),
        Uuid::from_u128(0x31),
        Uuid::from_u128(0x32),
    ]));
    let after = hits();
    assert_eq!(added, 1, "the first append is the 500th entry");
    assert_eq!(scene.region_info.estate.allowed.len(), ESTATE_ACCESS_LIMIT);
    assert!(
        scene
            .region_info
            .estate
            .allowed
            .contains(&Uuid::from_u128(0x30)),
        "the id that fit is the list's last"
    );
    assert!(
        !scene
            .region_info
            .estate
            .allowed
            .contains(&Uuid::from_u128(0x31)),
        "the id that did not fit is dropped, not queued"
    );
    assert_eq!(
        after,
        before + 1,
        "one report per request, not per dropped id"
    );

    // At the cap: the duplicate is the live list's own rule and costs no cap
    // space; the new id beside it is dropped and reported.
    let mut scene = access_scene();
    scene.region_info.estate.allowed = full_list();
    let before = hits();
    let added = scene.estate_access_edit(&EstateAccessEdit::Add(vec![
        Uuid::from_u128(0x20_000),
        Uuid::from_u128(0x30),
    ]));
    let after = hits();
    assert_eq!(added, 0);
    assert_eq!(scene.region_info.estate.allowed.len(), ESTATE_ACCESS_LIMIT);
    assert_eq!(after, before + 1);

    // At the cap with ids the list already holds: nothing is dropped and
    // nothing reports — the duplicate rule reads before the cap.
    let mut scene = access_scene();
    scene.region_info.estate.allowed = full_list();
    let before = hits();
    let added = scene.estate_access_edit(&EstateAccessEdit::Add(vec![
        Uuid::from_u128(0x20_000),
        Uuid::from_u128(0x20_001),
    ]));
    let after = hits();
    assert_eq!(added, 0);
    assert_eq!(scene.region_info.estate.allowed.len(), ESTATE_ACCESS_LIMIT);
    assert_eq!(after, before, "the duplicate rule reads before the cap");

    // Below the cap and all new: the pin's answer, and the committing add
    // reports nothing, as the branch above's committing add does not either.
    let mut scene = access_scene();
    scene.region_info.estate.allowed = full_list()[..ESTATE_ACCESS_LIMIT - 2].to_vec();
    let before = hits();
    let added = scene.estate_access_edit(&EstateAccessEdit::Add(vec![
        Uuid::from_u128(0x30),
        Uuid::from_u128(0x31),
    ]));
    let after = hits();
    assert_eq!(added, 2);
    assert_eq!(scene.region_info.estate.allowed.len(), ESTATE_ACCESS_LIMIT);
    assert_eq!(after, before, "the committing add reports nothing");
}

/// The refusal commits nothing at all: the ban row the add would have taken
/// away (987, `RemoveBan` 448-452) stays, because the whole of the branch's
/// work sits in the not-full `else` (970-992) and the cap test precedes it
/// (962).
#[test]
fn the_refused_add_takes_no_ban_row() {
    let _limits = crate::parcels::limits_lock();
    let mut scene = access_scene();
    scene.region_info.estate.allowed = full_list();
    scene.region_info.estate.bans = seeded_bans(&[STRANGER]);
    let sends = run_access(&mut scene, OWNER, &access_delta(true, false, STRANGER));
    assert_eq!(sends.alerts, vec![ALLOW_FULL_ALERT]);
    assert!(!sends.queued);
    assert_eq!(
        scene.region_info.estate.bans.len(),
        1,
        "987 never ran, so the ban row is untouched"
    );
    assert_eq!(scene.region_info.estate.allowed.len(), ESTATE_ACCESS_LIMIT);
}

/// The ban row goes with the add (987), and `RemoveBan` (448-452) iterates a
/// copy and removes **every** row carrying the id, so two rows with one id
/// both go — the shape D145's load can leave in the store, and the one
/// Q618's remove test reads from the other side.
#[test]
fn the_add_takes_every_ban_row_for_the_target() {
    let mut scene = access_scene();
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
    let sends = run_access(&mut scene, OWNER, &access_delta(true, false, STRANGER));
    assert!(
        sends.alerts.is_empty(),
        "the handler does not read what `RemoveBan` removed and raises nothing for a hit"
    );
    assert_eq!(scene.region_info.estate.allowed, vec![STRANGER]);
    assert_eq!(
        scene.region_info.estate.bans,
        vec![EstateBan {
            banned: ADDED,
            banner: OWNER,
            time: 3000,
        }],
        "every row with the id went, the other stayed as it was"
    );
    let (_, ids) = list_parts(&sends.replies[1]);
    assert_eq!(ids, vec![ADDED.as_bytes().to_vec()]);
}

/// The miss: a target that was never banned leaves the ban list untouched and
/// the add commits as usual, because the handler reads no return value and
/// sends no alert for it (987 has no `if`).
#[test]
fn the_add_on_an_unbanned_target_leaves_the_ban_list_alone() {
    let mut scene = access_scene();
    scene.region_info.estate.bans = seeded_bans(&[ADDED]);
    let sends = run_access(&mut scene, OWNER, &access_delta(true, false, STRANGER));
    assert!(sends.alerts.is_empty());
    assert_eq!(scene.region_info.estate.allowed, vec![STRANGER]);
    assert_eq!(
        scene.region_info.estate.bans.len(),
        1,
        "the list is untouched"
    );
    let (_, ids) = list_parts(&sends.replies[1]);
    assert_eq!(ids, vec![ADDED.as_bytes().to_vec()]);
}

/// The remove branch (995-1013): `RemoveEstateUser` (333-336) at 1008 takes
/// the entry, a miss is silent, and the reply queues found or not (1009,
/// 1011-1012). No cap and no alert — the branch is the add's minus both.
#[test]
fn the_allow_remove_takes_the_entry_and_a_miss_is_silent() {
    let mut scene = access_scene();
    scene.region_info.estate.allowed = vec![MANAGER, STRANGER, ADDED];
    let sends = run_access(&mut scene, OWNER, &access_delta(false, true, STRANGER));
    assert!(
        sends.alerts.is_empty(),
        "the branch has no alert of its own"
    );
    assert_eq!(
        scene.region_info.estate.allowed,
        vec![MANAGER, ADDED],
        "`List.Remove` takes the first occurrence, and the add's duplicate rule keeps at most one"
    );
    assert!(sends.queued, "1011-1012");
    let (_, ids) = list_parts(&sends.replies[0]);
    assert_eq!(
        ids,
        vec![MANAGER.as_bytes().to_vec(), ADDED.as_bytes().to_vec()]
    );

    // The miss: silent, the list untouched, and the reply still queued.
    let mut scene = access_scene();
    scene.region_info.estate.allowed = vec![MANAGER];
    let sends = run_access(&mut scene, OWNER, &access_delta(false, true, STRANGER));
    assert!(sends.alerts.is_empty());
    assert_eq!(scene.region_info.estate.allowed, vec![MANAGER]);
    assert!(sends.queued, "the reply queues found or not");
}

/// The `needReply` bit (1024, 919): silent on both branches — the add commits
/// without answering and the remove's miss removes without answering.
#[test]
fn the_no_reply_bit_silences_the_pair_on_both_branches() {
    let mut scene = access_scene();
    let mut delta = access_delta(true, false, STRANGER);
    delta.need_reply = false;
    let sends = run_access(&mut scene, OWNER, &delta);
    assert!(!sends.queued, "919: `needReply` is the bit clear");
    assert!(sends.replies.is_empty());
    assert_eq!(
        scene.region_info.estate.allowed,
        vec![STRANGER],
        "the commit stands"
    );

    let mut scene = access_scene();
    scene.region_info.estate.allowed = vec![STRANGER];
    let mut delta = access_delta(false, true, STRANGER);
    delta.need_reply = false;
    let sends = run_access(&mut scene, OWNER, &delta);
    assert!(!sends.queued);
    assert!(sends.replies.is_empty());
    assert!(
        scene.region_info.estate.allowed.is_empty(),
        "the removal stands"
    );
}

/// Both allow bits in one delta (bits 12): the pin's worker runs 960 before
/// 995, so the add's entry is the remove's and the list ends empty, no alert
/// answers and the one dictionary entry (845) queues once.
#[test]
fn the_both_allow_bits_run_add_then_remove() {
    let mut scene = access_scene();
    let sends = run_access(&mut scene, OWNER, &access_delta(true, true, STRANGER));
    assert!(sends.alerts.is_empty());
    assert!(
        scene.region_info.estate.allowed.is_empty(),
        "the add committed at 986 and the remove took it at 1008"
    );
    assert!(sends.queued, "both branches write the one entry");
    let (_, ids) = list_parts(&sends.replies[0]);
    assert!(ids.is_empty());
}

/// A refused add beside a remove bit: the cap answers its alert and queues
/// nothing, and the remove branch runs after it whatever the cap did (its
/// 1011-1012 sit outside the add's `else`), so the pair still answers — with
/// the full list the remove could not shorten, the target not being on it.
#[test]
fn a_refused_add_beside_a_remove_bit_still_queues_the_pair() {
    let _limits = crate::parcels::limits_lock();
    let mut scene = access_scene();
    scene.region_info.estate.allowed = full_list();
    let sends = run_access(&mut scene, OWNER, &access_delta(true, true, STRANGER));
    assert_eq!(sends.alerts, vec![ALLOW_FULL_ALERT]);
    assert!(sends.queued, "1011-1012 runs whatever the add's cap did");
    assert_eq!(
        sends.replies.len(),
        9,
        "the pair still answers, the list still at the cap"
    );
    assert_eq!(scene.region_info.estate.allowed.len(), ESTATE_ACCESS_LIMIT);
}

/// An allow delta alone through the request door: the frame's arm runs the
/// branch, answers no alert, and sends the flush's pair — the reshape Q619's
/// one-entry-per-client dictionary (845) forces, the pair being built once
/// after both branches rather than inside either.
#[test]
fn the_allow_delta_alone_sends_the_pair_through_the_request_door() {
    let frame = TerrainFrame::start_region(
        None,
        Some(crate::parcels::test_parcel_cover(Uuid::from_u128(1), 0)),
    )
    .unwrap();
    let requester = Uuid::from_u128(7);
    let (_, feed, _) = attach(&frame, requester);
    feed.take_avatar_packets(usize::MAX);
    frame
        .set_region_info_model(crate::region_info::RegionInfoModel {
            estate: EstateInfo {
                estate_id: ESTATE_ID,
                owner: OWNER,
                managers: vec![MANAGER],
                ..Default::default()
            },
            ..Default::default()
        })
        .unwrap()
        .blocking_wait()
        .unwrap();

    frame
        .estate_access_delta(
            requester,
            crate::estate::EstateDeltaSend {
                fan_out: None,
                groups: None,
                alert: None,
                access: Some(EstateAccessListDelta {
                    invoice: INVOICE,
                    target: STRANGER,
                    add: true,
                    remove: false,
                    need_reply: true,
                }),
                bans: None,
                managers: None,
            },
        )
        .unwrap()
        .blocking_wait()
        .unwrap();

    let queued = feed.take_avatar_packets(usize::MAX);
    let order = feed_order(&queued);
    assert_eq!(order, vec!["list:1".to_owned(), "list:4".to_owned()]);
    let lists: Vec<&ferroan_protocol::msgs::EstateOwnerMessage> = queued
        .iter()
        .filter_map(|packet| match packet {
            AvatarPacket::EstateAccessList(packet) => Some(&**packet),
            _ => None,
        })
        .collect();
    let (_, ids) = list_parts(lists[0]);
    assert_eq!(
        ids,
        vec![STRANGER.as_bytes().to_vec()],
        "the committed entry"
    );
    for packet in &lists {
        assert_eq!(packet.agent_data.agent_id, requester);
        assert_eq!(packet.method_data.invoice, INVOICE);
    }
    let (model, _) = frame.region_info_state().unwrap().blocking_wait().unwrap();
    assert_eq!(model.estate.allowed, vec![STRANGER], "the live model moved");
}

/// One delta carrying the allow and the ban bits for one target (bits 68),
/// the shape the pin's worker runs 960 before 1066: the allow entry commits
/// and takes no ban row, then the ban branch stores its row and takes the
/// allow entry off at 1134 — so the pair the flush reads (876, after both)
/// carries an empty allow list and the new ban row, and the feed carries the
/// pair **once**. A frame that built the pair inside either branch, or before
/// the other ran, answers two pairs or the wrong ids.
#[test]
fn the_allow_and_ban_delta_in_one_request_runs_in_the_pins_order() {
    let frame = TerrainFrame::start_region(
        None,
        Some(crate::parcels::test_parcel_cover(Uuid::from_u128(1), 0)),
    )
    .unwrap();
    let requester = Uuid::from_u128(7);
    let (_, feed, _) = attach(&frame, requester);
    feed.take_avatar_packets(usize::MAX);
    frame
        .set_region_info_model(crate::region_info::RegionInfoModel {
            estate: EstateInfo {
                estate_id: ESTATE_ID,
                owner: OWNER,
                managers: vec![MANAGER],
                ..Default::default()
            },
            ..Default::default()
        })
        .unwrap()
        .blocking_wait()
        .unwrap();

    frame
        .estate_access_delta(
            requester,
            crate::estate::EstateDeltaSend {
                fan_out: None,
                groups: None,
                alert: None,
                access: Some(EstateAccessListDelta {
                    invoice: INVOICE,
                    target: STRANGER,
                    add: true,
                    remove: false,
                    need_reply: true,
                }),
                bans: Some(EstateBansDelta {
                    invoice: INVOICE,
                    target: STRANGER,
                    add: true,
                    remove: false,
                    target_is_admin: false,
                    need_reply: true,
                }),
                managers: None,
            },
        )
        .unwrap()
        .blocking_wait()
        .unwrap();

    let queued = feed.take_avatar_packets(usize::MAX);
    assert_eq!(
        feed_order(&queued),
        vec!["list:1".to_owned(), "list:4".to_owned()],
        "the flush's pair once, after both branches ran"
    );
    let lists: Vec<&ferroan_protocol::msgs::EstateOwnerMessage> = queued
        .iter()
        .filter_map(|packet| match packet {
            AvatarPacket::EstateAccessList(packet) => Some(&**packet),
            _ => None,
        })
        .collect();
    let (_, allow_ids) = list_parts(lists[0]);
    assert!(
        allow_ids.is_empty(),
        "the ban branch took the allow entry off at 1134, and the flush reads the lists after both ran"
    );
    let (_, ban_ids) = list_parts(lists[1]);
    assert_eq!(ban_ids, vec![STRANGER.as_bytes().to_vec()], "the new row");

    let (model, _) = frame.region_info_state().unwrap().blocking_wait().unwrap();
    assert!(model.estate.allowed.is_empty());
    assert_eq!(model.estate.bans.len(), 1);
    assert_eq!(model.estate.bans[0].banned, STRANGER);
}

/// The host's Unix second now. The verdict's stamp is the one field no
/// recording carries — the fixture's `bans=` forms exclude it exactly because
/// no recording can pin one, as [docs/found/Q719.md] records — and the wall
/// clock cell belongs to the frame thread this side cannot reach, so a bracket
/// around the request is the whole of what is available. It witnesses that the
/// verdict carries a reading taken while it ran, and that `unix_seconds` scales
/// it to seconds: nanos would not fit an `i32` at all.
///
/// [docs/found/Q719.md]: ../../../../../docs/found/Q719.md
fn host_second() -> i32 {
    let seconds = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |elapsed| elapsed.as_secs());
    i32::try_from(seconds).unwrap_or(i32::MAX)
}

/// The verdict the arm answers (Q719), read off the reply rather than off the
/// packets and the model: the gate's facts passed through untouched, the six
/// flags reduced from the three branches' own `ran_add`/`ran_remove`, and the
/// three reads the pin takes at request time (922–923, 938, 1114) off the live
/// model after the branches ran. The two tests above drop the verdict and
/// `ferroan-region`'s fan-out tests build their own, so nothing else here
/// witnesses this construction: a frame that read one branch's flag for
/// another's, or reduced the flags before the branches ran, would leave the
/// suite green.
#[test]
fn the_frame_answers_a_verdict_carrying_the_facts_and_the_six_flags() {
    let frame = TerrainFrame::start_region(
        None,
        Some(crate::parcels::test_parcel_cover(Uuid::from_u128(1), 0)),
    )
    .unwrap();
    let requester = Uuid::from_u128(7);
    let (_, feed, _) = attach(&frame, requester);
    feed.take_avatar_packets(usize::MAX);
    frame
        .set_region_info_model(crate::region_info::RegionInfoModel {
            estate: EstateInfo {
                estate_id: ESTATE_ID,
                owner: OWNER,
                managers: vec![MANAGER],
                ..Default::default()
            },
            ..Default::default()
        })
        .unwrap()
        .blocking_wait()
        .unwrap();

    let facts = EstateFanOut {
        agent: requester,
        target: STRANGER,
        is_admin: false,
        manager_add: true,
        manager_remove: false,
    };
    let before = host_second();
    let verdict = frame
        .estate_access_delta(
            requester,
            EstateDeltaSend {
                fan_out: Some(facts.clone()),
                groups: Some(EstateGroupsDelta {
                    invoice: INVOICE,
                    target: ADDED,
                    add: true,
                    remove: true,
                }),
                alert: None,
                access: Some(access_delta(true, true, STRANGER)),
                bans: Some(EstateBansDelta {
                    invoice: INVOICE,
                    target: STRANGER,
                    add: true,
                    remove: false,
                    target_is_admin: false,
                    need_reply: true,
                }),
                managers: None,
            },
        )
        .unwrap()
        .blocking_wait()
        .unwrap();
    let after = host_second();

    assert_eq!(
        verdict.fan_out,
        Some(facts),
        "the gate's facts ride through to the worker untouched (925, 927)"
    );
    assert!(verdict.access_add, "bit 4 past no refusal (972–984)");
    assert!(verdict.access_remove, "bit 8 has no refusal (997–1006)");
    assert!(verdict.group_add, "bit 16 past the group cap (1027–1038)");
    assert!(verdict.group_remove, "bit 32 has no refusal (1049–1058)");
    assert!(
        verdict.ban_add,
        "bit 64 past the three refusals (1097–1121)"
    );
    assert!(!verdict.ban_remove, "bit 128 was not carried");
    assert_eq!(verdict.estate_id, ESTATE_ID, "923 reads this estate's id");
    assert_eq!(
        verdict.owner, OWNER,
        "938 reads the owner whose estates the walk starts from"
    );
    assert!(
        verdict.now >= before && verdict.now <= after,
        "1114's stamp is this delta's one host reading, in seconds"
    );
}

/// A refused add beside a found row, which is the pair that tells a flag read
/// off the branch apart from one read off the bit: the cap (962–970) takes the
/// allow add's loop while the allow remove's runs whatever the cap did (997–
/// 1006 sits outside its `else`), and the ban add's is taken by the duplicate
/// (1084–1092) while the ban remove's runs on the row it finds (1177, so
/// 1179–1188). The delta carries neither modifier bit, so the gate attached no
/// facts and the worker has nothing to walk.
#[test]
fn the_verdict_records_a_refused_add_and_a_found_row_apart() {
    let frame = TerrainFrame::start_region(
        None,
        Some(crate::parcels::test_parcel_cover(Uuid::from_u128(1), 0)),
    )
    .unwrap();
    let requester = Uuid::from_u128(7);
    let (_, feed, _) = attach(&frame, requester);
    feed.take_avatar_packets(usize::MAX);
    frame
        .set_region_info_model(crate::region_info::RegionInfoModel {
            estate: EstateInfo {
                estate_id: ESTATE_ID,
                owner: OWNER,
                managers: vec![MANAGER],
                allowed: full_list(),
                bans: seeded_bans(&[STRANGER]),
                ..Default::default()
            },
            ..Default::default()
        })
        .unwrap()
        .blocking_wait()
        .unwrap();

    let verdict = frame
        .estate_access_delta(
            requester,
            EstateDeltaSend {
                fan_out: None,
                groups: None,
                alert: None,
                access: Some(access_delta(true, true, STRANGER)),
                bans: Some(EstateBansDelta {
                    invoice: INVOICE,
                    target: STRANGER,
                    add: true,
                    remove: true,
                    target_is_admin: false,
                    need_reply: true,
                }),
                managers: None,
            },
        )
        .unwrap()
        .blocking_wait()
        .unwrap();

    assert!(
        !verdict.access_add,
        "the cap takes the add's loop (962–970)"
    );
    assert!(
        verdict.access_remove,
        "997–1006 sits outside the cap's `else`, so the remove's loop runs whatever it did"
    );
    assert!(
        !verdict.group_add && !verdict.group_remove,
        "the delta carries no group row"
    );
    assert!(
        !verdict.ban_add,
        "the duplicate takes the add's loop (1084–1092)"
    );
    assert!(verdict.ban_remove, "1177 found the row, so 1179–1188 runs");
    assert_eq!(
        verdict.fan_out, None,
        "neither modifier bit, so the gate attached no facts"
    );
    assert_eq!(verdict.estate_id, ESTATE_ID);
    assert_eq!(verdict.owner, OWNER);
}

/// One viewer feed read back as a single sequence: every alert and every
/// `setaccess` list in the order the frame sent them, each list carrying its
/// codex code. The frame's own periodic sends share the feed, so only the two
/// variants a delta answers are read.
fn feed_order(queued: &[AvatarPacket]) -> Vec<String> {
    queued
        .iter()
        .filter_map(|packet| match packet {
            AvatarPacket::Alert(text) => Some(format!("alert:{}", text)),
            AvatarPacket::EstateAccessList(packet) => {
                let (code, _) = list_parts(packet);
                Some(format!("list:{}", code))
            }
            _ => None,
        })
        .collect()
}
/// The `base=<12 hex>,count=<n>` form both recorded list fields collapse into
/// above four entries: the run of ids the fixture's header names, `base` being
/// the first id's low 48 bits.
fn recorded_run(rest: &str, line: &str) -> Vec<Uuid> {
    let (base, count) = rest
        .split_once(",count=")
        .unwrap_or_else(|| panic!("{line}: the base form"));
    let base = u128::from_str_radix(base, 16).unwrap_or_else(|error| panic!("{line}: {error}"));
    let count: usize = count
        .parse()
        .unwrap_or_else(|error| panic!("{line}: {error}"));
    (0..count)
        .map(|index| Uuid::from_u128(base + index as u128))
        .collect()
}

/// One recorded id-list field: the comma-separated ids, or the collapsed run.
/// The allow list collapses above four entries, so a 500-id row names the run
/// and not 500 uuids.
fn recorded_ids(field: &str, line: &str) -> Vec<Uuid> {
    if let Some(rest) = field.strip_prefix("base=") {
        return recorded_run(rest, line);
    }
    if field.is_empty() {
        return Vec::new();
    }
    field
        .split(',')
        .map(|text| Uuid::parse_str(text).unwrap_or_else(|error| panic!("{line}: {error}")))
        .collect()
}

/// One recorded ban-list field, read as the ids it names. The access rows seed
/// every ban row with the owner as its banner and add none but the owner's
/// (1129 `BanningUserID = remote_client.AgentId`, and the actor every row
/// carrying a ban bit names is the owner), so the banner is a claim here and
/// not a per-row read; the host columns are the pin's (1127–1128). The stamp
/// (1132) is the wall clock and no recording pins it, so the forms exclude it.
fn recorded_ban_ids(field: &str, line: &str) -> Vec<Uuid> {
    if let Some(rest) = field.strip_prefix("base=") {
        return recorded_run(rest, line);
    }
    if field.is_empty() {
        return Vec::new();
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
            assert_eq!(
                banner,
                OWNER.to_string(),
                "{line}: the row's banner is the owner's"
            );
            Uuid::parse_str(banned).unwrap_or_else(|error| panic!("{line}: {error}"))
        })
        .collect()
}

/// The pin's recorded allow rows replay through the frame half (Q619): every
/// `access` row of [fixtures/estate-delta](../../../../../fixtures/estate-delta/README.md)
/// re-seeds the live model the way the row's seed fields name, runs the delta
/// the gate routes — the bits' add, remove and `needReply`, and the
/// administrator flag read back from the recorded alert, the one read the
/// permissions side holds — and compares the commits, the alerts and the
/// flush's pair against the recording. The gate's own routing, the four
/// worlds' admissions and the owner-only interaction replay through `StaffGate`
/// in the region's test; the packet shapes replay against the pin's methods in
/// `estate.rs`. The store rows are what the P2.0e4.w4 swap arrives against —
/// the frame writes none, and the recorded `stored=` field is the live lists
/// this test already compares.
#[test]
fn the_recorded_access_rows_replay_through_the_frame() {
    assert_eq!(
        include_str!("../../../../../fixtures/estate-delta/revision.txt").trim(),
        "7dbaf74dd6d4c520d31875b7e37a31fade29323a"
    );
    let text = include_str!("../../../../../fixtures/estate-delta/cases.txt");

    fn id(text: &str) -> Uuid {
        Uuid::parse_str(text).unwrap_or_else(|error| panic!("the row names no id: {error}"))
    }

    let owner = id("00000000-0000-0000-0000-00000000002a");
    let manager = id("00000000-0000-0000-0000-00000000002b");
    let stranger = id("00000000-0000-0000-0000-00000000002c");
    let added = id("00000000-0000-0000-0000-00000000002d");
    let invoice = id("00000000-0000-0000-0000-000000000077");
    let grid_god = id("00000000-0000-0000-0000-000000000034");
    let seeded_next = id("00000000-0000-0000-0000-0000000005f3");
    /// The five sentences the frame's two branches raise: the allow cap's
    /// (967) and the ban branch's four (1071, 1078, 1152, 1194). The
    /// owner-only gate's is the gate's, and no access row carries a manager
    /// bit, so a recorded sentence outside this set fails the row.
    const BRANCH_ALERTS: [&str; 5] = [
        ALLOW_FULL_ALERT,
        BAN_ADMIN_ALERT,
        BAN_FULL_ALERT,
        BAN_ALREADY_ALERT,
        BAN_NOT_LIST_ALERT,
    ];

    let mut replayed = 0;
    let mut dropped = 0;
    let mut diverged = 0;
    for line in text.lines() {
        let Some(rest) = line.strip_prefix("access ") else {
            continue;
        };
        let (head, result) = rest
            .split_once(" -> ")
            .unwrap_or_else(|| panic!("{line} carries no result"));
        let fields: Vec<&str> = head.split(' ').collect();
        assert_eq!(fields.len(), 7, "{line}");
        let named = |prefix: &str| -> &str {
            fields
                .iter()
                .copied()
                .find_map(|field| field.strip_prefix(prefix))
                .unwrap_or_else(|| panic!("{line} names no {prefix}"))
        };
        let bits: i32 = named("bits=")
            .parse()
            .unwrap_or_else(|error| panic!("{line}: {error}"));
        assert_eq!(
            bits & (256 | 512),
            0,
            "{line}: the case table grew a manager bit, which this table does not carry"
        );
        let actor_name = named("actor=");
        let actor = match actor_name {
            "owner" => owner,
            "manager" => manager,
            "stranger" => stranger,
            "gridgod" => grid_god,
            "nil" => Uuid::nil(),
            other => panic!("{line}: the row names no actor {other}"),
        };
        let target = match named("user=") {
            "added" => added,
            "manager" => manager,
            "stranger" => stranger,
            "zero" => Uuid::nil(),
            "seeded-next" => seeded_next,
            other => panic!("{line}: the row names no target {other}"),
        };
        let seed_bans: Vec<Uuid> = match named("seed_bans=") {
            "none" => Vec::new(),
            "stranger" => vec![stranger],
            "stranger-twice" => vec![stranger, stranger],
            other => panic!("{line}: the row names no ban seed {other}"),
        };
        let seed_access: Vec<Uuid> = match named("seed_access=") {
            "none" => Vec::new(),
            "stranger" => vec![stranger],
            // The 0x400 run the oracle's access seed names, and the id past
            // its end, which the boundary row adds as its 500th.
            "499" => (0..499)
                .map(|index| Uuid::from_u128(0x400 + index as u128))
                .collect(),
            "500" => (0..500)
                .map(|index| Uuid::from_u128(0x400 + index as u128))
                .collect(),
            other => panic!("{line}: the row names no access seed {other}"),
        };

        if result == "gate=false" {
            // The outer gate refused: the handler never ran, the frame is
            // never asked, and the row carries no fields at all. The
            // gate-side test asserts the drop.
            dropped += 1;
            continue;
        }
        if fields[0] == "bypass" && actor_name == "nil" {
            // The divergence docs/found/Q619.md records: the pin's worker
            // recheck (927–933) refuses nil where Ferroan's bypass routes the
            // delta, so the row records a refusal the frame never saw. The
            // gate-side test asserts both halves of it.
            diverged += 1;
            continue;
        }

        // The result's bracketed fields, split on the pin's `|` separator;
        // empty brackets record the empty list.
        let bracketed = |key: &str| -> Vec<String> {
            let marker = format!("{key}=[");
            let start = result
                .find(&marker)
                .unwrap_or_else(|| panic!("{line} carries no {key}"))
                + marker.len();
            let end = start + result[start..].find(']').unwrap();
            let body = &result[start..end];
            if body.is_empty() {
                Vec::new()
            } else {
                body.split('|').map(str::to_owned).collect()
            }
        };
        let alerts_recorded = bracketed("alerts");
        assert!(
            alerts_recorded
                .iter()
                .all(|text| BRANCH_ALERTS.contains(&text.as_str())),
            "{line}: a sentence neither branch raises"
        );
        let lists_recorded = bracketed("lists");

        // The result's two unbracketed fields, read after the `stored=[…]`
        // bracket they follow: `bans=` up to ` users=`, and `users=` to the
        // line's end.
        let after_stored = &result[result.find("stored=[").unwrap_or_else(|| panic!("{line}"))..];
        let stored_end = after_stored
            .find(']')
            .unwrap_or_else(|| panic!("{line}: the stored bracket never closes"));
        let tail = &after_stored[stored_end + 1..];
        let bans_start = tail
            .find("bans=")
            .unwrap_or_else(|| panic!("{line}: the result carries no bans field"))
            + "bans=".len();
        let bans_end = tail[bans_start..]
            .find(" users=")
            .map_or(tail.len(), |pos| bans_start + pos);
        let bans_recorded = recorded_ban_ids(&tail[bans_start..bans_end], line);
        let users_start = tail
            .find(" users=")
            .unwrap_or_else(|| panic!("{line}: the result carries no users field"))
            + " users=".len();
        let users_recorded = recorded_ids(&tail[users_start..], line);

        // The scene the row seeded, and the delta the gate routes.
        let mut scene = object_scene(
            Vec::new(),
            crate::culling::settings(false, false, 5000.0, 32.0),
        );
        scene.region_info = crate::region_info::RegionInfoModel {
            estate: EstateInfo {
                // The oracle scene's live estate id: the flush records it as
                // `estate=0` on every list entry.
                estate_id: 0,
                owner,
                managers: vec![manager],
                allowed: seed_access.clone(),
                bans: seeded_bans(&seed_bans),
                ..Default::default()
            },
            ..Default::default()
        };
        let send = EstateDeltaSend {
            fan_out: None,
            groups: None,
            alert: None,
            access: (bits & (4 | 8) != 0).then_some(EstateAccessListDelta {
                invoice,
                target,
                add: bits & 4 != 0,
                remove: bits & 8 != 0,
                need_reply: bits & 1024 == 0,
            }),
            bans: (bits & (64 | 128) != 0).then_some(EstateBansDelta {
                invoice,
                target,
                add: bits & 64 != 0,
                remove: bits & 128 != 0,
                // The pin's answer for the target (1068), which the recording
                // carries as the administrator alert and the gate's flag.
                target_is_admin: alerts_recorded.iter().any(|text| text == BAN_ADMIN_ALERT),
                need_reply: bits & 1024 == 0,
            }),
            managers: None,
        };
        let sends = run_delta(&mut scene, actor, &send);

        // The alerts, in the pin's order.
        let expected_alerts: Vec<String> = alerts_recorded
            .iter()
            .filter(|text| BRANCH_ALERTS.contains(&text.as_str()))
            .cloned()
            .collect();
        assert_eq!(sends.alerts, expected_alerts, "{line}: the alerts");

        // The committed lists: the allow list the row left, and the ban rows
        // with the banner the seed and the add both carry.
        assert_eq!(
            scene.region_info.estate.allowed, users_recorded,
            "{line}: the allow list"
        );
        let committed = &scene.region_info.estate.bans;
        assert_eq!(
            committed.iter().map(|row| row.banned).collect::<Vec<_>>(),
            bans_recorded,
            "{line}: the ban list"
        );
        for row in committed {
            assert_eq!(row.banner, owner, "{line}: the row's banner");
        }

        // The reply: the flush's pair in the recording's order, the ban entry
        // through `SendBannedUserList`'s zero-id drop (6624–6631).
        let mut expected: Vec<(i32, Vec<Vec<u8>>)> = Vec::new();
        for entry in &lists_recorded {
            let (entry_head, estate_part) = entry
                .split_once(" estate=")
                .unwrap_or_else(|| panic!("{line}: the entry carries no estate"));
            assert_eq!(estate_part, "0", "{line}: the oracle scene's estate id");
            if let Some((_, rest)) = entry_head.split_once(" code=") {
                let (code_text, ids_text) =
                    rest.split_once(" ids=").unwrap_or_else(|| panic!("{line}"));
                let code: i32 = code_text
                    .parse()
                    .unwrap_or_else(|error| panic!("{line}: {error}"));
                let ids = recorded_ids(ids_text, line)
                    .into_iter()
                    .map(|entry| entry.as_bytes().to_vec())
                    .collect();
                expected.push((code, ids));
            } else {
                let (_, bans_part) = entry_head
                    .split_once(" bans=")
                    .unwrap_or_else(|| panic!("{line}: the entry is neither list"));
                let ids = recorded_ban_ids(bans_part, line)
                    .into_iter()
                    .filter(|banned| !banned.is_nil())
                    .map(|banned| banned.as_bytes().to_vec())
                    .collect();
                expected.push((4, ids));
            }
        }
        assert_eq!(
            sends.replies.len(),
            expected.len(),
            "{line}: the reply count"
        );
        for (packet, (code, ids)) in sends.replies.iter().zip(&expected) {
            let (packet_code, packet_ids) = list_parts(packet);
            let packet_code: i32 = packet_code
                .parse()
                .unwrap_or_else(|error| panic!("{line}: {error}"));
            assert_eq!(packet.agent_data.agent_id, actor, "{line}: the requester");
            assert_eq!(
                packet.method_data.invoice, invoice,
                "{line}: the echoed invoice"
            );
            assert_eq!(packet_code, *code, "{line}: the code");
            assert_eq!(packet_ids, *ids, "{line}: the ids");
        }
        replayed += 1;
    }
    // The fixture's allow rows: twenty-two cases in the three permission
    // worlds and the grid-god world's six (Q619); four the outer gate dropped
    // before the handler ran and two the bypass-nil divergence keeps on the
    // gate side.
    assert_eq!(
        replayed + dropped + diverged,
        72,
        "the fixture's access rows"
    );
    assert_eq!(dropped, 4, "the rows the outer gate drops");
    assert_eq!(diverged, 2, "the bypass-nil rows the gate keeps");
    assert_eq!(replayed, 66, "the rows the frame replays");
}
