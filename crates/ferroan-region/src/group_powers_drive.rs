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

//! The region's group-powers worker (Q876): one task drains the queue a
//! permission check posts onto when it finds a viewer's copy of the group
//! service's answer past its age, reads the service again for that viewer, and
//! posts the answer back through [`TerrainFrame::group_powers_revalidated`],
//! carrying the generation of the copy the job named.
//!
//! The pin needs no such worker. `PermissionsModule.GroupMemberPowers`
//! (`Source/OpenSim.Region.CoreModules/World/Permissions/PermissionsModule.cs`
//! 546-560 at Pin10 `7dbaf74dd6d4c520d31875b7e37a31fade29323a`) reaches
//! `GroupsModule.GetMembershipData` (552) and blocks on it inside the check, and
//! the addon's own cache serves that call for
//! `GROUPS_CACHE_TIMEOUT = 1 * 60` seconds
//! (`RemoteConnectorCacheWrapper.cs` 49, written at 83): an entry past its
//! lifetime is removed (`ExpiringCacheOS.cs` 129-130) and the read that finds it
//! gone fetches again on the spot (`RemoteConnectorCacheWrapper.cs` 396,
//! `GetAgentGroupMemberships`'s `firstCall` branch), with `m_ActiveRequests` (52)
//! stopping a second fetch for the same agent while one is out. Ferroan's frame
//! thread does no I/O (D39) and its check may not block, so the frame posts the
//! agent instead and serves the stale copy while the answer is out — which is
//! what [`ferroan_scene::group_powers`] bounds, and what
//! [D-Q876](../../../docs/decisions/D-Q876-group-powers-copy-age.md) decides.
//!
//! The read is `GroupsClient::memberships`, the pin's
//! `GetAgentGroupMemberships` delegate over `GroupsModule.GetMembershipData` for
//! every group the agent holds, and it is the same call the region's arrival
//! walk makes (`circuit_dispatch.rs` 767–779), so the copy a revalidation
//! refreshes is keyed and shaped exactly as the copy the arrival filled.
//!
//! The answer carries the job's generation back and the frame drops it when the
//! copy no longer carries that generation (Q876's third review round, second
//! finding). The pin has no such condition, because its read *is* the fetch and
//! holds the cache key for the whole flight (`m_ActiveRequests`, 52, held at
//! 385-387 and released at 400-405), so nothing else can write the entry while
//! this worker's fetch runs; Ferroan's frame posts the ask and keeps serving the
//! copy, and the region's (386) handler reads the service on its own and pushes
//! what it got, so a push can land inside this flight and supersede this one.
//! That is the direction the tie covers: a revocation the push carried is not
//! undone. It orders deliveries, not reads; D-Q876's fourth gap names the mirror.
//!
//! A failed fetch posts `None`, which is the pin's `finally` at 400-405: the key
//! leaves `m_ActiveRequests` whether the delegate answered or threw, the entry
//! it was fetching for is never written, and the next read past the age fetches
//! again. The frame's half of that is `Scene::note_group_powers_failed`
//! (`frame/scene_permission_facts.rs`), which clears the copy's mark so the next
//! read asks again and marks the copy, so a read that finds it past its age
//! answers nothing until a fetch answers. The second half is the pin's own
//! answer and not a Ferroan harshness: an entry the cache purged is a miss, the
//! miss runs the fetch, a delegate that throws leaves nothing written
//! (`RemoteConnectorCacheWrapper.cs` 378-397), and the exception reaches
//! `GroupsModule.GetMembershipData` (933-940) as null, so an outage costs the
//! group rights the service has not renewed since it began and not the grant it
//! handed out before.
//!
//! One task, so one fetch at a time, and the queue's slot frees when `recv`
//! takes the job: a region whose group service is slow parks every queued
//! revalidation behind it, which costs freshness and not correctness, because the
//! copy each job would have refreshed is still being served. The serial drain is
//! Ferroan's bound and the shape [`crate::account_drive`] and
//! [`crate::script_rez_drive`] run; overlapping the fetches would put a task on
//! the region per stale viewer, which D6 does not allow.
//!
//! Shutdown aborts the task, as it aborts the copy, rez and account workers: a
//! fetch in flight is abandoned and its answer never lands, which leaves the
//! frame's mark set and the copy answering its own age — the pin's own case when
//! its handler thread dies mid-fetch.

use std::collections::BTreeMap;
use std::sync::Arc;

use ferroan_scene::TerrainFrame;
use ferroan_scene::group_powers::GroupPowersJob;
use tokio::sync::mpsc::Receiver;
use uuid::Uuid;

use crate::groups::GroupsClient;

/// Spawn the one group-powers worker. The inbox comes from
/// [`TerrainFrame::group_powers_inbox`] and `groups` is the region's groups
/// client — the same one the arrival walk reads and the script-rez worker carries
/// the owner's memberships through.
pub fn spawn(
    frame: Arc<TerrainFrame>,
    inbox: Receiver<GroupPowersJob>,
    groups: GroupsClient,
) -> tokio::task::JoinHandle<()> {
    tokio::spawn(async move { run(frame, inbox, groups).await })
}

async fn run(frame: Arc<TerrainFrame>, mut inbox: Receiver<GroupPowersJob>, groups: GroupsClient) {
    while let Some(job) = inbox.recv().await {
        let answer = memberships(&groups, job.agent).await;
        if let Err(error) = frame.group_powers_revalidated(job.agent, job.generation, answer) {
            // The frame is stopped, so there is no scene left to refresh and no
            // copy left to leave stale: the post is dropped and the worker goes
            // on to the queue's next job, of which there will not be one.
            tracing::warn!(
                "ferroan-region: the group-powers answer for {} was not posted: {error}",
                job.agent
            );
        }
    }
}

/// One viewer's memberships, split from the drain loop so a test can drive it
/// without a frame, as [`crate::account_drive`]'s `lookup` is.
///
/// `Some` is the pin's answered cache write and `None` its failed fetch: the two
/// are not the same answer at the frame, because `None` clears the copy's
/// in-flight mark and lets the next read ask again
/// (`RemoteConnectorCacheWrapper.cs` 400-405's `finally`) and marks the copy, so
/// a read past its age answers nothing until a fetch does, while `Some` replaces
/// the entry, re-stamps it and clears that mark. Either way the frame lands it
/// only on the copy whose generation the job carried, because a push may have
/// replaced the copy inside this fetch and that push is the newer answer. A
/// region with no groups connector answers `Some` with an empty map, which is
/// `GroupsModule` null at `PermissionsModule.cs` 549–550 and the pin's own null
/// for a check.
async fn memberships(groups: &GroupsClient, agent: Uuid) -> Option<BTreeMap<Uuid, u64>> {
    match groups.memberships(agent).await {
        Ok(rows) => Some(rows),
        Err(error) => {
            tracing::warn!(
                "ferroan-region: the groups service failed for {agent}: {error}; the pin's \
                 GetAgentGroupMemberships throws and writes nothing, so the frame releases its \
                 one-fetch mark, asks again on the next read past its age and serves nothing \
                 after that until a fetch answers"
            );
            None
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A region with no groups connector answers the pin's null: an empty map,
    /// which is `GroupsModule` null at `PermissionsModule.cs` 549–550 and not a
    /// failure. The distinction matters at the frame, where `Some(empty)`
    /// replaces the copy and re-stamps it while `None` clears the mark and asks
    /// again — a region with no connector must not be asked again forever.
    #[tokio::test]
    async fn a_region_with_no_connector_answers_the_pins_empty_map() {
        let groups = GroupsClient::default();
        assert!(
            !groups.registered(),
            "the shipped default registers no connector, which is the branch under test"
        );
        let answer = memberships(&groups, Uuid::from_u128(0x876_1001)).await;
        assert_eq!(
            answer,
            Some(BTreeMap::new()),
            "GroupsClient::memberships answers an empty map for Source::None (groups.rs 382-384)"
        );
    }

    /// A connector that cannot be reached answers `None`, the pin's failed
    /// fetch: `RemoteConnectorCacheWrapper` never writes its entry when the
    /// delegate throws (396-397) and removes the in-flight key in the `finally`
    /// at 400-405 either way, so the frame keeps the memberships it has and asks
    /// again on the next read past the age rather than replacing them with an
    /// empty one — and stops serving them past that age, because an entry the
    /// cache purged and a fetch that threw returns no membership at all.
    #[tokio::test]
    async fn a_connector_that_cannot_be_reached_answers_none() {
        let groups = unreachable_groups();
        assert!(
            groups.registered(),
            "the remote connector answered its gates, so the read is the one that fails"
        );
        let answer = memberships(&groups, Uuid::from_u128(0x876_1002)).await;
        assert_eq!(
            answer, None,
            "a refused connect is the pin's thrown delegate"
        );
    }

    /// A frame with one viewer attached, which is what leaves the arrival's own
    /// copy behind: `Scene::note_group_powers`' viewer guard stores it, and on a
    /// default `DeleteRights` what it stores is empty. The arrival's packets are
    /// not what the cases below read.
    async fn attached_frame(agent: Uuid) -> Arc<TerrainFrame> {
        let frame = Arc::new(TerrainFrame::start_without_map().expect("a frame"));
        let feed = frame.new_feed();
        let link = ferroan_scene::ViewerLink {
            feed: Arc::clone(&feed),
            seeds_sent: Arc::new(std::sync::atomic::AtomicBool::new(false)),
            circuit_open: Arc::new(std::sync::atomic::AtomicBool::new(true)),
            look: Arc::new(ferroan_scene::AvatarLook {
                outfit: Default::default(),
                first_name: "First".to_owned(),
                last_name: "Last".to_owned(),
                title: String::new(),
                visual_params: vec![1],
                texture: vec![4],
                height: 1.9,
                hover: 0.0,
            }),
            teleport_flags: Arc::new(std::sync::atomic::AtomicU32::new(1 << 7)),
            rights: ferroan_scene::DeleteRights::default(),
            god: ferroan_scene::GodController::default(),
        };
        frame.attach(agent, link).unwrap().wait().await.unwrap();
        frame
    }

    /// One viewer's copy, read back through the frame's own door.
    ///
    /// The read is a later request than the worker's post on the frame's FIFO
    /// channel, so its answer says the post was served first and no wait of its
    /// own is needed.
    async fn copy_of(frame: &TerrainFrame, agent: Uuid) -> Option<BTreeMap<Uuid, u64>> {
        frame
            .group_powers_seen(agent)
            .expect("the frame is running")
            .wait()
            .await
            .expect("the read is answered")
    }

    /// The worker's own two halves are on the tested path (Q876).
    ///
    /// The two cases above call [`memberships`], the helper the drain loop is
    /// built from, and the scene's cases answer the frame's request with a post
    /// they build themselves, so nothing reached [`run`]: deleting the fetch or
    /// the post-back inside it left every test in the workspace green. These two
    /// drive `run` over a real frame. The first hands it one job naming the copy
    /// that asked, against a groups client that answers the pin's empty map, and
    /// reads the copy back: the group the push wrote is gone and nothing else
    /// replaced it, so both the fetch and the post-back ran.
    ///
    /// The generation is counted and not read, because no public seam carries
    /// it: `Scene::next_group_powers_generation` pre-increments a scene-wide
    /// counter from zero, a fresh frame's arrival write is its 1 and the push
    /// below is its 2. That count is the one figure here no assertion witnesses:
    /// the assertion before the worker runs reads the copy's memberships and not
    /// its generation, so a fresh frame whose arrival had stamped twice would
    /// still pass it and then drop this job's answer for a generation the copy
    /// no longer carries. The count is of the writes above this job and not a
    /// measured value, and the message below names both readings of a red.
    #[tokio::test]
    async fn the_worker_fetches_the_answer_and_posts_it_onto_the_copy_that_asked() {
        let agent = Uuid::from_u128(0x876_2001);
        let frame = attached_frame(agent).await;
        let pushed = BTreeMap::from([(Uuid::from_u128(0xea57), 7u64)]);
        frame.group_powers_updated(agent, pushed.clone()).unwrap();
        assert_eq!(
            copy_of(&frame, agent).await,
            Some(pushed.clone()),
            "the (386) push did not land, so nothing below witnesses the worker"
        );

        let (tx, rx) = tokio::sync::mpsc::channel(1);
        tx.send(GroupPowersJob {
            agent,
            generation: 2,
        })
        .await
        .unwrap();
        drop(tx);
        run(Arc::clone(&frame), rx, GroupsClient::default()).await;

        assert_eq!(
            copy_of(&frame, agent).await,
            Some(BTreeMap::new()),
            "the worker neither read the service nor posted what it read: the copy \
             still carries the group the push wrote, and `GroupsClient::default` \
             answers the pin's empty map for Source::None (groups.rs 382-384). \
             The other reading is the generation literal above: the copy may \
             carry a generation 2 does not name, because the arrival's stamp \
             count is counted and not read back"
        );
    }

    /// A job whose generation the copy has moved past lands nothing (Q876's
    /// third review round, second finding).
    ///
    /// The worker still fetches and still posts, and the frame drops the answer,
    /// which is the whole of the tie: a (386) push that landed while this fetch
    /// was out supersedes it, and letting this one replace the copy would undo a
    /// revocation the push carried and restart the sixty-second lifetime on top
    /// of it. That the push carries the newer answer is not decided here — the
    /// tie orders deliveries and not reads, and D-Q876's fourth gap names the
    /// mirror — and this case does not turn on it. The job names 1, the
    /// generation the arrival's copy carried before the push superseded it, so
    /// the case is red whichever write above it moved the counter to. With the
    /// tie gone the copy comes back empty and this is red.
    #[tokio::test]
    async fn a_job_naming_a_superseded_generation_lands_nothing() {
        let agent = Uuid::from_u128(0x876_2002);
        let frame = attached_frame(agent).await;
        let pushed = BTreeMap::from([(Uuid::from_u128(0xea57), 7u64)]);
        frame.group_powers_updated(agent, pushed.clone()).unwrap();

        let (tx, rx) = tokio::sync::mpsc::channel(1);
        tx.send(GroupPowersJob {
            agent,
            generation: 1,
        })
        .await
        .unwrap();
        drop(tx);
        run(Arc::clone(&frame), rx, GroupsClient::default()).await;

        assert_eq!(
            copy_of(&frame, agent).await,
            Some(pushed),
            "an answer whose generation the copy no longer carries landed on it"
        );
    }

    /// A groups client whose remote connector points at a port nothing listens
    /// on. `remote_memberships` turns the connect error into `Err`
    /// (`groups.rs`), which is one of the two arms this seam maps: a refused
    /// connect, a reset, a non-200 and an undecodable body all land here, so an
    /// ephemeral port another process has taken in the meantime cannot change
    /// the answer.
    fn unreachable_groups() -> GroupsClient {
        let listener = std::net::TcpListener::bind((std::net::Ipv4Addr::LOCALHOST, 0))
            .expect("an ephemeral port");
        let port = listener.local_addr().expect("its address").port();
        drop(listener);
        let mut config = ferroan_config::Config::default();
        config.set("Groups", "Module", "Groups Module V2");
        config.set(
            "Groups",
            "ServicesConnectorModule",
            "Groups Remote Service Connector",
        );
        config.set("Groups", "Enabled", "true");
        config.set(
            "Groups",
            "GroupsServerURI",
            &format!("http://127.0.0.1:{port}"),
        );
        GroupsClient::from_config(&config).expect("the remote connector answers its gates")
    }
}
