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
//   Source/OpenSim.Region.CoreModules/Framework/InventoryAccess/InventoryAccessModule.cs
//   OpenSim-NGC/OpenSim-Tranquillity @ 7dbaf74dd6d4c520d31875b7e37a31fade29323a
// Ferroan changes: Copyright (c) 2026 Ferroan contributors,
// SPDX-License-Identifier: MIT

//! Q911's create-item frame read: the facts one `CreateInventoryItem` (305)
//! needs that only the frame thread holds.
//!
//! The pin's `InventoryAccessModule.CreateNewInventoryItem` (`InventoryAccessModule.cs`
//! 162-302 at Pin10 `7dbaf74dd6`) reads its scene live while the packet is
//! processed: `TryGetScenePresence` (199) wraps every branch, the landmark
//! branch (205-223) formats the presence's `AbsolutePosition` (308),
//! `presence.Scene.RegionInfo.RegionID` (310) and `presence.RegionHandle`
//! (312) into the asset text, and the Settings branch (226-232) asks the
//! scene's `IEnvironmentModule` for its default asset. Ferroan's create runs
//! on the region's inventory worker, a task beside the frame thread, so the
//! one request [`Scene::inventory_create_facts`] answers bundles those reads
//! into a snapshot the worker awaits once per create — posted at the same
//! logical point the pin reaches them, before any service call.
//!
//! Two divergences the snapshot makes, both recorded in
//! [docs/found/Q911.md](../../../../docs/found/Q911.md): the snapshot is
//! taken when the worker asks and not when the pin would have read (a create
//! that races a teleport or a pose change reads the frame's state at the
//! ask), and the default Settings asset is computed for every create and not
//! only the Settings branch — `EnvironmentModule.GetDefaultAsset`
//! (`environment_module.rs` 658) is a pure table lookup over four constants,
//! so the extra read is unobservable.

use super::*;

impl Scene {
    /// The facts one create needs from the frame (Q911): the creator's
    /// presence, the region id and handle, and the environment module's
    /// default Settings asset.
    ///
    /// The presence answer is `TryGetScenePresence`'s (199): `None` is the
    /// pin's false, which wraps every branch in an error log and no item
    /// (296-301). The position is `AbsolutePosition`'s (308) — the pose's
    /// stored position, the same field `Request::Read` answers for a move's
    /// read-back — and zero when there is no presence, which no branch reads.
    /// The region id is `Scene.RegionInfo.RegionID` (310) and the handle is
    /// `ScenePresence.RegionHandle`'s (312), the region's own handle that a
    /// presence reads off its scene.
    ///
    /// The environment pair answers the Settings branch's two reads (226-232):
    /// whether the region registered an `IEnvironmentModule` — the pin's null
    /// module stops the branch with no word (229-231) — and
    /// `GetDefaultAsset(subType)` (232) over the module's four constants.
    /// `Uuid::nil` is the pin's `UUID.Zero`, which the branch answers with an
    /// error log and no item (233-238); nil when no module is registered,
    /// which no branch reads.
    pub(super) fn inventory_create_facts(
        &self,
        agent: Uuid,
        sub_type: u8,
    ) -> crate::inventory_ops::InventoryCreateFacts {
        // The same presence the frame's own reads answer (`Request::Read`,
        // the `TryGetScenePresence` of every other row).
        let pose = self.presences.get(&agent).map(|avatar| avatar.pose);
        // `blocking_lock`, as every other frame read of the module takes it
        // (`scene_environment_calls.rs`): the frame loop is its own thread
        // (D6) and not an async task, so the lock never blocks a worker.
        let (environment, settings_asset) = match &self.environment {
            Some(module) => (
                true,
                module
                    .blocking_lock()
                    .get_default_asset(i32::from(sub_type)),
            ),
            None => (false, Uuid::nil()),
        };
        crate::inventory_ops::InventoryCreateFacts {
            present: pose.is_some(),
            position: pose.map_or([0.0; 3], |pose| pose.position),
            region_id: self.im_region_id,
            region_handle: self.region_handle,
            environment,
            settings_asset,
        }
    }
}
