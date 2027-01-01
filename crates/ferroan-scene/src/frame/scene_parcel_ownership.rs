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
//   Source/OpenSim.Region.CoreModules/World/Permissions/PermissionsModule.cs
//   Source/OpenSim.Region.Framework/Scenes/Scene.cs
//   Source/OpenSim.Region.CoreModules/World/Land/LandObject.cs
//   OpenSim-NGC/OpenSim-Tranquillity @ 7dbaf74dd6d4c520d31875b7e37a31fade29323a
// Ferroan changes: Copyright (c) 2026 Ferroan contributors,
// SPDX-License-Identifier: MIT

//! The parcel ownership handlers (Q746, P5.6): the region's three posts into
//! the frame's inbound queue and the frame's apply behind them —
//! `TerrainFrame::parcel_release`, `parcel_reclaim` and `parcel_deed_to_group`,
//! and `Scene::apply_parcel_release`, `apply_parcel_reclaim`, `apply_parcel_deed`
//! with the `send_ownership_update` both audiences ride.
//!
//! This file exists while `frame.rs` is being split (Q795c): the row's new
//! scene methods land here and `frame.rs` carries only the `mod` line, per the
//! busy-file rule the dispatcher set for this item, the way
//! [`super::scene_parcel_join`] does for Q650's. The port of the three pin
//! handlers and their gates is [`crate::parcels::ownership`]; the frame's part
//! is the store swap, the `StoreLandObject` each of the pin's three handlers
//! stores through (Q702) and the two sends.

use super::*;

impl TerrainFrame {
    /// `ParcelRelease` (Q746): the parcel's abandon. One inbound slot, no
    /// answer; a full queue drops it, as the packet's other posts do.
    pub fn parcel_release(&self, agent: Uuid, local_id: i32) -> Result<(), TerrainError> {
        self.push(Inbound::ParcelRelease { agent, local_id })
    }

    /// `ParcelReclaim` (Q746): the parcel's reclaim. One inbound slot, no
    /// answer.
    pub fn parcel_reclaim(&self, agent: Uuid, local_id: i32) -> Result<(), TerrainError> {
        self.push(Inbound::ParcelReclaim { agent, local_id })
    }

    /// `ParcelDeedToGroup` (Q746): the parcel's deed to its own group. One
    /// inbound slot, no answer.
    pub fn parcel_deed_to_group(
        &self,
        agent: Uuid,
        local_id: i32,
        group_id: Uuid,
    ) -> Result<(), TerrainError> {
        self.push(Inbound::ParcelDeedToGroup {
            agent,
            local_id,
            group_id,
        })
    }
}

impl Scene {
    /// `ClientOnParcelAbandonRequest` (`LandManagementModule.cs` 1750-1772,
    /// Q746): the gate, the estate-owner reset, the store and the sends. An
    /// unknown local id stores and sends nothing, as
    /// `m_landList.TryGetValue`'s false branch does, and a refused gate is
    /// the pin's silent return.
    pub(super) fn apply_parcel_release(&mut self, agent: Uuid, local_id: i32) {
        let Some(map) = self.parcels.clone() else {
            return;
        };
        let Some(current) = map.by_local_id(local_id) else {
            return;
        };
        // Key presence is membership, the fold `apply_parcel_properties`
        // makes; the deed gate's `GetGroupPowers` reads the powers the same
        // map carries (docs/found/Q746.md).
        let groups = self.login_groups(agent);
        let ctx = crate::parcels::ownership::OwnershipContext {
            agent,
            memberships: &|group| groups.get(&group).copied(),
            administrator: self.is_administrator(agent),
            permissions: self.permission_mode,
            estate_staff: map.is_estate_staff(agent),
            // `m_scene.GetScenePresence(agent)` (PermissionsModule.cs
            // 1187-1189), which only the deed gate reads.
            present: self.presences.contains_key(&agent),
            estate_owner: map.estate_owner(),
        };
        let Some(updated) = crate::parcels::ownership::abandon(current, &ctx) else {
            return;
        };
        let Some(next) = map.replaced(local_id, updated) else {
            return;
        };
        // Q702: 1768's `UpdateLandObject` is the store and runs before the two
        // sends at 1769-1770, so the write is queued here. `Scene.cs` 953 is
        // the handler; the door is the parcel edit's (Q648) and the divide's
        // (Q224), so the frame thread runs no SQL (D6). P5.6 assigns this
        // reopen — "the parcel reopen is P5.4d for a second parcel" — and the
        // pin has no gate on which parcel is stored.
        let queued = Self::stored_land_write(&next, local_id);
        self.parcels = Some(Arc::new(next));
        if let Some(land) = queued {
            self.queue_land_write(land);
        }
        self.send_ownership_update(local_id);
    }

    /// `ClientOnParcelReclaim` (`LandManagementModule.cs` 1774-1799, Q746):
    /// the abandon reset plus the claim time and the three avatar fields, and
    /// the same sends. The claim time is `Util.UnixTimeSinceEpoch` (1786),
    /// the frame's unix seconds as the land paths read them.
    pub(super) fn apply_parcel_reclaim(&mut self, agent: Uuid, local_id: i32) {
        let Some(map) = self.parcels.clone() else {
            return;
        };
        let Some(current) = map.by_local_id(local_id) else {
            return;
        };
        let groups = self.login_groups(agent);
        let ctx = crate::parcels::ownership::OwnershipContext {
            agent,
            memberships: &|group| groups.get(&group).copied(),
            administrator: self.is_administrator(agent),
            permissions: self.permission_mode,
            estate_staff: map.is_estate_staff(agent),
            present: self.presences.contains_key(&agent),
            estate_owner: map.estate_owner(),
        };
        let now = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap_or_default()
            .as_secs() as i32;
        let Some(updated) = crate::parcels::ownership::reclaim(current, &ctx, now) else {
            return;
        };
        let Some(next) = map.replaced(local_id, updated) else {
            return;
        };
        // Q702: 1795's `UpdateLandObject` before the sends at 1796-1797, the
        // claim time it wrote at 1786 included. The door and the order are
        // [`Self::apply_parcel_release`]'s, two lines above.
        let queued = Self::stored_land_write(&next, local_id);
        self.parcels = Some(Arc::new(next));
        if let Some(land) = queued {
            self.queue_land_write(land);
        }
        self.send_ownership_update(local_id);
    }

    /// `ClientOnParcelDeedToGroup` (`LandManagementModule.cs` 1884-1901,
    /// Q746): the group check, the gate, `LandObject.DeedToGroup` (772-784)
    /// and the same sends. The packet the circuit posts carries the group the
    /// viewer named; a zero or foreign group is the pin's silent return
    /// (1894-1895).
    pub(super) fn apply_parcel_deed(&mut self, agent: Uuid, local_id: i32, group_id: Uuid) {
        let Some(map) = self.parcels.clone() else {
            return;
        };
        let Some(current) = map.by_local_id(local_id) else {
            return;
        };
        let groups = self.login_groups(agent);
        let ctx = crate::parcels::ownership::OwnershipContext {
            agent,
            memberships: &|group| groups.get(&group).copied(),
            administrator: self.is_administrator(agent),
            permissions: self.permission_mode,
            estate_staff: map.is_estate_staff(agent),
            present: self.presences.contains_key(&agent),
            estate_owner: map.estate_owner(),
        };
        let Some(updated) = crate::parcels::ownership::deed(current, &ctx, group_id) else {
            return;
        };
        let Some(next) = map.replaced(local_id, updated) else {
            return;
        };
        // Q702: `DeedToGroup` (LandObject.cs 772-784) stores at 782 and then
        // triggers the prim count at 783, which stays unwired (no prim-count
        // module, as `apply_parcel_buy` records); 1898's call runs before the
        // wrapper's two sends at 1899-1900, so the write is queued here. The
        // deed's own row is P5.6's; this row owns its reopen.
        let queued = Self::stored_land_write(&next, local_id);
        self.parcels = Some(Arc::new(next));
        if let Some(land) = queued {
            self.queue_land_write(land);
        }
        self.send_ownership_update(local_id);
    }

    /// The ownership sends (`LandManagementModule.cs` 1769, 1796, 1899):
    /// `m_scene.ForEachClient(SendParcelOverlay)` to every client — the
    /// overlay walks clients, not presences, so a viewer whose presence is
    /// not seated yet still hears it — then `LandObject.SendLandUpdateToAvatars`
    /// (LandObject.cs 1028-1052) to every presence: a child at sequence
    /// -10000 with no snap (1035-1039), a root over this parcel at sequence 0
    /// with the pin's hardcoded snap flag (1040-1048), and every other root —
    /// including one over no parcel — at -10000 with no snap (1051). That
    /// last case is the difference from [`Self::send_land_update`]'s edit
    /// wrapper (1668-1675), where a root with no parcel under it hears
    /// nothing.
    ///
    /// The pin skips a deleted or NPC presence in the wrapper and an NPC in
    /// this walk; the viewer walk needs no such test, as
    /// [`Self::send_land_update`] records. The pin walks a dictionary whose
    /// order is unspecified; Ferroan walks the viewers by local id so a
    /// replay is deterministic, and the parcel's sequence clock
    /// ([`Self::land_sequence`]) absorbs the ordering the same way.
    ///
    /// The `Invulnerable` derivation (1042-1045) and the `currentParcelUUID`
    /// stamp (1047) are not wired: the first is the gap `docs/found/Q647.md`
    /// records for the parcel's element, and the second re-stamps the parcel
    /// the avatar already stands over, which `ParcelCrossCheck` answers with
    /// no packet (docs/found/Q746.md).
    fn send_ownership_update(&mut self, local_id: i32) {
        let order = self.viewer_order();
        for (agent, _local) in &order {
            self.send_parcel_overlay(*agent);
        }
        for (agent, _local) in order {
            let Some(avatar) = self.presences.get(&agent) else {
                continue;
            };
            let child = avatar.body.is_child();
            let position = avatar.pose.position;
            // 1040: `ContainsPoint((int)avatar.AbsolutePosition.X,
            // (int)avatar.AbsolutePosition.Y)` truncates toward zero, as the
            // cast does, and the region bounds and the parcel's own bitmap
            // answer it (`ParcelMap::contains_point`).
            let on_parcel = !child
                && self.parcels.as_ref().is_some_and(|map| {
                    map.contains_point(local_id, position[0] as i32, position[1] as i32)
                });
            let (sequence, snap) = if on_parcel {
                (0, true)
            } else {
                (-10000, false)
            };
            let seq = self.land_sequence(local_id, sequence, snap);
            if let Some(element) = self.parcel_element_with(local_id, seq, snap) {
                self.emit_parcel(agent, &element);
            }
        }
    }
}
