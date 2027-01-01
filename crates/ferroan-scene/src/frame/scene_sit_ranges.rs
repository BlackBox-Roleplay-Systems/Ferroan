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
//   Source/OpenSim.Region.ScriptEngine.Shared/Api/OSSL_Api.cs
//   Source/OpenSim.Region.Framework/Scenes/ScenePresence.cs
//   Source/OpenSim.Region.Framework/Scenes/SceneObjectPart.cs
//   OpenSim-NGC/OpenSim-Tranquillity @ 7dbaf74dd6d4c520d31875b7e37a31fade29323a
// Ferroan changes: Copyright (c) 2026 Ferroan contributors,
// SPDX-License-Identifier: MIT

//! Q542's ten sit-range and stand-target calls (P4.G21.3): the two sit-target
//! reads, the two stand-offset writes and their two link forms, and the two sit
//! active range reads and their two link forms.
//!
//! The pin's ten bodies are `LSLSystemAPI.cs` 11930, 11933, 12843-12848,
//! 12851-12859, 12862-12868, 12871-12879, 14162, 14165-14170, 14173 and
//! 14176-14180 at Pin10 7dbaf74dd6, over `GetLinkParts` 7050-7080 and
//! `OsslSingleLinkPart` 12599-12604. The legacy twins are `OSSL_Api.cs`
//! 6072-6075, 6077-6080, 6082-6093, 6095-6117, 6119-6122, 6124-6136, 6138-6145,
//! 6147-6169, 6171-6174 and 6176-6188; they differ observably on one body only,
//! `osSetLinkStandTarget`, which writes inside its comparison where Phlox writes
//! first and compares after (D124 takes Phlox, and
//! [docs/found/Q542.md](../../../../docs/found/Q542.md) records the gap).
//!
//! Four of the ten read a field this row does not write. `osGetSitTargetPos` and
//! `osGetSitTargetRot` read `SitTargetPosition` and `SitTargetOrientation`,
//! which belong to Q479's sit-target row (P4.G5, next in that lane's queue) and
//! which this row neither writes nor changes: the brief's condition, that a
//! stand target exists and is stored but nothing uses it, does not hold here.
//! Ferroan already stores `stand_offset` and `sit_active_range` as part columns
//! (`crates/ferroan-scene/src/objects.rs`, `standtargetx`/`y`/`z` and
//! `sitactrange`), already saves them and already reads both — the sit decision
//! at `ScenePresence.cs` 3489-3498 and the stand pose at
//! [`crate::sit::stand_pose`]. What was missing is the writers, and this module
//! is them.
//!
//! Both writes go through [`ScriptFieldEdit`], the one door a script's part
//! write takes, so the field lands on the part the store holds live — a runtime
//! prim in place, an admitted part into the posed overlay — and every reader of
//! it sees the new figure without a second path: [`StoredScene::view`] for the
//! viewers and the sit response, [`StoredScene::live_part`] for the NPC sit and
//! the stand pose. Neither field is in the object's update block, so neither arm
//! carries a CRC step or pushes properties, and the group mark the pin runs is
//! the arm's own comparison.
//!
//! The null host is not one answer over the ten, and it is not Q480d's either.
//! Every one of these bodies opens with a guard — `if (m_host == null) return;`
//! on the four that write and `m_host?.X ?? <default>` on the four host reads —
//! so a gone part is the pin's own silence or the pin's own default, and never
//! a throw: Q480d's three `ll*` camera writes dereference `m_host` with no check
//! and answer [`SceneAnswer::Failed`] for that reason, and none of these ten do.
//! The two link-range reads split the null host from the unknown link number,
//! `0f` for the first and `int.MinValue` widened to `-2147483648.0f` for the
//! second, while `osGetLinkStandTarget` answers `Vector3.Zero` for both;
//! [docs/found/Q542.md](../../../../docs/found/Q542.md) records the asymmetry so
//! the two are not later "fixed" into agreement.
//!
//! No gate touches any of the ten. Every body reaches neither the gate nor a
//! helper that does, so each marker carries `gate=none` and the generated arm
//! runs no master-switch test, and the pin's `osslDefaultEnable.ini` carries no
//! `Allow_` line for any of them.

use super::*;

impl Scene {
    // ── Q542's ten sit-range and stand-target calls ────────────────────────

    /// `osGetSitTargetPos` (`LSLSystemAPI.cs` 11930 at Pin10):
    /// `m_host?.SitTargetPosition ?? Vector3.Zero`. Q479's field, read and not
    /// written here; the nil vector is what a part no sit-target writer touched
    /// carries, `SceneObjectPart.cs` 371 declaring it with no initializer.
    pub(super) fn scene_os_get_sit_target_pos(&self, call: &SceneCall) -> SceneAnswer {
        let position = self
            .scene_owner_local(&call.owner)
            .and_then(|local_id| self.objects.view(local_id))
            .map_or([0.0; 3], |view| view.part.sit_target_position);
        SceneAnswer::Value(SceneValue::Vector(position))
    }

    /// `osGetSitTargetRot` (`LSLSystemAPI.cs` 11933):
    /// `m_host?.SitTargetOrientation ?? Quaternion.Identity`. The identity is
    /// `[0.0, 0.0, 0.0, 1.0]` in the component order Ferroan's rotations keep,
    /// and it is the field's own initializer rather than a default this body
    /// supplies: `SceneObjectPart.cs` 370 declares `m_sitTargetOrientation =
    /// Quaternion.Identity`, so a part no writer touched answers the identity
    /// because the part holds it and not because the miss branch chose it.
    pub(super) fn scene_os_get_sit_target_rot(&self, call: &SceneCall) -> SceneAnswer {
        let rotation = self
            .scene_owner_local(&call.owner)
            .and_then(|local_id| self.objects.view(local_id))
            .map_or([0.0, 0.0, 0.0, 1.0], |view| view.part.sit_target_rotation);
        SceneAnswer::Value(SceneValue::Rotation(rotation))
    }

    /// `osSetSitActiveRange` (`LSLSystemAPI.cs` 12843-12848): `if (m_host ==
    /// null) return;`, then `if (v > 128f) v = 128f;`, then the comparison and
    /// the mark, which [`ScriptFieldEdit::SitActiveRange`] carries. The cap is
    /// the row's only bound and an upper one alone, so a negative range, a NaN
    /// and a negative infinity all store as they arrive; `NaN > 128.0` is false
    /// here as it is on the pin, and a positive infinity is capped. The stored
    /// figure bounds no sit below zero — `ScenePresence.cs` 3490-3491 refuses a
    /// negative range and takes no distance test at all — so this body can hand
    /// the sit decision a range that refuses every sit, which is the pin's
    /// behaviour and not a gap in the port.
    pub(super) fn scene_os_set_sit_active_range(&self, call: &SceneCall) -> SceneAnswer {
        const RANGE_CAP: f32 = 128.0;
        let Some(&range) = call.args.floats.first() else {
            return SceneAnswer::Failed("osSetSitActiveRange arrived without its range".into());
        };
        let Some(local_id) = self.scene_owner_local(&call.owner) else {
            // The pin's `return`, and so nothing stored and nothing marked.
            return SceneAnswer::Value(SceneValue::Void);
        };
        let range = if range > RANGE_CAP { RANGE_CAP } else { range };
        let effect = self
            .objects
            .apply_script_field(local_id, &ScriptFieldEdit::SitActiveRange { range });
        self.offer_script_effect(&effect);
        SceneAnswer::Value(SceneValue::Void)
    }

    /// `osSetLinkSitActiveRange` (`LSLSystemAPI.cs` 12851-12859): the same cap,
    /// then one `changed` flag over every part `GetLinkParts` selects and one
    /// mark at the end. [`StoredScene::link_parts`] is the `GetLinkParts` port
    /// and answers empty for a link number that selects nothing, so an unknown
    /// number, one past the last prim and a gone host all run this loop zero
    /// times, which is the pin's own silence.
    ///
    /// The three set-shaped selectors reach the loop here and not a refusal,
    /// because this body takes `GetLinkParts` and not
    /// [`Self::scene_single_link_part`]: `LINK_SET` writes every prim,
    /// `LINK_ALL_OTHERS` every prim but the calling one and `LINK_ALL_CHILDREN`
    /// every prim but the root, in link order.
    ///
    /// The pin's one mark over the whole selection lands as one here too. Each
    /// part that really changes stamps the same root through
    /// [`ScriptFieldEdit::SitActiveRange`], and `StoredScene::stamp_changed`
    /// keeps the first dirty timestamp, so N stamps on one root are that root's
    /// mark and not N of them.
    pub(super) fn scene_os_set_link_sit_active_range(&self, call: &SceneCall) -> SceneAnswer {
        const RANGE_CAP: f32 = 128.0;
        let (Some(&link), Some(&range)) = (call.args.ints.first(), call.args.floats.first()) else {
            return SceneAnswer::Failed(
                "osSetLinkSitActiveRange arrived without its link number or its range".into(),
            );
        };
        let Some(host) = self.scene_owner_local(&call.owner) else {
            return SceneAnswer::Value(SceneValue::Void);
        };
        let range = if range > RANGE_CAP { RANGE_CAP } else { range };
        for local_id in self.objects.link_parts(host, link) {
            let effect = self
                .objects
                .apply_script_field(local_id, &ScriptFieldEdit::SitActiveRange { range });
            self.offer_script_effect(&effect);
        }
        SceneAnswer::Value(SceneValue::Void)
    }

    /// `osSetStandTarget` (`LSLSystemAPI.cs` 12862-12868): `if (m_host == null)
    /// return;`, then the write and only then the comparison
    /// (`Vector3 old = m_host.StandOffset; m_host.StandOffset = v; if
    /// (!old.ApproxEquals(v) && ...) HasGroupChanged = true;`). The write runs
    /// whatever the comparison says, so this body stores a vector within the
    /// pin's tolerance of the current one and leaves the mark alone;
    /// [`ScriptFieldEdit::StandOffset`] compares the components exactly and
    /// records why in its own note. No bound runs, as the pin runs none, so a
    /// NaN or an infinity lands in the part as it does in Q480d's two camera
    /// offsets, and the stand pose reads the origin as "no stand target" and any
    /// other figure as one.
    pub(super) fn scene_os_set_stand_target(&self, call: &SceneCall) -> SceneAnswer {
        let Some(&offset) = call.args.vectors.first() else {
            return SceneAnswer::Failed("osSetStandTarget arrived without its offset".into());
        };
        let Some(local_id) = self.scene_owner_local(&call.owner) else {
            return SceneAnswer::Value(SceneValue::Void);
        };
        let effect = self
            .objects
            .apply_script_field(local_id, &ScriptFieldEdit::StandOffset { offset });
        self.offer_script_effect(&effect);
        SceneAnswer::Value(SceneValue::Void)
    }

    /// `osSetLinkStandTarget` (`LSLSystemAPI.cs` 12871-12879): the group guard,
    /// `OsslSingleLinkPart`, then the write and the comparison as
    /// [`Self::scene_os_set_stand_target`] runs them over the one part the link
    /// number selects. A link number that selects nothing is the pin's return
    /// and not a refusal, and so is a host whose group is gone —
    /// [`StoredScene::link_parts`] answers empty for that host, which
    /// [`Self::scene_single_link_part`] turns into the same nothing.
    pub(super) fn scene_os_set_link_stand_target(&self, call: &SceneCall) -> SceneAnswer {
        let (Some(&link), Some(&offset)) = (call.args.ints.first(), call.args.vectors.first())
        else {
            return SceneAnswer::Failed(
                "osSetLinkStandTarget arrived without its link number or its offset".into(),
            );
        };
        let Some(host) = self.scene_owner_local(&call.owner) else {
            return SceneAnswer::Value(SceneValue::Void);
        };
        let Some(local_id) = self.scene_single_link_part(host, link) else {
            return SceneAnswer::Value(SceneValue::Void);
        };
        let effect = self
            .objects
            .apply_script_field(local_id, &ScriptFieldEdit::StandOffset { offset });
        self.offer_script_effect(&effect);
        SceneAnswer::Value(SceneValue::Void)
    }

    /// `osGetSitActiveRange` (`LSLSystemAPI.cs` 14162):
    /// `m_host?.SitActiveRange ?? 0f`. Nothing is clamped on the way out, so a
    /// getter run after a setter answers the stored figure — a capped 128, a
    /// negative range, a NaN — and a part no writer touched answers the `0f` its
    /// field's missing initializer leaves.
    pub(super) fn scene_os_get_sit_active_range(&self, call: &SceneCall) -> SceneAnswer {
        let range = self
            .scene_owner_local(&call.owner)
            .and_then(|local_id| self.objects.view(local_id))
            .map_or(0.0, |view| view.part.sit_active_range);
        SceneAnswer::Value(SceneValue::Float(range))
    }

    /// `osGetLinkSitActiveRange` (`LSLSystemAPI.cs` 14165-14170), whose own
    /// header reads "int.MinValue for a negative link or an unknown one, as
    /// upstream". The two misses are different answers and this body keeps them
    /// apart: `if (m_host?.ParentGroup == null) return 0f;` is the gone host, and
    /// `t == null ? int.MinValue : t.SitActiveRange` is the link number that
    /// selects nothing. `int.MinValue` is an `int` widening into the body's
    /// declared `float`, so the answer is `-2147483648.0f`, exact in binary32
    /// and comparable by a script against itself — not a NaN and not `0f`.
    /// [`Self::scene_single_link_part`] is the pin's `OsslSingleLinkPart`, and
    /// the group test runs first so a host with no group answers `0f` and not
    /// the sentinel, as the pin's branch order does.
    pub(super) fn scene_os_get_link_sit_active_range(&self, call: &SceneCall) -> SceneAnswer {
        let Some(&link) = call.args.ints.first() else {
            return SceneAnswer::Failed(
                "osGetLinkSitActiveRange arrived without its link number".into(),
            );
        };
        let Some(host) = self.scene_owner_local(&call.owner) else {
            return SceneAnswer::Value(SceneValue::Float(0.0));
        };
        if self.objects.group_local_ids(host).is_none() {
            return SceneAnswer::Value(SceneValue::Float(0.0));
        }
        let Some(local_id) = self.scene_single_link_part(host, link) else {
            return SceneAnswer::Value(SceneValue::Float(i32::MIN as f32));
        };
        let range = self
            .objects
            .view(local_id)
            .map_or(0.0, |view| view.part.sit_active_range);
        SceneAnswer::Value(SceneValue::Float(range))
    }

    /// `osGetStandTarget` (`LSLSystemAPI.cs` 14173):
    /// `m_host?.StandOffset ?? Vector3.Zero`, the nil vector a part no writer
    /// touched carries and the figure the stand pose tests for before it poses
    /// anybody standing.
    pub(super) fn scene_os_get_stand_target(&self, call: &SceneCall) -> SceneAnswer {
        let offset = self
            .scene_owner_local(&call.owner)
            .and_then(|local_id| self.objects.view(local_id))
            .map_or([0.0; 3], |view| view.part.stand_offset);
        SceneAnswer::Value(SceneValue::Vector(offset))
    }

    /// `osGetLinkStandTarget` (`LSLSystemAPI.cs` 14176-14180):
    /// `OsslSingleLinkPart(linkNumber)?.StandOffset ?? Vector3.Zero`, after
    /// `if (m_host?.ParentGroup == null) return Vector3.Zero;`. One answer covers
    /// all three of the gone host, the link number that selects nothing and the
    /// part whose stored offset is the origin, so a script cannot tell "no part
    /// here" from "no stand target set" on this call while it can on
    /// [`Self::scene_os_get_link_sit_active_range`]; the row records that
    /// asymmetry and leaves it standing.
    pub(super) fn scene_os_get_link_stand_target(&self, call: &SceneCall) -> SceneAnswer {
        let Some(&link) = call.args.ints.first() else {
            return SceneAnswer::Failed(
                "osGetLinkStandTarget arrived without its link number".into(),
            );
        };
        let zero = SceneAnswer::Value(SceneValue::Vector([0.0; 3]));
        let Some(host) = self.scene_owner_local(&call.owner) else {
            return zero;
        };
        let Some(local_id) = self.scene_single_link_part(host, link) else {
            return zero;
        };
        let offset = self
            .objects
            .view(local_id)
            .map_or([0.0; 3], |view| view.part.stand_offset);
        SceneAnswer::Value(SceneValue::Vector(offset))
    }

    /// `OsslSingleLinkPart` (`LSLSystemAPI.cs` 12599-12604 at Pin10): the one
    /// part a link number selects. The three set-shaped selectors choose several
    /// prims and are refused here, which is the whole of the pin's helper over
    /// [`StoredScene::link_parts`], itself the `GetLinkParts` port (7050-7080)
    /// and already refusing a host with no group, an unknown negative number and
    /// one past the last prim; `LINK_THIS`, `0` and `LINK_ROOT` and every number
    /// in `[2, PrimCount]` resolve through it as they do on the pin.
    ///
    /// A part the store no longer holds is dropped from the selection, which is
    /// what the pin's `FirstOrDefault` over `group.Parts` answers for a deleted
    /// part: it is not in that list. Q536's port of the same helper in
    /// `frame/scene_link_inventory.rs` takes the same shape, and this module
    /// cannot reach that one — its `scene_link_part` is private to its own
    /// module, as are its argument readers and its refusal — so the resolver is
    /// written here rather than shared.
    fn scene_single_link_part(&self, host: u32, link: i32) -> Option<u32> {
        // The engine's own numbers (`builtins.txt` at SLua a02d459a), which are
        // the pin's link constants.
        const LINK_ALL_CHILDREN: i32 = -3;
        const LINK_ALL_OTHERS: i32 = -2;
        const LINK_SET: i32 = -1;
        if matches!(link, LINK_SET | LINK_ALL_OTHERS | LINK_ALL_CHILDREN) {
            return None;
        }
        self.objects
            .link_parts(host, link)
            .into_iter()
            .find(|local_id| self.objects.view(*local_id).is_some())
    }
}
