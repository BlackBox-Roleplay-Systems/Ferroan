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
//   Source/OpenSim.Region.CoreModules/World/Archiver/ArchiveReadRequest.cs
//     (the per-scene tail 549-577 whose clear at 556 and `LoadObjects` at 562
//     the events stand in for, and the telehub fix-up inside it 764-781)
//   Source/OpenSim.Region.Framework/Scenes/Scene.cs
//     (DeleteAllSceneObjects 2885-2913, its no-argument overload 2877-2880,
//     its doc's worn-attachment sentence at 2875 and 2883,
//     `Entities.GetEntities()` at 2890, the `!sog.IsAttachment` test at 2895
//     and `DeleteSceneObject(sog, false)` at 2899; the three-argument
//     AddRestoredSceneObject overload that forwards `sendClientUpdates: true`
//     2806-2810)
//   Source/OpenSim.Region.Framework/Scenes/SceneGraph.cs
//     (AddRestoredSceneObject 293-362: the clamp guard at 303, the clamp block
//     300-347, the AddSceneObject call at 349 and the backup mark at
//     355-359; AddSceneObject 444-534: the zero-uuid refusal 451-456, the
//     already-held refusal 458-463, the `m_clampPrimSize` loop 474-487 and
//     `ScheduleGroupForUpdate(FullUpdatewithAnimMatOvr)` at 523-524)
//   Source/OpenSim.Region.Framework/Scenes/SceneObjectGroup.cs
//     (AttachToScene 2378-2413: the root's fresh `LocalId` at 2385-2386,
//     `PartsInLinkOrder` at 2390 and the children loop 2391-2406)
//   OpenSim-NGC/OpenSim-Tranquillity @ 7dbaf74dd6d4c520d31875b7e37a31fade29323a
// Ferroan changes: Copyright (c) 2026 Ferroan contributors,
// SPDX-License-Identifier: MIT

//! The frame half of the OAR object load (Q219b): the admission a caller goes
//! through, the bounded queue the region's reader feeds and one frame drains,
//! and the placement each event becomes.
//!
//! The pin places every object inside `DearchiveRegion`'s own run — the clear at
//! `ArchiveReadRequest.cs` 553-557, then `LoadObjects` at 562, which calls
//! `AddRestoredSceneObject(sceneObject, true, false)` at 781 for each one — all
//! on one thread, with no queue between the reader and the scene graph.
//! Ferroan reads the archive on a worker off the frame thread
//! (`crate::oar::drive`) and applies what that walk decided here, because the
//! frame thread owns the scene and may not do I/O (D39). The two threads are
//! joined by the queue in [`OarObjectDriver`]: the walk pushes one event at a
//! time and waits when the queue is full (`oar.objects-queue`), and one frame
//! applies at most [`OAR_OBJECTS_PER_TICK`] of them
//! (`oar.objects-per-frame`), so a large archive enters over as many frames as
//! it needs instead of stalling the loop.
//!
//! The order the drain keeps is the pin's. A non-merge load's `Clear` stands in
//! for `DeleteAllSceneObjects`, and while it has roots left the drain deletes
//! and places nothing: the pin's clear runs to completion at 556 and only then
//! places, so an object placed under a clear that has not reached it would
//! survive the load. Its candidate set is every live root the region holds —
//! the stored spans an admit built and the runtime layer's,
//! [`StoredScene::live_roots`] — because the pin's walk over `Entities` reaches
//! a group the region loaded from storage as readily as one it added at
//! runtime, and a region that opened from the store holds nothing in the
//! runtime layer at all. [`Scene::delete_without_trash`] is the same immediate
//! delete without trash every other removal path uses, a bounded
//! [`OAR_OBJECTS_CLEARED_PER_TICK`] roots per tick, because the pin's clear is
//! synchronous and a region holding most of its object cap would otherwise spend
//! a whole frame's budget inside one tick.
//!
//! A `Place` runs the gates `SceneGraph.AddSceneObject` runs and no others. The
//! pin's restored-object path refuses a zero uuid (`SceneGraph.cs` 451-456,
//! which logs an error) and an uuid the scene graph already holds (458-463,
//! which logs at debug and answers false), and it checks no owner, no attachment
//! and no parcel entry; the region's object bound is Ferroan's own (D42) and
//! every other runtime add path spends it before it commits, so this one does
//! too, before any local id is drawn. An attachment-shaped root is placed and
//! not refused — the inbound path's refusal belongs to a different pin path —
//! and one gate reads that shape and skips: the position clamp sits behind
//! `!((PCode == Prim) && State != 0)` (`SceneGraph.cs` 303). The pin's other
//! shape gate, the root's `ParentID` zero at `SceneObjectGroup.cs` 2383-2384, is
//! not reproduced, because `xml_read`'s `finish_parts` has already put 0 in that
//! field for every group and the archived value never arrives; the clamp below
//! is `AddRestoredSceneObject`'s (`SceneGraph.cs` 300-347) and it is idempotent
//! on a position the load already clipped, so it runs where the pin runs it and
//! corrects a region whose size differs from the options the load was given.
//!
//! What the commit leaves behind is the pin's backup mark.
//! `AddRestoredSceneObject` at 781 passes `attachToBackup: true,
//! alreadyPersisted: false`, which runs `ForceInventoryPersistence()` and sets
//! `HasGroupChanged` (`SceneGraph.cs` 355-359); `StoredScene::commit_solo` and
//! `commit_link` stamp the root the same way, so the next backup persists the
//! group where the load placed it and the restart shows the ids the load gave
//! them. The viewer updates are `ScheduleGroupForUpdate(FullUpdatewithAnimMatOvr)`
//! at `SceneGraph.cs` 523-524, reached from the OAR path because the
//! three-argument `AddRestoredSceneObject` overload forwards
//! `sendClientUpdates: true` (`Scene.cs` 2806-2809), which is
//! `link::plan_arrival` and the frame's `offer_scheduled` — the pair every other
//! add path commits through.
//!
//! `SaveSettings` is the one event that leaves the scene. It is the telehub the
//! load's fix-up left (`ArchiveReadRequest.cs` 764-777, its
//! `RegionSettings.Save()` at 775), and it rides the region's settings-save
//! queue so the row's read-modify-write stays serialised in the one worker that
//! owns it (Q803). The pin's save persists the whole in-memory object;
//! Ferroan's writes the telehub column of the stored row and leaves the frame's
//! own settings model alone, because no frame-side model of it exists yet —
//! [`docs/found/Q219b.md`](../../../../docs/found/Q219b.md) records the gap and
//! the rows that would close it.

use super::*;

use std::collections::VecDeque;
// Explicit, because `use super::*` binds `mpsc` to the frame's own
// `std::sync::mpsc` and the two queues here are tokio's.
use tokio::sync::mpsc;

use crate::arrival::{attachment_shaped, clamp_position};
use crate::environment_door::SettingsSave;
use crate::oar::drive::{OAR_OBJECT_QUEUE_DEPTH, OarObjectMessage, OarObjectTail, OarObjectsJob};
use crate::oar::{OarObject, ObjectEvent};

/// Events one frame applies from an admitted OAR object load (Q219b), the bound
/// `oar.objects-per-frame`. The pin's `LoadObjects` loop is not bounded per
/// frame: it runs every object it has read inside one call.
pub const OAR_OBJECTS_PER_TICK: usize = 64;

/// Roots one frame deletes for an admitted load's clear (Q219b), the bound
/// `oar.objects-clear-per-frame`, standing in for the pin's synchronous
/// `DeleteAllSceneObjects`.
pub const OAR_OBJECTS_CLEARED_PER_TICK: usize = 256;

/// Why an admission was refused. `Running` and `MultipleScenes` are bounds, and
/// each reports its own id at the refusal — `oar.objects-concurrent` and
/// `oar.objects-scenes`; `ReaderGone` is a lifecycle state with no size to cross.
///
/// There is no stop variant on purpose. A stopped frame refuses the request
/// before the admit runs — `TerrainFrame::request` maps a failed send to
/// [`TerrainError::Stopped`], and [`TerrainFrame::stop`] documents that every
/// later request answers that error and that the ones already queued are
/// dropped without an answer — so no code path reaches an admit that would
/// answer one, and a variant nothing constructs would be a claim the region
/// cannot make.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum OarObjectsRefusal {
    /// A load is already running for this region and its tail has not arrived
    /// (`oar.objects-concurrent`). The pin's console command serialises two
    /// loads by being one thread, and a driver that answered a second one by
    /// replacing the first would leave the region holding a half of each, so
    /// this refuses one and leaves the running load untouched.
    Running,
    /// The region's reader is not there, so nothing would run the walk. Either
    /// its inbox was never taken from [`TerrainFrame::oar_object_inbox`] — no
    /// production caller takes it yet; Q384's console command does — or the task
    /// that took it ended. No bound was crossed and nothing reports.
    ReaderGone,
    /// The job names more than one scene and this frame owns one region's
    /// store (`oar.objects-scenes`). The pin scopes its clear by giving every
    /// dearchive context its own `Scene`; a non-merge walk over two scenes
    /// pushes two `Clear` events into this frame's one queue, and the second
    /// would collect the roots the first scene's placements already committed.
    /// Refused before the queue is touched, with the running load untouched.
    MultipleScenes,
}

impl std::fmt::Display for OarObjectsRefusal {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Running => write!(formatter, "a region already holds an OAR object load"),
            Self::ReaderGone => write!(formatter, "the region has no OAR object reader"),
            Self::MultipleScenes => write!(
                formatter,
                "the OAR object load names more than one scene and this frame owns one region"
            ),
        }
    }
}

impl std::error::Error for OarObjectsRefusal {}

/// What the commit side did. The pin keeps no tally of these: its placements
/// either happen or throw, and the counts it does write (`loaded`, `mergeskip`,
/// `ignored`) are the walk's, which [`OarObjectTail`] carries.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct OarObjectApplied {
    /// Groups placed over the runtime layer.
    pub placed: usize,
    /// Groups the gates refused, which committed nothing.
    pub refused: usize,
    /// Roots the load's clear deleted.
    pub cleared: usize,
    /// Roots a merge replace deleted.
    pub deleted: usize,
}

/// What the frame keeps of a load, for the caller that asked for it. Shared with
/// the handle through an [`Arc`], so a read needs neither the frame thread nor a
/// request round trip.
#[derive(Clone, Debug, Default)]
pub struct OarObjectState {
    /// The walk's summary, once its tail has arrived. `None` while the load is
    /// still draining, and for a load the stop abandoned.
    pub tail: Option<OarObjectTail>,
    /// The commit side's counts, which advance event by event.
    pub applied: OarObjectApplied,
}

/// The two handles the region's reader worker is handed once, out of
/// [`TerrainFrame::oar_object_inbox`].
pub struct OarObjectInbox {
    /// The jobs the frame admitted, in the order it admitted them.
    pub jobs: mpsc::Receiver<OarObjectsJob>,
    /// The queue the walk pushes into and the frame drains.
    pub events: mpsc::Sender<OarObjectMessage>,
}

/// The frame's half of the queue, and the state of the load it is draining. One
/// per [`Scene`], and one load at a time.
pub(super) struct OarObjectDriver {
    /// The job queue's writer side. A send to a closed queue answers `Closed`,
    /// which is what makes an admission with no reader refuse.
    job_tx: mpsc::Sender<OarObjectsJob>,
    /// The event queue's reader side, which one frame drains.
    event_rx: mpsc::Receiver<OarObjectMessage>,
    /// A load is admitted and its tail has not arrived. Set by the admission,
    /// cleared by the tail or by the queue closing under it.
    busy: bool,
    /// Roots an admitted clear has left to delete, in the order
    /// [`StoredScene::live_roots`] answers them, which is by local id.
    /// Front-pop, so the drain is not quadratic over a full region.
    clear_pending: VecDeque<u32>,
    /// Whether this load already reported spending its per-frame budget. Once
    /// per load and not once per tick: the fact worth a readout is that this
    /// load needed more than one frame, and one that needed twenty would
    /// otherwise leave the same line twenty times for one slow load.
    budget_reported: bool,
    /// Whether this load's clear already reported spending its budget.
    clear_reported: bool,
    /// What the load left, shared with the handle.
    state: Arc<Mutex<OarObjectState>>,
}

/// OAR object load jobs the frame may hold for the region's reader before it
/// refuses a second admission (Q219b). One, because `oar.objects-concurrent` is
/// one load per region: a second job has nowhere to wait, so the admission
/// answers it with [`OarObjectsRefusal::Running`] and that same id rather than
/// growing a queue the bound forbids. The pin needs no such queue — its console
/// command is one thread — and this is the bound that stands in for it.
pub const OAR_OBJECT_JOBS: usize = 1;

/// The two queues one region's OAR object load runs over, built once at open and
/// split between [`Scene`] and [`TerrainFrame`] the way Q803's settings-save
/// queue is: the frame keeps the writer and the reader it drains, the handle
/// keeps the other end of each to hand the region's reader once.
pub(super) struct OarObjectWires {
    /// The frame's side of the job queue.
    pub jobs_tx: mpsc::Sender<OarObjectsJob>,
    /// The reader's side of the job queue, handed out once by
    /// [`TerrainFrame::oar_object_inbox`].
    pub jobs_rx: mpsc::Receiver<OarObjectsJob>,
    /// The reader's side of the event queue, handed out with it.
    pub events_tx: mpsc::Sender<OarObjectMessage>,
    /// The frame's side of the event queue, which one frame drains.
    pub events_rx: mpsc::Receiver<OarObjectMessage>,
    /// What the load left, shared between the frame and the handle.
    pub state: Arc<Mutex<OarObjectState>>,
}

/// Build the two queues and the shared summary.
pub(super) fn oar_objects_wires() -> OarObjectWires {
    let (jobs_tx, jobs_rx) = mpsc::channel(OAR_OBJECT_JOBS);
    let (events_tx, events_rx) = mpsc::channel(OAR_OBJECT_QUEUE_DEPTH);
    OarObjectWires {
        jobs_tx,
        jobs_rx,
        events_tx,
        events_rx,
        state: Arc::new(Mutex::new(OarObjectState::default())),
    }
}

impl OarObjectDriver {
    pub(super) fn new(
        job_tx: mpsc::Sender<OarObjectsJob>,
        event_rx: mpsc::Receiver<OarObjectMessage>,
        state: Arc<Mutex<OarObjectState>>,
    ) -> Self {
        Self {
            job_tx,
            event_rx,
            busy: false,
            clear_pending: VecDeque::new(),
            budget_reported: false,
            clear_reported: false,
            state,
        }
    }
}

impl Scene {
    /// The admission behind [`TerrainFrame::oar_objects_start`] (Q219b), on the
    /// frame thread.
    ///
    /// One load at a time. A second one while the first drains is refused with
    /// [`OarObjectsRefusal::Running`] and reports `oar.objects-concurrent`
    /// before the answer goes back; the load already running is untouched.
    ///
    /// A job naming more than one scene is refused with
    /// [`OarObjectsRefusal::MultipleScenes`] and reports `oar.objects-scenes`,
    /// because this frame owns one region's store and the walk's per-scene
    /// clear would delete what the previous scene's placements committed.
    ///
    /// The job is handed to the reader on a queue bounded by
    /// `oar.objects-queue`. A closed queue answers
    /// [`OarObjectsRefusal::ReaderGone`] and reports nothing, because no outside
    /// size crossed a bound — the worker is simply not there.
    pub(super) fn oar_objects_admit(
        &mut self,
        job: OarObjectsJob,
        reply: tokio::sync::oneshot::Sender<Result<(), OarObjectsRefusal>>,
    ) {
        let mut refusal = None;
        // The frame owns one region's scene, and a non-merge walk pushes one
        // `Clear` per scene it walks (`oar/objects.rs` 433, 444-445),
        // interleaved with that scene's placements. The pin's clear is scoped
        // by construction: every `DearchiveContext` carries the `Scene` it
        // loads into (`ArchiveReadRequest.cs` 59, 466-469) and
        // `DeleteAllSceneObjects()` runs on that one (`556`), a scene being
        // matched only where the host already runs a region at the archive's
        // grid location (`DearchiveScenesGroup.cs` 153-159, 195-225). This
        // frame's store carries no scene identity — `live_roots` walks the one
        // region's stored spans and its one runtime layer — so a
        // second scene's `Clear` would collect the roots the first scene's
        // `Place` events already committed and delete them, leaving the region
        // holding the last scene alone while the tail counted every load. The
        // check comes first, ahead of `busy` and of the queue, so a job this
        // frame cannot serve costs nothing and leaves a running load untouched.
        if job.scenes.len() > 1 {
            refuse(
                ferroan_diag::OAR_OBJECTS_SCENES,
                Kind::Hard,
                1,
                job.scenes.len() as u64,
                "oar object load",
            );
            refusal = Some(OarObjectsRefusal::MultipleScenes);
        } else if self.oar_objects.busy {
            refuse(
                ferroan_diag::OAR_OBJECTS_CONCURRENT,
                Kind::Hard,
                1,
                2,
                "oar object load",
            );
            refusal = Some(OarObjectsRefusal::Running);
        } else {
            match self.oar_objects.job_tx.try_send(job) {
                Ok(()) => {}
                // The reader has not taken this job yet, which is the same state
                // `busy` describes from the caller's side and gets the same
                // refusal. A queue this deep is a reader that is stuck rather
                // than one that is behind: the walk waits on
                // `oar.objects-queue` and the frame drains, so it empties.
                Err(mpsc::error::TrySendError::Full(_)) => {
                    refuse(
                        ferroan_diag::OAR_OBJECTS_CONCURRENT,
                        Kind::Hard,
                        1,
                        2,
                        "oar object load",
                    );
                    refusal = Some(OarObjectsRefusal::Running);
                }
                Err(mpsc::error::TrySendError::Closed(_)) => {
                    refusal = Some(OarObjectsRefusal::ReaderGone);
                }
            }
        }
        if refusal.is_none() {
            self.oar_objects.busy = true;
            self.oar_objects.budget_reported = false;
            self.oar_objects.clear_reported = false;
            // The counts are this load's and not the region's: a caller polling
            // the shared state while a second load starts reads the second one,
            // as the pin's own counts are per `LoadObjects` call and not per
            // region. The tail is replaced by the second load's tail the same way.
            let mut state = self
                .oar_objects
                .state
                .lock()
                .unwrap_or_else(|poison| poison.into_inner());
            state.applied = OarObjectApplied::default();
            state.tail = None;
        }
        let _ = reply.send(refusal.map_or(Ok(()), Err));
    }

    /// One frame's share of an admitted OAR object load (Q219b). The whole cost
    /// when nothing is running is the two checks below, which is every frame of
    /// every region that has not been handed an archive.
    pub(super) fn oar_objects_tick(&mut self) {
        if !self.oar_objects.busy && self.oar_objects.clear_pending.is_empty() {
            return;
        }
        let mut budget = OAR_OBJECTS_PER_TICK;
        loop {
            // The clear owns the frame while it has roots left, for the reason
            // this module's head gives: the pin's `DeleteAllSceneObjects` runs
            // to completion before the first placement.
            if !self.oar_objects.clear_pending.is_empty() && !self.oar_objects_clear_batch() {
                return;
            }
            if budget == 0 {
                if !self.oar_objects.budget_reported {
                    self.oar_objects.budget_reported = true;
                    refuse(
                        ferroan_diag::OAR_OBJECTS_PER_FRAME,
                        Kind::Soft,
                        OAR_OBJECTS_PER_TICK as u64,
                        OAR_OBJECTS_PER_TICK as u64 + 1,
                        "oar object load",
                    );
                }
                return;
            }
            match self.oar_objects.event_rx.try_recv() {
                Ok(OarObjectMessage::Event(event)) => {
                    self.oar_objects_apply(event);
                    budget -= 1;
                }
                Ok(OarObjectMessage::Tail(tail)) => {
                    self.oar_objects.busy = false;
                    let mut state = self
                        .oar_objects
                        .state
                        .lock()
                        .unwrap_or_else(|poison| poison.into_inner());
                    state.tail = Some(tail);
                    return;
                }
                Err(mpsc::error::TryRecvError::Empty) => return,
                Err(mpsc::error::TryRecvError::Disconnected) => {
                    // The reader ended without sending its tail: a region stop
                    // aborted it, or its own queue closed under it, and the
                    // reader reported that as `oar.objects-stopped`. The load is
                    // over as far as this frame is concerned and a second one
                    // may be admitted, because nothing is left to drain. What
                    // the walk already placed stays placed: the pin's objects
                    // placed before an abort of its own stay placed too, and
                    // neither is rolled back.
                    log::warn!(
                        "ferroan-scene: the OAR object reader ended without its tail; the objects it had placed stay placed and the rest were not loaded"
                    );
                    self.oar_objects.busy = false;
                    return;
                }
            }
        }
    }

    /// One frame's share of the clear. Answers false when this tick's budget ran
    /// out and true when the roots did, which is when the next message is a
    /// placement.
    fn oar_objects_clear_batch(&mut self) -> bool {
        let mut deleted = 0usize;
        while deleted < OAR_OBJECTS_CLEARED_PER_TICK {
            let Some(root) = self.oar_objects.clear_pending.pop_front() else {
                return true;
            };
            self.delete_without_trash(root);
            self.oar_count(|applied| applied.cleared += 1);
            deleted += 1;
        }
        if self.oar_objects.clear_pending.is_empty() {
            return true;
        }
        if !self.oar_objects.clear_reported {
            self.oar_objects.clear_reported = true;
            refuse(
                ferroan_diag::OAR_OBJECTS_CLEAR_PER_FRAME,
                Kind::Soft,
                OAR_OBJECTS_CLEARED_PER_TICK as u64,
                OAR_OBJECTS_CLEARED_PER_TICK as u64 + 1,
                "oar object load",
            );
        }
        false
    }

    /// One count on the shared state. A poisoned lock leaves the count behind and
    /// the load goes on: the counts are a summary and the scene is the answer.
    fn oar_count(&self, bump: impl FnOnce(&mut OarObjectApplied)) {
        let mut state = self
            .oar_objects
            .state
            .lock()
            .unwrap_or_else(|poison| poison.into_inner());
        bump(&mut state.applied);
    }

    /// One event the walk decided, in the pin's order.
    fn oar_objects_apply(&mut self, event: ObjectEvent) {
        match event {
            // `DeleteAllSceneObjects` (`Scene.cs` 2885), which the pin runs at
            // `ArchiveReadRequest.cs` 556 before the first placement. Every root
            // the scene holds goes, and the drain gives it its own frames.
            ObjectEvent::Clear => {
                self.oar_objects.clear_pending = self.oar_object_roots().into();
            }
            // A merge replace: the live root the archived object's id collided
            // with (`ArchiveReadRequest.cs` 698-708). A uuid the scene no longer
            // holds is the pin's null part — nothing to delete — and the load goes
            // on.
            ObjectEvent::Delete { root } => {
                if let Some(local) = self.objects.root_of_uuid(root) {
                    self.delete_without_trash(local);
                    self.oar_count(|applied| applied.deleted += 1);
                }
            }
            ObjectEvent::Place(object) => {
                if self.oar_objects_place(object) {
                    self.oar_count(|applied| applied.placed += 1);
                } else {
                    self.oar_count(|applied| applied.refused += 1);
                }
            }
            // The telehub fix-up's `RegionSettings.Save()` (775). The row is the
            // region's write worker's and not this thread's, and the admit is
            // fire-and-forget for the reason its own comment gives: a refused
            // queue reaches the operator through `region.settings-saves` and the
            // line the admit warns, and there is no caller here to answer.
            ObjectEvent::SaveSettings { telehub } => {
                let _ = self.admit_settings_save(SettingsSave::Telehub(telehub), None);
            }
        }
    }

    /// Every root the clear may delete: the live roots the region holds — the
    /// stored spans and the runtime layer's — minus the groups an avatar is
    /// wearing.
    ///
    /// `Scene.DeleteAllSceneObjects` (`Scene.cs` 2885-2913) walks `Entities`,
    /// which answers one entity per group, and deletes every group whose
    /// `IsAttachment` is false — its own doc comment says so at 2883 — so a worn
    /// group survives a non-merge `load oar` at the pin and must survive here.
    ///
    /// The walk is over every group the scene graph holds and not over the
    /// runtime layer alone. A group the region admitted from storage is one of
    /// those entities at the pin too: `LoadPrimsFromStorage` (`Scene.cs`
    /// 2466-2487) hands every row it read to `AddRestoredSceneObject(group,
    /// true, true)` at 2477, which reaches `Entities.Add` at `SceneGraph.cs`
    /// 501, and Ferroan's admitted groups are stored spans with no runtime part
    /// until something moves them out. A clear that read
    /// [`StoredScene::runtime_roots`] would therefore delete nothing in a region
    /// that opened from the store and place the archive beside what it should
    /// have removed, leaving the old rows standing because
    /// [`Scene::delete_without_trash`] is what queues the storage delete.
    /// [`StoredScene::live_roots`] is the enumeration, and the delete path
    /// already reaches a stored root: `parts_of` resolves `by_local_id` and
    /// `remove_group`'s stored branch marks the group removed and answers true.
    ///
    /// The worn filter is the pin's `IsAttachment` and reads the wear registry,
    /// which answers for an admitted group as well as a runtime one. The runtime
    /// layer holds no worn group's live state after an admit moves it out, but a
    /// group worn *after* the region started is runtime and is exactly what this
    /// filter is for.
    fn oar_object_roots(&self) -> Vec<u32> {
        self.objects
            .live_roots()
            .into_iter()
            .filter(|root| !self.objects.is_attachment(*root))
            .collect()
    }

    /// One archived group over the runtime layer, through the gates
    /// `SceneGraph.AddSceneObject` runs and no others.
    fn oar_objects_place(&mut self, object: OarObject) -> bool {
        let mut group = object.group;
        // Read off the group and not off `parts`: the shape test wants the root,
        // and the root moves into `parts` on the next line.
        let attachment = attachment_shaped(&group);
        let mut parts = std::mem::take(&mut group.parts);
        // The reader refuses a group with no `SceneObjectPart` elements
        // (`SceneObjectSerializer.FromXml2Format` answers null and
        // `oar/objects.rs` turns that into the abort), so this never fires; the
        // shape keeps the answer total and the count honest.
        if parts.is_empty() {
            log::warn!("ferroan-scene: an archived object carried no parts; it was not placed");
            return false;
        }

        // `AddRestoredSceneObject`'s clamp (`SceneGraph.cs` 300-347): a bound
        // that moved the position zeroes the root's velocities, and the pin's
        // loop writes the placed position to every part. The whole block sits
        // behind the guard at 303, `!((PCode == Prim) && State != 0)`, so an
        // attachment-shaped root skips it and keeps its archived position —
        // `clamped` is declared inside at 305, so nothing zeroes its velocities
        // either. The child loop is inside the pin's `if (clamped)` at 332 and
        // this one is not, which is the same behaviour rather than a wider one:
        // `SceneObjectPart.GroupPosition`'s getter reports the root's position
        // for any part whose `ParentID` is not 0 (`SceneObjectPart.cs` 894-895),
        // and the persister stores that getter (`PGSQLSimulationData.cs` 1838),
        // so a child's stored position is the root's whether or not a bound
        // moved. The load already clipped the position to the region and the
        // height band, so the clamp is idempotent on everything else that
        // reaches it.
        let (position, clamped) = if attachment {
            (parts[0].group_position, false)
        } else {
            clamp_position(parts[0].group_position, REGION_SIZE, MIN_HEIGHT)
        };
        parts[0].group_position = position;
        for part in parts[1..].iter_mut() {
            part.group_position = position;
        }
        if clamped {
            parts[0].velocity = [0.0; 3];
            parts[0].angular_velocity = [0.0; 3];
            parts[0].acceleration = [0.0; 3];
        }

        // `SceneGraph.AddSceneObject` 451-456 and 458-463: a zero uuid and an
        // uuid the scene graph already holds are both refused, and the caller
        // must not go on as if the object had been added. The pin logs an error
        // for the first and a debug for the second; both are warnings here,
        // because a restored object the scene will not hold is worth a line.
        if parts[0].uuid.is_nil() {
            log::warn!(
                "ferroan-scene: tried to add archived object {} with a zero uuid; it was not placed",
                parts[0].name
            );
            return false;
        }
        if self.objects.root_of_uuid(parts[0].uuid).is_some()
            || self.presences.contains_key(&parts[0].uuid)
        {
            log::warn!(
                "ferroan-scene: the scene graph already contains archived object {} {}; it was not placed",
                parts[0].name,
                parts[0].uuid
            );
            return false;
        }

        // The region's object bound has no C# counterpart — the pin checks no
        // capacity on its restored-object path — but it is Ferroan's documented
        // bound (D42), every other runtime add path spends it before it commits,
        // and this one spends it before any local id is drawn, so a region that is
        // already full keeps what it holds and the tail reports what it placed.
        // The linkset bound needs no gate here: the reader that parsed the group
        // already refused one past `region.linkset-prims` (`accept_parts`,
        // `xml_read.rs` 222).
        if !self.objects.room_for(parts.len() as u64, "oar-in") {
            log::warn!(
                "ferroan-scene: refused archived object {}({}): the region's prims are at their bound; it was not placed",
                parts[0].name,
                parts[0].uuid
            );
            return false;
        }

        // `AddSceneObject`'s `m_clampPrimSize` loop (`SceneGraph.cs` 474-487) and
        // the scale clamp `AttachToScene` reaches through `ApplyPhysics`
        // (`SceneObjectGroup.cs` 2408, the method at 3150) into
        // `ApplyPhysicsToParts` (3163) and `SceneObjectPart.ApplyPhysics` →
        // `AddToPhysics` → `ClampScale` (`SceneObjectPart.cs` 5039 and 5042);
        // `clamp_new_group` is that pair, and it clamps the parts that receive
        // an actor from the root's effective flags.
        // `AttachToScene` holds no clamp of its own.
        self.objects.clamp_new_group(&mut parts, None);

        // `AttachToScene` (`SceneObjectGroup.cs` 2378-2413) allocates fresh local
        // ids: the root first, then the children in `PartsInLinkOrder`'s stable
        // order, each child's `ParentID` the new root's. The load left every
        // `LocalId` at 0, which `reset_group_ids` and the pin's `ResetIDs` agree
        // on (`SceneObjectPart.cs` 3242-3249 zeroes `LocalId` and leaves
        // `ParentID` alone). The pin's root zero is guarded by the same
        // attachment test at 2383-2384, and this zero is not: an
        // attachment-shaped root there keeps the `ParentID` the archive gave it,
        // but `xml_read`'s `finish_parts` has already put 0 in that field
        // for every group (`xml_read.rs` 253, where the pin's
        // `SceneObjectSerializer.FromXml2Format` 277-349 and its `ProcessParentID`
        // 1033-1037 do not), so the archived value never reaches the frame and a
        // guard here could not be witnessed. `docs/found/Q219b.md` records the
        // divergence and the file that owns it. The scale clamp above carries no
        // guard at either pin: `AddSceneObject`'s `m_clampPrimSize` loop
        // (474-487) clamps every part of every group.
        let mut order: Vec<usize> = (1..parts.len()).collect();
        order.sort_by_key(|&index| parts[index].link_num);
        let root_id = self.local_ids.allocate();
        parts[0].local_id = root_id;
        parts[0].parent_id = 0;
        for &index in &order {
            parts[index].local_id = self.local_ids.allocate();
            parts[index].parent_id = root_id;
        }

        // `SceneGraph.AddSceneObject` 523-524 schedules the group's full update
        // with the anim and material override, reached from the OAR path through
        // the three-argument `AddRestoredSceneObject` overload's
        // `sendClientUpdates: true` (`Scene.cs` 2806-2809), and
        // `ScheduleGroupForUpdate` skips the whole group while no client is
        // connected.
        let clients = self.viewers.keys().any(|agent| self.is_open(agent));
        let schedules = link::plan_arrival(&parts, clients);

        // The commit installs the group over the runtime layer and stamps the
        // root the dirty mark `ForceInventoryPersistence` and `HasGroupChanged`
        // leave (`SceneGraph.cs` 355-359), so the next backup persists the group
        // where the load placed it.
        //
        // The pin's next line, `sceneObject.InvalidateDeepEffectivePerms()` at
        // `SceneGraph.cs` 360, has no counterpart here and needs none. The pin
        // flushes a cache of effective permission masks; Ferroan stores no such
        // cache, keeping only `ObjectPart`'s four base masks in `objects.rs` and
        // deriving the result on demand in `take.rs`'s
        // `current_and_folded_next_permissions`, so there is nothing to invalidate
        // and nothing can go stale across a load. `script_rez.rs` records the same
        // call the same way for the script-rez path. This is therefore not a
        // divergence from the pin, which is why `docs/found/Q219b.md` carries no
        // bullet for it.
        let meta = (group.from_item_id, group.rez_parameter);
        // No `CreateSelected`: an archive row is restored, not rezzed, and only
        // `RezObject`'s `RezSelected` arm asks for the flag.
        self.commit_new_group(&parts, &schedules, meta, false);

        // No `CanObjectEntry` gate and no script start: the pin's restored path
        // checks neither, and every other add path that starts scripts is Phase
        // 4's. The object is offered and the load goes on.
        self.offer_scheduled(&parts, &schedules);
        true
    }
}

impl TerrainFrame {
    /// The region's reader worker takes these once (Q219b): the jobs the frame
    /// admitted and the queue the walk pushes into, with that queue's writer so
    /// the reader taking it is the only writer the drain can see end. A second
    /// take answers `None`, as every other inbox's does. No production caller
    /// takes it yet — Q384's console command does — so no startup warning covers
    /// an untaken one.
    pub fn oar_object_inbox(&self) -> Option<OarObjectInbox> {
        let jobs = self
            .oar_jobs_rx
            .lock()
            .unwrap_or_else(|poison| poison.into_inner())
            .take()?;
        // Taken and not cloned, and the reason is the drain's `Disconnected` arm:
        // while the handle held a sender of its own the queue had one alive for
        // the region's whole life, so a reader that ended without its tail left
        // `busy` set and every later admission answered `Running` under
        // `oar.objects-concurrent`, against the `oar.objects-stopped` the reader
        // had already written. Both ends are options set together at open and
        // taken only here, so either is `None` exactly when the other is.
        let events = self
            .oar_events_tx
            .lock()
            .unwrap_or_else(|poison| poison.into_inner())
            .take()?;
        Some(OarObjectInbox { jobs, events })
    }

    /// Hand one archive to the region's reader (Q219b). The frame thread decides
    /// whether the load may start and the walk runs off it; nothing here reads a
    /// file or writes a row.
    ///
    /// The answer is the admission's and not the load's: it says whether the load
    /// started, and a load that started is still draining when this returns. A
    /// stopped frame answers [`TerrainError::Stopped`] without a request. A
    /// second load while one drains answers [`OarObjectsRefusal::Running`] and
    /// reports `oar.objects-concurrent`, one naming more than one scene answers
    /// [`OarObjectsRefusal::MultipleScenes`] and reports `oar.objects-scenes`, and
    /// one with no reader answers [`OarObjectsRefusal::ReaderGone`]; no refusal
    /// touches the load already running.
    ///
    /// The wait is a [`Pending`] for the reason every other request's is: the
    /// caller may be on the async runtime, and a load's answer is worth an await
    /// rather than a blocked thread.
    pub fn oar_objects_start(
        &self,
        job: OarObjectsJob,
    ) -> Result<Pending<Result<(), OarObjectsRefusal>>, TerrainError> {
        let (reply, done) = pending();
        self.request(Request::OarObjectsStart { job, reply })?;
        Ok(done)
    }

    /// What the last admitted load left: the walk's summary once its tail has
    /// arrived, and the commit side's counts while it is still draining. A read of
    /// shared state, so it needs neither the frame thread nor a request.
    pub fn oar_objects_state(&self) -> OarObjectState {
        self.oar_state
            .lock()
            .unwrap_or_else(|poison| poison.into_inner())
            .clone()
    }
}
