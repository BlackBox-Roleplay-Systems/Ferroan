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
use ferroan_diag::{ESTATE_FANOUT_JOBS, Kind, refuse};
use ferroan_scene::{
    ESTATE_ACCESS_LIMIT, ESTATE_BAN_LIMIT, ESTATE_GROUP_LIMIT, EstateBan, EstateDeltaVerdict,
    EstateFanOut, MAX_ESTATE_MANAGERS, Pending, StoredEstate, estates_by_owner, load_estate_by_id,
    write_estate,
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
pub struct EstateFanOutJob {
    pub pending: Pending<EstateDeltaVerdict>,
}

/// Admit one job to the worker. A full queue drops the fan-out and reports
/// under `estate.fanout-jobs`: the delta's own estate is committed and
/// answered either way, so the drop loses only the owner's other estates, and
/// no single delta's answer shows that — the shape the pin's own unbounded
/// queue takes when its worker falls behind is the same drop, without the
/// readout. A closed queue — the worker task is gone — logs and drops.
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
    let verdict = match job.pending.wait().await {
        Ok(verdict) => verdict,
        Err(error) => {
            tracing::warn!(
                "ferroan-region: the estate delta's frame answer never arrived, so its other estates were not changed: {error}"
            );
            return;
        }
    };
    fan_out_delta(&verdict, pool).await;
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
    // 938-939: the walk is over the region's estate owner, not the agent —
    // an administrator's delta fans the owner's whole set out.
    let ids = match estates_by_owner(pool, verdict.owner).await {
        Ok(ids) => ids,
        Err(error) => {
            tracing::warn!(
                "ferroan-region: estate {}'s owner walk failed, so the delta's other estates were not changed: {error}",
                verdict.estate_id
            );
            return;
        }
    };
    for estate_id in ids {
        // 942-943: this estate's own row is the frame's, not the walk's.
        if estate_id == verdict.estate_id {
            continue;
        }
        // 945-949, and the null check the pin lacks: its `LoadEstateSettings`
        // answers null for a row the owner list still names and 951's
        // dereference throws, killing the delta worker's run. This logs and
        // skips the estate; the walk continues with the owner's others
        // (docs/found/Q719.md records the divergence).
        let mut stored = match load_estate_by_id(pool, estate_id).await {
            Ok(Some(stored)) => stored,
            Ok(None) => {
                tracing::warn!(
                    "ferroan-region: estate {estate_id} has no settings row, so the delta did not change it; the pin's worker throws at EstateManagementModule.cs 951 here"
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
        // 951-952, once for the delta: the agent must be an administrator or
        // this estate's manager-or-owner (`IsEstateManagerOrOwner` 376-379).
        let eligible =
            facts.is_admin || stored.owner == facts.agent || stored.managers.contains(&facts.agent);
        if !eligible {
            continue;
        }
        // The flush stores what the arm touched, even when the list op itself
        // was a no-op — `changed[...]` (982 and its siblings) sits outside
        // every list method's own skip.
        if apply_fanout(&mut stored, verdict, facts)
            && let Err(error) = write_estate(pool, &stored).await
        {
            tracing::warn!(
                "ferroan-region: estate {estate_id} was changed but not stored: {error}"
            );
        }
    }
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
