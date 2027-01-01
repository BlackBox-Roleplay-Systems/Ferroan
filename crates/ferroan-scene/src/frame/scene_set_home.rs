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
//   Source/OpenSim.Region.ClientStack.LindenUDP/LLClientView.cs
//   Source/OpenSim.Framework/LandData.cs
//   Source/OpenSim.Region.CoreModules/World/Land/LandObject.cs
//   OpenSim-NGC/OpenSim-Tranquillity @ 7dbaf74dd6d4c520d31875b7e37a31fade29323a
// Ferroan changes: Copyright (c) 2026 Ferroan contributors,
// SPDX-License-Identifier: MIT

//! The set-home request (Q658b, P5.9b): `TerrainFrame`'s one-slot post, the
//! scene handler behind the UDP `SetStartLocationRequest` (packet 324), and the
//! queue send that hands an admitted request to the region's set-home worker.
//!
//! The pin's handler is `LandManagementModule.ClientOnSetHome`
//! (`LandManagementModule.cs` 2646-2696) at Pin10
//! `7dbaf74dd6d4c520d31875b7e37a31fade29323a`, and it runs on the viewer's own
//! thread. Three of its reads block — the locality read and the universal
//! identifier read behind `IsLocalGridUser` and `GetUserUUI`
//! (`UserManagementModule.cs` 1326-1334, 1024, 1045) and the
//! `GridUserService.SetHome` write at 2684 — so D6 keeps them off the frame
//! thread and the region's worker makes them. This file is the pin's first half
//! and nothing more: the packet handler's own 255.5 substitution, the parcel
//! lookup, the telehub test, the one refusal that reads no service, and the
//! job. The decision is [`crate::parcels::set_home`], which the worker runs over
//! the facts it answers, so one function decides both halves and the two cannot
//! drift.
//!
//! The reply shape is the land buy's and not the name lookups': a bounded queue
//! of jobs one region worker drains, whose result comes back through
//! [`Request::SetHomeAlert`] and is delivered to one named viewer. It is the
//! only shape in the tree whose returning leg does that — the name lookups
//! never reach the frame at all, and the parcel-buy pass has no queue because
//! every read its decision makes is local.

use super::scene_state::SetHomeSlot;
use super::*;
use crate::parcels::set_home::{SET_HOME_FAILED, substitute_start_location};
use crate::set_home::{SetHomeJob, SetHomeLand};

impl TerrainFrame {
    /// `SetStartLocationRequest`. One inbound slot and no answer: the pin's
    /// handler returns nothing, and the alert the viewer gets rides its own
    /// feed (`SendAgentAlertMessage`, `LLClientView.cs` 3232-3244).
    pub fn set_home(
        &self,
        agent: Uuid,
        position: [f32; 3],
        look_at: [f32; 3],
    ) -> Result<(), TerrainError> {
        self.push(Inbound::SetHome {
            agent,
            position,
            look_at,
        })
    }
}

impl Scene {
    /// `ClientOnSetHome`'s first half (2646-2673): the substitution the packet
    /// handler ran, the parcel at the position, the telehub the group arm
    /// tests, and the queue send.
    ///
    /// Two of the pin's reads are here and one is not. `GetLandObject` (2649)
    /// is the frame's own parcel map and `land.ContainsPoint` (2673) the
    /// telehub group's position, both local, so both are decided now and frozen
    /// into the job: a parcel divided or a telehub moved before the worker runs
    /// cannot change what the viewer is told. `GetGroupPowers` (2657) is not —
    /// it reads the group service — so the worker answers it, over the group id
    /// frozen here.
    pub(super) fn apply_set_home(&mut self, agent: Uuid, position: [f32; 3], look_at: [f32; 3]) {
        // `LLClientView.cs` 9574-9590: the viewer's own limitation, worked
        // around before the handler runs. An agent the scene holds no presence
        // for keeps the sentinel, `TryGetScenePresence` answering false and
        // leaving the packet alone.
        let standing = self
            .presences
            .get(&agent)
            .map(|avatar| avatar.pose.position);
        let position = substitute_start_location(position, standing);

        // The parcel map the lookup reads, held by reference as the buy pass
        // holds it, so nothing below borrows the scene.
        let Some(map) = self.parcels.clone() else {
            // 2649's null: an empty land list answers nothing, inside the
            // region included, and 2652 speaks the bare failure.
            self.send(&agent, AvatarPacket::AgentAlert(SET_HOME_FAILED.to_owned()));
            return;
        };
        let Some(parcel) = map.at_metres(position[0], position[1]) else {
            // 2649's other null, the point outside the region.
            self.send(&agent, AvatarPacket::AgentAlert(SET_HOME_FAILED.to_owned()));
            return;
        };

        // 2659-2660 and 2673: the region's telehub group, and whether it stands
        // on this parcel. A nil uuid is the pin's `IsNotZero` refusal and a
        // group the store no longer holds is its null, so both answer false and
        // the group arm simply does not fire.
        let telehub_here = !self.telehub_object.is_nil()
            && self
                .objects
                .root_of_uuid(self.telehub_object)
                .and_then(|root| self.objects.part_positions(root))
                .is_some_and(|(absolute, _)| {
                    map.contains_point(parcel.local_id, absolute[0] as i32, absolute[1] as i32)
                });

        // The reservation, taken after every read that can refuse: a request
        // the pin turns away spends no slot, and one it admits allocates only
        // once the queue has taken it. A full queue is the one refusal in this
        // handler that is not the pin's — the pin runs on the viewer's own
        // thread and caps nothing — so it answers the string the pin answers
        // when the request cannot be honoured (2691) rather than nothing, as
        // the buy pass's refused send does. This handler is never silent.
        let Some(slot) = SetHomeSlot::take(&self.set_home_waiting) else {
            self.send(&agent, AvatarPacket::AgentAlert(SET_HOME_FAILED.to_owned()));
            return;
        };
        let job = SetHomeJob {
            agent,
            land: SetHomeLand {
                owner: parcel.owner,
                // 2657 reads `land.LandData.GroupID` whether or not the parcel
                // is deeded — `GroupID` (`LandData.cs` 350) and `IsGroupOwned`
                // (365) are separate fields — so a parcel tagged to a group the
                // deed never reached still carries its group id, and the pin's
                // `UUID.Zero` for a parcel no group owns freezes as `None`.
                group: (!parcel.group.is_nil()).then_some(parcel.group),
                // `LandObject.RegionUUID` (`LandObject.cs` 136-139) answers the
                // region's own id, which the scene holds as the value
                // `GridInstantMessage` reads (96-99).
                region: self.im_region_id,
            },
            telehub_here,
            position,
            look_at,
        };
        self.send_set_home_job(slot, job);
    }

    /// The queue send [`Self::apply_set_home`] ends with, the `send_buy_job`
    /// shape: the reservation is kept when the job is queued and its inbox
    /// frees it on receipt. A full queue reports the bound — the fallback
    /// refusal, the frame being the channel's one sender and the counter never
    /// trailing the queue — and answers the same alert the reservation above
    /// does; a closed queue logs its own line instead, the missing worker that
    /// is not the bound. The slot frees on the return either way.
    fn send_set_home_job(&self, slot: SetHomeSlot, job: SetHomeJob) {
        match self.set_home_tx.try_send(job) {
            Ok(()) => {
                // The job is queued; its inbox frees the slot when the
                // set-home worker takes it, so the frame keeps nothing.
                slot.keep();
            }
            Err(tokio::sync::mpsc::error::TrySendError::Full(job)) => {
                refuse(
                    REGION_SET_HOME_JOBS,
                    Kind::Hard,
                    SET_HOME_JOBS as u64,
                    (SET_HOME_JOBS as u64).saturating_add(1),
                    "set home",
                );
                self.send(
                    &job.agent,
                    AvatarPacket::AgentAlert(SET_HOME_FAILED.to_owned()),
                );
                // No `drop(job)` here or in the arm below: `SetHomeJob`
                // implements no `Drop`, so the call would only extend its
                // contained lifetimes, which `clippy::drop_non_drop` refuses.
                // The job ends with the arm and the slot with the function,
                // as the note above says.
            }
            Err(tokio::sync::mpsc::error::TrySendError::Closed(_job)) => {
                tracing::error!(
                    "ferroan-scene: the set-home queue is closed; the admitted request was dropped without a set-home worker"
                );
            }
        }
    }
}
