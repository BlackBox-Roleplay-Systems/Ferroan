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
// Copyright (c) InWorldz Halcyon Developers
// Copyright (c) Contributors, http://opensimulator.org/
//
// Ported from LSL_Api.cs
// Massively adapted by InWorldz, LLC in March 2011
//
// Copyright (c) 2015, InWorldz Halcyon Developers
// All rights reserved.
//
// Redistribution and use in source and binary forms, with or without
// modification, are permitted provided that the following conditions are met:
//
//   * Redistributions of source code must retain the above copyright notice, this
//     list of conditions and the following disclaimer.
//
//   * Redistributions in binary form must reproduce the above copyright notice,
//     this list of conditions and the following disclaimer in the documentation
//     and/or other materials provided with the distribution.
//
//   * Neither the name of halcyon nor the names of its contributors may be used
//     to endorse or promote products derived from this software without specific
//     prior written permission.
//
// THIS SOFTWARE IS PROVIDED BY THE COPYRIGHT HOLDERS AND CONTRIBUTORS "AS IS"
// AND ANY EXPRESS OR IMPLIED WARRANTIES, INCLUDING, BUT NOT LIMITED TO, THE
// IMPLIED WARRANTIES OF MERCHANTABILITY AND FITNESS FOR A PARTICULAR PURPOSE ARE
// DISCLAIMED. IN NO EVENT SHALL THE COPYRIGHT HOLDER OR CONTRIBUTORS BE LIABLE
// FOR ANY DIRECT, INDIRECT, INCIDENTAL, SPECIAL, EXEMPLARY, OR CONSEQUENTIAL
// DAMAGES (INCLUDING, BUT NOT LIMITED TO, PROCUREMENT OF SUBSTITUTE GOODS OR
// SERVICES; LOSS OF USE, DATA, OR PROFITS; OR BUSINESS INTERRUPTION) HOWEVER
// CAUSED AND ON ANY THEORY OF LIABILITY, WHETHER IN CONTRACT, STRICT LIABILITY,
// OR TORT (INCLUDING NEGLIGENCE OR OTHERWISE) ARISING IN ANY WAY OUT OF THE USE
// OF THIS SOFTWARE, EVEN IF ADVISED OF THE POSSIBILITY OF SUCH DAMAGE.
//
// Ported to Rust for Ferroan from
//   Source/Phlox.ScriptEngine/LSLSystemAPI.cs (SetPrimParams 7801 with the
//     row's setter cases at 8017-8032 PRIM_PHYSICS, PRIM_PHANTOM and
//     PRIM_TEMP_ON_REZ, 8072-8078 PRIM_CLICK_ACTION, 8080-8088 PRIM_SIT_TARGET,
//     8090-8096 PRIM_PHYSICS_SHAPE_TYPE, 8250-8253 PRIM_CAST_SHADOWS,
//     8255-8265 PRIM_ALLOW_UNSIT and PRIM_SCRIPTED_SIT_ONLY, 8267-8271
//     PRIM_SIT_FLAGS, 8273-8280 PRIM_DAMAGE, 8282-8285 PRIM_HEALTH and
//     8384-8393 PRIM_PHYSICS_MATERIAL; GetPrimParams 9034-9406 with the read
//     cases at 9146-9148, 9150-9152, 9154-9156, 9158-9160, 9162-9166,
//     9168-9170, 9254-9264, 9277-9279, 9281-9290 and 9292-9294; SetPrimRule
//     7871; SetObjectPhysics 2504-2516, PrimSetPhysicsMaterial 2656-2668,
//     PrimSetSitTarget 4058-4068, PrimSetClickAction 4175-4182, HasMoneyEvent
//     4185-4186, PrimSetDamage 6708-6713, PrimDamage 6716, PrimFloat
//     7324-7333, PrimSetPhysicsShapeType 7643-7654, NormalizedRot 2028-2032,
//     PartSitFlags 17034-17041 and PartSetSitFlags 17048-17053)
//   Source/OpenSim.Region.Framework/Scenes/SceneObjectPart.cs
//     (IsSitTargetSet 159-172, SetSitTarget 211-216, AllowUnsit 1435-1445,
//     ScriptedSitOnly 1457-1467, GetEffectiveObjectFlags 2645-2651,
//     PhysicsShapeType 1929-1960 and the field initialisers 370-374, 407-410)
//   Source/OpenSim.Region.Framework/Scenes/SceneObjectGroup.cs
//     (ScriptSetPhysicsStatus 3601-3609, ScriptSetTemporaryStatus 3611-3614,
//     ScriptSetPhantomStatus 3616-3619)
//   OpenSim-NGC/OpenSim-Tranquillity @ 7dbaf74dd6d4c520d31875b7e37a31fade29323a
// Ferroan changes: the flags the three object-wide rules write go through the
//   stored scene's own PrimFlagEdit rather than the pin's group call, and the
//   part properties the sit rules write through ScriptFieldEdit, so the write
//   and the viewer offer are one edit and no second store exists; SetObjectPhysics's
//   m_maxPhys refusal and its PhySleep are not carried, as
//   D-Q469-the-physics-size-refusal-is-not-applied and
//   D-Q469-the-phy-sleep-and-the-actor-pushes-are-not-carried record for
//   llSetStatus's identical call; ScriptSetPhysicsStatus's keyframe stop is not
//   carried, as D-Q469-a-physics-on-does-not-stop-the-keyframe-motion records;
//   the physics actor reaches above stay on the physics row (D147), so what this
//   row witnesses for physics, phantom and shape is the stored word and the
//   viewer offer; PrimSetClickAction's HasMoneyEvent test has no counterpart and
//   PAY reverts to NONE unconditionally, as Q506's llSetClickAction does; and
//   PRIM_OMEGA (32), PRIM_COLLISION_SOUND (53) and the physics actor reaches are
//   not ported at all - docs/found/Q504.md names each. No C# source is copied
//   into this file.
// Ferroan changes: Copyright (c) 2026 Ferroan contributors,
// SPDX-License-Identifier: MIT

//! Q504 (P4.G12.7d), the physics, sit and behaviour rules of the two
//! prim-params walks: the bodies the row adds to the two switches Q501 built in
//! `crate::frame` and Q503 widened beside it.
//!
//! Row P4.G12.7d. The shared port is [`crate::prim_params`], which already
//! declares all fifteen of the row's rule codes and their value counts, so the
//! walk needs no edit here and the file adds no rule number: it adds the
//! thirteen cases the pin's `SetPrimRule` and `GetPrimParams` define for this
//! group and that Ferroan can write against a store it already carries.
//!
//! Every pin range this file cites is in the notice above: the two walks and
//! the rule helpers in `Source/Phlox.ScriptEngine/LSLSystemAPI.cs`, the sit and
//! flag properties and the shape-type setter in
//! `Source/OpenSim.Region.Framework/Scenes/SceneObjectPart.cs`, and the three
//! script status writes in
//! `Source/OpenSim.Region.Framework/Scenes/SceneObjectGroup.cs`, all three at
//! Pin10 `7dbaf74dd6`.
//!
//! Ferroan changes, each of them a store the pin has and this one does not or a
//! write D147 leaves to the physics row:
//!
//! * `SetObjectPhysics`'s `m_maxPhys` refusal and its `PhySleep` are not
//!   carried, as D-Q469-the-physics-size-refusal-is-not-applied and
//!   D-Q469-the-phy-sleep-and-the-actor-pushes-are-not-carried record for
//!   `llSetStatus`'s identical call; the flag write runs unconditionally.
//! * `ScriptSetPhysicsStatus`'s keyframe stop is not carried, as
//!   D-Q469-a-physics-on-does-not-stop-the-keyframe-motion records.
//! * The scene's shape-type setter rebuilds or drops the prim's physics actor,
//!   and the flag writes' actor work hangs off `UpdatePrimFlags`; both stay on
//!   the physics row (D147), so what this row witnesses for physics, phantom
//!   and shape is the stored word and the viewer offer, not the body.
//! * `PrimSetClickAction`'s `HasMoneyEvent` test (4185-4186) has no counterpart:
//!   Ferroan carries no declared-event mask, so PAY reverts to NONE
//!   unconditionally, as Q506's `llSetClickAction` does and as
//!   docs/found/Q506.md records.
//! * `PrimSetDamage`'s `group == null` return is `set_part_damage`'s false, and
//!   the pin marks no group, schedules no full update and pushes no properties
//!   for a damage write, so the write offers nothing.
//!
//! Three of the row's fifteen rules are **not** here, each for a store the
//! walk would have to invent: PRIM_OMEGA (32), whose read answers the pin's
//! `s_primOmegas` table (11235), a `ConditionalWeakTable` the pin does not save
//! and which Ferroan has no counterpart for; PRIM_COLLISION_SOUND (53), whose
//! write resolves a UUID or an inventory sound name and shouts on DEBUG_CHANNEL
//! when neither resolves (`PrimSetCollisionSound` 9875-9904); and the physics
//! actor reaches above. docs/found/Q504.md names each and the split it proposes.
//!
//! A new method of this group is `pub(super)`, the visibility a private method
//! of `crate::frame` has once Q795c's split has moved it out; `crate::frame`
//! carries the two declaration and the arm groups and nothing else, as Q503's
//! and Q474's rows set.

use super::*;

use crate::prim_flags::{PHANTOM, PHYSICS, TEMPORARY_ON_REZ};
use crate::prim_params::{
    PRIM_ALLOW_UNSIT, PRIM_PHANTOM, PRIM_PHYSICS, PRIM_TEMP_ON_REZ, prim_float,
};

/// `SlConst.DAMAGE_TYPE_GENERIC` (`SlConst.cs` 58): the type `PRIM_DAMAGE`'s
/// read answers beside the amount, the scene keeping no type of its own
/// (`LSLSystemAPI.cs` 9162-9166).
const DAMAGE_TYPE_GENERIC: i32 = 0;

/// The sit-target offset bound, per axis: `PrimSetSitTarget` 4061-4063 clamps
/// each of the three with `Math.Clamp(offset, -300f, 300f)` before it hands the
/// value to `SetSitTarget`.
const SIT_TARGET_OFFSET_LIMIT: f32 = 300.0;

impl Scene {
    // ── The set half ──────────────────────────────────────────────────────

    /// PRIM_PHYSICS, PRIM_PHANTOM and PRIM_TEMP_ON_REZ's shared case
    /// (8017-8032).
    ///
    /// The three are object-wide in SL and act through `part.ParentGroup` even
    /// from a child link, so the addressed part selects the group and the group
    /// call gives every part the same four flags — which is what
    /// [`crate::PrimFlagEdit::ScriptStatusFlags`] and
    /// [`crate::PrimFlagEdit::ScriptTemporaryStatus`] do, each passing the
    /// group's own state for the two bits the rule does not name
    /// (`SceneObjectGroup.cs` 3601-3619). Any non-zero integer is true, as
    /// `llSetStatus`'s is, and a value that is not an integer skips the rule
    /// without stopping the walk, as the pin's `break` at 8024 does.
    ///
    /// The `group == null || group.IsDeleted` test at 8026 is the frame's own
    /// missing part: an edit on a part the region no longer holds answers the
    /// empty effect and offers nothing.
    ///
    /// A group that already stands at the four bits the write would give every
    /// part is left alone before the edit runs (Q504's FIX 4). The pin's repeat
    /// application is the same `UpdateFlags` over the same word and
    /// `UpdatePrimFlags` returns before either its flag writes or its
    /// `ScheduleFullUpdate` (`SceneObjectPart.cs` 4937-4941), while
    /// `apply_flag_edit` copies the group's whole parts, inventory included,
    /// twice to reach the same verdict — and the walk calls this once per
    /// selected part, so a 128-prim selection of one unchanged flag paid that
    /// 128 times. The walk's own charge is unchanged, so the cap in
    /// `docs/limits/script.prim-params-set-applies.md` still counts
    /// applications and not bytes.
    pub(super) fn prim_object_status_set(&self, local_id: u32, code: i32, values: &[ListValue]) {
        let Some(ListValue::Int(flag)) = values.first() else {
            return;
        };
        let on = *flag != 0;
        let edit = match code {
            PRIM_PHYSICS => {
                // `SetObjectPhysics(group, on)` (2504-2516) with the size refusal
                // left to the physics row, as D-Q469 records for `llSetStatus`.
                // The group's two bits the rule does not name are read where
                // `UpdateFlags` reads them (`RootPart.Flags`,
                // `SceneObjectGroup.cs` 498-527) and without cloning the part,
                // which the `describe` plus `script_part` pair this replaced did
                // twice per application.
                crate::PrimFlagEdit::ScriptStatusFlags {
                    local_id,
                    use_physics: on,
                    phantom: self.objects.root_is_phantom(local_id).unwrap_or(false),
                }
            }
            PRIM_PHANTOM => crate::PrimFlagEdit::ScriptStatusFlags {
                local_id,
                use_physics: self.objects.root_uses_physics(local_id).unwrap_or(false),
                phantom: on,
            },
            _ => crate::PrimFlagEdit::ScriptTemporaryStatus {
                local_id,
                temporary: on,
            },
        };
        if self.objects.group_flag_write_is_a_noop(&edit) {
            return;
        }
        let effect = self.objects.apply_flag_edit(&edit);
        self.offer_flag_effect(&effect);
    }

    /// PRIM_CLICK_ACTION (8072-8078), over `PrimSetClickAction` 4175-4182: the
    /// PAY fallback, then the part's stored byte, then the group mark and the
    /// one scheduled full update the helper runs. Ferroan reverts PAY to NONE
    /// unconditionally, as its header records, and the edit carries the
    /// `(1, false, true)` the helper's mark and schedule amount to.
    pub(super) fn prim_click_action_set(&self, local_id: u32, values: &[ListValue]) {
        let Some(ListValue::Int(action)) = values.first() else {
            return;
        };
        let action = if *action == super::CLICK_ACTION_PAY {
            super::CLICK_ACTION_NONE
        } else {
            *action
        };
        let effect = self.objects.apply_script_field(
            local_id,
            &ScriptFieldEdit::ClickAction {
                action: action as u8,
            },
        );
        self.offer_script_effect(&effect);
    }

    /// PRIM_SIT_TARGET (8080-8088), over `PrimSetSitTarget` 4058-4068: the
    /// per-axis clamp, the normalise, and the zero offset and identity rotation
    /// a `false` state substitutes whatever the list carried — so a rule can
    /// name an active target at ZERO_VECTOR and ZERO_ROTATION, and the read
    /// answers it back rather than deriving it off.
    ///
    /// `NormalizedRot` (2028-2032) is [`super::normalized_rot`] and **not** the
    /// sibling `pin_normalize`, which transcribes the pin's other function — the
    /// OpenMetaverse `Quaternion.Normalize` the `RotationOffset` setter runs —
    /// and refuses on the **squared** length: a rotation whose length is between
    /// `1e-6` and `1e-3` is a unit quaternion under the pin's rule and the
    /// identity under that one, and `PrimSetSitTarget` 4063 calls
    /// `NormalizedRot`. A zero or non-finite length reads as no rotation in
    /// both. The three assignments are
    /// `SetSitTarget`'s (211-216), which mark nothing, under the helper's
    /// `HasGroupChanged = true; ScheduleFullUpdate()` at 4066-4067 — the edit's
    /// one CRC step and stamp.
    pub(super) fn prim_sit_target_set(&self, local_id: u32, values: &[ListValue]) {
        let Some(ListValue::Int(active)) = values.first() else {
            return;
        };
        let Some(ListValue::Vector(offset)) = values.get(1) else {
            return;
        };
        let Some(ListValue::Rotation(rot)) = values.get(2) else {
            return;
        };
        let on = *active != 0;
        let (offset, rotation) = if on {
            (
                [
                    super::scene_damage_health::math_clamp(
                        offset[0],
                        -SIT_TARGET_OFFSET_LIMIT,
                        SIT_TARGET_OFFSET_LIMIT,
                    ),
                    super::scene_damage_health::math_clamp(
                        offset[1],
                        -SIT_TARGET_OFFSET_LIMIT,
                        SIT_TARGET_OFFSET_LIMIT,
                    ),
                    super::scene_damage_health::math_clamp(
                        offset[2],
                        -SIT_TARGET_OFFSET_LIMIT,
                        SIT_TARGET_OFFSET_LIMIT,
                    ),
                ],
                super::normalized_rot(*rot),
            )
        } else {
            ([0.0; 3], [0.0, 0.0, 0.0, 1.0])
        };
        let effect = self.objects.apply_script_field(
            local_id,
            &ScriptFieldEdit::SitTarget {
                active: on,
                offset,
                rotation,
            },
        );
        self.offer_script_effect(&effect);
    }

    /// PRIM_PHYSICS_SHAPE_TYPE (8090-8096), over `PrimSetPhysicsShapeType`
    /// 7643-7654: the three admitted types, the missing or deleted group, the
    /// root's refusal of `PRIM_PHYSICS_SHAPE_NONE`, and the unchanged-type
    /// early return that marks and pushes nothing. The first three tests are
    /// this body's; the last is the arm's, because it reads the stored byte.
    ///
    /// The type is cast to the part's `byte` after the tests, as the pin's
    /// `(byte)type` does, so no admitted value needs a narrowing check.
    pub(super) fn prim_physics_shape_set(&self, local_id: u32, values: &[ListValue]) {
        let Some(ListValue::Int(shape)) = values.first() else {
            return;
        };
        // `PRIM_PHYSICS_SHAPE_PRIM` 0, `PRIM_PHYSICS_SHAPE_NONE` 1 and
        // `PRIM_PHYSICS_SHAPE_CONVEX` 2 (7645) are the only three the
        // helper admits, and they are consecutive, so the range is the same
        // test as the three numbers; anything else returns before the group
        // is reached.
        let shape = match *shape {
            0..=2 => *shape as u8,
            _ => return,
        };
        let root = self
            .objects
            .describe(local_id)
            .map_or(local_id, |facts| facts.root_local_id);
        if shape == crate::prim_flags::PHYS_NONE && local_id == root {
            return;
        }
        let effect = self
            .objects
            .apply_script_field(local_id, &ScriptFieldEdit::PhysicsShapeType { shape });
        self.offer_script_effect(&effect);
    }

    /// PRIM_PHYSICS_MATERIAL (8384-8393), over `PrimSetPhysicsMaterial`
    /// 2656-2668: the mask's four bits pick the values and the part's own
    /// current ones stand for the rest, which is exactly what
    /// `ScriptFieldEdit::PhysicsMaterial` writes through the part's four
    /// setters.
    ///
    /// The order here is the rule's own — mask, density, friction, restitution,
    /// gravity — and is **not** `Scene::scene_set_physics_material`'s
    /// (gravity, restitution, friction, density), which is `llSetPhysicsMaterial`'s.
    /// The walk path also carries neither of that body's two guards: the
    /// attachment return and the `PhySleep` are `llSetPhysicsMaterial`'s own
    /// (2641-2648), and `PrimSetPhysicsMaterial` runs neither, so a rule on an
    /// attachment part writes.
    pub(super) fn prim_physics_material_set(&self, local_id: u32, values: &[ListValue]) {
        let Some(ListValue::Int(mask)) = values.first() else {
            return;
        };
        let (Some(density), Some(friction), Some(restitution), Some(gravity)) = (
            values.get(1).and_then(prim_float),
            values.get(2).and_then(prim_float),
            values.get(3).and_then(prim_float),
            values.get(4).and_then(prim_float),
        ) else {
            return;
        };
        let effect = self.objects.apply_script_field(
            local_id,
            &ScriptFieldEdit::PhysicsMaterial {
                mask: *mask,
                gravity,
                restitution,
                friction,
                density,
            },
        );
        self.offer_script_effect(&effect);
    }

    /// PRIM_ALLOW_UNSIT and PRIM_SCRIPTED_SIT_ONLY's shared case
    /// (8255-8265): the two part properties `LSLSystemAPI.cs` sets and the
    /// region's sit path checks, each any non-zero integer being true. Both
    /// setters store and mark the group and run nothing else
    /// (`SceneObjectPart.cs` 1435-1445, 1457-1467), so the write carries a stamp
    /// and no CRC step, and neither is a second store beside the
    /// `ScriptFieldEdit::SitFlags` the sit-flags rule writes to the same two
    /// fields.
    pub(super) fn prim_sit_bit_set(&self, local_id: u32, code: i32, values: &[ListValue]) {
        let Some(ListValue::Int(flag)) = values.first() else {
            return;
        };
        let on = *flag != 0;
        let edit = if code == PRIM_ALLOW_UNSIT {
            ScriptFieldEdit::AllowUnsit { on }
        } else {
            ScriptFieldEdit::ScriptedSitOnly { on }
        };
        let effect = self.objects.apply_script_field(local_id, &edit);
        self.offer_script_effect(&effect);
    }

    /// PRIM_SIT_FLAGS (8267-8271), over `PartSetSitFlags` 17048-17053: every
    /// settable bit takes the word's value and the read-only
    /// `SIT_FLAG_SIT_TARGET` is ignored, which is what Q506's
    /// `ScriptFieldEdit::SitFlags` already writes and what
    /// `StoredScene::part_sit_flags` reads back.
    pub(super) fn prim_sit_flags_set(&self, local_id: u32, values: &[ListValue]) {
        let Some(ListValue::Int(flags)) = values.first() else {
            return;
        };
        let effect = self
            .objects
            .apply_script_field(local_id, &ScriptFieldEdit::SitFlags { flags: *flags });
        self.offer_script_effect(&effect);
    }

    /// PRIM_DAMAGE (8273-8280), over `PrimSetDamage` 6708-6713: the amount is
    /// the object's, clamped to `0..100`, and the type is accepted and dropped
    /// because the scene keeps none. `PrimFloat` is strict — a string that
    /// parses, a null and a key all refuse and skip the rule — and so is the
    /// type's `is not int`.
    ///
    /// The pin marks no group, schedules nothing and pushes nothing here, and
    /// Ferroan's `StoredScene::set_part_damage` stores on the root and stamps
    /// nothing, so the write offers nothing and the scene's collision damage
    /// reads the same value.
    pub(super) fn prim_damage_set(&self, local_id: u32, values: &[ListValue]) {
        let Some(damage) = values.first().and_then(prim_float) else {
            return;
        };
        let Some(ListValue::Int(_)) = values.get(1) else {
            return;
        };
        self.objects.set_part_damage(
            local_id,
            super::scene_damage_health::math_clamp(
                damage,
                0.0,
                super::scene_damage_health::DAMAGE_CLAMP_MAX,
            ),
        );
    }

    // ── The get half ──────────────────────────────────────────────────────

    /// The three flag reads (9254-9264), off the **read part's** own
    /// `GetEffectiveObjectFlags` and not off the root's: the word the pin masks
    /// is `m_flags | m_localFlags | InventoryEmpty`
    /// (`SceneObjectPart.cs` 2645-2651), which
    /// [`crate::prim_flags::effective_object_flags`] builds, and `part` in the
    /// getter is the prim the rule reads.
    ///
    /// A part the region no longer holds answers zero, as the pin's null host
    /// does: its word has no bit set.
    pub(super) fn prim_object_status_get(
        &self,
        local_id: u32,
        code: i32,
        out: &mut Vec<ListValue>,
    ) {
        let bit = match code {
            PRIM_PHYSICS => PHYSICS,
            PRIM_TEMP_ON_REZ => TEMPORARY_ON_REZ,
            _ => PHANTOM,
        };
        let on = self
            .objects
            .script_part(local_id)
            .is_some_and(|part| crate::prim_flags::effective_object_flags(&part) & bit != 0);
        out.push(ListValue::Int(i32::from(on)));
    }

    /// PRIM_CLICK_ACTION's read (9277-9279): the stored byte as an integer.
    pub(super) fn prim_click_action_get(&self, local_id: u32, out: &mut Vec<ListValue>) {
        let action = self
            .objects
            .script_part(local_id)
            .map_or(0, |part| i32::from(part.click_action));
        out.push(ListValue::Int(action));
    }

    /// PRIM_SIT_TARGET's read (9281-9290): the state, then the offset and the
    /// rotation the target carries **only when it is set**, and the zero vector
    /// and identity rotation when it is not. The state is the part's one
    /// boolean, which `SetSitTarget` always assigns explicitly
    /// (`SceneObjectPart.cs` 211-216, 159-172), so the read never reaches the
    /// derive-from-offset branch on a part this row wrote.
    pub(super) fn prim_sit_target_get(&self, local_id: u32, out: &mut Vec<ListValue>) {
        let Some(part) = self.objects.script_part(local_id) else {
            out.push(ListValue::Int(0));
            out.push(ListValue::Vector([0.0; 3]));
            out.push(ListValue::Rotation([0.0, 0.0, 0.0, 1.0]));
            return;
        };
        if part.sit_target_active {
            out.push(ListValue::Int(1));
            out.push(ListValue::Vector(part.sit_target_position));
            out.push(ListValue::Rotation(part.sit_target_rotation));
        } else {
            out.push(ListValue::Int(0));
            out.push(ListValue::Vector([0.0; 3]));
            out.push(ListValue::Rotation([0.0, 0.0, 0.0, 1.0]));
        }
    }

    /// PRIM_PHYSICS_SHAPE_TYPE's read (9292-9294): the stored byte as an
    /// integer. A part the region no longer holds answers zero.
    pub(super) fn prim_physics_shape_get(&self, local_id: u32, out: &mut Vec<ListValue>) {
        let shape = self
            .objects
            .script_part(local_id)
            .map_or(0, |part| i32::from(part.physics_shape_type));
        out.push(ListValue::Int(shape));
    }

    /// PRIM_ALLOW_UNSIT and PRIM_SCRIPTED_SIT_ONLY's reads (9150-9156): the
    /// property as `1` or `0`.
    pub(super) fn prim_sit_bit_get(&self, local_id: u32, code: i32, out: &mut Vec<ListValue>) {
        let on = self.objects.script_part(local_id).is_some_and(|part| {
            if code == PRIM_ALLOW_UNSIT {
                part.allow_unsit
            } else {
                part.scripted_sit_only
            }
        });
        out.push(ListValue::Int(i32::from(on)));
    }

    /// PRIM_SIT_FLAGS's read (9158-9160): `StoredScene::part_sit_flags`,
    /// which is `PartSitFlags` 17034-17041 — the stored NO_COLLIDE and NO_DAMAGE
    /// bits and then the derived sit-target, allow-unsit and scripted-only bits.
    /// A gone or hidden part answers zero, as the pin's null host does.
    pub(super) fn prim_sit_flags_get(&self, local_id: u32, out: &mut Vec<ListValue>) {
        let flags = self.objects.part_sit_flags(local_id).unwrap_or(0);
        out.push(ListValue::Int(flags));
    }

    /// PRIM_DAMAGE's read (9162-9166): the amount and the type.
    ///
    /// The amount is `PrimDamage` 6716, `Math.Max(0f, part.ParentGroup?.Damage
    /// ?? 0f)`: the scene keeps `-1.0` for "none", so a part that was never
    /// damaged reads `0.0` and not `-1.0`. The maximum is [`net_max`], the
    /// pin's `Math.Max` and not Rust's `f32::max`, because a NaN amount reaches
    /// this line — `llSetPrimitiveParams([PRIM_DAMAGE, llSqrt(-1.0), 0])` stores
    /// the NaN `PrimSetDamage`'s own clamp lets through (`Math.Clamp(NaN, 0f,
    /// 100f)` is NaN, measured) and `f32::max` would answer the other operand,
    /// turning an invalid calculation into valid zero damage. The missing part
    /// takes the `?? 0f`.
    pub(super) fn prim_damage_get(&self, local_id: u32, out: &mut Vec<ListValue>) {
        let damage = net_max(0.0, self.objects.part_damage(local_id).unwrap_or(0.0));
        out.push(ListValue::Float(damage));
        out.push(ListValue::Int(DAMAGE_TYPE_GENERIC));
    }
}

/// .NET's `Math.Max` for floats, which the pin's `PrimDamage` 6716 reads
/// (`LSLSystemAPI.cs` 6716 at Pin10 7dbaf74dd6) and Rust's `f32::max` is not.
///
/// Measured under .NET 10.0.15 on 27 December 2026, the runtime the script
/// oracle builds against: a NaN operand passes through with its payload and its
/// sign and the **first** NaN argument answering when both are NaN
/// (`Max(0f, NaN)` is NaN, `Max(payloadNaN, 0f)` and `Max(0f, payloadNaN)` both
/// answer the payload); a max of two zeros answers `-0` only when both carry the
/// negative sign, `Max(0f, -0f)` and `Max(-0f, 0f)` both answering `+0`; and
/// otherwise the larger, `Max(-inf, 0f)` answering `0f`. It is the same shape as
/// the stored scene's Q498 `net_min`, probed on 14 December 2026: the two agree
/// on the NaN rule, and the zero tie reads from the other side, `min` answering
/// `-0` when either argument carries the sign where `max` answers it only when
/// both do. The corner this row's readout turned on is the first — Rust's `max`
/// answers the *other* operand when one is NaN, so a NaN amount read back as
/// valid zero damage instead of as the invalid calculation it was.
fn net_max(a: f32, b: f32) -> f32 {
    if a.is_nan() {
        return a;
    }
    if b.is_nan() {
        return b;
    }
    if a == 0.0 && b == 0.0 {
        return if a.is_sign_negative() && b.is_sign_negative() {
            -0.0
        } else {
            0.0
        };
    }
    if a > b { a } else { b }
}

#[cfg(test)]
mod tests {
    use super::net_max;

    /// The corners the .NET 10.0.15 probe printed, each as the bit pattern the
    /// pin's `Math.Max` answers. A `f32::max` port answers the first, third and
    /// fourth rows differently, which is the defect this helper exists for.
    #[test]
    fn net_max_is_the_pins_math_max_not_ieee_max_num() {
        let nan = f32::from_bits(0x7FC01234);
        let other = f32::from_bits(0xFFC05678);
        assert_eq!(net_max(0.0, f32::NAN).to_bits(), f32::NAN.to_bits());
        assert_eq!(net_max(f32::NAN, 0.0).to_bits(), f32::NAN.to_bits());
        assert_eq!(net_max(nan, other).to_bits(), nan.to_bits());
        assert_eq!(net_max(other, nan).to_bits(), other.to_bits());
        assert_eq!(net_max(0.0, -0.0).to_bits(), 0x0000_0000);
        assert_eq!(net_max(-0.0, 0.0).to_bits(), 0x0000_0000);
        assert_eq!(net_max(-0.0, -0.0).to_bits(), 0x8000_0000);
        assert_eq!(net_max(3.0, -5.0).to_bits(), 3.0f32.to_bits());
        assert_eq!(net_max(-5.0, 3.0).to_bits(), 3.0f32.to_bits());
        assert_eq!(net_max(f32::NEG_INFINITY, 0.0).to_bits(), 0.0f32.to_bits());
        assert_eq!(
            net_max(f32::INFINITY, 0.0).to_bits(),
            f32::INFINITY.to_bits()
        );
        // Rust's own pair, for the record: the difference the probe found.
        assert_eq!(f32::max(0.0, f32::NAN), 0.0);
    }
}
