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
//
// Ported to Rust for Ferroan from
//   Source/Phlox.ScriptEngine/LSLSystemAPI.cs
//   Source/OpenSim.Region.Framework/Scenes/SceneObjectPart.cs
//   Source/OpenSim.Region.Framework/Scenes/ScenePresence.cs
//   Source/OpenSim.Data.PGSQL/PGSQLSimulationData.cs
//   OpenSim-NGC/OpenSim-Tranquillity @ 7dbaf74dd6d4c520d31875b7e37a31fade29323a
// Ferroan changes: Copyright (c) 2026 Ferroan contributors,
// SPDX-License-Identifier: MIT

//! Q480d's four part-camera write bindings (P4.G9.6d): `llSetCameraEyeOffset`,
//! `llSetCameraAtOffset`, `llSetLinkCamera` and `llForceMouselook`.
//!
//! The pin's four bodies are `LSLSystemAPI.cs` 3627-3635, 3681-3689 and
//! 3691-3694 at Pin10 7dbaf74dd6, and each is a bare field write: the three
//! host forms call one `SceneObjectPart` setter each (5504-5517), and the link
//! form loops `GetLinkParts` (7050-7079) calling the eye and at setters on
//! every selected part. All three setters assign their field and nothing else
//! — no `HasGroupChanged`, no `ScheduleFullUpdate`, no
//! `TriggerScriptChangedEvent` and no packet — which is what makes this row's
//! write distinguishable from the colour, scale and text writes beside it:
//! those mark the group and schedule, so a script that registered `changed`
//! hears them (`SceneObjectPart.cs` 4751-4756 and 1273) and these raise
//! nothing at all.
//!
//! The value reaches a viewer the way the pin's does, through the two readers
//! of the stored field and no third: the sit response, where a child whose own
//! two offsets are both zero falls back to the root's and otherwise takes the
//! part's rotation and offset (`ScenePresence.cs` 3530-3558, ported as
//! [`crate::sit::sit_response_values`]), and the part's own region-store
//! columns (`PGSQLSimulationData.cs` 1901-1912, bound by
//! [`crate::persist`] and read back by [`crate::objects`]). So a write here
//! survives a save and a restart and reaches the next viewer who sits, with no
//! packet of its own and nothing for the frame to offer.
//!
//! The frame thread answers these calls (D39: it owns the scene state, and the
//! writes it applies run in frame order because the frame applies them). Each
//! goes through [`StoredScene::apply_script_field`] with a
//! [`ScriptFieldEdit`] the pin's own setter leaves — `(0, false, false)`, no
//! CRC step, no properties and no group mark — so
//! [`Scene::offer_script_effect`] has nothing to offer and the write is
//! invisible to the viewers until they next read the field.
//!
//! No LSL function reads any of the three fields back, so no recording can
//! carry a value: the pin's oracle proves the call is accepted and raises
//! nothing, and the replay compares the stored fields through
//! [`StoredScene::part_camera_state`].
//!
//! The null host is not one answer over the four. The three host forms
//! dereference `m_host` with no check — `m_host.SetCameraEyeOffset(offset)`
//! (3629), `m_host.SetCameraAtOffset(offset)` (3634) and
//! `m_host.SetForceMouselook(mouselook != 0)` (3693) — so a gone part throws
//! where the body runs and the engine stops the script, which is
//! [`SceneAnswer::Failed`]; the scale and colour writes answer Void for the
//! same case only because their bodies return or null-check first
//! (`LSLSystemAPI.cs` 2041 and 7256). `llSetLinkCamera` reaches
//! `GetLinkParts`, whose first statement is `m_host?.ParentGroup` with a null
//! break (7052-7053), so its gone host selects nothing and answers Void.

use super::*;

impl Scene {
    // ── Q480d's four part-camera writes ────────────────────────────────────

    /// `llSetCameraEyeOffset` (`LSLSystemAPI.cs` 3627-3630):
    /// `m_host.SetCameraEyeOffset(offset)`, and nothing else. No gate — the
    /// pin's body reads neither the item's grant nor the presence's — and no
    /// clamp or finiteness test, so a NaN or an infinity lands in the part as
    /// the pin's would.
    pub(super) fn scene_set_camera_eye_offset(&self, call: &SceneCall) -> SceneAnswer {
        let Some(local_id) = self.scene_owner_local(&call.owner) else {
            return gone_host("llSetCameraEyeOffset");
        };
        let Some(&eye) = call.args.vectors.first() else {
            return SceneAnswer::Failed("llSetCameraEyeOffset arrived without its offset".into());
        };
        let effect = self
            .objects
            .apply_script_field(local_id, &ScriptFieldEdit::CameraEye { eye });
        self.offer_script_effect(&effect);
        SceneAnswer::Value(SceneValue::Void)
    }

    /// `llSetCameraAtOffset` (`LSLSystemAPI.cs` 3632-3635):
    /// `m_host.SetCameraAtOffset(offset)`, the eye offset's twin
    /// (`SceneObjectPart.cs` 5504-5507 against 5509-5512).
    pub(super) fn scene_set_camera_at_offset(&self, call: &SceneCall) -> SceneAnswer {
        let Some(local_id) = self.scene_owner_local(&call.owner) else {
            return gone_host("llSetCameraAtOffset");
        };
        let Some(&at) = call.args.vectors.first() else {
            return SceneAnswer::Failed("llSetCameraAtOffset arrived without its offset".into());
        };
        let effect = self
            .objects
            .apply_script_field(local_id, &ScriptFieldEdit::CameraAt { at });
        self.offer_script_effect(&effect);
        SceneAnswer::Value(SceneValue::Void)
    }

    /// `llSetLinkCamera` (`LSLSystemAPI.cs` 3681-3689): the loop over
    /// `GetLinkParts(link)` calling `part.SetCameraEyeOffset(eye)` and then
    /// `part.SetCameraAtOffset(at)` on each selected part, in that order, one
    /// part at a time. A link number that selects nothing — an unknown negative
    /// one, or a positive one past the group's prim count — runs the loop zero
    /// times and answers as an empty selection does, which is the pin's own
    /// silence and not a refusal.
    pub(super) fn scene_set_link_camera(&self, call: &SceneCall) -> SceneAnswer {
        // The pin's null host: `GetLinkParts` reads `m_host?.ParentGroup` and
        // breaks on null (7052-7053), so the loop runs no part and the body
        // returns. [`StoredScene::link_parts`] answers empty for a host that
        // resolves no group, which is the same nothing.
        let Some(host) = self.scene_owner_local(&call.owner) else {
            return SceneAnswer::Value(SceneValue::Void);
        };
        let (Some(&link), Some(&eye), Some(&at)) = (
            call.args.ints.first(),
            call.args.vectors.first(),
            call.args.vectors.get(1),
        ) else {
            return SceneAnswer::Failed(
                "llSetLinkCamera arrived without its link, its eye or its at".into(),
            );
        };
        for local_id in self.objects.link_parts(host, link) {
            let eye = self
                .objects
                .apply_script_field(local_id, &ScriptFieldEdit::CameraEye { eye });
            self.offer_script_effect(&eye);
            let at = self
                .objects
                .apply_script_field(local_id, &ScriptFieldEdit::CameraAt { at });
            self.offer_script_effect(&at);
        }
        SceneAnswer::Value(SceneValue::Void)
    }

    /// `llForceMouselook` (`LSLSystemAPI.cs` 3691-3694):
    /// `m_host.SetForceMouselook(mouselook != 0)`. The comparison against zero
    /// is the pin's and not an added coercion, so every non-zero integer —
    /// negative ones and `i32::MIN` included — stores true and only 0 stores
    /// false.
    pub(super) fn scene_force_mouselook(&self, call: &SceneCall) -> SceneAnswer {
        let Some(local_id) = self.scene_owner_local(&call.owner) else {
            return gone_host("llForceMouselook");
        };
        let Some(&mouselook) = call.args.ints.first() else {
            return SceneAnswer::Failed("llForceMouselook arrived without its flag".into());
        };
        let effect = self.objects.apply_script_field(
            local_id,
            &ScriptFieldEdit::ForceMouselook { on: mouselook != 0 },
        );
        self.offer_script_effect(&effect);
        SceneAnswer::Value(SceneValue::Void)
    }
}

/// The pin's null host on the three forms that dereference `m_host` with no
/// check: the body throws and the engine stops the script, as
/// [`SceneAnswer::Failed`] says. The link form does not reach this — its
/// resolver is null-safe (`LSLSystemAPI.cs` 7052-7053) — and neither do the
/// scale and colour writes, whose bodies return first (2041, 7256).
fn gone_host(function: &str) -> SceneAnswer {
    SceneAnswer::Failed(
        format!("{function}: the calling part is gone, which the pin's null host throws on").into(),
    )
}
