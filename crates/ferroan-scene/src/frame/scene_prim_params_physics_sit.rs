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
//     PRIM_TEMP_ON_REZ, 8057-8070 PRIM_OMEGA, 8072-8078 PRIM_CLICK_ACTION,
//     8080-8088 PRIM_SIT_TARGET, 8090-8096 PRIM_PHYSICS_SHAPE_TYPE,
//     8250-8253 PRIM_CAST_SHADOWS,
//     8255-8265 PRIM_ALLOW_UNSIT and PRIM_SCRIPTED_SIT_ONLY, 8267-8271
//     PRIM_SIT_FLAGS, 8273-8280 PRIM_DAMAGE, 8282-8285 PRIM_HEALTH,
//     8287-8294 PRIM_COLLISION_SOUND and 8384-8393 PRIM_PHYSICS_MATERIAL;
//     GetPrimParams 9034-9406 with the read cases at 9146-9148, 9150-9152,
//     9154-9156, 9158-9160, 9162-9166, 9168-9170, 9172-9174, 9254-9264,
//     9266-9275, 9277-9279, 9281-9290 and 9292-9294; SetPrimRule 7871;
//     SetObjectPhysics 2504-2516, PrimSetPhysicsMaterial 2656-2668,
//     PrimSetSitTarget 4058-4068, PrimSetClickAction 4175-4182, HasMoneyEvent
//     4185-4186, PrimSetDamage 6708-6713, PrimDamage 6716, PrimFloat
//     7324-7333, PrimSetPhysicsShapeType 7643-7654, NormalizedRot 2028-2032,
//     ShoutError 658-663, PrimSetCollisionSound 9875-9904, PrimCollisionSound
//     9909-9914, PrimTargetOmega 11218-11226, PrimOmegaSet 11229,
//     s_primOmegas 11235 and PrimOmega 11244-11259,
//     PartSitFlags 17034-17041 and PartSetSitFlags 17048-17053)
//   Source/OpenSim.Region.Framework/Scenes/SceneObjectPart.cs
//     (IsSitTargetSet 159-172, SetSitTarget 211-216, AllowUnsit 1435-1445,
//     ScriptedSitOnly 1457-1467, GetEffectiveObjectFlags 2645-2651,
//     PhysicsShapeType 1929-1960, invalidCollisionSoundUUID 1666, the three
//     collision-sound setters 1671-1728, AngularVelocity 1096-1121,
//     UpdateAngularVelocity 1076-1083, ApplyAngularVelocity 1089-1094 and
//     aggregateScriptEvents 5451-5502, and the field initialisers 370-374,
//     407-410)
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
//   PAY reverts to NONE unconditionally, as Q506's llSetClickAction does;
//   PrimTargetOmega's physical-actor branch is not carried, by D147;
//   PrimSetCollisionSound's miss shout rides the scene call's answer, every
//   line the pin spoke inside the call together, so a list holding two
//   unresolvable names speaks both in order as the pin does, a walk that stops
//   joining its own stop after them; and
//   PrimSetCollisionSound's aggregateScriptEvents is carried on its child branch
//   alone, the declared-event mask it rebuilds having no counterpart and the
//   group root's copy being TB458's - docs/found/Q504.md names each.
//   No C# source is copied into this file.
// Ferroan changes: Copyright (c) 2026 Ferroan contributors,
// SPDX-License-Identifier: MIT

//! Q504 (P4.G12.7d), the physics, sit and behaviour rules of the two
//! prim-params walks: the bodies the row adds to the two switches Q501 built in
//! `crate::frame` and Q503 widened beside it.
//!
//! Row P4.G12.7d. The shared port is [`crate::prim_params`], which already
//! declares all fifteen of the row's rule codes and their value counts, so the
//! walk needs no edit here and the file adds no rule number: it adds the
//! fifteen cases the pin's `SetPrimRule` and `GetPrimParams` define for this
//! group. Thirteen of them write against a store the row already carried; the
//! last two — PRIM_OMEGA and PRIM_COLLISION_SOUND, added in the row's second
//! pass over the review's FIX 2 — needed one figure the pin keeps and no column
//! carries, the unsaved `s_primOmegas` entry, and `StoredScene`'s spin overlay
//! now holds it.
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
//! One reach of the two new rules is **not** here: `PrimTargetOmega`'s
//! physical-actor branch (11220-11222), which is D147's as it is for Q467's
//! identical call, and which leaves the stored state where the pin's own early
//! return leaves it.
//!
//! The other, `aggregateScriptEvents` (5451-5502), is carried on its child
//! branch alone, and that branch is the review's fifth finding. The pin marks a
//! part that is not its own group's root for one full update, unconditionally
//! (`SceneObjectPart.cs` 5495-5501); `StoredScene`'s collision-sound arm answers
//! that mark as its one CRC step where it answered none, and the frame's offer
//! path takes a step as a full update. Three things in the call stay out: the
//! declared-event mask it rebuilds and the `m_localFlags` word it derives from
//! that mask, for want of a mask Ferroan does not carry, so no event is gated;
//! `UpdatePhysicsSubscribedEvents` (5499), which needs the actor D147 leaves to
//! the physics row; and the group root's branch, `SceneObjectGroup.cs`
//! 3078-3085, which copies the root's effective word onto every child and is
//! TB458's. docs/found/Q504.md names each.
//!
//! `PrimSetCollisionSound`'s miss shout on DEBUG_CHANNEL (9895-9899) **is**
//! here: the call's answer carries every unresolvable name the walk met, in the
//! order it met them, and the shim speaks them inside the call, so a list
//! holding two unresolvable names speaks both in order as the pin does (7838,
//! 9897) — the rule itself runs whatever the answer holds, so a name that
//! resolves after a miss still stores — and a walk that stops joins its own stop
//! after them. No recorded case misses a
//! name: of the fixture's six collision-sound cases four pass a parseable key,
//! one passes the empty name 9879-9880 answers with `invalidCollisionSoundUUID`
//! and not a shout — which `PrimCollisionSound`'s read (9909-9914) prints as
//! NULL_KEY — and one passes a number the rule's `is not string` (8291) refuses
//! before the body runs, so the recording's two debug lines are the walk's two
//! stops and the hand-written pair at the foot of the replay pins the two
//! misses in order with the write after them still storing.
//!
//! A new method of this group is `pub(super)`, the visibility a private method
//! of `crate::frame` has once Q795c's split has moved it out; `crate::frame`
//! carries the two declaration and the arm groups and nothing else, as Q503's
//! and Q474's rows set.

use super::*;

use crate::prim_flags::{PHANTOM, PHYSICS, TEMPORARY_ON_REZ};
use crate::prim_params::{
    PRIM_ALLOW_UNSIT, PRIM_PHANTOM, PRIM_PHYSICS, PRIM_TEMP_ON_REZ, prim_float, rule_text,
};
use crate::prim_params_faces::read_converted_float;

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
    /// A group settles once per rule, not once per selected part (Q504's
    /// review, the group-scan finding). The rule acts through
    /// `part.ParentGroup`, so a 128-prim selection of one flag reached the same
    /// group 128 times, and reaching a verdict on it costs two copies of the
    /// group's whole parts, inventory included — one in
    /// `group_flag_write_is_a_noop` and one in `apply_flag_edit` — so even the
    /// group already standing at the four bits was made to pay that twice per
    /// part. The pin's repeat application is the same `UpdateFlags` over the
    /// same word and `UpdatePrimFlags` returns before either its flag writes or
    /// its `ScheduleFullUpdate` (`SceneObjectPart.cs` 4937-4941), so nothing is
    /// lost by settling the group on its first application of the rule and
    /// skipping the rest. [`crate::prim_params::RulePass`] is that record: the
    /// walk builds one per rule and hands it to every application of the rule,
    /// and rebuilds it for the next, so a list that repeats a rule writes it
    /// again. The walk's own charge is unchanged, so the cap in
    /// `docs/limits/script.prim-params-set-applies.md` still counts
    /// applications and not bytes.
    pub(super) fn prim_object_status_set(
        &self,
        local_id: u32,
        code: i32,
        values: &[ListValue],
        pass: &mut crate::prim_params::RulePass,
    ) {
        let Some(ListValue::Int(flag)) = values.first() else {
            return;
        };
        let root = self.objects.root_local(local_id);
        if root.is_some_and(|root| pass.is_settled(root)) {
            return;
        }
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
        // Settled before the guard and not after it: a group that already stands
        // at the four bits answers the same verdict for the rest of this rule as
        // one that has just been written them, so both outcomes spare the group's
        // other parts the two copies.
        if let Some(root) = root {
            pass.settle(root);
        }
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

    /// PRIM_OMEGA (8057-8070), over `PrimTargetOmega` 11218-11226: the prim the
    /// script names spins about its own centre, so a child writes its own
    /// angular velocity and not the root's. The axis is a vector and anything
    /// else leaves the prim alone (8060).
    ///
    /// The two rates are the one float reading in this file that is not
    /// [`prim_float`]'s strict `PrimFloat` (7324-7333). The pin wraps them in
    /// one `try` around `(float)Convert.ToDouble` (8062-8067) whose `catch`
    /// skips the rule, which is what [`read_converted_float`] carries for
    /// PRIM_COLOR's alpha (7881), PRIM_ROT_TEXTURE's rotation and PRIM_GLOW's
    /// glow (7920), over [`crate::prim_params::alpha_to_f64`], the pin's
    /// `Convert.ToDouble` itself: a text that parses a double spins the prim,
    /// and a text that does not, a null, a vector, a rotation, a list and a key
    /// whose string does not parse all leave it as it was. `PRIM_DAMAGE`,
    /// `PRIM_COLLISION_SOUND` and `PRIM_PHYSICS_MATERIAL`'s four read through
    /// the strict reader instead, so the two conversions differ here on a
    /// numeric string, a null and a parseable key alone, and nowhere else.
    ///
    /// The omega itself, the `NotEqual` gate, the body write and the
    /// `s_primOmegas` record are [`Self::prim_omega_write`]'s, which Q467's
    /// `llTargetOmega` reaches through the same body.
    ///
    /// `physics` is the frame's worker handle, carried so the write can reach
    /// the body; `None` is a region whose worker is not running, and the pin's
    /// counterpart of that region holds no `PhysActor` at all, so the choice
    /// stays the stored flags' and only the write is lost.
    pub(super) fn prim_omega_set(
        &self,
        local_id: u32,
        values: &[ListValue],
        physics: Option<&Physics>,
    ) {
        let Some(ListValue::Vector(axis)) = values.first() else {
            return;
        };
        let Some(spinrate) = read_converted_float(values, 1) else {
            return;
        };
        let Some(gain) = read_converted_float(values, 2) else {
            return;
        };
        let Some(facts) = self.objects.describe(local_id) else {
            return;
        };
        self.prim_omega_write(local_id, &facts, *axis, spinrate, gain, physics);
    }

    /// Whether the frame's placement record holds a **dynamic** body for this
    /// root, which is the question Q889's review FIX 2 puts to the omega rule:
    /// the pin's actor is already the body the flag rule made when an omega rule
    /// runs after it in one call, and Ferroan's is not until the next
    /// `sync_prim_bodies`.
    ///
    /// The record is [`Scene::physics_placed`], the frame's own vouching for what
    /// the worker holds (its note at `scene_state.rs`), read at the root's own
    /// prim and not at the linkset's: `ScenePrim::physical` is the group's
    /// Dynamic layer flag, carried on every part of it, and the re-push loop
    /// reads the same field for the same question (`run.rs` 314). A root the
    /// record holds no entry for is not
    /// dynamic — the worker holds no body to write, which is the pin's `pa == null`
    /// arm — and the spin it is owed waits with the rest.
    fn placed_body_is_dynamic(&self, root: u32) -> bool {
        self.physics_placed
            .get(&root)
            .and_then(|prims| prims.iter().find(|prim| prim.local == root))
            .is_some_and(|prim| prim.physical)
    }

    /// `PrimTargetOmega` 11218-11226 over one resolved write. The pin reaches
    /// this one body from three entry points — `llTargetOmega` (11204-11208),
    /// this row's PRIM_OMEGA rule (8057-8070) and `iwLinkTargetOmega`
    /// (11261-11265), which walks a link's parts — and Ferroan's two are
    /// [`Self::prim_omega_set`] and Q467's `scene_target_omega`, so both run
    /// the same omega, the same gate and the same record.
    ///
    /// The `NotEqual` gate is `UpdateAngularVelocity`'s (`SceneObjectPart.cs`
    /// 1076-1083), compared component-wise with C#'s `!=` so a NaN omega
    /// differs from the stored one, and the write it admits is
    /// `ApplyAngularVelocity` (1089-1094): the setter's NaN and infinity guard,
    /// the revised block, the stamp and the offer — terse for a part on the
    /// grid and full for an attachment's, as Q467's pair carries it. The
    /// drag's `RecordScriptOmega` refusal (`SceneObjectGroup.cs`
    /// 5165-5177) never fires on a scene with no drag.
    ///
    /// The omega is the pin's pair and [`crate::look_at::target_omega`] takes
    /// which one it is. The physical branch (11220-11222) is `axis *
    /// (spinrate * gain)`; the else branch (11223) is `axis * spinrate` with a
    /// gain of zero stopping it. The pin tests the **addressed** part's own
    /// actor at 11220 — `m_host` for `llTargetOmega` (11207), the part the walk
    /// names for this rule (8068) and for `iwLinkTargetOmega`'s (11264) — so a
    /// script in a child that names itself is tested on the child's actor and
    /// not the root's. Both facts come from [`StoredScene::actor_is_physical`],
    /// which reads the actor the pin reads and not the flag beside it: the root's
    /// `PrimFlags.Physics` bit goes true on a `PRIM_PHYSICS, TRUE` edit the
    /// region refuses, because `DoPhysicsPropertyUpdate` returns at
    /// `SceneObjectPart.cs` 2499-2500 with `physical_prim` off and never turns
    /// the actor physical, and the refusal is tracked where the edit made it
    /// (`track_actor_edits`, 3551). Reading the bit instead scaled a refused
    /// spin by the gain the pin does not apply. A region with no worker holds no
    /// actor at all, so the choice falls to 11223 there as it does in the pin's
    /// module-less region.
    ///
    /// The body write is the setter's (1115-1119) and its three tests are the
    /// pin's: the actor is not null, it is physical, and **the part is the
    /// group's root** (`ParentGroup.RootPart == this`). A child of a physical
    /// group therefore stores the value and writes no body, `UpdateAngularVelocity`
    /// having reached the part and not the group. The route is the one Q465
    /// opened, `physics.set_scene_prim_angular`, and no second one.
    /// `Ok(false)` is the worker holding no body for the local — the pin's
    /// `pa == null` arm — and `Err` is a Ferroan failure with no C# equivalent;
    /// neither changes what is stored, because the pin assigns the cache at
    /// 1113 **before** it writes the actor at 1118, and an `Err` is reported
    /// rather than answered because neither caller of this body answers a
    /// failure the pin does not answer.
    ///
    /// The value the body takes is the **stored** one, past the setter's NaN and
    /// infinity guard, and not the omega this computed: C# writes
    /// `m_angularVelocity` at 1111 or 1113 according to that guard and then
    /// hands the actor the field it just wrote (1118), so a guard-shaped zero
    /// reaches the body rather than the omega that tripped it. The actor's own
    /// setter refuses a value that is not a number as well (`JoltPrim.cs`
    /// 1810-1821, 1815), which is the second guard this row's `stored` already
    /// satisfies. The gain of zero on a physical root stops it through the rate
    /// rather than through the else branch's `==`.
    ///
    /// The unsaved `s_primOmegas` entry (11225) is stored **whatever** the gate
    /// did, because the pin's `AddOrUpdate` runs after it and not inside it.
    /// That entry is what makes [`StoredScene::prim_omega`] answer the write's
    /// own axis, spin rate and gain rather than the scene's — including a write
    /// that leaves the angular velocity unchanged, where the gate offers nothing
    /// and the read still answers the gain that was asked for (Q504's review:
    /// `llTargetOmega(<0,0,1>, 2.0, 0.25)` followed by `PRIM_OMEGA`'s read
    /// returned 1.0 while the pin answers 0.25) — and it is keyed by the
    /// addressed prim and not by the root. It holds what `part.AngularVelocity`
    /// now reads, which is the omega past the setter's NaN and infinity guard
    /// (`SceneObjectPart.cs` 1110-1113) and not the omega this computed.
    ///
    /// That figure is the omega this computed only while the actor holds what
    /// the gate wrote, and 11225's read is what makes it so: the getter
    /// (`SceneObjectPart.cs` 1097-1107) refreshes a physical root's cache from
    /// the actor when it is read, and the read runs after the gate and not
    /// inside it. A body still turning under a cache the gate saw as zero is the
    /// case that decides it — the gate skips both of two consecutive stops, and
    /// the pin's first one records the rate the actor holds and its second,
    /// comparing against a cache the first refreshed, stops the body. So a
    /// physical root's record takes the actor's own figure through
    /// [`Physics::scene_prim_state`], and the part's cache is refreshed to it
    /// beside the record, as the getter's assignment (1104) does and as
    /// [`StoredScene::prim_omega`]'s comparison against the part's live field
    /// needs.
    ///
    /// Q889's second round's FIX 2 adds the case where the actor holds nothing at
    /// all yet. A gate that skipped **and** a placement still pending leaves the
    /// body the record holds static, so the read-back above has no dynamic actor
    /// to answer, and the pin's getter (1104) would refresh the cache from the
    /// **fresh** actor the next placement builds at `SceneObjectPart.cs` 4992 —
    /// whose `_rotationalVelocity` nothing wrote, and so is zero. The record then
    /// takes that zero and refreshes the cache to it, which is what lets the
    /// second of two equal physical requests through the gate at 1081 instead of
    /// letting both skip and leaving the body at rest under a part that reads as
    /// spinning. A gate that admitted keeps the branch's own product, because that
    /// is the figure the actor will hold once the placement sends the owed value.
    pub(super) fn prim_omega_write(
        &self,
        local_id: u32,
        facts: &PartFacts,
        axis: [f32; 3],
        spinrate: f32,
        gain: f32,
        physics: Option<&Physics>,
    ) {
        let Some(current) = self
            .objects
            .script_part(local_id)
            .map(|part| part.angular_velocity)
        else {
            return;
        };
        let physical = physics.is_some() && self.objects.actor_is_physical(local_id);
        // Q889's review FIX 2: which of the pin's two shapes this write is. The
        // pin's flag rule has already turned the actor physical and recreated the
        // body when an omega rule runs after it in the same call
        // (`SceneObjectPart.cs` 5004 over 2541, `JoltPrim.RecreateBody` 1399), so
        // 1118 writes onto a dynamic body. Ferroan's flag rule records and marks,
        // and the body is placed at the next synchronization, so the record here
        // still holds the **static** one and a spin written into it is lost with
        // the entry `sync_prims` removes. The placed state is the frame's own
        // record (`physics_placed`), read here rather than asked of the worker:
        // the worker's body is the one the record vouches for, and the two cannot
        // disagree inside one scene call because only `sync_prim_bodies` writes
        // the record and it runs on this thread.
        let body_dynamic = physical && facts.is_root && self.placed_body_is_dynamic(local_id);
        let omega = crate::look_at::target_omega(axis, spinrate, gain, physical);
        let stored = if crate::look_at::is_nan_or_infinity(omega) {
            [0.0, 0.0, 0.0]
        } else {
            omega
        };
        // Q889's review FIX 2 (29 December, second round): whether this call
        // queued a spin the placement has not sent yet. The read below answers a
        // different figure for each of the three shapes this write takes — a gate
        // that skipped, which queues nothing and leaves the actor the next
        // placement makes holding zero; a gate that admitted onto a body already
        // dynamic, which queues nothing and reads the body back; and a gate that
        // admitted while the placement is pending, which queues and whose actor
        // will hold what it queued. Only the first, and only while its placement
        // is pending, reaches the branch below.
        let mut queued = false;
        if (current[0] != omega[0] || current[1] != omega[1] || current[2] != omega[2])
            && self.objects.script_angular_velocity(local_id, omega)
        {
            // 1115-1119, and its third test: the group's root. A child of a
            // physical group stores above and writes no body here, and a part
            // whose actor is not physical stores and writes nothing either.
            if physical && facts.is_root {
                if body_dynamic {
                    if let Some(physics) = physics {
                        // The three arms of `Physics::set_scene_prim_angular`, as
                        // `scene_velocity_mass.rs` answers its two writes: the body
                        // took the spin, or the worker holds no body for the local
                        // and answers the pin's `pa == null` arm, and neither
                        // changes what is stored. An `Err` is a Ferroan failure
                        // with no C# equivalent, reported here because neither
                        // caller of this body answers a failure the pin does not
                        // answer.
                        match physics.set_scene_prim_angular(local_id, stored) {
                            Ok(_) => {}
                            Err(error) => {
                                tracing::warn!(
                                    local_id,
                                    %error,
                                    "the spin reached the part and not its body: the worker did not answer"
                                );
                            }
                        }
                    }
                } else {
                    // The body the record holds is the static one this root's
                    // next placement replaces, so the spin waits in the scene
                    // instead of going into it. Nothing is written to the body:
                    // the pin writes the actor and not a body that is about to be
                    // thrown away, and `sync_prims` takes the retained motion with
                    // the entry (native.rs's `set_prim_angular` keeps it for a
                    // static body precisely so a later placement can read it, and
                    // `run.rs`'s replacement removes the entry and with it that
                    // copy). The frame's `sync_prim_bodies` sends what it took
                    // back for the roots it placed as dynamic, which is the pin's
                    // order — the body holds the spin before the step runs.
                    self.objects.note_owed_spin(local_id, stored);
                    queued = true;
                }
            }
            let offer = if facts.attachment {
                Offer::Full(local_id)
            } else {
                Offer::Terse(local_id)
            };
            self.offer_edit(&[offer]);
        }
        // 11225's read, after the gate and not inside it, so it runs on a write
        // the gate skipped too. The three arms of `Physics::scene_prim_state`
        // answer as the pin's actor does: a state is the actor's own
        // rotational velocity, `Ok(None)` is the pin's `pa == null` arm and
        // leaves the cache the getter would have answered, and an `Err` is a
        // Ferroan failure with no C# equivalent — the request queue is full, not
        // the actor missing — for which `stored` stands in exactly as it does for
        // the write above, reported rather than answered because neither caller
        // of this body answers a failure the pin does not answer.
        let mut recorded = stored;
        // The read-back waits for the body that will hold the spin. A root whose
        // placed body is still the static one reads **zero** back from it, where
        // the pin's getter (1104) would refresh the cache from the dynamic actor
        // that 1118 just wrote, so an owed spin records the branch's own product —
        // which is the figure the actor will hold once the synchronization places
        // the body and hands it the owed value. The window this leaves is the lag
        // itself: a `PRIM_OMEGA` read between the rule and the placement answers
        // the spin the body is owed and not yet turning under, where the pin's
        // in-place update has no such window.
        if body_dynamic && let Some(physics) = physics {
            match physics.scene_prim_state(local_id) {
                Ok(Some(state)) => {
                    recorded = state.angular;
                    // The getter's assignment (1104) and nothing more. The pin's
                    // getter marks the group nothing and schedules no block, so
                    // this is the field write and not
                    // `script_angular_velocity`'s revised one; the effect it
                    // answers carries no CRC step and no properties, and a
                    // skipped write has no offer to make either, as the gate's
                    // own offer above is the only one this call offers.
                    let _ = self.objects.apply_script_field(
                        local_id,
                        &crate::stored_scene::ScriptFieldEdit::AngularVelocity {
                            angular: recorded,
                        },
                    );
                }
                Ok(None) => {}
                Err(error) => {
                    tracing::warn!(
                        local_id,
                        %error,
                        "the spin's record could not read the body back: the worker did not answer"
                    );
                }
            }
        } else if physical && facts.is_root && !queued {
            // Q889's review FIX 2 (29 December, second round): the gate skipped
            // **and** the placement is still pending, so this call queued no spin
            // and the figure the placement hands this root's body is whatever the
            // store already holds for it. The pin's getter (1101-1105) refreshes
            // the part's cache **from the actor**, and the actor is the one
            // `SceneObjectPart.cs` 4992's `AddToPhysics` — where 4982 took the old
            // one away — or `JoltPrim.IsPhysical`'s `RecreateBody` (1399) makes,
            // built from a `_rotationalVelocity` nothing wrote **except** an
            // earlier rule's spin, which sits in the store and goes to the body at
            // the same synchronization.
            //
            // So the read answers the owed figure when one is owed, and the fresh
            // actor's zero when none is. That second case is the whole of FIX 2:
            // recording the requested value instead let two equal physical requests
            // both skip, the first leaving the cache holding the figure the second
            // then compared against, so neither ever reached 1118 and the body the
            // synchronization placed stood at rest under a part that reads as
            // spinning. A gate that admitted leaves `queued` set and keeps the
            // branch's product above, which is the figure the actor will hold once
            // the placement hands it the owed value — the same reasoning, and the
            // owe an **earlier** rule queued is the third round's self-review
            // finding, which this call's own `queued` local cannot see. Neither
            // figure is one this call computed: both are what the store or the
            // fresh actor holds. The cache assignment is the getter's (1104) and
            // nothing more, for the reason the arm above gives: no CRC step, no
            // properties and no offer.
            recorded = self
                .objects
                .peek_owed_spin(local_id)
                .unwrap_or([0.0, 0.0, 0.0]);
            let _ = self.objects.apply_script_field(
                local_id,
                &crate::stored_scene::ScriptFieldEdit::AngularVelocity { angular: recorded },
            );
        }
        self.objects.note_omega(
            local_id,
            crate::stored_scene::OmegaSet {
                axis,
                spinrate,
                gain,
                omega: recorded,
            },
        );
    }

    /// PRIM_COLLISION_SOUND (8287-8294), over `PrimSetCollisionSound`
    /// 9875-9904: the name resolves to a key or to a sound item's asset id, the
    /// volume is held to SL's 0.0-1.0 by `Math.Clamp` before the two setters
    /// run, and the pin's `is not string` and `PrimFloat` both refuse the rule
    /// for a value of the wrong type.
    ///
    /// The miss answers `Some` with the body the pin shouts, and stores nothing
    /// (Q504's review, the missing-sound finding). When neither the key nor the
    /// addressed part's own task inventory resolves the name,
    /// `PrimSetCollisionSound` runs `ShoutError($"Could not find sound
    /// '<name>'")` (9895-9899) and returns before either setter, so the prim
    /// keeps the sound it had and the call still answers its void; the frame
    /// prefixes and cuts the body the way every other `ShoutError` rides
    /// (`crate::notecard::script_error_shout`, 658-663).
    ///
    /// The pin speaks each miss as it meets it (7838, 9897), so the answer
    /// carries every miss the walk met — this rule's and every other rule's — in
    /// the order it met them, and the shim speaks them inside the call before it
    /// pushes (Q504's review FIX, replacing the shape that carried the first line
    /// and posted each later one once the drive had ended, after the call's own
    /// slice). A walk that met more than `script.prim-params-set-shouts` of them
    /// is refused on that id instead, the collection having stopped at the cap
    /// while the walk itself ran to its end. No recorded case misses a name — the
    /// fixture's six are a key, the zero key, the empty string, a key at a volume
    /// over the clamp, a number where a string belongs and a set-wide write of
    /// the key — so the recording's two debug lines are the walk's two stops, and
    /// the hand-written pair at the foot of the replay pins both misses in order
    /// with the write after them still storing. docs/found/Q504.md records the
    /// pair.
    ///
    /// A write that resolves ends where the pin's does, at
    /// `part.aggregateScriptEvents()` (9903), and the mark that call leaves on a
    /// child is this rule's one viewer update: a part that is not its own group's
    /// root is marked for a full update unconditionally (`SceneObjectPart.cs`
    /// 5495-5501), and `apply_script_field`'s arm answers that mark as its one
    /// CRC step, which `offer_script_effect` takes as a full update. A group root
    /// takes the other branch, the group copy TB458 records, and marks nothing.
    /// Q504's review, the dropped-viewer-update finding.
    pub(super) fn prim_collision_sound_set(
        &self,
        local_id: u32,
        values: &[ListValue],
    ) -> Option<String> {
        let name = values.first().and_then(rule_text)?;
        let volume = values.get(1).and_then(prim_float)?;
        let part = self.objects.script_part(local_id)?;
        let Some(sound) = collision_sound_id(&part, &name) else {
            return Some(format!("Could not find sound '{name}'"));
        };
        let effect = self.objects.apply_script_field(
            local_id,
            &ScriptFieldEdit::CollisionSound {
                sound,
                volume: super::scene_damage_health::math_clamp(volume, 0.0, 1.0),
            },
        );
        self.offer_script_effect(&effect);
        None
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

    /// PRIM_OMEGA's read (9266-9275), over `PrimOmega` 11244-11259: the axis
    /// normalised, the spin rate multiplied by the magnitude of the axis the
    /// write named, then the gain. While the prim still spins from a
    /// `PRIM_OMEGA`, `llTargetOmega` or `iwLinkTargetOmega` this is the write's
    /// own three; otherwise the scene has only the angular velocity — its
    /// direction, its rate and a gain of 1 for a spin and 0 for none.
    /// [`StoredScene::prim_omega`] carries both branches and the comparison
    /// between them; a part the region no longer holds contributes nothing, as
    /// the pin's null host does.
    pub(super) fn prim_omega_get(&self, local_id: u32, out: &mut Vec<ListValue>) {
        let Some((axis, spinrate, gain)) = self.objects.prim_omega(local_id) else {
            return;
        };
        out.push(ListValue::Vector(axis));
        out.push(ListValue::Float(spinrate));
        out.push(ListValue::Float(gain));
    }

    /// PRIM_COLLISION_SOUND's read (9172-9174), over `PrimCollisionSound`
    /// 9909-9914: the stored key and the stored volume, the suppressed
    /// all-ones key answering `NULL_KEY` and the zero key answering itself. A
    /// part the region no longer holds answers the zero key and the zero volume,
    /// as the pin's null host does.
    ///
    /// The element is the key's text and not a key element: the pin's helper
    /// adds `sound.ToString()`, a string, and Ferroan's engine types a string
    /// element the same either way — `llGetListEntryType` answers 4 for text
    /// that parses as a key — so the recording's type digit is the pin's and the
    /// text is the dashed lower-case UUID both spellings carry.
    pub(super) fn prim_collision_sound_get(&self, local_id: u32, out: &mut Vec<ListValue>) {
        let (sound, volume) = self
            .objects
            .script_part(local_id)
            .map(|part| (part.collision_sound, part.collision_sound_volume))
            .unwrap_or((Uuid::nil(), 0.0));
        let shown = if sound == crate::collision_sounds::INVALID_COLLISION_SOUND {
            Uuid::nil()
        } else {
            sound
        };
        out.push(ListValue::Text(shown.to_string().into_bytes()));
        out.push(ListValue::Float(volume));
    }
}

/// `PrimSetCollisionSound`'s resolution of the name the rule carries
/// (9875-9904 at Pin10 7dbaf74dd6), in the pin's own order: the empty string is
/// SL's "suppress the collision sound" and reads as the scene's
/// `invalidCollisionSoundUUID`; otherwise the text is a key **first** and a
/// sound item's name second, the reverse of [`crate::gltf::resolve_texture`],
/// and the scan matches `AssetType.Sound` alone on the **addressed part's** own
/// task inventory and not on the host's — a child link resolves the child's
/// inventory. `None` is the miss the setter's doc records.
fn collision_sound_id(part: &ObjectPart, name: &str) -> Option<Uuid> {
    if name.is_empty() {
        return Some(crate::collision_sounds::INVALID_COLLISION_SOUND);
    }
    if let Some(id) = crate::gltf::omv_try_uuid(name) {
        return Some(id);
    }
    // The pin holds `sound = UUID.Zero` through the scan and shouts when it is
    // still zero afterwards, so a sound item whose asset id is the zero key is
    // the miss too and not a resolution.
    let found = part
        .items
        .iter()
        .find(|item| item.asset_type == crate::gltf::ASSET_TYPE_SOUND && item.name == name)
        .map(|item| item.asset_id);
    match found {
        Some(id) if !id.is_nil() => Some(id),
        _ => None,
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
    use super::{collision_sound_id, net_max};
    use crate::collision_sounds::INVALID_COLLISION_SOUND;
    use uuid::Uuid;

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

    /// The four resolutions `PrimSetCollisionSound` 9881-9894 makes, in the
    /// pin's own order: the empty string is SL's suppress and reads as the
    /// scene's all-ones key; a text that parses as a key is that key, **before**
    /// any inventory name is tried; then the addressed part's own task inventory
    /// for an `AssetType.Sound` item of that name; and a miss, a nil asset id on
    /// the found item included, is the `None` the setter's doc records.
    ///
    /// The order is the reverse of [`crate::gltf::resolve_texture`]'s, and the
    /// scan is the part's own and not the script host's, so a child link
    /// resolves the child's inventory. Both are what this test pins.
    #[test]
    fn collision_sound_id_resolves_in_the_pins_own_order() {
        let key = Uuid::parse_str("9b1d5f3e-2a47-4c81-9d0e-6f2a7c4b1e35").unwrap();
        let nil = Uuid::nil();

        // The empty string, and the empty string alone: a text that is not
        // empty and does not parse is not a suppress.
        let mut part = crate::blank_part();
        assert_eq!(collision_sound_id(&part, ""), Some(INVALID_COLLISION_SOUND));

        // A key that parses answers itself without any scan, even where the
        // part's inventory holds an item of the same name pointing elsewhere —
        // the parse comes first, and the two disagree here on purpose.
        part.items
            .push(sound_item("some sound", Uuid::from_u128(7)));
        assert_eq!(collision_sound_id(&part, &key.to_string()), Some(key));

        // The zero key: a resolution, and not the miss. The pin holds
        // `UUID.Zero` through the scan and shouts only when the scan leaves it
        // zero, so a key a script spells out answers before the scan runs.
        assert_eq!(collision_sound_id(&part, &nil.to_string()), Some(nil));

        // The scan: a sound item of that name on the addressed part.
        part.items.push(sound_item("my sound", Uuid::from_u128(9)));
        assert_eq!(
            collision_sound_id(&part, "my sound"),
            Some(Uuid::from_u128(9))
        );

        // A sound item whose asset id is the zero key is the miss too, which is
        // the pin's own `UUID.Zero`-after-the-scan test and not a nil check
        // Ferroan invented.
        let mut nil_asset = crate::blank_part();
        nil_asset.items.push(sound_item("nil sound", nil));
        assert_eq!(collision_sound_id(&nil_asset, "nil sound"), None);

        // The scan is on asset type 1 and not on `SoundWAV`'s 17, and it is the
        // addressed part's own: a name an item of another type carries, or a
        // name only another part holds, is a miss.
        let mut wrong_type = crate::blank_part();
        let mut texture = sound_item("a texture", Uuid::from_u128(3));
        texture.asset_type = 17;
        wrong_type.items.push(texture);
        assert_eq!(collision_sound_id(&wrong_type, "a texture"), None);
        assert_eq!(collision_sound_id(&part, "a sound nobody holds"), None);
    }

    /// One task-inventory row shaped as a sound: the fields the scan reads are
    /// the type, the name and the asset id, and [`crate::blank_item`] leaves all
    /// three empty.
    fn sound_item(name: &str, asset_id: Uuid) -> crate::objects::InventoryItem {
        let mut item = crate::blank_item(0);
        item.asset_type = crate::gltf::ASSET_TYPE_SOUND;
        item.name = name.to_owned();
        item.asset_id = asset_id;
        item
    }
}
