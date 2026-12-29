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
//   Source/OpenSim.Region.PhysicsModules.Jolt/JoltPrim.Targets.cs
//   Source/OpenSim.Region.PhysicsModules.Jolt/BasicForcesStepProvider.cs
//   Source/OpenSim.Region.PhysicsModules.Jolt/JoltScene.cs (TerrainHeightAt 197-209)
//   Source/OpenSim.Region.PhysicsModules.Jolt.Vehicles/VehicleSpring.cs
//   KanikaBreed/OpenSim-Tranquillity @ 41f18f983bb2bfc82e033fed410d361ba57d5aa4.
// This port remains available under MPL-2.0 and forms part of Ferroan's
// MIT-licensed work. The Halcyon laws remain BSD-3-Clause.
// Ferroan changes: Copyright (c) 2026 Ferroan contributors.
// SPDX-License-Identifier: MPL-2.0

//! One physical body's move, hover and ground repel for a heartbeat.
//!
//! `JoltPrim.StepTargets` (`JoltPrim.Targets.cs` 182–206), with the linear half
//! `PrepareLinearTargets` (210–322), decides whether a controller acts and
//! restores gravity when it lets go (`LetGo` 384–407).
//! `BasicForcesStepProvider.StepHalcyon` (247–317), `StepMoveToSpring`
//! (384–415) and `StepHoverSpring` (417–441) then run once per collision
//! slice. An InWorldz grab damps spin (`BasicForcesStepProvider.cs` 255–260,
//! `HalcyonBasicForces.GrabAngularKept` 68). The Second Life spring is
//! `VehicleSpring.MoveOver` (`VehicleSpring.cs` 69–81). A flat span keeps one
//! ground height. A region span holds the padded heightfield from `SetTerrain`.
//! The spring samples it at the current and projected positions with
//! `TerrainHeightAt`. Script acceleration on
//! this row is zero, so the hover divides `(rise + move)` by the damping.
//! A rejected map leaves the current controller in place. This is not vehicle hover.

use crate::targets::{self, HoverMeasure, STEP_SECONDS};
use crate::terrain::GroundSpan;

/// A move or hover request, applied before the heartbeat that should see it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum TargetCommand {
    /// `PIDTarget`, `PIDTau` and `PIDActive`.
    Move {
        /// World target, metres.
        target: [f32; 3],
        /// Seconds. InWorldz ignores a tau at or under two Halcyon steps.
        tau: f32,
    },
    /// `PIDActive` false. Hover is left as it was.
    CancelMove,
    /// Ground hover or ground repel. The height is metres above the measured surface.
    Hover {
        /// Metres above the surface, or the repel ceiling.
        height: f32,
        /// Seconds.
        tau: f32,
        /// Ground repel. InWorldz only.
        repel: bool,
        /// Water level for a water hover. Absent keeps the armed surface.
        water: Option<f32>,
    },
    /// The move is a drag, so InWorldz hover does not act.
    Grab,
    /// The drag ended. Hover can act again.
    Release,
    /// `PIDHoverActive` false. The move is left as it was.
    CancelHover,
    /// `[Jolt] BasicForcesBehaviour = SecondLife`.
    SecondLife,
    /// `[Jolt] BasicForcesBehaviour = InWorldz`.
    InWorldz,
    /// An InWorldz drag that starts from a script-set spin.
    SpinGrab {
        /// Angular velocity, radians per second, written before the heartbeat.
        angular: [f32; 3],
    },
    /// `APIDTarget` (`JoltPrim.AngularTarget.cs` 102–112): the orientation the
    /// rotation look-at turns to, normalised as the setter stores it. A quaternion
    /// that is not finite, or whose squared length is under the minimum, is
    /// refused and stores nothing.
    RotTarget {
        /// World orientation, x y z w.
        rotation: [f32; 4],
    },
    /// `APIDStrength` (113–122), the seconds the Second Life spring takes.
    RotStrength {
        /// Strength. Under the 0.0445 minimum the Second Life law acts nothing and
        /// keeps the request; InWorldz holds it to 0.1..1.
        strength: f32,
    },
    /// `APIDDamping` (123–132).
    RotDamping {
        /// Damping. InWorldz holds it to 0.1..100.
        damping: f32,
    },
    /// `APIDActive` (133–141). True adds the prim to the scene's target list;
    /// false ends the spin the target set, unless a script wrote one since.
    RotActive {
        /// On or off.
        active: bool,
    },
}

/// Numbers the step reads. A flat span does not sample terrain.
#[derive(Clone, Debug, PartialEq)]
pub struct TargetSettings {
    /// Supplied ground, metres. A flat span uses this everywhere.
    pub ground: f32,
    /// Which surface the hover spring samples. Flat is the stored ground.
    pub span: GroundSpan,
    /// Water level, metres. Ground hover does not read it.
    pub water: f32,
    /// `(1 - buoyancy) * gravityModifier`, already clamped.
    pub script_gravity: f32,
    /// `[Jolt] BodyMaxLinearSpeed`.
    pub max_linear_speed: f32,
    /// The body's linear damping, per second.
    pub linear_damping: f32,
    /// `[Jolt] PrimAngularDamping`, per second. The rotation laws take the body's
    /// spin through this over each slice (`JoltPrim.Targets.cs` 190–196).
    pub angular_damping: f32,
    /// `[Jolt] BodyMaxAngularSpeed`. Both laws cap the command at it.
    pub max_angular_speed: f32,
    /// What the hover measures.
    pub measure: HoverMeasure,
    /// Volume detect may hover below the ground. A solid prim may not.
    pub volume_detect: bool,
}

/// Pose at the start of a heartbeat or a collision slice.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct TargetPose {
    /// World position, metres.
    pub position: [f32; 3],
    /// Linear velocity, metres per second.
    pub velocity: [f32; 3],
    /// Angular velocity, radians per second.
    pub angular: [f32; 3],
    /// World orientation, x y z w. The rotation laws read it as the body's
    /// rotation, which for a box is the orientation the axis correction gives
    /// (`JoltPrim.cs` 236–237); a box carries the identity correction.
    pub rotation: [f32; 4],
    /// The backend reports the body active.
    pub awake: bool,
}

/// Writes applied before the next solver slice.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct TargetWrite {
    /// Replace linear velocity when the controller changed it.
    pub velocity: Option<[f32; 3]>,
    /// Replace angular velocity when a grab damped it.
    pub angular: Option<[f32; 3]>,
    /// Replace the gravity factor.
    pub gravity: Option<f32>,
    /// Wake a body the controller is taking hold of, or has just released.
    pub wake: bool,
}

/// What the provider still has set after `StepTargets`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TargetFlags {
    /// The move acted.
    pub move_on: bool,
    /// The hover acted.
    pub hover: bool,
    /// The rotation look-at acted. `angular-target.txt` writes this flag as
    /// `rot_acting`, because every sample's `angular` line is the body's spin.
    pub angular: bool,
    /// The move was a drag.
    pub grab: bool,
    /// InWorldz laws, rather than the Second Life spring.
    pub inworldz: bool,
}

/// The Update-rate plan and the carry the slices keep.
#[derive(Clone, Debug)]
pub struct TargetDrive {
    inworldz: bool,
    /// `JoltScene._targeted` (`JoltScene.cs` 2604–2636). `StepTargets` runs
    /// only while this is set, and that is the only write of the plan flag.
    targeted: bool,
    /// `BasicForcesStepProvider.InWorldz`, copied from the mode when
    /// `StepTargets` runs (`JoltPrim.Targets.cs` 187), not when it is skipped.
    reported_inworldz: bool,
    move_on: bool,
    hover_on: bool,
    grab: bool,
    repel: bool,
    move_target: [f32; 3],
    move_tau: f32,
    hover_height: f32,
    hover_tau: f32,
    settings: TargetSettings,
    changed: bool,
    held: bool,
    last_was_move: bool,
    move_carry: [f32; 3],
    hover_carry: f32,
    applied: Option<f32>,
    armed: bool,
    plan_move: bool,
    plan_hover: bool,
    plan_grab: bool,
    plan_tau: f32,
    plan_hover_tau: f32,
    plan_repel: bool,
    /// `_apidTarget` (`JoltPrim.AngularTarget.cs` 92), normalised as the setter
    /// stores it. The identity is the pin's default, so a prim that was never
    /// handed a target turns to no particular orientation and is refused anyway
    /// until one is.
    apid_target: [f32; 4],
    /// `_apidStrength` (93).
    apid_strength: f32,
    /// `_apidDamping` (94).
    apid_damping: f32,
    /// `_apidActive` (95).
    apid_active: bool,
    /// `_apidChanged` (96): a request arrived since the last step. Separate from
    /// the linear `changed`, which the move and hover requests set.
    apid_changed: bool,
    /// `_apidSpunByScript` (97): a spin was written since the step read it.
    spun: bool,
    /// `_angActing` (100): the controller set the body's spin in the last step.
    ang_acting: bool,
    /// The two laws' carry, shared across a mode switch as the pin's is.
    ang: crate::angular_spring::AngularSpringState,
    plan_angular: bool,
    plan_goal: [f32; 4],
    plan_strength: f32,
    plan_damping: f32,
}

/// Reports one refused script request or setting as `physics.prim-finite`
/// (`docs/LIMITS.md`): `measured` is the number of floats the request carried
/// and `failed` the number that broke the pin's rule. The request is refused
/// either way and the controller keeps what it held, as the pin's does, so the
/// report changes no outcome.
pub(crate) fn report_refused(measured: usize, failed: usize) {
    crate::native::report_prim_finite(measured as u64, failed as u64, crate::native::ROUTE_SCRIPT);
}

impl TargetDrive {
    /// InWorldz, nothing requested, gravity not yet written.
    #[must_use]
    pub fn new(settings: TargetSettings) -> Self {
        Self {
            inworldz: true,
            targeted: false,
            reported_inworldz: true,
            move_on: false,
            hover_on: false,
            grab: false,
            repel: false,
            move_target: [0.0; 3],
            move_tau: 0.0,
            hover_height: 0.0,
            hover_tau: 0.0,
            settings,
            changed: false,
            held: false,
            last_was_move: false,
            move_carry: [0.0; 3],
            hover_carry: 0.0,
            applied: None,
            armed: false,
            plan_move: false,
            plan_hover: false,
            plan_grab: false,
            plan_tau: 0.0,
            plan_hover_tau: 0.0,
            plan_repel: false,
            apid_target: [0.0, 0.0, 0.0, 1.0],
            apid_strength: 0.0,
            apid_damping: 0.0,
            apid_active: false,
            apid_changed: false,
            spun: false,
            ang_acting: false,
            ang: crate::angular_spring::AngularSpringState::new(),
            plan_angular: false,
            plan_goal: [0.0, 0.0, 0.0, 1.0],
            plan_strength: 0.0,
            plan_damping: 0.0,
        }
    }

    /// Store one script request. A non-finite number is refused and stored
    /// nothing, and so is a rotation whose length squared is under the minimum:
    /// the pin's setters refuse both and keep the request they had
    /// (`JoltPrim.AngularTarget.cs` 106, 117, 127). Every refusal of a
    /// non-finite number reports `physics.prim-finite` on the script route, as
    /// the pin's `NonFiniteGuard.Rejected` logs it (`NonFiniteGuard.cs` 68-72).
    pub fn apply(&mut self, command: TargetCommand) -> bool {
        match command {
            TargetCommand::Move { target, tau } => {
                let failed =
                    crate::native::unusable_floats(&target, false) + usize::from(!tau.is_finite());
                if failed > 0 {
                    report_refused(4, failed);
                    return false;
                }
                self.move_target = target;
                self.move_tau = tau;
                self.move_on = true;
            }
            TargetCommand::CancelMove => self.move_on = false,
            TargetCommand::Hover {
                height,
                tau,
                repel,
                water,
            } => {
                let failed = usize::from(!height.is_finite())
                    + usize::from(!tau.is_finite())
                    + usize::from(water.is_some_and(|level| !level.is_finite()));
                if failed > 0 {
                    // The water level is one float only when the request carries one.
                    report_refused(2 + usize::from(water.is_some()), failed);
                    return false;
                }
                self.hover_height = height;
                self.hover_tau = tau;
                self.repel = repel;
                self.hover_on = true;
                if let Some(level) = water {
                    self.settings.measure = HoverMeasure::Water;
                    self.settings.water = level;
                }
            }
            TargetCommand::Grab => {
                self.move_on = true;
                self.grab = true;
            }
            TargetCommand::Release => self.grab = false,
            TargetCommand::CancelHover => self.hover_on = false,
            TargetCommand::SecondLife => self.inworldz = false,
            TargetCommand::InWorldz => self.inworldz = true,
            TargetCommand::SpinGrab { angular } => {
                let failed = crate::native::unusable_floats(&angular, false);
                if failed > 0 {
                    report_refused(3, failed);
                    return false;
                }
                self.move_on = true;
                self.grab = true;
            }
            TargetCommand::RotTarget { rotation } => {
                let failed = crate::native::unusable_floats(&rotation, false);
                if failed > 0 {
                    report_refused(4, failed);
                    return false;
                }
                if !crate::angular_spring::quaternion_admitted(rotation) {
                    // A finite quaternion under `MinQuaternionLengthSq` is a
                    // degenerate rotation rather than a non-finite input, and
                    // `physics.prim-finite` does not claim it: the refusal is
                    // silent here as `edit_pose`'s rotation refusal is.
                    return false;
                }
                // The setter normalises what it stores
                // (`JoltPrim.AngularTarget.cs` 109), and a quarter turn's last bit
                // moves under that normalisation.
                self.apid_target = crate::angular_spring::quat_normalize(rotation);
                self.apid_changed = true;
            }
            TargetCommand::RotStrength { strength } => {
                if !strength.is_finite() {
                    report_refused(1, 1);
                    return false;
                }
                self.apid_strength = strength;
                self.apid_changed = true;
            }
            TargetCommand::RotDamping { damping } => {
                if !damping.is_finite() {
                    report_refused(1, 1);
                    return false;
                }
                self.apid_damping = damping;
                self.apid_changed = true;
            }
            TargetCommand::RotActive { active } => {
                // `APIDActive` carries no guard: a bool is finite
                // (`JoltPrim.AngularTarget.cs` 133-141).
                self.apid_active = active;
                self.apid_changed = true;
            }
        }
        // PIDActive, PIDHoverActive and Grabbed add the prim (`JoltPrim.Targets.cs`
        // 116 and 171, `JoltPrim.cs` 1841), and so does `APIDActive` true
        // (`JoltPrim.AngularTarget.cs` 140). A mode change does not.
        if matches!(
            command,
            TargetCommand::Move { .. }
                | TargetCommand::Hover { .. }
                | TargetCommand::Grab
                | TargetCommand::Release
                | TargetCommand::SpinGrab { .. }
                | TargetCommand::RotActive { active: true }
        ) {
            self.targeted = true;
        }
        // The rotation request carries its own changed flag, `_apidChanged`
        // (`JoltPrim.AngularTarget.cs` 96), which `PrepareAngularTarget` reads
        // alone; `_targetsChanged` is the move and hover one.
        if !matches!(
            command,
            TargetCommand::RotTarget { .. }
                | TargetCommand::RotStrength { .. }
                | TargetCommand::RotDamping { .. }
                | TargetCommand::RotActive { .. }
        ) {
            self.changed = true;
        }
        true
    }

    /// The stored rotation request, normalised as the setter stores it.
    ///
    /// A test seam, and the only way to see this: `PrepareAngularTarget`
    /// normalises the stored request again (`JoltPrim.AngularTarget.cs` 194), and
    /// that second pass is the identity on a unit request, so no trajectory can
    /// tell a setter that stored the request as it came from one that normalises
    /// it. The two differ only for a request whose normalisation is not
    /// idempotent, which `the_rotation_request_is_stored_normalised` pins.
    #[cfg(test)]
    pub(crate) fn stored_rot_target(&self) -> [f32; 4] {
        self.apid_target
    }

    /// The stored linear move request — the target and the tau — as the
    /// setter stored it (Q466a). A test seam, as [`Self::stored_rot_target`]
    /// is: no write carries the stored request back, and the plan flags say
    /// only whether a request acted.
    #[cfg(test)]
    pub(crate) fn stored_move(&self) -> ([f32; 3], f32) {
        (self.move_target, self.move_tau)
    }

    /// The stored hover request — the height, the tau, the repel flag and the
    /// surface the water flag picked (Q466a). A test seam, as
    /// [`Self::stored_move`] is.
    #[cfg(test)]
    pub(crate) fn stored_hover(&self) -> (f32, f32, bool, HoverMeasure) {
        (
            self.hover_height,
            self.hover_tau,
            self.repel,
            self.settings.measure,
        )
    }

    /// Mark a spin written since the last step (`_apidSpunByScript`,
    /// `JoltPrim.AngularTarget.cs` 97, written by the `RotationalVelocity` setter
    /// at 1602). The rotation target takes such a spin as the speed it starts
    /// from, and a let-go gives it back instead of ending it.
    ///
    /// This is the script's write, not the controller's: the pin marks the flag in
    /// the property setter, and the laws write the body through the backend
    /// directly, so [`Self::on_slice`] and a let-go leave it alone.
    pub(crate) fn mark_spun(&mut self) {
        self.spun = true;
    }

    /// Decide the plan for this heartbeat from the pose before its slices.
    pub fn prepare(&mut self, pose: TargetPose) -> TargetWrite {
        let mut write = TargetWrite::default();
        self.armed = false;
        self.plan_move = false;
        self.plan_hover = false;
        self.plan_grab = false;
        self.plan_angular = false;
        if self.targeted {
            self.reported_inworldz = self.inworldz;
        }
        let changed = self.changed;
        self.changed = false;
        let apid_changed = self.apid_changed;
        self.apid_changed = false;
        // `_apidSpunByScript` is exchanged at the top of `PrepareAngularTarget`,
        // before its usable check, so a spin written since the last step is
        // consumed whether or not the target acts
        // (`JoltPrim.AngularTarget.cs` 163).
        let spun = std::mem::replace(&mut self.spun, false);
        // `StepTargets` prepares the rotation target first and the linear one
        // second (`JoltPrim.Targets.cs` 188–189).
        let angular = self.prepare_angular(pose, apid_changed, spun, &mut write);

        let (moving, hovering) = if self.inworldz {
            let moving = self.move_on && self.move_tau > STEP_SECONDS * 2.0;
            let hovering = self.hover_on
                && self.hover_tau >= STEP_SECONDS * 2.0
                && self.hover_height != 0.0
                && !self.grab;
            self.plan_grab = self.grab && moving;
            (moving, hovering)
        } else {
            let distance = sub(self.move_target, pose.position);
            let moving = self.move_on && self.move_tau > 0.0 && length(distance) < 65.0;
            let hovering =
                !moving && self.hover_on && self.hover_tau > 0.0 && self.hover_height != 0.0;
            (moving, hovering)
        };
        if !moving && !hovering {
            self.let_go(pose, &mut write);
            // `PrepareLinearTargets` returns `move || hover` here and
            // `PrepareAngularTarget` returns whether the rotation request is still
            // one the scene steps; the scene drops the prim when `StepTargets`
            // answers false for both (`JoltScene.cs` 2635–2636).
            if !self.move_on && !self.hover_on && !angular {
                self.targeted = false;
            }
            // `plan.Arm` runs on Move, Hover or Angular alone
            // (`JoltPrim.Targets.cs` 190), and neither linear controller acts here.
            self.armed = self.plan_angular;
            return write;
        }
        if !self.held || moving != self.last_was_move {
            self.reset_linear();
        }
        self.held = true;
        self.last_was_move = moving;

        let away = if moving {
            length(sub(pose.position, self.move_target))
        } else {
            (targets::height_above(
                self.settings.measure,
                pose.position[2],
                ground_at(&self.settings, pose.position[0], pose.position[1]),
                self.settings.water,
            ) - self.hover_height)
                .abs()
        };
        let tolerance = if self.inworldz { 0.05 } else { 0.005 };
        if !pose.awake && !changed && away < tolerance {
            // The pin returns here without writing `plan.Move` or `plan.Hover`
            // and without clearing `plan.Angular` (`JoltPrim.Targets.cs`
            // 302–306), and `StepTargets` arms on any of the three (186–201), so
            // the rotation law still runs on this heartbeat
            // (`BasicForcesStepProvider.cs` 225, 315–316). The linear flags stay
            // false, so it runs alone; an InWorldz grab has already let the
            // rotation target go (`JoltPrim.AngularTarget.cs` 171–175), so
            // `plan_angular` is false there and the grab spin cut does not run.
            self.armed = self.plan_angular;
            return write;
        }
        if !pose.awake {
            write.wake = true;
            self.reset_linear();
        }
        self.plan_move = moving;
        self.plan_hover = hovering;
        self.plan_tau = if self.inworldz {
            self.move_tau
        } else {
            self.move_tau.max(2.0 / 45.0)
        };
        self.plan_hover_tau = if self.inworldz {
            self.hover_tau
        } else {
            self.hover_tau.max(2.0 / 45.0)
        };
        self.plan_repel = self.repel && self.inworldz;
        self.applied = None;
        self.armed = true;
        write
    }

    /// The provider is armed for this heartbeat's collision slices.
    #[must_use]
    pub fn armed(&self) -> bool {
        self.armed
    }

    /// Whether the scene's target set still holds this prim (Q466a):
    /// [`Self::prepare`] clears the flag when neither request stands, and
    /// the region host deregisters the prim when it does — the pin drops the
    /// prim from `_targeted` when `StepTargets` answers false for both
    /// (`JoltScene.cs` 2635-2636).
    #[must_use]
    pub fn targeted(&self) -> bool {
        self.targeted
    }

    /// The hover surface the request's water flag picked (Q466a):
    /// `llSetHoverHeight`'s and `llGroundRepel`'s integer answers
    /// `PIDHoverType.Ground` (0) or `PIDHoverType.GroundAndWater` (1)
    /// (`LSLSystemAPI.cs` 2409-2412, 2423-2426), and the region host points
    /// the spring at it before the request lands. The water level itself
    /// rides [`Self::set_environment`], which the Update-rate walk refreshes;
    /// a [`TargetCommand::Hover`] that carries a level keeps its own path.
    pub(crate) fn set_hover_measure(&mut self, measure: HoverMeasure) {
        self.settings.measure = measure;
    }

    /// The environment facts the springs read, refreshed at every Update by
    /// the region host (Q466a): the terrain span, the water level and the
    /// part's script gravity — `(1 - buoyancy) * gravityModifier`, clamped
    /// (`crate::gravity::script_gravity_factor`). A `llSetBuoyancy` landing
    /// between Updates changes it: the pin's per-slice `SetGravity` reads the
    /// actor's stored buoyancy live and does not dedupe against an external
    /// write, so `applied` — the dedup's memory of the last factor written —
    /// resets with the change and the next slice writes the new one.
    pub(crate) fn set_environment(&mut self, span: GroundSpan, water: f32, script_gravity: f32) {
        if script_gravity != self.settings.script_gravity {
            self.applied = None;
        }
        self.settings.span = span;
        self.settings.water = water;
        self.settings.script_gravity = script_gravity;
    }

    /// The configured law (`JoltPrim.Targets.cs` 187): `StepTargets` copies
    /// `BasicForcesBehaviour` into the plan every Update, before either
    /// prepare reads it, so a mode the region reads between calls lands on
    /// the next walk. Q466a's region host makes that copy; the
    /// [`TargetCommand::SecondLife`] and [`TargetCommand::InWorldz`] shapes
    /// carry the same switch for a caller that reaches the drive directly.
    pub(crate) fn set_inworldz(&mut self, inworldz: bool) {
        self.inworldz = inworldz;
    }

    /// Flags after [`Self::prepare`].
    #[must_use]
    pub fn flags(&self) -> TargetFlags {
        TargetFlags {
            move_on: self.plan_move,
            hover: self.plan_hover,
            angular: self.plan_angular,
            grab: self.plan_grab,
            inworldz: self.reported_inworldz,
        }
    }

    /// One collision slice. `step_seconds` is the heartbeat divided by the slice count.
    pub fn on_slice(&mut self, pose: TargetPose, step_seconds: f32) -> TargetWrite {
        let mut write = TargetWrite::default();
        if !self.armed || !step_seconds.is_finite() || step_seconds <= 0.0 {
            return write;
        }
        // `OnStep` runs the linear law and then the rotation one in both modes
        // (`BasicForcesStepProvider.cs` 219–227), so a body with a move and a
        // look-at takes both.
        if self.inworldz {
            self.step_halcyon(pose, step_seconds, &mut write);
            if self.plan_angular {
                self.step_angular_halcyon(pose, step_seconds, &mut write);
            }
        } else {
            if self.plan_move {
                self.step_move_spring(pose, step_seconds, &mut write);
            } else if self.plan_hover {
                self.step_hover_spring(pose, step_seconds, &mut write);
            }
            if self.plan_angular {
                self.step_angular_spring(pose, step_seconds, &mut write);
            }
        }
        write
    }

    /// The plan the rotation laws read (`JoltPrim.Targets.cs` 190–196 fills it).
    fn angular_plan(&self) -> crate::angular_spring::AngularPlan {
        crate::angular_spring::AngularPlan {
            goal: self.plan_goal,
            strength: self.plan_strength,
            damping: self.plan_damping,
            angular_damping: self.settings.angular_damping,
            max_angular_speed: self.settings.max_angular_speed,
        }
    }

    /// `StepAngularSpring` over one slice: the command it answers replaces the
    /// body's spin.
    fn step_angular_spring(
        &mut self,
        pose: TargetPose,
        step_seconds: f32,
        write: &mut TargetWrite,
    ) {
        let plan = self.angular_plan();
        let command = crate::angular_spring::step_angular_spring(
            &mut self.ang,
            pose.rotation,
            pose.angular,
            &plan,
            step_seconds,
        );
        write.angular = Some(command);
    }

    /// `StepRotLookHalcyon` over one slice. The pin leaves the spin unwritten when
    /// the command equals it (`BasicForcesStepProvider.cs` 378–379), so the
    /// slice writes nothing then.
    fn step_angular_halcyon(
        &mut self,
        pose: TargetPose,
        step_seconds: f32,
        write: &mut TargetWrite,
    ) {
        let plan = self.angular_plan();
        if let Some(command) = crate::angular_spring::step_rot_look_halcyon(
            &mut self.ang,
            pose.rotation,
            pose.angular,
            &plan,
            step_seconds,
        ) {
            write.angular = Some(command);
        }
    }

    /// `PrepareAngularTarget` (`JoltPrim.AngularTarget.cs` 148–226): read the
    /// request, wake or let go of the body, and fill in the plan the slices carry
    /// out. The answer is the rotation half of what `StepTargets` returns, which
    /// is whether the scene keeps stepping this prim.
    ///
    /// Two branches the pin has are not here. A vehicle's rotation target belongs
    /// to the vehicle row, and `_selected` holds the body still in the build tool;
    /// the placed seam has neither. The axis locks are ported in their controls
    /// (Q125), but the plan the pin fills from the body's lock bools
    /// (`JoltPrim.AngularTarget.cs` 220–222) carries no `LockX`, `LockY` or
    /// `LockZ` fields here yet, so `Free` stays the identity
    /// (`docs/found/Q125.md`).
    fn prepare_angular(
        &mut self,
        pose: TargetPose,
        changed: bool,
        spun: bool,
        write: &mut TargetWrite,
    ) -> bool {
        if !self.apid_active {
            // `!active || !_isPhysical || !_body.IsValid || vehicle || !TryGetBodyState`
            // (161–165): at the placed seam the body is physical, valid and in the
            // table, so only the off switch reaches here. The pin returns the
            // `active` flag it read, which is false, and lets go with
            // `keepVelocity: spun` (164): a spin a script wrote since the last step
            // is the one the body keeps.
            self.angular_let_go(spun, write);
            return false;
        }
        if self.inworldz && self.grab {
            // A mouse drag overrides the rotation target: the request is kept and
            // acts again when the drag ends, and the drag takes the spin away
            // itself (171–175).
            self.angular_let_go(true, write);
            return true;
        }
        // "The minimum value for strength seems to be 0.0445 for the function to
        // have any effect": under it the request is kept and nothing acts
        // (186–193). InWorldz holds the strength to 0.1..1 and acts on whatever it
        // is given. The pin reads it as `!(strength >= MinLookAtStrength)`, which a
        // strength that is not finite also answers, so the comparison is kept in
        // that direction.
        let strong_enough =
            self.inworldz || self.apid_strength >= crate::angular_spring::MIN_LOOK_AT_STRENGTH;
        if !strong_enough {
            self.angular_let_go(false, write);
            return true;
        }
        // `BodyOrientationOf` over the stored request. A box carries the identity
        // axis correction, so this is the stored orientation normalised again, as
        // the pin normalises it (194); the measurement is in
        // `docs/found/Q129.md`.
        let goal = crate::angular_spring::quat_normalize(self.apid_target);
        let q = crate::angular_spring::quat_normalize(pose.rotation);
        let mut fresh = !self.ang_acting || spun;
        if !pose.awake {
            // Halcyon's look-at stops the turn within a degree of the target
            // (AtRotTolerance), so a body that has settled anywhere inside it is at
            // its target; the Second Life spring settles much closer (HoldAngle).
            let hold = if self.inworldz {
                crate::angular_spring::AT_ROT_TOLERANCE
            } else {
                crate::angular_spring::HOLD_ANGLE
            };
            if !changed && !spun && crate::angular_spring::angle_between(q, goal) <= hold {
                return true; // asleep at its target
            }
            write.wake = true;
            fresh = true;
        }
        if fresh {
            // `plan.ResetAngular`: the spring starts again from the body. The
            // plan's `AngularApproaching` goes only to `ApplySleepRule`, which has
            // no seam here.
            self.ang.reset_angular = true;
        }
        self.ang_acting = true;
        self.plan_angular = true;
        self.plan_goal = goal;
        self.plan_strength = self.apid_strength;
        self.plan_damping = self.apid_damping;
        true
    }

    /// `AngularLetGo` (`JoltPrim.AngularTarget.cs` 233–248): the spring's state is
    /// dropped whether or not the target was acting, and the spin it set is ended
    /// unless a script wrote one since. `keep_velocity` is the core's
    /// llTargetOmega give-back.
    fn angular_let_go(&mut self, keep_velocity: bool, write: &mut TargetWrite) {
        self.ang.reset_state();
        if !self.ang_acting {
            return;
        }
        self.ang_acting = false;
        if !keep_velocity {
            write.angular = Some([0.0; 3]);
        }
        // `ApplySleepRule` reads the approaching flags and nothing else does;
        // Rust has no allow-sleeping seam (Q128's precedent).
    }

    fn let_go(&mut self, pose: TargetPose, write: &mut TargetWrite) {
        if !self.held {
            return;
        }
        self.held = false;
        let carry = if self.last_was_move {
            self.move_carry
        } else {
            [0.0, 0.0, self.hover_carry]
        };
        write.gravity = Some(self.settings.script_gravity);
        if !is_zero(carry) {
            write.velocity = Some(add(pose.velocity, carry));
        }
        write.wake = true;
        self.reset_linear();
    }

    fn reset_linear(&mut self) {
        self.move_carry = [0.0; 3];
        self.hover_carry = 0.0;
    }

    fn set_gravity(&mut self, on: bool, write: &mut TargetWrite) {
        let factor = if on {
            self.settings.script_gravity
        } else {
            0.0
        };
        if self.applied == Some(factor) {
            return;
        }
        self.applied = Some(factor);
        write.gravity = Some(factor);
    }

    fn step_halcyon(&mut self, pose: TargetPose, step_seconds: f32, write: &mut TargetWrite) {
        let vel = pose.velocity;
        let mut dv = [0.0; 3];
        let mut gravity_on = true;
        if self.plan_grab && !is_zero(pose.angular) {
            // DoGrabTarget: keep `(1 - 0.9) ^ (h / 0.015)` of the spin. A zero spin is left alone.
            write.angular = Some(scale(pose.angular, grab_angular_kept(step_seconds)));
        }
        if self.plan_move {
            let distance = sub(self.move_target, pose.position);
            gravity_on = false;
            let tolerance = 0.05_f32;
            if length_squared(distance) <= tolerance * tolerance {
                if !is_zero(vel) {
                    dv = sub(dv, vel);
                } else {
                    dv = add(
                        dv,
                        targets::move_to_velocity(distance, self.plan_tau, step_seconds),
                    );
                }
            } else {
                dv = add(
                    dv,
                    sub(
                        targets::move_to_velocity(distance, self.plan_tau, step_seconds),
                        vel,
                    ),
                );
            }
        }
        if self.plan_hover {
            let above = targets::height_above(
                self.settings.measure,
                pose.position[2],
                ground_at(&self.settings, pose.position[0], pose.position[1]),
                self.settings.water,
            );
            let result = targets::hover(
                above,
                self.hover_height,
                self.plan_hover_tau,
                self.plan_repel,
                vel[2],
                step_seconds,
            );
            if result.acts {
                dv[2] += result.vertical_velocity - vel[2];
            }
            if result.gravity_off {
                gravity_on = false;
            }
        }
        if self.plan_move || self.plan_hover {
            self.set_gravity(gravity_on, write);
            if !is_zero(dv) {
                let mut velocity = add(vel, dv);
                let speed = length(velocity);
                if speed > self.settings.max_linear_speed {
                    velocity = scale(velocity, self.settings.max_linear_speed / speed);
                }
                write.velocity = Some(velocity);
            }
        }
    }

    fn step_move_spring(&mut self, pose: TargetPose, step_seconds: f32, write: &mut TargetWrite) {
        self.set_gravity(false, write);
        let error = sub(pose.position, self.move_target);
        let rate = add(pose.velocity, self.move_carry);
        let tau = self.plan_tau;
        let h = step_seconds;
        let step = f64::from(h);
        let (mx, cx) = move_over(
            f64::from(error[0]),
            f64::from(rate[0]),
            f64::from(tau),
            step,
        );
        let (my, cy) = move_over(
            f64::from(error[1]),
            f64::from(rate[1]),
            f64::from(tau),
            step,
        );
        let (mz, cz) = move_over(
            f64::from(error[2]),
            f64::from(rate[2]),
            f64::from(tau),
            step,
        );
        let spring_end = [(mx + cx) as f32, (my + cy) as f32, (mz + cz) as f32];
        let spring_move = [mx as f32, my as f32, mz as f32];
        let damp = damping_q(self.settings.linear_damping, h);
        let mut velocity = [
            spring_move[0] / damp,
            spring_move[1] / damp,
            spring_move[2] / damp,
        ];
        self.move_carry = [
            spring_end[0] - velocity[0] * damp,
            spring_end[1] - velocity[1] * damp,
            spring_end[2] - velocity[2] * damp,
        ];
        let speed = length(velocity);
        if speed > self.settings.max_linear_speed {
            velocity = scale(velocity, self.settings.max_linear_speed / speed);
            self.move_carry = [0.0; 3];
        }
        write.velocity = Some(velocity);
    }

    /// Second Life hover. Script acceleration on this row is zero, so
    /// `StepHoverSpring` keeps the horizontal velocity and replaces Z.
    ///
    /// The surface is the hover type (`HoverTargetAt`) at this position and at
    /// the position one slice ahead. A flat span makes those heights equal, so
    /// the rise is zero. Script acceleration is zero on this row, so the
    /// damping divides the whole sum, as `StepHoverSpring` does when `az` is 0.
    fn step_hover_spring(&mut self, pose: TargetPose, step_seconds: f32, write: &mut TargetWrite) {
        self.set_gravity(false, write);
        let target_now = hover_target(
            &self.settings,
            pose.position[0],
            pose.position[1],
            self.hover_height,
        );
        let ahead_x = pose.position[0] + pose.velocity[0] * step_seconds;
        let ahead_y = pose.position[1] + pose.velocity[1] * step_seconds;
        let target_next = hover_target(&self.settings, ahead_x, ahead_y, self.hover_height);
        let rise = (target_next - target_now) / step_seconds;
        let error = f64::from(pose.position[2] - target_now);
        let rate = f64::from(pose.velocity[2] + self.hover_carry - rise);
        let (move_z, carry_z) = move_over(
            error,
            rate,
            f64::from(self.plan_hover_tau),
            f64::from(step_seconds),
        );
        let damp = damping_q(self.settings.linear_damping, step_seconds);
        let mut vertical = (rise + (move_z as f32)) / damp;
        self.hover_carry = (move_z + carry_z) as f32 + rise - vertical * damp;
        if vertical.abs() > self.settings.max_linear_speed {
            // Magnitude from the cap, sign from the requested velocity.
            vertical = self.settings.max_linear_speed.copysign(vertical);
            self.hover_carry = 0.0;
        }
        write.velocity = Some([pose.velocity[0], pose.velocity[1], vertical]);
    }
}

/// Height the Second Life spring holds, at one horizontal position.
///
/// `HoverTargetAt`: water, ground, the higher of the two, or the region's zero,
/// plus the hover height. A solid prim does not go below the ground.
fn hover_target(settings: &TargetSettings, x: f32, y: f32, height: f32) -> f32 {
    let ground = ground_at(settings, x, y);
    let base = match settings.measure {
        HoverMeasure::GroundAndWater => ground.max(settings.water),
        HoverMeasure::Water => settings.water,
        HoverMeasure::Absolute => 0.0,
        HoverMeasure::Ground => ground,
    };
    let target = base + height;
    if !settings.volume_detect && target < ground {
        ground
    } else {
        target
    }
}

/// Ground at one region position. A flat span ignores the coordinates.
fn ground_at(settings: &TargetSettings, x: f32, y: f32) -> f32 {
    settings.span.height_at(x, y, settings.ground)
}

/// The number of the seven setting floats Ferroan refuses before it stores a
/// controller's settings. The refusal is Ferroan's own, at `arm_at`
/// (`body_flags.rs` 579–594), which reports `physics.prim-finite`. The pin
/// guards the four request floats and not these seven: `JoltPrim.Targets.cs`
/// checks PIDTarget 93, PIDTau 103, PIDHoverHeight 124 and PIDHoverTau 149,
/// while the settings are read off the module and the backend when the plan is
/// armed (192–196 for the two dampings, the gravity factor and the two speed
/// caps, 368–369 for the ground and the water level) rather than stored behind
/// a guard, so a non-finite one is not a refusal there. Zero admits them, and
/// `TargetDrive::new` then holds the request.
#[must_use]
pub(crate) fn refused_settings(settings: &TargetSettings) -> usize {
    [
        settings.ground,
        settings.water,
        settings.script_gravity,
        settings.max_linear_speed,
        settings.linear_damping,
        settings.angular_damping,
        settings.max_angular_speed,
    ]
    .iter()
    .filter(|value| !value.is_finite())
    .count()
}

/// Halcyon takes this share of a dragged body's spin away in one 15 ms step
/// (`GrabAngularDamping`, `HalcyonBasicForces.cs` 64).
const GRAB_ANGULAR_DAMPING: f32 = 0.9;

/// Share of angular velocity an InWorldz grab keeps over one slice
/// (`GrabAngularKept`, `HalcyonBasicForces.cs` 68). `1 - 0.9` is not the `f32` literal `0.1`.
fn grab_angular_kept(step_seconds: f32) -> f32 {
    (1.0 - GRAB_ANGULAR_DAMPING).powf(step_seconds / STEP_SECONDS)
}

/// `VehicleSpring.MoveOver` at the efficiency 1.0 every caller in the pin passes
/// (`BasicForcesStepProvider.cs` 463-465 for the rotation spring, the move and
/// hover targets for the linear one): the frequency is both the spring's `w` and
/// its drag, so the drag is `w` and the stiffness `w w`.
pub(crate) fn move_over(error: f64, rate: f64, tau: f64, step_seconds: f64) -> (f64, f64) {
    let frequency = 1.0 / tau;
    move_over_general(error, rate, frequency * frequency, frequency, step_seconds)
}

fn move_over_general(error: f64, rate: f64, stiffness: f64, drag: f64, step: f64) -> (f64, f64) {
    let (next, next_rate) = step_general(error, rate, stiffness, drag, step);
    let movement = (next - error) / step;
    (movement, next_rate - movement)
}

fn step_general(error: f64, rate: f64, stiffness: f64, drag: f64, step: f64) -> (f64, f64) {
    let decay = (-drag * step).exp();
    let discriminant = drag * drag - stiffness;
    if discriminant.abs() < 1.0e-12 * stiffness.max(1.0e-12) {
        let slope = rate + drag * error;
        return (
            decay * (error + slope * step),
            decay * (rate - drag * slope * step),
        );
    }
    if discriminant < 0.0 {
        let omega = (-discriminant).sqrt();
        let cosine = (omega * step).cos();
        let sine = (omega * step).sin();
        return (
            decay * (error * cosine + (rate + drag * error) / omega * sine),
            decay * (rate * cosine - (stiffness * error + drag * rate) / omega * sine),
        );
    }
    let omega = discriminant.sqrt();
    let cosine = (omega * step).cosh();
    let sine = (omega * step).sinh();
    (
        decay * (error * cosine + (rate + drag * error) / omega * sine),
        decay * (rate * cosine - (stiffness * error + drag * rate) / omega * sine),
    )
}

/// `DampingFor(c, h).Mean` (`BasicForcesStepProvider.cs` 551–556), the share of a
/// spin the engine keeps over one slice. The pin's own comment reads "linear or
/// angular", and the rotation laws take their `scale` through it.
pub(crate) fn damping_q(damping: f32, step_seconds: f32) -> f32 {
    let mut keep = 1.0 - f64::from(damping.max(0.0) * step_seconds);
    if keep <= 0.0 {
        keep = 1.0;
    }
    keep as f32
}

fn add(left: [f32; 3], right: [f32; 3]) -> [f32; 3] {
    [left[0] + right[0], left[1] + right[1], left[2] + right[2]]
}

fn sub(left: [f32; 3], right: [f32; 3]) -> [f32; 3] {
    [left[0] - right[0], left[1] - right[1], left[2] - right[2]]
}

fn scale(value: [f32; 3], factor: f32) -> [f32; 3] {
    [value[0] * factor, value[1] * factor, value[2] * factor]
}

fn length_squared(value: [f32; 3]) -> f32 {
    value[0] * value[0] + value[1] * value[1] + value[2] * value[2]
}

fn length(value: [f32; 3]) -> f32 {
    length_squared(value).sqrt()
}

fn is_zero(value: [f32; 3]) -> bool {
    value[0] == 0.0 && value[1] == 0.0 && value[2] == 0.0
}

#[cfg(test)]
mod tests {
    use super::{TargetCommand, TargetSettings};
    use crate::targets::HoverMeasure;
    use crate::{FlagBody, Physics, PlacedBody};

    const MAX_PHASES: usize = 32;
    const MAX_STEPS: u32 = 96;
    const MAX_SLICES: u32 = 16;
    const MAX_SAMPLES: usize = 128;
    /// The angular fixture's clamp phases took it from 119 samples to 157; the
    /// bound keeps a wrong file from being read whole, not the sample count.
    const MAX_ANGULAR_SAMPLES: usize = 192;

    fn settings(measure: HoverMeasure, cap: f32) -> TargetSettings {
        TargetSettings {
            ground: 10.0,
            span: super::GroundSpan::flat(),
            water: 30.0,
            script_gravity: 1.0,
            max_linear_speed: cap,
            linear_damping: 0.0,
            // The pin's defaults; these tests do not turn the body.
            angular_damping: 0.05,
            max_angular_speed: 47.12389,
            measure,
            volume_detect: false,
        }
    }

    #[test]
    fn water_above_ground_is_the_hover_surface() {
        let water = settings(HoverMeasure::Water, 500.0);
        // Ground 10, water 30, height 2. The centre is held at 32.
        assert_eq!(super::hover_target(&water, 128.0, 128.0, 2.0), 32.0);
        let ahead = super::hover_target(&water, 128.0 + 1.0, 128.0, 2.0);
        assert_eq!(ahead, 32.0, "flat water does not rise");
        let ground = settings(HoverMeasure::Ground, 500.0);
        assert_eq!(super::hover_target(&ground, 0.0, 0.0, -5.0), 10.0);
        let mut volume = ground;
        volume.volume_detect = true;
        assert_eq!(super::hover_target(&volume, 0.0, 0.0, -5.0), 5.0);
    }

    #[test]
    fn a_moving_ground_hover_samples_two_heights() {
        drive_recorded_course("hover-ground.txt", false);
    }

    #[test]
    fn an_eastbound_ground_hover_samples_the_transposed_ramp() {
        drive_recorded_course("hover-ground-east.txt", true);
    }

    fn drive_recorded_course(name: &str, east: bool) {
        let path = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("../../fixtures/jolt-record")
            .join(name);
        let text = std::fs::read_to_string(&path).unwrap_or_else(|_| panic!("missing {name}"));
        assert!(text.len() < 8_192, "{name} is too large");
        assert!(text.starts_with("format 1\n"));
        let scenario = name.strip_suffix(".txt").unwrap_or(name);
        assert!(text.contains(&format!("scenario {scenario}\n")));
        if east {
            assert!(text.contains("axis x\n"), "{name} does not name the X ramp");
        }
        let now = hex1(word(&text, "ground_now "));
        let next = hex1(word(&text, "ground_next "));
        assert_ne!(
            now.to_bits(),
            next.to_bits(),
            "the two surfaces are the same height"
        );
        let side: i32 = word(&text, "side ").parse().expect("side");
        assert!(
            (2..=4096).contains(&side),
            "hover-ground side {side} is outside the region edge"
        );
        let collision_steps: u32 = word(&text, "collision_steps ").parse().expect("steps");
        assert_eq!(collision_steps, 1);
        let level = hex1(word(&text, "level "));
        let bottom_y = hex1(word(&text, "bottom_y "));
        let top_y = hex1(word(&text, "top_y "));
        let slope_tan = hex1(word(&text, "slope_tan "));
        let start = hex3(word(&text, "start "));
        let velocity = hex3(word(&text, "velocity "));
        let half = hex3(word(&text, "half "));
        assert_eq!(half[0].to_bits(), 0.5f32.to_bits());
        assert_eq!(half[1].to_bits(), 0.5f32.to_bits());
        assert_eq!(half[2].to_bits(), 0.5f32.to_bits());
        let heartbeat = hex1(word(&text, "heartbeat "));
        let gravity = hex3(word(&text, "gravity "));
        let damping = hex1(word(&text, "linear_damping "));
        let max_linear = hex1(word(&text, "max_linear_speed "));
        let script_gravity = hex1(word(&text, "script_gravity "));
        let water = hex1(word(&text, "water "));
        let hover_height = hex1(word(&text, "hover_height "));
        let hover_tau = hex1(word(&text, "hover_tau "));
        let mut heights = Vec::new();
        for y in 0..side {
            for x in 0..side {
                let along = if east { x } else { y } as f32;
                let rise = (along.min(top_y) - bottom_y).max(0.0);
                heights.push(level + rise * slope_tan);
            }
        }
        let settings = super::TargetSettings {
            ground: now,
            span: super::GroundSpan::from_heightmap(side, side, &heights).expect("course terrain"),
            water,
            script_gravity,
            max_linear_speed: max_linear,
            linear_damping: damping,
            angular_damping: 0.05,
            max_angular_speed: 47.12389,
            measure: HoverMeasure::Ground,
            volume_detect: false,
        };
        let slice = heartbeat / collision_steps as f32;
        let sampled_now = super::ground_at(&settings, start[0], start[1]);
        let ahead_x = start[0] + velocity[0] * slice;
        let ahead_y = start[1] + velocity[1] * slice;
        let sampled_next = super::ground_at(&settings, ahead_x, ahead_y);
        assert_eq!(
            sampled_now.to_bits(),
            now.to_bits(),
            "ground now {sampled_now} vs {now}"
        );
        assert_eq!(
            sampled_next.to_bits(),
            next.to_bits(),
            "ground next {sampled_next} vs {next}"
        );

        let _guard = crate::thread::OwnerGuard::enter();
        let mut owner =
            crate::body_flags::StepOwner::new(gravity, damping, heartbeat, collision_steps, 64);
        owner.insert(placed(start, true, false)).expect("box");
        assert!(owner.set_linear_velocity(0, velocity));
        assert!(owner.arm_at(0, settings));
        assert!(owner.command_at(0, TargetCommand::SecondLife));
        assert!(owner.command_at(
            0,
            TargetCommand::Hover {
                height: hover_height,
                tau: hover_tau,
                repel: false,
                water: None,
            },
        ));
        let mut pairs = std::collections::BTreeSet::new();
        owner.drive_scene(heartbeat, &mut pairs);
        let got = &owner.views()[0];
        let want_position = hex3(word(&text, "sample_position "));
        let want_velocity = hex3(word(&text, "sample_velocity "));
        let want_angular = hex3(word(&text, "sample_angular "));
        let want_gravity = hex1(word(&text, "sample_gravity "));
        assert_eq!(got.position[0].to_bits(), want_position[0].to_bits());
        assert_eq!(got.position[1].to_bits(), want_position[1].to_bits());
        assert_eq!(got.position[2].to_bits(), want_position[2].to_bits());
        assert_eq!(got.velocity[0].to_bits(), want_velocity[0].to_bits());
        assert_eq!(got.velocity[1].to_bits(), want_velocity[1].to_bits());
        assert_eq!(
            got.velocity[2].to_bits(),
            want_velocity[2].to_bits(),
            "vz {} vs {}",
            got.velocity[2],
            want_velocity[2]
        );
        assert_eq!(got.angular[0].to_bits(), want_angular[0].to_bits());
        assert_eq!(got.angular[1].to_bits(), want_angular[1].to_bits());
        assert_eq!(got.angular[2].to_bits(), want_angular[2].to_bits());
        let factor = owner.gravity_factor(0).expect("gravity factor");
        assert_eq!(factor.to_bits(), want_gravity.to_bits());
    }

    #[test]
    fn hover_speed_cap_keeps_ascent_and_descent() {
        let down = capped_vertical(40.0, 2.0);
        let up = capped_vertical(10.0, 40.0);
        assert!(down < 0.0, "descent {down}");
        assert!(up > 0.0, "ascent {up}");
        assert_eq!(
            down.abs().to_bits(),
            0.25f32.to_bits(),
            "capped descent {down}"
        );
        assert_eq!(up.to_bits(), 0.25f32.to_bits(), "capped ascent {up}");
    }

    fn capped_vertical(z: f32, height: f32) -> f32 {
        let mut drive = super::TargetDrive::new(settings(HoverMeasure::Ground, 0.25));
        assert!(drive.apply(TargetCommand::SecondLife));
        assert!(drive.apply(TargetCommand::Hover {
            height,
            tau: 0.2,
            repel: false,
            water: None,
        }));
        let pose = super::TargetPose {
            position: [128.0, 128.0, z],
            velocity: [0.0; 3],
            angular: [0.0; 3],
            rotation: [0.0, 0.0, 0.0, 1.0],
            awake: true,
        };
        let _prepared = drive.prepare(pose);
        assert!(drive.armed(), "hover is armed");
        drive.on_slice(pose, 0.015).velocity.expect("velocity")[2]
    }

    fn placed(position: [f32; 3], physical: bool, volume_detect: bool) -> PlacedBody {
        PlacedBody {
            flags: FlagBody {
                physical,
                phantom: false,
                volume_detect,
                selected: false,
                kinematic: false,
            },
            position,
            half: [0.5, 0.5, 0.5],
        }
    }

    fn start_physics(rate: &str) -> Physics {
        let ini = format!(
            "[Startup]\nphysics = Jolt\n[Jolt]\nGravity = -9.8\nCollisionSteps = 1\nPhysicsStepRate = {rate}\n"
        );
        let config = ferroan_config::Config::parse(&ini).expect("ini");
        Physics::start(&config, 1.0 / 45.0).expect("physics")
    }

    #[test]
    fn a_move_addresses_one_body_and_dies_with_it() {
        let physics = start_physics("0");
        physics
            .create_placed(placed([128.0, 128.0, 40.0], true, false))
            .expect("first");
        physics
            .create_placed(placed([140.0, 128.0, 40.0], true, false))
            .expect("second");
        assert!(
            physics
                .arm_target(1, settings(HoverMeasure::Ground, 500.0))
                .expect("arm")
        );
        assert!(
            !physics
                .arm_target(4, settings(HoverMeasure::Ground, 500.0))
                .expect("missing"),
            "a missing body is not armed"
        );
        assert!(
            physics
                .command_target(
                    1,
                    TargetCommand::Move {
                        target: [160.0, 128.0, 40.0],
                        tau: 0.5,
                    },
                )
                .expect("command")
        );
        let step = physics.heartbeat(1.0 / 45.0).expect("heartbeat");
        assert_eq!(step.count, 1);
        let views = physics.placed_views().expect("views");
        assert_eq!(views[0].velocity[0], 0.0, "the other body is not driven");
        assert!(
            views[1].velocity[0] > 1.0,
            "the addressed body moves, vx {}",
            views[1].velocity[0]
        );
        assert!(physics.remove_body().expect("remove").changed);
        physics
            .create_placed(placed([140.0, 128.0, 40.0], true, false))
            .expect("replacement");
        let _ = physics
            .heartbeat(1.0 / 45.0)
            .expect("replacement heartbeat");
        let replaced = physics.placed_views().expect("views");
        assert_eq!(
            replaced[1].velocity[0], 0.0,
            "the replacement does not inherit the move"
        );
        drop(physics);
    }

    #[test]
    fn removing_the_only_moving_body_does_not_drive_the_replacement() {
        let physics = start_physics("0");
        physics
            .create_placed(placed([128.0, 128.0, 40.0], true, false))
            .expect("box");
        assert!(
            physics
                .arm_target(0, settings(HoverMeasure::Ground, 500.0))
                .expect("arm")
        );
        assert!(
            physics
                .command_target(
                    0,
                    TargetCommand::Move {
                        target: [160.0, 128.0, 40.0],
                        tau: 0.5,
                    },
                )
                .expect("command")
        );
        let _ = physics.heartbeat(1.0 / 45.0).expect("move");
        assert!(physics.remove_body().expect("remove").changed);
        physics
            .create_placed(placed([128.0, 128.0, 40.0], true, false))
            .expect("replacement");
        let _ = physics.heartbeat(1.0 / 45.0).expect("next");
        let view = physics.placed_views().expect("views");
        assert_eq!(view.len(), 1);
        assert_eq!(
            view[0].velocity[0], 0.0,
            "replacement vx {}",
            view[0].velocity[0]
        );
        drop(physics);
    }

    #[test]
    fn an_idle_target_keeps_a_sensor_pair_for_the_heartbeat() {
        let bare = crossing_score(false);
        let idle = crossing_score(true);
        assert_eq!(bare, 1.0, "ordinary heartbeat scores the crossing");
        assert_eq!(idle, bare, "an idle target scores the same crossing");
    }

    fn crossing_score(idle_target: bool) -> f32 {
        let _guard = crate::thread::OwnerGuard::enter();
        let mut owner = crate::body_flags::StepOwner::new([0.0, 0.0, -9.8], 0.0, 1.0 / 45.0, 1, 64);
        owner
            .insert(placed([128.0, 128.0, 20.0], false, true))
            .expect("sensor");
        owner
            .insert(placed([128.0, 128.0, 21.2], true, false))
            .expect("box");
        assert!(owner.set_linear_velocity(1, [0.0, 0.0, -8.0]));
        if idle_target {
            assert!(owner.arm_at(1, settings(HoverMeasure::Ground, 500.0)));
            let mut pairs = std::collections::BTreeSet::new();
            for _ in 0..15 {
                owner.drive_scene(1.0 / 45.0, &mut pairs);
            }
            owner.publish_scores(&pairs);
        } else {
            owner.simulate(15, 1.0 / 45.0);
        }
        owner.views()[0].score
    }

    #[test]
    fn a_body_follows_the_pinned_target_trajectory() {
        let path = concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../fixtures/jolt-record/targets.txt"
        );
        let text = std::fs::read_to_string(path).expect("targets fixture");
        assert!(text.len() < 65_536, "targets fixture is too large");
        assert!(text.starts_with("format 1\n"));
        assert!(text.contains("terrain not_off_grid\n"));
        assert!(text.contains("vehicle not_used\n"));
        assert!(text.contains("native stepped\n"));
        assert!(text.contains("hover_measure Ground\n"));
        let lines: Vec<&str> = text.lines().collect();
        assert!(lines.len() <= 1600, "targets fixture has too many lines");

        let heartbeat = hex1(word(&text, "heartbeat "));
        let collision_steps: u32 = word(&text, "collision_steps ").parse().expect("steps");
        assert!((1..=MAX_SLICES).contains(&collision_steps));
        let gravity = hex3(word(&text, "gravity "));
        let damping = hex1(word(&text, "linear_damping "));
        let max_linear = hex1(word(&text, "max_linear_speed "));
        let script_gravity = hex1(word(&text, "script_gravity "));
        let ground = hex1(word(&text, "ground "));
        let water = hex1(word(&text, "water "));
        let start = hex3(word(&text, "start "));
        let half = hex3(word(&text, "half "));
        let phases = phases_of(&lines);
        let samples = samples_of(&lines);
        let scripted: u32 = phases.iter().map(|phase| phase.steps).sum();
        assert_eq!(scripted as usize, samples.len());

        let ini = format!(
            "[Startup]\nphysics = Jolt\n[Jolt]\nGravity = {z}\nCollisionSteps = {collision_steps}\nPrimLinearDamping = {damping}\nPhysicsStepRate = 0\n",
            z = gravity[2],
        );
        let config = ferroan_config::Config::parse(&ini).expect("ini");
        let physics = Physics::start(&config, heartbeat).expect("physics");
        assert_eq!(
            physics.effective_rate(),
            0.0,
            "rate 0 is one step per heartbeat"
        );
        physics
            .create_placed(PlacedBody {
                flags: FlagBody {
                    physical: true,
                    phantom: false,
                    volume_detect: false,
                    selected: false,
                    kinematic: false,
                },
                position: start,
                half,
            })
            .expect("insert");
        assert!(
            physics
                .arm_target(
                    0,
                    TargetSettings {
                        ground,
                        span: super::GroundSpan::flat(),
                        water,
                        script_gravity,
                        max_linear_speed: max_linear,
                        linear_damping: damping,
                        angular_damping: 0.05,
                        max_angular_speed: 47.12389,
                        measure: HoverMeasure::Ground,
                        volume_detect: false,
                    },
                )
                .expect("arm"),
            "arm"
        );
        let mut index = 0usize;
        let mut settle_target = None;
        for phase in &phases {
            if let Some(TargetCommand::Move { target, .. }) = phase.command {
                settle_target = Some(target);
            }
            for step in 0..phase.steps {
                if step == 0
                    && let Some(command) = phase.command
                {
                    assert!(
                        physics.command_target(0, command).expect("command"),
                        "apply {}",
                        phase.name
                    );
                }
                let stepped = physics.heartbeat(f64::from(heartbeat)).expect("heartbeat");
                assert_eq!(stepped.count, 1, "one backend step");
                let got = &physics.placed_views().expect("views")[0];
                let gravity_factor = physics.placed_gravity(0).expect("gravity").expect("factor");
                let flags = physics.target_flags(0).expect("flags");
                let want = &samples[index];
                assert_eq!(want.phase, phase.name, "sample {index} phase");
                assert_eq!(
                    got.position[0].to_bits(),
                    want.position[0].to_bits(),
                    "sample {index} x {} vs {}",
                    got.position[0],
                    want.position[0]
                );
                assert_eq!(
                    got.position[1].to_bits(),
                    want.position[1].to_bits(),
                    "sample {index} y {} vs {}",
                    got.position[1],
                    want.position[1]
                );
                assert_eq!(
                    got.position[2].to_bits(),
                    want.position[2].to_bits(),
                    "sample {index} z {} vs {}",
                    got.position[2],
                    want.position[2]
                );
                assert_eq!(
                    got.velocity[0].to_bits(),
                    want.velocity[0].to_bits(),
                    "sample {index} vx {} vs {}",
                    got.velocity[0],
                    want.velocity[0]
                );
                assert_eq!(
                    got.velocity[1].to_bits(),
                    want.velocity[1].to_bits(),
                    "sample {index} vy {} vs {}",
                    got.velocity[1],
                    want.velocity[1]
                );
                assert_eq!(
                    got.velocity[2].to_bits(),
                    want.velocity[2].to_bits(),
                    "sample {index} vz {} vs {}",
                    got.velocity[2],
                    want.velocity[2]
                );
                assert_eq!(
                    got.angular[0].to_bits(),
                    want.angular[0].to_bits(),
                    "sample {index} wx {} vs {}",
                    got.angular[0],
                    want.angular[0]
                );
                assert_eq!(
                    got.angular[1].to_bits(),
                    want.angular[1].to_bits(),
                    "sample {index} wy {} vs {}",
                    got.angular[1],
                    want.angular[1]
                );
                assert_eq!(
                    got.angular[2].to_bits(),
                    want.angular[2].to_bits(),
                    "sample {index} wz {} vs {}",
                    got.angular[2],
                    want.angular[2]
                );
                assert_eq!(
                    gravity_factor.to_bits(),
                    want.gravity.to_bits(),
                    "sample {index} gravity {gravity_factor} vs {}",
                    want.gravity
                );
                assert_eq!(flags.move_on, want.move_on, "sample {index} move");
                assert_eq!(flags.hover, want.hover, "sample {index} hover");
                assert_eq!(flags.grab, want.grab, "sample {index} grab");
                assert_eq!(flags.inworldz, want.inworldz, "sample {index} inworldz");
                index += 1;
            }
        }
        let last = samples
            .iter()
            .rev()
            .find(|sample| sample.phase == "move")
            .expect("settled move");
        let target = settle_target.expect("settle target");
        let speed = (last.velocity[0] * last.velocity[0]
            + last.velocity[1] * last.velocity[1]
            + last.velocity[2] * last.velocity[2])
            .sqrt();
        assert!(speed < 0.01, "settled speed {speed}");
        let dx = last.position[0] - target[0];
        let dy = last.position[1] - target[1];
        let dz = last.position[2] - target[2];
        let away = (dx * dx + dy * dy + dz * dz).sqrt();
        assert!(away < 0.05, "settled distance {away}");
        let spin: Vec<&Sample> = samples
            .iter()
            .filter(|sample| sample.phase == "spin")
            .collect();
        assert!(spin.len() >= 2, "grab spin samples");
        assert_ne!(spin[0].angular[2], 0.0, "grab starts with spin");
        let first_spin = spin[0].angular[2].abs();
        let later_spin = spin[spin.len() - 1].angular[2].abs();
        assert!(later_spin < first_spin, "grab damps spin");
        drop(physics);
    }

    /// The slice runs the rotation law only while it acts (`OnStep`'s
    /// `if (Angular)`, `BasicForcesStepProvider.cs` 220–226). The recorded channel
    /// cannot show this: every sample where the request is off has no linear
    /// controller either, so the provider is not armed and the slice answers
    /// before the law. Here a move holds the body while the request is off, so the
    /// provider is armed and the stale plan would be stepped.
    #[test]
    fn a_switched_off_request_is_not_stepped() {
        let mut drive = super::TargetDrive::new(settings(HoverMeasure::Ground, 250.0));
        let pose = super::TargetPose {
            position: [128.0, 128.0, 40.0],
            velocity: [0.0; 3],
            angular: [0.0; 3],
            rotation: [0.0, 0.0, 0.0, 1.0],
            awake: true,
        };
        // A 90 degree request that acts, at strength and damping 0.2: a quarter
        // turn about Z, whose sine and cosine are the same number.
        let quarter = std::f32::consts::FRAC_1_SQRT_2;
        assert!(drive.apply(TargetCommand::RotTarget {
            rotation: [0.0, 0.0, quarter, quarter],
        }));
        assert!(drive.apply(TargetCommand::RotStrength { strength: 0.2 }));
        assert!(drive.apply(TargetCommand::RotDamping { damping: 0.2 }));
        assert!(drive.apply(TargetCommand::RotActive { active: true }));
        drive.prepare(pose);
        assert!(drive.armed(), "the request arms the provider");
        assert!(
            drive.on_slice(pose, 0.015).angular.is_some(),
            "the request did not write a spin"
        );
        // Switched off, with a move now holding the body.
        assert!(drive.apply(TargetCommand::RotActive { active: false }));
        assert!(drive.apply(TargetCommand::Move {
            target: [129.0, 128.0, 40.0],
            tau: 0.5,
        }));
        drive.prepare(pose);
        assert!(drive.armed(), "the move arms the provider");
        let stopped = drive.on_slice(pose, 0.015);
        assert_eq!(
            stopped.angular, None,
            "the switched-off request was stepped"
        );
        assert!(stopped.velocity.is_some(), "the move did not act");
    }

    /// The rotation request's own seam (P3.48): the setter normalises what it
    /// stores (`JoltPrim.AngularTarget.cs` 109) and refuses a quaternion the
    /// guard will not admit (`NonFiniteGuard.cs` 48-51), keeping the request the
    /// drive already had. The bits are the .NET 10 x64 ones measured for a 45
    /// degree turn about Z written with a length of 2.5.
    #[test]
    fn the_rotation_request_is_stored_normalised() {
        // The refused requests below report `physics.prim-finite`, an id other
        // tests count by delta, so this raiser runs under the crate-wide lock
        // (the convention `body_flags.rs`'s refusal test states).
        let _guard = crate::terrain::test_refusal_lock();
        let mut drive = super::TargetDrive::new(settings(HoverMeasure::Ground, 250.0));
        // A 45 degree turn about Z written with a length of 2.5: the same
        // orientation, and not unit. Both bit patterns are the .NET 10 x64 ones
        // the probe measured for that request.
        let raw = [
            f32::from_bits(0x00000000),
            f32::from_bits(0x00000000),
            f32::from_bits(0x3F74EADC),
            f32::from_bits(0x4013D21B),
        ];
        let normalised = [
            f32::from_bits(0x00000000),
            f32::from_bits(0x00000000),
            f32::from_bits(0x3EC3EF16),
            f32::from_bits(0x3F6C835E),
        ];
        assert!(drive.apply(TargetCommand::RotTarget { rotation: raw }));
        assert_eq!(
            drive.stored_rot_target(),
            normalised,
            "the request was not stored normalised"
        );
        // A zero quaternion, a non-finite one and one under the minimum squared
        // length are all refused, and the request that stands is the one before.
        for refused in [
            [0.0f32, 0.0, 0.0, 0.0],
            [f32::NAN, 0.0, 0.0, 1.0],
            [f32::INFINITY, 0.0, 0.0, 1.0],
            [1.0e-5, 0.0, 0.0, 0.0],
        ] {
            assert!(
                !drive.apply(TargetCommand::RotTarget { rotation: refused }),
                "refused {refused:?}"
            );
            assert_eq!(
                drive.stored_rot_target(),
                normalised,
                "a refusal stored {refused:?}"
            );
        }
        // A squared length at the minimum is admitted: the guard compares against
        // it, not above it.
        assert!(drive.apply(TargetCommand::RotTarget {
            rotation: [2.0e-4, 0.0, 0.0, 0.0],
        }));
        assert_eq!(
            drive.stored_rot_target(),
            [1.0, 0.0, 0.0, 0.0],
            "the admitted request was not normalised"
        );
        // A strength that is not finite is refused like the quaternion's; the
        // switch carries no guard, being a bool.
        assert!(!drive.apply(TargetCommand::RotStrength { strength: f32::NAN }));
        assert!(drive.apply(TargetCommand::RotDamping { damping: 0.5 }));
        assert!(drive.apply(TargetCommand::RotActive { active: true }));
    }

    /// The pose's rotation is normalised before it is measured against the goal
    /// (`JoltPrim.AngularTarget.cs` 194). A body asleep on a rotation that is a
    /// scaled turn of the goal is at its target and stays asleep; measured from
    /// the raw components it would be 90 degrees away, and `AngleBetween` clamps
    /// its dot, so the normalised measurement is the only one that tells the two
    /// apart. No trajectory shows it: the engine hands the pose a unit rotation.
    #[test]
    fn a_body_asleep_on_a_scaled_rotation_is_at_its_target() {
        let mut drive = super::TargetDrive::new(settings(HoverMeasure::Ground, 250.0));
        assert!(drive.apply(super::TargetCommand::SecondLife));
        assert!(drive.apply(super::TargetCommand::RotActive { active: true }));
        assert!(drive.apply(super::TargetCommand::RotStrength { strength: 0.2 }));
        // A 90 degree turn about +Z at half scale: admitted, its length squared is
        // 0.5, and it normalises onto the rotation the request stores.
        let scaled = [0.0f32, 0.0, 0.5, 0.5];
        assert!(drive.apply(super::TargetCommand::RotTarget { rotation: scaled }));
        let pose = super::TargetPose {
            position: [0.0; 3],
            velocity: [0.0; 3],
            angular: [0.0; 3],
            rotation: scaled,
            awake: false,
        };
        // The request's arrival is the first heartbeat: the setters marked it
        // changed and `prepare` exchanges the mark, so the asleep body wakes
        // and the plan acts.
        let first = drive.prepare(pose);
        assert!(first.wake, "the request's arrival wakes the asleep body");
        // The heartbeat after it finds the request unchanged and the body
        // asleep on its target, and leaves it there.
        let write = drive.prepare(pose);
        assert!(
            !write.wake,
            "a body asleep on a rotation that normalises onto the goal is at its target"
        );
        assert!(!drive.plan_angular, "and the plan stays off");
    }

    /// An InWorldz mouse drag overrides the rotation target: the request is kept
    /// and acts again when the drag ends, and the drag takes the spin away itself
    /// (`JoltPrim.AngularTarget.cs` 171–175). No phase of `angular-target.txt`
    /// grabs under a rotation request, so the branch is pinned here: without it
    /// the law would act and the controller would own the spin again.
    #[test]
    fn an_inworldz_drag_overrides_the_rotation_request() {
        let mut drive = super::TargetDrive::new(settings(HoverMeasure::Ground, 250.0));
        assert!(drive.apply(super::TargetCommand::RotActive { active: true }));
        assert!(drive.apply(super::TargetCommand::RotStrength { strength: 0.2 }));
        assert!(drive.apply(super::TargetCommand::RotTarget {
            rotation: [0.0, 0.0, 0.0, 1.0]
        }));
        let pose = super::TargetPose {
            position: [0.0; 3],
            velocity: [0.0; 3],
            angular: [0.0; 3],
            rotation: [0.0, 0.0, 0.0, 1.0],
            awake: true,
        };
        let mut write = super::TargetWrite::default();
        assert!(drive.prepare_angular(pose, false, false, &mut write));
        assert!(drive.plan_angular, "the request acts before the drag");
        assert!(drive.ang_acting, "and the controller owns the spin");

        // A mouse drag: InWorldz by default, grabbed, with a spin a script wrote.
        assert!(drive.apply(super::TargetCommand::SpinGrab {
            angular: [0.0, 0.0, 2.0]
        }));
        let mut write = super::TargetWrite::default();
        assert!(
            drive.prepare_angular(pose, false, false, &mut write),
            "the drag answers true: the request is kept, not dropped"
        );
        assert!(!drive.ang_acting, "and the controller has let go");
        assert!(
            write.angular.is_none(),
            "the drag takes the spin away itself, so the let-go keeps it"
        );
    }

    /// An asleep body the rotation request has not reached is woken, and the
    /// spring starts again from it (`JoltPrim.AngularTarget.cs` 206–213). The
    /// recorded box is awake in all 157 samples, so the branch is pinned here,
    /// and the body acts once awake first so that `fresh` can only come from the
    /// wake.
    #[test]
    fn an_asleep_body_away_from_its_goal_is_woken() {
        let mut drive = super::TargetDrive::new(settings(HoverMeasure::Ground, 250.0));
        assert!(drive.apply(super::TargetCommand::RotActive { active: true }));
        assert!(drive.apply(super::TargetCommand::RotStrength { strength: 0.2 }));
        // The goal is the identity; the body is a quarter turn away from it.
        assert!(drive.apply(super::TargetCommand::RotTarget {
            rotation: [0.0, 0.0, 0.0, 1.0]
        }));
        let quarter = super::TargetPose {
            position: [0.0; 3],
            velocity: [0.0; 3],
            angular: [0.0; 3],
            rotation: [
                0.0,
                0.0,
                std::f32::consts::FRAC_1_SQRT_2,
                std::f32::consts::FRAC_1_SQRT_2,
            ],
            awake: true,
        };
        let mut write = super::TargetWrite::default();
        assert!(drive.prepare_angular(quarter, false, false, &mut write));
        assert!(!write.wake, "an awake body is not woken");
        // A collision slice would have consumed the reset the spring was given.
        drive.ang.reset_angular = false;

        let mut asleep = quarter;
        asleep.awake = false;
        let mut write = super::TargetWrite::default();
        assert!(drive.prepare_angular(asleep, false, false, &mut write));
        assert!(write.wake, "an asleep body away from its goal is woken");
        assert!(
            drive.ang.reset_angular,
            "and the spring starts again from the body"
        );
        assert!(drive.plan_angular, "and the plan acts");
        assert!(drive.ang_acting, "with the controller owning the spin");
    }

    /// A body asleep on its target is woken by either a changed request or a
    /// spin a script wrote: the asleep-at-its-target branch needs the request
    /// unchanged and no written spin (`JoltPrim.AngularTarget.cs` 204–207), so
    /// either one acts on the body even though it already sits inside the hold
    /// angle. The test drives `prepare`, the real path, so the setters' mark
    /// and the step's exchange of it are pinned with the branch. The recorded
    /// box is awake in all 157 samples, so the branch is pinned here.
    #[test]
    fn a_changed_request_or_a_written_spin_wakes_an_asleep_body() {
        let mut drive = super::TargetDrive::new(settings(HoverMeasure::Ground, 250.0));
        assert!(drive.apply(super::TargetCommand::SecondLife));
        assert!(drive.apply(super::TargetCommand::RotActive { active: true }));
        assert!(drive.apply(super::TargetCommand::RotStrength { strength: 0.3 }));
        assert!(drive.apply(super::TargetCommand::RotTarget {
            rotation: [0.0, 0.0, 0.0, 1.0]
        }));
        let on_goal = super::TargetPose {
            position: [0.0; 3],
            velocity: [0.0; 3],
            angular: [0.0; 3],
            rotation: [0.0, 0.0, 0.0, 1.0],
            awake: false,
        };
        // The Rot* setters marked the request changed and `prepare` exchanges
        // the mark: the asleep body on its goal wakes to act on the request,
        // at the strength the setter stored.
        let write = drive.prepare(on_goal);
        assert!(write.wake, "a changed request wakes the asleep body");
        assert!(
            drive.ang.reset_angular,
            "and the spring starts again from the body"
        );
        assert!(drive.plan_angular, "and the plan acts");
        assert_eq!(
            drive.plan_strength.to_bits(),
            0.3f32.to_bits(),
            "at the stored request's strength"
        );
        assert!(drive.ang_acting, "with the controller owning the spin");
        // The heartbeat after it finds the request unchanged and the body
        // asleep on its goal, and leaves it there.
        let write = drive.prepare(on_goal);
        assert!(
            !write.wake,
            "an unchanged request leaves a body asleep on its target"
        );
        assert!(!drive.plan_angular, "and the plan stays off");
        // A spin a script wrote marks the flag `prepare` exchanges the same
        // way: the body wakes again even with the request unchanged. A
        // collision slice would have consumed the reset the spring was given,
        // so it is cleared before this call.
        drive.mark_spun();
        drive.ang.reset_angular = false;
        let write = drive.prepare(on_goal);
        assert!(write.wake, "a written spin wakes the asleep body");
        assert!(
            drive.ang.reset_angular,
            "and the spring starts again from the body"
        );
    }

    /// A body a move or a hover holds asleep inside its linear tolerance still
    /// steps its rotation law. `PrepareLinearTargets` returns at
    /// `JoltPrim.Targets.cs` 302–306 without writing `plan.Move` or
    /// `plan.Hover` and without clearing `plan.Angular`, and `StepTargets` arms
    /// on any of the three (186–201), so `OnStep` runs the rotation law on that
    /// same heartbeat (`BasicForcesStepProvider.cs` 225 and 315–316). The
    /// rotation setters mark `_apidChanged` and a script spin marks
    /// `_apidSpunByScript`; neither is `_targetsChanged`, so a new request or a
    /// written spin on a body asleep at its move or hover target reaches that
    /// return with the plan set. The recording is an air box with no linear
    /// target and no sleep, so its replay cannot see the arm, and neither can
    /// the wake tests above, which have no move or hover.
    #[test]
    fn a_held_asleep_body_still_steps_its_rotation_law() {
        // A move holds the body at (1, 2, 3), and the pose is exactly there.
        let mut drive = super::TargetDrive::new(settings(HoverMeasure::Ground, 250.0));
        assert!(drive.apply(super::TargetCommand::SecondLife));
        assert!(drive.apply(super::TargetCommand::Move {
            target: [1.0, 2.0, 3.0],
            tau: 1.0,
        }));
        let held = super::TargetPose {
            position: [1.0, 2.0, 3.0],
            velocity: [0.0; 3],
            angular: [0.0; 3],
            rotation: [0.0, 0.0, 0.0, 1.0],
            awake: false,
        };
        // The first heartbeat carries the move's own changed mark: the body
        // wakes on it and the move law runs, as the pin's does.
        let write = drive.prepare(held);
        assert!(write.wake, "the move wakes the asleep body");
        assert!(drive.armed(), "and that heartbeat arms");
        // The body settles back asleep on its target and a new rotation request
        // arrives: the goal is the identity and the body is a quarter turn away,
        // far outside the 0.0035 rad hold.
        let quarter = super::TargetPose {
            rotation: [
                0.0,
                0.0,
                std::f32::consts::FRAC_1_SQRT_2,
                std::f32::consts::FRAC_1_SQRT_2,
            ],
            ..held
        };
        assert!(drive.apply(super::TargetCommand::RotActive { active: true }));
        assert!(drive.apply(super::TargetCommand::RotStrength { strength: 0.3 }));
        assert!(drive.apply(super::TargetCommand::RotTarget {
            rotation: [0.0, 0.0, 0.0, 1.0]
        }));
        let write = drive.prepare(quarter);
        assert!(write.wake, "the rotation request wakes the asleep body");
        assert!(
            !drive.flags().move_on && !drive.flags().hover,
            "and the linear law does not run"
        );
        assert!(drive.plan_angular, "the rotation plan acts");
        assert!(
            drive.armed(),
            "so the heartbeat arms on `plan.Angular` alone"
        );
        // The slice is the look-at's: a spin toward the goal, no linear write.
        let slice = drive.on_slice(quarter, 1.0 / 45.0);
        assert_ne!(
            slice.angular.expect("the look-at commands a spin"),
            [0.0; 3],
            "and the quarter turn is not zero"
        );
        assert!(slice.velocity.is_none(), "the move law stays off");
        assert!(slice.gravity.is_none(), "and no gravity is written");

        // A hover holds the same way, and a spin a script wrote reaches the same
        // return: the body is asleep 2 m over the ground, on its hover height
        // and a quarter turn from the goal.
        let mut hover = super::TargetDrive::new(settings(HoverMeasure::Ground, 250.0));
        assert!(hover.apply(super::TargetCommand::SecondLife));
        assert!(hover.apply(super::TargetCommand::Hover {
            height: 2.0,
            tau: 1.0,
            repel: false,
            water: None,
        }));
        assert!(hover.apply(super::TargetCommand::RotActive { active: true }));
        assert!(hover.apply(super::TargetCommand::RotStrength { strength: 0.3 }));
        assert!(hover.apply(super::TargetCommand::RotTarget {
            rotation: [0.0, 0.0, 0.0, 1.0]
        }));
        let over_ground = super::TargetPose {
            position: [0.0, 0.0, 12.0],
            velocity: [0.0; 3],
            angular: [0.0; 3],
            rotation: quarter.rotation,
            awake: false,
        };
        let write = hover.prepare(over_ground);
        assert!(write.wake, "the hover wakes the asleep body");
        assert!(hover.armed(), "and that heartbeat arms");
        // The next heartbeat finds no changed mark: the spin a script wrote is
        // what wakes the body again.
        hover.mark_spun();
        let write = hover.prepare(over_ground);
        assert!(write.wake, "a written spin wakes the asleep body");
        assert!(
            !hover.flags().move_on && !hover.flags().hover,
            "and the linear law does not run"
        );
        assert!(hover.plan_angular, "the rotation plan acts");
        assert!(hover.armed(), "so the heartbeat arms on the plan");
        let slice = hover.on_slice(over_ground, 1.0 / 45.0);
        assert_ne!(
            slice.angular.expect("the look-at commands a spin"),
            [0.0; 3],
            "and the spring turns the body"
        );

        // The arm is conditional on the plan: a body asleep on its move target
        // with no rotation request plans nothing, and `StepTargets` detaches
        // (186–201), so the heartbeat takes the plain integrate path as before.
        let mut idle = super::TargetDrive::new(settings(HoverMeasure::Ground, 250.0));
        assert!(idle.apply(super::TargetCommand::SecondLife));
        assert!(idle.apply(super::TargetCommand::Move {
            target: [1.0, 2.0, 3.0],
            tau: 1.0,
        }));
        assert!(idle.prepare(held).wake, "the move wakes the asleep body");
        let write = idle.prepare(held);
        assert!(!write.wake, "an unchanged request leaves it asleep");
        assert!(!idle.flags().move_on, "the linear law does not run");
        assert!(!idle.armed(), "and with no rotation request nothing arms");
    }

    /// A body with a move and a look-at takes both on one heartbeat. `OnStep`
    /// runs the linear law and then the rotation one in both modes
    /// (`BasicForcesStepProvider.cs` 219–227), and `on_slice` keeps the rotation
    /// branch a second `if` beside the linear chain for that reason. No other
    /// test in the crate drives both plans: the recording's air box carries no
    /// linear target, the asleep arm above asserts the linear law stays off, and
    /// `a_switched_off_request_is_not_stepped` runs the move with the rotation
    /// plan off — so folding the rotation branch into the `else if` chain, which
    /// would silently drop the look-at whenever a move or a hover acts, leaves
    /// every one of them green.
    #[test]
    fn a_body_with_a_move_and_a_look_at_takes_both() {
        // Awake, away from the move target and a quarter turn from the goal, so
        // the linear law commands a velocity and the rotation law a spin.
        let mut drive = super::TargetDrive::new(settings(HoverMeasure::Ground, 250.0));
        assert!(drive.apply(super::TargetCommand::SecondLife));
        assert!(drive.apply(super::TargetCommand::Move {
            target: [1.0, 2.0, 3.0],
            tau: 1.0,
        }));
        assert!(drive.apply(super::TargetCommand::RotActive { active: true }));
        assert!(drive.apply(super::TargetCommand::RotStrength { strength: 0.3 }));
        assert!(drive.apply(super::TargetCommand::RotTarget {
            rotation: [0.0, 0.0, 0.0, 1.0],
        }));
        let pose = super::TargetPose {
            position: [0.0, 0.0, 0.0],
            velocity: [0.0; 3],
            angular: [0.0; 3],
            // A quarter turn from the goal the request below names, so the
            // spring has an error to answer.
            rotation: [
                0.0,
                0.0,
                std::f32::consts::FRAC_1_SQRT_2,
                std::f32::consts::FRAC_1_SQRT_2,
            ],
            awake: true,
        };
        let write = drive.prepare(pose);
        assert!(!write.wake, "an awake body is not woken");
        assert!(drive.flags().move_on, "the move law acts");
        assert!(drive.plan_angular, "and the rotation plan acts too");
        let slice = drive.on_slice(pose, 1.0 / 45.0);
        assert!(
            slice.velocity.is_some(),
            "the move law writes a velocity on the same heartbeat"
        );
        assert_ne!(
            slice.angular.expect("the look-at commands a spin"),
            [0.0; 3],
            "and the quarter turn is not zero"
        );

        // A hover is the other arm of the chain, and takes the pair the same
        // way: the rotation branch must stay outside it.
        let mut hover = super::TargetDrive::new(settings(HoverMeasure::Ground, 250.0));
        assert!(hover.apply(super::TargetCommand::SecondLife));
        assert!(hover.apply(super::TargetCommand::Hover {
            height: 2.0,
            tau: 1.0,
            repel: false,
            water: None,
        }));
        assert!(hover.apply(super::TargetCommand::RotActive { active: true }));
        assert!(hover.apply(super::TargetCommand::RotStrength { strength: 0.3 }));
        assert!(hover.apply(super::TargetCommand::RotTarget {
            rotation: [0.0, 0.0, 0.0, 1.0],
        }));
        let over = super::TargetPose {
            position: [0.0, 0.0, 12.0],
            ..pose
        };
        let held = hover.prepare(over);
        assert!(!held.wake, "and that body is awake too");
        assert!(hover.flags().hover, "the hover law acts");
        assert!(hover.plan_angular, "and the rotation plan acts too");
        let slice = hover.on_slice(over, 1.0 / 45.0);
        assert!(
            slice.velocity.is_some(),
            "the hover law writes a velocity on the same heartbeat"
        );
        assert_ne!(
            slice.angular.expect("the look-at commands a spin"),
            [0.0; 3],
            "and the spring turns the body"
        );
    }

    /// The rotation look-at on one air box, replayed from `angular-target.txt`
    /// (P3.48). Every sample is compared bit for bit, as the move and hover
    /// trajectory above is; the row's own criteria are then read off the same
    /// trace, which the loop has proved is the Rust one: the 90 degree spring
    /// against the critically damped rule, the cancelled command exact at the
    /// seam, the strength under the minimum acting nothing and keeping the
    /// request, the InWorldz law stopping inside its tolerance, the Halcyon
    /// clamp at a strength and damping outside its bounds, the spring's
    /// timescale at a damping that clamps above the strength and at a strength
    /// the timescale takes unclamped, and the spin a script wrote given back.
    #[test]
    fn a_body_follows_the_pinned_rotation_trajectory() {
        let path = concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../fixtures/jolt-record/angular-target.txt"
        );
        let text = std::fs::read_to_string(path).expect("angular target fixture");
        assert!(text.len() < 65_536, "angular target fixture is too large");
        assert!(text.starts_with("format 1\n"));
        assert!(text.contains("channel harness\n"));
        assert!(text.contains("scenario angular-target\n"));
        assert!(text.contains("terrain not_off_grid\n"));
        assert!(text.contains("vehicle not_used\n"));
        assert!(text.contains("native stepped\n"));
        let lines: Vec<&str> = text.lines().collect();
        // The clamp phases took the fixture from 1472 lines to 1933; the bound
        // keeps a wrong file from being read whole, not the phase count.
        assert!(
            lines.len() <= 2048,
            "angular target fixture has too many lines"
        );

        let heartbeat = hex1(word(&text, "heartbeat "));
        let collision_steps: u32 = word(&text, "collision_steps ").parse().expect("steps");
        assert!((1..=MAX_SLICES).contains(&collision_steps));
        let gravity = hex3(word(&text, "gravity "));
        let linear_damping = hex1(word(&text, "linear_damping "));
        let angular_damping = hex1(word(&text, "angular_damping "));
        let max_linear = hex1(word(&text, "max_linear_speed "));
        let max_angular = hex1(word(&text, "max_angular_speed "));
        let script_gravity = hex1(word(&text, "script_gravity "));
        let ground = hex1(word(&text, "ground "));
        let water = hex1(word(&text, "water "));
        let start = hex3(word(&text, "start "));
        let half = hex3(word(&text, "half "));
        // An air box: buoyancy 1 cancels its weight, so it never reaches the ground
        // and the run is the plan's free-flight channel.
        assert_eq!(
            script_gravity.to_bits(),
            0.0f32.to_bits(),
            "the box is an air box"
        );

        let phases = angular_phases_of(&lines);
        let samples = angular_samples_of(&lines);
        let scripted: u32 = phases.iter().map(|phase| phase.steps).sum();
        assert_eq!(scripted as usize, samples.len());

        let ini = format!(
            "[Startup]\nphysics = Jolt\n[Jolt]\nGravity = {z}\nCollisionSteps = {steps}\nPrimLinearDamping = {linear}\nPrimAngularDamping = {angular}\nPhysicsStepRate = 0\n",
            z = gravity[2],
            steps = collision_steps,
            linear = linear_damping,
            angular = angular_damping,
        );
        let config = ferroan_config::Config::parse(&ini).expect("ini");
        let physics = Physics::start(&config, heartbeat).expect("physics");
        assert_eq!(
            physics.effective_rate(),
            0.0,
            "rate 0 is one step per heartbeat"
        );
        physics
            .create_placed(PlacedBody {
                flags: FlagBody {
                    physical: true,
                    phantom: false,
                    volume_detect: false,
                    selected: false,
                    kinematic: false,
                },
                position: start,
                half,
            })
            .expect("insert");
        // `actor.Buoyancy = 1f` before the first look-at, which is what writes the
        // script gravity factor. Nothing else here touches it: neither rotation law
        // calls `SetGravity`, so the body keeps the factor for the whole run.
        assert!(
            physics
                .set_placed_gravity(0, script_gravity)
                .expect("gravity write"),
            "gravity"
        );
        assert!(
            physics
                .arm_target(
                    0,
                    TargetSettings {
                        ground,
                        span: super::GroundSpan::flat(),
                        water,
                        script_gravity,
                        max_linear_speed: max_linear,
                        linear_damping,
                        angular_damping,
                        max_angular_speed: max_angular,
                        measure: HoverMeasure::Ground,
                        volume_detect: false,
                    },
                )
                .expect("arm"),
            "arm"
        );

        let mut index = 0usize;
        for phase in &phases {
            assert!(
                index + phase.steps as usize <= samples.len(),
                "phase {} overruns the samples",
                phase.name
            );
            for step in 0..phase.steps {
                if step == 0 {
                    // The script's spin is written before the request that gives it
                    // back, as the fixture's phase writes it.
                    if let Some(angular) = phase.spin {
                        assert!(
                            physics.set_placed_angular(0, angular).expect("spin write"),
                            "spin"
                        );
                    }
                    for command in &phase.commands {
                        assert!(
                            physics.command_target(0, *command).expect("command"),
                            "apply {}",
                            phase.name
                        );
                    }
                }
                let stepped = physics.heartbeat(f64::from(heartbeat)).expect("heartbeat");
                assert_eq!(stepped.count, 1, "one backend step");
                let got = &physics.placed_views().expect("views")[0];
                let gravity_factor = physics.placed_gravity(0).expect("gravity").expect("factor");
                let flags = physics.target_flags(0).expect("flags");
                let want = &samples[index];
                assert_eq!(want.phase, phase.name, "sample {index} phase");
                same_triple(
                    &format!("sample {index} position"),
                    got.position,
                    want.position,
                );
                same_triple(
                    &format!("sample {index} velocity"),
                    got.velocity,
                    want.velocity,
                );
                same_triple(
                    &format!("sample {index} angular"),
                    got.angular,
                    want.angular,
                );
                same_quad(
                    &format!("sample {index} rotation"),
                    got.rotation,
                    want.rotation,
                );
                same_bits(
                    &format!("sample {index} gravity"),
                    gravity_factor,
                    want.gravity,
                );
                assert_eq!(got.awake, want.awake, "sample {index} awake");
                assert_eq!(flags.move_on, want.move_on, "sample {index} move");
                assert_eq!(flags.hover, want.hover, "sample {index} hover");
                assert_eq!(flags.grab, want.grab, "sample {index} grab");
                assert_eq!(flags.angular, want.angular_on, "sample {index} rot_acting");
                assert_eq!(flags.inworldz, want.inworldz, "sample {index} inworldz");
                index += 1;
            }
        }
        assert_eq!(index, samples.len(), "every sample was stepped");
        drop(physics);

        let of_phase = |name: &str| -> Vec<&AngularSample> {
            samples
                .iter()
                .filter(|sample| sample.phase == name)
                .collect()
        };
        let goal_of = |name: &str| -> [f32; 4] {
            phases
                .iter()
                .find(|phase| phase.name == name)
                .and_then(|phase| phase.goal)
                .unwrap_or_else(|| panic!("phase {name} carries no goal"))
        };

        // Free flight: the box never moves, never speeds up, keeps its script
        // gravity factor and stays awake, as the air box in the recording does.
        for (index, sample) in samples.iter().enumerate() {
            same_triple("the box moved", sample.position, start);
            same_triple("the box sped up", sample.velocity, [0.0; 3]);
            assert_eq!(
                sample.gravity.to_bits(),
                script_gravity.to_bits(),
                "sample {index} gravity factor"
            );
            assert!(sample.awake, "sample {index} slept");
        }

        // ---- the row's 90 degree rule (AngularTargetTests.cs 126-142) ----------
        let look = of_phase("look");
        assert_eq!(look.len(), 72, "the 90 degree spring ran 72 steps");
        let goal = goal_of("look");
        let timescale = hex1(
            word(&text, "phase look ")
                .split_whitespace()
                .nth(5)
                .expect("strength"),
        );
        assert_eq!(timescale, 0.2, "the spring's timescale is its strength");
        // The k-th sample of a phase sits one step after the command, so its time
        // is (k + 1) heartbeats; the rule is read at the sample's own time, as the
        // pin's test reads it.
        for x in [1.0f32, 2.0, 4.0] {
            let asked = x * timescale;
            let step = (asked / heartbeat).round() as usize;
            assert!(
                (step as f32 * heartbeat - asked).abs() < 1.0e-6,
                "the rule's {asked} is not a sample time"
            );
            assert!(
                step >= 1 && step <= look.len(),
                "the rule's step {step} has no sample"
            );
            let seconds = step as f32 * heartbeat;
            let expected = left_error(90.0, timescale, seconds);
            let left = angle_degrees(look[step - 1].rotation, goal);
            assert!(
                (left - expected).abs() <= 3.0,
                "at t {seconds:.3} {left:.1} degrees are left, the rule says {expected:.1}"
            );
        }
        let identity = [0.0f32, 0.0, 0.0, 1.0];
        let mut turned = 0.0f32;
        let mut past = 0.0f32;
        let mut back = 0.0f32;
        let mut previous: Option<f32> = None;
        for sample in &look {
            let turn = angle_degrees(identity, sample.rotation);
            past = past.max(turn);
            if let Some(before) = previous {
                back = back.max(before - turn);
            }
            previous = Some(turn);
            turned = turn;
        }
        assert!(past <= 90.5, "passed the target: {past:.1} degrees");
        assert!(back <= 0.3, "turned back by {back:.1} degrees");
        // The final error, and every sample from 1.6 s on, is under two degrees.
        let final_error = angle_degrees(look[look.len() - 1].rotation, goal);
        assert!(
            final_error < 2.0,
            "{final_error:.2} degrees from the target at the end"
        );
        for (step, sample) in look.iter().enumerate() {
            if (step as f32 + 1.0) * heartbeat >= 1.6 {
                assert!(
                    angle_degrees(sample.rotation, goal) < 2.0,
                    "left the target at t {:.2}",
                    (step as f32 + 1.0) * heartbeat
                );
            }
        }
        assert!(
            turned > 89.0,
            "the body never reached the target: {turned:.1}"
        );

        // ---- the cancellation, exact at the seam -------------------------------
        let cancel = of_phase("cancel");
        assert_eq!(cancel.len(), 4);
        for sample in &cancel {
            assert_eq!(
                sample.angular.map(f32::to_bits),
                [0u32; 3],
                "the spin was not ended"
            );
            assert!(!sample.angular_on, "the cancelled command still acts");
            assert!(
                !sample.move_on && !sample.hover && !sample.grab,
                "a linear law acted"
            );
        }
        assert_eq!(
            cancel[0].rotation,
            look[look.len() - 1].rotation,
            "the cancel moved the body"
        );
        for pair in cancel.windows(2) {
            assert_eq!(
                pair[0].rotation, pair[1].rotation,
                "the cancel moved the body"
            );
        }

        // ---- a strength under the minimum acts nothing and keeps the request ----
        let weak = of_phase("weak");
        assert_eq!(weak.len(), 6);
        let weak_goal = goal_of("weak");
        assert_eq!(weak_goal, identity, "the kept request is the identity");
        for sample in &weak {
            assert!(!sample.angular_on, "the weak request acted");
            assert_eq!(
                sample.angular.map(f32::to_bits),
                [0u32; 3],
                "the weak request spun the body"
            );
        }
        for pair in weak.windows(2) {
            assert_eq!(
                pair[0].rotation, pair[1].rotation,
                "the weak request moved the body"
            );
        }

        // ---- the kept request starts at the raised strength --------------------
        let strong = of_phase("strong");
        assert_eq!(strong.len(), 16);
        assert!(
            strong.iter().all(|sample| sample.angular_on),
            "the kept request did not act"
        );
        assert!(
            strong.iter().all(|sample| sample.angular[2] < 0.0),
            "the body turned away from its kept target"
        );
        let far = angle_degrees(strong[0].rotation, weak_goal);
        let near = angle_degrees(strong[strong.len() - 1].rotation, weak_goal);
        assert!(
            near < far,
            "the kept request did not close: {far:.1} then {near:.1}"
        );

        // ---- the InWorldz law acts at once and stops inside its tolerance ------
        let halcyon = of_phase("halcyon");
        assert_eq!(halcyon.len(), 12);
        let halcyon_goal = goal_of("halcyon");
        assert!(
            halcyon
                .iter()
                .all(|sample| sample.angular_on && sample.inworldz)
        );
        let closing: Vec<f32> = halcyon
            .iter()
            .map(|sample| angle_degrees(sample.rotation, halcyon_goal))
            .collect();
        assert!(
            closing.windows(2).all(|pair| pair[1] <= pair[0] + 1.0e-3),
            "the Halcyon law did not close: {closing:?}"
        );
        assert!(
            closing[closing.len() - 1] < 1.0,
            "the law stopped outside AtRotTolerance: {}",
            closing[closing.len() - 1]
        );
        assert_eq!(
            halcyon[halcyon.len() - 1].angular.map(f32::to_bits),
            [0u32; 3],
            "the law did not set zero inside its tolerance"
        );
        assert_eq!(
            halcyon[halcyon.len() - 1].rotation,
            halcyon[halcyon.len() - 2].rotation,
            "the body crept inside its tolerance"
        );

        // ---- the Halcyon clamp at an out-of-range request -----------------------
        // The phase above settled at 89.1 degrees. This one asks for 85 at a
        // strength of 2.0 and a damping of 0.01, both outside ClampRotLookAt's
        // 0.1..1 and 0.1..100 (HalcyonBasicForces.cs 262-266), so the law runs
        // at the clamped 1.0 and 0.1 and closes the 4 degree turn-back inside
        // AtRotTolerance, the tail frozen with the spin at zero.
        let clamp = of_phase("halcyon-clamp");
        assert_eq!(clamp.len(), 12);
        let clamp_phase = phases
            .iter()
            .find(|phase| phase.name == "halcyon-clamp")
            .expect("the clamp phase");
        assert_eq!(
            (clamp_phase.strength, clamp_phase.damping),
            (Some(2.0), Some(0.01)),
            "the fixture does not drive the law out of range"
        );
        let clamp_goal = goal_of("halcyon-clamp");
        assert!(
            clamp
                .iter()
                .all(|sample| sample.angular_on && sample.inworldz)
        );
        let clamped: Vec<f32> = clamp
            .iter()
            .map(|sample| angle_degrees(sample.rotation, clamp_goal))
            .collect();
        assert!(
            clamped[0] > 2.0,
            "the turn-back the clamp closes is too small to show: {}",
            clamped[0]
        );
        assert!(
            clamped.windows(2).all(|pair| pair[1] <= pair[0] + 1.0e-3),
            "the clamped law did not close: {clamped:?}"
        );
        assert!(
            clamped[clamped.len() - 1] < 1.0,
            "the clamped law stopped outside AtRotTolerance: {}",
            clamped[clamped.len() - 1]
        );
        assert_eq!(
            clamp[clamp.len() - 1].angular.map(f32::to_bits),
            [0u32; 3],
            "the clamped law did not set zero inside its tolerance"
        );
        assert_eq!(
            clamp[clamp.len() - 1].rotation,
            clamp[clamp.len() - 2].rotation,
            "the body crept inside its tolerance"
        );

        // ---- the spring's timescale at a clamped damping above the strength -----
        // The mode switch back to Second Life resumes the spring from the
        // virtual state the strong phase left: ten degrees behind the body and
        // inside ResyncAngle, so the spring runs from it, and the mode sample
        // carries the transient the pin produces, the command held at
        // MaxAngularSpeed while the body falls from 86 degrees toward the
        // identity. The spring-clamp phase starts in that spin and bleeds it
        // at the clamped damping's timescale, max(0.2, clamp(5.0, 0, 1)) = 1.0
        // (BasicForcesStepProvider.cs 448), five times the 90 degree look-at's.
        let spring = of_phase("spring-clamp");
        assert_eq!(spring.len(), 12);
        let spring_phase = phases
            .iter()
            .find(|phase| phase.name == "spring-clamp")
            .expect("the spring-clamp phase");
        assert_eq!(
            (spring_phase.strength, spring_phase.damping),
            (Some(0.2), Some(5.0)),
            "the fixture does not set the strength under the clamped damping"
        );
        assert_eq!(
            goal_of("spring-clamp"),
            identity,
            "the spring turns back to the identity"
        );
        assert!(
            spring
                .iter()
                .all(|sample| sample.angular_on && !sample.inworldz)
        );
        let spun: Vec<f32> = spring
            .iter()
            .map(|sample| sample.angular[2].abs())
            .collect();
        assert!(
            spun[0] > 40.0,
            "the phase did not start in the mode-switch spin: {}",
            spun[0]
        );
        assert!(
            spun.windows(2).all(|pair| pair[1] <= pair[0] + 1.0e-4),
            "the spring did not bleed the spin monotonically: {spun:?}"
        );
        let bled = spun[0] - spun[spring.len() - 1];
        assert!(
            bled > 15.0,
            "the clamped-damping spring barely bled the spin: {bled}"
        );

        // ---- the timescale takes an unclamped strength ---------------------------
        // The same damping under a strength of 2.0: the clamped 1.0 is below the
        // strength, so the timescale is the strength itself, twice the phase
        // above's, and the spin bleeds off about three times slower over the
        // same twelve samples.
        let uncapped = of_phase("spring-uncapped");
        assert_eq!(uncapped.len(), 12);
        let uncapped_phase = phases
            .iter()
            .find(|phase| phase.name == "spring-uncapped")
            .expect("the spring-uncapped phase");
        assert_eq!(
            (uncapped_phase.strength, uncapped_phase.damping),
            (Some(2.0), Some(5.0)),
            "the fixture does not set the strength above the clamped damping"
        );
        assert_eq!(
            goal_of("spring-uncapped"),
            identity,
            "the spring turns back to the identity"
        );
        assert!(
            uncapped
                .iter()
                .all(|sample| sample.angular_on && !sample.inworldz)
        );
        let slower: Vec<f32> = uncapped
            .iter()
            .map(|sample| sample.angular[2].abs())
            .collect();
        assert!(
            slower.windows(2).all(|pair| pair[1] <= pair[0] + 1.0e-4),
            "the softer spring did not bleed the spin monotonically: {slower:?}"
        );
        let slower_bled = slower[0] - slower[uncapped.len() - 1];
        assert!(
            bled > 2.5 * slower_bled,
            "the timescales did not separate the two phases: {bled} against {slower_bled}"
        );
        for pair in spring.windows(2) {
            assert_ne!(
                pair[0].rotation, pair[1].rotation,
                "the body stopped turning"
            );
        }
        for pair in uncapped.windows(2) {
            assert_ne!(
                pair[0].rotation, pair[1].rotation,
                "the body stopped turning"
            );
        }

        // ---- the spin a script wrote is given back -----------------------------
        let spin = of_phase("spin-off");
        assert_eq!(spin.len(), 6);
        assert!(!spin[0].angular_on, "the target still acts");
        let written = phases
            .iter()
            .find(|phase| phase.name == "spin-off")
            .and_then(|phase| phase.spin)
            .expect("the spin phase");
        assert_eq!(written[2], 2.0, "the fixture writes a 2 rad/s spin");
        for sample in &spin {
            assert!(
                sample.angular[2].abs() > 1.9,
                "the given-back spin was ended: {}",
                sample.angular[2]
            );
        }
        assert!(
            spin[spin.len() - 1].angular[2].abs() < spin[0].angular[2].abs(),
            "the given-back spin did not damp"
        );
        for pair in spin.windows(2) {
            assert_ne!(
                pair[0].rotation, pair[1].rotation,
                "the body stopped turning"
            );
        }
    }

    /// `Left(e0, T, t)` (`AngularTargetTests.cs` 106): the error a critically
    /// damped spring leaves at `t` from rest, `e0 (1 + x) e^-x` with `x = t / T`.
    fn left_error(e0: f32, timescale: f32, t: f32) -> f32 {
        let x = t / timescale;
        e0 * (1.0 + x) * (-x).exp()
    }

    /// The angle between two orientations, the short way, in degrees
    /// (`JoltPrim.AngularTarget.cs` 251-255).
    fn angle_degrees(a: [f32; 4], b: [f32; 4]) -> f32 {
        crate::angular_spring::angle_between(a, b).to_degrees()
    }

    fn same_bits(label: &str, got: f32, want: f32) {
        assert_eq!(
            got.to_bits(),
            want.to_bits(),
            "{label}: {got} against {want}"
        );
    }

    fn same_triple(label: &str, got: [f32; 3], want: [f32; 3]) {
        for axis in 0..3 {
            same_bits(&format!("{label}[{axis}]"), got[axis], want[axis]);
        }
    }

    fn same_quad(label: &str, got: [f32; 4], want: [f32; 4]) {
        for axis in 0..4 {
            same_bits(&format!("{label}[{axis}]"), got[axis], want[axis]);
        }
    }

    struct AngularPhase {
        name: &'static str,
        steps: u32,
        /// The commands the phase writes at its first step, in the order the
        /// script writes them.
        commands: Vec<TargetCommand>,
        /// A spin written on the body before those commands.
        spin: Option<[f32; 3]>,
        /// The orientation the request turns to, with its strength and damping,
        /// when the phase sets a look-at.
        goal: Option<[f32; 4]>,
        strength: Option<f32>,
        damping: Option<f32>,
    }

    struct AngularSample {
        phase: String,
        position: [f32; 3],
        velocity: [f32; 3],
        angular: [f32; 3],
        rotation: [f32; 4],
        gravity: f32,
        awake: bool,
        move_on: bool,
        hover: bool,
        grab: bool,
        angular_on: bool,
        inworldz: bool,
    }

    fn angular_phases_of(lines: &[&str]) -> Vec<AngularPhase> {
        let mut phases = Vec::new();
        for line in lines {
            let Some(rest) = line.strip_prefix("phase ") else {
                continue;
            };
            let (body, steps) = rest
                .rsplit_once(" steps ")
                .unwrap_or_else(|| panic!("phase {line}"));
            let steps: u32 = steps.parse().expect("phase steps");
            assert!((1..=MAX_STEPS).contains(&steps), "phase steps {steps}");
            let words: Vec<&str> = body.split_whitespace().collect();
            let name: &'static str = match words.first().copied() {
                Some("mode") => "mode",
                Some("wake") => "wake",
                Some("look") => "look",
                Some("cancel") => "cancel",
                Some("weak") => "weak",
                Some("strong") => "strong",
                Some("halcyon") => "halcyon",
                Some("halcyon-clamp") => "halcyon-clamp",
                Some("spring-clamp") => "spring-clamp",
                Some("spring-uncapped") => "spring-uncapped",
                Some("spin-off") => "spin-off",
                other => panic!("unknown phase {line} ({other:?})"),
            };
            let mut phase = AngularPhase {
                name,
                steps,
                commands: Vec::new(),
                spin: None,
                goal: None,
                strength: None,
                damping: None,
            };
            match name {
                "mode" => {
                    assert_eq!(words.len(), 2, "mode {body}");
                    phase.commands.push(match words[1] {
                        "SecondLife" => TargetCommand::SecondLife,
                        "InWorldz" => TargetCommand::InWorldz,
                        other => panic!("unknown mode {other}"),
                    });
                }
                "wake" => assert_eq!(words.len(), 1, "wake {body}"),
                "cancel" => {
                    assert_eq!(words.len(), 1, "cancel {body}");
                    phase
                        .commands
                        .push(TargetCommand::RotActive { active: false });
                }
                "look" | "weak" | "halcyon" | "halcyon-clamp" | "spring-clamp"
                | "spring-uncapped" => {
                    assert_eq!(words.len(), 9, "{name} {body}");
                    assert_eq!(words[5], "strength");
                    assert_eq!(words[7], "damping");
                    phase.goal = Some([
                        hex1(words[1]),
                        hex1(words[2]),
                        hex1(words[3]),
                        hex1(words[4]),
                    ]);
                    phase.commands.push(TargetCommand::RotTarget {
                        rotation: phase.goal.expect("the goal was just set"),
                    });
                    phase.strength = Some(hex1(words[6]));
                    phase.commands.push(TargetCommand::RotStrength {
                        strength: phase.strength.expect("the strength was just set"),
                    });
                    phase.damping = Some(hex1(words[8]));
                    phase.commands.push(TargetCommand::RotDamping {
                        damping: phase.damping.expect("the damping was just set"),
                    });
                    phase
                        .commands
                        .push(TargetCommand::RotActive { active: true });
                }
                "strong" => {
                    assert_eq!(words.len(), 2, "strong {body}");
                    phase.strength = Some(hex1(words[1]));
                    phase.commands.push(TargetCommand::RotStrength {
                        strength: phase.strength.expect("the strength was just set"),
                    });
                }
                "spin-off" => {
                    assert_eq!(words.len(), 4, "spin-off {body}");
                    phase.spin = Some([hex1(words[1]), hex1(words[2]), hex1(words[3])]);
                    phase
                        .commands
                        .push(TargetCommand::RotActive { active: false });
                }
                _ => unreachable!("every phase name is matched above"),
            }
            phases.push(phase);
            assert!(phases.len() <= MAX_PHASES, "too many phases");
        }
        assert!(!phases.is_empty());
        phases
    }

    fn angular_samples_of(lines: &[&str]) -> Vec<AngularSample> {
        let mut samples = Vec::new();
        let mut index = 0usize;
        while index < lines.len() {
            let Some(rest) = lines[index].strip_prefix("sample ") else {
                index += 1;
                continue;
            };
            let phase = rest
                .split_once(" phase ")
                .unwrap_or_else(|| panic!("sample {}", lines[index]))
                .1
                .to_string();
            let sample = AngularSample {
                phase,
                position: hex3(field(lines[index + 1], "position ")),
                velocity: hex3(field(lines[index + 2], "velocity ")),
                angular: hex3(field(lines[index + 3], "angular ")),
                rotation: hex4(field(lines[index + 4], "rotation ")),
                gravity: hex1(field(lines[index + 5], "gravity ")),
                awake: field(lines[index + 6], "awake ") == "1",
                move_on: field(lines[index + 7], "move ") == "1",
                hover: field(lines[index + 8], "hover ") == "1",
                grab: field(lines[index + 9], "grab ") == "1",
                angular_on: field(lines[index + 10], "rot_acting ") == "1",
                inworldz: field(lines[index + 11], "inworldz ") == "1",
            };
            samples.push(sample);
            assert!(samples.len() <= MAX_ANGULAR_SAMPLES, "too many samples");
            index += 12;
        }
        assert!(!samples.is_empty());
        samples
    }

    fn hex4(text: &str) -> [f32; 4] {
        let parts: Vec<&str> = text.split_whitespace().collect();
        assert_eq!(parts.len(), 4);
        [
            hex1(parts[0]),
            hex1(parts[1]),
            hex1(parts[2]),
            hex1(parts[3]),
        ]
    }

    struct Phase {
        name: &'static str,
        steps: u32,
        command: Option<TargetCommand>,
    }

    struct Sample {
        phase: String,
        position: [f32; 3],
        velocity: [f32; 3],
        angular: [f32; 3],
        gravity: f32,
        move_on: bool,
        hover: bool,
        grab: bool,
        inworldz: bool,
    }

    fn phases_of(lines: &[&str]) -> Vec<Phase> {
        let mut phases = Vec::new();
        for line in lines {
            let Some(rest) = line.strip_prefix("phase ") else {
                continue;
            };
            let (body, steps) = rest
                .rsplit_once(" steps ")
                .unwrap_or_else(|| panic!("phase {line}"));
            let steps: u32 = steps.parse().expect("phase steps");
            assert!((1..=MAX_STEPS).contains(&steps), "phase steps {steps}");
            let (name, command) = command_of(body);
            phases.push(Phase {
                name,
                steps,
                command,
            });
            assert!(phases.len() <= MAX_PHASES, "too many phases");
        }
        assert!(!phases.is_empty());
        phases
    }

    fn command_of(body: &str) -> (&'static str, Option<TargetCommand>) {
        if body == "wake" {
            return ("wake", None);
        }
        if body == "cancel" {
            return ("cancel", Some(TargetCommand::CancelMove));
        }
        if body == "grab" {
            return ("grab", Some(TargetCommand::Grab));
        }
        if body == "release" {
            return ("release", Some(TargetCommand::Release));
        }
        if body == "cancel-hover" {
            return ("cancel-hover", Some(TargetCommand::CancelHover));
        }
        if body == "mode InWorldz" {
            return ("mode", Some(TargetCommand::InWorldz));
        }
        if let Some(rest) = body.strip_prefix("spin ") {
            return (
                "spin",
                Some(TargetCommand::SpinGrab {
                    angular: hex3(rest),
                }),
            );
        }
        if let Some(rest) = body.strip_prefix("move ") {
            let parts: Vec<&str> = rest.split_whitespace().collect();
            assert_eq!(parts.len(), 5);
            assert_eq!(parts[3], "tau");
            return (
                "move",
                Some(TargetCommand::Move {
                    target: [hex1(parts[0]), hex1(parts[1]), hex1(parts[2])],
                    tau: hex1(parts[4]),
                }),
            );
        }
        if let Some(rest) = body.strip_prefix("hover ") {
            let parts: Vec<&str> = rest.split_whitespace().collect();
            assert!(parts.len() == 5 || parts.len() == 7, "hover {body}");
            assert_eq!(parts[1], "tau");
            assert_eq!(parts[3], "repel");
            let water = if parts.len() == 7 {
                assert_eq!(parts[5], "water");
                Some(hex1(parts[6]))
            } else {
                None
            };
            return (
                "hover",
                Some(TargetCommand::Hover {
                    height: hex1(parts[0]),
                    tau: hex1(parts[2]),
                    repel: parts[4] == "1",
                    water,
                }),
            );
        }
        if body == "mode SecondLife" {
            return ("mode", Some(TargetCommand::SecondLife));
        }
        panic!("unknown phase {body}");
    }

    fn samples_of(lines: &[&str]) -> Vec<Sample> {
        let mut samples = Vec::new();
        let mut index = 0usize;
        while index < lines.len() {
            let Some(rest) = lines[index].strip_prefix("sample ") else {
                index += 1;
                continue;
            };
            let phase = rest
                .split_once(" phase ")
                .unwrap_or_else(|| panic!("sample {}", lines[index]))
                .1
                .to_string();
            let position = hex3(field(lines[index + 1], "position "));
            let velocity = hex3(field(lines[index + 2], "velocity "));
            let angular = hex3(field(lines[index + 3], "angular "));
            let gravity = hex1(field(lines[index + 4], "gravity "));
            let move_on = field(lines[index + 5], "move ") == "1";
            let hover = field(lines[index + 6], "hover ") == "1";
            let grab = field(lines[index + 7], "grab ") == "1";
            let inworldz = field(lines[index + 8], "inworldz ") == "1";
            samples.push(Sample {
                phase,
                position,
                velocity,
                angular,
                gravity,
                move_on,
                hover,
                grab,
                inworldz,
            });
            assert!(samples.len() <= MAX_SAMPLES, "too many samples");
            index += 9;
        }
        samples
    }

    fn field<'a>(line: &'a str, name: &str) -> &'a str {
        line.strip_prefix(name)
            .unwrap_or_else(|| panic!("missing {name} in {line}"))
    }

    fn word<'a>(text: &'a str, name: &str) -> &'a str {
        text.lines()
            .find_map(|line| line.strip_prefix(name))
            .unwrap_or_else(|| panic!("missing {name}"))
    }

    fn hex1(text: &str) -> f32 {
        assert_eq!(text.len(), 8, "hex {text}");
        let bits = u32::from_str_radix(text, 16).unwrap_or_else(|_| panic!("hex {text}"));
        f32::from_bits(bits)
    }

    fn hex3(text: &str) -> [f32; 3] {
        let parts: Vec<&str> = text.split_whitespace().collect();
        assert_eq!(parts.len(), 3);
        [hex1(parts[0]), hex1(parts[1]), hex1(parts[2])]
    }
}
