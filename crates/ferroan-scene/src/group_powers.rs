// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

//! The group service's answer for one viewer, the bounded queue a check past
//! its age rides, and the job the region's worker takes off it (Q876).
//!
//! The pin asks the group service at the moment of the check:
//! `PermissionsModule.GroupMemberPowers` (`Addons/OpenSim.Addons.Groups/
//! PermissionsModule.cs` 546-560 at Pin10 `7dbaf74dd6`) reaches
//! `GroupsModule.GetMembershipData` (552), which is the addon's connector call
//! and which the addon's own cache serves for `GROUPS_CACHE_TIMEOUT = 1 * 60`
//! seconds (`RemoteConnectorCacheWrapper.cs` 49, written at 83, turned into
//! milliseconds by `ExpiringCacheOS.cs` 168-170 and clamped upward to that
//! cache's 30000 ms purge floor at 184). An expired entry is removed
//! (`ExpiringCacheOS.cs` 129-130) and the next read fetches again
//! (`RemoteConnectorCacheWrapper.cs` 396, the `firstCall` branch of
//! `GetAgentGroupMemberships` at 366-408), while a read that finds a fetch
//! already out for the same key starts none: `m_ActiveRequests` (52) holds the
//! key, the winner adds it at 385-387 and removes it in a `finally` at
//! 400-405 whether the fetch answered or threw, and a loser sleeps 50 ms and
//! loops (407-408).
//! So the pin's copy is never older than sixty seconds and never more than one
//! fetch runs per agent at a time.
//!
//! Ferroan's frame thread does no I/O (D39), so a check cannot fetch. The scene
//! keeps one `GroupPowersCopy` per viewer — the pin's `memberships-<AgentID>`
//! entry, keyed the same way — and the four pushes that fill it are the region's
//! arrival fetch, an `Inbound::DeleteRights` role-change push, the (386)
//! `AgentDataUpdateRequest`'s own read, and the revalidation below. This module
//! is the last of those: when a read finds the copy past
//! `GROUP_POWERS_MAX_AGE` (`frame/scene_permission_facts.rs` 89) the frame
//! posts one [`GroupPowersJob`] here instead of fetching, and the
//! region's `group_powers_drive` worker takes it, reads
//! `GroupsClient::memberships(agent)` — the pin's `GetAgentGroupMemberships`
//! delegate — and posts the answer back through
//! `TerrainFrame::group_powers_updated`.
//!
//! The queue's depth is the pin's one-fetch-per-key rule turned into a bound.
//! The pin needs no queue because its read blocks until the fetch answers; the
//! frame's read does not block, so without a depth every stale check would
//! spawn a fetch. [`GROUP_POWERS_JOBS`] is that depth, the same sixteen every
//! other region worker queue carries, and the per-copy mark the frame sets
//! before posting is `m_ActiveRequests`: a second read while one revalidation
//! is out posts nothing, so the queue holds at most one job per agent and the
//! bound is reached only by sixteen agents all stale at once.
//!
//! A full queue drops the job and reports `region.group-powers-jobs`
//! (docs/limits/): the copy keeps answering, exactly as the age bound serves it,
//! and the mark is cleared so the next read past the age posts again. A closed
//! queue — no worker holds the receiver, a region whose group revalidation was
//! never started — leaves the mark set rather than posting on every read, and
//! the copy keeps answering and reporting its age. Neither is a wrong the pin
//! makes: the pin's own reader blocks, so it has no "queue full" and no
//! "no worker" answer, and Ferroan's two are both the stale copy it would have
//! been serving from cache anyway.

use uuid::Uuid;

/// Revalidations the group-powers queue holds, untaken (Q876).
///
/// The depth every other region worker queue carries
/// ([`OWNER_NAME_JOBS`](crate::owner_names::OWNER_NAME_JOBS),
/// [`ACCOUNT_JOBS`](crate::name_requests::ACCOUNT_JOBS), `NOTECARD_JOBS`), and
/// its own bound for the reason those rows give for their own: a second
/// producer on a shared queue would stale that row's recorded arithmetic, which
/// D-Q790 puts out of this row's reach. Its own shape is what makes the depth
/// small in practice — one job per agent per cache life, so sixteen is sixteen
/// agents whose copies all went stale together and not a flood from one.
pub const GROUP_POWERS_JOBS: usize = 16;

/// One viewer whose group-service copy has reached its age and is waiting for
/// the region to fetch it again (Q876).
///
/// The agent is the whole job: the pin's `GetAgentGroupMemberships` keys its
/// cache entry on the agent alone (`RemoteConnectorCacheWrapper.cs` 370), and
/// the frame holds the copy the answer replaces, so the worker needs no
/// correlation id and no copy of what it is refreshing. The answer comes back
/// through `TerrainFrame::group_powers_updated`
/// naming the same agent.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct GroupPowersJob {
    /// The viewer whose copy is stale, the key of its `GroupPowersCopy` and of
    /// the pin's `memberships-<AgentID>` entry.
    pub agent: Uuid,
}
