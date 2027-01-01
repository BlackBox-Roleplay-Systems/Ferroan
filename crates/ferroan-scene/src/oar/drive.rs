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
//   OpenSim-NGC/OpenSim-Tranquillity @ 7dbaf74dd6d4c520d31875b7e37a31fade29323a
// Ferroan changes: Copyright (c) 2026 Ferroan contributors,
// SPDX-License-Identifier: MIT

//! The reader half of the OAR object load (Q219b): the walk that runs off the
//! frame thread and the bounded queue it feeds the frame.
//!
//! The pin's `DearchiveRegion` (`ArchiveReadRequest.cs` 429-604 at Pin10
//! `7dbaf74dd6d4c520d31875b7e37a31fade29323a`) reads the archive, collects the
//! `objects/` members per scene and then places every one of them inside the
//! calling thread's single run: the clear at 553-557, `LoadParcels` at 561 and
//! `LoadObjects` at 562, all three on one thread with no queue between the
//! reader and the scene graph. Ferroan splits that run in two because the frame
//! thread owns the scene and may not do I/O (D39): [`run`] is the reader, and
//! it pushes what [`super::objects::load_oar_objects`] decided onto a bounded
//! channel that the frame's tick drains a bounded number of events at a time
//! (`frame/oar_objects.rs`).
//!
//! The order the queue carries is the order the pin's tail runs them in. The
//! walk answers one [`super::objects::ObjectLoad`] whose `events` are already
//! in that order — a `Clear` per scene on a non-merge load, then that scene's
//! `Place` events — and this module forwards them one at a time through a FIFO
//! channel, so the frame sees the clear before the placements and the scenes in
//! walk order. The tail is the last message: the counts, the telehub the
//! fix-up could not match and the abort text the pin's catch would have logged.
//!
//! One bound is this module's and it reports. `oar.objects-queue` is the depth
//! that separates the two threads: the walk tries to send each event and, when
//! the queue is full, reports the id once and waits for room, so a large archive
//! is delayed rather than dropped. The frame's own per-tick budget is
//! `oar.objects-per-frame`, which the frame reports and not this side.
//!
//! The owner rewrite stays with the walk, as it was in [`super::objects`]: it is
//! the only `await` there and it asks the region's user, group and alias
//! services, so it cannot run on the frame thread. Each load gets its own
//! [`OwnerResolver`], because the pin's three caches (`m_validUserUuids`,
//! `m_validGroupUuids` and `m_userAliases`) are per `DearchiveRegion` call and
//! `oar.owner-lookups` bounds one load's entries.

use std::collections::HashMap;
use std::sync::Arc;

use tokio::sync::mpsc;
use uuid::Uuid;

use super::objects::{ObjectEvent, ObjectOptions, SceneObjects, load_oar_objects};
use super::{OarSource, SimulatorRegion};
use crate::oar_owners::{OwnerLookups, OwnerOptions, OwnerResolver};

/// Events one OAR object load may leave for the frame before the walk has to
/// wait for it (Q219b), the bound `oar.objects-queue`. The pin has no queue and
/// therefore no bound; [`docs/limits/oar.objects-queue.md`](../../../../docs/limits/oar.objects-queue.md)
/// states this one's shape.
pub const OAR_OBJECT_QUEUE_DEPTH: usize = 256;

/// One archive the frame admitted, as the reader takes it.
///
/// Every field is the caller's: the bytes and their [`OarSource`] come from
/// whoever opened the archive, the region and the scene list from the region's
/// own identity, `live` from the scene state the load reads and leaves, and
/// `options` and `owners` from the load's options. Nothing here reads a file or
/// a store; the reader walks what it is given and the frame applies what the
/// walk decided.
pub struct OarObjectsJob {
    /// The archive's bytes.
    pub bytes: Arc<[u8]>,
    /// How the archive is to be walked: a gzip member, or a tar that can or
    /// cannot be read from the start again.
    pub source: OarSource,
    /// The region the archive is loaded into.
    pub root: SimulatorRegion,
    /// Every scene the archive may hold, in the walk's order.
    pub scenes: Vec<SimulatorRegion>,
    /// The caller's per-scene live state, seeded at region startup and left
    /// holding what the load placed. The load reads one entry per scene it
    /// finds and stops when a scene has none.
    pub live: HashMap<Uuid, SceneObjects>,
    /// The placement options: the region's size, the merge flags, the
    /// displacement, the rotation and the bounding cube.
    pub options: ObjectOptions,
    /// The three load options the owner rewrite reads (`default-user`,
    /// `no-defaultuser` and `lookup-aliases`).
    pub owners: OwnerOptions,
}

/// What the walk hands the frame: the decided events in the pin's order, then
/// the load's own summary as its last message.
#[derive(Debug)]
pub enum OarObjectMessage {
    /// One event the walk decided, in the order the pin's tail would run it.
    Event(ObjectEvent),
    /// The walk's summary, last. Its arrival is what tells the frame the load
    /// is finished and a second one may be admitted.
    Tail(OarObjectTail),
}

/// What [`super::objects::load_oar_objects`] counted, reduced to what the frame
/// and its caller carry forward.
///
/// Not [`super::OarReport`]: that struct holds every member the walk opened and
/// every region it matched, which is the archive's own description and not the
/// load's outcome, and it would be the largest message on the queue.
#[derive(Clone, Debug)]
pub struct OarObjectTail {
    /// Objects placed (`loaded`).
    pub loaded: usize,
    /// Objects a merge skipped because the scene already held their id
    /// (`mergeskip`).
    pub mergeskip: usize,
    /// Objects the bounding cube, the displacement clip or a held id ignored
    /// (`ignored`).
    pub ignored: usize,
    /// The live telehub id no loaded object matched, when the load warned and
    /// zeroed it. The first scene's, as `ObjectLoad` carries it.
    pub telehub_missing: Option<Uuid>,
    /// The member that would not parse, when the load stopped on one.
    pub unreadable: Option<String>,
    /// The abort text the pin's catch would have logged, when the load stopped.
    pub error: Option<String>,
    /// The scenes the load reached, in walk order.
    pub scenes: Vec<Uuid>,
}

/// The reader's loop: one job at a time, the walk off the frame thread and
/// every event it produces pushed into the queue the frame drains.
///
/// One long-lived task owns the queue, as every other bounded worker in the
/// region does: the frame refuses a second job while one is draining
/// (`oar.objects-concurrent`), so nothing here spawns per call and nothing here
/// is ever given two jobs at once. The loop ends when the job queue closes,
/// which is the frame's shutdown, and when the frame's own queue closes under a
/// load in flight, which [`push`] reports as `oar.objects-stopped` — a region
/// stop has no other readout on this side.
pub async fn run<L, F>(
    mut jobs: mpsc::Receiver<OarObjectsJob>,
    events: mpsc::Sender<OarObjectMessage>,
    lookups: F,
) where
    L: OwnerLookups + Send,
    F: Fn() -> L,
{
    while let Some(job) = jobs.recv().await {
        if !load_one(job, &lookups, &events).await {
            // The frame is gone: its receiver dropped, so nothing would ever
            // drain this queue. The loop ends with it.
            return;
        }
    }
}

/// One job end to end, which is the whole of what [`run`] does to a job.
///
/// Separate from the loop so the one job's walk is readable on its own and its
/// abandonment is one answer and not a loop condition. Answers false when the
/// frame's queue closed, which is the abandonment [`run`]'s loop ends on.
async fn load_one<L, F>(
    job: OarObjectsJob,
    lookups: &F,
    events: &mpsc::Sender<OarObjectMessage>,
) -> bool
where
    L: OwnerLookups,
    F: Fn() -> L,
{
    // Whether the current wait for room has been reported. A walk that waits
    // reports `oar.objects-queue` once and stays quiet until a send succeeds
    // again, so one blocked load leaves one readout per wait and not one per
    // event; the flag is this job's, so a second load reports again.
    let mut reported = false;
    let OarObjectsJob {
        bytes,
        source,
        root,
        scenes,
        mut live,
        options,
        owners,
    } = job;
    let mut resolver = OwnerResolver::new(lookups(), owners);
    let load = load_oar_objects(
        &mut resolver,
        &root,
        &scenes,
        &bytes,
        source,
        &mut live,
        &options,
    )
    .await;
    for event in load.events {
        if !push(events, OarObjectMessage::Event(event), &mut reported).await {
            return false;
        }
    }
    push(
        events,
        OarObjectMessage::Tail(OarObjectTail {
            loaded: load.loaded,
            mergeskip: load.mergeskip,
            ignored: load.ignored,
            telehub_missing: load.telehub_missing,
            unreadable: load.unreadable,
            error: load.report.error.clone(),
            scenes: load.report.loaded_scenes.clone(),
        }),
        &mut reported,
    )
    .await
}

/// One message into the queue. Tries first, reports `oar.objects-queue` once
/// per wait for room and then waits, so nothing is dropped and one blocked load
/// leaves one readout per wait. Answers false when the frame's receiver is gone,
/// which is the abandonment this module reports as `oar.objects-stopped`.
async fn push(
    events: &mpsc::Sender<OarObjectMessage>,
    message: OarObjectMessage,
    reported: &mut bool,
) -> bool {
    match events.try_send(message) {
        Ok(()) => {
            *reported = false;
            true
        }
        Err(mpsc::error::TrySendError::Closed(_)) => {
            abandoned();
            false
        }
        Err(mpsc::error::TrySendError::Full(message)) => {
            if !*reported {
                *reported = true;
                ferroan_diag::refuse(
                    ferroan_diag::OAR_OBJECT_QUEUE,
                    ferroan_diag::Kind::Soft,
                    OAR_OBJECT_QUEUE_DEPTH as u64,
                    OAR_OBJECT_QUEUE_DEPTH as u64 + 1,
                    "oar object load",
                );
            }
            // The wait is the frame's budget, not a timeout: the drain runs
            // every tick, so a full queue empties on its own. A frame that
            // dropped its receiver while this waited answers `Closed`, below.
            let sent = events.send(message).await.is_ok();
            // The wait is over, so the next one reports again.
            *reported = false;
            if !sent {
                // The frame closed the queue while this waited, which is the
                // same abandonment as the `Closed` above and gets the same
                // readout. Without it a stop landing inside a back-pressure
                // wait would end a load with nothing on the record, which is
                // the one outcome this module's bound exists to prevent.
                abandoned();
            }
            sent
        }
    }
}

/// The frame's receiver is gone: the run loop broke on a stop, or the scene went
/// with it. The load is abandoned where it stands and the objects it already
/// placed stay placed, which is a real outcome and not a silent one, so it
/// reports. `configured` and `observed` are both one because the bound is "a
/// load has a frame to drain it" and this is the one case where it does not.
fn abandoned() {
    ferroan_diag::refuse(
        ferroan_diag::OAR_OBJECTS_STOPPED,
        ferroan_diag::Kind::Hard,
        1,
        1,
        "oar object load",
    );
    log::warn!(
        "ferroan-scene: the OAR object queue closed under the load; the objects it had placed stay placed and the rest were not loaded"
    );
}

// Every `#[tokio::test]` body in this module holds `crate::parcels::limits_lock`
// for its whole length, so the guard spans the `.await` points below it and
// `clippy::await_holding_lock` fires on each. The hazard that lint names - an
// executor thread blocked on a mutex another thread holds - cannot occur here:
// the lock is a test-only serializer over the process-global counter, each
// `#[tokio::test]` runs on its own current-thread runtime, no other task on that
// thread asks for this lock, and nothing the code under test takes it. The
// workspace's other nine sites carry the same allow per function (`objects.rs`
// five, `settings.rs` two, `estate_store.rs` two); it is stated once for the
// module because the reason is identical four times over and a reader who lands
// on any one of them finds it here.
#[cfg(test)]
mod tests {
    #![allow(clippy::await_holding_lock)]

    use super::*;

    /// The two ids this module's reads name, taken from the catalog so a renamed
    /// id cannot leave a test reading a counter nothing writes.
    const QUEUE: &str = ferroan_diag::OAR_OBJECT_QUEUE;
    const STOPPED: &str = ferroan_diag::OAR_OBJECTS_STOPPED;

    fn message() -> OarObjectMessage {
        OarObjectMessage::Tail(OarObjectTail {
            loaded: 0,
            mergeskip: 0,
            ignored: 0,
            telehub_missing: None,
            unreadable: None,
            error: None,
            scenes: Vec::new(),
        })
    }

    /// The process-global counter for one id and action, read the way every
    /// other bound test in the workspace reads it.
    fn hits(id: &str) -> u64 {
        let needle = format!("ferroan_limit_hits_total{{limit=\"{id}\",action=\"refuse\"}} ");
        ferroan_diag::metrics()
            .lines()
            .find_map(|line| line.strip_prefix(&needle)?.parse().ok())
            .unwrap_or(0)
    }

    /// A queue that never fills reports nothing, and every message arrives in
    /// the order it went in.
    #[tokio::test]
    async fn a_queue_with_room_reports_nothing() {
        let (sender, mut receiver) = mpsc::channel(2);
        let mut reported = false;
        let _limits = crate::parcels::limits_lock();
        let before = hits(QUEUE);
        assert!(push(&sender, message(), &mut reported).await);
        assert!(push(&sender, message(), &mut reported).await);
        assert!(!reported, "a send that did not wait reports nothing");
        assert_eq!(hits(QUEUE), before, "and leaves the counter alone");
        assert!(receiver.recv().await.is_some());
        assert!(receiver.recv().await.is_some());
    }

    /// The queue full is a delay and not a drop: the walk waits for the frame,
    /// one readout covers the wait, and the second message still arrives.
    #[tokio::test]
    async fn a_full_queue_reports_once_and_loses_nothing() {
        let (sender, mut receiver) = mpsc::channel(1);
        let mut reported = false;
        let _limits = crate::parcels::limits_lock();
        let before = hits(QUEUE);

        assert!(push(&sender, message(), &mut reported).await);
        // The second message finds the queue full and waits. The waiter runs on
        // this task, so the drain has to be one of its own.
        let drain = tokio::spawn(async move {
            let first = receiver.recv().await;
            let second = receiver.recv().await;
            (first, second)
        });
        assert!(
            push(&sender, message(), &mut reported).await,
            "the walk's wait delivers the message"
        );
        let (first, second) = drain.await.expect("the drain finishes");
        assert!(first.is_some(), "the first message is delivered");
        assert!(second.is_some(), "so is the one that waited");
        assert_eq!(hits(QUEUE), before + 1, "one wait, one readout");
        // The wait is over, so a second one reports again rather than staying
        // quiet for the life of the process.
        assert!(!reported, "a finished wait clears the flag");
    }

    /// A frame that is gone answers false, and the reader's loop ends with it
    /// instead of pushing into a queue nothing drains. The abandonment is the
    /// region stop's defined answer for a load already in flight, so it reports
    /// rather than passing quietly.
    #[tokio::test]
    async fn a_closed_queue_ends_the_reader_and_reports_the_stop() {
        let (sender, receiver) = mpsc::channel::<OarObjectMessage>(1);
        drop(receiver);
        let mut reported = false;
        let _limits = crate::parcels::limits_lock();
        let before = hits(STOPPED);
        let queue_before = hits(QUEUE);
        assert!(!push(&sender, message(), &mut reported).await);
        assert_eq!(hits(STOPPED), before + 1, "the abandoned load reports once");
        assert_eq!(
            hits(QUEUE),
            queue_before,
            "and not the queue's own count, which never filled"
        );
    }

    /// A stop landing inside a back-pressure wait abandons the load the same way
    /// and leaves the same readout. The full queue is the only state in which the
    /// walk waits at all, so without this the one window a stop can land in — a
    /// frame already 256 events behind — would end a load with nothing on the
    /// record, which is the outcome `oar.objects-stopped` exists to prevent.
    #[tokio::test]
    async fn a_stop_during_the_wait_for_room_reports_the_abandonment() {
        let (sender, receiver) = mpsc::channel::<OarObjectMessage>(1);
        // Fill it before the wait starts, so the walk's own `try_send` answers
        // `Full` and reaches the wait. Nothing drains it, so it stays full.
        assert!(sender.try_send(message()).is_ok());
        let _limits = crate::parcels::limits_lock();
        let before = hits(STOPPED);
        let queue_before = hits(QUEUE);
        let waiting = {
            let sender = sender.clone();
            tokio::spawn(async move {
                let mut reported = false;
                push(&sender, message(), &mut reported).await
            })
        };
        // The spawned task does not run until this one yields, and a
        // `try_send` on a channel whose receiver is gone answers `Closed`
        // even with the buffer full, so the receiver has to outlive the
        // walk's first poll or the test re-runs the closed arm and witnesses
        // nothing the closed-queue test does not. One yield lets it see
        // `Full`, report the queue's own id and park in `send`; the queue
        // counter moving is the witness it got that far.
        tokio::task::yield_now().await;
        assert_eq!(
            hits(QUEUE),
            queue_before + 1,
            "the walk reached the wait and reported it"
        );
        // The stop lands here, inside the wait: the queue is full and the
        // walk is parked in `send`.
        drop(receiver);
        assert!(
            !waiting.await.expect("the wait answers"),
            "a queue closed under the wait abandons the load"
        );
        assert_eq!(
            hits(STOPPED),
            before + 1,
            "and leaves the readout a queue that was already closed leaves"
        );
    }
}
