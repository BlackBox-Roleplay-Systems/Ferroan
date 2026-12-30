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
//   Source/OpenSim.Region.CoreModules/Avatar/Gestures/GesturesModule.cs
//   OpenSim-NGC/OpenSim-Tranquillity @ 7dbaf74dd6d4c520d31875b7e37a31fade29323a
// Ferroan changes: Copyright (c) 2026 Ferroan contributors,
// SPDX-License-Identifier: MIT

//! The gesture's own module (Q929): the two packets a viewer sends to say which
//! of its gestures are on, and the one job each of them posts.
//!
//! This file exists while `frame.rs` is being split (Q795), the way
//! [`super::scene_object_owner`] does for Q757's: the row's new scene methods
//! land here and `frame.rs` carries only the `mod` line and the call sites.
//!
//! The port of the pin's
//! `Source/OpenSim.Region.CoreModules/Avatar/Gestures/GesturesModule.cs` at
//! Pin10 `7dbaf74dd6` is this module's upper half — the two doors below, which
//! stand in for `ActivateGesture` (82-95) and `DeactivateGesture` (97-110) —
//! and its lower half is [`crate::gesture_save::perform_gesture`], because both
//! of the module's two calls are service calls and the frame thread runs none of
//! them (D39). The split is the one [`super::scene_attachment_save`] documents
//! for the worn attachment's save: the lower half is `perform_gesture` in
//! `crates/ferroan-region/src/gesture_save.rs`, which is this crate's neighbour
//! and not its own module, so it is named and not linked.
//!
//! A method this module's neighbours reach — the frame's own admission,
//! [`TerrainFrame::enqueue_inventory_op`] — is private to `frame` and reachable
//! from here as a child module, the way [`super::scene_object_owner`] reaches
//! `self.push`.

use super::*;

impl TerrainFrame {
    /// `ActivateGestures` (316, Q929): the region's post, carrying every
    /// `Data.ItemID` the packet listed in its own order. One job, no answer; a
    /// refused admission posts nothing, as the packet's other posts do.
    ///
    /// The packet's `AssetID` and its `GestureFlags` are not carried and cannot
    /// be. The pin's delegate names its two ids the wrong way round
    /// (`IClientAPI.cs` 406 against the call at `LLClientView.cs` 11514-11516)
    /// and its one subscriber reads only the id the packet calls `ItemID`
    /// (`GesturesModule.cs` 82-95), so `ActivateGesture`'s `assetId` parameter
    /// is dead; `GestureFlags` is read by neither handler.
    /// `docs/found/Q929.md` records the pair.
    pub fn activate_gestures(&self, agent: Uuid, items: Vec<Uuid>) -> Result<(), TerrainError> {
        self.post_gesture_flags(agent, items, true)
    }

    /// `DeactivateGestures` (317, Q929): the same door and the same absence of
    /// a third id — this packet's block carries `ItemID` and `GestureFlags`
    /// alone (`message_template.msg` 7018-7021), its handler reads the `ItemID`
    /// (`LLClientView.cs` 11530) and its module's delegate is named consistently
    /// at both ends (`IClientAPI.cs` 408, `GesturesModule.cs` 97).
    pub fn deactivate_gestures(&self, agent: Uuid, items: Vec<Uuid>) -> Result<(), TerrainError> {
        self.post_gesture_flags(agent, items, false)
    }

    /// The two doors' one body: reserve the job's place in
    /// `region.inventory-op-jobs` and hand the job to the queue the inventory
    /// worker holds the receiver of, the way [`Self::inventory_remove_items`]
    /// does for a removal and for the reason its own doc gives — the slot is
    /// counted before the job is built, so a refused packet allocates nothing.
    ///
    /// An empty list posts nothing and reserves nothing. The pin's two handlers
    /// walk `data` and do nothing per block, so an idless packet raises no event
    /// and makes no service call; a job with no item in it would spend a place
    /// in the bound and a read of nothing, and the answer back to the circuit is
    /// the same `Applied` either way. A nil id is *not* dropped here, and is not
    /// dropped in the worker either: `GetItem` on the zero UUID finds no row and
    /// the module's null branch logs, which is the pin's own answer to a packet
    /// that named nothing.
    fn post_gesture_flags(
        &self,
        agent: Uuid,
        items: Vec<Uuid>,
        active: bool,
    ) -> Result<(), TerrainError> {
        if items.is_empty() {
            return Ok(());
        }
        let Some(slot) = crate::inventory_ops::MoveSlot::take(&self.inventory_op_waiting) else {
            return Ok(());
        };
        self.enqueue_inventory_op(crate::inventory_ops::OpJob::Gesture(
            crate::inventory_ops::GestureJob {
                actor: agent,
                items,
                active,
                slot,
            },
        ));
        Ok(())
    }
}
