// Copyright (c) Contributors, http://opensimulator.org/
// See CONTRIBUTORS.TXT for a full list of copyright holders.
//
// Redistribution and use in source and binary forms, with or without
// modification, are permitted provided that the following conditions are met:
//     * Redistributions of source code must retain the above copyright
//       notice, this list of conditions and the following disclaimer.
//     * Redistributions in binary form must reproduce the above copyright
//       notice, this list of conditions and the following disclaimer in the
//       documentation and/or other materials provided with the distribution.
//     * Neither the name of the OpenSimulator Project nor the
//       names of its contributors may be used to endorse or promote products
//       derived from this software without specific prior written permission.
//
// THIS SOFTWARE IS PROVIDED BY THE DEVELOPERS ``AS IS'' AND ANY
// EXPRESS OR IMPLIED WARRANTIES, INCLUDING, BUT NOT LIMITED TO, THE IMPLIED
// WARRANTIES OF MERCHANTABILITY AND FITNESS FOR A PARTICULAR PURPOSE ARE
// DISCLAIMED. IN NO EVENT SHALL THE CONTRIBUTORS BE LIABLE FOR ANY
// DIRECT, INDIRECT, INCIDENTAL, SPECIAL, EXEMPLARY, OR CONSEQUENTIAL DAMAGES
// (INCLUDING, BUT NOT LIMITED TO, PROCUREMENT OF SUBSTITUTE GOODS OR SERVICES;
// LOSS OF USE, DATA, OR PROFITS; OR BUSINESS INTERRUPTION) HOWEVER CAUSED AND
// ON ANY THEORY OF LIABILITY, WHETHER IN CONTRACT, STRICT LIABILITY, OR TORT
// (INCLUDING NEGLIGENCE OR OTHERWISE) ARISING IN ANY WAY OUT OF THE USE OF THIS
// SOFTWARE, EVEN IF ADVISED OF THE POSSIBILITY OF SUCH DAMAGE.
//
// Ported to Rust for Ferroan from
//   Source/OpenSim.Region.CoreModules/World/Estate/EstateManagementModule.cs
//     (HandleEstateAccessDeltaRequest 812-837, ExecDeltaRequests' owner walk
//       935-956 and its eight fan-out loops: allow 972-984 and 997-1006,
//       group 1027-1038 and 1049-1058, ban 1097-1121 and 1179-1188, manager
//       1224-1235 and 1246-1256)
//   Source/OpenSim.Framework/EstateSettings.cs
//     (AddEstateUser 324-331, RemoveEstateUser 333-336, AddEstateGroup
//       343-350, RemoveEstateGroup 352-355, AddEstateManager 362-369,
//       RemoveEstateManager 371-374, IsEstateManagerOrOwner 376-379,
//       IsEstateOwner 381-384, IsBanned 399-428, AddBan 435-441, RemoveBan
//       448-452, HasAccess 455-461, DenyAnonymous 155-160)
//   Source/OpenSim.Framework/Constants.cs (EstateAccessLimits 99-107)
//   Source/OpenSim.Data.SQLite/SQLiteEstateData.cs (GetEstatesByOwner
//     460-482)
//   Source/OpenSim.Data.MySQL/MySQLEstateData.cs (GetEstatesByOwner 494-521)
//   Source/OpenSim.Data.PGSQL/PGSQLEstateData.cs (GetEstatesByOwner 520-543)
//   OpenSim-NGC/OpenSim-Tranquillity @
//     7dbaf74dd6d4c520d31875b7e37a31fade29323a
// Ferroan changes: Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

//! The estate fan-out worker (Q719): one committed estate access delta,
//! walked over the owner's other estates.
//!
//! The pin runs this walk inline on its delta worker.
//! `HandleEstateAccessDeltaRequest` (`EstateManagementModule.cs` 812-837)
//! admits each (260) delta to an unbounded `BlockingCollection` (810) and
//! `ExecDeltaRequests` runs on the thread pool (834). A delta carrying either
//! do-other-estates bit (920) walks `GetEstatesByOwner` (939), skips this
//! estate's own id (942-943), loads each other estate's settings (945-949),
//! drops the ones the agent may not change (951-952), and then each arm's
//! loop applies that arm's ops to the loaded objects and marks
//! `changed[...]` (982, 1004, 1036, 1056, 1119, 1186, 1233, 1254). The idle
//! flush (866-907) stores every changed estate with `StoreEstateSettings`
//! (871), and the reply the flush queues goes out after it.
//!
//! Ferroan cannot run the walk on the frame thread: every estate the owner
//! holds is a store round trip, and the frame must answer the viewer. So the
//! region's gate hands the frame's pending verdict to a queue of
//! [`FANOUT_QUEUE`] jobs ([`admit_fanout`]), one long-lived task drains it
//! ([`spawn_fanout_worker`]), waits for the frame's commit of the delta's own
//! estate, and then runs the pin's walk against the estate store: the owner's
//! ids ([`estates_by_owner`]), each other estate's stored row
//! ([`load_estate_by_id`]), the pin's per-arm filters, caps and list ops
//! ([`apply_fanout`]), and one [`write_estate`] per touched estate. The
//! store reads and the write stay under the estate store's own bounds —
//! `estate.list-rows` and `estate.text-bytes` — and the queue depth is the
//! one bound this path adds, reported under `estate.fanout-jobs`.
//!
//! Where this walk diverges from the pin, on purpose (docs/found/Q719.md
//! records each): a missing settings row logs and skips where the pin's load
//! answers null and 951 would throw on the dereference; a failed estate's
//! write logs and the walk continues where the pin's flush has no per-estate
//! isolation; the owner's ids are read fresh per delta where the pin keeps one
//! `changed` dictionary across a batch and a five-minute connector cache; one
//! stamp per delta rides the verdict where the pin reads the clock per row
//! (1114); the pin's PostgreSQL walk never runs (TB260: the parameter cannot
//! be bound, so 939 throws there) while this one binds the UUID natively and
//! changes the estates; and `TriggerEstateInfoChange` is not ported because
//! the frame's estate model has no subscribers yet.
//!
//! This estate's own store write is not here: the frame commits the live
//! model and the stored row for the region's own estate is the store-swap
//! row's work (P5.16e), while the walk writes only the owner's others.

use ferroan_db::Pool;
use ferroan_diag::{ESTATE_FANOUT_JOBS, ESTATE_MAX_EXPERIENCES, Kind, refuse};
use ferroan_scene::{
    ESTATE_ACCESS_LIMIT, ESTATE_BAN_LIMIT, ESTATE_EXPERIENCE_LIMIT, ESTATE_GROUP_LIMIT, EstateBan,
    EstateDeltaVerdict, EstateExperienceVerdict, EstateFanOut, MAX_ESTATE_MANAGERS, Pending,
    StoredEstate, estates_by_owner, load_estate_by_id, write_estate,
};
use tokio::sync::mpsc;
use uuid::Uuid;

/// The fan-out queue's depth, the one `region.info-writes` gives the sibling
/// estate writes: one long-lived worker, one bounded inbox, and a refusal
/// with the readout when the inbox is full. The pin's `BlockingCollection`
/// (810) is unbounded; this is Ferroan's own bound, reported under
/// `estate.fanout-jobs`.
pub const FANOUT_QUEUE: usize = 16;

/// One queued fan-out: the frame's pending verdict for one committed delta.
/// The worker waits for the verdict instead of receiving it up front because
/// the frame commits the delta's own estate and answers the viewer first;
/// the walk must not touch another estate before that commit.
///
/// Two variants and not one struct with six more flags (Q720): the pin runs
/// the two deltas on two workers with two verdict shapes — `EstateDeltaVerdict`
/// for the access worker's six bits (Q617–Q620) and `EstateExperienceVerdict`
/// for the experience worker's six — and a job is one delta of one of them.
/// The queue is shared because the walk is the same walk (936–956 over
/// 1384–1405) and the bound is the same bound; only what the walk applies to
/// each estate differs, and the two applications are separate functions below.
pub enum EstateFanOutJob {
    /// The access worker's delta: allow, group, ban and manager (Q719).
    Access {
        pending: Pending<EstateDeltaVerdict>,
    },
    /// The experience worker's delta: the three Experience lists (Q720).
    Experience {
        pending: Pending<EstateExperienceVerdict>,
    },
}

/// Admit one job to the worker. A full queue drops the fan-out and reports
/// under `estate.fanout-jobs`: the delta's own estate is committed and
/// answered either way, so the drop loses only the owner's other estates, and
/// no single delta's answer shows that. The pin has neither this bound nor
/// this drop to match: its delta queue is unbounded and the worker works the
/// backlog to its end, so the refusal readout is the only new thing here.
/// A closed queue — the worker task is gone — logs and drops.
pub fn admit_fanout(sender: &mpsc::Sender<EstateFanOutJob>, job: EstateFanOutJob) {
    match sender.try_send(job) {
        Ok(()) => {}
        Err(mpsc::error::TrySendError::Full(_)) => {
            refuse(
                ESTATE_FANOUT_JOBS,
                Kind::Hard,
                FANOUT_QUEUE as u64,
                FANOUT_QUEUE as u64 + 1,
                "estate",
            );
        }
        Err(mpsc::error::TrySendError::Closed(_)) => {
            tracing::warn!(
                "ferroan-region: the estate fan-out worker is gone; the delta's other estates were not changed"
            );
        }
    }
}

/// The worker task: one long-lived drain of the fan-out inbox over the estate
/// pool, the shape the region's other workers take — no per-call task, the
/// bound the queue carries reported through the admission.
pub fn spawn_fanout_worker(
    pool: Pool,
    inbox: mpsc::Receiver<EstateFanOutJob>,
) -> tokio::task::JoinHandle<()> {
    tokio::spawn(async move {
        let mut inbox = inbox;
        while let Some(job) = inbox.recv().await {
            run_fanout_job(job, &pool).await;
        }
    })
}

/// One job: wait for the frame's verdict, then walk. A frame that stopped
/// before answering logs and moves on; the drop loses no store write, because
/// the frame never committed the delta's own estate either.
async fn run_fanout_job(job: EstateFanOutJob, pool: &Pool) {
    match job {
        EstateFanOutJob::Access { pending } => match pending.wait().await {
            Ok(verdict) => fan_out_delta(&verdict, pool).await,
            Err(error) => {
                tracing::warn!(
                    "ferroan-region: the estate delta's frame answer never arrived, so its other estates were not changed: {error}"
                );
            }
        },
        EstateFanOutJob::Experience { pending } => match pending.wait().await {
            Ok(verdict) => fan_out_experiences(&verdict, pool).await,
            Err(error) => {
                tracing::warn!(
                    "ferroan-region: the estate experience delta's frame answer never arrived, so its other estates were not changed: {error}"
                );
            }
        },
    }
}

/// The pin's walk for one delta (935-956 plus each arm's loop). The build
/// loop's eligibility filter (951-952) is applied once here, at the load; the
/// arms' own re-checks (976-977, 1001-1002, 1031-1032, 1053-1054,
/// 1101-1102, 1183-1184) read the same predicate against the same object, so
/// they are that filter a second time and carry nothing the first pass did
/// not. Each touched estate gets the flush's one `StoreEstateSettings`
/// (871), as one bounded [`write_estate`], and a failure logs while the walk
/// continues — the pin's flush has no per-estate isolation, and one estate's
/// store must not stop the owner's others.
async fn fan_out_delta(verdict: &EstateDeltaVerdict, pool: &Pool) {
    let Some(facts) = verdict.fan_out.as_ref() else {
        return;
    };
    walk_estates(facts, verdict.estate_id, verdict.owner, pool, |stored| {
        apply_fanout(stored, verdict, facts)
    })
    .await;
}

/// The pin's walk for one Experience delta (1384–1405 plus each branch's
/// loop): the same build loop over the owner's other estates, the same
/// eligibility filter at 1400, and the three Experience lists in place of the
/// access worker's four. The two workers' build loops are the same eleven
/// lines with the estate id, the owner and the filter's predicate in the same
/// places, which is why [`walk_estates`] carries both.
async fn fan_out_experiences(verdict: &EstateExperienceVerdict, pool: &Pool) {
    let Some(facts) = verdict.fan_out.as_ref() else {
        return;
    };
    walk_estates(facts, verdict.estate_id, verdict.owner, pool, |stored| {
        apply_experience_fanout(stored, verdict, facts)
    })
    .await;
}

/// The build loop both workers share (936–956 and 1384–1405): the owner's
/// estates from the store, this estate's own row skipped, each row loaded and
/// filtered, and the touched ones stored. `apply` is the delta's share —
/// [`apply_fanout`] for the access worker's six bits,
/// [`apply_experience_fanout`] for the experience worker's six — and answers
/// whether the flush would store the row.
async fn walk_estates(
    facts: &EstateFanOut,
    own: u32,
    owner: Uuid,
    pool: &Pool,
    apply: impl Fn(&mut StoredEstate) -> bool,
) {
    // 938-939, and 1387-1388 for the experience worker's: the walk is over the
    // region's estate owner, not the agent — an administrator's delta fans the
    // owner's whole set out.
    let ids = match estates_by_owner(pool, owner).await {
        Ok(ids) => ids,
        Err(error) => {
            tracing::warn!(
                "ferroan-region: estate {own}'s owner walk failed, so the delta's other estates were not changed: {error}"
            );
            return;
        }
    };
    for estate_id in ids {
        // 942-943: this estate's own row is the frame's, not the walk's.
        if estate_id == own {
            continue;
        }
        // 945-949, and the null check the pin lacks: its `LoadEstateSettings`
        // answers null for a row the owner list still names and the
        // dereference at 951 (1400 for the experience worker's) throws,
        // killing that worker's run. This logs and skips the estate; the walk
        // continues with the owner's others (docs/found/Q719.md records the
        // divergence).
        let mut stored = match load_estate_by_id(pool, estate_id).await {
            Ok(Some(stored)) => stored,
            Ok(None) => {
                tracing::warn!(
                    "ferroan-region: estate {estate_id} has no settings row, so the delta did not change it; the pin's build loop throws here (EstateManagementModule.cs 951 for the access worker, 1400 for the experience worker's)"
                );
                continue;
            }
            Err(error) => {
                tracing::warn!(
                    "ferroan-region: estate {estate_id} was not read, so the delta did not change it: {error}"
                );
                continue;
            }
        };
        if !walk_eligible(facts, &stored) {
            continue;
        }
        // The flush stores what the arm touched, even when the list op itself
        // was a no-op — `changed[...]` (982 and its siblings, 1428 and its
        // siblings) sits outside every list method's own skip.
        if apply(&mut stored)
            && let Err(error) = write_estate(pool, &stored).await
        {
            tracing::warn!(
                "ferroan-region: estate {estate_id} was changed but not stored: {error}"
            );
        }
    }
}

/// 951-952, once for the delta: the agent must be an administrator or this
/// estate's manager-or-owner (`IsEstateManagerOrOwner` 376-379 — the owner's
/// equality, or the managers list carrying the id). The arms' own re-checks
/// (976-977 and its siblings) read the same predicate against the same object,
/// so this is the filter they would each carry a second time.
fn walk_eligible(facts: &EstateFanOut, stored: &StoredEstate) -> bool {
    facts.is_admin || stored.owner == facts.agent || stored.managers.contains(&facts.agent)
}

/// One estate's share of the delta, in the pin's arm order — allow
/// (972-984, 997-1006), group (1027-1038, 1049-1058), ban (1097-1121,
/// 1179-1188), manager (1224-1235, 1246-1256) — and whether the flush would
/// store it. `touched` is the pin's `changed[...]` (982, 1004, 1036, 1056,
/// 1119, 1186, 1233, 1254): set whenever the arm's loop reached the ops for
/// this estate, past its filter and cap, whether or not a list entry moved.
///
/// The eligibility filter is the caller's (951-952). The manager arms carry a
/// stricter one of their own — this estate's owner, or an administrator
/// (1228-1229, whose "redundante check?" is the pin's own comment, and
/// 1250-1251, `IsEstateOwner` 381-384) — because the gate's owner-only door
/// (1206-1210) lets an estate manager reach the arms it stands after but not
/// the manager loops for estates it does not own.
fn apply_fanout(
    stored: &mut StoredEstate,
    verdict: &EstateDeltaVerdict,
    facts: &EstateFanOut,
) -> bool {
    let mut touched = false;
    // Allow add (972-984): the cap is this estate's own list against 500
    // (`Constants.EstateAccessLimits.AllowedAccess`, 101) and a full list
    // skips silently (978-979) — the pin's cap alerts are per delta against
    // this estate's list, which the gate already answered for (Q619), and
    // none is sent per walked estate.
    if verdict.access_add && stored.users.len() < ESTATE_ACCESS_LIMIT {
        add_entry(&mut stored.users, facts.target);
        // 981: the ban row goes with the add. `RemoveBan` (448-452)
        // removes every row carrying the id, iterating a copy, so the
        // retain form is the port.
        stored.bans.retain(|ban| ban.banned != facts.target);
        touched = true;
    }
    // Allow remove (997-1006): no cap, no target read, a miss silent.
    if verdict.access_remove {
        remove_entry(&mut stored.users, facts.target);
        touched = true;
    }
    // Group add (1027-1038): the cap is 63 (`AllowedGroups`, 103), silent
    // skip (1033-1034), and no ban row goes with it.
    if verdict.group_add && stored.groups.len() < ESTATE_GROUP_LIMIT {
        add_entry(&mut stored.groups, facts.target);
        touched = true;
    }
    // Group remove (1049-1058).
    if verdict.group_remove {
        remove_entry(&mut stored.groups, facts.target);
        touched = true;
    }
    // Ban add (1097-1121): the cap is this estate's own ban list against 500
    // (`EstateBans`, 105), silent skip (1104-1105). The row is this estate's
    // own (1110) with the zero host columns the store does not keep (the pin
    // reads them back as `0.0.0.0`), banned by the agent (1113) and stamped
    // once for the delta (1114; the verdict carries the frame's stamp). The
    // row goes in through `AddBan`'s fold (435-441, through `IsBanned`
    // 399-428 with flag 32): an administrator or a manager-or-owner of this
    // estate is never refused (401); an id already on this estate's ban list
    // is refused (403-407) — this estate's own arm has already answered that
    // case (1083-1094), but the walked estates were never scanned; and an id
    // with no access is refused while the deny-anonymous bit is set (409-424,
    // flag 32 skips the minors leg at 413). A fresh load's `DoDenyAnonymous`
    // factor is true (307-308, assigned only to this scene's live model), so
    // the stored bit alone decides here, while this estate's own arm keeps
    // the config factors (Q618). The removal at 1118 and the `changed` mark
    // at 1119 run even when the fold refused the row.
    if verdict.ban_add && stored.bans.len() < ESTATE_BAN_LIMIT {
        let target_is_staff =
            facts.target == stored.owner || stored.managers.contains(&facts.target);
        let already_banned = stored.bans.iter().any(|ban| ban.banned == facts.target);
        if target_is_staff
            || (!already_banned && (stored.users.contains(&facts.target) || !stored.deny_anonymous))
        {
            stored.bans.push(EstateBan {
                banned: facts.target,
                banner: facts.agent,
                time: verdict.now,
            });
        }
        // 1118: the access entry goes with the row, fold or no fold.
        remove_entry(&mut stored.users, facts.target);
        touched = true;
    }
    // Ban remove (1179-1188): every row carrying the id goes, as the retain
    // of `RemoveBan` (448-452).
    if verdict.ban_remove {
        stored.bans.retain(|ban| ban.banned != facts.target);
        touched = true;
    }
    // The manager arms, owner-only (1228-1229, 1250-1251): the cap is 20
    // (`EstateManagers`, 107) with a silent skip (1230-1231), and `AddEstateManager`'s
    // own zero and duplicate skips ride with the add (362-369).
    let owner_only = facts.is_admin || stored.owner == facts.agent;
    if facts.manager_add && owner_only && stored.managers.len() < MAX_ESTATE_MANAGERS {
        add_entry(&mut stored.managers, facts.target);
        touched = true;
    }
    if facts.manager_remove && owner_only {
        remove_entry(&mut stored.managers, facts.target);
        touched = true;
    }
    touched
}

/// One estate's share of the Experience delta, in the pin's branch order — key
/// add (1419-1430), key remove (1442-1451), allowed add (1472-1483), allowed
/// remove (1495-1504), blocked add (1528-1539), blocked remove (1551-1560) —
/// and whether the flush would store it. `touched` is the pin's `changed[...]`
/// (1428, 1449, 1481, 1502, 1537, 1558): set whenever the branch's loop
/// reached the ops for this estate, past its filter and its cap, whether or not
/// a list entry moved.
///
/// The eligibility filter is the caller's (1400, `IsEstateManagerOrOwner`
/// against each loaded estate) and there is no stricter one of its own: the
/// experience delta has no owner-only gate, unlike the access delta's manager
/// arms, so every estate the walk reaches is reachable by the same agent.
/// `facts.target` is the **experience** here and not a user (1364), which is
/// why this function and [`apply_fanout`] are separate rather than one with six
/// more flags.
fn apply_experience_fanout(
    stored: &mut StoredEstate,
    verdict: &EstateExperienceVerdict,
    facts: &EstateFanOut,
) -> bool {
    let mut touched = false;
    // Key add (1419-1430): the cap is this estate's own key list against 8
    // (`Constants.EstateAccessLimits.KeyExperiences`, 106) and a full list
    // skips silently (1425-1426) — the pin's cap alerts are per delta against
    // this estate's own list, which the gate and the frame already answered
    // for (Q720), and none is sent per walked estate. The skip stays silent to
    // the viewer and reports under `estate.max-experiences` for the operator
    // ([`refuse_walked_cap`]), as docs/LIMITS.md requires of a bound that drops
    // outside input.
    if verdict.key_add {
        if stored.key_experiences.len() < ESTATE_EXPERIENCE_LIMIT {
            add_entry(&mut stored.key_experiences, facts.target);
            touched = true;
        } else {
            refuse_walked_cap(&stored.key_experiences);
        }
    }
    // Key remove (1442-1451): no cap, no target read, a miss silent.
    if verdict.key_remove {
        remove_entry(&mut stored.key_experiences, facts.target);
        touched = true;
    }
    // Allowed add (1472-1483): the cap is the same 8 against
    // `AllowedExperiences` (105), silent skip (1478-1479), and no ban row goes
    // with it — an Experience is not an access entry.
    if verdict.allowed_add {
        if stored.allowed_experiences.len() < ESTATE_EXPERIENCE_LIMIT {
            add_entry(&mut stored.allowed_experiences, facts.target);
            touched = true;
        } else {
            refuse_walked_cap(&stored.allowed_experiences);
        }
    }
    // Allowed remove (1495-1504).
    if verdict.allowed_remove {
        remove_entry(&mut stored.allowed_experiences, facts.target);
        touched = true;
    }
    // Blocked add (1528-1539): the cap is 8 too, and the pin re-tests the
    // *allowed* limit against the blocked count here (1534, as
    // `EstateSettings.AddBlockedExperience` does at 526-529), which is the
    // same number — one constant for all three lists, so `estate.max-experiences`
    // reads this arm too.
    if verdict.blocked_add {
        if stored.blocked_experiences.len() < ESTATE_EXPERIENCE_LIMIT {
            add_entry(&mut stored.blocked_experiences, facts.target);
            touched = true;
        } else {
            refuse_walked_cap(&stored.blocked_experiences);
        }
    }
    // Blocked remove (1551-1560).
    if verdict.blocked_remove {
        remove_entry(&mut stored.blocked_experiences, facts.target);
        touched = true;
    }
    touched
}

/// `AddEstateUser`, `AddEstateGroup` and `AddEstateManager`'s own skips
/// (324-331, 343-350, 362-369): a zero id returns and a duplicate is not
/// added again. The cap each method re-reads is the arm's, checked above —
/// the skip that is not redundant here is the duplicate one.
fn add_entry(list: &mut Vec<Uuid>, target: Uuid) {
    if !target.is_nil() && !list.contains(&target) {
        list.push(target);
    }
}

/// `List<T>.Remove`, what `RemoveEstateUser` (333-336), `RemoveEstateGroup`
/// (352-355) and `RemoveEstateManager` (371-374) all call: the first
/// occurrence, a miss silent.
fn remove_entry(list: &mut Vec<Uuid>, target: Uuid) {
    if let Some(at) = list.iter().position(|entry| *entry == target) {
        list.remove(at);
    }
}

/// The walked estate's cap refusal (1425-1426, 1478-1479 and 1534-1535), under
/// the same id the frame's own three add branches report under
/// ([`crate`]'s `scene_estate_experiences.rs`), so an operator inspecting
/// `estate.max-experiences` sees the refused additions of an all-estates edit
/// and not only the requesting estate's.
///
/// The pin has no readout here — its `continue` sends nothing per walked estate,
/// and the one alert the three add branches raise is against the *requesting*
/// estate's list under `sentAllowedFull` (1411, 1464, 1520) — so this is a
/// Ferroan addition and not a ported one: the skip stays silent to the viewer
/// exactly as 1425-1426 leaves it, and only the counter and the warning line are
/// new. The configured value is the one cap all three lists share and the
/// observed value the count the list would have reached, the two the frame's
/// own call gives for the same bound.
fn refuse_walked_cap(list: &[Uuid]) {
    refuse(
        ESTATE_MAX_EXPERIENCES,
        Kind::Hard,
        ESTATE_EXPERIENCE_LIMIT as u64,
        // INFALLIBLE: the list is a stored row's own and `estate.list-rows`
        // bounds a stored list at 4096 ids, refusing a longer one on load, so
        // the count the add would have reached is that bound plus one and cannot
        // overflow. The cap of 8 is not what makes it so: a row the cap never
        // saw written can hold far more than the cap, and the readout reports the
        // count the list would have reached, not the cap.
        (list.len() + 1) as u64,
        "estate fan-out",
    );
}

// The expectations below are the pin's, read off EstateManagementModule.cs
// 935-956 and each arm's fan-out loop and EstateSettings.cs's list methods at
// Pin10 7dbaf74dd6d4c520d31875b7e37a31fade29323a; the estate-delta oracle's
// fan-out rows (fixtures/estate-delta/cases.txt) witness the same semantics
// against the running pin, and the two agree.
#[cfg(test)]
mod tests {
    use super::*;
    use ferroan_scene::{
        EstateDeltaSend, TerrainFrame, create_new_estate, default_stored,
        parcels::test_parcel_cover,
    };

    fn agent(n: u128) -> Uuid {
        Uuid::from_u128(0x0e57_a7e3_0000_4000_8000_0000_0000_0000 + n)
    }

    fn facts(agent_id: Uuid, target: Uuid) -> EstateFanOut {
        EstateFanOut {
            agent: agent_id,
            target,
            is_admin: false,
            manager_add: false,
            manager_remove: false,
        }
    }

    fn verdict(flags: [bool; 6], fan_out: Option<EstateFanOut>) -> EstateDeltaVerdict {
        EstateDeltaVerdict {
            fan_out,
            access_add: flags[0],
            access_remove: flags[1],
            group_add: flags[2],
            group_remove: flags[3],
            ban_add: flags[4],
            ban_remove: flags[5],
            estate_id: 0,
            owner: Uuid::nil(),
            now: 1000,
        }
    }

    fn seeded(owner: Uuid, managers: Vec<Uuid>) -> StoredEstate {
        let mut stored = default_stored(7);
        stored.owner = owner;
        stored.managers = managers;
        stored
    }

    fn run(count: usize) -> Vec<Uuid> {
        (1..=count).map(|n| agent(n as u128)).collect()
    }

    // 951-952: the administrator arm, the owner's equality and the managers
    // list, and nothing else.
    #[test]
    fn the_walk_filter_is_the_pins_manager_or_owner_test() {
        let (owner, manager, stranger) = (agent(1), agent(2), agent(3));
        let stored = seeded(owner, vec![manager]);
        assert!(walk_eligible(&facts(owner, stranger), &stored));
        assert!(walk_eligible(&facts(manager, stranger), &stored));
        assert!(walk_eligible(
            &EstateFanOut {
                is_admin: true,
                ..facts(stranger, stranger)
            },
            &stored
        ));
        assert!(!walk_eligible(&facts(stranger, stranger), &stored));
    }

    // 980-982: the add commits the user, takes every ban row with it
    // (RemoveBan 448-452) and marks the estate changed.
    #[test]
    fn allow_add_commits_the_user_and_takes_the_ban() {
        let target = agent(9);
        let mut stored = seeded(agent(1), vec![]);
        stored.bans = vec![EstateBan {
            banned: target,
            banner: agent(1),
            time: 5,
        }];
        assert!(apply_fanout(
            &mut stored,
            &verdict([true, false, false, false, false, false], None),
            &facts(agent(2), target)
        ));
        assert_eq!(stored.users, vec![target]);
        assert!(stored.bans.is_empty());
    }

    // 978-979: a full access list skips silently and never marks the estate.
    #[test]
    fn allow_add_at_the_cap_is_silent() {
        let mut stored = seeded(agent(1), vec![]);
        stored.users = run(ESTATE_ACCESS_LIMIT);
        assert!(!apply_fanout(
            &mut stored,
            &verdict([true, false, false, false, false, false], None),
            &facts(agent(2), agent(9))
        ));
        assert_eq!(stored.users.len(), ESTATE_ACCESS_LIMIT);
    }

    // 982 sits outside AddEstateUser's own skips (324-331): a duplicate and a
    // zero id change no list entry and still mark the estate for the flush.
    #[test]
    fn allow_add_no_op_still_marks_the_estate() {
        let target = agent(9);
        let mut stored = seeded(agent(1), vec![]);
        stored.users = vec![target];
        assert!(apply_fanout(
            &mut stored,
            &verdict([true, false, false, false, false, false], None),
            &facts(agent(2), target)
        ));
        assert_eq!(stored.users, vec![target]);
        let mut stored = seeded(agent(1), vec![]);
        assert!(apply_fanout(
            &mut stored,
            &verdict([true, false, false, false, false, false], None),
            &facts(agent(2), Uuid::nil())
        ));
        assert!(stored.users.is_empty());
    }

    // 333-336: RemoveEstateUser is List.Remove — the first occurrence, a miss
    // silent — and 1004 marks the estate past the miss.
    #[test]
    fn allow_remove_takes_the_first_and_marks_past_a_miss() {
        let target = agent(9);
        let mut stored = seeded(agent(1), vec![]);
        stored.users = vec![agent(10), target, target];
        assert!(apply_fanout(
            &mut stored,
            &verdict([false, true, false, false, false, false], None),
            &facts(agent(2), target)
        ));
        assert_eq!(stored.users, vec![agent(10), target]);
        let mut stored = seeded(agent(1), vec![]);
        assert!(apply_fanout(
            &mut stored,
            &verdict([false, true, false, false, false, false], None),
            &facts(agent(2), target)
        ));
    }

    // 1033-1034: the group cap skips silently, as the access cap does.
    #[test]
    fn group_add_at_the_cap_is_silent() {
        let mut stored = seeded(agent(1), vec![]);
        stored.groups = run(ESTATE_GROUP_LIMIT);
        assert!(!apply_fanout(
            &mut stored,
            &verdict([false, false, true, false, false, false], None),
            &facts(agent(2), agent(9))
        ));
        stored.groups = run(ESTATE_GROUP_LIMIT - 1);
        assert!(apply_fanout(
            &mut stored,
            &verdict([false, false, true, false, false, false], None),
            &facts(agent(2), agent(99))
        ));
        assert_eq!(stored.groups.last(), Some(&agent(99)));
    }

    // The ban row goes through AddBan's fold (435-441, IsBanned 399-428 with
    // flag 32): an id with no access is refused while the deny-anonymous bit is
    // set (409-424), and the removal at 1118 and the changed mark at 1119 run
    // whether the fold refused the row or not.
    #[test]
    fn ban_add_fold_refuses_an_anonymous_stranger_and_still_marks() {
        let mut stored = seeded(agent(1), vec![]);
        stored.deny_anonymous = true;
        assert!(apply_fanout(
            &mut stored,
            &verdict([false, false, false, false, true, false], None),
            &facts(agent(2), agent(9))
        ));
        assert!(stored.bans.is_empty());
    }

    // 401 and 415-417: a user of the estate and staff are never refused, and
    // the row carries this estate's own stamp (1114) through the verdict.
    #[test]
    fn ban_add_fold_takes_a_user_and_a_staff_target() {
        let target = agent(9);
        let mut stored = seeded(agent(1), vec![]);
        stored.deny_anonymous = true;
        stored.users = vec![target];
        assert!(apply_fanout(
            &mut stored,
            &verdict([false, false, false, false, true, false], None),
            &facts(agent(2), target)
        ));
        assert_eq!(
            stored.bans,
            vec![EstateBan {
                banned: target,
                banner: agent(2),
                time: 1000,
            }]
        );
        assert!(stored.users.is_empty());
        let mut stored = seeded(agent(1), vec![target]);
        stored.deny_anonymous = true;
        apply_fanout(
            &mut stored,
            &verdict([false, false, false, false, true, false], None),
            &facts(agent(2), target),
        );
        assert_eq!(stored.bans.len(), 1);
    }

    // 403-407: an id already on this estate's ban list is refused — the walked
    // estates were never scanned, so the fold is what refuses it.
    #[test]
    fn ban_add_fold_refuses_an_id_already_banned() {
        let target = agent(9);
        let mut stored = seeded(agent(1), vec![]);
        stored.bans = vec![EstateBan {
            banned: target,
            banner: agent(1),
            time: 5,
        }];
        assert!(apply_fanout(
            &mut stored,
            &verdict([false, false, false, false, true, false], None),
            &facts(agent(2), target)
        ));
        assert_eq!(stored.bans.len(), 1);
    }

    // 1104-1105: the ban cap skips silently. 1179-1188: the remove takes every
    // row carrying the id (RemoveBan 448-452).
    #[test]
    fn ban_cap_is_silent_and_remove_takes_every_row() {
        let target = agent(9);
        let mut stored = seeded(agent(1), vec![]);
        stored.bans = run(ESTATE_BAN_LIMIT)
            .into_iter()
            .map(|banned| EstateBan {
                banned,
                banner: agent(1),
                time: 5,
            })
            .collect();
        assert!(!apply_fanout(
            &mut stored,
            &verdict([false, false, false, false, true, false], None),
            &facts(agent(2), target)
        ));
        stored.bans = vec![
            EstateBan {
                banned: target,
                banner: agent(1),
                time: 5,
            },
            EstateBan {
                banned: agent(10),
                banner: agent(1),
                time: 6,
            },
            EstateBan {
                banned: target,
                banner: agent(1),
                time: 7,
            },
        ];
        assert!(apply_fanout(
            &mut stored,
            &verdict([false, false, false, false, false, true], None),
            &facts(agent(2), target)
        ));
        assert_eq!(
            stored.bans,
            vec![EstateBan {
                banned: agent(10),
                banner: agent(1),
                time: 6,
            }]
        );
    }

    // 1228-1231: the manager arms are this estate's owner-or-administrator only
    // and the add's cap skips silently; the remove (1246-1256) carries the same
    // owner filter and no cap.
    #[test]
    fn manager_arms_are_owner_only_and_capped() {
        let (owner, stranger) = (agent(1), agent(3));
        let mut stored = seeded(owner, vec![]);
        assert!(!apply_fanout(
            &mut stored,
            &verdict([false; 6], None),
            &EstateFanOut {
                manager_add: true,
                manager_remove: true,
                ..facts(stranger, stranger)
            }
        ));
        assert!(stored.managers.is_empty());
        let mut stored = seeded(owner, vec![]);
        stored.managers = run(MAX_ESTATE_MANAGERS);
        assert!(!apply_fanout(
            &mut stored,
            &verdict([false; 6], None),
            &EstateFanOut {
                manager_add: true,
                ..facts(owner, agent(9))
            }
        ));
        let mut stored = seeded(owner, vec![]);
        stored.managers = vec![agent(9)];
        assert!(apply_fanout(
            &mut stored,
            &verdict([false; 6], None),
            &EstateFanOut {
                manager_remove: true,
                ..facts(owner, agent(9))
            }
        ));
        assert!(stored.managers.is_empty());
    }

    // No arm bit: nothing runs and nothing is marked.
    #[test]
    fn a_delta_with_no_arm_is_a_no_op() {
        let mut stored = seeded(agent(1), vec![]);
        stored.users = vec![agent(9)];
        assert!(!apply_fanout(
            &mut stored,
            &verdict([false; 6], None),
            &facts(agent(2), agent(9))
        ));
        assert_eq!(stored.users, vec![agent(9)]);
    }

    /// The experience worker's six flags (Q720), the shape [`verdict`] takes for
    /// the access worker's: key add and remove, allowed add and remove, blocked
    /// add and remove, in the pin's worker's own branch order (1419, 1442,
    /// 1472, 1495, 1528, 1551).
    fn experience_verdict(
        flags: [bool; 6],
        fan_out: Option<EstateFanOut>,
    ) -> EstateExperienceVerdict {
        EstateExperienceVerdict {
            fan_out,
            key_add: flags[0],
            key_remove: flags[1],
            allowed_add: flags[2],
            allowed_remove: flags[3],
            blocked_add: flags[4],
            blocked_remove: flags[5],
            estate_id: 0,
            owner: Uuid::nil(),
        }
    }

    // 1419-1430, 1442-1451, 1472-1483, 1495-1504, 1528-1539 and 1551-1560:
    // each of the six arms on its own list, the add committing the experience
    // and the remove taking its first occurrence — and `touched` (1428, 1449,
    // 1481, 1502, 1537, 1558) set past both a duplicate and a miss, since the
    // loop reached the ops for this estate whether or not an entry moved. No
    // ban row goes with an add: an Experience is not an access entry.
    #[test]
    fn the_experience_arms_commit_on_their_own_lists_and_mark_past_a_miss() {
        let target = agent(9);
        let facts = facts(agent(2), target);
        for (flag, list) in [(0usize, "key"), (2, "allowed"), (4, "blocked")] {
            let mut stored = seeded(agent(1), vec![]);
            stored.bans = vec![EstateBan {
                banned: target,
                banner: agent(1),
                time: 5,
            }];
            let mut flags = [false; 6];
            flags[flag] = true;
            let verdict = experience_verdict(flags, None);
            assert!(
                apply_experience_fanout(&mut stored, &verdict, &facts),
                "{list} add marks the estate"
            );
            let added = match list {
                "key" => &stored.key_experiences,
                "allowed" => &stored.allowed_experiences,
                _ => &stored.blocked_experiences,
            };
            assert_eq!(added, &vec![target], "{list} add commits the experience");
            assert!(
                stored.bans.len() == 1,
                "{list} add takes no ban row, unlike the access add"
            );
            // The same arm's remove, on the list the add filled: the first
            // occurrence goes, and the estate is still marked.
            let mut flags = [false; 6];
            flags[flag + 1] = true;
            assert!(
                apply_experience_fanout(&mut stored, &experience_verdict(flags, None), &facts),
                "{list} remove marks the estate"
            );
            let removed = match list {
                "key" => &stored.key_experiences,
                "allowed" => &stored.allowed_experiences,
                _ => &stored.blocked_experiences,
            };
            assert!(removed.is_empty(), "{list} remove took the entry");
            // And a miss on an empty list marks it past the miss (1449, 1502,
            // 1558), as the access remove does at 1004.
            assert!(
                apply_experience_fanout(&mut stored, &experience_verdict(flags, None), &facts),
                "{list} remove marks past a miss"
            );
        }
    }

    /// The serialization lock over this crate's reads of the process-global
    /// diagnostics registry, the lock the region binary's own tests hold and for
    /// the reason theirs states: two tests here fire `estate.max-experiences` —
    /// the cap's silent skips and the experience walk's — and libtest runs their
    /// bodies in parallel against one registry, so the delta the walk snapshots
    /// around its own walk can be filled by a skip landing inside that window.
    /// Every test in this module that snapshots a count around the call it
    /// measures holds this mutex. The queue bound's own test needs no lock and
    /// does not take one: `estate.fanout-jobs` is fired by the queued path alone
    /// and neither of these two goes through it.
    ///
    /// `tokio`'s mutex and not `std`'s, as this crate's other two serial locks
    /// are (`estate_write.rs`'s `STOP_BOUND_SERIAL` and `smtp.rs`'s `COUNTERS`,
    /// the last of which keeps the two helpers below): the cap's test is a
    /// synchronous `#[test]` body and takes the guard through
    /// [`lock_diag_serial`] and `blocking_lock`, which is the same mutex and the
    /// same wait and is legal off a runtime worker, and the walk is async and
    /// takes it through [`lock_diag_serial_async`], because a `std` guard held
    /// across an await point parks the runtime thread holding it and clippy's
    /// `await_holding_lock` denies that. One lock and not two either way: the
    /// hazard a `std` guard records does not reach here — the walk waits on a
    /// database pool whose tasks run on the test's own runtime, none of them
    /// asks for this lock, so the only thread a holder can park is one still
    /// waiting to become a holder.
    static DIAG_SERIAL: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());

    /// The guard for a body that is not `async`: [`lock_diag_serial_async`] would
    /// park a runtime thread while it waited for this one.
    fn lock_diag_serial() -> tokio::sync::MutexGuard<'static, ()> {
        DIAG_SERIAL.blocking_lock()
    }

    /// The same lock for a body that is `async`, as the walk below is.
    async fn lock_diag_serial_async() -> tokio::sync::MutexGuard<'static, ()> {
        DIAG_SERIAL.lock().await
    }

    // 1425-1426, 1478-1479 and 1534-1535: each list's own cap skips silently
    // and never marks the estate, so the flush stores nothing for it. The
    // blocked arm re-tests the *allowed* limit against the blocked count (1534,
    // as `EstateSettings.AddBlockedExperience` does at 526-529), which is the
    // same 8, and the three removes have no cap at all (1442, 1495, 1551).
    //
    // Under the lock above, because each of these skips reports under
    // `estate.max-experiences` and the experience walk reads that same counter
    // for a delta of its own.
    #[test]
    fn the_experience_adds_at_the_cap_are_silent_and_the_removes_have_no_cap() {
        let _serial = lock_diag_serial();
        let target = agent(9);
        let facts = facts(agent(2), target);
        for list in ["key", "allowed", "blocked"] {
            let mut stored = seeded(agent(1), vec![]);
            match list {
                "key" => stored.key_experiences = capped_list(ESTATE_EXPERIENCE_LIMIT),
                "allowed" => stored.allowed_experiences = capped_list(ESTATE_EXPERIENCE_LIMIT),
                _ => stored.blocked_experiences = capped_list(ESTATE_EXPERIENCE_LIMIT),
            }
            let before = match list {
                "key" => stored.key_experiences.clone(),
                "allowed" => stored.allowed_experiences.clone(),
                _ => stored.blocked_experiences.clone(),
            };
            let mut flags = [false; 6];
            flags[match list {
                "key" => 0,
                "allowed" => 2,
                _ => 4,
            }] = true;
            assert!(
                !apply_experience_fanout(&mut stored, &experience_verdict(flags, None), &facts),
                "{list} add at the cap marks nothing"
            );
            let after = match list {
                "key" => &stored.key_experiences,
                "allowed" => &stored.allowed_experiences,
                _ => &stored.blocked_experiences,
            };
            assert_eq!(after, &before, "{list} add at the cap skips silently");
            assert!(
                !after.contains(&target),
                "{list} add at the cap does not ride past it"
            );
            // One slot short, and the same arm commits the eighth.
            stored.key_experiences.truncate(ESTATE_EXPERIENCE_LIMIT - 1);
            stored
                .allowed_experiences
                .truncate(ESTATE_EXPERIENCE_LIMIT - 1);
            stored
                .blocked_experiences
                .truncate(ESTATE_EXPERIENCE_LIMIT - 1);
            assert!(
                apply_experience_fanout(&mut stored, &experience_verdict(flags, None), &facts),
                "{list} add one slot short commits"
            );
            // And the remove, at the cap and past it, has no cap to read (1442,
            // 1495, 1551).
            let mut flags = [false; 6];
            flags[match list {
                "key" => 1,
                "allowed" => 3,
                _ => 5,
            }] = true;
            assert!(
                apply_experience_fanout(&mut stored, &experience_verdict(flags, None), &facts),
                "{list} remove has no cap"
            );
        }
    }

    // No arm bit: nothing runs on any of the three lists and nothing is marked,
    // as the access worker's no-arm delta is (1407, 1440, 1460, 1493, 1516,
    // 1549 all read their bit first).
    #[test]
    fn an_experience_delta_with_no_arm_is_a_no_op() {
        let mut stored = seeded(agent(1), vec![]);
        stored.key_experiences = vec![agent(9)];
        assert!(!apply_experience_fanout(
            &mut stored,
            &experience_verdict([false; 6], None),
            &facts(agent(2), agent(9))
        ));
        assert_eq!(stored.key_experiences, vec![agent(9)]);
    }

    // 324-331 and 333-336: the list helpers' own skips — a zero id and a
    // duplicate are not added again, and a remove takes the first occurrence.
    #[test]
    fn the_list_helpers_skip_zero_and_duplicate_and_take_the_first() {
        let mut list = vec![];
        add_entry(&mut list, Uuid::nil());
        assert!(list.is_empty());
        add_entry(&mut list, agent(9));
        add_entry(&mut list, agent(9));
        assert_eq!(list, vec![agent(9)]);
        list = vec![agent(10), agent(9), agent(9)];
        remove_entry(&mut list, agent(9));
        assert_eq!(list, vec![agent(10), agent(9)]);
        remove_entry(&mut list, agent(99));
        assert_eq!(list, vec![agent(10), agent(9)]);
    }

    /// A list at the access cap, carrying ids no case's actor or target uses,
    /// so a silent skip cannot read as `AddEstateUser`'s own duplicate skip
    /// (324-331) and pass for the cap's.
    fn capped_list(count: usize) -> Vec<Uuid> {
        (1..=count)
            .map(|n| Uuid::from_u128(0xc0c0_0000_0000_4000_8000_0000_0000_0000 + n as u128))
            .collect()
    }

    /// One estate's stored access list, read back out of the store after the
    /// walk has run.
    async fn users_of(pool: &Pool, id: u32) -> Vec<Uuid> {
        load_estate_by_id(pool, id)
            .await
            .expect("the load")
            .unwrap_or_else(|| panic!("estate {id} has no row"))
            .users
    }

    /// The walk over a real store, which no pure test reaches: the owner's set
    /// and not every estate in the store (938-939), this estate's own row left
    /// to the frame's commit (942-943), and the access cap's silent skip
    /// (978-979). The acting agent is an administrator who owns and manages
    /// nothing, so the eligibility filter (951-952) cannot answer for the
    /// walk's scope and the stranger's estate is out for that reason alone;
    /// 938 reads `EstateSettings.EstateOwner` with no regard to who acts, so a
    /// walk that took the agent's id instead would find an empty set here and
    /// the add would not land.
    ///
    /// An eligible estate the arms touched nothing in is written back
    /// byte-identical, so storing only the touched ones bounds the writes the
    /// flush makes rather than any row's content; the full estate below is
    /// where the cap and that rule meet, and it is asserted on its list.
    #[tokio::test]
    async fn the_walk_changes_the_owner_s_touched_estates_and_nothing_else() {
        let dir = ferroan_testkit::TempDir::new("ferroan-estate-fanout-walk");
        let path = dir.path().join("EstateStore.db");
        // The migrated fixture's copy, the way this crate's create-wiring test
        // and the estate service's own tests take it.
        std::fs::copy(
            std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
                .join("../../fixtures/db/sqlite/EstateStore.db"),
            &path,
        )
        .expect("the fixture store");
        let pool = ferroan_db::Pool::open(
            ferroan_db::Backend::Sqlite,
            &format!("Data Source={};Version=3;", path.display()),
            &["EstateStore"],
        )
        .await
        .expect("the estate store");

        let (owner, stranger, target, admin) = (agent(1), agent(2), agent(3), agent(4));
        // The store's own creation path makes each settings row, the way the
        // pin's `DoCreate` does, and SQLite's `write_estate` only updates — so
        // the seed carries none of the fixture's twenty NOT NULL columns by
        // hand, and a schema change reddens the store and not this test.
        let mut made = Vec::new();
        for _ in 0..4 {
            made.push(
                create_new_estate(&pool)
                    .await
                    .expect("a created estate")
                    .estate_id,
            );
        }
        let (own, touched, full, theirs) = (made[0], made[1], made[2], made[3]);
        for (id, estate_owner, users) in [
            (own, owner, Vec::new()),
            (touched, owner, Vec::new()),
            (full, owner, capped_list(ESTATE_ACCESS_LIMIT)),
            (theirs, stranger, Vec::new()),
        ] {
            let mut stored = default_stored(id);
            stored.owner = estate_owner;
            stored.users = users;
            write_estate(&pool, &stored)
                .await
                .expect("the seeded estate");
        }

        let mut verdict = verdict(
            [true, false, false, false, false, false],
            Some(EstateFanOut {
                is_admin: true,
                ..facts(admin, target)
            }),
        );
        verdict.estate_id = own;
        verdict.owner = owner;
        fan_out_delta(&verdict, &pool).await;

        // 942-943 and 938-939: neither the frame's own estate nor a stranger's
        // takes the add.
        for id in [own, theirs] {
            assert!(
                !users_of(&pool, id).await.contains(&target),
                "estate {id} is not the walk's to change"
            );
        }
        // 978-979: the full list skips silently, so the estate keeps its own.
        let capped = users_of(&pool, full).await;
        assert_eq!(
            capped.len(),
            ESTATE_ACCESS_LIMIT,
            "the cap's estate keeps the list it was seeded with"
        );
        assert!(
            !capped.contains(&target),
            "the cap skips silently and the add does not ride past it"
        );
        // The touched estate takes the add, as the arm's loop does (972-984).
        assert!(
            users_of(&pool, touched).await.contains(&target),
            "the owner's other estate takes the add"
        );

        pool.close().await;
        dir.assert_removed();
    }

    /// The experience walk over the same real store (Q720): the owner's set and
    /// not every estate in it (1388), this estate's own row left to the frame's
    /// commit (1391-1392), and the key cap's silent skip (1425-1426). The
    /// fixture's `experience` rows name the same three answers for the estates
    /// the pin's own stub walk returned — `owner-fanout-adds-key` stores estate
    /// 0 with the two it walked, `owner-fanout-other-estate-full` drops the
    /// walked estate whose list is at 8 and keeps the other two, and
    /// `manager-fanout-one-estate` stores the one the acting manager is on —
    /// and this test is the half of those rows the frame's replay cannot reach,
    /// because the frame runs no walk.
    ///
    /// The acting agent is an administrator who owns and manages nothing, as in
    /// the access walk above, so the eligibility filter (1400) cannot answer for
    /// the walk's scope: 1387-1388 reads `EstateSettings.EstateOwner` with no
    /// regard to who acts.
    ///
    /// Under [`lock_diag_serial_async`] from its first statement, because the
    /// counter the delta below reads is the one the cap's test reports under too.
    #[tokio::test]
    async fn the_experience_walk_changes_the_owner_s_touched_estates_and_nothing_else() {
        let _serial = lock_diag_serial_async().await;
        let dir = ferroan_testkit::TempDir::new("ferroan-estate-experience-walk");
        let path = dir.path().join("EstateStore.db");
        std::fs::copy(
            std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
                .join("../../fixtures/db/sqlite/EstateStore.db"),
            &path,
        )
        .expect("the fixture store");
        let pool = ferroan_db::Pool::open(
            ferroan_db::Backend::Sqlite,
            &format!("Data Source={};Version=3;", path.display()),
            &["EstateStore"],
        )
        .await
        .expect("the estate store");

        let (owner, stranger, target, admin) = (agent(1), agent(2), agent(3), agent(4));
        let mut made = Vec::new();
        for _ in 0..4 {
            made.push(
                create_new_estate(&pool)
                    .await
                    .expect("a created estate")
                    .estate_id,
            );
        }
        let (own, touched, full, theirs) = (made[0], made[1], made[2], made[3]);
        for (id, estate_owner, keys) in [
            (own, owner, Vec::new()),
            (touched, owner, Vec::new()),
            (full, owner, capped_list(ESTATE_EXPERIENCE_LIMIT)),
            (theirs, stranger, Vec::new()),
        ] {
            let mut stored = default_stored(id);
            stored.owner = estate_owner;
            stored.key_experiences = keys;
            write_estate(&pool, &stored)
                .await
                .expect("the seeded estate");
        }

        let mut verdict = experience_verdict(
            [true, false, false, false, false, false],
            Some(EstateFanOut {
                is_admin: true,
                ..facts(admin, target)
            }),
        );
        verdict.estate_id = own;
        verdict.owner = owner;
        // The walk's one cap refusal, counted before it runs: the full estate at
        // `made[2]` is the only one of the four the cap can reach, and the lock
        // held from this test's first statement keeps the cap's own skips out of
        // the window, so the delta below is this test's and not another's.
        let refusals_before = limit_hits(ESTATE_MAX_EXPERIENCES);
        fan_out_experiences(&verdict, &pool).await;

        // 1391-1392 and 1388: neither the frame's own estate nor a stranger's
        // takes the add.
        for id in [own, theirs] {
            let stored = load_estate_by_id(&pool, id)
                .await
                .expect("the load")
                .unwrap_or_else(|| panic!("estate {id} has no row"));
            assert!(
                !stored.key_experiences.contains(&target),
                "estate {id} is not the walk's to change"
            );
        }
        // 1425-1426: the full list skips silently, so the estate keeps its own.
        let stored = load_estate_by_id(&pool, full)
            .await
            .expect("the load")
            .unwrap_or_else(|| panic!("estate {full} has no row"));
        assert_eq!(
            stored.key_experiences.len(),
            ESTATE_EXPERIENCE_LIMIT,
            "the cap's estate keeps the list it was seeded with"
        );
        assert!(
            !stored.key_experiences.contains(&target),
            "the cap skips silently and the add does not ride past it"
        );
        // The skip is silent to the viewer and not to the operator: the refused
        // addition of an all-estates edit counts under the same id the
        // requesting estate's own cap reports under, so `estate.max-experiences`
        // does not miss it (docs/LIMITS.md). One refusal, the one full estate.
        assert_eq!(
            limit_hits(ESTATE_MAX_EXPERIENCES) - refusals_before,
            1,
            "the walked estate's cap refusal reports under estate.max-experiences"
        );
        // The touched estate takes the add, as the arm's loop does (1419-1430).
        let stored = load_estate_by_id(&pool, touched)
            .await
            .expect("the load")
            .unwrap_or_else(|| panic!("estate {touched} has no row"));
        assert!(
            stored.key_experiences.contains(&target),
            "the owner's other estate takes the add"
        );

        pool.close().await;
        dir.assert_removed();
    }

    /// How many times a limit id has refused in this process, read from
    /// `ferroan_diag::metrics()` — the same helper the region's other bound
    /// tests take (`crates/ferroan-region/src/groups.rs`), and process-global
    /// for the same reason: within this crate only the queue bound's own test
    /// fires `estate.fanout-jobs`, so its count is that test's alone. Two tests
    /// fire `estate.max-experiences`, the cap's silent skips and the experience
    /// walk's, so that count is exact only under the lock both of them hold —
    /// [`lock_diag_serial`] for the cap's body and [`lock_diag_serial_async`]
    /// for the walk's — for the length of their bodies.
    fn limit_hits(id: &str) -> u64 {
        ferroan_diag::metrics()
            .lines()
            .find(|line| {
                line.contains(&format!("limit=\"{id}\"")) && line.contains("action=\"refuse\"")
            })
            .and_then(|line| line.rsplit_once(' '))
            .and_then(|(_, count)| count.parse().ok())
            .unwrap_or(0)
    }

    /// The bound's own readout, filled the way the region fills it. A job is
    /// nothing but the frame's pending verdict, so the inbox is filled with real
    /// frames' pendings and not with stand-ins: `FANOUT_QUEUE` of them queue and
    /// the next drops with `estate.fanout-jobs` reported once (AGENTS §6 — every
    /// bound leaves a readout). The sixteen already admitted are still in the
    /// inbox afterwards, which is what makes the drop the bound's and not the
    /// channel's. The dropped job's own pending goes with it, and the frame's
    /// send into a dropped receiver is already tolerated, so the loss is the
    /// owner's other estates and not this delta's answer.
    #[tokio::test]
    async fn a_full_queue_drops_the_next_job_and_reports_the_bound() {
        let frame =
            TerrainFrame::start_region(None, Some(test_parcel_cover(Uuid::from_u128(7), 0)))
                .expect("a region with no heightmap still starts a frame");
        let (sender, mut inbox) = mpsc::channel(FANOUT_QUEUE);

        let mut made = Vec::with_capacity(FANOUT_QUEUE + 1);
        for index in 0..=FANOUT_QUEUE {
            made.push(
                frame
                    .estate_access_delta(
                        agent(index as u128),
                        EstateDeltaSend {
                            fan_out: Some(facts(agent(index as u128), agent(9))),
                            groups: None,
                            alert: None,
                            access: None,
                            bans: None,
                            managers: None,
                        },
                    )
                    .expect("a started frame answers a delta"),
            );
        }

        let before = limit_hits(ESTATE_FANOUT_JOBS);
        let mut made = made.into_iter();
        for _ in 0..FANOUT_QUEUE {
            admit_fanout(
                &sender,
                EstateFanOutJob::Access {
                    pending: made.next().expect("one made per admission"),
                },
            );
        }
        admit_fanout(
            &sender,
            EstateFanOutJob::Access {
                pending: made.next().expect("one made per admission"),
            },
        );

        assert_eq!(
            limit_hits(ESTATE_FANOUT_JOBS),
            before + 1,
            "the seventeenth reports the bound once, under its own id"
        );
        let mut queued = 0;
        while inbox.try_recv().is_ok() {
            queued += 1;
        }
        assert_eq!(
            queued, FANOUT_QUEUE,
            "the sixteen already admitted are untouched; only the seventeenth dropped"
        );
    }
}
