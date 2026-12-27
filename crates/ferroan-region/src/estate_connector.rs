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
//   Source/OpenSim.Region.CoreModules/World/Estate/EstateConnector.cs
//     (the class 41–223: the five sends 56–142, `SendToEstate` 144–189,
//     `Call` 191–222)
//   Source/OpenSim.Region.CoreModules/World/Estate/EstateModule.cs
//     (the known-covenant record: `RegionLoaded` 115–130, `SetLocalCovenant`
//     190–204; the triggers 164–184, 206–214, 216–237)
//   Source/OpenSim.Server.Base/ServerUtils.cs (`BuildQueryString` 355–414)
//   Source/OpenSim.Framework/WebUtil.cs (`MakeRequest` 1227–1313,
//     `GetNewGlobalHttpClient` 278–302)
//   Source/OpenSim.Services.Interfaces/IGridService.cs (the `ServerURI`
//     getter and setter 150–179, the `GridRegion` dictionary constructor
//     326–409)
//   Source/OpenSim.Services.Connectors/Grid/GridServicesConnector.cs
//     (`GetRegionByUUID` 219–249)
//   Source/OpenSim.Region.Framework/Scenes/Scene.cs (`GetEstateRegions`
//     6310–6317)
//   OpenSim-NGC/OpenSim-Tranquillity @ 7dbaf74dd6d4c520d31875b7e37a31fade29323a
// Ferroan changes: Copyright (c) 2026 Ferroan contributors,
// SPDX-License-Identifier: MIT

//! The estate connector: the region's outward half of the estate (Q725,
//! P5.17c).
//!
//! [`EstateConnector`] (`EstateConnector.cs` 41–223 at Pin10
//! `7dbaf74dd6`) is what a region posts to the estate's OTHER regions when
//! something here changed: the five forms `teleport_home_one_user`,
//! `teleport_home_all_users`, `update_covenant`, `update_estate` and
//! `estate_message` (56–142), each carrying the configured token, each
//! resolved through `SendToEstate` (144–189) against the estate's region list
//! and posted to `{ServerURI}estate` by `Call` (191–222). This module is that
//! shape in Ferroan: one connector per region, built in `stage_estate` when
//! `[Estates]` is on and the token is set, holding the region's id, the frame,
//! the `m_knownCovenants` record and the bounded queue; the worker half holds
//! the token, the grid client, the estate pool, the scope, this region's own
//! dedup url and one [`reqwest::Client`].
//!
//! # The queue, and what the brief asked for
//!
//! The pin bounds nothing on this path: `SendUpdateCovenant` hands its post to
//! `Util.FireAndForget` per call (93–104, a thread per post, no cap) and the
//! other four post on the caller's own thread through `SendToEstate`'s serial
//! `foreach` (177–188). Ferroan keeps one bounded queue per region
//! (`estate.post-queue`, 16 jobs — the `region_info_write` and
//! `region.response-jobs` shape) drained by ONE long-lived worker, rule 4's
//! "no detached task per call"; the brief's "one slow region does not hold up
//! the others" is met inside a job — the posts of one send run concurrently
//! (`tokio::task::JoinSet`, every post joined before the next job is taken,
//! the `object_cross.rs` discipline). A full queue refuses the send with the
//! `estate.post-queue` readout, a warning and the structured error
//! [`EstateConnectorError`]; the trigger's own write — the covenant save, the
//! flag write, the local delivery — has already landed and stays landed.
//!
//! # The triggers
//!
//! Four surfaces raise a send, mirroring `EstateModule`'s three event handlers
//! (164–184, 206–214, 216–237): the covenant write worker's per-id save
//! ([`EstateConnector::on_region_info_change`]), the estate flag write's cap
//! and UDP completions ([`EstateConnector::on_estate_info_change`]), and the
//! estate message's blue-box raise after its local delivery
//! ([`EstateConnector::on_estate_message`]). The two teleport-home sends are
//! raised by Q726's viewer raises, [`crate::estate::EstateHandler::raise_home_one`]
//! and [`crate::estate::EstateHandler::raise_home_all`], which the circuit
//! dispatch arm calls instead of an event firing: one posts the prey no local
//! scene took (278), the other posts every estate region after its own root walk
//! (311). The receive side adds no second delivery: the `/estate` route (Q663)
//! stays the one receiver, and its `SetLocalCovenant` arm records the known
//! covenant through [`EstateConnector::record_local_covenant`] when the frame's
//! bool is true — the `m_knownCovenants` write `EstateModule.cs` 200–201 makes,
//! and what keeps the ping-pong down (A posts, B records, B's own later trigger
//! dedups).
//!
//! # Bounds and divergences
//!
//! Two bounds are new here and each holds its own limit file:
//! `estate.post-queue` (16 jobs) and `estate.post-reply-bytes` (65,536,
//! against the pin's 250 MB buffer, whose overflow lands in `Call`'s catch
//! anyway). The 30 s POST deadline is the pin's own value
//! (`GetNewGlobalHttpClient` 278–302), not a new bound; the target count is
//! bounded by the existing `estate.list-rows` through `load_estate_by_id`'s
//! refused-not-truncated read. [docs/found/Q725.md](../../../docs/found/Q725.md)
//! records every divergence in one place: the queue against `FireAndForget`,
//! the concurrent posts against the serial walk, the reply bound, the
//! tokenless-no-connector rule, the no-op local reload leg, the
//! admission-time known record, and the encoder question the fixture settles.

use std::collections::{HashMap, HashSet};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use ferroan_db::Pool;
use ferroan_diag::{self, ESTATE_POST_QUEUE, ESTATE_POST_REPLY_BYTES, Kind};
use ferroan_http::{Field, FieldMap, FormOptions, HttpError, post_form_with_client_text};
use ferroan_scene::{TerrainFrame, load_estate_by_id, open_create_pool};
use tokio::sync::mpsc;
use uuid::Uuid;

use crate::config::RegionConfig;
use crate::grid::GridClient;

/// The send queue's depth, jobs not bytes (`estate.post-queue`). The depth the
/// sibling estate and response queues use.
const POST_QUEUE: usize = 16;
/// One POST's reply bound (`estate.post-reply-bytes`), against the pin's
/// 250 MB `MaxResponseContentBufferSize` (`WebUtil.cs` 278–302, the bound at
/// 298). The estate answer is the pin's `BoolResult` XML — the recorded
/// answers in `fixtures/estate-handler/cases.json` run about a hundred bytes.
const POST_REPLY_BYTES: usize = 65_536;
/// One POST's deadline, the pin's own value: `MakeRequest`'s default `-1`
/// answers `timeout > 0 ? timeout : 30000` (`WebUtil.cs` 278–302 at the pin).
const POST_TIMEOUT: Duration = Duration::from_secs(30);

/// One admitted send: the queue's job. The variant names the pin's send method
/// and carries the values its form is built from (`EstateConnector.cs`
/// 56–142); [`job_fields`] turns one into the pin's `Dictionary` in its
/// insertion order.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum SendJob {
    /// `SendUpdateCovenant` (79–107): the covenant a region-info write landed.
    UpdateCovenant { estate_id: u32, covenant: Uuid },
    /// `SendUpdateEstate` (109–128): an estate flag write landed.
    UpdateEstate { estate_id: u32 },
    /// `SendEstateMessage` (130–142): the estate message the blue-box raise
    /// produced, with the sender's id and name as the packet gave them.
    EstateMessage {
        estate_id: u32,
        from_id: Uuid,
        from_name: String,
        message: String,
    },
    /// `SendTeleportHomeOneUser` (56–66): the prey's id. Raised by
    /// [`crate::estate::EstateHandler::raise_home_one`] for a prey no local
    /// scene took.
    TeleportHomeOneUser { estate_id: u32, prey: Uuid },
    /// `SendTeleportHomeAllUsers` (68–77). Raised by
    /// [`crate::estate::EstateHandler::raise_home_all`] after its root walk.
    TeleportHomeAllUsers { estate_id: u32 },
}

impl SendJob {
    /// The estate every form of this job carries (the `EstateID` field, 62–136).
    fn estate_id(&self) -> u32 {
        match self {
            Self::UpdateCovenant { estate_id, .. }
            | Self::UpdateEstate { estate_id }
            | Self::EstateMessage { estate_id, .. }
            | Self::TeleportHomeOneUser { estate_id, .. }
            | Self::TeleportHomeAllUsers { estate_id } => *estate_id,
        }
    }
}

/// The form's `METHOD` value (`EstateConnector.cs` 59, 71, 82, 112, 133).
fn method_of(job: &SendJob) -> &'static str {
    match job {
        SendJob::UpdateCovenant { .. } => "update_covenant",
        SendJob::UpdateEstate { .. } => "update_estate",
        SendJob::EstateMessage { .. } => "estate_message",
        SendJob::TeleportHomeOneUser { .. } => "teleport_home_one_user",
        SendJob::TeleportHomeAllUsers { .. } => "teleport_home_all_users",
    }
}

/// What a trigger hears when the connector cannot take the send. Both shapes
/// are structured errors the caller logs and carries on from: the trigger's own
/// write has already landed by the time the send is refused, so the refusal
/// costs the estate's knowledge of the change, not the change itself.
#[derive(Debug, thiserror::Error)]
pub enum EstateConnectorError {
    /// The queue holds its [`POST_QUEUE`] jobs (`estate.post-queue`). The send
    /// is not made, and the known-covenant record does not land either, so the
    /// next trigger of the same change sends it (docs/found/Q725.md,
    /// divergence 16).
    #[error("the estate send queue is full; the send was refused under estate.post-queue")]
    QueueFull,
    /// The worker is gone — a shutdown, not a bound, so no readout: the diag
    /// catalog's ids are sizes, and this is the connector's own life. The
    /// `frame.rs` `enqueue_response` Closed arm answers the same shape.
    #[error("the estate send worker is gone; the send was dropped")]
    WorkerGone,
}

/// One region's estate connector: the trigger-side half. The worker-side
/// pieces live in [`SendContext`], owned by the one worker, so when the route
/// and the circuit dispatch let go of the connector the channel closes and the
/// worker ends with it — no self-referential `Arc`, no task outliving the
/// region.
pub struct EstateConnector {
    /// This region's id: the known-covenant key (`EstateModule.cs` 120–121,
    /// 176–179, 200–201).
    region_id: Uuid,
    /// The frame the triggers read the live model from, where the pin reads
    /// its scene's live fields (`EstateModule.cs` 176, 183, 213, 222).
    frame: Arc<TerrainFrame>,
    /// `m_knownCovenants` (`EstateModule.cs` 120–121, 176–179, 200–201): the
    /// covenant this region's settings are known to carry, so a trigger for a
    /// change that is already known sends nothing. One process is one region,
    /// so the map holds one live entry — the receive side records this region's
    /// id too, and a stale entry for a region that left is overwritten or
    /// ignored, as the pin's is (its `RemoveRegion` 132–141 drops the entry).
    known: Mutex<HashMap<Uuid, Uuid>>,
    /// The bounded queue's send half (`estate.post-queue`).
    jobs: mpsc::Sender<SendJob>,
}

impl EstateConnector {
    /// Build the connector when `[Estates]` is on and the token is set. `None`
    /// in three cases: the module is off, no token is configured — a tokenless
    /// region posts a form every pin receiver refuses (the token compare at
    /// `EstateRequestHandler.cs` 90–93 is the first thing it does), so it posts
    /// nothing rather than burn the queue and the reply bound on a certainty;
    /// or the HTTP client would not build. A store that will not open is not a
    /// `None`: the connector runs without a pool, which is the pin's null data
    /// service (`Scene.cs` 6310–6317) — the empty region list, no posts — and
    /// warns.
    ///
    /// The pool is opened once and held for the worker's life, the Q689
    /// precedent [`open_create_pool`] documents. The one `reqwest::Client` is
    /// the analogue of the pin's shared global handler with its per-call
    /// client (`WebUtil.cs` 278–302: the pool is shared, the 30 s deadline is
    /// per call); [`reqwest::Client`] is cloneable and owns its pool, so the
    /// worker clones it per post the way the pin's per-call client borrows the
    /// shared one.
    pub async fn build(config: &RegionConfig, frame: Arc<TerrainFrame>) -> Option<Arc<Self>> {
        if !config.estates.enabled {
            return None;
        }
        let token = config.estates.token.clone()?;
        let http = match reqwest::Client::builder().timeout(POST_TIMEOUT).build() {
            Ok(http) => http,
            Err(error) => {
                tracing::warn!(
                    "ferroan-region: the estate connector's HTTP client was not built: {error}; this region's changes will not reach the estate"
                );
                return None;
            }
        };
        let pool = match (config.estate_store.as_deref(), config.estate_kind) {
            (Some(connection), Some(kind)) => match open_create_pool(connection, kind).await {
                Ok(pool) => pool,
                Err(error) => {
                    tracing::warn!(
                        "ferroan-region: the estate connector's store was not opened: {error}; the estate's region lists will not be read"
                    );
                    None
                }
            },
            _ => None,
        };
        let (jobs, inbox) = mpsc::channel(POST_QUEUE);
        let connector = Arc::new(Self {
            region_id: config.id,
            frame,
            known: Mutex::new(HashMap::new()),
            jobs,
        });
        // The seed (`RegionLoaded` 120–121): the covenant the model carries at
        // load is known, so the first region-info trigger does not send it
        // again. `build` runs after the model is installed; a frame that
        // answers no read leaves the map empty and the first trigger sends the
        // covenant once more, with the warn inside [`Self::live_model`].
        connector.seed().await;
        // The one long-lived worker (docs/found/Q725.md: rule 4's shape, the
        // `object_cross.rs` worker). The handle is not held because nothing
        // cancels the worker: it ends when the connector drops and the inbox
        // closes, and [`run_job`] joins every post of every job before
        // returning, so no task is in flight at the close.
        tokio::spawn(run_send_worker(
            inbox,
            SendContext {
                token,
                grid: GridClient::new(config),
                pool,
                scope_id: config.scope_id,
                region_id: config.id,
                own_dedup_url: format!("{}:{}", config.external_host, config.http_bind.port()),
                http,
            },
        ));
        Some(connector)
    }

    /// `EstateModule.OnRegionInfoChange` (164–184): a region-info write landed
    /// and the estate's other regions must hear of the covenant. The known
    /// dedup (176–179) makes the per-id raises of a multi-id covenant change
    /// no-ops after the first, the way the pin's `SetLocalCovenant` (200–201)
    /// notes the write before the next trigger runs. The dead `m_InInfoUpdate`
    /// guard (170) is not ported: the only writes to it in the pin are
    /// `= false` (`EstateRequestHandler.cs` 110, 132), so it never fires.
    pub async fn on_region_info_change(&self) -> Result<(), EstateConnectorError> {
        let Some((covenant, estate_id)) = self.live_model().await else {
            return Ok(());
        };
        if self.known_lock().get(&self.region_id) == Some(&covenant) {
            return Ok(());
        }
        // The record lands after the admission, not before it as
        // `SetLocalCovenant` (200–201) does unconditionally: a refusal that
        // still recorded would lose the send until the next covenant change
        // (docs/found/Q725.md, divergence 16). The pin has no queue to refuse;
        // here the record still precedes the post, as the pin's does. The
        // triggers run serially on the write worker, so the check and the
        // record cannot interleave with each other; the receive side's record
        // can interleave, exactly as the pin's two lock acquisitions (176–179,
        // 200–201) allow, and last-writer-wins is the pin's outcome too.
        self.enqueue(SendJob::UpdateCovenant {
            estate_id,
            covenant,
        })?;
        self.known_lock().insert(self.region_id, covenant);
        Ok(())
    }

    /// `EstateModule.OnEstateInfoChange` (206–214): an estate flag write landed
    /// and the estate's other regions must reload their estate data. The pin's
    /// `SendUpdateEstate` reloads every local scene of the estate first
    /// (119–123); Ferroan's local leg is a **no-op**, and the reason is
    /// persistence (docs/found/Q725.md, divergence 5): Q716's flag writes apply
    /// to the live model and write no estate row, so a reload would read the
    /// stale row and clobber the flags just written. The dead `m_InInfoUpdate`
    /// guard (212) is not ported.
    pub async fn on_estate_info_change(&self) -> Result<(), EstateConnectorError> {
        let Some(estate_id) = self.live_estate_id().await else {
            return Ok(());
        };
        self.enqueue(SendJob::UpdateEstate { estate_id })
    }

    /// `EstateModule.OnEstateMessage` (216–237): the estate message the
    /// blue-box raise produced, posted after the local delivery ran. The
    /// receive-side route action is the local leg and does not re-post — the
    /// pin's handler calls the dialog module directly (224–233) and never fires
    /// the event — so this is the one post. The dead `m_InInfoUpdate` guard
    /// (235) is not ported.
    pub async fn on_estate_message(
        &self,
        from_id: Uuid,
        from_name: &str,
        message: &str,
    ) -> Result<(), EstateConnectorError> {
        let Some(estate_id) = self.live_estate_id().await else {
            return Ok(());
        };
        self.enqueue(SendJob::EstateMessage {
            estate_id,
            from_id,
            from_name: from_name.to_owned(),
            message: message.to_owned(),
        })
    }

    /// `SendTeleportHomeOneUser` (56–66): the form for Q726's prey-local
    /// raiser (`OnEstateTeleportOneUserHomeRequest` 239–279, which posts only
    /// when the prey was not on a local scene) —
    /// [`crate::estate::EstateHandler::raise_home_one`], the only caller.
    pub fn send_teleport_home_one_user(
        &self,
        estate_id: u32,
        prey: Uuid,
    ) -> Result<(), EstateConnectorError> {
        self.enqueue(SendJob::TeleportHomeOneUser { estate_id, prey })
    }

    /// `SendTeleportHomeAllUsers` (68–77): the form for Q726's raiser
    /// (`OnEstateTeleportAllUsersHomeRequest` 281–312, which posts
    /// unconditionally at 311) — [`crate::estate::EstateHandler::raise_home_all`],
    /// the only caller.
    pub fn send_teleport_home_all_users(&self, estate_id: u32) -> Result<(), EstateConnectorError> {
        self.enqueue(SendJob::TeleportHomeAllUsers { estate_id })
    }

    /// The receive side's record (`EstateModule.SetLocalCovenant` 200–201, run
    /// from `EstateRequestHandler.UpdateCovenant` 260): the `/estate` route
    /// wrote the covenant locally, so the known map notes it and this region's
    /// own later region-info trigger does not send it back — what keeps the
    /// ping-pong down. The frame's bool gates the call: a refused or failed
    /// write noted nothing, and nothing is noted here.
    pub fn record_local_covenant(&self, covenant: Uuid) {
        self.known_lock().insert(self.region_id, covenant);
    }

    /// `RegionLoaded`'s seed (`EstateModule.cs` 115–130, the known record at
    /// 120–121): the covenant this region's settings carry at load is known to
    /// the estate, so the first region-info trigger does not send it again.
    async fn seed(&self) {
        if let Some((covenant, _estate_id)) = self.live_model().await {
            self.known_lock().insert(self.region_id, covenant);
        }
    }

    /// The live model's (covenant, estate id), where the pin's handlers read
    /// them off the scene (`EstateModule.cs` 176 and 183, 213, 222) rather than
    /// off a value the caller carries. `None` warns and drops the send: a frame
    /// that answers no read is stopped or broken, and the write that raised the
    /// trigger already landed.
    async fn live_model(&self) -> Option<(Uuid, u32)> {
        let Ok(pending) = self.frame.region_info_state() else {
            tracing::warn!(
                "ferroan-region: the estate connector could not read the live model; the frame is stopped"
            );
            return None;
        };
        match pending.wait().await {
            Ok((model, _scripts)) => Some((model.settings.covenant, model.estate.estate_id)),
            Err(error) => {
                tracing::warn!(
                    "ferroan-region: the estate connector could not read the live model: {error}"
                );
                None
            }
        }
    }

    /// The estate id off the live model (213, 222).
    pub(crate) async fn live_estate_id(&self) -> Option<u32> {
        self.live_model()
            .await
            .map(|(_covenant, estate_id)| estate_id)
    }

    /// The known map's lock. The map holds uuids only, so a panicking holder
    /// cannot leave it inconsistent, and the lock recovers from the poison
    /// rather than propagate a panic through a trigger's `?`.
    fn known_lock(&self) -> std::sync::MutexGuard<'_, HashMap<Uuid, Uuid>> {
        self.known
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
    }

    /// One job into the bounded queue, the `frame.rs` `enqueue_response`
    /// shape. Full answers the `estate.post-queue` refusal — the readout, the
    /// warning and the structured error — and the caller's known record does
    /// not land, so the next trigger of the same change sends it. Gone answers
    /// the error without the readout: a worker that cannot be reached is a
    /// shutdown, not a bound.
    fn enqueue(&self, job: SendJob) -> Result<(), EstateConnectorError> {
        match self.jobs.try_send(job) {
            Ok(()) => Ok(()),
            Err(mpsc::error::TrySendError::Full(job)) => {
                ferroan_diag::refuse(
                    ESTATE_POST_QUEUE,
                    Kind::Hard,
                    POST_QUEUE as u64,
                    POST_QUEUE as u64 + 1,
                    "estate-connector",
                );
                tracing::warn!(
                    "ferroan-region: the estate send queue is full; the {} for estate {} was refused under estate.post-queue",
                    method_of(&job),
                    job.estate_id()
                );
                Err(EstateConnectorError::QueueFull)
            }
            Err(mpsc::error::TrySendError::Closed(job)) => {
                tracing::warn!(
                    "ferroan-region: the estate send worker is gone; the {} for estate {} was dropped",
                    method_of(&job),
                    job.estate_id()
                );
                Err(EstateConnectorError::WorkerGone)
            }
        }
    }
}

/// The worker-side pieces, owned by the one long-lived worker: the token every
/// form carries, the grid client the targeting walks, the estate pool, the
/// region's scope and id, the dedup url this region's own rows resolve to, and
/// the HTTP client every post borrows.
struct SendContext {
    token: String,
    grid: GridClient,
    pool: Option<Pool>,
    scope_id: Uuid,
    region_id: Uuid,
    own_dedup_url: String,
    http: reqwest::Client,
}

/// The worker loop: one job at a time, every post of a job joined before the
/// next is taken. There is nothing to reap at the close — [`run_job`] drains
/// its own set — so the inbox closing ends the worker, and the connector
/// dropping closes the inbox.
async fn run_send_worker(mut inbox: mpsc::Receiver<SendJob>, context: SendContext) {
    while let Some(job) = inbox.recv().await {
        run_job(&context, &job).await;
    }
}

/// One admitted send: the targeting (`SendToEstate` 144–189), then the
/// per-region posts (`Call` 191–222). The form is built once per job and shared
/// by every post as an `Arc`: the pin builds the dictionary once per send
/// (56–142) and each `Call` re-encodes the same values (193), so the bytes are
/// identical per target and one allocation is carried, not one per target.
async fn run_job(context: &SendContext, job: &SendJob) {
    let Some(targets) = target(context, job).await else {
        return;
    };
    let fields = Arc::new(job_fields(&context.token, job));
    let mut posts = tokio::task::JoinSet::new();
    for url in targets {
        let http = context.http.clone();
        let fields = Arc::clone(&fields);
        // 185 discards `Call`'s answer, so the worker discards `post_one`'s.
        posts.spawn(async move {
            let _ = post_one(http, url, fields).await;
        });
    }
    // Every post finishes — or dies at its 30 s deadline — before the next job
    // is taken, so one slow region does not hold up the others' jobs either.
    // `join_all` drains the set before this returns, so no task outlives the job
    // and the set is one per job, not one per region.
    //
    // The queue depth does not bound this set's size, and the frame's crossing
    // bound is not the precedent: `object_cross`'s set holds one task per
    // crossing, so the frame's bound reaches it, while one job here fans out to
    // one post per target. The posts in flight are therefore the estate's region
    // list, bounded only by `estate.list-rows` through `target`'s
    // refused-not-truncated read. The pin posts them one at a time (177–188);
    // the concurrency is divergence (2) in docs/found/Q725.md and not an
    // unregistered one.
    posts.join_all().await;
}

/// `SendToEstate`'s targeting (144–189): the estate's region list from the
/// store, then [`walk`] over it. `None` is the pin's every early return — no
/// pool (the null data service), no row, an empty list (167–168), or every row
/// skipped — and means no posts.
async fn target(context: &SendContext, job: &SendJob) -> Option<Vec<String>> {
    let estate_id = job.estate_id();
    // The pin's `(int)EstateID` cast (146): an id above `i32::MAX` wraps
    // negative, the store's `WHERE EstateID = ?` finds no row, and the walk
    // ends at the zero count. Ferroan reads no row either rather than querying
    // the wrapped value against its unsigned column.
    if i32::try_from(estate_id).is_err() {
        return None;
    }
    walk(context, estate_regions(context, estate_id).await?).await
}

/// The walk over one estate's region list (152–188), split from [`target`] so a
/// row can drive it over a list it builds. Only the store's answer reaches
/// here, and Ferroan creates or migrates that store nowhere — its schema is the
/// C# services' own — so a seeded store would mean a fifth private copy of the
/// DDL, beside [`estate_regions`]'s read, to witness a walk that takes a
/// `Vec<Uuid>` and nothing else from the database.
async fn walk(context: &SendContext, mut regions: Vec<Uuid>) -> Option<Vec<String>> {
    let mut done: HashSet<String> = HashSet::new();
    // The local leg (152–165): one process is one scene, one region id. The
    // removal takes the first occurrence, as `List.Remove` does; a duplicate
    // id behind it stays and is skipped by the dedup below, the way the pin's
    // `done` skips the "older regs with same url lost in dbs" rows (the
    // comment at 161). A region that is not in the list seeds nothing, as the
    // pin's `if (regions.Contains(...))` gates the `done.Add` (157–163).
    if let Some(position) = regions.iter().position(|id| *id == context.region_id) {
        regions.remove(position);
        done.insert(context.own_dedup_url.clone());
    }
    if regions.is_empty() {
        return None;
    }
    // The walk (177–188). The pin's `gridService == null` return (172–174) has
    // no Ferroan case: [`GridClient`] is always built from the config's grid
    // server uri. The scope is the base scene's (`baseScene.RegionInfo.ScopeID`,
    // 170–171), which the connector seeded from the config — the base scene is
    // this region's own scene.
    let mut targets = Vec::new();
    for region_id in regions {
        let server = match context
            .grid
            .region_server_by_uuid(context.scope_id, region_id)
            .await
        {
            Ok(Some(server)) => server,
            // The connector's null (179–180): a miss, an empty reply or a cell
            // the `GridRegion` constructor throws on skips the row, and adds
            // nothing to `done`.
            Ok(None) => continue,
            // A transport failure: the pin's `GetRegionByUUID` catches every
            // exception and answers null (`GridServicesConnector.cs`
            // 232–248), so the row is skipped the same way.
            Err(error) => {
                tracing::debug!(
                    "ferroan-region: the estate connector could not read a region row: {error}"
                );
                continue;
            }
        };
        // The url the dedup set holds (182–186): the plain
        // `ExternalHostName + ":" + HttpPort` concatenation, no IPv6 brackets.
        let url = server.dedup_url();
        if done.contains(&url) {
            continue;
        }
        done.insert(url.clone());
        // `region.ServerURI + "estate"` (203–205). The `ServerURI` always ends
        // in `/` — the getter builds with one and the setter guarantees one —
        // except the empty-cell row, whose `"/"` makes this a relative URL the
        // request refuses: the pin's `MakeRequest` throws on it and `Call`'s
        // catch answers false (216–219), the discarded verdict alike.
        targets.push(format!("{}estate", server.server_uri));
    }
    if targets.is_empty() {
        return None;
    }
    Some(targets)
}

/// The estate's region list (`Scene.GetEstateRegions`, `Scene.cs`
/// 6310–6317): the store's read, bounded by `estate.list-rows` and
/// refused-not-truncated inside [`load_estate_by_id`]. No pool is the pin's
/// null data service — the empty list — and no row is an empty estate. A store
/// failure warns and drops the job: the pin's `GetEstateRegions` throws and
/// the walk ends, `SendUpdateCovenant`'s `FireAndForget` catch logging the
/// warning (99–103) where Ferroan's queue refusal warning does not apply.
async fn estate_regions(context: &SendContext, estate_id: u32) -> Option<Vec<Uuid>> {
    let pool = context.pool.as_ref()?;
    match load_estate_by_id(pool, estate_id).await {
        Ok(Some(stored)) => Some(stored.regions),
        Ok(None) => Some(Vec::new()),
        Err(error) => {
            tracing::warn!(
                "ferroan-region: the estate connector could not read the estate's regions: {error}"
            );
            None
        }
    }
}

/// One region's POST (`Call`, 191–222): the form is already built, the reply
/// bound is `estate.post-reply-bytes`, the deadline is the pin's 30 s. What it
/// answers is `Call`'s own `bool` — the verdict at 210–211 when a non-empty
/// reply came back, and `false` on the empty reply (213–214) and on either
/// failure shape (216–219), which is where 191–222 falls through to its
/// `return false` at 221 alike. The worker discards it, as 185 discards
/// `Call`'s answer; it is returned rather than dropped inside here so a row can
/// tell a reply that was read from one the bound refused, the two answering
/// `false` and `true` respectively only when the read happens.
async fn post_one(http: reqwest::Client, url: String, fields: Arc<FieldMap>) -> bool {
    let options = FormOptions::checked(POST_TIMEOUT, POST_REPLY_BYTES);
    match post_form_with_client_text(&http, &url, &fields, options).await {
        Ok(reply) => {
            if reply.is_empty() {
                // 213–214: the empty answer is a debug line, not an error.
                tracing::debug!("ferroan-region: the estate connector received an empty reply");
                false
            } else {
                call_verdict(&reply)
            }
        }
        Err(HttpError::Limit { .. }) => {
            // The pin's 250 MB overflow throws inside the read and lands in
            // the same catch (216–219); the bound changes the readout and not
            // the answer (docs/found/Q725.md, divergence 3).
            ferroan_diag::refuse(
                ESTATE_POST_REPLY_BYTES,
                Kind::Hard,
                POST_REPLY_BYTES as u64,
                POST_REPLY_BYTES as u64 + 1,
                "estate-connector",
            );
            tracing::debug!(
                "ferroan-region: the estate connector caught an exception contacting a remote region: the reply passed the estate.post-reply-bytes bound"
            );
            false
        }
        Err(error) => {
            // 216–219: a transport, status or url failure is a debug line in
            // the pin, and the answer is the discarded false either way.
            tracing::debug!(
                "ferroan-region: the estate connector caught an exception contacting a remote region: {error}"
            );
            false
        }
    }
}

/// `Call`'s verdict (210–211): `reply.IndexOf("true",
/// StringComparison.InvariantCultureIgnoreCase) > 0` — strictly greater, so a
/// reply whose first `true` sits at index 0 answers false. The pin's own
/// receiver never produces that (the `BoolResult` XML's declaration comes
/// first), so the quirk is latent; it is reproduced rather than fixed because a
/// fix would change what a future pin receiver answering a bare `true` gets
/// (docs/found/Q725.md). The lowercasing stands in for the invariant culture's
/// ignore-case compare over these four ASCII letters: a match the culture finds
/// at index 0 starts the reply with `true` case-insensitively, and the lowered
/// find puts it at 0 too — no Unicode character simple-folds to `t` but `T` and
/// `t`, and lowering never inserts letters, so the two indexes agree. The
/// verdict is discarded either way, as 185 discards it.
fn call_verdict(reply: &str) -> bool {
    reply
        .to_lowercase()
        .find("true")
        .is_some_and(|index| index > 0)
}

/// One send's form: the pin's `Dictionary` in its insertion order, which
/// `ServerUtils.BuildQueryString` (355–414) walks and the wire carries. Every
/// value is a scalar, so the List arm (365–376) and the JSON arm (377–396)
/// never run; `METHOD` and `TOKEN` come first in all five (59–134).
fn job_fields(token: &str, job: &SendJob) -> FieldMap {
    let mut fields = FieldMap::new();
    fields.insert("METHOD".to_owned(), Field::Str(method_of(job).to_owned()));
    fields.insert("TOKEN".to_owned(), Field::Str(token.to_owned()));
    match job {
        // 82–86: CovenantID before EstateID.
        SendJob::UpdateCovenant {
            estate_id,
            covenant,
        } => {
            fields.insert("CovenantID".to_owned(), Field::Str(covenant.to_string()));
            fields.insert("EstateID".to_owned(), Field::Str(estate_id.to_string()));
        }
        // 112–116.
        SendJob::UpdateEstate { estate_id } => {
            fields.insert("EstateID".to_owned(), Field::Str(estate_id.to_string()));
        }
        // 133–139: EstateID, FromID, FromName, Message.
        SendJob::EstateMessage {
            estate_id,
            from_id,
            from_name,
            message,
        } => {
            fields.insert("EstateID".to_owned(), Field::Str(estate_id.to_string()));
            fields.insert("FromID".to_owned(), Field::Str(from_id.to_string()));
            fields.insert("FromName".to_owned(), Field::Str(from_name.clone()));
            fields.insert("Message".to_owned(), Field::Str(message.clone()));
        }
        // 59–64: EstateID before PreyID.
        SendJob::TeleportHomeOneUser { estate_id, prey } => {
            fields.insert("EstateID".to_owned(), Field::Str(estate_id.to_string()));
            fields.insert("PreyID".to_owned(), Field::Str(prey.to_string()));
        }
        // 71–75.
        SendJob::TeleportHomeAllUsers { estate_id } => {
            fields.insert("EstateID".to_owned(), Field::Str(estate_id.to_string()));
        }
    }
    fields
}

/// A connector with no worker over it: the inbox is held by the caller, so the
/// queue's contents are observable and a full queue stays full. This module's
/// own rows use it, and so do the wiring rows in the modules that hand a
/// connector to a handler, a cap or a worker — those assert the trigger fired
/// by reading the job off the inbox, which needs no grid, no store and no
/// listener. The trigger side is the real one; only the worker is absent.
#[cfg(test)]
pub(crate) fn connector_with(
    frame: Arc<TerrainFrame>,
    region_id: Uuid,
) -> (Arc<EstateConnector>, mpsc::Receiver<SendJob>) {
    let (jobs, inbox) = mpsc::channel(POST_QUEUE);
    let connector = Arc::new(EstateConnector {
        region_id,
        frame,
        known: Mutex::new(HashMap::new()),
        jobs,
    });
    (connector, inbox)
}

#[cfg(test)]
mod tests {
    use super::*;
    use ferroan_scene::region_info::EstateInfo;

    /// The form rows the pin's five sends build, in the insertion order each
    /// method writes (`EstateConnector.cs` 56–142). The key order is the wire's
    /// order — `BuildQueryString` (355–414) walks the dictionary in insertion
    /// order — and the values are the pin's: `uint.ToString()` ids, the
    /// configured token, the packet's two text fields.
    ///
    /// Each case carries the `METHOD` value its method writes as a literal read
    /// at the pin — 59, 71, 82, 112 and 133 — and the row compares against that
    /// literal. [`method_of`] is what this row tests, so comparing the field to
    /// `method_of`'s own answer would pass on a wrong literal in either place;
    /// the literal is the only expectation here that comes from outside the code.
    #[test]
    fn the_five_forms_carry_the_pin_s_field_order() {
        let token = "secret";
        let region = Uuid::parse_str("00000000-0000-0000-0000-000000000663").unwrap();
        let prey = Uuid::parse_str("11111111-1111-1111-1111-111111111111").unwrap();
        let covenant = Uuid::parse_str("22222222-2222-2222-2222-222222222222").unwrap();

        let cases: [(SendJob, &str, &[&str]); 5] = [
            (
                SendJob::UpdateCovenant {
                    estate_id: 7,
                    covenant,
                },
                "update_covenant",
                &["METHOD", "TOKEN", "CovenantID", "EstateID"],
            ),
            (
                SendJob::UpdateEstate { estate_id: 7 },
                "update_estate",
                &["METHOD", "TOKEN", "EstateID"],
            ),
            (
                SendJob::EstateMessage {
                    estate_id: 7,
                    from_id: region,
                    from_name: "Estate Resident".to_owned(),
                    message: "hello".to_owned(),
                },
                "estate_message",
                &[
                    "METHOD", "TOKEN", "EstateID", "FromID", "FromName", "Message",
                ],
            ),
            (
                SendJob::TeleportHomeOneUser { estate_id: 7, prey },
                "teleport_home_one_user",
                &["METHOD", "TOKEN", "EstateID", "PreyID"],
            ),
            (
                SendJob::TeleportHomeAllUsers { estate_id: 7 },
                "teleport_home_all_users",
                &["METHOD", "TOKEN", "EstateID"],
            ),
        ];
        for (job, method, keys) in cases {
            let fields = job_fields(token, &job);
            let got: Vec<&str> = fields.keys().map(String::as_str).collect();
            assert_eq!(got, keys, "the field order of {method}");
            assert_eq!(
                fields.get("METHOD"),
                Some(&Field::Str(method.to_owned())),
                "the METHOD value the pin writes"
            );
            assert_eq!(
                fields.get("TOKEN"),
                Some(&Field::Str(token.to_owned())),
                "every form carries the token"
            );
            assert_eq!(
                fields.get("EstateID"),
                Some(&Field::Str("7".to_owned())),
                "the estate id is the uint's decimal form"
            );
        }

        // The covenant form's two own keys, in the pin's order (82–86).
        let fields = job_fields(
            token,
            &SendJob::UpdateCovenant {
                estate_id: 7,
                covenant,
            },
        );
        assert_eq!(
            fields.get("CovenantID"),
            Some(&Field::Str(covenant.to_string()))
        );
        // The message form's two text fields, carried as the packet gave them
        // (133–139): the name is not lowercased, the message is not trimmed.
        let fields = job_fields(
            token,
            &SendJob::EstateMessage {
                estate_id: 7,
                from_id: region,
                from_name: "Estate Resident".to_owned(),
                message: "  hello, estate  ".to_owned(),
            },
        );
        assert_eq!(fields.get("FromID"), Some(&Field::Str(region.to_string())));
        assert_eq!(
            fields.get("FromName"),
            Some(&Field::Str("Estate Resident".to_owned()))
        );
        assert_eq!(
            fields.get("Message"),
            Some(&Field::Str("  hello, estate  ".to_owned()))
        );
        // The prey form's own key (59–64).
        let fields = job_fields(token, &SendJob::TeleportHomeOneUser { estate_id: 7, prey });
        assert_eq!(fields.get("PreyID"), Some(&Field::Str(prey.to_string())));
    }

    /// The built bytes' head: `METHOD` and `TOKEN` first, in that order, over
    /// plain ASCII the encoder keeps as written (`ServerUtils.cs` 397–410).
    /// The encoding of the probe set is the fixture's to settle
    /// (docs/found/Q725.md, the second bullet), not this row's.
    #[test]
    fn the_built_form_leads_with_method_then_token() {
        let fields = job_fields("secret", &SendJob::UpdateEstate { estate_id: 7 });
        let built = ferroan_http::build_query_string(&fields).unwrap();
        assert_eq!(built, "METHOD=update_estate&TOKEN=secret&EstateID=7");
    }

    /// Read one complete request off a socket: the head, then the body its
    /// `Content-Length` names. The two come back separately so the body
    /// comparison is against the bytes that went on the wire and not against a
    /// split of a joined string.
    async fn read_one_request(socket: &mut tokio::net::TcpStream) -> (String, String) {
        use tokio::io::AsyncReadExt;
        let mut buffer = Vec::new();
        let mut chunk = [0u8; 4096];
        loop {
            let read = socket.read(&mut chunk).await.unwrap();
            assert!(read > 0, "the client closed before a complete request");
            buffer.extend_from_slice(&chunk[..read]);
            let Some(head_end) = buffer.windows(4).position(|window| window == b"\r\n\r\n") else {
                continue;
            };
            let head = String::from_utf8_lossy(&buffer[..head_end]).to_string();
            let mut length = 0usize;
            for line in head.lines() {
                if let Some((name, value)) = line.split_once(':')
                    && name.eq_ignore_ascii_case("content-length")
                {
                    length = value.trim().parse().unwrap_or(0);
                }
            }
            while buffer.len() < head_end + 4 + length {
                let read = socket.read(&mut chunk).await.unwrap();
                assert!(read > 0, "the request body was cut short");
                buffer.extend_from_slice(&chunk[..read]);
            }
            let body = String::from_utf8_lossy(&buffer[head_end + 4..]).to_string();
            return (head, body);
        }
    }

    /// The five forms as they go on the wire: one loopback listener, five posts,
    /// and each recorded request's request line, content type and body bytes.
    /// This is [`post_one`] — the pin's `Call` (191–222) posting through
    /// `MakeRequest` (1227–1313) — and every expected body is the pin's own
    /// insertion order read at `EstateConnector.cs` 56–142: `METHOD` and `TOKEN`
    /// first in all five (59–60, 71–72, 82–83, 112–113, 133–134), then the
    /// method's own keys in the order it writes them (62–63, 74, 85–86, 115,
    /// 136–139). The encoding is the one `fixtures/http` records for
    /// `build_query_string`: `query-build-space` writes `hello world` as
    /// `hello+world`, and `query-build-sweep`'s keep set leaves a uuid's dashes
    /// and its digits as written. The content type is the pin's
    /// `application/x-www-form-urlencoded` (`WebUtil.cs` 1273).
    ///
    /// The expected bodies are not read off `fixtures/estate-handler/cases.json`,
    /// whose five happy paths look like them and are not. That recording feeds the
    /// pin's receiver a fake request — its README, "with a fake request and
    /// response carrying the method, the body bytes" — and measured against 56–66
    /// and 130–142 two of its bodies carry an order the connector does not write:
    /// `PreyID` before `EstateID` at `teleport_home_one_user`, where the pin writes
    /// `EstateID` at 62 and `PreyID` at 63, and `EstateID` last at `estate_message`,
    /// where the pin writes it first at 136. It witnesses the receiver's decision
    /// and not the sender's bytes (docs/found/Q725.md, pending (b)).
    ///
    /// What this row does not reach is the url: it posts to a hand-built one.
    /// [`walk`] builds the real ones from the estate's rows and the grid's reply,
    /// and the walk row below drives it over a loopback grid; what is left of the
    /// targeting here is the store read inside [`target`], recorded pending in
    /// docs/found/Q725.md.
    #[tokio::test]
    async fn the_five_forms_post_to_the_estate_route_with_the_pins_bytes() {
        use tokio::io::AsyncWriteExt;

        let covenant = Uuid::parse_str("11111111-1111-4111-8111-111111111111").unwrap();
        let from = Uuid::parse_str("22222222-2222-4222-8222-222222222222").unwrap();
        let prey = Uuid::parse_str("33333333-3333-4333-8333-333333333333").unwrap();
        // Each expected body in the pin's insertion order for its method, over
        // the token the connector is configured with.
        let cases: [(SendJob, &str); 5] = [
            (
                SendJob::UpdateCovenant {
                    estate_id: 120,
                    covenant,
                },
                "METHOD=update_covenant&TOKEN=secret&CovenantID=11111111-1111-4111-8111-111111111111&EstateID=120",
            ),
            (
                SendJob::UpdateEstate { estate_id: 120 },
                "METHOD=update_estate&TOKEN=secret&EstateID=120",
            ),
            (
                SendJob::EstateMessage {
                    estate_id: 120,
                    from_id: from,
                    from_name: "Resident".to_owned(),
                    message: "the estate meeting".to_owned(),
                },
                "METHOD=estate_message&TOKEN=secret&EstateID=120&FromID=22222222-2222-4222-8222-222222222222&FromName=Resident&Message=the+estate+meeting",
            ),
            (
                SendJob::TeleportHomeOneUser {
                    estate_id: 120,
                    prey,
                },
                "METHOD=teleport_home_one_user&TOKEN=secret&EstateID=120&PreyID=33333333-3333-4333-8333-333333333333",
            ),
            (
                SendJob::TeleportHomeAllUsers { estate_id: 120 },
                "METHOD=teleport_home_all_users&TOKEN=secret&EstateID=120",
            ),
        ];
        let count = cases.len();

        // The pin receiver's answer: the recorded `BoolResult` document
        // `fixtures/estate-handler/cases.json` carries. [`post_one`] reads the
        // reply as text and never parses it, so the shape is the pin's and the
        // verdict it feeds is discarded either way (185).
        const REPLY: &str =
            "<?xml version=\"1.0\"?>\n<ServerResponse>\n  <RESULT>True</RESULT>\n</ServerResponse>";

        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let base = format!("http://{}", listener.local_addr().unwrap());
        let requests = Arc::new(Mutex::new(Vec::<(String, String)>::new()));
        let seen = Arc::clone(&requests);
        let serving = tokio::spawn(async move {
            for _ in 0..count {
                let (mut socket, _) = listener.accept().await.unwrap();
                let (head, body) = read_one_request(&mut socket).await;
                seen.lock().unwrap().push((head, body));
                let reply = format!(
                    "HTTP/1.1 200 OK\r\nContent-Type: application/xml\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{REPLY}",
                    REPLY.len()
                );
                socket.write_all(reply.as_bytes()).await.unwrap();
                socket.flush().await.unwrap();
                drop(socket);
            }
        });

        let http = reqwest::Client::builder()
            .timeout(POST_TIMEOUT)
            .build()
            .unwrap();
        for (job, _) in &cases {
            let fields = Arc::new(job_fields("secret", job));
            post_one(http.clone(), format!("{base}/estate"), fields).await;
        }

        // Asserted before awaiting the listener: a post that never arrived leaves
        // it waiting for a connection that never comes, and awaiting would hang
        // the row instead of reddening it.
        let recorded = requests.lock().unwrap().clone();
        assert_eq!(recorded.len(), count, "one post per form");
        for ((head, body), (_, expected)) in recorded.iter().zip(&cases) {
            let head = head.to_ascii_lowercase();
            assert!(
                head.starts_with("post /estate http/1.1"),
                "the route the pin posts to: {head}"
            );
            assert!(
                head.contains("content-type: application/x-www-form-urlencoded"),
                "the content type the pin's request carries: {head}"
            );
            assert_eq!(
                body, expected,
                "the body the pin's insertion order for this method writes, \
                 TOKEN and every id among it"
            );
        }
        tokio::time::timeout(Duration::from_secs(30), serving)
            .await
            .expect("the listener finished after the five posts")
            .unwrap();
    }

    /// The `estate.post-reply-bytes` refusal count, read the way `viewer_bakes.rs`
    /// reads `bakes.upload-bytes` and `simulation.rs` reads a refusal count:
    /// [`ferroan_diag::metrics`] prints one line per id and action, and the count
    /// is the number after it. An id nothing has refused is absent, so the
    /// reading is zero. The counter is process-global; no other row in the crate
    /// posts a reply over this bound, so nothing moves it under a row that reads
    /// it before and after one post.
    fn reply_bound_refusals() -> u64 {
        let prefix = format!(
            "ferroan_limit_hits_total{{limit=\"{ESTATE_POST_REPLY_BYTES}\",action=\"refuse\"}} "
        );
        ferroan_diag::metrics()
            .lines()
            .find_map(|line| line.strip_prefix(&prefix)?.parse().ok())
            .unwrap_or(0)
    }

    /// The reply bound's own row, on a loopback listener of its own and not the
    /// row above's: a neighbour answering past 65,536 bytes is refused with the
    /// `estate.post-reply-bytes` readout, and one answering exactly at the bound
    /// is read and answered. The bound is the running body length against
    /// `next > limit` (`ferroan-http`'s `bounded_response_bytes`), so 65,536 body
    /// bytes are read and 65,537 are refused, and the two replies here sit on
    /// either side of that. The second is the pin's `BoolResult` answer padded
    /// with an ASCII comment to the bound exactly, so the length is the bound and
    /// not a round number beside it, and its `True` past index 0 is what a read
    /// answer's verdict is.
    ///
    /// The witness for the second half is the verdict [`post_one`] answers,
    /// because the bound is the only shape that answers `false` *and* leaves a
    /// readout: the empty reply (213–214) and a transport failure (216–219)
    /// answer `false` with no readout, and the fall-through at 221 is what all
    /// three share. So `true` from a 65,536-byte reply is a reply that was read,
    /// and the counter is what tells the refusal apart from a failure the verdict
    /// cannot. Both requests are recorded, which is what tells "refused at the
    /// bound" from "never connected"; a post that never arrived leaves the
    /// listener waiting, and the timeout at the end reddens the row rather than
    /// the assertion passing quietly.
    ///
    /// The over-budget write is not asserted: the client stops reading at the
    /// bound and closes, so the peer may be reset after the bytes are already on
    /// the wire. A write that failed outright would leave the counter at its
    /// reading and redden the row anyway.
    #[tokio::test]
    async fn a_reply_over_the_bound_is_refused_and_one_under_it_is_read() {
        use tokio::io::AsyncWriteExt;

        const ANSWER: &str =
            "<?xml version=\"1.0\"?>\n<ServerResponse>\n  <RESULT>True</RESULT>\n</ServerResponse>";
        // The padding's own delimiters are named so the arithmetic below cannot
        // drift from what the body actually carries.
        const OPEN: &str = "<!--";
        const CLOSE: &str = "-->";
        let pad = POST_REPLY_BYTES - ANSWER.len() - OPEN.len() - CLOSE.len();
        let under = format!("{ANSWER}{OPEN}{}{CLOSE}", "x".repeat(pad));
        let over = format!("{under}x");
        assert_eq!(under.len(), POST_REPLY_BYTES, "the reply at the bound");
        assert_eq!(over.len(), POST_REPLY_BYTES + 1, "one byte past it");

        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let base = format!("http://{}", listener.local_addr().unwrap());
        let requests = Arc::new(Mutex::new(Vec::<String>::new()));
        let seen = Arc::clone(&requests);
        // Over the bound first: the counter reading below is taken before this
        // post and compared after both, so the order is what makes the one
        // refusal attributable to the first reply and not the second.
        let serving = tokio::spawn(async move {
            for body in [over, under] {
                let (mut socket, _) = listener.accept().await.unwrap();
                let (_head, request) = read_one_request(&mut socket).await;
                seen.lock().unwrap().push(request);
                let mut wire = format!(
                    "HTTP/1.1 200 OK\r\nContent-Type: application/xml\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                    body.len()
                );
                wire.push_str(&body);
                let _ = socket.write_all(wire.as_bytes()).await;
                let _ = socket.flush().await;
                drop(socket);
            }
        });

        let http = reqwest::Client::builder()
            .timeout(POST_TIMEOUT)
            .build()
            .unwrap();
        let fields = Arc::new(job_fields(
            "secret",
            &SendJob::UpdateEstate { estate_id: 120 },
        ));
        let before = reply_bound_refusals();
        let refused = post_one(http.clone(), format!("{base}/estate"), Arc::clone(&fields)).await;
        let read = post_one(http, format!("{base}/estate"), fields).await;
        let after = reply_bound_refusals();

        assert!(
            !refused,
            "a reply one byte past the bound answers false, as 221 answers the pin's own overflow"
        );
        assert!(
            read,
            "a reply at the bound is read, and its True past index 0 answers the verdict"
        );
        assert_eq!(
            after,
            before + 1,
            "the over-budget reply refused once under estate.post-reply-bytes, and the read one not at all"
        );

        // Asserted before awaiting the listener, for the reason the row above
        // gives: a post that never arrived would hang the await instead of
        // reddening this line.
        let recorded = requests.lock().unwrap().clone();
        assert_eq!(
            recorded.len(),
            2,
            "both posts reached the listener, so the refusal is the bound's and not a connect failure"
        );
        tokio::time::timeout(Duration::from_secs(30), serving)
            .await
            .expect("the listener finished after the two posts")
            .unwrap();
    }

    /// The one worker takes what it is given and ends with its connector:
    /// [`run_send_worker`] drains the inbox, every job it takes goes through
    /// [`run_job`] and [`target`], and the spawned worker cannot finish before it
    /// has taken all six jobs and the inbox has closed. A panic anywhere in that
    /// path would kill the worker task, and the `unwrap` below is where it
    /// surfaces — which is the shape of the failure that matters here, since a
    /// dead worker turns every later send into [`EstateConnectorError::WorkerGone`].
    ///
    /// With no store the targeting answers the pin's empty region list
    /// (`Scene.cs` 6310–6317, the return at 167–168), so nothing posts and the
    /// witness is the drain, not a peer. The row above witnesses the post's bytes
    /// and this one the worker that carries them; the walk between the two is the
    /// walk row below's, driven over a list it builds against a loopback grid,
    /// and what is left of the targeting here is the store read — recorded
    /// pending in docs/found/Q725.md.
    #[tokio::test]
    async fn the_worker_drains_the_queue_and_ends_with_its_connector() {
        let (jobs, inbox) = mpsc::channel(POST_QUEUE);
        let context = SendContext {
            token: "secret".to_owned(),
            grid: GridClient::from_base("http://127.0.0.1:1"),
            pool: None,
            scope_id: Uuid::from_u128(3),
            region_id: Uuid::from_u128(4),
            own_dedup_url: "10.0.0.9:9999".to_owned(),
            http: reqwest::Client::new(),
        };
        let worker = tokio::spawn(run_send_worker(inbox, context));
        let covenant = Uuid::parse_str("11111111-1111-4111-8111-111111111111").unwrap();
        let from = Uuid::parse_str("22222222-2222-4222-8222-222222222222").unwrap();
        let prey = Uuid::parse_str("33333333-3333-4333-8333-333333333333").unwrap();
        for job in [
            SendJob::UpdateCovenant {
                estate_id: 120,
                covenant,
            },
            SendJob::UpdateEstate { estate_id: 120 },
            SendJob::EstateMessage {
                estate_id: 120,
                from_id: from,
                from_name: "Resident".to_owned(),
                message: "the estate meeting".to_owned(),
            },
            SendJob::TeleportHomeOneUser {
                estate_id: 120,
                prey,
            },
            SendJob::TeleportHomeAllUsers { estate_id: 120 },
            // Above `i32::MAX`, so the targeting answers at the pin's `(int)` cast
            // guard (146) before the store read the other five take. Both answer no
            // targets with no pool; this job's worth is that the guard is reached
            // and does not panic on the widest id the field can carry.
            SendJob::UpdateEstate {
                estate_id: u32::MAX,
            },
        ] {
            jobs.send(job).await.unwrap();
        }
        drop(jobs);
        tokio::time::timeout(Duration::from_secs(30), worker)
            .await
            .expect("the worker ends when the inbox closes")
            .unwrap();
    }

    /// `SendToEstate`'s walk (152–188) over a region list this row builds, with
    /// a loopback grid answering `get_region_by_uuid`. [`walk`] is split from
    /// [`target`] for this row alone: it takes the store's list and nothing else
    /// from the database, and Ferroan creates or migrates that store nowhere —
    /// the schema is the C# services' own — so a seeded `EstateStore` would mean
    /// a fifth private copy of a DDL no public helper exposes, to witness a walk
    /// that needs only a `Vec<Uuid>`.
    ///
    /// The rules asserted are the pin's: the local leg removes this region and
    /// seeds `done` with its own url (152–165), the per-row dedup holds the
    /// `ExternalHostName + ":" + HttpPort` concatenation and not the posted url
    /// (182–186, the older-regs comment at 161), a null row is skipped (179–180)
    /// and the post goes to `ServerURI + "estate"` (203–205). The replies are
    /// the recording's, not this row's: `fixtures/grid/service-mysql.json` at
    /// Pin10 carries the grid's own `get_region_by_uuid` answer and its null,
    /// and the three rows one envelope cannot tell apart are that envelope with
    /// its three addressing cells replaced — every rewrite guarded below against
    /// the recording moving.
    ///
    /// What the row does not witness is the store read inside [`target`], which
    /// is `load_estate_by_id`'s, nor a post: [`post_one`] and the worker have
    /// their own rows.
    #[tokio::test]
    async fn the_walk_removes_this_region_dedups_and_builds_the_post_urls() {
        let fixture: serde_json::Value =
            serde_json::from_str(include_str!("../../../fixtures/grid/service-mysql.json"))
                .unwrap();
        assert_eq!(
            fixture["pin"].as_str().unwrap(),
            "7dbaf74dd6d4c520d31875b7e37a31fade29323a",
            "the fixture's pin moved"
        );
        let steps = fixture["steps"].as_array().unwrap();
        let reply_of = |label: &str| -> String {
            let step = steps
                .iter()
                .find(|s| s["label"] == label)
                .unwrap_or_else(|| panic!("the fixture records {label}"));
            let text = step["reply"].as_str().unwrap();
            String::from_utf8(
                (0..text.len())
                    .step_by(2)
                    .map(|i| u8::from_str_radix(&text[i..i + 2], 16).unwrap())
                    .collect(),
            )
            .unwrap()
        };
        let envelope = reply_of("read back Ferroan");
        let null_reply = reply_of("read back Ferroan North");
        // The three cells the rewrites name are the recorded envelope's. A
        // recording that moved would make each `replace` a no-op and hand a row
        // the wrong address without a word; this is where that shows.
        for cell in [
            "<serverIP>192.0.2.10</serverIP>",
            "<serverHttpPort>9000</serverHttpPort>",
            "<serverURI>http://192.0.2.10:9000/</serverURI>",
        ] {
            assert!(
                envelope.contains(cell),
                "the recorded envelope no longer carries {cell}"
            );
        }
        let row = |host: &str, port: &str, uri: &str| -> String {
            envelope
                .replace(
                    "<serverIP>192.0.2.10</serverIP>",
                    &format!("<serverIP>{host}</serverIP>"),
                )
                .replace(
                    "<serverHttpPort>9000</serverHttpPort>",
                    &format!("<serverHttpPort>{port}</serverHttpPort>"),
                )
                .replace(
                    "<serverURI>http://192.0.2.10:9000/</serverURI>",
                    &format!("<serverURI>{uri}</serverURI>"),
                )
        };

        let own = Uuid::from_u128(4);
        let (seeded, posted, stale, missing, other) = (
            Uuid::from_u128(11),
            Uuid::from_u128(12),
            Uuid::from_u128(13),
            Uuid::from_u128(14),
            Uuid::from_u128(15),
        );
        let scope = Uuid::from_u128(3);
        // The estate's list, in the order the store would have answered it, with
        // this region's own id first so the local leg's removal is the one that
        // lands. Five rows are read and two posts survive:
        // `seeded` answers the `host:port` the local leg seeds `done` with,
        // `stale` is `posted`'s duplicate under another id with a `serverURI` of
        // its own — so a dedup on the posted url instead of the 182
        // concatenation would post it — and `missing` answers the recording's
        // null.
        let regions = vec![own, seeded, posted, stale, missing, other];

        let socket = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let base = format!("http://{}", socket.local_addr().unwrap());
        let mut replies: HashMap<String, String> = [
            // The row the local leg's seed skips: this region's own dedup url.
            (
                seeded.to_string(),
                row("198.51.100.7", "9007", "http://198.51.100.7:9007/"),
            ),
            (
                stale.to_string(),
                row("192.0.2.10", "9000", "http://stale.example:9000/"),
            ),
            (missing.to_string(), null_reply),
            (
                other.to_string(),
                row("203.0.113.4", "9004", "http://203.0.113.4:9004/"),
            ),
        ]
        .into_iter()
        .collect();
        // `posted` is the recording's own envelope, unrewritten — the row whose
        // `ServerURI` the walk posts to. It is inserted last because `row`
        // borrows the envelope the rewrites name.
        replies.insert(posted.to_string(), envelope);
        let recorded = Arc::new(Mutex::new(Vec::<String>::new()));
        let seen = Arc::clone(&recorded);
        let app = axum::Router::new().fallback(move |body: String| {
            seen.lock().unwrap().push(body.clone());
            // An id the row did not put in the map answers an empty body, which
            // the reply's parser refuses and the walk skips — the row below
            // fails on the lookup count or the urls rather than passing quietly.
            let id = body
                .split('&')
                .find_map(|pair| pair.strip_prefix("REGIONID="))
                .unwrap_or_default()
                .to_owned();
            let reply = replies.get(&id).cloned().unwrap_or_default();
            async move {
                (
                    axum::http::StatusCode::OK,
                    [(axum::http::header::CONTENT_TYPE, "application/xml")],
                    reply,
                )
            }
        });
        let serving = tokio::spawn(async move { axum::serve(socket, app).await.unwrap() });
        let context = SendContext {
            token: "secret".to_owned(),
            grid: GridClient::from_base(&base),
            // The walk never reaches the pool: the list it walks is the store's
            // whole answer, and this row hands it that answer directly.
            pool: None,
            scope_id: scope,
            region_id: own,
            own_dedup_url: "198.51.100.7:9007".to_owned(),
            http: reqwest::Client::new(),
        };

        let targets = walk(&context, regions).await;
        assert_eq!(
            targets,
            Some(vec![
                "http://192.0.2.10:9000/estate".to_owned(),
                "http://203.0.113.4:9004/estate".to_owned(),
            ]),
            "the walk's urls: `ServerURI + \"estate\"` (203-205), in the order the list leaves them, for the rows the removal and the two dedups leave"
        );
        let looked = recorded.lock().unwrap().clone();
        assert_eq!(looked.len(), 5, "one grid lookup per row the list leaves");
        for (body, id) in looked.iter().zip([seeded, posted, stale, missing, other]) {
            assert!(
                body.contains("METHOD=get_region_by_uuid"),
                "{body}: the walk's form is the handle read's (GridServicesConnector.cs 295-299)"
            );
            assert!(
                body.contains(&format!("SCOPEID={scope}")),
                "{body}: the base scene's scope, which 170-171 passes rather than the zero"
            );
            assert!(
                body.contains(&format!("REGIONID={id}")),
                "{body}: the row the walk is reading"
            );
            assert!(
                !body.contains(&own.to_string()),
                "{body}: this region left the list at 152-165, so the walk must not read it"
            );
        }

        // The list the local leg empties (158-160, the pin's 167-168): this
        // region alone, so the removal leaves nothing and no row is read.
        assert_eq!(
            walk(&context, vec![own]).await,
            None,
            "a list the local leg empties posts nothing"
        );
        assert_eq!(
            recorded.lock().unwrap().len(),
            5,
            "the emptied list spent no lookup"
        );
        // Every row skipped (the pin's `targets.Count == 0`): the one row
        // answers the recording's null, so nothing is left to post.
        assert_eq!(
            walk(&context, vec![missing]).await,
            None,
            "a list whose rows all answer null posts nothing"
        );
        let looked = recorded.lock().unwrap().clone();
        assert_eq!(looked.len(), 6, "the null row was read once");
        assert!(
            looked[5].contains(&format!("REGIONID={missing}")),
            "{}: the last lookup is the null row's",
            looked[5]
        );
        serving.abort();
    }

    /// `Call`'s verdict quirk (210–211): strictly greater than zero, so a reply
    /// whose first `true` sits at index 0 answers false. The pin's own receiver
    /// never produces that shape; the rows are the pure function's contract,
    /// and the verdict is discarded at 185 either way.
    #[test]
    fn call_verdict_reproduces_the_strictly_greater_quirk() {
        // The pin receiver's answer shape: the XML declaration comes first, so
        // the `true` of the `<RESULT>` body sits past index 0.
        assert!(call_verdict("<?xml version=\"1.0\"?><RESULT>true</RESULT>"));
        assert!(call_verdict("<RESULT>True</RESULT>"));
        assert!(call_verdict("xtrue"));
        // The quirk: a reply starting with `true` answers false.
        assert!(!call_verdict("true"));
        assert!(!call_verdict("TRUE"));
        assert!(!call_verdict("truex"));
        // No match, and the empty reply (which `post_one` logs before the
        // verdict ever runs — 213–214 — but the pure function answers false).
        assert!(!call_verdict(""));
        assert!(!call_verdict("false"));
        assert!(!call_verdict("no"));
    }

    /// A frame holding the model with one live estate id and covenant, the
    /// shape `estate.rs`'s tests build: the triggers read the covenant and the
    /// estate id off the live model (176, 183, 213, 222), so every trigger row
    /// needs one.
    async fn frame_with_estate(estate_id: u32, covenant: Uuid) -> Arc<TerrainFrame> {
        let frame = Arc::new(TerrainFrame::start_without_map().unwrap());
        let model = ferroan_scene::region_info::RegionInfoModel {
            estate: EstateInfo {
                estate_id,
                ..Default::default()
            },
            settings: ferroan_scene::region_info::RegionInfoSettings {
                covenant,
                ..Default::default()
            },
            ..Default::default()
        };
        frame
            .set_region_info_model(model)
            .unwrap()
            .wait()
            .await
            .unwrap();
        frame
    }

    /// One region over the shipped defaults with the `[Estates]` section the
    /// caller chooses, the shape `estate.rs`'s tests build.
    fn config_with_estates(estates: &str) -> RegionConfig {
        let server = ferroan_config::Config::parse(&format!(
            "[Network]\nbind_ip_address=127.0.0.1\nhttp_listener_port=9000\n\
             [GridService]\nGridServerURI=http://127.0.0.1:9000\n\
             [PresenceService]\nPresenceServerURI=http://127.0.0.1:9000\n\
             [GridUserService]\nGridUserServerURI=http://127.0.0.1:9000\n\
             [Map]\nGenerateMaptiles=false\n{estates}"
        ))
        .unwrap();
        let regions = ferroan_config::Config::parse(
            "[Fixture Region]\nRegionUUID=00000000-0000-0000-0000-000000000663\n\
             Location=1000,1000\nInternalAddress=127.0.0.1\nInternalPort=9000\n\
             ExternalHostName=127.0.0.1\n",
        )
        .unwrap();
        RegionConfig::from_configs(&server, &regions).unwrap()
    }

    /// The production entry point, which every other row here reaches past
    /// through [`connector_with`]: `build` is called only from `stage_estate`,
    /// and it is `stage_estate` that carries the gate — the module off, and the
    /// token unset (divergence 4, which the entry and the found doc both
    /// record). A row calling `build` itself verifies the gate against the
    /// shipped config path rather than against a connector a test already
    /// decided to allow, and verifies the two things the gate lets past: the
    /// region id the known-covenant record is keyed by, and the seed the model's
    /// covenant lands under it before the connector is handed out.
    ///
    /// What this row does not reach is a job posting through a connector `build`
    /// made. With no `[EstateDataStore]` the pool is `None`, the pin's null data
    /// service, so `target` answers no row and nothing posts; the worker exists
    /// but has nothing to send. Seeding that store is the pending leg
    /// [docs/found/Q725.md](../../../docs/found/Q725.md) records as (c), and the
    /// row stays honest about the gap rather than building a connector the gate
    /// would have refused to reach a listener with.
    #[tokio::test]
    async fn build_gates_on_the_module_and_the_token_and_seeds_the_known_covenant() {
        let region = Uuid::parse_str("00000000-0000-0000-0000-000000000663").unwrap();
        let covenant = Uuid::parse_str("22222222-2222-2222-2222-222222222222").unwrap();

        // The module off: the section present but naming no module, the shape
        // `config.rs` reads as `enabled: false`. The pin's `Initialise` returns
        // before its build (74–77 preceding 88), so no connector and no posts.
        let off = config_with_estates("[Estates]\nEstateCommunicationsHandler=\n");
        assert!(
            !off.estates.enabled,
            "a handler naming no module turns the module off"
        );
        assert!(
            EstateConnector::build(&off, frame_with_estate(7, covenant).await)
                .await
                .is_none(),
            "a module that is off builds no connector"
        );

        // The module on with the token unset: divergence 4. The section absent
        // leaves the module on and the token `None`, which is the shipped
        // default shape, so this is the region that posts nothing at all.
        let tokenless = config_with_estates("");
        assert!(
            tokenless.estates.enabled && tokenless.estates.token.is_none(),
            "an absent section leaves the module on with no token"
        );
        assert!(
            EstateConnector::build(&tokenless, frame_with_estate(7, covenant).await)
                .await
                .is_none(),
            "a tokenless region builds no connector"
        );

        // The module on with the token: the connector, its own region id — the
        // key the known-covenant record holds, so the seed is observable only
        // through it — and the covenant the seed read off the model.
        let enabled = config_with_estates("[Estates]\nToken=secret\n");
        assert_eq!(
            enabled.id, region,
            "the config's region id is the fixture's, so the key below is not vacuous"
        );
        let connector = EstateConnector::build(&enabled, frame_with_estate(7, covenant).await)
            .await
            .expect("the module on and the token set build a connector");
        assert_eq!(connector.region_id, region);
        assert_eq!(
            connector.known_lock().get(&region),
            Some(&covenant),
            "the seed lands the model's covenant under this region before the hand-out"
        );
    }

    /// The known dedup (176–179) and the admission-time record: a covenant the
    /// model already carries as known sends nothing; a changed one enqueues one
    /// job and records; and a refusal does not record, so the next trigger of
    /// the same change sends it (divergence 16).
    #[tokio::test]
    async fn the_known_covenant_dedups_and_the_record_lands_at_admission() {
        let region = Uuid::parse_str("00000000-0000-0000-0000-000000000663").unwrap();
        let first = Uuid::parse_str("22222222-2222-2222-2222-222222222222").unwrap();
        let second = Uuid::parse_str("33333333-3333-3333-3333-333333333333").unwrap();
        let frame = frame_with_estate(7, first).await;
        let (connector, mut inbox) = connector_with(Arc::clone(&frame), region);

        // The seed's shape: the covenant the model carries at load is known.
        connector.seed().await;
        connector.on_region_info_change().await.unwrap();
        assert!(
            inbox.try_recv().is_err(),
            "the known covenant sends nothing"
        );

        // A changed covenant enqueues one job and records it.
        let model = ferroan_scene::region_info::RegionInfoModel {
            estate: EstateInfo {
                estate_id: 7,
                ..Default::default()
            },
            settings: ferroan_scene::region_info::RegionInfoSettings {
                covenant: second,
                ..Default::default()
            },
            ..Default::default()
        };
        frame
            .set_region_info_model(model)
            .unwrap()
            .wait()
            .await
            .unwrap();
        connector.on_region_info_change().await.unwrap();
        let job = inbox.try_recv().unwrap();
        assert_eq!(
            job,
            SendJob::UpdateCovenant {
                estate_id: 7,
                covenant: second
            }
        );
        // The second raise of the same covenant is now a no-op (the record
        // landed at the admission), as the pin's per-id loop makes raises 2..N
        // no-ops once `SetLocalCovenant` has noted the write (200–201).
        connector.on_region_info_change().await.unwrap();
        assert!(inbox.try_recv().is_err());

        // The receive side's record (260 → 200–201) notes a covenant the route
        // wrote locally, and the next trigger does not send it back.
        connector.record_local_covenant(second);
        connector.on_region_info_change().await.unwrap();
        assert!(inbox.try_recv().is_err());
    }

    /// A full queue refuses with the structured error and does not record
    /// (`estate.post-queue`): the send is lost until the next trigger of the
    /// same change, which is the bound's cost, and the trigger's own write —
    /// which landed before the connector was called — stays landed.
    #[tokio::test]
    async fn a_full_queue_refuses_and_does_not_record() {
        let region = Uuid::parse_str("00000000-0000-0000-0000-000000000663").unwrap();
        let covenant = Uuid::parse_str("22222222-2222-2222-2222-222222222222").unwrap();
        let frame = frame_with_estate(7, covenant).await;
        let (jobs, _inbox) = mpsc::channel(1);
        let connector = EstateConnector {
            region_id: region,
            frame: Arc::clone(&frame),
            known: Mutex::new(HashMap::new()),
            jobs,
        };
        // Fill the one slot with a job the test never drains.
        connector.send_teleport_home_all_users(7).unwrap();
        let error = connector.on_region_info_change().await.unwrap_err();
        assert!(matches!(error, EstateConnectorError::QueueFull));
        // The refusal did not record: the map is still empty, so once space
        // frees the same change sends.
        assert!(connector.known_lock().is_empty());
    }

    /// A gone worker answers the same error without the readout: the connector
    /// drops its sender only when the last handle goes, so this is the
    /// shutdown shape, logged and dropped (`frame.rs`'s Closed arm).
    #[tokio::test]
    async fn a_gone_worker_drops_the_send() {
        let region = Uuid::parse_str("00000000-0000-0000-0000-000000000663").unwrap();
        let frame = frame_with_estate(7, Uuid::nil()).await;
        let (jobs, inbox) = mpsc::channel(POST_QUEUE);
        let connector = EstateConnector {
            region_id: region,
            frame: Arc::clone(&frame),
            known: Mutex::new(HashMap::new()),
            jobs,
        };
        drop(inbox);
        let error = connector.send_teleport_home_all_users(7).unwrap_err();
        assert!(matches!(error, EstateConnectorError::WorkerGone));
    }

    /// The message trigger carries the live estate id and the packet's two text
    /// fields (216–237), and the flag-write trigger carries the live estate id
    /// (206–214) with no local reload leg.
    #[tokio::test]
    async fn the_message_and_flag_triggers_carry_the_live_estate() {
        let region = Uuid::parse_str("00000000-0000-0000-0000-000000000663").unwrap();
        let from = Uuid::parse_str("44444444-4444-4444-4444-444444444444").unwrap();
        let frame = frame_with_estate(9, Uuid::nil()).await;
        let (connector, mut inbox) = connector_with(Arc::clone(&frame), region);

        connector
            .on_estate_message(from, "Estate Resident", "hello, estate")
            .await
            .unwrap();
        assert_eq!(
            inbox.try_recv().unwrap(),
            SendJob::EstateMessage {
                estate_id: 9,
                from_id: from,
                from_name: "Estate Resident".to_owned(),
                message: "hello, estate".to_owned(),
            }
        );

        connector.on_estate_info_change().await.unwrap();
        assert_eq!(
            inbox.try_recv().unwrap(),
            SendJob::UpdateEstate { estate_id: 9 }
        );
    }
}
