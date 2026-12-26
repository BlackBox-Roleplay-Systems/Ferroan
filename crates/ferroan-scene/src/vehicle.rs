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
//     contributors may be used to endorse or promote products derived from this
//     software without specific prior written permission.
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

// Parts of this file come from the InWorldz Halcyon vehicle code, under the
// Halcyon notice above: InWorldz/InWorldz.PhysxPhysics/Vehicle/VehicleDynamics.cs
// (Halcyon commit 3125cc15fc) lines 84-85 (the mouselook and banking angle
// limits), 239-296 (the parameter ranges), 1710-1720 (the defaults) and
// 1806-1844 and 1886-1924 (the values of the two InWorldz vehicle types).
// Adapted 2026 by Legion Builds.
//
// Ported to Rust for Ferroan from
//   Source/OpenSim.Region.Framework/Scenes/SOPVehicle.cs
//   Source/OpenSim.Region.PhysicsModules.SharedBase/VehicleConstants.cs
//   Source/Phlox.ScriptEngine/LSLSystemAPI.cs
//   OpenSim-NGC/OpenSim-Tranquillity @ 7dbaf74dd6d4c520d31875b7e37a31fade29323a
// Ferroan changes: Copyright (c) 2026 Ferroan contributors,
// SPDX-License-Identifier: MIT

//! The vehicle parameter store a script writes (Q472, P4.G8.9).
//!
//! This is the **scene** store, `SOPVehicle` (`SOPVehicle.cs` 77-591), the one
//! `SceneObjectPart.m_vehicleParams` holds and `llGetVehicleFlags` reads
//! (`LSLSystemAPI.cs` 22346-22353). It is not the physics controller's store:
//! `ferroan_physics::VehicleParams` ports `VehicleController.cs`'s own
//! `Process*` methods, which clamp against the region's `VehicleSettings` and
//! branch on the behaviour mode, and this one clamps against the flat
//! `timestep = 0.01f` and the per-parameter ranges above with neither. The pin
//! keeps both and writes both — `SceneObjectPart.SetVehicleType` and its three
//! siblings run the store below and then the actor
//! (`SceneObjectPart.cs` 3874-3960) — so a script's call lands here and the
//! frame hands the same call to the worker, as `PhysActor` takes it.
//!
//! The record is [`crate::payloads::Vehicle`], the shape the region store's
//! `Vehicle` column already carries: the same fields as `VehicleData`
//! (`VehicleConstants.cs` 191-265), running-state fields included.

use crate::payloads::Vehicle;

/// `VehicleFlag.NO_DEFLECTION_UP` (`VehicleConstants.cs` 165-190).
pub const NO_DEFLECTION_UP: i32 = 1;
/// `VehicleFlag.LIMIT_ROLL_ONLY`.
pub const LIMIT_ROLL_ONLY: i32 = 2;
/// `VehicleFlag.HOVER_WATER_ONLY`.
pub const HOVER_WATER_ONLY: i32 = 4;
/// `VehicleFlag.HOVER_TERRAIN_ONLY`.
pub const HOVER_TERRAIN_ONLY: i32 = 8;
/// `VehicleFlag.HOVER_GLOBAL_HEIGHT`.
pub const HOVER_GLOBAL_HEIGHT: i32 = 16;
/// `VehicleFlag.HOVER_UP_ONLY`.
pub const HOVER_UP_ONLY: i32 = 32;
/// `VehicleFlag.LIMIT_MOTOR_UP`.
pub const LIMIT_MOTOR_UP: i32 = 64;
/// `VehicleFlag.REACT_TO_CURRENTS`, InWorldz's.
pub const REACT_TO_CURRENTS: i32 = 0x1_0000;
/// `VehicleFlag.REACT_TO_WIND`, InWorldz's.
pub const REACT_TO_WIND: i32 = 0x2_0000;
/// `VehicleFlag.LIMIT_MOTOR_DOWN`, InWorldz's.
pub const LIMIT_MOTOR_DOWN: i32 = 0x4_0000;
/// `VehicleFlag.TORQUE_WORLD_Z`, InWorldz's.
pub const TORQUE_WORLD_Z: i32 = 0x8_0000;

/// `Vehicle.TYPE_NONE`.
pub const TYPE_NONE: i32 = 0;
/// `Vehicle.TYPE_SLED`.
pub const TYPE_SLED: i32 = 1;
/// `Vehicle.TYPE_CAR`.
pub const TYPE_CAR: i32 = 2;
/// `Vehicle.TYPE_BOAT`.
pub const TYPE_BOAT: i32 = 3;
/// `Vehicle.TYPE_AIRPLANE`.
pub const TYPE_AIRPLANE: i32 = 4;
/// `Vehicle.TYPE_BALLOON`.
pub const TYPE_BALLOON: i32 = 5;
/// `Vehicle.TYPE_SAILBOAT`, InWorldz's.
pub const TYPE_SAILBOAT: i32 = 10_001;
/// `Vehicle.TYPE_MOTORCYCLE`, InWorldz's.
pub const TYPE_MOTORCYCLE: i32 = 10_002;

/// The vector parameter codes this module stores, from
/// `VehicleConstants.cs` 118-160 and 143-158.
const LINEAR_FRICTION_TIMESCALE: i32 = 16;
const ANGULAR_FRICTION_TIMESCALE: i32 = 17;
const LINEAR_MOTOR_DIRECTION: i32 = 18;
const ANGULAR_MOTOR_DIRECTION: i32 = 19;
const LINEAR_MOTOR_OFFSET: i32 = 20;
const HOVER_HEIGHT: i32 = 24;
const HOVER_EFFICIENCY: i32 = 25;
const HOVER_TIMESCALE: i32 = 26;
const BUOYANCY: i32 = 27;
const LINEAR_DEFLECTION_EFFICIENCY: i32 = 28;
const LINEAR_DEFLECTION_TIMESCALE: i32 = 29;
const LINEAR_MOTOR_TIMESCALE: i32 = 30;
const LINEAR_MOTOR_DECAY_TIMESCALE: i32 = 31;
const ANGULAR_DEFLECTION_EFFICIENCY: i32 = 32;
const ANGULAR_DEFLECTION_TIMESCALE: i32 = 33;
const ANGULAR_MOTOR_TIMESCALE: i32 = 34;
const ANGULAR_MOTOR_DECAY_TIMESCALE: i32 = 35;
const VERTICAL_ATTRACTION_EFFICIENCY: i32 = 36;
const VERTICAL_ATTRACTION_TIMESCALE: i32 = 37;
const BANKING_EFFICIENCY: i32 = 38;
const BANKING_MIX: i32 = 39;
const BANKING_TIMESCALE: i32 = 40;
const REFERENCE_FRAME: i32 = 44;
const MOUSELOOK_AZIMUTH: i32 = 11_001;
const MOUSELOOK_ALTITUDE: i32 = 11_002;
const BANKING_AZIMUTH: i32 = 11_003;
const DISABLE_MOTORS_ABOVE: i32 = 11_004;
const DISABLE_MOTORS_AFTER: i32 = 11_005;
const INVERTED_BANKING_MODIFIER: i32 = 11_006;
const LINEAR_WIND_EFFICIENCY: i32 = 12_001;
const ANGULAR_WIND_EFFICIENCY: i32 = 12_002;

/// `SOPVehicle.MouselookThreshold` (`SOPVehicle.cs` 87): `MathF.PI / 32`.
const MOUSELOOK_THRESHOLD: f32 = std::f32::consts::PI / 32.0;
/// `SOPVehicle.BankThreshold` (`SOPVehicle.cs` 88): `MathF.PI / 128`.
const BANK_THRESHOLD: f32 = std::f32::consts::PI / 128.0;
/// `SOPVehicle.MaxWindEfficiency` (`SOPVehicle.cs` 307).
const MAX_WIND_EFFICIENCY: f32 = 10.0;
/// The `timestep` every timescale case of the two `Process*VehicleParam`
/// bodies opens with: `float timestep = 0.01f` at `SOPVehicle.cs` 99 and 244.
const TIMESTEP: f32 = 0.01;
/// The angular motor direction cap: 2 rps (`SOPVehicle.cs` 219, 258).
const ANGULAR_MOTOR_CAP: f32 = 12.566;
/// The linear motor direction cap (`SOPVehicle.cs` 229, 270).
const LINEAR_MOTOR_CAP: f32 = 30.0;
/// The linear motor offset cap (`SOPVehicle.cs` 235, 276).
const LINEAR_MOTOR_OFFSET_CAP: f32 = 100.0;

/// `VehicleTypeValid` (`LSLSystemAPI.cs` 2550): the six shared types and
/// InWorldz's two.
#[must_use]
pub fn type_valid(code: i32) -> bool {
    (0..=5).contains(&code) || code == TYPE_SAILBOAT || code == TYPE_MOTORCYCLE
}

/// `VehicleFloatParamValid` (`LSLSystemAPI.cs` 2551-2552). Codes 30, 31, 34
/// and 35 are vector parameters and are refused here, and taken by
/// [`vector_param_valid`] there, because a vector parameter also takes a
/// single float for all three of its axes (`LSLSystemAPI.cs` 2573).
#[must_use]
pub fn float_param_valid(code: i32) -> bool {
    ((24..=40).contains(&code)
        && code != LINEAR_MOTOR_TIMESCALE
        && code != LINEAR_MOTOR_DECAY_TIMESCALE
        && code != ANGULAR_MOTOR_TIMESCALE
        && code != ANGULAR_MOTOR_DECAY_TIMESCALE)
        || (11_001..=11_006).contains(&code)
}

/// `VehicleVectorParamValid` (`LSLSystemAPI.cs` 2553-2554).
#[must_use]
pub fn vector_param_valid(code: i32) -> bool {
    (16..=20).contains(&code)
        || code == LINEAR_MOTOR_TIMESCALE
        || code == LINEAR_MOTOR_DECAY_TIMESCALE
        || code == ANGULAR_MOTOR_TIMESCALE
        || code == ANGULAR_MOTOR_DECAY_TIMESCALE
        || code == LINEAR_WIND_EFFICIENCY
        || code == ANGULAR_WIND_EFFICIENCY
}

/// `VehicleRotationParamValid` (`LSLSystemAPI.cs` 2555): the reference frame
/// alone.
#[must_use]
pub fn rotation_param_valid(code: i32) -> bool {
    code == REFERENCE_FRAME
}

/// A record as `SetVehicleType` builds one: a fresh `SOPVehicle`, whose
/// constructor runs `ProcessTypeChange(TYPE_NONE)` (`SOPVehicle.cs` 90-94),
/// with the script's type run over it (`SceneObjectPart.cs` 3887-3888). A type
/// the switch has no case for keeps the constructor's record and takes that
/// type's code, as the C# switch's missing default does.
#[must_use]
pub fn fresh(kind: i32) -> Vehicle {
    let mut record = Vehicle::blank();
    // The constructor's own row first (`SOPVehicle.cs` 90-94), then the
    // script's type (`SceneObjectPart.cs` 3887-3888). The order is not a
    // detail: a type row names only some of the record and leaves the rest at
    // whatever ran before it, and SLED names neither vertical attraction field,
    // so a sled carries the none row's 0 and 1000 there and not the record's
    // zeros. The replay's `type-sled` case measures it.
    process_type_change(&mut record, TYPE_NONE);
    process_type_change(&mut record, kind);
    record
}

/// `SOPVehicle.ProcessTypeChange` (`SOPVehicle.cs` 352-591): the motors, the
/// offset, the reference frame, the four per-axis timescales and the two wind
/// vectors go back to nothing, InWorldz's six parameters take their shared
/// defaults, then the type's own row.
pub fn process_type_change(record: &mut Vehicle, kind: i32) {
    record.linear_motor_direction = [0.0; 3];
    record.angular_motor_direction = [0.0; 3];
    record.linear_motor_offset = [0.0; 3];
    // `Quaternion.Identity` is (0, 0, 0, 1) in OpenMetaverse's x, y, z, w.
    record.reference_frame = [0.0, 0.0, 0.0, 1.0];
    record.linear_motor_timescale_axes = None;
    record.linear_motor_decay_timescale_axes = None;
    record.angular_motor_timescale_axes = None;
    record.angular_motor_decay_timescale_axes = None;
    record.linear_wind_efficiency = None;
    record.angular_wind_efficiency = None;

    // The defaults of InWorldz's parameters (`VehicleDynamics.cs` 1710-1720);
    // the types below that differ set theirs.
    record.mouselook_azimuth = std::f32::consts::PI / 4.0;
    record.mouselook_altitude = std::f32::consts::PI / 4.0;
    record.banking_azimuth = std::f32::consts::PI / 2.0;
    record.inverted_banking_modifier = 1.0;
    record.disable_motors_above = 0.0;
    record.disable_motors_after = 0.0;

    record.kind = kind;
    match kind {
        TYPE_NONE => {
            record.linear_friction_timescale = [1000.0; 3];
            record.angular_friction_timescale = [1000.0; 3];
            record.linear_motor_timescale = 1000.0;
            record.linear_motor_decay_timescale = 120.0;
            record.angular_motor_timescale = 1000.0;
            record.angular_motor_decay_timescale = 1000.0;
            record.hover_height = 0.0;
            record.hover_efficiency = 1.0;
            record.hover_timescale = 1000.0;
            record.buoyancy = 0.0;
            record.linear_deflection_efficiency = 0.0;
            record.linear_deflection_timescale = 1000.0;
            record.angular_deflection_efficiency = 0.0;
            record.angular_deflection_timescale = 1000.0;
            record.banking_efficiency = 0.0;
            record.banking_mix = 1.0;
            record.banking_timescale = 1000.0;
            record.vertical_attraction_efficiency = 0.0;
            record.vertical_attraction_timescale = 1000.0;
            // An assignment, not the `&=` and `|=` the other types run.
            record.flags = 0;
        }
        TYPE_SLED => {
            record.linear_friction_timescale = [30.0, 1.0, 1000.0];
            record.angular_friction_timescale = [1000.0; 3];
            record.linear_motor_timescale = 1000.0;
            record.linear_motor_decay_timescale = 120.0;
            record.angular_motor_timescale = 1000.0;
            record.angular_motor_decay_timescale = 120.0;
            record.hover_height = 0.0;
            record.hover_efficiency = 1.0;
            record.hover_timescale = 10.0;
            record.buoyancy = 0.0;
            record.linear_deflection_efficiency = 1.0;
            record.linear_deflection_timescale = 1.0;
            record.angular_deflection_efficiency = 0.0;
            record.angular_deflection_timescale = 1000.0;
            record.banking_efficiency = 0.0;
            record.banking_mix = 1.0;
            record.banking_timescale = 10.0;
            record.flags &=
                !(HOVER_WATER_ONLY | HOVER_TERRAIN_ONLY | HOVER_GLOBAL_HEIGHT | HOVER_UP_ONLY);
            record.flags |= NO_DEFLECTION_UP | LIMIT_ROLL_ONLY | LIMIT_MOTOR_UP;
        }
        TYPE_CAR => {
            record.linear_friction_timescale = [100.0, 2.0, 1000.0];
            record.angular_friction_timescale = [1000.0; 3];
            record.linear_motor_timescale = 1.0;
            record.linear_motor_decay_timescale = 60.0;
            record.angular_motor_timescale = 1.0;
            record.angular_motor_decay_timescale = 0.8;
            record.hover_height = 0.0;
            record.hover_efficiency = 0.0;
            record.hover_timescale = 1000.0;
            record.buoyancy = 0.0;
            record.linear_deflection_efficiency = 1.0;
            record.linear_deflection_timescale = 2.0;
            record.angular_deflection_efficiency = 0.0;
            record.angular_deflection_timescale = 10.0;
            record.vertical_attraction_efficiency = 1.0;
            record.vertical_attraction_timescale = 10.0;
            record.banking_efficiency = -0.2;
            record.banking_mix = 1.0;
            record.banking_timescale = 1.0;
            record.disable_motors_above = 0.75;
            record.disable_motors_after = 2.5;
            record.flags &= !(HOVER_WATER_ONLY | HOVER_TERRAIN_ONLY | HOVER_GLOBAL_HEIGHT);
            record.flags |= NO_DEFLECTION_UP | LIMIT_ROLL_ONLY | LIMIT_MOTOR_UP | HOVER_UP_ONLY;
        }
        TYPE_BOAT => {
            record.linear_friction_timescale = [10.0, 3.0, 2.0];
            record.angular_friction_timescale = [10.0; 3];
            record.linear_motor_timescale = 5.0;
            record.linear_motor_decay_timescale = 60.0;
            record.angular_motor_timescale = 4.0;
            record.angular_motor_decay_timescale = 4.0;
            record.hover_height = 0.0;
            record.hover_efficiency = 0.5;
            record.hover_timescale = 2.0;
            record.buoyancy = 1.0;
            record.linear_deflection_efficiency = 0.5;
            record.linear_deflection_timescale = 3.0;
            record.angular_deflection_efficiency = 0.5;
            record.angular_deflection_timescale = 5.0;
            record.vertical_attraction_efficiency = 0.5;
            record.vertical_attraction_timescale = 5.0;
            record.banking_efficiency = -0.3;
            record.banking_mix = 0.8;
            record.banking_timescale = 1.0;
            record.flags &=
                !(HOVER_TERRAIN_ONLY | HOVER_GLOBAL_HEIGHT | HOVER_UP_ONLY | LIMIT_ROLL_ONLY);
            record.flags |= NO_DEFLECTION_UP | LIMIT_MOTOR_UP | HOVER_WATER_ONLY;
        }
        TYPE_AIRPLANE => {
            record.linear_friction_timescale = [200.0, 10.0, 5.0];
            record.angular_friction_timescale = [20.0; 3];
            record.linear_motor_timescale = 2.0;
            record.linear_motor_decay_timescale = 60.0;
            record.angular_motor_timescale = 4.0;
            record.angular_motor_decay_timescale = 8.0;
            record.hover_height = 0.0;
            record.hover_efficiency = 0.5;
            record.hover_timescale = 1000.0;
            record.buoyancy = 0.0;
            record.linear_deflection_efficiency = 0.5;
            record.linear_deflection_timescale = 0.5;
            record.angular_deflection_efficiency = 1.0;
            record.angular_deflection_timescale = 2.0;
            record.vertical_attraction_efficiency = 0.9;
            record.vertical_attraction_timescale = 2.0;
            record.banking_efficiency = 1.0;
            record.banking_mix = 0.7;
            record.banking_timescale = 2.0;
            record.flags &= !(HOVER_WATER_ONLY
                | HOVER_TERRAIN_ONLY
                | HOVER_GLOBAL_HEIGHT
                | HOVER_UP_ONLY
                | NO_DEFLECTION_UP
                | LIMIT_MOTOR_UP);
            record.flags |= LIMIT_ROLL_ONLY;
        }
        TYPE_BALLOON => {
            record.linear_friction_timescale = [5.0; 3];
            record.angular_friction_timescale = [10.0; 3];
            record.linear_motor_timescale = 5.0;
            record.linear_motor_decay_timescale = 60.0;
            record.angular_motor_timescale = 6.0;
            record.angular_motor_decay_timescale = 10.0;
            record.hover_height = 5.0;
            record.hover_efficiency = 0.8;
            record.hover_timescale = 10.0;
            record.buoyancy = 1.0;
            record.linear_deflection_efficiency = 0.0;
            record.linear_deflection_timescale = 5.0;
            record.angular_deflection_efficiency = 0.0;
            record.angular_deflection_timescale = 5.0;
            record.vertical_attraction_efficiency = 0.0;
            record.vertical_attraction_timescale = 1000.0;
            record.banking_efficiency = 0.0;
            record.banking_mix = 0.7;
            record.banking_timescale = 5.0;
            record.flags &= !(HOVER_WATER_ONLY
                | HOVER_TERRAIN_ONLY
                | HOVER_UP_ONLY
                | NO_DEFLECTION_UP
                | LIMIT_MOTOR_UP);
            record.flags |= LIMIT_ROLL_ONLY | HOVER_GLOBAL_HEIGHT;
        }
        // InWorldz's two types, with Halcyon's values (`VehicleDynamics.cs`
        // 1806-1844 and 1886-1924). There the motor timescales and decays are
        // one value per axis; the record holds one value each, taken from the
        // first axis. Both assign their flags rather than adding to them.
        TYPE_MOTORCYCLE => {
            record.linear_friction_timescale = [100.0, 0.1, 10.0];
            record.angular_friction_timescale = [3.0, 0.2, 10.0];
            record.linear_motor_offset = [0.0, 0.0, -0.1];
            record.linear_motor_timescale = 0.5;
            record.linear_motor_decay_timescale = 10.0;
            record.angular_motor_timescale = 0.1;
            record.angular_motor_decay_timescale = 0.2;
            record.hover_height = 0.0;
            record.hover_efficiency = 0.0;
            record.hover_timescale = 1000.0;
            record.buoyancy = 0.0;
            record.linear_deflection_efficiency = 1.0;
            record.linear_deflection_timescale = 2.0;
            record.angular_deflection_efficiency = 0.8;
            record.angular_deflection_timescale = 2.0;
            record.vertical_attraction_efficiency = 1.0;
            record.vertical_attraction_timescale = 1.0;
            record.banking_efficiency = 0.95;
            record.banking_mix = 0.5;
            record.banking_timescale = 0.1;
            record.inverted_banking_modifier = -0.5;
            record.disable_motors_above = 1.5;
            record.disable_motors_after = 2.5;
            record.flags = NO_DEFLECTION_UP
                | HOVER_UP_ONLY
                | LIMIT_MOTOR_UP
                | LIMIT_MOTOR_DOWN
                | LIMIT_ROLL_ONLY
                | TORQUE_WORLD_Z;
        }
        TYPE_SAILBOAT => {
            record.linear_friction_timescale = [200.0, 0.5, 3.0];
            record.angular_friction_timescale = [10.0, 1.0, 0.2];
            record.linear_motor_offset = [0.0; 3];
            record.linear_motor_timescale = 1.0;
            record.linear_motor_decay_timescale = 1.0;
            record.angular_motor_timescale = 2.0;
            record.angular_motor_decay_timescale = 0.3;
            record.hover_height = 0.0001;
            record.hover_efficiency = 0.8;
            record.hover_timescale = 0.5;
            record.buoyancy = 0.0;
            record.linear_deflection_efficiency = 0.5;
            record.linear_deflection_timescale = 3.0;
            record.angular_deflection_efficiency = 0.5;
            record.angular_deflection_timescale = 5.0;
            record.vertical_attraction_efficiency = 0.5;
            record.vertical_attraction_timescale = 0.3;
            record.banking_efficiency = 0.8;
            record.banking_mix = 0.5;
            record.banking_timescale = 0.5;
            record.inverted_banking_modifier = -0.2;
            record.flags = NO_DEFLECTION_UP
                | HOVER_WATER_ONLY
                | LIMIT_MOTOR_UP
                | LIMIT_MOTOR_DOWN
                | REACT_TO_WIND
                | REACT_TO_CURRENTS
                | TORQUE_WORLD_Z;
        }
        // The C# switch has no default arm: an unknown code keeps the record
        // the constructor left and takes its own code (455-591).
        _ => {}
    }
}

/// `SOPVehicle.ProcessFloatVehicleParam` (`SOPVehicle.cs` 96-238). A code the
/// switch has no case for stores nothing, and so does a value that is not a
/// number for InWorldz's six; the LSL body refuses both before the call
/// reaches here (`LSLSystemAPI.cs` 2574-2581), so neither is reachable from a
/// script and both stay as the port has them.
pub fn process_float(record: &mut Vehicle, param: i32, value: f32) {
    match param {
        ANGULAR_DEFLECTION_EFFICIENCY => {
            record.angular_deflection_efficiency = math_clamp(value, 0.0, 1.0);
        }
        ANGULAR_DEFLECTION_TIMESCALE => {
            record.angular_deflection_timescale = at_least_step(value);
        }
        // The motor decay timescales are kept as sent (at least one step): the
        // record does not cap them, each physics engine applies its own limit
        // when it takes the record. A single value sets all three axes, so it
        // replaces any per-axis one.
        ANGULAR_MOTOR_DECAY_TIMESCALE => {
            record.angular_motor_decay_timescale = at_least_step(value);
            record.angular_motor_decay_timescale_axes = None;
        }
        ANGULAR_MOTOR_TIMESCALE => {
            record.angular_motor_timescale = at_least_step(value);
            record.angular_motor_timescale_axes = None;
        }
        BANKING_EFFICIENCY => {
            record.banking_efficiency = math_clamp(value, -1.0, 1.0);
        }
        BANKING_MIX => {
            record.banking_mix = math_clamp(value, 0.0, 1.0);
        }
        BANKING_TIMESCALE => {
            record.banking_timescale = at_least_step(value);
        }
        BUOYANCY => {
            record.buoyancy = math_clamp(value, -1.0, 1.0);
        }
        HOVER_EFFICIENCY => {
            record.hover_efficiency = math_clamp(value, 0.0, 1.0);
        }
        HOVER_HEIGHT => {
            record.hover_height = value;
        }
        HOVER_TIMESCALE => {
            record.hover_timescale = at_least_step(value);
        }
        LINEAR_DEFLECTION_EFFICIENCY => {
            record.linear_deflection_efficiency = math_clamp(value, 0.0, 1.0);
        }
        LINEAR_DEFLECTION_TIMESCALE => {
            record.linear_deflection_timescale = at_least_step(value);
        }
        LINEAR_MOTOR_DECAY_TIMESCALE => {
            record.linear_motor_decay_timescale = at_least_step(value);
            record.linear_motor_decay_timescale_axes = None;
        }
        LINEAR_MOTOR_TIMESCALE => {
            record.linear_motor_timescale = at_least_step(value);
            record.linear_motor_timescale_axes = None;
        }
        VERTICAL_ATTRACTION_EFFICIENCY => {
            record.vertical_attraction_efficiency = math_clamp(value, 0.0, 1.0);
        }
        VERTICAL_ATTRACTION_TIMESCALE => {
            record.vertical_attraction_timescale = at_least_step(value);
        }
        MOUSELOOK_AZIMUTH => {
            if value.is_nan() {
                return;
            }
            record.mouselook_azimuth = math_clamp(value, MOUSELOOK_THRESHOLD, std::f32::consts::PI);
        }
        MOUSELOOK_ALTITUDE => {
            if value.is_nan() {
                return;
            }
            record.mouselook_altitude =
                math_clamp(value, MOUSELOOK_THRESHOLD, std::f32::consts::PI);
        }
        BANKING_AZIMUTH => {
            if value.is_nan() {
                return;
            }
            record.banking_azimuth = math_clamp(value, BANK_THRESHOLD, std::f32::consts::PI);
        }
        DISABLE_MOTORS_ABOVE => {
            if value.is_nan() {
                return;
            }
            record.disable_motors_above = value;
        }
        DISABLE_MOTORS_AFTER => {
            if value.is_nan() {
                return;
            }
            record.disable_motors_after = value;
        }
        INVERTED_BANKING_MODIFIER => {
            if value.is_nan() {
                return;
            }
            record.inverted_banking_modifier = math_clamp(value, -10.0, 10.0);
        }
        // These are vector properties but the engine lets you use a single
        // float value to set all of the components to the same value.
        ANGULAR_FRICTION_TIMESCALE => {
            record.angular_friction_timescale = [at_least_step(value); 3];
        }
        ANGULAR_MOTOR_DIRECTION => {
            record.angular_motor_direction = capped([value; 3], ANGULAR_MOTOR_CAP);
        }
        LINEAR_FRICTION_TIMESCALE => {
            record.linear_friction_timescale = [at_least_step(value); 3];
        }
        LINEAR_MOTOR_DIRECTION => {
            record.linear_motor_direction = capped([value; 3], LINEAR_MOTOR_CAP);
        }
        LINEAR_MOTOR_OFFSET => {
            record.linear_motor_offset = capped([value; 3], LINEAR_MOTOR_OFFSET_CAP);
        }
        _ => {}
    }
}

/// `SOPVehicle.ProcessVectorVehicleParam` (`SOPVehicle.cs` 241-305).
pub fn process_vector(record: &mut Vehicle, param: i32, value: [f32; 3]) {
    match param {
        ANGULAR_FRICTION_TIMESCALE => {
            record.angular_friction_timescale = [
                at_least_step(value[0]),
                at_least_step(value[1]),
                at_least_step(value[2]),
            ];
        }
        ANGULAR_MOTOR_DIRECTION => {
            // Limit requested angular speed to 2 rps = 4 pi rads/sec.
            record.angular_motor_direction = capped(value, ANGULAR_MOTOR_CAP);
        }
        LINEAR_FRICTION_TIMESCALE => {
            record.linear_friction_timescale = [
                at_least_step(value[0]),
                at_least_step(value[1]),
                at_least_step(value[2]),
            ];
        }
        LINEAR_MOTOR_DIRECTION => {
            record.linear_motor_direction = capped(value, LINEAR_MOTOR_CAP);
        }
        LINEAR_MOTOR_OFFSET => {
            record.linear_motor_offset = capped(value, LINEAR_MOTOR_OFFSET_CAP);
        }
        // A value for each axis of the four motor timescales. It is kept beside
        // the single value, which it does not touch, so a reader that knows
        // only the single value reads what it always did; each axis is held to
        // at least one step. A value that is not a number is not stored.
        LINEAR_MOTOR_TIMESCALE => {
            if let Some(held) = per_axis(value, TIMESTEP) {
                record.linear_motor_timescale_axes = Some(held);
            }
        }
        LINEAR_MOTOR_DECAY_TIMESCALE => {
            if let Some(held) = per_axis(value, TIMESTEP) {
                record.linear_motor_decay_timescale_axes = Some(held);
            }
        }
        ANGULAR_MOTOR_TIMESCALE => {
            if let Some(held) = per_axis(value, TIMESTEP) {
                record.angular_motor_timescale_axes = Some(held);
            }
        }
        ANGULAR_MOTOR_DECAY_TIMESCALE => {
            if let Some(held) = per_axis(value, TIMESTEP) {
                record.angular_motor_decay_timescale_axes = Some(held);
            }
        }
        // InWorldz's two wind efficiency vectors, each axis held to
        // -10..10 as InWorldz holds them; a value that is not a number is not
        // stored.
        LINEAR_WIND_EFFICIENCY => {
            if let Some(held) = wind_efficiency(value) {
                record.linear_wind_efficiency = Some(held);
            }
        }
        ANGULAR_WIND_EFFICIENCY => {
            if let Some(held) = wind_efficiency(value) {
                record.angular_wind_efficiency = Some(held);
            }
        }
        _ => {}
    }
}

/// `SOPVehicle.ProcessRotationVehicleParam` (`SOPVehicle.cs` 330-338): the
/// reference frame alone, stored as it comes. The LSL body normalizes it
/// first (`LSLSystemAPI.cs` 2613, `NormalizedRot` 2028-2032).
pub fn process_rotation(record: &mut Vehicle, param: i32, value: [f32; 4]) {
    if param == REFERENCE_FRAME {
        record.reference_frame = value;
    }
}

/// `SOPVehicle.ProcessVehicleFlags` (`SOPVehicle.cs` 340-350). The word is
/// taken as it comes: neither the LSL body nor this method tests a bit, and
/// `-1` clears every bit the C# enum holds, which is every bit of the `i32`.
pub fn process_flags(record: &mut Vehicle, param: i32, remove: bool) {
    if remove {
        record.flags &= !param;
    } else {
        record.flags |= param;
    }
}

/// `if (pValue < timestep) pValue = timestep;`. A value that is not a number
/// fails the comparison and is stored, as in C#.
fn at_least_step(value: f32) -> f32 {
    if value < TIMESTEP { TIMESTEP } else { value }
}

/// `Math.Clamp` for a float: the bounds with the value between them, the form
/// `ferroan_physics`' `vehicle_math::math_clamp_f` records for the same call.
/// A value that is not a number fails both comparisons and is returned, and an
/// infinity takes the bound it is past.
fn math_clamp(value: f32, min: f32, max: f32) -> f32 {
    if value < min {
        min
    } else if value > max {
        max
    } else {
        value
    }
}

/// `vd.m_*Direction = new Vector3(...); len = ...Length(); if (len > cap)
/// ... *= (cap / len);` (`SOPVehicle.cs` 216-237, 254-278). `Vector3.Length`
/// is the square root of the squared sum in the SSE order
/// `ferroan_physics::vehicle_math` records for the same call.
fn capped(value: [f32; 3], cap: f32) -> [f32; 3] {
    let xx = value[0] * value[0];
    let yy = value[1] * value[1];
    let zz = value[2] * value[2];
    let length = ((xx + yy) + zz).sqrt();
    if length > cap {
        let factor = cap / length;
        [value[0] * factor, value[1] * factor, value[2] * factor]
    } else {
        value
    }
}

/// `SOPVehicle.PerAxis` (`SOPVehicle.cs` 320-328): `None` for a vector with a
/// component that is not a finite number — the pin's own `!float.IsFinite`,
/// which refuses a NaN and both infinities where the comment above its four
/// cases (282) says "not a number" — and otherwise each axis held to at least
/// `least`.
fn per_axis(value: [f32; 3], least: f32) -> Option<[f32; 3]> {
    if !value.iter().all(|axis| axis.is_finite()) {
        return None;
    }
    Some([
        value[0].max(least),
        value[1].max(least),
        value[2].max(least),
    ])
}

/// `SOPVehicle.WindEfficiency` (`SOPVehicle.cs` 309-318): `None` for a vector
/// with a component that is not a finite number, the same `!float.IsFinite` at
/// 311 as [`per_axis`'s is at 322, and neither the "not a number" the comments
/// beside the two case groups (282 and 297) say — then each axis clamped into
/// `-10..10`.
fn wind_efficiency(value: [f32; 3]) -> Option<[f32; 3]> {
    if !value.iter().all(|axis| axis.is_finite()) {
        return None;
    }
    Some([
        math_clamp(value[0], -MAX_WIND_EFFICIENCY, MAX_WIND_EFFICIENCY),
        math_clamp(value[1], -MAX_WIND_EFFICIENCY, MAX_WIND_EFFICIENCY),
        math_clamp(value[2], -MAX_WIND_EFFICIENCY, MAX_WIND_EFFICIENCY),
    ])
}

#[cfg(test)]
mod tests {
    use super::*;

    /// `SOPVehicle()` plus `ProcessTypeChange(TYPE_NONE)` (`SOPVehicle.cs`
    /// 90-94, 352-399): the record a fresh `SetVehicleType` starts from.
    #[test]
    fn a_fresh_record_is_the_none_preset() {
        let record = fresh(TYPE_NONE);
        assert_eq!(record.kind, 0);
        assert_eq!(record.flags, 0);
        assert_eq!(record.linear_friction_timescale, [1000.0; 3]);
        assert_eq!(record.angular_friction_timescale, [1000.0; 3]);
        assert_eq!(record.linear_motor_timescale, 1000.0);
        assert_eq!(record.linear_motor_decay_timescale, 120.0);
        assert_eq!(record.angular_motor_timescale, 1000.0);
        assert_eq!(record.angular_motor_decay_timescale, 1000.0);
        assert_eq!(record.hover_height, 0.0);
        assert_eq!(record.hover_efficiency, 1.0);
        assert_eq!(record.hover_timescale, 1000.0);
        assert_eq!(record.buoyancy, 0.0);
        assert_eq!(record.linear_deflection_efficiency, 0.0);
        assert_eq!(record.linear_deflection_timescale, 1000.0);
        assert_eq!(record.angular_deflection_efficiency, 0.0);
        assert_eq!(record.angular_deflection_timescale, 1000.0);
        assert_eq!(record.banking_efficiency, 0.0);
        assert_eq!(record.banking_mix, 1.0);
        assert_eq!(record.banking_timescale, 1000.0);
        assert_eq!(record.vertical_attraction_efficiency, 0.0);
        assert_eq!(record.vertical_attraction_timescale, 1000.0);
        // The shared defaults every type takes (355-397).
        assert_eq!(record.reference_frame, [0.0, 0.0, 0.0, 1.0]);
        assert_eq!(record.mouselook_azimuth, std::f32::consts::PI / 4.0);
        assert_eq!(record.mouselook_altitude, std::f32::consts::PI / 4.0);
        assert_eq!(record.banking_azimuth, std::f32::consts::PI / 2.0);
        assert_eq!(record.inverted_banking_modifier, 1.0);
        assert_eq!(record.disable_motors_above, 0.0);
        assert_eq!(record.disable_motors_after, 0.0);
        assert_eq!(record.linear_motor_timescale_axes, None);
        assert_eq!(record.linear_wind_efficiency, None);
        // SLED's row sets neither vertical attraction field, so a sled carries
        // the none row's two values there and not the record's zeros: the
        // recording's `type-sled` case measures it, the store's 0 and 1000.
        assert_eq!(fresh(TYPE_SLED).vertical_attraction_efficiency, 0.0);
        assert_eq!(fresh(TYPE_SLED).vertical_attraction_timescale, 1000.0);
    }

    /// Every type's own row, the flags each ends with, and the two InWorldz
    /// types' assignments (401-591).
    #[test]
    fn each_type_takes_its_own_row() {
        let sled = fresh(TYPE_SLED);
        assert_eq!(sled.linear_friction_timescale, [30.0, 1.0, 1000.0]);
        assert_eq!(sled.hover_timescale, 10.0);
        assert_eq!(sled.banking_timescale, 10.0);
        assert_eq!(
            sled.flags,
            NO_DEFLECTION_UP | LIMIT_ROLL_ONLY | LIMIT_MOTOR_UP
        );

        let car = fresh(TYPE_CAR);
        assert_eq!(car.linear_friction_timescale, [100.0, 2.0, 1000.0]);
        assert_eq!(car.angular_motor_decay_timescale, 0.8);
        assert_eq!(car.banking_efficiency, -0.2);
        assert_eq!(car.disable_motors_above, 0.75);
        assert_eq!(car.disable_motors_after, 2.5);
        assert_eq!(
            car.flags,
            NO_DEFLECTION_UP | LIMIT_ROLL_ONLY | LIMIT_MOTOR_UP | HOVER_UP_ONLY
        );

        let boat = fresh(TYPE_BOAT);
        assert_eq!(boat.linear_friction_timescale, [10.0, 3.0, 2.0]);
        assert_eq!(boat.hover_efficiency, 0.5);
        assert_eq!(boat.buoyancy, 1.0);
        assert_eq!(boat.banking_mix, 0.8);
        assert_eq!(
            boat.flags,
            NO_DEFLECTION_UP | LIMIT_MOTOR_UP | HOVER_WATER_ONLY
        );

        let airplane = fresh(TYPE_AIRPLANE);
        assert_eq!(airplane.linear_friction_timescale, [200.0, 10.0, 5.0]);
        assert_eq!(airplane.vertical_attraction_efficiency, 0.9);
        assert_eq!(airplane.banking_mix, 0.7);
        assert_eq!(airplane.flags, LIMIT_ROLL_ONLY);

        let balloon = fresh(TYPE_BALLOON);
        assert_eq!(balloon.hover_height, 5.0);
        assert_eq!(balloon.vertical_attraction_timescale, 1000.0);
        assert_eq!(balloon.flags, LIMIT_ROLL_ONLY | HOVER_GLOBAL_HEIGHT);

        let motorcycle = fresh(TYPE_MOTORCYCLE);
        assert_eq!(motorcycle.linear_motor_offset, [0.0, 0.0, -0.1]);
        assert_eq!(motorcycle.inverted_banking_modifier, -0.5);
        assert_eq!(motorcycle.disable_motors_above, 1.5);
        assert_eq!(
            motorcycle.flags,
            NO_DEFLECTION_UP
                | HOVER_UP_ONLY
                | LIMIT_MOTOR_UP
                | LIMIT_MOTOR_DOWN
                | LIMIT_ROLL_ONLY
                | TORQUE_WORLD_Z
        );

        let sailboat = fresh(TYPE_SAILBOAT);
        assert_eq!(sailboat.linear_friction_timescale, [200.0, 0.5, 3.0]);
        assert_eq!(sailboat.hover_height, 0.0001);
        assert_eq!(sailboat.hover_timescale, 0.5);
        assert_eq!(sailboat.inverted_banking_modifier, -0.2);
        assert_eq!(
            sailboat.flags,
            NO_DEFLECTION_UP
                | HOVER_WATER_ONLY
                | LIMIT_MOTOR_UP
                | LIMIT_MOTOR_DOWN
                | REACT_TO_WIND
                | REACT_TO_CURRENTS
                | TORQUE_WORLD_Z
        );

        // A type the switch has no case for (`SOPVehicle.cs` 352-591 holds
        // eight cases and no `default:`) keeps the none row the constructor ran
        // over it and takes its own code, so every field the eight rows name is
        // at the none row's value and the record's own zeros show nowhere.
        let unknown = fresh(7);
        assert_eq!(unknown.kind, 7);
        assert_eq!(unknown.linear_friction_timescale, [1000.0; 3]);
        assert_eq!(unknown.angular_friction_timescale, [1000.0; 3]);
        assert_eq!(unknown.linear_motor_timescale, 1000.0);
        assert_eq!(unknown.linear_motor_decay_timescale, 120.0);
        assert_eq!(unknown.angular_motor_timescale, 1000.0);
        assert_eq!(unknown.angular_motor_decay_timescale, 1000.0);
        assert_eq!(unknown.vertical_attraction_timescale, 1000.0);
        assert_eq!(unknown.flags, 0);
        // What the shared prefix does set, an unknown type takes with it.
        assert_eq!(unknown.reference_frame, [0.0, 0.0, 0.0, 1.0]);
        assert_eq!(unknown.mouselook_azimuth, std::f32::consts::PI / 4.0);
        assert_eq!(unknown.inverted_banking_modifier, 1.0);
        assert_eq!(unknown.linear_wind_efficiency, None);
    }

    /// A type set over a record another type left: the motors, the offset, the
    /// frame, the axes and the wind go back to nothing, and a flag the first
    /// type set survives only where the second's row clears or re-adds it
    /// (352-364).
    #[test]
    fn a_type_change_clears_what_the_previous_type_held() {
        let mut record = fresh(TYPE_MOTORCYCLE);
        record.linear_motor_direction = [1.0, 2.0, 3.0];
        record.linear_motor_offset = [9.0; 3];
        record.reference_frame = [0.0, 1.0, 0.0, 0.0];
        record.linear_motor_timescale_axes = Some([5.0; 3]);
        record.linear_wind_efficiency = Some([1.0; 3]);
        process_type_change(&mut record, TYPE_BOAT);
        assert_eq!(record.linear_motor_direction, [0.0; 3]);
        assert_eq!(record.angular_motor_direction, [0.0; 3]);
        assert_eq!(record.linear_motor_offset, [0.0; 3]);
        assert_eq!(record.reference_frame, [0.0, 0.0, 0.0, 1.0]);
        assert_eq!(record.linear_motor_timescale_axes, None);
        assert_eq!(record.linear_wind_efficiency, None);
        assert_eq!(record.angular_wind_efficiency, None);
        // The boat's row assigns through `&=` and `|=`, so the motorcycle's
        // LIMIT_MOTOR_DOWN and TORQUE_WORLD_Z survive it.
        assert_eq!(
            record.flags,
            (NO_DEFLECTION_UP
                | LIMIT_MOTOR_UP
                | HOVER_WATER_ONLY
                | LIMIT_MOTOR_DOWN
                | TORQUE_WORLD_Z)
        );
    }

    /// One vector field the way `fixtures/script-oracle/vehicle.txt`'s store
    /// lines carry it: three floats' bits, eight hex digits each, in the
    /// record's own order.
    fn recorded_vector(value: [f32; 3]) -> String {
        value
            .iter()
            .map(|component| format!("{:08X}", component.to_bits()))
            .collect()
    }

    /// The float cases and their clamps (96-238): one case per arm, the
    /// timestep floor, the three direction caps, and the six InWorldz ranges.
    #[test]
    fn a_float_param_takes_its_clamp() {
        let mut record = fresh(TYPE_NONE);
        process_float(&mut record, HOVER_HEIGHT, 3.5);
        assert_eq!(record.hover_height, 3.5);
        // No floor: a negative and a zero hover height are stored as sent.
        process_float(&mut record, HOVER_HEIGHT, -2.0);
        assert_eq!(record.hover_height, -2.0);
        process_float(&mut record, HOVER_EFFICIENCY, 4.0);
        assert_eq!(record.hover_efficiency, 1.0);
        process_float(&mut record, HOVER_EFFICIENCY, -4.0);
        assert_eq!(record.hover_efficiency, 0.0);
        process_float(&mut record, BUOYANCY, 30.0);
        assert_eq!(record.buoyancy, 1.0);
        process_float(&mut record, BUOYANCY, -30.0);
        assert_eq!(record.buoyancy, -1.0);
        process_float(&mut record, BANKING_EFFICIENCY, -2.0);
        assert_eq!(record.banking_efficiency, -1.0);
        process_float(&mut record, BANKING_MIX, 2.0);
        assert_eq!(record.banking_mix, 1.0);
        // The timescale floor is one step, and the motor timescales clear the
        // per-axis vector beside them. The floor is the pin's own figure
        // spelled here and not read off the handler's `TIMESTEP`, the way the
        // direction caps below are spelled beside `LINEAR_MOTOR_CAP` and
        // `ANGULAR_MOTOR_CAP`: an expectation naming the implementation's own
        // constant moves with it and stays green, which is the shape round 10's
        // sixth finding removed from the two thresholds. `float timestep =
        // 0.01f` opens both `Process*VehicleParam` bodies (`SOPVehicle.cs` 99
        // and 244), and the recording ties the same figure's bits.
        process_float(&mut record, LINEAR_MOTOR_TIMESCALE, 0.0);
        assert_eq!(record.linear_motor_timescale, 0.01);
        process_float(&mut record, LINEAR_MOTOR_DECAY_TIMESCALE, -1.0);
        assert_eq!(record.linear_motor_decay_timescale, 0.01);
        process_float(&mut record, ANGULAR_MOTOR_TIMESCALE, 0.5);
        assert_eq!(record.angular_motor_timescale, 0.5);
        // The one floor the recording carries, so this compares the hex the
        // recording holds: `float-26-floor` sets code 26, the hover timescale,
        // to 0.005 — below the floor — and its store line reads `3C23D70A`, the
        // bits of 0.01, in the field the `float-26` case reads `40600000`, the
        // bits of the 3.5 that case sends.
        process_float(&mut record, HOVER_TIMESCALE, 0.005);
        assert_eq!(record.hover_timescale.to_bits(), 0x3C23D70A);
        // A single value sets all three axes and the cap scales the whole
        // vector's length down to the limit, which is not a per-axis clamp: 40
        // on every axis is a length of 69.282 and each axis lands at
        // 40 * 30 / 69.282 (`SOPVehicle.cs` 226-237). The three are the pin's
        // own — the oracle's `float-18-cap`, `float-19-cap` and `float-20-cap`
        // cases carry these bits in their store lines — so they compare the
        // hex the recording holds and not a decimal spelling of it.
        process_float(&mut record, LINEAR_MOTOR_DIRECTION, 40.0);
        assert_eq!(
            recorded_vector(record.linear_motor_direction),
            "418A9066418A9066418A9066"
        );
        process_float(&mut record, ANGULAR_MOTOR_DIRECTION, 20.0);
        assert_eq!(
            recorded_vector(record.angular_motor_direction),
            "40E828D240E828D240E828D2"
        );
        process_float(&mut record, LINEAR_MOTOR_OFFSET, 400.0);
        assert_eq!(
            recorded_vector(record.linear_motor_offset),
            "4266F0AB4266F0AB4266F0AB"
        );
        // Inside the cap the vector is stored as sent, axes included.
        process_float(&mut record, LINEAR_MOTOR_DIRECTION, 2.0);
        assert_eq!(record.linear_motor_direction, [2.0; 3]);
        // The recording ties this field's floored axis too: `vector-16` sends
        // `<1.5, 2.5, -3.5>` and its store line reads `3FC00000402000003C23D70A`,
        // the third axis at 0.01's bits.
        process_float(&mut record, LINEAR_FRICTION_TIMESCALE, 0.0);
        assert_eq!(record.linear_friction_timescale, [0.01; 3]);
        process_float(&mut record, ANGULAR_FRICTION_TIMESCALE, 7.0);
        assert_eq!(record.angular_friction_timescale, [7.0; 3]);
        // The six InWorldz parameters hold to Halcyon's ranges, and both
        // thresholds are the pin's arithmetic spelled beside the handler, not
        // the handler's own constants: `MouselookThreshold = MathF.PI / 32f`
        // and `BankThreshold = MathF.PI / 128f` (`SOPVehicle.cs` 87-88, the
        // Halcyon limits `VehicleDynamics.cs` 84-85), each clamped with
        // `MathF.PI` above (185-195). The recording ties 11001's floor
        // (`float-11001-floor`) and 11006's cap (`float-11006-high`), but no
        // recorded case reaches either bound of 11002 or 11003 - their cases
        // carry 0.4 and 0.5, inside the ranges - so the spellings below hold
        // those bounds until the oracle gains edge cases for them, the open
        // gap the row's found record names.
        process_float(&mut record, MOUSELOOK_AZIMUTH, 0.0);
        assert_eq!(record.mouselook_azimuth, std::f32::consts::PI / 32.0);
        process_float(&mut record, MOUSELOOK_AZIMUTH, 100.0);
        assert_eq!(record.mouselook_azimuth, std::f32::consts::PI);
        process_float(&mut record, MOUSELOOK_ALTITUDE, 0.0);
        assert_eq!(record.mouselook_altitude, std::f32::consts::PI / 32.0);
        process_float(&mut record, BANKING_AZIMUTH, 0.0);
        assert_eq!(record.banking_azimuth, std::f32::consts::PI / 128.0);
        process_float(&mut record, BANKING_AZIMUTH, 100.0);
        assert_eq!(record.banking_azimuth, std::f32::consts::PI);
        process_float(&mut record, INVERTED_BANKING_MODIFIER, 50.0);
        assert_eq!(record.inverted_banking_modifier, 10.0);
        process_float(&mut record, DISABLE_MOTORS_ABOVE, -3.0);
        assert_eq!(record.disable_motors_above, -3.0);
        process_float(&mut record, DISABLE_MOTORS_AFTER, -4.0);
        assert_eq!(record.disable_motors_after, -4.0);
        // A code the switch has no case for stores nothing.
        let before = record.clone();
        process_float(&mut record, REFERENCE_FRAME, 1.0);
        process_float(&mut record, 99, 1.0);
        assert_eq!(record, before);
    }

    /// The vector cases (241-305): the per-axis timescales kept beside the
    /// single value, and the two wind vectors clamped.
    #[test]
    fn a_vector_param_keeps_its_axes_beside_the_single_value() {
        let mut record = fresh(TYPE_NONE);
        process_vector(&mut record, LINEAR_MOTOR_TIMESCALE, [0.0, 5.0, -1.0]);
        assert_eq!(record.linear_motor_timescale_axes, Some([0.01, 5.0, 0.01]));
        // The single value is untouched by the per-axis form.
        assert_eq!(record.linear_motor_timescale, 1000.0);
        process_vector(&mut record, LINEAR_MOTOR_DECAY_TIMESCALE, [2.0; 3]);
        assert_eq!(record.linear_motor_decay_timescale_axes, Some([2.0; 3]),);
        process_vector(&mut record, ANGULAR_MOTOR_TIMESCALE, [1.0; 3]);
        assert_eq!(record.angular_motor_timescale_axes, Some([1.0; 3]));
        process_vector(&mut record, ANGULAR_MOTOR_DECAY_TIMESCALE, [1.0; 3]);
        assert_eq!(record.angular_motor_decay_timescale_axes, Some([1.0; 3]));
        // A vector with a component that is not a number is not stored, and
        // the axes already held stay.
        let held = record.angular_motor_timescale_axes;
        process_vector(&mut record, ANGULAR_MOTOR_TIMESCALE, [f32::NAN, 1.0, 1.0]);
        assert_eq!(record.angular_motor_timescale_axes, held);
        // An infinite component is refused the same way, and this is the arm a
        // NaN-only reading of `PerAxis` would miss: the body's guard tests only
        // for a NaN (`LSLSystemAPI.cs` 2591-2592), so an infinite component
        // reaches `SetVehicleVectorParam`, and `PerAxis` (`SOPVehicle.cs`
        // 320-323) tests `float.IsFinite`, whose false leaves the axes at what
        // they were (283-285 assigns only on a true). The recording's
        // `vector-30-infinite` case measures the same refusal through the call.
        let linear_held = record.linear_motor_timescale_axes;
        assert!(linear_held.is_some(), "the per-axis case above left none");
        process_vector(
            &mut record,
            LINEAR_MOTOR_TIMESCALE,
            [f32::INFINITY, 1.0, 1.0],
        );
        assert_eq!(record.linear_motor_timescale_axes, linear_held);
        process_vector(&mut record, LINEAR_WIND_EFFICIENCY, [50.0, -50.0, 1.0]);
        assert_eq!(record.linear_wind_efficiency, Some([10.0, -10.0, 1.0]),);
        process_vector(&mut record, ANGULAR_WIND_EFFICIENCY, [f32::INFINITY; 3]);
        assert_eq!(record.angular_wind_efficiency, None);
        // The three direction vectors cap as the float form does.
        process_vector(&mut record, LINEAR_MOTOR_DIRECTION, [60.0, 0.0, 0.0]);
        assert_eq!(record.linear_motor_direction, [30.0, 0.0, 0.0]);
        process_vector(&mut record, ANGULAR_MOTOR_DIRECTION, [0.0, 25.132, 0.0]);
        assert_eq!(record.angular_motor_direction, [0.0, 12.566, 0.0]);
        process_vector(&mut record, LINEAR_MOTOR_OFFSET, [0.0, 0.0, 400.0]);
        assert_eq!(record.linear_motor_offset, [0.0, 0.0, 100.0]);
        process_vector(&mut record, LINEAR_FRICTION_TIMESCALE, [0.0, 1.0, 2.0]);
        assert_eq!(record.linear_friction_timescale, [0.01, 1.0, 2.0]);
        process_vector(&mut record, ANGULAR_FRICTION_TIMESCALE, [0.0, 1.0, 2.0]);
        assert_eq!(record.angular_friction_timescale, [0.01, 1.0, 2.0]);
        // A code the switch has no case for stores nothing.
        let before = record.clone();
        process_vector(&mut record, HOVER_HEIGHT, [1.0; 3]);
        assert_eq!(record, before);
    }

    /// The rotation and flag cases (330-350).
    #[test]
    fn the_rotation_and_flag_arms() {
        let mut record = fresh(TYPE_NONE);
        process_rotation(&mut record, REFERENCE_FRAME, [0.0, 0.0, 0.0, 1.0]);
        assert_eq!(record.reference_frame, [0.0, 0.0, 0.0, 1.0]);
        // A rotation with another code stores nothing, and a code the switch
        // has no case for neither.
        let before = record.clone();
        process_rotation(&mut record, LINEAR_MOTOR_DIRECTION, [1.0, 2.0, 3.0, 4.0]);
        process_rotation(&mut record, 99, [1.0, 2.0, 3.0, 4.0]);
        assert_eq!(record, before);

        process_flags(&mut record, NO_DEFLECTION_UP | HOVER_WATER_ONLY, false);
        assert_eq!(record.flags, NO_DEFLECTION_UP | HOVER_WATER_ONLY);
        process_flags(&mut record, HOVER_WATER_ONLY, true);
        assert_eq!(record.flags, NO_DEFLECTION_UP);
        // A bit the record never held is removed without effect, and an
        // unknown bit is added as it comes.
        process_flags(&mut record, TORQUE_WORLD_Z, true);
        assert_eq!(record.flags, NO_DEFLECTION_UP);
        process_flags(&mut record, 0x2000_0000, false);
        assert_eq!(record.flags, NO_DEFLECTION_UP | 0x2000_0000);
        // `-1` clears every bit, as the C# comment at 799 names.
        process_flags(&mut record, -1, true);
        assert_eq!(record.flags, 0);
    }

    /// The three validity gates (`LSLSystemAPI.cs` 2550-2555), each at its
    /// bounds and just outside.
    #[test]
    fn the_validity_gates() {
        assert!(type_valid(TYPE_NONE) && type_valid(TYPE_BALLOON));
        assert!(type_valid(TYPE_SAILBOAT) && type_valid(TYPE_MOTORCYCLE));
        assert!(!type_valid(6));
        assert!(!type_valid(10_000));
        assert!(!type_valid(-1));

        // 24 to 40 but for the four vector codes, and InWorldz's six.
        for code in 24..=40 {
            let expected = !(30..=31).contains(&code) && ![34, 35].contains(&code);
            assert_eq!(float_param_valid(code), expected, "float {code}");
        }
        assert!(float_param_valid(11_001) && float_param_valid(11_006));
        assert!(!float_param_valid(11_007));
        assert!(!float_param_valid(16));

        assert!(vector_param_valid(16) && vector_param_valid(20));
        assert!(vector_param_valid(LINEAR_WIND_EFFICIENCY));
        assert!(vector_param_valid(ANGULAR_WIND_EFFICIENCY));
        assert!(!vector_param_valid(21));
        assert!(!vector_param_valid(24));
        assert!(!vector_param_valid(12_003));

        assert!(rotation_param_valid(REFERENCE_FRAME));
        assert!(!rotation_param_valid(43));
        assert!(!rotation_param_valid(45));
    }
}
