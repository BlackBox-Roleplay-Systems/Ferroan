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
//   Source/OpenSim.Region.CoreModules/World/Land/LandManagementModule.cs
//   Source/OpenSim.Region.CoreModules/Framework/UserManagement/UserManagementModule.cs
//   Source/OpenSim.Framework/LandData.cs
//   Source/OpenSim.Region.CoreModules/World/Land/LandObject.cs
//   OpenSim-NGC/OpenSim-Tranquillity @ 7dbaf74dd6d4c520d31875b7e37a31fade29323a
// Ferroan changes: Copyright (c) 2026 Ferroan contributors,
// SPDX-License-Identifier: MIT

//! The queue one set-home request travels on (P5.9b, Q658b), mirroring
//! [`BuyInbox`](crate::buy::BuyInbox) and
//! [`TakeInbox`](crate::take::TakeInbox).
//!
//! The pin's `ClientOnSetHome` (`LandManagementModule.cs` 2646-2696) runs on
//! the caller's thread and makes three service calls itself: the locality read
//! and the user identifier read behind `IsLocalGridUser` and `GetUserUUI`
//! (`UserManagementModule.cs` 1326-1334, 1024, 1045) and the write at 2684.
//! None of them may run on the frame thread, so the frame freezes the facts it
//! can read locally and the region's worker answers the rest, then posts the
//! alert back through `TerrainFrame::set_home_alert`.
//!
//! The job carries the parcel the frame found rather than the position alone,
//! for the same reason the buy job carries its snapshot: the worker's gates
//! read what the frame froze, so a parcel divided or a telehub moved between
//! the request and the job cannot change the decision the viewer is told about.

use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

use tokio::sync::mpsc::{Receiver, error::TryRecvError};
use uuid::Uuid;

/// The parcel at a set-home request's position, as `GetLandObject`
/// (`LandManagementModule.cs` 978 -> 972 -> 1029) found it. The three fields
/// are what the pin's chain and write read: the owner the land-owner arm
/// compares (2669), the group whose powers the group arm tests (2657, 2671)
/// and the region the write names as the home (2684).
#[derive(Clone, Debug, PartialEq)]
pub struct SetHomeLand {
    /// `land.LandData.OwnerID` (2669).
    pub owner: Uuid,
    /// `land.LandData.GroupID` (2657): `None` when the parcel's group id is
    /// the `UUID.Zero` the pin's `GroupID` carries for a parcel no group owns,
    /// `Some` otherwise — whether or not the parcel is deeded, because 2657
    /// reads `GroupID` and never `IsGroupOwned` (`LandData.cs` 350 and 365 are
    /// separate fields).
    pub group: Option<Uuid>,
    /// `land.RegionUUID` (2684), which `LandObject.cs` 136-139 answers from
    /// the region's own id.
    pub region: Uuid,
}

/// One admitted set-home request and the facts the frame froze for it.
#[derive(Clone, Debug, PartialEq)]
pub struct SetHomeJob {
    /// The viewer who asked, `remoteClient.AgentId` (2664).
    pub agent: Uuid,
    /// The parcel at the position, as `GetLandObject` (2649 -> 978 -> 1029)
    /// found it. Never `None`: the frame answers the null-land refusal itself,
    /// immediately and without spending a queue slot, because that refusal is
    /// the pin's first and reads no service.
    pub land: SetHomeLand,
    /// Whether the region's telehub stands on that parcel (2659-2660, 2673).
    pub telehub_here: bool,
    /// The request's position (2684), the frame's own copy of what the packet
    /// carried after the pin's 255.5 substitution.
    pub position: [f32; 3],
    /// The request's look-at (2684), which the decision does not read.
    pub look_at: [f32; 3],
}

/// The queue the frame's set-home requests travel on, mirroring
/// [`BuyInbox`](crate::buy::BuyInbox): the region's set-home worker takes the
/// receiver once and answers each admitted job.
pub struct SetHomeInbox {
    rx: Receiver<SetHomeJob>,
    waiting: Arc<AtomicUsize>,
}

impl SetHomeInbox {
    /// Pair a receiver with the counter the frame reserves against.
    pub fn new(rx: Receiver<SetHomeJob>, waiting: Arc<AtomicUsize>) -> Self {
        Self { rx, waiting }
    }

    /// Take the next job, freeing its slot when one arrives. `None` once the
    /// channel is closed and drained.
    pub async fn recv(&mut self) -> Option<SetHomeJob> {
        let job = self.rx.recv().await?;
        self.free_slot();
        Some(job)
    }

    /// The non-blocking [`Self::recv`].
    pub fn try_recv(&mut self) -> Result<SetHomeJob, TryRecvError> {
        match self.rx.try_recv() {
            Ok(job) => {
                self.free_slot();
                Ok(job)
            }
            Err(error) => Err(error),
        }
    }

    fn free_slot(&self) {
        self.waiting.fetch_sub(1, Ordering::AcqRel);
    }
}
