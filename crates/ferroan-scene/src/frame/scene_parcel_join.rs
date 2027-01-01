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
//   Source/OpenSim.Region.ClientStack.LindenUDP/LLClientView.cs
//   Source/OpenSim.Region.CoreModules/World/Land/LandManagementModule.cs
//   Source/OpenSim.Region.Framework/Scenes/Scene.cs
//   OpenSim-NGC/OpenSim-Tranquillity @ 7dbaf74dd6d4c520d31875b7e37a31fade29323a
// Ferroan changes: Copyright (c) 2026 Ferroan contributors,
// SPDX-License-Identifier: MIT

//! The parcel join's doors (Q650): the region's post into the frame's
//! inbound queue, and the frame's apply behind it — `TerrainFrame::parcel_join`
//! and `Scene::apply_parcel_join`.
//!
//! This file exists while `frame.rs` is being split (Q795c moves the
//! `impl Scene` banner groups into `frame/scene_<area>.rs`): the row's new
//! scene methods land here and `frame.rs` carries only the `mod` line, per
//! the busy-file rule the dispatcher set for this item. The port of
//! `LandManagementModule.Join` (1347-1414) itself is
//! [`crate::parcels::join`]; the frame's part is the fold, the swap and the
//! pin's two sends.

use super::*;

impl TerrainFrame {
    /// `ParcelJoin` (Q650). One inbound slot, no answer: the pin's
    /// `HandleParcelJoin` (LLClientView.cs 10892-10899) sends nothing back on
    /// a refusal, and different owners or a single parcel return with no
    /// alert (`LandManagementModule.cs` 1378-1380, 1389-1394).
    pub fn parcel_join(
        &self,
        agent: Uuid,
        west: i32,
        south: i32,
        east: i32,
        north: i32,
    ) -> Result<(), TerrainError> {
        self.push(Inbound::ParcelJoin {
            agent,
            west,
            south,
            east,
            north,
        })
    }
}

impl Scene {
    /// `LandManagementModule.Join` (1347-1414) through
    /// `ClientOnParcelJoinRequest` (1700-1703), which passes
    /// `remote_client.AgentId` as `attempting_user_id`.
    ///
    /// The pin's sends run after the map is swapped in and in its order: the
    /// master's properties to the avatars over the result (1412,
    /// `SendLandUpdateToAvatarsOverMe`), then the overlay to every client
    /// (1413, `ForEachClient(SendParcelOverlay)`). A selection the pin refuses
    /// stores nothing and sends nothing, and sends no alert.
    ///
    /// The pin's `TriggerParcelPrimCountTainted` (1411) is not fired, for the
    /// reason `apply_parcel_divide` records: its only subscriber is
    /// `PrimCountModule`, whose handler sets the flag that distrusts the
    /// module's own deltas and nothing on the wire reads it, and Ferroan keeps
    /// no incremental counter — `ParcelMap::joined` recounts every owner's
    /// total from the stored parcels, which is the answer the flag would have
    /// forced. docs/found/Q650.md records it.
    pub(super) fn apply_parcel_join(
        &mut self,
        agent: Uuid,
        west: i32,
        south: i32,
        east: i32,
        north: i32,
    ) {
        let Some(map) = self.parcels.clone() else {
            return;
        };
        // Key presence is membership, as `apply_parcel_divide` reads it.
        let groups = self.login_groups(agent);
        let (administrator, estate_staff, _estate, _resell) = self.edit_answers(&map, agent);
        let Some(outcome) = map.joined(
            west,
            south,
            east,
            north,
            &crate::parcels::divide::DivideContext {
                agent,
                memberships: &|group| groups.get(&group).copied(),
                administrator,
                permissions: self.permission_mode,
                estate_staff,
                allow_land_join_divide: self.allow_land_join_divide,
            },
        ) else {
            return;
        };
        // Q224: the pin's `performFinalLandJoin` (899-918) sums the slave's dwell
        // into the master, then `removeLandObject(slave)` (916) and
        // `UpdateLandObject(master)` (917) — the first firing
        // `TriggerLandObjectRemoved`, which `Scene.cs` 954 wires to
        // `RemoveLandObject`, the second firing `TriggerLandObjectUpdated` and so
        // `TriggerLandObjectAdded`, which `Scene.cs` 953 wires to
        // `StoreLandObject`. `Join::removed` is the pin's own list of the local
        // ids 916 dropped; the id each removal takes is that parcel's
        // `GlobalID`, read from the map the join replaces, because a removed
        // parcel keeps its slot in the new map's vector with its local id
        // zeroed. The master is stored from the new map.
        //
        // The pin removes each slave and then stores the master, per slave; this
        // queues the removals and then the one store. `write_land` runs a
        // message's removals before its store, so that is the order reaching the
        // table whether the two flushes stay apart or a full channel collapses
        // them onto one message.
        //
        // The two sets are disjoint parcels — a slave's `GlobalID` is its own —
        // so the order changes no row once both halves commit. What it changes is
        // the state a crash or a failed removal leaves behind: the master's stored
        // bitmap covers the slaves' cells, so a store committing over slave rows
        // still standing lets the next load read an older slave back.
        let crate::parcels::join::Join {
            master,
            removed,
            map: joined,
        } = outcome;
        let removed: Vec<Uuid> = removed
            .iter()
            .filter_map(|local_id| map.by_local_id(*local_id).map(|parcel| parcel.id))
            .collect();
        let next = Arc::new(joined);
        self.parcels = Some(Arc::clone(&next));
        self.queue_land_removals(removed);
        if let Some(land) = Self::stored_land_write(&next, master.local_id) {
            self.queue_land_write(land);
        }
        // 1412: the master's properties to the avatars over the result — the
        // union is already in the grid, so `ContainsPoint` reads it.
        self.send_land_update_over(master.local_id);
        // 1413: the overlay to every client.
        for (agent, _local) in self.viewer_order() {
            self.send_parcel_overlay(agent);
        }
    }
}
