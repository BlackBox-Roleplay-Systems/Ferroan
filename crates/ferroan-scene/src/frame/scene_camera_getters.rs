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
// Also cited, under its own notice (BSD-3-Clause (Halcyon)):
//   Source/Phlox.ScriptEngine/LSLSystemAPI.cs.
// Also cited, under its own notice (MPL-2.0):
//   Source/Phlox.ScriptEngine/SlConst.cs.
//
// Ported to Rust for Ferroan from
//   Source/Phlox.ScriptEngine/LSLSystemAPI.cs
//   Source/OpenSim.Framework/Util.cs
//   Source/OpenSim.Region.Framework/Scenes/ScenePresence.cs
//   Source/Phlox.ScriptEngine/SlConst.cs
//   OpenSim-NGC/OpenSim-Tranquillity @ 7dbaf74dd6d4c520d31875b7e37a31fade29323a
// Ferroan changes: Copyright (c) 2026 Ferroan contributors,
// SPDX-License-Identifier: MIT

//! Q480b's two camera getters: `llGetCameraPos` and `llGetCameraRot`, the
//! P4.G9.6b half of the camera row (Q480's split, 20 December 2026).
//!
//! The pin's bodies are `LSLSystemAPI.cs` 2155-2170 and 2171-2186 at Pin10
//! 7dbaf74dd6d4c520d31875b7e37a31fade29323a, and both read the granting
//! viewer's camera through the script's own item's grant. The gate is the
//! item's own, in the pin's order: `GetInventorySelf` (527-555) answers the
//! task-inventory row under `m_itemID` or null — a row only when its asset
//! type is `AssetType.LSLText`, the `item.Type == 10` test — then a null item
//! or the zero granter answers the body's own zero (`Vector3.Zero`,
//! `Quaternion.Identity`) with no shout (2157-2159 and 2173-2175), a mask
//! without `PERMISSION_TRACK_CAMERA` runs `ScriptShoutError` (269-273: the
//! DEBUG_CHANNEL shout and then the 15 ms `ChatSleep` 258-261 under the
//! engine's chat throttle) with the pin's text "No permissions to track the
//! camera" and answers the zero (2160-2165 and 2176-2181), and only then
//! does the body look the granter up — `World?.GetScenePresence(item.
//! PermsGranter)` (2166 and 2182) — answering the presence's `CameraPosition`
//! / `CameraRotation` when the scene holds one and the zero when it does not
//! (2167-2169 and 2183-2185).
//!
//! Where Ferroan keeps each camera word, and which thread owns it: the
//! viewer's camera packet lands on the frame loop's thread as one
//! `Inbound::Agent` (`agent_update`, frame.rs), and the kept camera half is
//! stored on the `Presence`'s `Body` — `Motion.camera_center` for the
//! position and `Motion.camera_rotation` for the rotation
//! (`crates/ferroan-scene/src/motion.rs`'s `handle_camera`, which ports
//! `ScenePresence.HandleAgentCamerasUpdate` 3039-3059: the raw center, the
//! axes normalized, and the rotation through `axes_to_rotation`, the port of
//! `Util.Axes2Rot` (`Util.cs` 337-388) kept only when finite). Both words
//! live on the frame thread and nowhere else: the scene-call handler below
//! runs on the frame thread (D39 — the frame owns the scene state, and the
//! script thread blocks for the answer while the frame answers its own
//! request loop), so the read crosses no thread and copies no lock. The pin's
//! `CameraPosition` is publicly settable (`ScenePresence.cs` 638) while
//! `CameraRotation` has a private setter (639) filled only by that handler,
//! and Ferroan's two words carry the same single writer.
//!
//! The grant's setting half is the gap docs/found/Q480b.md records: the
//! pin's `PermsChange` write after an answered `llRequestPermissions` has no
//! production caller here — the one production writer clears the pair (Q475's
//! `finish_release`) — so the row's recording injects the grant the way the
//! pin's own harness does (`ApiCallRig.Grant`) and the way the replay tests
//! do, and this row does not gate on the gap. The read side is
//! `StoredScene::part_item_grant` (Q476), which carries the pin's
//! null-item shape whole:
//! `None` for a hidden or unknown part, an item the part does not hold, or a
//! row that is not a script item, and the two words off the row it finds.

use super::*;

/// `SlConst.PERMISSION_TRACK_CAMERA` (`SlConst.cs` 220 at Pin10, the row's
/// oracle clause's bit): the mask bit both camera getters gate on, read off
/// the script's own item's grant (`LSLSystemAPI.cs` 2161 and 2177).
const PERM_TRACK_CAMERA: i32 = 1024;

/// One presence's kept camera words, as the Q480b replay reads them back
/// through the frame's own request loop after the camera updates and the
/// script's run landed in frame order — the same seam Q475's
/// `AgentControlState` reads the controls state through. The two words are
/// the frame's camera state itself (`Motion.camera_center` and
/// `Motion.camera_rotation`, `crates/ferroan-scene/src/motion.rs`), read on
/// the frame thread: the replay compares them bit for bit against the
/// recording's `camera-pos` and `camera-rot` lines, the pin's harness's own
/// direct reads of `ScenePresence.CameraPosition` and `CameraRotation`
/// (`ScenePresence.cs` 638-639) in .NET round-trip text. Tests only.
#[cfg(test)]
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct AvatarCameraState {
    /// `Motion.camera_center` — the kept camera center the position getter
    /// answers (`ScenePresence.CameraPosition`'s counterpart).
    pub camera_center: [f32; 3],
    /// `Motion.camera_rotation` — the kept camera rotation the rotation
    /// getter answers (`ScenePresence.CameraRotation`'s counterpart), the
    /// frame's port of `Util.Axes2Rot` over the kept axes.
    pub camera_rotation: [f32; 4],
}

impl Scene {
    // ── The Q480b camera getters ────────────────────────────────────────────

    /// `llGetCameraPos` (Q480b): `GetInventorySelf()` and the item's grant
    /// gate, then `presence.CameraPosition` (`LSLSystemAPI.cs` 2155-2170).
    /// The pin's null item — the gone host, the drive without an item, a row
    /// the part does not hold or that is not a script — and the zero granter
    /// both answer `<0, 0, 0>` with no shout; a mask without the camera bit
    /// runs the pin's `ScriptShoutError` and answers the zero; a granter the
    /// scene does not hold — one that left the region, the departure having
    /// removed the presence from the graph as `RemoveScenePresence` does —
    /// answers the zero with no shout.
    pub(super) fn scene_get_camera_pos(&self, call: &SceneCall) -> SceneAnswer {
        let zero = SceneAnswer::Value(SceneValue::Vector([0.0; 3]));
        let Some((granter, mask)) = self.camera_grant(call) else {
            // The pin's null item (2157-2158): no row, no grant to read.
            return zero;
        };
        if granter == Uuid::nil() {
            // The pin's zero-granter leg (2159): silent, like the null item.
            return zero;
        }
        if mask & PERM_TRACK_CAMERA == 0 {
            // The pin's mask gate (2160-2165): the shout runs inside the
            // call, `ScriptShoutError`'s own 15 ms `ChatSleep` (258-261)
            // under the engine's chat throttle and none without it, as the
            // inventory getters' creator shout carries.
            return SceneAnswer::ValueDelayed {
                value: SceneValue::Vector([0.0; 3]),
                sleep_ms: if self.chat_throttle { 15 } else { 0 },
                shout: Some(script_error_shout("No permissions to track the camera")),
            };
        }
        // The pin's presence lookup (2166-2169): the granter's stored camera
        // center, or the zero for a granter the scene does not hold.
        match self.presences.get(&granter) {
            Some(avatar) => {
                SceneAnswer::Value(SceneValue::Vector(avatar.body.view().camera_center))
            }
            None => zero,
        }
    }

    /// `llGetCameraRot` (Q480b): the same gate over `presence.CameraRotation`
    /// (`LSLSystemAPI.cs` 2171-2186). The pin's identity answers are
    /// `Quaternion.Identity` — `(0, 0, 0, 1)` — for the null item, the zero
    /// granter, the refused mask and the absent presence, in the pin's order;
    /// the granted read is the granter presence's stored camera rotation, the
    /// frame's port of the pin's `Util.Axes2Rot` over the kept axes
    /// (`motion.rs`'s `handle_camera`).
    pub(super) fn scene_get_camera_rot(&self, call: &SceneCall) -> SceneAnswer {
        let identity = SceneAnswer::Value(SceneValue::Rotation([0.0, 0.0, 0.0, 1.0]));
        let Some((granter, mask)) = self.camera_grant(call) else {
            return identity;
        };
        if granter == Uuid::nil() {
            return identity;
        }
        if mask & PERM_TRACK_CAMERA == 0 {
            return SceneAnswer::ValueDelayed {
                value: SceneValue::Rotation([0.0, 0.0, 0.0, 1.0]),
                sleep_ms: if self.chat_throttle { 15 } else { 0 },
                shout: Some(script_error_shout("No permissions to track the camera")),
            };
        }
        match self.presences.get(&granter) {
            Some(avatar) => {
                SceneAnswer::Value(SceneValue::Rotation(avatar.body.view().camera_rotation))
            }
            None => identity,
        }
    }

    /// The script's own item's grant for one camera-getter call: the pin's
    /// `GetInventorySelf()` (527-555) over `m_host.TaskInventory`, resolved
    /// through `StoredScene::part_item_grant` (Q476) — the row the item id
    /// names on the calling part, its grant read only when the row is a
    /// script item (`AssetType.LSLText`, the pin's `Type == 10`). `None` is
    /// the pin's null item — the drive without an item, a part the scene no
    /// longer resolves or hides, or a row the part does not hold — and every
    /// null branch below answers the body's zero with no shout, as the
    /// pin's does. The readback seam the replay compares the recording's
    /// direct camera reads against is `TerrainFrame::camera_state`
    /// (`frame.rs`), the frame's own request loop — the same seam Q475's
    /// `AgentControlState` reads the controls state through.
    fn camera_grant(&self, call: &SceneCall) -> Option<(Uuid, i32)> {
        let local_id = self.scene_owner_local(&call.owner)?;
        let item_id = call.item?;
        self.objects.part_item_grant(local_id, item_id)
    }
}
