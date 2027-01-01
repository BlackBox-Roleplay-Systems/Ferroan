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
//   OpenSim-NGC/OpenSim-Tranquillity @ 7dbaf74dd6d4c520d31875b7e37a31fade29323a
// Ferroan changes: Copyright (c) 2026 Ferroan contributors,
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
//! fetch runs per agent at a time, and because the key is held from before the
//! fetch to after its `Put`, an older fetch can never overwrite a newer answer.
//!
//! Ferroan's frame thread does no I/O (D39), so a check cannot fetch. The scene
//! keeps one `GroupPowersCopy` per viewer — the pin's `memberships-<AgentID>`
//! entry, keyed the same way — and the four pushes that fill it are the region's
//! arrival fetch, an `Inbound::DeleteRights` role-change push, the (386)
//! `AgentDataUpdateRequest`'s own read, and the revalidation below. This module
//! is the last of those: when a read finds the copy past
//! `GROUP_POWERS_MAX_AGE` (`frame/scene_permission_facts.rs` 93) the frame
//! posts one [`GroupPowersJob`] here instead of fetching, and the
//! region's `group_powers_drive` worker takes it, reads
//! `GroupsClient::memberships(agent)` — the pin's `GetAgentGroupMemberships`
//! delegate — and posts the answer back through
//! `TerrainFrame::group_powers_revalidated`, carrying the generation of the copy
//! it was asked for so a push that landed inside the fetch supersedes it.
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
//! The queue's depth bounds how many fetches are *out*; the generation bounds
//! which of them may *land*. The pin gets both from one mechanism, because its
//! reader is the fetcher and holds the cache key for the whole flight, so a
//! second producer on the same agent waits instead of posting a second answer.
//! Ferroan's frame posts and serves, and the region's (386) handler fetches on
//! its own, so two answers can be out for one viewer and the older can land
//! after the newer. A copy therefore carries a generation, every write stamps a
//! fresh one, and a job carries the copy's: an answer lands only on the copy
//! that asked for it, which is the pin's "no older `Put` over a newer one"
//! recovered without the key hold (Q876's third review round, second finding).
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
/// The agent used to be the whole job, and the reason it is not any more is the
/// pin's own serialisation: `GetAgentGroupMemberships` keys its cache entry on
/// the agent alone (`RemoteConnectorCacheWrapper.cs` 370) and holds that key in
/// `m_ActiveRequests` (52) from before the fetch to after its `Put` (385–387,
/// 396–405), so a second producer on the same agent sleeps and loops (407–408)
/// instead of posting a second answer and an older fetch can never overwrite a
/// newer one. Ferroan's frame posts the ask and serves the copy while it is out
/// (D39), so its two producers post independently and the tie the pin gets from
/// the key hold has to be carried: [`Self::generation`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct GroupPowersJob {
    /// The viewer whose copy is stale, the key of its `GroupPowersCopy` and of
    /// the pin's `memberships-<AgentID>` entry.
    pub agent: Uuid,
    /// The generation of the copy this job was asked for, which the answer must
    /// carry back and which the frame compares against the copy it finds
    /// ([`Self`] above). `0` is never a copy's generation, because every copy
    /// carries one or more, so a job a test builds as a queue filler can never
    /// have its answer land.
    pub generation: u64,
}
