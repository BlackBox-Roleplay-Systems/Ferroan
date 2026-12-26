// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

//! Q620's estate allowed-groups delta against the live estate model
//! (`EstateManagementModule.cs` 1015-1045 and 1047-1064 at Pin10
//! 7dbaf74dd6d4c520d31875b7e37a31fade29323a): the commit, the cap's alert and
//! its refusal readout, `AddEstateGroup`'s zero and duplicate skips,
//! `RemoveEstateGroup`'s silent miss, the remove side's lack of a cap, both bits
//! in one delta, and the code-2 list the flush sends last — which goes out
//! whatever bit 1024 holds, the row's own closing case.
//!
//! The reply's packet shape is not rebuilt here: the `estate-list` rows of
//! `fixtures/estate-delta` pin `SendEstateList`'s packets on the pin's own
//! method and Q618's `the_estate_list_packets_match_the_recorded_reply` replays
//! them. What these tests read is which ids reach which packet, and that the
//! code-2 list is the flush's third `SendEstateList` (891-895) and not part of
//! the allow-and-ban pair (877-884).
//!
//! The cap is 63 (`Constants.cs` 102) and `SendEstateList`'s batch is 63 too
//! (6509-6513), so the group reply is one packet at every list this branch can
//! leave — the splits the `estate-list` rows record are the manager code's and
//! are not reachable here.
//!
//! The cap's readout is a process-global counter and cargo runs one binary's
//! tests in parallel, so five of the fourteen take `crate::parcels::limits_lock()`
//! — the two that read the counter's delta, for their whole bodies, and the three
//! that can move it: the no-reply test's refusal leg, the refused-add test's, and
//! the recording replay, whose six full-list rows (`owner-adds-full` and
//! `owner-adds-full-no-reply` in three worlds) refuse six times. Without the lock
//! a delta read by one of the first two moves underneath it, which is how the
//! replay's six refusals first showed up as `after == before + 2`.
//!
//! The last test replays all sixty-nine recorded `group` rows through the same
//! two branches and the same flush the frame's arm runs, which is what ties the
//! hand-written cases above to the recording. What the gate answers — who may
//! change the estate at all — is `ferroan-region`'s: the same rows replay
//! through `StaffGate`'s own replay in `ferroan-region/src/staff.rs` beside the
//! manager, gate, ban and allow rows, and the two `group bypass nil-actor-*`
//! rows are the divergence [docs/found/Q620.md](../../../../../docs/found/Q620.md)
//! records.

use super::*;
use crate::estate::{
    ESTATE_GROUP_LIMIT, EstateBansDelta, EstateDeltaSend, EstateGroupsDelta, GROUP_FULL_ALERT,
};
use crate::region_info::EstateInfo;

/// The fixture's roles, the ids `fixtures/estate-delta` names, so a reader
/// carries one set of words between the recording and these tests.
const OWNER: Uuid = Uuid::from_u128(0x2a);
const MANAGER: Uuid = Uuid::from_u128(0x2b);
const STRANGER: Uuid = Uuid::from_u128(0x2c);
const ADDED: Uuid = Uuid::from_u128(0x2d);
const INVOICE: Uuid = Uuid::from_u128(0x77);

/// The group bits (Q620), the ban bits (Q618) and the no-reply bit the fixture's
/// case table carries beside them.
const GROUP_ADD: i32 = 16;
const GROUP_REMOVE: i32 = 32;
const BAN_ADD: i32 = 64;
const BAN_REMOVE: i32 = 128;
const NO_REPLY: i32 = 1024;

/// The owner-only gate's refusal (`EstateManagementModule.cs` 1208), which the
/// region's gate builds and `ferroan-region/src/staff.rs` replays. The frame
/// never raises it; it is named here only so the replay can tell the gate's
/// sentence apart from the two branches' and reject a third.
const OWNER_GATE_ALERT: &str = "Method EstateAccess Failed, you don't have permissions";

/// The oracle's group seed word: `SeededGroupId(index)` parses
/// `00000000-0000-0000-0000-<0600 + index>`, the same run `AccessListText`
/// collapses to `base=000000000600,count=<n>` in the recorded rows.
fn seeded_group(index: usize) -> Uuid {
    Uuid::from_u128(0x600 + index as u128)
}

/// The live estate model installed the way the region's startup installs it, and
/// nothing else. The branch reads no wall clock and no permission, so unlike the
/// ban branch it needs no seam and, unlike the allow branch, no ban rows.
fn group_scene() -> Scene {
    let mut scene = object_scene(
        Vec::new(),
        crate::culling::settings(false, false, 5000.0, 32.0),
    );
    scene.region_info = crate::region_info::RegionInfoModel {
        estate: EstateInfo {
            // The oracle scene's live estate id: the flush records it as
            // `estate=0` on every list entry, and these tests read no estate
            // field, so the number stays the recording's.
            estate_id: 0,
            owner: OWNER,
            managers: vec![MANAGER],
            ..Default::default()
        },
        ..Default::default()
    };
    scene
}

/// One group delta the gate would have routed: the two flags and the target.
/// There is no reply flag to set — 1043 and 1063 write `sendGroups` whatever bit
/// 1024 holds — which is the payload's own shape and not an omission.
fn group_delta(add: bool, remove: bool, target: Uuid) -> EstateGroupsDelta {
    EstateGroupsDelta {
        invoice: INVOICE,
        target,
        add,
        remove,
    }
}

/// One `setaccess` list packet: the estate id and the codex code, and the id
/// blocks as the raw bytes they carry. Read the way Q618's `packet_parts` reads
/// them and for the same reason — the packet shape is pinned by the recording
/// and not rebuilt here.
fn packet_parts(packet: &ferroan_protocol::msgs::EstateOwnerMessage) -> (u32, i32, Vec<Vec<u8>>) {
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
        text(0).parse().unwrap(),
        text(1).parse().unwrap(),
        packet.param_list[6..]
            .iter()
            .map(|block| block.parameter.clone())
            .collect(),
    )
}

/// What one group delta answered: the branch's alerts, the flag the pin's
/// `sendGroups` entry sets, and the flush's replies.
struct GroupRun {
    alerts: Vec<String>,
    queued: bool,
    replies: Vec<ferroan_protocol::msgs::EstateOwnerMessage>,
}

/// The flush's group leg alone (891-895): `SendEstateList` at
/// `Constants.EstateAccessCodex.AllowedGroups` with `es.EstateGroups` as it
/// stands after the branches ran.
fn flush_groups(
    scene: &Scene,
    agent: Uuid,
    invoice: Uuid,
) -> Vec<ferroan_protocol::msgs::EstateOwnerMessage> {
    let estate = &scene.region_info.estate;
    crate::estate::estate_list_packets(
        agent,
        invoice,
        estate.estate_id,
        crate::estate::ESTATE_CODE_GROUPS,
        &estate.groups,
    )
}

/// The flush's allow-and-ban pair (877-884) built off the live model, the way
/// Q619's replay reads it: the group row carrying a ban bit answers both.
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

/// The frame's arm, narrowed to the legs the group rows ask for: the group
/// branch (1015, 1047), then the ban branch the one case carrying bits 80 needs
/// (1067), then the flush's two independent dictionaries — the pair when the ban
/// branch queued (877-884) and the group list when the group branch queued
/// (891-895). The arm's other two legs are not run here. The allow branch is
/// Q619's and no group row carries bit 4 or 8. The manager list is Q617's and
/// is the gate's payload rather than this branch's: the five rows that record a
/// code-8 entry carry it in the recording, every delta built for this helper
/// answers `managers: None`, and the replay skips those five as the note on
/// `the_recorded_group_rows_replay_through_the_frame` below records.
fn run_group_replay(scene: &mut Scene, agent: Uuid, send: &EstateDeltaSend) -> GroupRun {
    // `queued` cannot be true without a payload and every payload carries the
    // request's one invoice, as the frame's arm reads it (9757).
    let invoice = send.invoice().unwrap_or_else(Uuid::nil);
    let mut alerts = Vec::new();
    let mut pair_queued = false;
    let mut groups_queued = false;
    if let Some(groups) = &send.groups {
        let sends = scene.estate_group_delta(groups);
        alerts.extend(sends.alerts);
        groups_queued |= sends.queued;
    }
    if let Some(bans) = &send.bans {
        let sends = scene.estate_ban_delta(agent, bans);
        alerts.extend(sends.alerts);
        pair_queued |= sends.queued;
    }
    let mut replies = Vec::new();
    if pair_queued {
        replies.extend(flush_pair(scene, agent, invoice));
    }
    if groups_queued {
        replies.extend(flush_groups(scene, agent, invoice));
    }
    GroupRun {
        alerts,
        queued: pair_queued || groups_queued,
        replies,
    }
}

fn run_group(scene: &mut Scene, agent: Uuid, delta: &EstateGroupsDelta) -> GroupRun {
    let sends = scene.estate_group_delta(delta);
    let replies = if sends.queued {
        flush_groups(scene, agent, delta.invoice)
    } else {
        Vec::new()
    };
    GroupRun {
        alerts: sends.alerts,
        queued: sends.queued,
        replies,
    }
}

/// `ESTATE_GROUP_LIMIT` ids from the oracle's group seed word, the cap's own
/// count: the shape the cap rows need and the uniform run the fixture's
/// `base=`/`count=` form names.
fn full_groups() -> Vec<Uuid> {
    (0..ESTATE_GROUP_LIMIT).map(seeded_group).collect()
}

/// The add (1040): the entry on the live list, no alert, the code-2 list queued
/// and carrying it, and nothing else on the feed — the group reply is its own
/// `sendGroups` entry (848), not a third list inside the pair.
#[test]
fn the_group_add_commits_the_entry_and_answers_the_code_two_list() {
    let mut scene = group_scene();
    let sends = run_group(&mut scene, OWNER, &group_delta(true, false, STRANGER));
    assert!(sends.alerts.is_empty(), "a new add answers no alert");
    assert_eq!(
        scene.region_info.estate.groups,
        vec![STRANGER],
        "`AddEstateGroup` (343-350) at 1040"
    );
    assert!(sends.queued, "1043: the code-2 list queues");
    assert_eq!(sends.replies.len(), 1, "one `SendEstateList`, not the pair");
    let (estate, code, ids) = packet_parts(&sends.replies[0]);
    assert_eq!(estate, 0, "the oracle scene's live estate id");
    assert_eq!(code, 2, "the allowed-groups codex code (`Constants.cs` 94)");
    assert_eq!(ids, vec![STRANGER.as_bytes().to_vec()]);
}

/// The duplicate (`AddEstateGroup`'s `!Contains` test, 348-349): nothing added,
/// and still no alert and still a queued reply — the pin's `changed` (1041) and
/// the dictionary entry (1043) sit outside the method's both tests. This path
/// carries no "already on the list" sentence, which is the ban branch's
/// (1084-1092) and not this one's.
#[test]
fn the_duplicate_add_commits_nothing_but_still_answers() {
    let mut scene = group_scene();
    scene.region_info.estate.groups = vec![STRANGER];
    let sends = run_group(&mut scene, OWNER, &group_delta(true, false, STRANGER));
    assert!(
        sends.alerts.is_empty(),
        "the group path raises no duplicate alert"
    );
    assert_eq!(
        scene.region_info.estate.groups,
        vec![STRANGER],
        "one, not two"
    );
    assert!(sends.queued, "1041 and 1043 sit outside the method's tests");
    let (_, _, ids) = packet_parts(&sends.replies[0]);
    assert_eq!(ids, vec![STRANGER.as_bytes().to_vec()]);
}

/// The zero id (`AddEstateGroup`'s first test, 344-346): the entry returns
/// before the cap and the duplicate are read, silently, and the reply still
/// queues. The list the entry left is the one the code-2 list carries — the
/// allowed-groups list is unfiltered, unlike the ban list's zero-id drop
/// (6624-6631).
#[test]
fn the_zero_id_add_is_skipped_and_still_answers() {
    let mut scene = group_scene();
    scene.region_info.estate.groups = vec![ADDED];
    let sends = run_group(&mut scene, OWNER, &group_delta(true, false, Uuid::nil()));
    assert!(sends.alerts.is_empty());
    assert_eq!(
        scene.region_info.estate.groups,
        vec![ADDED],
        "the nil id is not stored"
    );
    assert!(sends.queued);
    let (_, _, ids) = packet_parts(&sends.replies[0]);
    assert_eq!(ids, vec![ADDED.as_bytes().to_vec()]);
}

/// The cap's side that refuses: `EstateGroupsCount() >= 63` (1017) read against
/// `Constants.EstateAccessLimits.AllowedGroups` (`Constants.cs` 102, a literal
/// and not `MaxEstateAccessIds`). At 63 the add alerts `Estate Allowed groups
/// list is full` (1022), commits nothing and queues nothing, because the `else`
/// at 1025-1044 holds the whole of the branch's work and 1043 inside it. One
/// alert per delta, where the pin's batch alerts once per run (`sentGroupsFull`,
/// 854) — the divergence docs/found/Q620.md records for this cap as Q617.md,
/// Q618.md and Q619.md record it for the three beside it.
#[test]
fn the_cap_alerts_at_the_sixty_third_and_answers_nothing() {
    // Held for the whole test — the module note above, and Q619's cap test
    // holds it for the same reason.
    let _limits = crate::parcels::limits_lock();
    let mut scene = group_scene();
    scene.region_info.estate.groups = full_groups();
    let before = crate::parcels::limit_hits(ferroan_diag::ESTATE_MAX_GROUPS, "refuse");
    let sends = run_group(&mut scene, OWNER, &group_delta(true, false, ADDED));
    let after = crate::parcels::limit_hits(ferroan_diag::ESTATE_MAX_GROUPS, "refuse");
    assert_eq!(sends.alerts, vec![GROUP_FULL_ALERT], "1022's text");
    assert_eq!(
        scene.region_info.estate.groups.len(),
        ESTATE_GROUP_LIMIT,
        "the refusal commits nothing"
    );
    assert!(!sends.queued, "1043 sits inside the cap's `else`");
    assert!(sends.replies.is_empty(), "no list without the entry");
    assert_eq!(
        after,
        before + 1,
        "the cap refusal reports estate.max-groups once"
    );
}

/// The boundary: 62 ids leave one slot, so the add commits the 63rd and the
/// reply carries all 63 in **one** packet — the cap and `SendEstateList`'s batch
/// (6509-6513) are the same number, so no list this branch can leave splits.
#[test]
fn the_boundary_add_commits_the_sixty_third_in_one_packet() {
    let _limits = crate::parcels::limits_lock();
    let mut scene = group_scene();
    scene.region_info.estate.groups = full_groups().get(..62).unwrap().to_vec();
    let before = crate::parcels::limit_hits(ferroan_diag::ESTATE_MAX_GROUPS, "refuse");
    let sends = run_group(&mut scene, OWNER, &group_delta(true, false, ADDED));
    let after = crate::parcels::limit_hits(ferroan_diag::ESTATE_MAX_GROUPS, "refuse");
    assert!(sends.alerts.is_empty(), "62 is under the cap");
    assert_eq!(
        after, before,
        "the committing add reports nothing under estate.max-groups"
    );
    assert_eq!(
        scene.region_info.estate.groups.len(),
        ESTATE_GROUP_LIMIT,
        "the 63rd entry"
    );
    assert!(sends.queued);
    assert_eq!(sends.replies.len(), 1, "63 ids fit one packet");
    let (_, code, ids) = packet_parts(&sends.replies[0]);
    assert_eq!(code, 2);
    assert_eq!(ids.len(), ESTATE_GROUP_LIMIT);
    assert_eq!(
        ids[ESTATE_GROUP_LIMIT - 1],
        ADDED.as_bytes(),
        "the committed entry is the last"
    );
}

/// The remove (1060): `RemoveEstateGroup` (`EstateSettings.cs` 352-355) takes
/// the entry, then the same two lines the add's `else` holds — `changed` (1061)
/// and the queued reply (1063).
#[test]
fn the_group_remove_takes_the_entry_and_answers() {
    let mut scene = group_scene();
    scene.region_info.estate.groups = vec![STRANGER, ADDED];
    let sends = run_group(&mut scene, OWNER, &group_delta(false, true, STRANGER));
    assert!(sends.alerts.is_empty());
    assert_eq!(
        scene.region_info.estate.groups,
        vec![ADDED],
        "`List.Remove` takes the one occurrence"
    );
    assert!(sends.queued, "1063");
    let (estate, code, ids) = packet_parts(&sends.replies[0]);
    assert_eq!(estate, 0);
    assert_eq!(code, 2);
    assert_eq!(ids, vec![ADDED.as_bytes().to_vec()]);
}

/// The remove's miss (1060 on a list without the target): `List.Remove` answers
/// false and nothing reads it, so the branch runs to 1061 and 1063 either way —
/// a reply carrying the list unchanged. The fixture's `owner-removes-absent` and
/// `owner-removes-nil` rows record it.
#[test]
fn the_remove_miss_is_silent_and_still_answers() {
    let mut scene = group_scene();
    scene.region_info.estate.groups = vec![ADDED];
    let sends = run_group(&mut scene, OWNER, &group_delta(false, true, STRANGER));
    assert!(sends.alerts.is_empty(), "the miss raises nothing");
    assert_eq!(scene.region_info.estate.groups, vec![ADDED]);
    assert!(sends.queued, "1063 runs whatever the remove found");
    let (_, _, ids) = packet_parts(&sends.replies[0]);
    assert_eq!(ids, vec![ADDED.as_bytes().to_vec()]);
}

/// The remove side's lack of a cap: the branch is the add's minus the cap test,
/// the alert and the target read, so a remove at 63 entries leaves 62 with no
/// alert and no refusal readout. The fixture's `owner-removes-at-cap` row
/// records it, and the `owner-adds-full` row records the add's refusal beside
/// it.
#[test]
fn the_remove_at_the_cap_has_no_cap() {
    let mut scene = group_scene();
    scene.region_info.estate.groups = full_groups();
    let sends = run_group(
        &mut scene,
        OWNER,
        &group_delta(false, true, seeded_group(0)),
    );
    assert!(sends.alerts.is_empty(), "the remove branch reads no cap");
    assert_eq!(
        scene.region_info.estate.groups.len(),
        ESTATE_GROUP_LIMIT - 1
    );
    assert!(sends.queued);
    let (_, _, ids) = packet_parts(&sends.replies[0]);
    assert_eq!(ids.len(), ESTATE_GROUP_LIMIT - 1);
}

/// **The row's own closing case.** The allow and ban branches gate their write
/// on `needReply` (990-991, 1011-1012, 1155-1156, 1198-1199); the group branches
/// do not. 1043 sits inside the cap's `else` and 1063 at the end of the remove's
/// body, and neither reads the flag, so a delta carrying bit 1024 still answers
/// with the code-2 list. [`EstateGroupsDelta`] has no field to condition it on,
/// which is the claim here: there is nothing for a reply bit to silence. The
/// three legs below are the pin's three answers for 1024 beside a group bit, and
/// the recorded `owner-adds-no-reply`, `owner-removes-no-reply` and
/// `owner-adds-full-no-reply` rows are the same three on the pin's side.
#[test]
fn the_no_reply_bit_changes_nothing_on_this_path() {
    // The add, with the reply bit clear: bits 16 | 1024 = 1040, which the
    // recorded row carries. The payload has no flag, so the branch is the one
    // 16 alone runs.
    let mut scene = group_scene();
    let send = EstateDeltaSend {
        fan_out: None,
        alert: None,
        access: None,
        groups: Some(group_delta(true, false, STRANGER)),
        bans: None,
        managers: None,
    };
    assert_eq!(
        NO_REPLY | GROUP_ADD,
        1040,
        "the bits the recorded row carries"
    );
    let sends = run_group_replay(&mut scene, OWNER, &send);
    assert!(sends.queued, "1043 reads no `needReply`");
    assert_eq!(sends.replies.len(), 1);
    let (_, code, ids) = packet_parts(&sends.replies[0]);
    assert_eq!(code, 2);
    assert_eq!(ids, vec![STRANGER.as_bytes().to_vec()]);

    // The remove, with the reply bit clear: bits 32 | 1024 = 1056.
    let mut scene = group_scene();
    scene.region_info.estate.groups = vec![STRANGER];
    let send = EstateDeltaSend {
        fan_out: None,
        alert: None,
        access: None,
        groups: Some(group_delta(false, true, STRANGER)),
        bans: None,
        managers: None,
    };
    assert_eq!(NO_REPLY | GROUP_REMOVE, 1056);
    let sends = run_group_replay(&mut scene, OWNER, &send);
    assert!(sends.queued, "1063 reads no `needReply`");
    assert_eq!(sends.replies.len(), 1);
    assert!(scene.region_info.estate.groups.is_empty());

    // And the refusal, with the reply bit clear: the cap's alert is not gated
    // either, so 1024 beside 16 still answers with the sentence and still
    // commits nothing and queues nothing. The lock is the module note's — this
    // leg is the one that reports.
    let _limits = crate::parcels::limits_lock();
    let mut scene = group_scene();
    scene.region_info.estate.groups = full_groups();
    let send = EstateDeltaSend {
        fan_out: None,
        alert: None,
        access: None,
        groups: Some(group_delta(true, false, ADDED)),
        bans: None,
        managers: None,
    };
    let sends = run_group_replay(&mut scene, OWNER, &send);
    assert_eq!(sends.alerts, vec![GROUP_FULL_ALERT]);
    assert!(!sends.queued);
    assert!(sends.replies.is_empty());
}

/// Both bits in one delta (bits 48): the pin's worker runs 1015 before 1047, so
/// one target's add and remove meet in that order and the list the reply carries
/// is the one after both. The order is the claim — run the other way round, the
/// first leg's remove misses and the add then commits, and the second leg's add
/// commits and the remove then misses, and both leave the target standing.
#[test]
fn both_group_bits_run_add_then_remove() {
    // Seeded with the target: the add's duplicate skip and then the remove's
    // hit, so the entry is gone. The other order leaves it.
    let mut scene = group_scene();
    scene.region_info.estate.groups = vec![ADDED];
    let sends = run_group(&mut scene, OWNER, &group_delta(true, true, ADDED));
    assert!(sends.alerts.is_empty());
    assert!(
        scene.region_info.estate.groups.is_empty(),
        "the remove ran after the add's duplicate skip and took the entry"
    );
    assert!(sends.queued, "one reply for the one delta");
    let (_, _, ids) = packet_parts(&sends.replies[0]);
    assert!(ids.is_empty(), "the recorded row's `ids=` is empty");

    // Not seeded: the add commits and the remove takes it back, which lands on
    // the same empty list and so witnesses the commit's own leg.
    let mut scene = group_scene();
    let sends = run_group(&mut scene, OWNER, &group_delta(true, true, ADDED));
    assert!(sends.alerts.is_empty());
    assert!(scene.region_info.estate.groups.is_empty());
    assert!(sends.queued);
}

/// A refused add beside a remove bit (bits 48 at the cap): the add's refusal
/// takes the `else` with it and the remove branch still runs, so one delta
/// answers the cap's alert **and** the code-2 list. The two branches are
/// separate `if`s in the pin's worker and only the add's half is conditional.
#[test]
fn a_refused_add_beside_a_remove_bit_still_queues_the_reply() {
    // Under the cap neither leg is refused, so the delta is the both-bits case
    // with a target the add commits and the remove then takes.
    let mut scene = group_scene();
    scene.region_info.estate.groups = vec![STRANGER];
    let sends = run_group(&mut scene, OWNER, &group_delta(true, true, ADDED));
    assert!(
        sends.alerts.is_empty(),
        "one entry is under the cap, so nothing is refused"
    );
    assert_eq!(
        scene.region_info.estate.groups,
        vec![STRANGER],
        "the add committed ADDED and the remove took it, leaving the seed"
    );
    assert!(sends.queued);
    let (_, _, ids) = packet_parts(&sends.replies[0]);
    assert_eq!(ids, vec![STRANGER.as_bytes().to_vec()]);

    // At the cap the add is refused and the remove still answers. The lock is
    // the module note's — this leg is the one that reports.
    let _limits = crate::parcels::limits_lock();
    let mut scene = group_scene();
    scene.region_info.estate.groups = full_groups();
    let sends = run_group(&mut scene, OWNER, &group_delta(true, true, seeded_group(0)));
    assert_eq!(sends.alerts, vec![GROUP_FULL_ALERT], "1022 for the add");
    assert!(sends.queued, "1063 for the remove, which ran regardless");
    assert_eq!(
        scene.region_info.estate.groups.len(),
        ESTATE_GROUP_LIMIT - 1,
        "the add committed nothing and the remove took one"
    );
    let (_, _, ids) = packet_parts(&sends.replies[0]);
    assert_eq!(ids.len(), ESTATE_GROUP_LIMIT - 1);
}

/// The frame's own door, one delta carrying the group and the ban bits (bits 80)
/// for one target: the group branch commits at 1015-1045, the ban branch stores
/// its row at 1067 onward, and the flush answers the pair (877-884) and **then**
/// the code-2 list (891-895) — three lists on the feed in that order, each built
/// off the model after both branches ran. A frame that sent the group list inside
/// its branch, or before the pair, answers the wrong order; the fixture's
/// `enforce group-and-ban-add` row records the same three sends on the pin's
/// flush. The other two worlds' copies of that row record the pair *missing*:
/// their permissions answer makes the target an administrator, the ban branch
/// refuses at 1068-1072 and never writes `sendAllowedOrBanList` (846), while the
/// group branch's `sendGroups` (848) still holds — which is the two dictionaries
/// being independent, and [`run_group_replay`] mirrors it.
#[test]
fn the_group_and_ban_delta_answers_the_pair_then_the_group_list() {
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
                estate_id: 0,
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
                alert: None,
                access: None,
                groups: Some(group_delta(true, false, STRANGER)),
                bans: Some(EstateBansDelta {
                    invoice: INVOICE,
                    target: STRANGER,
                    add: true,
                    remove: false,
                    // The enforcing world's answer for a non-administrator
                    // target: the ban branch runs past 1068 and queues the pair
                    // at 1155-1156.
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
        vec![
            "list:1".to_owned(),
            "list:4".to_owned(),
            "list:2".to_owned()
        ],
        "the pair, then the group list"
    );
    let lists = lists_of(&queued);
    let (_, _, group_ids) = packet_parts(lists[2]);
    assert_eq!(group_ids, vec![STRANGER.as_bytes().to_vec()], "the entry");
    for packet in &lists {
        assert_eq!(packet.agent_data.agent_id, requester);
        assert_eq!(packet.method_data.invoice, INVOICE);
    }
    let (model, _) = frame.region_info_state().unwrap().blocking_wait().unwrap();
    assert_eq!(model.estate.groups, vec![STRANGER], "the live model moved");
    assert_eq!(model.estate.bans.len(), 1);
}

/// The same door with a manager bit beside the group bit (bits 272), the shape
/// the fixture's `group-and-manager-add` row records: the flush answers the
/// manager list (886-889) and then the group list (891-895), so the code-2 entry
/// is last of the two the two dictionaries owe. The refusal side of the same
/// claim — the owner-only gate at 1206-1210 firing *after* the group branch
/// committed — is the fixture's `enforce manager-adds-group-and-manager` row,
/// which the replay below reads: the alert and the code-2 list together, and no
/// code-8 entry because the gate's `continue` skipped the manager branch.
#[test]
fn the_group_reply_follows_the_manager_list_through_the_request_door() {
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
                estate_id: 0,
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
                alert: None,
                access: None,
                groups: Some(group_delta(true, false, STRANGER)),
                bans: None,
                managers: Some(crate::estate::EstateManagersReply {
                    invoice: INVOICE,
                    managers: vec![MANAGER, STRANGER],
                }),
            },
        )
        .unwrap()
        .blocking_wait()
        .unwrap();

    let queued = feed.take_avatar_packets(usize::MAX);
    assert_eq!(
        feed_order(&queued),
        vec!["list:8".to_owned(), "list:2".to_owned()],
        "the manager list, then the group list"
    );
    let lists = lists_of(&queued);
    let (_, _, group_ids) = packet_parts(lists[1]);
    assert_eq!(group_ids, vec![STRANGER.as_bytes().to_vec()]);
    let (model, _) = frame.region_info_state().unwrap().blocking_wait().unwrap();
    assert_eq!(model.estate.groups, vec![STRANGER]);
}

/// One viewer feed read back as a single sequence: every alert and every
/// `setaccess` list in the order the frame sent them, each list carrying its
/// codex code. The frame's own periodic sends share the feed, so only the
/// variants a delta answers are read.
fn feed_order(queued: &[AvatarPacket]) -> Vec<String> {
    queued
        .iter()
        .filter_map(|packet| match packet {
            AvatarPacket::Alert(text) => Some(format!("alert:{}", text)),
            AvatarPacket::EstateAccessList(packet) => {
                Some(format!("list:{}", packet_parts(packet).1))
            }
            _ => None,
        })
        .collect()
}

/// The lists a frame request put on the feed, in order.
fn lists_of(queued: &[AvatarPacket]) -> Vec<&ferroan_protocol::msgs::EstateOwnerMessage> {
    queued
        .iter()
        .filter_map(|packet| match packet {
            AvatarPacket::EstateAccessList(packet) => Some(&**packet),
            _ => None,
        })
        .collect()
}

/// The `base=<12 hex>,count=<n>` form both recorded id fields collapse into
/// above four entries, and the plain comma-separated form beside it. Read the
/// way Q619's replay reads it: a 63-id group row names the run and not 63 uuids.
fn recorded_ids(field: &str, line: &str) -> Vec<Uuid> {
    if let Some(rest) = field.strip_prefix("base=") {
        let (base, count) = rest
            .split_once(",count=")
            .unwrap_or_else(|| panic!("{line}: the base form"));
        let base = u128::from_str_radix(base, 16).unwrap_or_else(|error| panic!("{line}: {error}"));
        let count: usize = count
            .parse()
            .unwrap_or_else(|error| panic!("{line}: {error}"));
        return (0..count)
            .map(|index| Uuid::from_u128(base + index as u128))
            .collect();
    }
    if field.is_empty() {
        return Vec::new();
    }
    field
        .split(',')
        .map(|text| Uuid::parse_str(text).unwrap_or_else(|error| panic!("{line}: {error}")))
        .collect()
}

/// Every recorded `group` row replayed through the frame's two branches and its
/// flush. The gate's own reading of the same rows — the outer drop, the
/// owner-only refusal and the payload the refusal carries — is
/// `ferroan-region`'s `staff.rs` replay; this one owns what the branches commit
/// and what the flush answers.
///
/// Five rows are the gate's and not the frame's: the three `enforce` rows the
/// outer gate dropped before the handler ran (`gate=false`, no fields at all),
/// and the two `bypass nil-actor-*` rows the permissions bypass answers with a
/// refusal the pin's bypass world does not raise — docs/found/Q620.md records
/// that divergence and the region's replay counts it. The sixty-four left
/// commit against a scene seeded the way the oracle seeded its world, and the
/// code-8 entries five of them record are skipped: the manager list is the
/// gate's payload and no delta built here carries one, exactly as Q618's ban
/// replay skips them.
#[test]
fn the_recorded_group_rows_replay_through_the_frame() {
    // Held for the whole test — the module note above. The six full-list rows
    // (`owner-adds-full` and `owner-adds-full-no-reply` in three worlds) each
    // refuse once, and those six are what moved a cap test's delta by two.
    let _limits = crate::parcels::limits_lock();
    assert_eq!(
        include_str!("../../../../../fixtures/estate-delta/revision.txt").trim(),
        "7dbaf74dd6d4c520d31875b7e37a31fade29323a"
    );
    let text = include_str!("../../../../../fixtures/estate-delta/cases.txt");

    fn id(text: &str) -> Uuid {
        Uuid::parse_str(text).unwrap()
    }
    /// One bracketed field of a recorded result: the entries between `[` and the
    /// field's closing `]`, or nothing when it is empty. No recorded entry
    /// carries a `]` — the five sentences the two branches raise have none, and
    /// neither does an id.
    fn bracketed(field: &str, result: &str, line: &str) -> Vec<String> {
        let open = format!("{field}=[");
        let start = result
            .find(&open)
            .unwrap_or_else(|| panic!("{line}: the result carries no {field} field"))
            + open.len();
        let end = start
            + result[start..]
                .find(']')
                .unwrap_or_else(|| panic!("{line}: the {field} bracket never closes"));
        let body = &result[start..end];
        if body.is_empty() {
            Vec::new()
        } else {
            body.split('|').map(str::to_owned).collect()
        }
    }

    let owner = id("00000000-0000-0000-0000-00000000002a");
    let manager = id("00000000-0000-0000-0000-00000000002b");
    let stranger = id("00000000-0000-0000-0000-00000000002c");
    let added = id("00000000-0000-0000-0000-00000000002d");
    let invoice = id("00000000-0000-0000-0000-000000000077");
    // The alerts the frame half owns: the group branch's one sentence and the
    // ban branch's four. The owner-only gate's is the region's — `staff.rs`
    // builds it into `EstateDeltaSend::alert` and its own replay compares it,
    // which is why the delta built here carries `alert: None` and the one row
    // recording it (`enforce manager-adds-group-and-manager`, whose manager bit
    // the gate refused at 1206–1210 after the group branch had already committed
    // and queued) is filtered out below rather than compared.
    let branch_alerts = [
        GROUP_FULL_ALERT,
        crate::estate::BAN_ADMIN_ALERT,
        crate::estate::BAN_FULL_ALERT,
        crate::estate::BAN_ALREADY_ALERT,
        crate::estate::BAN_NOT_LIST_ALERT,
    ];

    let mut replayed = 0;
    let mut skipped_gate = 0;
    let mut diverged = 0;
    for line in text.lines() {
        let Some(rest) = line.strip_prefix("group ") else {
            continue;
        };
        let (head, result) = rest
            .split_once(" -> ")
            .unwrap_or_else(|| panic!("{line} carries no result"));
        let fields: Vec<&str> = head.split(' ').collect();
        assert_eq!(
            fields.len(),
            6,
            "{line}: the world, the case name and four fields"
        );
        let world = fields[0];
        assert!(
            matches!(world, "enforce" | "bypass" | "nomodule"),
            "{line}: the permissions world"
        );
        let named = |prefix: &str| -> &str {
            fields[2..]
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
            "nil" => Uuid::nil(),
            other => panic!("{line}: the row names no actor {other}"),
        };
        let target = match named("user=") {
            "added" => added,
            "manager" => manager,
            "stranger" => stranger,
            "zero" => Uuid::nil(),
            "seeded-group-next" => seeded_group(62),
            "seeded-group-first" => seeded_group(0),
            other => panic!("{line}: the row names no target {other}"),
        };
        let seed_groups: Vec<Uuid> = match named("seed_groups=") {
            "none" => Vec::new(),
            "stranger" => vec![stranger],
            "62" => (0..62).map(seeded_group).collect(),
            "63" => (0..63).map(seeded_group).collect(),
            other => panic!("{line}: the row names no group seed {other}"),
        };

        if result.starts_with("gate=false") {
            // The outer gate refused: the handler never ran, the frame is never
            // asked, and the row carries no fields at all.
            skipped_gate += 1;
            continue;
        }
        if world == "bypass" && named("actor=") == "nil" {
            // The bypass world's permissions answer a nil actor as an
            // administrator and the handler runs, where the enforcing world's
            // outer gate drops it before the handler. The divergence
            // docs/found/Q620.md records.
            diverged += 1;
            continue;
        }

        let recorded_alerts = bracketed("alerts", result, line);
        assert!(
            recorded_alerts.iter().all(|text| {
                *text == OWNER_GATE_ALERT || branch_alerts.contains(&(*text).as_str())
            }),
            "{line}: an alert neither the gate nor the two branches raises"
        );
        let expected_alerts: Vec<String> = recorded_alerts
            .iter()
            .filter(|text| branch_alerts.contains(&(*text).as_str()))
            .cloned()
            .collect();

        // The committed list, in the `groups=` field's own form: the trailing
        // field after `stored=[…]`, which is the last `groups=` on the line and
        // not the one inside the stored bracket.
        let groups_recorded = recorded_ids(
            result
                .rsplit_once("groups=")
                .unwrap_or_else(|| panic!("{line}: the result carries no groups field"))
                .1,
            line,
        );

        // The delta the gate would have routed for these bits.
        let send = EstateDeltaSend {
            fan_out: None,
            alert: None,
            access: None,
            groups: (bits & (GROUP_ADD | GROUP_REMOVE) != 0).then_some(EstateGroupsDelta {
                invoice,
                target,
                add: bits & GROUP_ADD != 0,
                remove: bits & GROUP_REMOVE != 0,
            }),
            bans: (bits & (BAN_ADD | BAN_REMOVE) != 0).then_some(EstateBansDelta {
                invoice,
                target,
                add: bits & BAN_ADD != 0,
                remove: bits & BAN_REMOVE != 0,
                // The gate's answer for the target, which is the pin's recorded
                // one: the administrator refusal is a ban-branch sentence.
                target_is_admin: recorded_alerts
                    .iter()
                    .any(|text| text == crate::estate::BAN_ADMIN_ALERT),
                need_reply: bits & NO_REPLY == 0,
            }),
            managers: None,
        };

        let mut scene = object_scene(
            Vec::new(),
            crate::culling::settings(false, false, 5000.0, 32.0),
        );
        scene.region_info = crate::region_info::RegionInfoModel {
            estate: EstateInfo {
                estate_id: 0,
                owner,
                managers: vec![manager],
                groups: seed_groups.clone(),
                ..Default::default()
            },
            ..Default::default()
        };
        let sends = run_group_replay(&mut scene, actor, &send);

        assert_eq!(sends.alerts, expected_alerts, "{line}: the alerts");
        assert_eq!(
            scene.region_info.estate.groups, groups_recorded,
            "{line}: the committed list"
        );

        // The flush's replies: the pair the ban branch queued and then the
        // group list, the code-8 entries the gate's manager list owes skipped.
        let mut expected: Vec<(i32, u32, Vec<Vec<u8>>)> = Vec::new();
        for entry in &bracketed("lists", result, line) {
            let (entry_head, estate_part) = entry
                .split_once(" estate=")
                .unwrap_or_else(|| panic!("{line}: the entry carries no estate"));
            let estate: u32 = estate_part
                .parse()
                .unwrap_or_else(|error| panic!("{line}: {error}"));
            let invoice_part = entry_head
                .strip_prefix("invoice=")
                .and_then(|rest| rest.split(' ').next())
                .unwrap_or_else(|| panic!("{line}: the entry names no invoice"));
            assert_eq!(invoice_part, invoice.to_string(), "{line}: the invoice");
            if let Some((_, rest)) = entry_head.split_once(" code=") {
                let (code_text, ids_text) =
                    rest.split_once(" ids=").unwrap_or_else(|| panic!("{line}"));
                let code: i32 = code_text
                    .parse()
                    .unwrap_or_else(|error| panic!("{line}: {error}"));
                if code == crate::estate::ESTATE_CODE_MANAGERS {
                    continue;
                }
                let ids: Vec<Vec<u8>> = recorded_ids(ids_text, line)
                    .iter()
                    .map(|entry| entry.as_bytes().to_vec())
                    .collect();
                expected.push((code, estate, ids));
            } else {
                let (_, bans_part) = entry_head
                    .split_once(" bans=")
                    .unwrap_or_else(|| panic!("{line}: the entry is neither list"));
                let ids: Vec<Vec<u8>> = bans_part
                    .split(',')
                    .filter_map(|entry| {
                        let (banned, _) = entry.split_at(36);
                        let banned = id(banned);
                        // `SendBannedUserList`'s own zero-id drop (6624-6631),
                        // which `estate_allowed_or_ban_packets` mirrors.
                        (!banned.is_nil()).then(|| banned.as_bytes().to_vec())
                    })
                    .collect();
                expected.push((crate::estate::ESTATE_CODE_BANS, estate, ids));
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

        // The pin's `changed` entry (1041, 1061) and its `sendGroups` entry
        // (1043, 1063) are the two lines closing each branch, and the cap's
        // refusal sets neither: the stored row and the reply stand or fall
        // together. The gate-side replay holds the `stored` entry count against
        // the recorded row's own code-2 entry and reads no `groups=` field at
        // all; this side compares the committed list against the recorded
        // `groups=` field above and holds the same count against the flag the
        // branch it just ran set. docs/found/Q620.md records the count
        // agreement the two share.
        assert_eq!(
            bracketed("stored", result, line).len(),
            usize::from(sends.queued),
            "{line}: the stored row against the reply"
        );
        replayed += 1;
    }
    // The fixture's group rows: twenty-three cases in three worlds, less the
    // three the outer gate dropped and the two the bypass world diverges on.
    assert_eq!(
        replayed + skipped_gate + diverged,
        69,
        "the fixture's group rows"
    );
    assert_eq!(skipped_gate, 3, "the enforce world's three outer drops");
    assert_eq!(diverged, 2, "the bypass world's two nil-actor rows");
    assert_eq!(replayed, 64, "the rows the frame replays");
}
