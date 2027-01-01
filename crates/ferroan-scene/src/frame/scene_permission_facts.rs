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
//   Source/OpenSim.Region.CoreModules/World/Permissions/PermissionsModule.cs
//   Addons/OpenSim.Addons.Groups/RemoteConnectorCacheWrapper.cs
//   Source/OpenSim.Framework/ExpiringCacheOS.cs
//   Source/OpenSim.Region.Framework/Scenes/Scene.Inventory.cs
//   Source/OpenSim.Region.Framework/Scenes/GodController.cs
//   Source/OpenSim.Region.Framework/Scenes/Scene.Permissions.cs
//   Source/OpenSim.Region.Framework/Scenes/SceneObjectGroup.cs
//   OpenSim-NGC/OpenSim-Tranquillity @ 7dbaf74dd6d4c520d31875b7e37a31fade29323a
// Ferroan changes: Copyright (c) 2026 Ferroan contributors,
// SPDX-License-Identifier: MIT

//! The one door the object-permission gates read their facts through
//! (Q876, P5.116).
//!
//! Twelve handlers in `frame.rs` gathered these facts by hand, each a little
//! differently, and the twelve are tabled with what the pin reads at each in
//! [docs/found/Q876.md](../../../../docs/found/Q876.md). Eleven built an
//! [`ActionPermissions`]: the mode was a fixed `PermissionMode::Enforce` at ten
//! of them, `lsl_can_edit` read the scene's field and `allows_permission_change`
//! read no mode at all; the group service's slot was wired to the login
//! membership map at nine and to a closure answering `None` at the other two;
//! the friends' grant was a helper answering `false` at nine and a hand-rolled
//! closure at two; `allows_duplicate` left the client-cache slot empty for an
//! action the pin reads it for; and `can_delete` and `can_take` hardcoded
//! `administrator: false` beside the nine that read it. The twelfth,
//! `allows_permission_change`, hand-rolls the pin's `CanEditObjectPerms`
//! (1362–1388), which never reaches [`ActionPermissions`], and reads the same
//! login map for a group-service read.
//! And [`Scene::with_target`]'s `ActionTarget` always said `attachment: false`
//! beside the pin's `IsAttachment` refusal. This file is the one place those
//! facts are gathered for an agent, so a handler names the action and the
//! target and nothing else.
//!
//! The pin's two `GetObjectPermissions` overloads read different sources for
//! the same facts, and the door keeps them apart rather than collapsing them.
//! The UUID overload (`PermissionsModule.cs` 933–985 at Pin10 `7dbaf74dd6`)
//! takes its privileges from `IsAdministrator` (944), refuses a worn object at
//! 961–962, asks the friends module at 969 and reads the group **service** at
//! 973 — `GroupMemberPowers(groupID, userID, …)` 546–560, whose
//! `GroupsModule.GetMembershipData` is 552. The presence overload (988–1040)
//! takes `sp.IsGod` (999), refuses at 1014–1015, asks the friends module at
//! 1022 and reads the **client's** membership cache at 1028 —
//! `GroupMemberPowers(groupID, sp, …)` 562–574, `client.IsGroupMember` 569
//! and `client.GetGroupPowers` 572. [`ActionPermissions`] keeps the two apart
//! in its own `service_group_powers` and `membership` slots, and
//! [`ActionPermissions::allows`] picks between them from the action's own
//! by-id shape, so a handler names its action and the slots follow.
//!
//! The frame does no I/O (D39), so no check may wait on the group service.
//! [`Scene::note_group_powers`] keeps the copy the service slot reads and
//! [`GROUP_POWERS_MAX_AGE`] bounds how long one push stands in for a check-time
//! read; the age, why it is that number and the gaps it leaves are
//! [D-Q876](../../../../docs/decisions/D-Q876-group-powers-copy-age.md).
//!
//! The friends' grants keep the narrowing `DeleteRights.friend_roots` already
//! carried: the pin's `IsFriendWithPerms(user, objectOwner)` (662–672, the
//! grant read at 670) filters on the object's owner, and the set carries a
//! grantee UUID alone. It is empty in production — the region's attach builds
//! `DeleteRights::default()` beside the membership map it does carry
//! (`ferroan-region`'s `circuit_dispatch.rs` 895–897) and no friends module is
//! wired — and Q862's packets carry the owner with the grantee; the door stays
//! [`super::TerrainFrame::set_delete_rights`].

use std::collections::{BTreeMap, HashMap};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use ferroan_diag::{Kind, REGION_GROUP_POWERS_AGE, REGION_GROUP_POWERS_JOBS, refuse};
use tokio::sync::mpsc::error::TrySendError;
use uuid::Uuid;

use crate::group_powers::{GROUP_POWERS_JOBS, GroupPowersJob};

use crate::client_flags::PermissionMode;
use crate::object_permissions::{ActionPermissions, ActionTarget};

use super::Scene;

/// How long one push of the group service's answer stands in for a check-time
/// read ([D-Q876](../../../../docs/decisions/D-Q876-group-powers-copy-age.md)).
///
/// Sixty seconds is the pin's own bound and not Ferroan's: the addon that
/// serves the group service holds a `GroupMembershipData` for
/// `GROUPS_CACHE_TIMEOUT = 1 * 60` seconds (`RemoteConnectorCacheWrapper.cs`
/// 49, written with every entry at 83, converted to milliseconds by
/// `ExpiringCacheOS.cs` 168–170 and clamped upward to that cache's own 30000 ms
/// purge interval at 184) between reads of the service, so a Ferroan copy of
/// the same age answers what the pin's own connector would have been answering,
/// and an expired entry is removed there (`ExpiringCacheOS.cs` 129–130) so the
/// next read fetches again (`RemoteConnectorCacheWrapper.cs` 378–396).
///
/// A copy past it still answers and reports `region.group-powers-age` once per
/// entry, and asks the region for a fresh one
/// ([`Scene::ask_group_powers`]): dropping it would refuse every group right
/// sixty seconds after each login while that fetch is out, and the pin never has
/// to choose, because its read blocks until its own fetch answers. What stops the
/// serving is a *failed* revalidation — [`Scene::note_group_powers_failed`] marks
/// the entry and [`Scene::group_powers_copy`] then answers nothing, because the
/// pin's own read of a purged entry whose fetch threw returns no membership at
/// all.
pub(super) const GROUP_POWERS_MAX_AGE: Duration = Duration::from_secs(60);

/// One viewer's copy of the group service's membership answer (Q876).
///
/// This is the pin's `memberships-<AgentID>` cache entry
/// (`RemoteConnectorCacheWrapper.cs` 370), keyed the same way and bounded by
/// the same sixty seconds. Ferroan's frame cannot ask, so four pushes fill it,
/// three of them through [`Scene::note_group_powers`] and the fourth through
/// [`Scene::note_group_powers_revalidated`], because the fourth is a response and
/// the other three are not:
///
/// - the region's arrival fetch of `config.groups.memberships(agent)`, carried
///   in the `ViewerLink` posted with [`super::TerrainFrame::attach`]
///   (`ferroan-region`'s `circuit_dispatch.rs` 767–779, 894–897);
/// - a role change, through
///   [`super::TerrainFrame::set_delete_rights`]'s `Inbound::DeleteRights` push
///   (`frame/inbound.rs` 1449);
/// - the (386) `AgentDataUpdateRequest`'s own read, through
///   [`super::TerrainFrame::group_powers_updated`] — the pin's `SendDataUpdate`
///   fills its cache as a side effect of the lookup it makes anyway
///   (`GroupsModule.cs` 1608–1650), and this is the same side effect. It always
///   lands, because nothing asked for it: it is what the service said when the
///   region read it for the reply, and it is newer than any copy the frame holds;
/// - a revalidation a check asked for when it found this copy past
///   [`GROUP_POWERS_MAX_AGE`] ([`Scene::ask_group_powers`]), through
///   [`super::TerrainFrame::group_powers_revalidated`]. It lands only on the copy
///   whose generation the job carried, because a push may have replaced the copy
///   inside the fetch and that push is the newer answer.
///
/// The entry dies with its viewer: the departure path removes it beside the
/// presence, as [D203](../../../../docs/decisions/D203-the-sit-claims-map.md)
/// does for the sit claims. What none of the four covers is a change no push
/// reaches — the pin forgets an entry per agent through `ForgetAgent`
/// (`RemoteConnectorCacheWrapper.cs` 137) on every group and role change, and
/// Ferroan's notifier is P5.31b (Q770) — which is the revalidation's share: it
/// bounds the gap at one cache life instead of leaving it open until relog.
/// [D-Q876](../../../../docs/decisions/D-Q876-group-powers-copy-age.md) names
/// what is left.
pub(super) struct GroupPowersCopy {
    /// Group id to the powers the service answered.
    memberships: HashMap<Uuid, u64>,
    /// When the push that filled this copy landed.
    taken: Instant,
    /// Which write stamped this copy, the stand-in for the pin's cache-key hold
    /// (Q876's third review round, second finding).
    ///
    /// [`Scene::group_powers_generation`] issues one more every time a copy is
    /// written and this is the number it was issued with, so two copies for one
    /// agent never carry the same number and a revalidation job
    /// ([`GroupPowersJob`]) names the copy it was asked for. The pin needs no
    /// such number because `m_ActiveRequests` (`RemoteConnectorCacheWrapper.cs`
    /// 52) holds the key from before the fetch to after its `Put` (385–387,
    /// 396–405), so only one answer is ever in flight for one agent and an older
    /// fetch can never overwrite a newer one; Ferroan's frame posts the ask and
    /// serves the copy while it is out (D39) and the region's (386) handler
    /// fetches on its own, so the tie has to be carried instead.
    ///
    /// Always one or more: zero is the counter's "no copy yet" value and no
    /// copy is ever written with it.
    generation: u64,
    /// Tests only: an age added to the copy's elapsed time, so a case can put a
    /// copy past [`GROUP_POWERS_MAX_AGE`] without rewinding an absolute
    /// `Instant`. A rewind cannot be relied on: `Instant::now().checked_sub(by)`
    /// answers `None` on a host whose monotonic clock is younger than `by` — a
    /// freshly booted machine included — and a case that rewound would then fail
    /// with no defect in the code under test. Production never writes it, so the
    /// age the bound compares is the copy's own elapsed time and nothing else.
    #[cfg(test)]
    age_offset: Duration,
    /// Whether the age readout has already gone out for this entry, so a
    /// stale copy reports once and not on every check that reads it. The
    /// counter behind `refuse` still takes every report; this stops the log
    /// line from repeating on a hot path.
    reported: AtomicBool,
    /// Whether a revalidation for this entry is already out, the stand-in for
    /// the pin's `m_ActiveRequests` set (`RemoteConnectorCacheWrapper.cs` 52):
    /// a read that finds a fetch running for its key starts none, so this holds
    /// one job per agent per cache life and not one per check. Cleared by
    /// [`Scene::note_group_powers`], which replaces the entry, and by
    /// [`Scene::note_group_powers_failed`], which is the pin's `finally` at
    /// 400–405 releasing the key after a fetch that answered nothing.
    asked: AtomicBool,
    /// Whether the revalidation this entry asked for failed and nothing has
    /// replaced the entry since (Q876's third review round, first finding).
    ///
    /// The pin serves no entry it has purged. `ExpiringCacheOS` removes one past
    /// its expiry on the cache's own interval (`ExpiringCacheOS.cs` 115–144, the
    /// removal at 129–130), and the read that then finds the key gone adds it to
    /// `m_ActiveRequests` and runs the fetch (`RemoteConnectorCacheWrapper.cs`
    /// 378–396): a delegate that throws leaves nothing `Put` (397), the `finally`
    /// at 400–405 releases the key and the exception leaves
    /// `GetAgentGroupMemberships`, so `GroupsModule.GetMembershipData` (933–940)
    /// answers null and `IsGroupMember` (537–542) refuses. An outage therefore
    /// costs the group rights the service has not renewed since it began, and
    /// not the grant it handed out before.
    ///
    /// Ferroan's frame cannot fetch (D39), so the copy stands in for the entry
    /// and the mark is what stops it: [`Scene::group_powers_copy`] answers
    /// nothing for an entry carrying it. Set only by
    /// [`Scene::note_group_powers_failed`] and only on a copy already past
    /// [`GROUP_POWERS_MAX_AGE`] — the state a read asks from — and cleared by
    /// either write that replaces the entry whole: [`Scene::note_group_powers`]
    /// or an answering revalidation, since a failure is scoped to one generation.
    failed: AtomicBool,
}

impl GroupPowersCopy {
    /// How far past its stamp this copy is, the age [`GROUP_POWERS_MAX_AGE`]
    /// bounds and both readers of that bound compare against.
    ///
    /// The test arm adds [`Self::age_offset`], the reason that field exists: a
    /// case cannot rewind an absolute `Instant` on a host younger than the rewind
    /// (`Instant::now().checked_sub(by)` answers `None`), so it would fail with
    /// no defect in the code under test. Production never writes the offset, so
    /// the age production compares is the copy's own elapsed time.
    fn age(&self) -> Duration {
        #[cfg(not(test))]
        let age = self.taken.elapsed();
        #[cfg(test)]
        let age = self.taken.elapsed() + self.age_offset;
        age
    }
}

impl Scene {
    /// A copy stamped now, with the generations and marks a fresh entry carries.
    ///
    /// Both doors that write a copy go through here, so a push and a landing
    /// refresh stamp the entry identically and neither can leave a mark or a test
    /// age behind on the copy it replaces: the pin's `Put` overwrites
    /// `memberships-<AgentID>` whole (`RemoteConnectorCacheWrapper.cs` 397) and
    /// so does this.
    fn fresh_group_powers_copy(&mut self, memberships: &HashMap<Uuid, u64>) -> GroupPowersCopy {
        GroupPowersCopy {
            memberships: memberships.clone(),
            taken: Instant::now(),
            generation: self.next_group_powers_generation(),
            #[cfg(test)]
            age_offset: Duration::ZERO,
            reported: AtomicBool::new(false),
            asked: AtomicBool::new(false),
            failed: AtomicBool::new(false),
        }
    }

    /// One more generation for this scene's copies, the number the next copy
    /// written carries ([`Self::group_powers_generation`]).
    ///
    /// The counter is never reset, which is what carries the tie across a relog:
    /// a departure drops the copy and the re-attach stamps one above every
    /// generation already issued, so a revalidation that was in flight when the
    /// viewer left cannot land on the copy they come back with.
    fn next_group_powers_generation(&mut self) -> u64 {
        self.group_powers_generation += 1;
        self.group_powers_generation
    }

    /// The region's group-service answer for one viewer, from a push that asked
    /// for nothing (Q876).
    ///
    /// Three callers, and together with [`Self::note_group_powers_revalidated`]
    /// they are Ferroan's whole refresh — listed on [`GroupPowersCopy`] above:
    /// the attach that carries the arrival's fetch of
    /// `config.groups.memberships(agent)`, the `Inbound::DeleteRights`
    /// [`super::TerrainFrame::set_delete_rights`] posts, the door a role change
    /// reaches (`frame/inbound.rs` 1449), and the (386) data update's own read
    /// through [`super::TerrainFrame::group_powers_updated`]. An agent with no
    /// open viewer is not stored, which matches the rights push's own guard —
    /// that arm drops the rights when the viewer is gone — so a copy never
    /// outlives the viewer it was pushed for. The attach calls this after the
    /// insert for the same reason.
    ///
    /// Every push replaces the entry whole and issues a fresh generation, so a
    /// relogin and a push both re-stamp `taken` and clear `asked` and `failed`,
    /// and a revalidation that was in flight across either is superseded: its job
    /// carries the generation of the copy it asked for and the new copy does not.
    pub(super) fn note_group_powers(&mut self, agent: Uuid, memberships: &HashMap<Uuid, u64>) {
        if !self.viewers.contains_key(&agent) {
            return;
        }
        let copy = self.fresh_group_powers_copy(memberships);
        self.group_powers.insert(agent, copy);
    }

    /// A revalidation's answer, landing only on the copy that asked for it
    /// (Q876).
    ///
    /// The pin has no such condition, because it has no such race: the fetch
    /// holds its cache key in `m_ActiveRequests` from before the delegate call to
    /// after the `Put` (`RemoteConnectorCacheWrapper.cs` 385–387, 396–405), so
    /// nothing else writes the entry while it is out and the answer is always the
    /// newest thing the service has said. Ferroan's frame posts the ask and keeps
    /// serving the copy while the fetch runs (D39), and the region's (386)
    /// handler reads the service on its own and pushes what it got, so a push can
    /// land inside the flight, and this method is the finding that answers it.
    /// The tie is not safe because the push is the newer answer: two independent
    /// reads land in delivery order, not in the order the service was asked, so a
    /// push that read earlier and landed later wins. D-Q876 records the residual.
    ///
    /// So the job carries the generation of the copy it was asked for
    /// ([`GroupPowersJob`]) and this writes only while the copy still carries
    /// it. A mismatch means the copy was replaced since the ask, by a push or by
    /// a refresh that landed first, and the answer is dropped: the frame keeps
    /// the copy that stands, whose replacing write already cleared `asked`, so
    /// the next read past the age asks again. Dropping is the safe direction for
    /// the half the pin's key hold also covers; for its mirror, where the push
    /// read earlier, it is not, and D-Q876 names that residual.
    ///
    /// No viewer guard is needed here and none is wanted, for a stronger reason
    /// than the push's: a departure drops the copy, so a refresh for an agent who
    /// has left finds nothing to match and the generation test drops it. That is
    /// the relog half of the tie, and [`Self::next_group_powers_generation`] is
    /// what makes it hold.
    pub(super) fn note_group_powers_revalidated(
        &mut self,
        agent: Uuid,
        generation: u64,
        memberships: &HashMap<Uuid, u64>,
    ) {
        let superseded = match self.group_powers.get(&agent) {
            None => true,
            Some(copy) => copy.generation != generation,
        };
        if superseded {
            return;
        }
        let copy = self.fresh_group_powers_copy(memberships);
        self.group_powers.insert(agent, copy);
    }

    /// A revalidation whose fetch failed (Q876).
    ///
    /// The pin's `finally` removes the key from `m_ActiveRequests` whether the
    /// delegate answered or threw (`RemoteConnectorCacheWrapper.cs` 400–405) and
    /// never writes the entry it was fetching for, so the next read past the
    /// age fetches again. This is the same two halves, and the second is the one
    /// a region's outage turns on: the mark goes, so the next read asks again
    /// rather than waiting out a cache life, and the entry is marked, so a read
    /// that finds it past the age answers nothing. The pin's own answer to a
    /// fetch that threw is no membership at all — the purged entry is a miss
    /// (`ExpiringCacheOS.cs` 129–130), the miss runs the fetch (378–396), the
    /// throw leaves nothing `Put` (397), and the exception reaches
    /// `GroupsModule.GetMembershipData` (933–940) as null.
    ///
    /// The generation test is the whole of the guard, and it replaces the age
    /// test this method used to carry. A push that landed after the ask went out
    /// has replaced the entry with a fresher one and issued a new generation, so
    /// marking that would refuse group rights the service did answer for; the age
    /// test said the same thing indirectly, because a push re-stamps `taken` and
    /// so a replaced copy was never past the age either. The generation is exact
    /// where the age was a proxy, and it covers the case the age could not: a
    /// viewer who left and came back inside the flight, whose new copy is fresh
    /// whatever the clock says.
    ///
    /// No viewer guard is needed here and none is wanted: an entry exists only
    /// for an agent with an open viewer, so a failure for an agent who has left
    /// finds nothing to clear and the departure has already dropped the entry.
    pub(super) fn note_group_powers_failed(&mut self, agent: Uuid, generation: u64) {
        let Some(copy) = self.group_powers.get_mut(&agent) else {
            return;
        };
        if copy.generation != generation {
            return;
        }
        copy.asked.store(false, Ordering::Release);
        copy.failed.store(true, Ordering::Release);
    }

    /// The memberships one viewer's copy holds, or `None` when it holds none.
    ///
    /// The read-out of the copy the four pushes above fill, collected into a
    /// `BTreeMap` so an answer is ordered and printable rather than hashed. The
    /// field stays private: this is the only reading of it outside this file,
    /// and it goes out as a copy and not as a borrow, because the answer
    /// crosses the frame thread's channel.
    ///
    /// It reads the entry's own contents and nothing else, so a copy a failed
    /// revalidation marked still reads back what it holds: the mark answers the
    /// gates, through [`Self::group_powers_copy`], and not this seam.
    ///
    /// It has one caller and that caller is [`super::Request::GroupPowersSeen`],
    /// which exists to serve it. The copy is the scene's own, the gates that
    /// read it are private and no production answer carries it, so a region
    /// test cannot see its own delivery land without a door: `ferroan-region`'s
    /// (386) handler tests read the post back through
    /// [`super::TerrainFrame::group_powers_seen`], which is that door's frame
    /// half.
    /// [`Self::age_group_powers`] is the in-crate half of the same need and is
    /// the one that stays behind `cfg(test)`.
    pub(super) fn group_powers_memberships(&self, agent: Uuid) -> Option<BTreeMap<Uuid, u64>> {
        self.group_powers.get(&agent).map(|copy| {
            copy.memberships
                .iter()
                .map(|(group, powers)| (*group, *powers))
                .collect()
        })
    }

    /// Ask the region to fetch this viewer's memberships again (Q876).
    ///
    /// The pin's read blocks until its fetch answers, so an expired entry
    /// renews itself on the check that found it expired
    /// (`RemoteConnectorCacheWrapper.cs` 396, `GetAgentGroupMemberships`'s
    /// `firstCall` branch) and no second fetch runs for the same agent while one
    /// is out (`m_ActiveRequests`, 52, held at 385–387 and released in the
    /// `finally` at 400–405; a reader that loses the race sleeps 50 ms and loops,
    /// 407–408).
    /// Ferroan's frame thread does no I/O (D39) and its check may not block, so
    /// the ask leaves the frame as a [`GroupPowersJob`] on the queue bounded by
    /// [`GROUP_POWERS_JOBS`] and `copy.asked` is the stand-in for the pin's set:
    /// the first reader past the age posts and every reader until an answer
    /// lands does not, which is what keeps the queue at one job per agent.
    ///
    /// The job carries `copy.generation` as well as the agent, because the mark
    /// bounds how many fetches are out and not which of them may land: a push
    /// that replaces the copy inside the flight must supersede the answer, and
    /// the answer can only be told apart from a newer one by the number of the
    /// copy it was asked for ([`Self::note_group_powers_revalidated`]). The
    /// generation is read off the copy the mark belongs to, so the two can never
    /// disagree about which copy this ask is for.
    ///
    /// A full queue drops the job, clears the mark and reports
    /// `region.group-powers-jobs`: the copy keeps answering exactly as
    /// [`Self::group_powers_copy`] serves it, and the next read past the age asks
    /// again — which is the pin's own shape, its reader retrying on the next call
    /// after a failed fetch. That retry is why the report is `refuse` alone and
    /// carries no second `log::warn`: a full queue is reached by sixteen agents
    /// all stale at once and every one of them reads every frame, so an
    /// unthrottled line here would be a log flood, while `refuse` rate-limits its
    /// own line per id and keeps the counter. A closed queue — no worker holds
    /// the receiver — leaves the mark set rather than posting on every read, and
    /// the copy keeps answering and reporting its age. Neither is a wrong the pin
    /// makes, because the pin has no "queue full" and no "no worker": its reader
    /// is the fetcher.
    fn ask_group_powers(&self, agent: Uuid, copy: &GroupPowersCopy) {
        if copy.asked.swap(true, Ordering::AcqRel) {
            return;
        }
        match self.group_powers_tx.try_send(GroupPowersJob {
            agent,
            generation: copy.generation,
        }) {
            Ok(()) => {}
            Err(TrySendError::Full(_)) => {
                copy.asked.store(false, Ordering::Release);
                refuse(
                    REGION_GROUP_POWERS_JOBS,
                    Kind::Hard,
                    GROUP_POWERS_JOBS as u64,
                    (GROUP_POWERS_JOBS as u64).saturating_add(1),
                    "group powers revalidation",
                );
            }
            // No worker holds the receiver, so no revalidation can come. The
            // mark stays set: posting on every read would spend a frame's time
            // on a channel that cannot take it, and the copy is answering and
            // reporting its age either way.
            Err(TrySendError::Closed(_)) => {}
        }
    }

    /// The copy the service slot reads for one agent, or `None` when this
    /// agent has no open viewer or no push has landed for it — the answer the
    /// pin gives when `GroupsModule` is null (549–550), which is also what an
    /// absent entry means here.
    ///
    /// A copy past [`GROUP_POWERS_MAX_AGE`] still answers and reports once, and
    /// asks the region for a fresh one
    /// ([D-Q876](../../../../docs/decisions/D-Q876-group-powers-copy-age.md)) —
    /// until a revalidation for it failed, which marks the entry and makes the
    /// next read past the age answer nothing, the pin's own answer to a fetch
    /// that threw after its entry was purged.
    fn group_powers_copy(&self, agent: Uuid) -> Option<&HashMap<Uuid, u64>> {
        let copy = self.group_powers.get(&agent)?;
        let age = copy.age();
        if age >= GROUP_POWERS_MAX_AGE {
            if !copy.reported.swap(true, Ordering::AcqRel) {
                refuse(
                    REGION_GROUP_POWERS_AGE,
                    Kind::Soft,
                    GROUP_POWERS_MAX_AGE.as_secs(),
                    age.as_secs(),
                    "group powers age",
                );
            }
            // The pin's own renewal point: an entry past its lifetime is removed
            // (`ExpiringCacheOS.cs` 129–130) and the read that finds it gone
            // fetches again (`RemoteConnectorCacheWrapper.cs` 378–396). Ferroan's
            // read cannot fetch, so it asks and serves the copy while the answer
            // is out.
            self.ask_group_powers(agent, copy);
            // A revalidation for this entry failed and nothing has replaced it
            // since, so the copy stands where the pin stands on a purged entry
            // whose fetch threw: no membership, and the group terms refuse —
            // `object_mask`'s `None` arm (`object_permissions.rs` 534) falls to
            // the everyone masks, which is what `GetObjectPermissions` answers
            // when `GroupMemberPowers` returns false at 973. The ask above still
            // went out, which is the bounded retry: one job per agent while the
            // mark holds, the mark released by the failure and by any answer that
            // lands, and the queue still bounded by `GROUP_POWERS_JOBS`.
            if copy.failed.load(Ordering::Acquire) {
                return None;
            }
        }
        Some(&copy.memberships)
    }

    /// The facts every object-permission gate reads for one agent (Q876).
    ///
    /// This is the only place a handler gathers them. Nine of the twelve reach
    /// it inside [`Self::with_target`], which resolves the target, and the
    /// closure between them names the action. One, `can_rez_at`, has no target
    /// and passes `None`. Two resolve their own target or need the facts apart
    /// from a mask — the media write and `allows_permission_change` — and call
    /// the accessors below.
    pub(super) fn permission_facts(&self, agent: Uuid) -> PermissionFacts<'_> {
        PermissionFacts {
            scene: self,
            agent,
            service: self.group_powers_copy(agent),
            carried: None,
        }
    }

    /// The facts for one agent whose group-service answer was fetched for it
    /// off the frame thread and carried back by the caller (Q876's second
    /// review finding).
    ///
    /// The pin asks the service by UUID at check time and reads no presence
    /// for it: `Scene.Inventory.cs` 3498 passes the source part's
    /// `OwnerID` to `PermissionsModule.CanRezObject`, whose group terms at
    /// 1814 and 1816 go through `GroupMemberPowers(groupID, userID, …)` 535
    /// and `GroupsModule.GetMembershipData` 552. A script whose owner logged
    /// out therefore still rez'd on that owner's parcel-group powers at Pin10,
    /// while [`Self::group_powers_copy`] holds data for viewers alone (135–149's
    /// guard) and departure drops the copy (`frame.rs` 14331), so the same call
    /// answered false for an owner who is not in the region.
    ///
    /// This constructor takes the answer as a map the caller already holds and
    /// reads **only** it: the viewer's copy is not a fallback, because a
    /// departed agent has none and a present one may hold one a role change has
    /// not reached ([D-Q876](../../../../docs/decisions/D-Q876-group-powers-copy-age.md)'s
    /// first gap). It also answers no `region.group-powers-age` report, the map
    /// having been read this round trip rather than pushed and aged.
    ///
    /// An empty map is the pin's own null answer: `GroupMemberPowers` answers
    /// false when `GroupsModule` is null (549–550) and when the connector's
    /// fetch fails, so a worker whose fetch errored hands back an empty map and
    /// the gate refuses rather than reading a copy keyed by another agent.
    pub(super) fn permission_facts_carrying<'a>(
        &'a self,
        agent: Uuid,
        carried: &'a BTreeMap<Uuid, u64>,
    ) -> PermissionFacts<'a> {
        PermissionFacts {
            scene: self,
            agent,
            service: None,
            carried: Some(carried),
        }
    }
}

/// The facts one agent's checks read, gathered once (Q876).
///
/// Built by [`Scene::permission_facts`]. It holds the scene and the agent and
/// nothing else: the maps the gates consult are read by reference, so a check
/// neither clones the viewer's membership map — which [`Scene::login_groups`]
/// did on every gate call — nor waits on anything.
pub(super) struct PermissionFacts<'a> {
    scene: &'a Scene,
    agent: Uuid,
    /// The group service's copy for this agent, or `None` when no push has
    /// landed for it. This is the pin's `GroupsModule.GetMembershipData`
    /// answer (552) and the service slot of [`ActionPermissions`].
    service: Option<&'a HashMap<Uuid, u64>>,
    /// A group-service answer fetched for this very agent off the frame thread
    /// and carried back by the caller, which wins over `service` and is read
    /// instead of it rather than after it
    /// ([`Scene::permission_facts_carrying`]). `None` on every viewer path.
    carried: Option<&'a BTreeMap<Uuid, u64>>,
}

impl PermissionFacts<'_> {
    /// The mode the region installed with
    /// [`super::TerrainFrame::set_edit_permissions`].
    ///
    /// Ten of the twelve handlers hardcoded `PermissionMode::Enforce` beside it
    /// and so ignored the region's settings entirely, `lsl_can_edit` read this
    /// field, and `allows_permission_change` read no mode at all although the
    /// pin answers `m_bypassPermissionsValue` at 1365 before every term of
    /// `CanEditObjectPerms`: a `[Permissions]` section with
    /// `serverside_object_permissions = false` switched the parcel gates off and
    /// left every object gate enforcing.
    pub(super) fn mode(&self) -> PermissionMode {
        self.scene.permission_mode
    }

    /// The console's forced result in bypass mode, true from the pin's
    /// initializer (`PermissionsModule.cs` 81–82) and changed only by the
    /// console (483–485), which Ferroan has not ported.
    pub(super) fn bypass_value(&self) -> bool {
        true
    }

    /// `GroupMemberPowers(groupID, userID, ref powers)` (546–560) for one
    /// group: the group service's answer for this agent, or `None` when no
    /// push has landed for it, which is also the pin's null-`GroupsModule`
    /// answer (549–550). A carried answer is read first and alone.
    pub(super) fn group_powers(&self, group: Uuid) -> Option<u64> {
        if let Some(map) = self.carried {
            return map.get(&group).copied();
        }
        self.service?.get(&group).copied()
    }

    /// The pin's `ActionPermissions` for this agent and target, run through
    /// `body`.
    ///
    /// `target` is the resolved object or `None`; [`ActionPermissions::allows`]
    /// and [`ActionPermissions::can_select`] answer false for `None` and
    /// [`ActionPermissions::can_rez`] reads the parcel instead. The two group
    /// slots are wired from their own source and the action's by-id shape
    /// picks between them, so a handler wires nothing.
    ///
    /// `is_god` is the pin's `sp.IsGod` read at 999 on the presence overload,
    /// taken off the live controller on the viewer's link —
    /// [`GodController::is_god`](crate::GodController::is_god), which
    /// `GodController.cs` 196 moves on every toggle and which
    /// [`Scene::apply_god_mark`] reads the same way (`frame.rs`
    /// 23331–23336, Q858 FIX 3). An agent with no viewer answers false, which
    /// is what 990–991's early return answers before it reads the flag. The
    /// UUID overload's `IsAdministrator` (944) is the `administrator` slot
    /// below, which [`Scene::is_administrator`] answers from the parcel map's
    /// other installed rule; the two are one `StaffGate` in production and two
    /// predicates in the pin's.
    ///
    /// Both slots read the live flag rather than a configuration fold, which is
    /// what this row's two god findings overturned. The god mark used to read a
    /// pushed `DeleteRights.is_god`, and production login leaves that field at
    /// its default (`ferroan-region`'s `circuit_dispatch.rs` 895–897), so the
    /// mark read false in every shipped region and a god's lock lift at 999
    /// never reached a gate. This slot read [`Scene::is_god_mode`] — the rule
    /// the region installs on the parcel map from `StaffGate::is_god_mode`
    /// (`ferroan-region`'s `install_agent_rules`, 321) — which folds the
    /// account level through the two mode keys and so answers what the settings
    /// say about the agent, the arrival flag, and not what the viewer's own
    /// controller says after they toggle. The two agree at arrival and part
    /// company from the first `RequestGodMode`.
    ///
    /// The friends' grant answers from the viewer's
    /// `DeleteRights.friend_roots`, which the region's attach leaves empty and
    /// Q862's packets fill. The pin filters on the object's owner (662–672)
    /// and the set carries a grantee UUID alone, so a grant recorded for one
    /// owner would answer for another's object; that narrowing is
    /// [D-Q876](../../../../docs/decisions/D-Q876-group-powers-copy-age.md)'s
    /// third gap and Q862's to widen. The grantee the engine passes is the
    /// acting agent on the presence and UUID friend arms (969, 1022, 1050,
    /// 1076) and the object's root or part UUID on the two delete overloads
    /// (1275, 1314, TB96), and one set answers both. The hand-rolled closures
    /// this replaced compared the owner against the root's own owner and the
    /// grantee against the root's own UUID, which are always the arguments the
    /// engine passes, so neither comparison ever decided anything.
    pub(super) fn actor<T>(
        &self,
        target: Option<&ActionTarget>,
        body: impl FnOnce(&ActionPermissions<'_>) -> T,
    ) -> T {
        let rights = self.scene.viewers.get(&self.agent);
        // The client-cache slot: `client.IsGroupMember` and
        // `client.GetGroupPowers` (569, 572) read what the viewer's own cache
        // holds, and in Ferroan that is the membership map the region pushed
        // with the rights. `member_powers` filters it by the group, so the
        // entry is the root's group the way the handlers' `membership` read it.
        let cached = rights.map(|viewer| &viewer.link.rights.groups);
        let friends = rights.map(|viewer| &viewer.link.rights.friend_roots);
        // Q876 FIX 3: 999's `sp.IsGod`, off the live controller on the viewer's
        // link and not off the settings rule the region installs, which would
        // answer the arrival flag and miss a toggle (`apply_god_mark` reads it
        // the same way at `frame.rs` 23331–23336). No viewer is the pin's null
        // presence at 990–991, which returns before it reads the flag.
        let is_god = rights.is_some_and(|viewer| viewer.link.god.is_god());
        // The service slot: [`Self::group_powers`] over the copy, so the two
        // readers of the pin's 552 answer the same thing here and at
        // `allows_permission_change`. A carried answer replaces the copy rather
        // than backing it up: the pin's `CanRezObject` group terms read the
        // service by UUID (1814, 1816) and never a viewer's cache, so an answer
        // fetched for this agent is the whole answer (Q876's second review
        // finding).
        let service = self.service;
        let carried = self.carried;
        let service_powers = move |group: Uuid| {
            if let Some(map) = carried {
                return map.get(&group).copied();
            }
            service.and_then(|map| map.get(&group).copied())
        };
        let friend_powers =
            move |grantee: Uuid, _owner: Uuid| friends.is_some_and(|set| set.contains(&grantee));
        let membership = target.and_then(|root| {
            let group = root.root.group_id;
            cached
                .and_then(|map| map.get(&group).copied())
                .map(|powers| (group, powers))
        });
        // The same cache under the addressed part's own group, which is
        // per-part data: `GenerateClientFlags` asks for `task.GroupID`
        // (832) and `CanChangeSelectedState` hands it the selected part
        // (Scene.Permissions.cs 453–457), so selection reads the child's group
        // while the object-wide gates keep the root's, `SceneObjectGroup.GroupID`
        // being `m_rootPart.GroupID` (SceneObjectGroup.cs 688–692) at 1020 and
        // 1028 (Q876's fifth review finding).
        let part_membership = target.and_then(|obj| {
            let group = obj.part.group_id;
            cached
                .and_then(|map| map.get(&group).copied())
                .map(|powers| (group, powers))
        });
        let actor = ActionPermissions {
            agent: self.agent,
            is_god,
            mode: self.scene.permission_mode,
            membership,
            part_membership,
            presence: self.scene.presence_state(self.agent),
            administrator: self.scene.is_administrator(self.agent),
            bypass_value: self.bypass_value(),
            // The region's `allowed_script_editors` value, read off the scene it
            // installed rather than hardcoded: no gate this door serves reads it
            // today, and `scene_script_control.rs` 521 and 574 pass the same
            // one, so a second hardcoded `false` here would be a second answer
            // for one key (Q846, carried through the merge onto main).
            script_editors_admins_only: self.scene.objects.script_editors_admins_only(),
            service_group_powers: &service_powers,
            friend_grant: &friend_powers,
        };
        body(&actor)
    }
}

/// Test-only hooks for the age bound (Q876).
#[cfg(test)]
impl Scene {
    /// Puts one viewer's copy `by` older, so a test can reach the stale path
    /// without waiting for the clock and without rewinding an absolute
    /// `Instant`, which a host younger than `by` cannot do (`Instant::now()`
    /// minus more than it has been up answers `None`; see
    /// `GroupPowersCopy::age_offset`). It also clears the readout latch, so a
    /// test that ages a copy which has already reported still sees one report
    /// and not two.
    ///
    /// It leaves a failure mark alone. Aging a copy does not un-mark one, and a
    /// test that wants the copy serving again posts a fetch that answers: the
    /// mark is the pin's null answer, and a hook that cleared it would let a
    /// case witness a grant no fetch renewed.
    ///
    /// Returns false when the agent has no copy. A test handed false has not
    /// reached the stale path and must say so instead of passing: a battery
    /// that skips silently witnesses nothing.
    pub(super) fn age_group_powers(&mut self, agent: Uuid, by: Duration) -> bool {
        let Some(copy) = self.group_powers.get_mut(&agent) else {
            return false;
        };
        copy.age_offset = by;
        copy.reported.store(false, Ordering::Release);
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The age bound is the pin's own groups-addon cache life, not a number
    /// Ferroan chose. `RemoteConnectorCacheWrapper.cs` 49 sets
    /// `GROUPS_CACHE_TIMEOUT = 1 * 60` and 83 writes every entry with it, so
    /// the constant has to be sixty seconds or the two drift apart.
    #[test]
    fn the_group_powers_age_is_the_pins_own_cache_life() {
        assert_eq!(GROUP_POWERS_MAX_AGE, Duration::from_secs(60));
        assert_eq!(GROUP_POWERS_MAX_AGE.as_secs(), 60);
    }
}
