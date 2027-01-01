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
//   Source/OpenSim.Region.ClientStack.LindenUDP/LLClientView.cs
//   OpenSim-NGC/OpenSim-Tranquillity @ 7dbaf74dd6d4c520d31875b7e37a31fade29323a
// Ferroan changes: Copyright (c) 2026 Ferroan contributors,
// SPDX-License-Identifier: MIT

//! The parcel pass purchase (Q712): `TerrainFrame`'s one-slot post and the
//! scene handler behind `ClientParcelBuyPass`
//! (`LandManagementModule.cs` 556-669) at Pin10
//! `7dbaf74dd6d4c520d31875b7e37a31fade29323a`. The decision itself is the
//! port in [`crate::parcels::buy_pass`]; this file composes it with the
//! parcel map, the estate's `TaxFree`, the money module and the alert send,
//! the way the module composes them with its scene.

use super::*;
use crate::parcels::buy_pass::{
    LAND_PASS_SALE, MoneyOutcome, PassInput, PassStep, buy_pass_step, money_step_outcome,
};

impl TerrainFrame {
    /// `ParcelBuyPass`. One inbound slot, no answer: the pin's handler
    /// returns nothing, and the alerts the grants and refusals speak ride
    /// the buyer's own feed (`SendAgentAlertMessage`,
    /// `LLClientView.cs` 3232-3243).
    pub fn parcel_buy_pass(&self, agent: Uuid, local_id: i32) -> Result<(), TerrainError> {
        self.push(Inbound::ParcelBuyPass { agent, local_id })
    }
}

impl Scene {
    /// `ClientParcelBuyPass` (556-669) over the frame's own parcel map,
    /// estate word and money module.
    ///
    /// The parcel lookup is the pin's `m_landList.TryGetValue` (559-565): a
    /// missing parcel is a silent return, and the update path's
    /// `Invalid local land ID` warning (726-729) belongs to the update, not
    /// here. The estate's `TaxFree` is the handshake-derived word the access
    /// update reads (692-693's source, `map.estate_flags()`), and the clock
    /// is 599's `Util.UnixTimeSinceEpoch()` read the way the frame reads its
    /// wall clock.
    ///
    /// The money path (634-661) is where the frame departs from the pin's
    /// scheduling and nowhere else: the pin runs the `AmountCovered` /
    /// `MoveMoney` exchange and the store on its `WorkManager` pool (637),
    /// and the frame runs them inline — [D6](../../../../docs/DECISIONS.md)
    /// keeps the scene's stores on the frame thread, and the shipped
    /// module's answers are pure, so the inline run stores the same entry
    /// with no race against the frame.
    pub(super) fn apply_parcel_buy_pass(&mut self, agent: Uuid, local_id: i32) {
        let Some(map) = self.parcels.clone() else {
            return;
        };
        // 564-565.
        let Some(current) = map.by_local_id(local_id) else {
            return;
        };
        // 577's estate word, read before the borrow of the parcel below.
        let tax_free = map.estate_flags().tax_free;
        // 599's reading, and 640's region name, both taken before the input
        // borrows the parcel.
        let now = unix_seconds(self.wall_now());
        let region_name = self.region_info.sim_name.clone();
        let input = PassInput {
            pass_hours: current.pass_hours,
            pass_price: current.pass_price,
            owner: current.owner,
            group_owned: current.group_owned,
            flags: current.flags,
            tax_free,
            name: &current.name,
            region_name: &region_name,
            access: &current.access,
            target: agent,
            now,
        };
        // 634's `mm is not null`: the registration the pin's
        // RequestModuleInterface finds. The shipped module registers nothing
        // under any other name (Q614), which is what `enabled` carries.
        let has_money_module = self.money.enabled();
        match buy_pass_step(&input, has_money_module) {
            PassStep::Refuse => {}
            PassStep::Alert { text, modal } => {
                self.send(&agent, AvatarPacket::AgentAlertModal(text, modal));
            }
            PassStep::Grant { entry, remove } => {
                self.store_parcel_pass_entry(local_id, current, entry, remove);
            }
            PassStep::Money {
                cost,
                description,
                entry,
                remove,
            } => {
                // 642: the coverage question, then 650's transfer, which the
                // short circuit asks only when coverage passed, as the pin's
                // two returns do.
                let covered = self.money.amount_covered();
                let moved = covered
                    && self.money.move_money(
                        agent,
                        current.owner,
                        cost,
                        LAND_PASS_SALE,
                        &description,
                    );
                match money_step_outcome(&region_name, covered, moved) {
                    MoneyOutcome::Alert { text, modal } => {
                        self.send(&agent, AvatarPacket::AgentAlertModal(text, modal));
                    }
                    MoneyOutcome::Grant => {
                        self.store_parcel_pass_entry(local_id, current, entry, remove);
                    }
                }
            }
        }
    }

    /// The grant's store (656-658, 665-667): the target's own row goes and
    /// the new one appends, so the stored order moves the target's row to
    /// the end. The map replace stands in for the pin's
    /// `TriggerLandObjectUpdated` (659, 668) the way the access update's
    /// replace stands in for its `UpdateLandObject` (721-723): the pin's
    /// event is the land-stored one, whose store write is P2.0e4.w1's, so a
    /// granted pass lives in memory only.
    ///
    /// The append carries no bound, as the pin's does: the grant is a
    /// fourth writer that fills `Parcel.access` beside the three Q651
    /// bounded, and
    /// [D-Q712](../../../../docs/decisions/D-Q712-the-pass-grant-adds-no-bound.md)
    /// records the exemption.
    fn store_parcel_pass_entry(
        &mut self,
        local_id: i32,
        current: &crate::parcels::Parcel,
        entry: crate::parcels::LandAccess,
        remove: Option<usize>,
    ) {
        let Some(map) = self.parcels.clone() else {
            return;
        };
        let mut updated = current.clone();
        // The index comes from the same list the step scanned, so it is in
        // range; the guard keeps a future caller from panicking on one that
        // is not.
        if let Some(index) = remove
            && index < updated.access.len()
        {
            updated.access.remove(index);
        }
        updated.access.push(entry);
        if let Some(next) = map.replaced(local_id, updated) {
            self.parcels = Some(Arc::new(next));
        }
    }
}
