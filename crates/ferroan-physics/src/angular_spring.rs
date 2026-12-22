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
//   * Neither the name of halcyon nor the names of its
//     contributors may be used to endorse or promote products derived from
//     this software without specific prior written permission.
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
// Cite HalcyonBasicForces.cs 1-33 and BasicForcesStepProvider.cs 1-39.
// The full Halcyon terms are also in licenses/Halcyon.txt.
//
// Copyright (c) 2026 Legion Builds
//
// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.
//
// Ported to Rust for Ferroan from
//   Source/OpenSim.Region.PhysicsModules.Jolt/JoltPrim.AngularTarget.cs
//   Source/OpenSim.Region.PhysicsModules.Jolt/BasicForcesStepProvider.cs
//   Source/OpenSim.Region.PhysicsModules.Jolt/HalcyonBasicForces.cs
//   Source/OpenSim.Region.PhysicsModules.Jolt.Vehicles/VehicleSpring.cs
//   Source/OpenSim.Region.PhysicsModules.Jolt/JoltPrim.cs (BodyOrientationOf)
//   KanikaBreed/OpenSim-Tranquillity @ 41f18f983bb2bfc82e033fed410d361ba57d5aa4.
// This port remains available under MPL-2.0 and forms part of Ferroan's
// MIT-licensed work. The Halcyon laws remain BSD-3-Clause.
// Ferroan changes: Copyright (c) 2026 Ferroan contributors.
// SPDX-License-Identifier: MPL-2.0

//! The rotation look-at's per-slice half: the Second Life spring and the
//! InWorldz Halcyon law over one collision step, and the state the steps
//! carry.
//!
//! `BasicForcesStepProvider.StepAngularSpring` (444-505) is the Second Life
//! critically damped spring of `JoltPrim.AngularTarget.cs` 18-37: a virtual
//! rotation and angular velocity follow `r'' = -r / T^2 - 2 r' / T` with
//! `T = max(strength, min(damping, 1))`, and each step sets the body's angular
//! velocity to the one that takes it, over the step the engine takes (through
//! its angular damping), from the rotation it really has to the spring's
//! rotation at the end of the step. `StepRotLookHalcyon` (321-380) runs
//! `HalcyonBasicForces.RotLook`'s law (276-284) with the stall allowance
//! (351-367): the same second-order map at `RotLookAtScale`, clamped to
//! strength 0.1..1 and damping 0.1..100 (`ClampRotLookAt`, 262-266), and zero
//! inside `AtRotTolerance`. Both laws share the provider's loss state
//! (`_havePrev`, `_prevQ`, `_prevCmd`, `_prevScale`, `_loss`), so a mode
//! switch mid-turn carries it, as the pin does.
//!
//! The quaternion and vector operations are `System.Numerics`' on .NET 10 x64,
//! in the term order the pin runs them: `Quaternion.Multiply` in the scalar
//! form's order, `Normalize` over the pairwise-summed length,
//! `CreateFromAxisAngle` with the axis as given and the sine and cosine taken
//! in double precision and cast back, the vector dot and length left to right,
//! and a vector divided by a number component by component. Each form was
//! compared bit for bit against the pinned runtime on linux-x64 for this port
//! (the probe's outputs are the tests below), and `AngleBetween`'s dot is the
//! left-to-right sum (`JoltPrim.AngularTarget.cs` 251-255).
//!
//! The axis locks are ported in their controls (Q125, P3.44): the stored
//! byte, the dominant-axis mapping and the body's infinite-inertia axes exist
//! now. The spring's read of them does not: the plan the pin fills from
//! `_bodyLockX/Y/Z` (`JoltPrim.AngularTarget.cs` 220-222) carries no lock
//! fields here, so `Free` and `LockedPart` (510-521) stay the identity and
//! the loss state stores `next` where the pin stores `Free(next, q)` (367) —
//! `docs/found/Q125.md` records the deviation. The sleep rule (`ApplySleepRule`,
//! `JoltPrim.Targets.cs` 336-347) is not ported either: this crate has no
//! allow-sleeping seam, the approaching flags that feed it are read nowhere
//! else, and the recording's awake flags come from the engine's own sleep.
//! A body that has strayed past `ResyncAngle` from the spring's rotation
//! starts the spring again from it (450-458), and a command whose length
//! passes `MaxAngularSpeed` zeroes the virtual state (492-496).

use crate::targets::second_order;
use crate::vehicle_math::{dotnet_max_f, dotnet_min_f, math_clamp_f};

/// `MinLookAtStrength` (`JoltPrim.AngularTarget.cs` 71-72): a strength below
/// it has no effect, and the request is kept.
pub const MIN_LOOK_AT_STRENGTH: f32 = 0.0445;

/// `MaxLookAtDamping` (`JoltPrim.AngularTarget.cs` 74-75): damping is capped
/// at 1.0, a larger value being reduced to it.
pub const MAX_LOOK_AT_DAMPING: f32 = 1.0;

/// `ResyncAngle` (`JoltPrim.AngularTarget.cs` 77-78, rad): the body this far
/// from the spring's rotation was moved by something else, and the spring
/// starts again from it.
pub const RESYNC_ANGLE: f32 = 0.35;

/// `HoldAngle` (`JoltPrim.AngularTarget.cs` 80-81, rad): a body asleep this
/// close to its target (Second Life) is at its target and left asleep. The
/// InWorldz hold is `AtRotTolerance`, a degree (`JoltPrim.AngularTarget.cs`
/// 200-205).
pub const HOLD_ANGLE: f32 = 0.0035;

/// `MinLossTurn` (`JoltPrim.AngularTarget.cs` 83-84, rad): a turn to make
/// under which no allowance is made for what the engine takes from the
/// command.
pub const MIN_LOSS_TURN: f32 = 0.0005;

/// `StalledAngularSpeed` (`JoltPrim.AngularTarget.cs` 89-90, rad/s): a spin
/// under which a body is taken to have stalled against friction, and the last
/// command's missing share is asked for again (Halcyon only, 356).
pub const STALLED_ANGULAR_SPEED: f32 = 0.2;

/// `HalcyonBasicForces.RotLookAtScale` (89): 100, the spring's stiffness
/// scale.
pub const ROT_LOOK_AT_SCALE: f32 = 100.0;

/// `HalcyonBasicForces.AtRotTolerance` (92, rad): one degree. Within it the
/// Halcyon law sets the angular velocity to zero (278-279).
pub const AT_ROT_TOLERANCE: f32 = std::f32::consts::PI / 180.0;

/// `SetRotLookAtTarget` holds the strength to 0.1..1 and the damping to
/// 0.1..100 (`HalcyonBasicForces.cs` 94-95).
pub const MIN_ROT_LOOK_STRENGTH: f32 = 0.1;
pub const MAX_ROT_LOOK_STRENGTH: f32 = 1.0;
pub const MIN_ROT_LOOK_DAMPING: f32 = 0.1;
pub const MAX_ROT_LOOK_DAMPING: f32 = 100.0;

/// `MinQuaternionLengthSq` (`NonFiniteGuard.cs` 42): below this squared
/// length a quaternion carries no rotation and normalising it divides by ~0.
/// The pin's `APIDTarget` setter refuses it (`JoltPrim.AngularTarget.cs` 106),
/// so it never reaches a normalize here.
pub const MIN_QUATERNION_LENGTH_SQ: f32 = 1e-8;

/// `NonFiniteGuard.Ok(Quaternion)` (`NonFiniteGuard.cs` 48-51): every component
/// finite and the length squared, summed left to right as the pin sums it, at or
/// over [`MIN_QUATERNION_LENGTH_SQ`]. The `APIDTarget` setter refuses a request
/// under it and keeps the one it had (`JoltPrim.AngularTarget.cs` 106), so a zero
/// or degenerate orientation never reaches a law and the default identity stands.
pub(crate) fn quaternion_admitted(value: [f32; 4]) -> bool {
    let norm =
        ((value[0] * value[0] + value[1] * value[1]) + value[2] * value[2]) + value[3] * value[3];
    value.iter().all(|component| component.is_finite()) && norm >= MIN_QUATERNION_LENGTH_SQ
}

/// The loss estimate's own floor: a command shorter than this squared length
/// is nothing (`BasicForcesStepProvider.cs` 477, 356).
const MIN_PREV_CMD: f32 = 1e-12;

/// `RotationVector`'s small-angle floor (`BasicForcesStepProvider.cs` 529).
const ROTATION_VECTOR_EPS: f32 = 1e-7;

/// `FromRotationVector`'s zero-angle floor (`BasicForcesStepProvider.cs` 537).
const FROM_ROTATION_VECTOR_EPS: f32 = 1e-9;

/// The state the collision steps carry from step to step, and Update to
/// Update (`BasicForcesStepProvider.cs` 118-132). The Update-rate path touches
/// it only between Updates.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct AngularSpringState {
    /// `ResetAngular`: start the rotation spring again from the body.
    pub reset_angular: bool,
    /// `_haveVirtual`: the spring's own rotation and speed exist.
    pub have_virtual: bool,
    /// `_angQ`: the spring's rotation.
    pub ang_q: [f32; 4],
    /// `_angW`: the spring's angular velocity.
    pub ang_w: [f32; 3],
    /// `_havePrev`: the last step's command and rotation are kept.
    pub have_prev: bool,
    /// `_prevQ`: the body's rotation at the last command.
    pub prev_q: [f32; 4],
    /// `_prevCmd`: the last command.
    pub prev_cmd: [f32; 3],
    /// `_prevScale`: the last command's `h * d.Mean`.
    pub prev_scale: f32,
    /// `_loss`: the share of the last command the engine took.
    pub loss: f32,
    // Halcyon's second-order coefficients for the current step length, kept so
    // the powers are worked out once (`BasicForcesStepProvider.cs` 132). The
    // pin's names cross the values they hold (`_rotKappa` keeps the damping,
    // `_rotC` the strength); this port names them for what they hold.
    /// The cached step length (`_rotH`).
    pub rot_h: f32,
    /// The cached clamped strength (`_rotC`).
    pub rot_strength: f32,
    /// The cached clamped damping (`_rotKappa`).
    pub rot_damping: f32,
    /// `_rotAlpha`.
    pub rot_alpha: f32,
    /// `_rotBeta`.
    pub rot_beta: f32,
}

impl AngularSpringState {
    /// Nothing carried: the spring has no virtual state and no loss estimate.
    #[must_use]
    pub fn new() -> Self {
        Self {
            reset_angular: false,
            have_virtual: false,
            ang_q: [0.0, 0.0, 0.0, 1.0],
            ang_w: [0.0; 3],
            have_prev: false,
            prev_q: [0.0, 0.0, 0.0, 1.0],
            prev_cmd: [0.0; 3],
            prev_scale: 0.0,
            loss: 0.0,
            rot_h: 0.0,
            rot_strength: 0.0,
            rot_damping: 0.0,
            rot_alpha: 0.0,
            rot_beta: 0.0,
        }
    }

    /// `ResetAngularState` (`BasicForcesStepProvider.cs` 175-181): the
    /// rotation half. The linear carries are the drive's, and the
    /// `AngularApproaching` reset there feeds the sleep rule this port does
    /// not carry.
    pub fn reset_state(&mut self) {
        self.have_virtual = false;
        self.have_prev = false;
        self.loss = 0.0;
    }
}

impl Default for AngularSpringState {
    fn default() -> Self {
        Self::new()
    }
}

/// `ClampRotLookAt` (`HalcyonBasicForces.cs` 261-266): `Math.Clamp` on each.
pub fn clamp_rot_look_at(strength: &mut f32, damping: &mut f32) {
    *strength = math_clamp_f(*strength, MIN_ROT_LOOK_STRENGTH, MAX_ROT_LOOK_STRENGTH);
    *damping = math_clamp_f(*damping, MIN_ROT_LOOK_DAMPING, MAX_ROT_LOOK_DAMPING);
}

/// `AngleBetween` (`JoltPrim.AngularTarget.cs` 250-255): the angle (rad)
/// between two rotations, the short way. The dot is the left-to-right sum the
/// pin's expression takes, and `MathF.Min`'s NaN and zero rules are the ones
/// [`dotnet_min_f`] carries.
#[must_use]
pub fn angle_between(a: [f32; 4], b: [f32; 4]) -> f32 {
    let dot = a[0] * b[0] + a[1] * b[1] + a[2] * b[2] + a[3] * b[3];
    2.0 * dotnet_min_f(1.0, dot.abs()).acos()
}

/// `RotationVector` (`BasicForcesStepProvider.cs` 523-532): axis x angle, the
/// short way round. A negative W flips the quaternion first, so the angle is
/// never past a half turn.
#[must_use]
pub fn rotation_vector(value: [f32; 4]) -> [f32; 3] {
    let mut q = value;
    if q[3] < 0.0 {
        q = [-q[0], -q[1], -q[2], -q[3]];
    }
    let v = [q[0], q[1], q[2]];
    let s = vec_len(v);
    if s < ROTATION_VECTOR_EPS {
        return vec_scale(v, 2.0);
    }
    vec_scale(v, 2.0 * s.atan2(q[3]) / s)
}

/// `FromRotationVector` (`BasicForcesStepProvider.cs` 534-540): a rotation
/// vector back to a quaternion.
#[must_use]
pub fn from_rotation_vector(value: [f32; 3]) -> [f32; 4] {
    let angle = vec_len(value);
    if angle < FROM_ROTATION_VECTOR_EPS {
        return [0.0, 0.0, 0.0, 1.0];
    }
    create_from_axis_angle(vec_div_scalar(value, angle), angle)
}

/// `Quaternion.CreateFromAxisAngle`: the axis as given (not normalised), the
/// vector part `axis * sin(angle / 2)` and the scalar `cos(angle / 2)`, both
/// from the double-precision sine and cosine cast back to single.
#[must_use]
pub fn create_from_axis_angle(axis: [f32; 3], angle: f32) -> [f32; 4] {
    let half = angle * 0.5;
    let s = (f64::from(half)).sin() as f32;
    let c = (f64::from(half)).cos() as f32;
    [axis[0] * s, axis[1] * s, axis[2] * s, c]
}

/// `Quaternion.Multiply`, in `System.Numerics`' term order: the scalar form's,
/// not OpenMetaverse's and not the DirectX table's.
#[must_use]
pub fn quat_multiply(a: [f32; 4], b: [f32; 4]) -> [f32; 4] {
    let x = ((a[3] * b[0] + a[0] * b[3]) + a[1] * b[2]) - a[2] * b[1];
    let y = ((a[3] * b[1] - a[0] * b[2]) + a[1] * b[3]) + a[2] * b[0];
    let z = ((a[3] * b[2] + a[0] * b[1]) - a[1] * b[0]) + a[2] * b[3];
    let w = ((a[3] * b[3] - a[0] * b[0]) - a[1] * b[1]) - a[2] * b[2];
    [x, y, z, w]
}

/// `Quaternion.Conjugate`: the vector part negated, W kept.
#[must_use]
pub fn quat_conjugate(q: [f32; 4]) -> [f32; 4] {
    [-q[0], -q[1], -q[2], q[3]]
}

/// `System.Numerics.Quaternion.Normalize` on .NET 10 x64: each component over
/// the square root of the dot product, summed in pairs as the vectorised
/// `Vector128.Dot` adds its lanes. A zero quaternion divides by zero and
/// answers NaN, as the pin does; the `MIN_QUATERNION_LENGTH_SQ` refusal ahead
/// of every stored target keeps that unreachable.
#[must_use]
pub fn quat_normalize(q: [f32; 4]) -> [f32; 4] {
    let dot = (q[0] * q[0] + q[1] * q[1]) + (q[2] * q[2] + q[3] * q[3]);
    let length = dot.sqrt();
    [q[0] / length, q[1] / length, q[2] / length, q[3] / length]
}

/// `Vector3.Length`: the square root of the left-to-right sum of squares.
#[must_use]
pub fn vec_len(value: [f32; 3]) -> f32 {
    let sum = (value[0] * value[0] + value[1] * value[1]) + value[2] * value[2];
    sum.sqrt()
}

/// `Vector3.LengthSquared`: the left-to-right sum of squares.
#[must_use]
pub fn vec_len_squared(value: [f32; 3]) -> f32 {
    (value[0] * value[0] + value[1] * value[1]) + value[2] * value[2]
}

/// `Vector3.Normalize`: each component over the length.
#[must_use]
pub fn vec_normalize(value: [f32; 3]) -> [f32; 3] {
    let length = vec_len(value);
    [value[0] / length, value[1] / length, value[2] / length]
}

/// `Vector3` divided by a number: component by component.
#[must_use]
pub fn vec_div_scalar(value: [f32; 3], divider: f32) -> [f32; 3] {
    [value[0] / divider, value[1] / divider, value[2] / divider]
}

/// `Vector3` multiplied by a number: component by component.
#[must_use]
pub fn vec_scale(value: [f32; 3], factor: f32) -> [f32; 3] {
    [value[0] * factor, value[1] * factor, value[2] * factor]
}

/// `Vector3` added: component by component.
#[must_use]
pub fn vec_add(left: [f32; 3], right: [f32; 3]) -> [f32; 3] {
    [left[0] + right[0], left[1] + right[1], left[2] + right[2]]
}

/// `Vector3` subtracted: component by component.
#[must_use]
pub fn vec_sub(left: [f32; 3], right: [f32; 3]) -> [f32; 3] {
    [left[0] - right[0], left[1] - right[1], left[2] - right[2]]
}

/// `Vector3.Dot`: the left-to-right sum of the products.
#[must_use]
pub fn vec_dot(left: [f32; 3], right: [f32; 3]) -> f32 {
    left[0] * right[0] + left[1] * right[1] + left[2] * right[2]
}

/// The plan's rotation half, as `BasicForcesStepProvider` holds it (104-107):
/// the goal in the body frame, the request's strength and damping, and the
/// body's angular damping and speed cap the step reads.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct AngularPlan {
    /// `Goal`: the target orientation in the body frame. A box carries no axis
    /// correction, so `BodyOrientationOf` (`JoltPrim.cs` 236-237) is the
    /// identity here and the goal is the stored, normalised request.
    pub goal: [f32; 4],
    /// `Strength`.
    pub strength: f32,
    /// `Damping`.
    pub damping: f32,
    /// `AngularDamping` (`JoltPrim.PrimAngularDamping`), per second.
    pub angular_damping: f32,
    /// `MaxAngularSpeed` (`[Jolt] BodyMaxAngularSpeed`), rad/s.
    pub max_angular_speed: f32,
}

/// `StepAngularSpring` (`BasicForcesStepProvider.cs` 444-505): the Second
/// Life critically damped spring over one collision step. `rotation` and
/// `angular` are the body's pose at the step's start; the answer is the
/// angular velocity the step sets.
///
/// The engine's damping over one step is `DampingFor` (551-557), the same
/// `1 - c h` the linear springs use, and `MoveOver` (`VehicleSpring.cs`
/// 69-81) is the spring's own step, the one the move target already runs.
pub fn step_angular_spring(
    state: &mut AngularSpringState,
    rotation: [f32; 4],
    angular: [f32; 3],
    plan: &AngularPlan,
    step: f32,
) -> [f32; 3] {
    let q = quat_normalize(rotation);
    let w = angular;
    // `MathF.Max(Strength, Math.Clamp(Damping, 0f, MaxLookAtDamping))` (448).
    let timescale = dotnet_max_f(
        plan.strength,
        math_clamp_f(plan.damping, 0.0, MAX_LOOK_AT_DAMPING),
    );

    // The spring starts again from the body when asked, when it has no virtual
    // state, or when something else turned the body past ResyncAngle (450-458).
    if state.reset_angular || !state.have_virtual || angle_between(state.ang_q, q) > RESYNC_ANGLE {
        state.ang_q = q;
        state.ang_w = w;
        state.have_virtual = true;
        state.have_prev = false;
        state.loss = 0.0;
        state.reset_angular = false;
    }

    // The spring over this step, on the rotation vector from the target to the
    // spring's rotation (461). `Free` is the identity here: the plan carries
    // no locks (Q125 left the spring's read; `docs/found/Q125.md`).
    let error = quat_multiply(state.ang_q, quat_conjugate(plan.goal));
    let r = rotation_vector(quat_normalize(error));
    let v0 = state.ang_w;
    let (mx, cx) = crate::target_body::move_over(
        f64::from(r[0]),
        f64::from(v0[0]),
        f64::from(timescale),
        f64::from(step),
    );
    let (my, cy) = crate::target_body::move_over(
        f64::from(r[1]),
        f64::from(v0[1]),
        f64::from(timescale),
        f64::from(step),
    );
    let (mz, cz) = crate::target_body::move_over(
        f64::from(r[2]),
        f64::from(v0[2]),
        f64::from(timescale),
        f64::from(step),
    );
    // The error's mean rate over the step, and the spring's own end state.
    let move_rate = [mx as f32, my as f32, mz as f32];
    let spring_end = [(mx + cx) as f32, (my + cy) as f32, (mz + cz) as f32];
    let delta = from_rotation_vector(vec_scale(move_rate, step));
    let next = quat_normalize(quat_multiply(delta, state.ang_q));

    // The angular velocity that takes the body from where it is to the spring's
    // rotation at the end of the step, through the engine's angular damping
    // (472-474).
    let from_body = quat_normalize(quat_multiply(next, quat_conjugate(q)));
    let turn = rotation_vector(from_body);
    let scale = step * crate::target_body::damping_q(plan.angular_damping, step);

    // What the last command gave: the turn it was meant to make and the turn
    // the body made (477-485).
    if state.have_prev && vec_len_squared(state.prev_cmd) > MIN_PREV_CMD {
        let missing = missing_turn(state, q);
        state.loss = if missing > 0.0 {
            missing
        } else {
            state.loss * 0.5
        };
    } else {
        state.loss *= 0.5;
    }

    let mut cmd = vec_div_scalar(turn, scale);
    let turn_len = vec_len(turn);
    if turn_len > MIN_LOSS_TURN && state.loss > 0.0 {
        cmd = vec_add(cmd, vec_scale(turn, state.loss / turn_len));
    }
    let len = vec_len(cmd);
    if len > plan.max_angular_speed {
        cmd = vec_scale(cmd, plan.max_angular_speed / len);
        // The body cannot keep up: the spring starts again from it (495).
        state.have_virtual = false;
    }
    state.ang_q = next;
    state.ang_w = spring_end;
    state.have_prev = true;
    state.prev_q = q;
    state.prev_cmd = cmd;
    state.prev_scale = scale;
    cmd
}

/// `StepRotLookHalcyon` (`BasicForcesStepProvider.cs` 321-380): the InWorldz
/// rotation look-at over one collision step. The answer is `None` when the
/// command equals the body's spin, which the pin leaves unwritten (378-379).
pub fn step_rot_look_halcyon(
    state: &mut AngularSpringState,
    rotation: [f32; 4],
    angular: [f32; 3],
    plan: &AngularPlan,
    step: f32,
) -> Option<[f32; 3]> {
    let q = quat_normalize(rotation);
    let w = angular;
    // DoRotLookTarget: the body's rotation and the goal are in the body's
    // frame, so the spring turns the body to the goal however the prim's shape
    // is axis-corrected (319-325).
    let from_target = quat_multiply(plan.goal, quat_conjugate(q));
    let turn = rotation_vector(quat_normalize(from_target));
    let mut strength = plan.strength;
    let mut damping = plan.damping;
    clamp_rot_look_at(&mut strength, &mut damping);
    // The coefficients are worked out once per step length, strength and
    // damping (328-332); the pin's cache names cross the values they hold.
    if step != state.rot_h || strength != state.rot_strength || damping != state.rot_damping {
        let (alpha, beta) = second_order(
            ROT_LOOK_AT_SCALE / damping,
            ROT_LOOK_AT_SCALE * strength,
            step,
        );
        state.rot_alpha = alpha;
        state.rot_beta = beta;
        state.rot_h = step;
        state.rot_strength = strength;
        state.rot_damping = damping;
    }
    if state.reset_angular {
        state.have_prev = false;
        state.loss = 0.0;
        state.reset_angular = false;
    }
    let scale = step * crate::target_body::damping_q(plan.angular_damping, step);
    let mut next;
    if vec_len(turn) <= AT_ROT_TOLERANCE {
        // Within a degree of the target the angular velocity is zero
        // (342-347, `HalcyonBasicForces.RotLook` 278-279).
        next = [0.0; 3];
        state.have_prev = false;
        state.loss = 0.0;
    } else {
        next = vec_sub(
            vec_scale(w, state.rot_beta),
            vec_scale(turn, state.rot_alpha),
        );
        // Contact friction takes up to a fixed amount of velocity in each step
        // whatever the look-at gives, so as the law's command shrinks near the
        // target a body lying on the ground stops short of it with nothing
        // left to move it. Once the body has all but stopped it is asked for
        // what the engine took from the last command; while it is turning, and
        // in the air, nothing is added and the law is Halcyon's as it stands
        // (351-367).
        if vec_len(w) <= STALLED_ANGULAR_SPEED
            && state.have_prev
            && vec_len_squared(state.prev_cmd) > MIN_PREV_CMD
        {
            let missing = missing_turn(state, q);
            state.loss = if missing > 0.0 {
                missing
            } else {
                state.loss * 0.5
            };
        } else {
            state.loss *= 0.5;
        }
        let turn_len = vec_len(turn);
        if turn_len > MIN_LOSS_TURN && state.loss > 0.0 {
            next = vec_add(next, vec_scale(turn, state.loss / turn_len));
        }
        state.have_prev = true;
        state.prev_q = q;
        state.prev_cmd = next;
        state.prev_scale = scale;
    }
    // `Free(next, q) + LockedPart(w, q)` (373): `next` and zero — the plan
    // carries no locks here, so `Free` is the identity and `LockedPart` the
    // zero (Q125; `docs/found/Q125.md`). The pin's loss state stores
    // `Free(next, q)` as `_prevCmd` (367); the line above stores `next`, the
    // same value without locks.
    let max = plan.max_angular_speed;
    let len = vec_len(next);
    if len > max {
        next = vec_scale(next, max / len);
    }
    if next != w { Some(next) } else { None }
}

/// The loss estimate shared by the two laws (356-364, 477-485): the share of
/// the last command's turn the body did not make. `q` is the body's rotation
/// at this step's start and `_prevQ` the one at the last command.
fn missing_turn(state: &AngularSpringState, q: [f32; 4]) -> f32 {
    let u = vec_normalize(state.prev_cmd);
    let made_from = quat_multiply(q, quat_conjugate(state.prev_q));
    let made = rotation_vector(quat_normalize(made_from));
    (vec_len(state.prev_cmd) * state.prev_scale - vec_dot(made, u)) / state.prev_scale
}

#[cfg(test)]
mod tests {
    use super::*;

    fn bits(value: f32) -> u32 {
        value.to_bits()
    }

    fn quad(value: [f32; 4]) -> [u32; 4] {
        value.map(bits)
    }

    fn triple(value: [f32; 3]) -> [u32; 3] {
        value.map(bits)
    }

    /// A turn about Z in degrees, built the way the pin's own test builds one
    /// (`AngularTargetTests.cs` 41-42: `degrees * MathF.PI / 180f`).
    fn turn_z(degrees: f32) -> [f32; 4] {
        create_from_axis_angle([0.0, 0.0, 1.0], degrees * std::f32::consts::PI / 180.0)
    }

    /// The probe the port was written against (.NET 10.0.15, linux-x64): each
    /// form answers the pinned runtime's own bits for these inputs, including
    /// the inputs that tell the competing forms apart (a non-unit axis, a
    /// pairwise against a left-to-right dot, `Multiply` against the operator's
    /// commuted product).
    #[test]
    fn the_numerics_forms_keep_the_pins_bits() {
        // Quaternion.Normalize((0.1, -0.2, 0.3, 0.9)): 3DD21ED1 BE521ED1
        // 3E9D971D 3F6C62AA.
        assert_eq!(
            quad(quat_normalize([0.1, -0.2, 0.3, 0.9])),
            [0x3DD21ED1, 0xBE521ED1, 0x3E9D971D, 0x3F6C62AA]
        );
        // Quaternion.Normalize((-0.11, 0.23, -0.37, 0.41)): BE392DD4 EC198A4
        // BF1BB7FE 3F2C8D9D.
        assert_eq!(
            quad(quat_normalize([-0.11, 0.23, -0.37, 0.41])),
            [0xBE392DD4, 0x3EC198A4, 0xBF1BB7FE, 0x3F2C8D9D]
        );
        // Quaternion.Multiply((0.1, 0.2, -0.3, 0.9), normalize(-0.4, 0.5,
        // 0.6, -0.7)): BE11F5D2 3EA8C43D 3F48B206 BEE89FCA; the commuted
        // product differs (BF1FA4E0 ...), so the order is carried.
        let a = [0.1f32, 0.2, -0.3, 0.9];
        let b = quat_normalize([-0.4, 0.5, 0.6, -0.7]);
        assert_eq!(
            quad(quat_multiply(a, b)),
            [0xBE11F5D2, 0x3EA8C43D, 0x3F48B206, 0xBEE89FCA]
        );
        assert_eq!(
            quad(quat_multiply(b, a)),
            [0xBF1FA4E0, 0x3E64101A, 0x3F0D6626, 0xBEE89FCA]
        );
        // Quaternion.Multiply((0.123, -0.456, 0.789, -1.2), (0.321, 0.654,
        // -0.987, 0.147)): BEDDB920 BEF44E93 3FC37B53 3F5C7000, and the
        // operator gives the same product.
        assert_eq!(
            quad(quat_multiply(
                [0.123, -0.456, 0.789, -1.2],
                [0.321, 0.654, -0.987, 0.147]
            )),
            [0xBEDDB920, 0xBEF44E93, 0x3FC37B53, 0x3F5C7000]
        );
        // CreateFromAxisAngle with an axis as given, not normalised:
        // (0.3, -0.7, 2.2) at 1.1 answers 3E2091CD BEBB54C4 3F933051 3F5A3F0C;
        // the normalised axis would answer 3D89F0E7 BE20EE63 3EFCE452.
        assert_eq!(
            quad(create_from_axis_angle([0.3, -0.7, 2.2], 1.1)),
            [0x3E2091CD, 0xBEBB54C4, 0x3F933051, 0x3F5A3F0C]
        );
        // CreateFromAxisAngle((1, 1, 0), 0.5): 3E7D5777 3E7D5777 00000000
        // 3F780AA5.
        assert_eq!(
            quad(create_from_axis_angle([1.0, 1.0, 0.0], 0.5)),
            [0x3E7D5777, 0x3E7D5777, 0x00000000, 0x3F780AA5]
        );
        // Vector3.Length((0.123, -0.456, 0.789)): 3F6B681F; the divide is
        // component by component: (1.5, 2.5, 3.5) / 0.7 answers 40092492
        // 40649249 40A00000.
        assert_eq!(bits(vec_len([0.123, -0.456, 0.789])), 0x3F6B681F);
        assert_eq!(
            triple(vec_div_scalar([1.5, 2.5, 3.5], 0.7)),
            [0x40092492, 0x40649249, 0x40A00000]
        );
        // The four-term dot is left to right: (0.11, -0.22, 0.33, 0.44) over
        // (-0.11, 0.23, -0.37, 0.41) answers BB902DE0, where the pairing would
        // answer BB902DF0.
        assert_eq!(
            bits(
                [0.11f32, -0.22, 0.33, 0.44]
                    .iter()
                    .zip([-0.11f32, 0.23, -0.37, 0.41])
                    .fold(0.0, |sum, (x, y)| sum + x * y)
            ),
            0xBB902DE0
        );
        // MathF's trigonometry, whose bits f32's reproduce on linux-x64:
        // atan2(0.3, 0.9) 3EA4BC7E, atan2(1e-8, 1) 322BCC77, acos(0.99999994)
        // 39B504F3, and the AngleBetween of the two 45 degree Z turns below.
        assert_eq!(bits((0.3f32).atan2(0.9)), 0x3EA4BC7E);
        assert_eq!(bits((1e-8f32).atan2(1.0)), 0x322BCC77);
        assert_eq!(bits((0.99999994f32).acos()), 0x39B504F3);
        // The two Z turns the pin's own test builds (AngularTargetTests.cs 41-42):
        // 45 degrees is (0, 0, 3EC3EF16, 3F6C835E) and 90 is
        // (0, 0, 3F3504F3, 3F3504F3), the axis taken as given.
        let z45 = turn_z(45.0);
        let z90 = turn_z(90.0);
        assert_eq!(quad(z45), [0x00000000, 0x00000000, 0x3EC3EF16, 0x3F6C835E]);
        assert_eq!(quad(z90), [0x00000000, 0x00000000, 0x3F3504F3, 0x3F3504F3]);
        // The setter stores the normalised request
        // (`JoltPrim.AngularTarget.cs` 109), and the normalisation moves the
        // quarter turn's last bit: `CreateFromAxisAngle` leaves its length squared
        // at 3F7FFFFF, so what the laws act on is 3F3504F4 3F3504F4. An eighth
        // turn is already unit and normalises to itself.
        assert_eq!(
            quad(quat_normalize(z90)),
            [0x00000000, 0x00000000, 0x3F3504F4, 0x3F3504F4]
        );
        assert_eq!(quad(quat_normalize(z45)), quad(z45));
        // AngleBetween of the two is the 45 degrees between them: 3F490FDD.
        assert_eq!(bits(angle_between(z45, z90)), 0x3F490FDD);
        // A quaternion and its negative are the same rotation, so the angle
        // between them is the short way round, zero.
        assert_eq!(
            bits(angle_between(z45, [-z45[0], -z45[1], -z45[2], -z45[3]])),
            0.0f32.to_bits()
        );
        // The rotation vector of a quarter turn is +pi/2 about Z, 3FC90FDB, and of
        // an eighth turn 3F490FDC; FromRotationVector takes each back.
        assert_eq!(
            triple(rotation_vector(z90)),
            [0x00000000, 0x00000000, 0x3FC90FDB]
        );
        assert_eq!(
            triple(rotation_vector(z45)),
            [0x00000000, 0x00000000, 0x3F490FDC]
        );
        assert_eq!(quad(from_rotation_vector(rotation_vector(z90))), quad(z90));
        assert_eq!(quad(from_rotation_vector(rotation_vector(z45))), quad(z45));
    }

    fn halcyon_plan(goal: [f32; 4]) -> AngularPlan {
        AngularPlan {
            goal,
            strength: 0.3,
            damping: 0.3,
            angular_damping: 0.05,
            max_angular_speed: 47.12389,
        }
    }

    /// The Halcyon law's two branches at the pin's step. Inside `AtRotTolerance`
    /// the law sets zero, and zero is the spin a body at rest already has, so the
    /// pin leaves it unwritten and the answer is `None` (342-347, 378-379). Outside
    /// it the law writes a spin, and it is the way to the goal: `turn` is the
    /// rotation vector from the body to the goal and `alpha` is negative
    /// (`HalcyonBasicForces.SecondOrder` returns `(trace - 1 - beta) / h`, which is
    /// `-kappa h` in the small-step limit), so `-turn * alpha` points at the goal.
    ///
    /// Halcyon's tolerance is a degree (`HalcyonBasicForces.cs` 92) and the Second
    /// Life hold is 0.0035 rad, so a wrong constant in either law fails here. The
    /// recorded numbers are the fixture's to give; this test is the branch, not the
    /// answer.
    #[test]
    fn the_halcyon_law_stops_inside_its_tolerance() {
        let step = crate::targets::STEP_SECONDS;
        let mut state = AngularSpringState::new();
        // A quarter of a degree from the goal: half a degree of turn left, under
        // the degree the law holds to.
        let pose = turn_z(0.25);
        let quiet = halcyon_plan(turn_z(0.75));
        assert_eq!(
            step_rot_look_halcyon(&mut state, pose, [0.0; 3], &quiet, step),
            None,
            "inside AtRotTolerance at rest the pin writes nothing"
        );
        // Two degrees of turn left, at rest: the law writes, toward the goal.
        let near = turn_z(0.75);
        let wide = halcyon_plan(turn_z(2.0));
        let got = step_rot_look_halcyon(&mut state, near, [0.0; 3], &wide, step)
            .expect("outside the tolerance the law writes");
        assert!(got[2] > 0.0, "the spin turns the body toward the goal");
        assert!(
            vec_len(got) < 1.0,
            "two degrees of turn left is a gentle spin"
        );
    }

    /// `ClampRotLookAt` (`HalcyonBasicForces.cs` 261-266, the bounds at 94-95)
    /// at the values the recording's `halcyon-clamp` phase drives the law with:
    /// 2.0 and 0.01 are outside both bounds, so the law runs at the clamped 1.0
    /// and 0.1, and a request inside the bounds is kept as `Math.Clamp` keeps
    /// it. The expected values are the pin's literals, not the constants, so a
    /// bound changed in the port turns this red as well as the replay. The
    /// recording holds what the clamped law did to the body; this holds the
    /// clamp itself.
    #[test]
    fn the_clamp_holds_the_laws_request_to_its_bounds() {
        let mut strength = 2.0f32;
        let mut damping = 0.01f32;
        clamp_rot_look_at(&mut strength, &mut damping);
        assert_eq!(
            (strength, damping),
            (1.0, 0.1),
            "the out-of-range request was not held to the bounds"
        );
        let mut strength = 0.3f32;
        let mut damping = 0.3f32;
        clamp_rot_look_at(&mut strength, &mut damping);
        assert_eq!((strength, damping), (0.3, 0.3), "an in-range request moved");
        let mut strength = 1.5f32;
        let mut damping = 250.0f32;
        clamp_rot_look_at(&mut strength, &mut damping);
        assert_eq!(
            (strength, damping),
            (1.0, 100.0),
            "an over-bound was not cut"
        );
        let mut strength = 0.05f32;
        let mut damping = 0.001f32;
        clamp_rot_look_at(&mut strength, &mut damping);
        assert_eq!(
            (strength, damping),
            (0.1, 0.1),
            "an under-bound was not raised"
        );
    }

    /// The Second Life spring's cap. A 90 degree turn at strength 0.2 asks for
    /// about a third of a radian per second, so a cap under that bites: the command
    /// comes back at the cap and the spring's virtual state is dropped, so the next
    /// step starts again from the body (`BasicForcesStepProvider.cs` 493-496).
    #[test]
    fn the_spring_caps_at_the_speed_and_starts_again() {
        let step = crate::targets::STEP_SECONDS;
        let mut state = AngularSpringState::new();
        let mut plan = AngularPlan {
            goal: turn_z(90.0),
            strength: 0.2,
            damping: 0.2,
            angular_damping: 0.05,
            max_angular_speed: 47.12389,
        };
        let pose = [0.0f32, 0.0, 0.0, 1.0];
        let wide = step_angular_spring(&mut state, pose, [0.0; 3], &plan, step);
        assert!(wide[2] > 0.0, "the spring turns the body toward the goal");
        assert!(
            vec_len(wide) > 0.01,
            "the command is above the cap used below"
        );
        assert!(
            state.have_virtual,
            "the spring keeps its virtual state under the cap"
        );
        plan.max_angular_speed = 0.01;
        let capped = step_angular_spring(&mut state, pose, [0.0; 3], &plan, step);
        assert!(
            (vec_len(capped) - 0.01).abs() < 1.0e-6,
            "the command comes back at the cap: {}",
            vec_len(capped)
        );
        assert!(
            !state.have_virtual,
            "the body cannot keep up: the spring starts again"
        );
    }

    /// A body more than `ResyncAngle` from the spring's own rotation was moved by
    /// something else, and the spring starts again from it (450-458): its virtual
    /// rotation and angular velocity become the body's, its previous command and
    /// the loss are dropped, and a body already at the goal is asked for nothing.
    /// The recording does not show it — its spring tracks the body closely — so
    /// the branch is pinned here.
    #[test]
    fn the_spring_starts_again_from_a_body_it_strayed_from() {
        let step = crate::targets::STEP_SECONDS;
        let mut state = AngularSpringState::new();
        let plan = AngularPlan {
            goal: turn_z(90.0),
            strength: 0.2,
            damping: 0.2,
            angular_damping: 0.05,
            max_angular_speed: 47.12389,
        };
        let rest = [0.0f32, 0.0, 0.0, 1.0];
        let _ = step_angular_spring(&mut state, rest, [0.0; 3], &plan, step);
        assert!(state.have_virtual, "the spring holds its virtual state");
        // Something else then turns the body to the goal, which is well past
        // `ResyncAngle` from where the spring thought it was.
        let cmd = step_angular_spring(&mut state, turn_z(90.0), [0.0; 3], &plan, step);
        assert!(
            vec_len(cmd) < 0.01,
            "the spring restarted from the body and asked it for almost nothing: {}",
            vec_len(cmd)
        );
    }
}
