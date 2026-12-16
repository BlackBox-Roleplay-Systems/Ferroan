// Copyright (c) 2026 Legion Builds
//
// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.
//
// Ported to Rust for Ferroan from
//   Source/OpenSim.Region.PhysicsModules.Jolt/ScriptForceStepProvider.cs
//   (the whole file: the attachment fields 39-49, Armed 51, Arm 58-68,
//    Disarm 70, Detach 73-81, Attach 83-109, OnStep 111-137, Rotated
//    139-143 and Capped 145-149)
//   Source/OpenSim.Region.PhysicsModules.Jolt/JoltPrim.cs
//   (PrimOrientationOf 210-216, the script-force fields and setters
//    1611-1674, StepScriptForces 1698-1745, LimitForce and LimitTorque
//    1752-1775)
//   Source/OpenSim.Region.PhysicsModules.Jolt/JoltScene.cs
//   (_scriptForced, SetScriptForced and the forced-set loop 2574-2601, the
//    Simulate order 2818-2822)
//   Source/OpenSim.Region.PhysicsModules.Jolt.Backend/JoltPhysicsBackend.cs
//   (GetBodyInertiaDiagonal 2546-2571 — ported in native.rs beside the
//    other backend reads)
//   KanikaBreed/OpenSim-Tranquillity @ 41f18f983bb2bfc82e033fed410d361ba57d5aa4.
// The float laws below are the operators those files call, written in Rust
// scalar arithmetic from their sources and proven bit for bit against the
// .NET 10 runtime on linux-x64:
//   System.Numerics' Quaternion.Concatenate, operator*, Conjugate and
//   CreateFromAxisAngle, and Vector3's Length, operator* and operator/ —
//   dotnet/runtime, MIT, .NET Foundation and Contributors.
//   OpenMetaverse's Vector3 * Quaternion, Vector3 * float and
//   Quaternion.Inverse — OpenMetaverse, BSD-3-Clause, copyright
//   openmetaverse.co and contributors.
// The C# and .NET sources are not copied: the Rust follows their operation
// order, and the tests at the foot of this file carry the recorded bits of
// both runtimes over the same inputs.
// This port remains available under MPL-2.0 and forms part of Ferroan's
// MIT-licensed work.
// Ferroan changes: Copyright (c) 2026 Ferroan contributors.
// SPDX-License-Identifier: MPL-2.0

//! The script-force laws of P3.46 (Q127): the float operators the pin's
//! `ScriptForceStepProvider.cs` and `JoltPrim.cs` script-force path calls,
//! the provider itself, and the two laws its update path shares with the
//! engine (`LimitForce` and `LimitTorque`).
//!
//! A script force or torque in the prim's own axes cannot ride the engine's
//! accumulated force — the engine applies an `AddForce` in every collision
//! slice of the update, in the world's axes, without turning it. The pin
//! hands such a vector to the body's step provider instead, which turns it
//! by the body's rotation at the start of every collision slice and applies
//! it as a change of velocity, so the result does not depend on the update
//! rate or the slice count. `native.rs` keeps the actor side: the stored
//! vectors, the forced set, the attachment lifecycle and the per-update
//! walk; this file is the law every one of those paths reads.
//!
//! Every operator here was probed against the exact assemblies the pin runs
//! and against Rust `f32` on the same host before it was written: the
//! recorded bits are in the tests below, and [`fixtures/jolt-record/script-force.txt`]
//! closes the whole path end to end.
//!
//! Regenerating those bits needs no probe the tree does not carry. The
//! System.Numerics rows — the Concatenate table, the reversed multiply, the
//! conjugate, axis-angle, the lengths, the division and the sin/cos digest —
//! come from the .NET 10 BCL: a `dotnet run` file-based probe calling those
//! operators on linux-x64 reproduces them. The `om_rotate` and `om_inverse`
//! rows come from `UtopiaSkye.OpenMetaverse` 1.2.9, the package the
//! `tools/*-oracle` projects reference, over its `Vector3.cs` 1557–1582 and
//! `Quaternion.Inverse`. Every recorded-bits test below is self-checking: a
//! literal that drifted from its runtime turns its own row red.

use crate::native::{StepBody, StepForceProvider, StepInfo};

// ---------------------------------------------------------------------------
// The float operators (System.Numerics and OpenMetaverse, as verified above)
// ---------------------------------------------------------------------------

/// `System.Numerics.Quaternion.Concatenate`, the XMQuaternionMultiply table
/// expanded: `result = v1 * w2`, then the three `MultiplyAddEstimate` steps.
/// A `MultiplyAddEstimate` with a constant ±1 sign is a plain rounded add or
/// subtract of a rounded product (the product times ±1 is exact), so the
/// expansion is four rounded products and three rounded adds per component,
/// in the table's order:
///
/// ```text
/// x: ((x1*w2 + w1*x2) + z1*y2) - y1*z2
/// y: ((y1*w2 - z1*x2) + w1*y2) + x1*z2
/// z: ((z1*w2 + y1*x2) - x1*y2) + w1*z2
/// w: ((w1*w2 - x1*x2) - y1*y2) - z1*z2
/// ```
///
/// The accumulation order is what the runtime computes, and it is not the
/// order an algebraic Hamilton product written from the formula would take —
/// the two differ by an ulp on turning inputs, which is why this expansion
/// and not a from-the-algebra product is the port. XYZW throughout.
fn sn_concatenate(v1: [f32; 4], v2: [f32; 4]) -> [f32; 4] {
    let (x1, y1, z1, w1) = (v1[0], v1[1], v1[2], v1[3]);
    let (x2, y2, z2, w2) = (v2[0], v2[1], v2[2], v2[3]);
    // Each step is a rounded product then a rounded add or subtract; Rust
    // contracts nothing, so `+=` and `-=` are the same two roundings the
    // expansion's `= … + …` forms are, and the recorded bits below pin it.
    let mut rx = x1 * w2;
    rx += w1 * x2;
    rx += z1 * y2;
    rx -= y1 * z2;
    let mut ry = y1 * w2;
    ry -= z1 * x2;
    ry += w1 * y2;
    ry += x1 * z2;
    let mut rz = z1 * w2;
    rz += y1 * x2;
    rz -= x1 * y2;
    rz += w1 * z2;
    let mut rw = w1 * w2;
    rw -= x1 * x2;
    rw -= y1 * y2;
    rw -= z1 * z2;
    [rx, ry, rz, rw]
}

/// `System.Numerics.Quaternion.operator*`, which its source defines as
/// `Concatenate(value2, value1)` — the arguments reversed from
/// `Concatenate`. `Quaternion.Multiply` is that operator, and
/// `JoltPrim.PrimOrientationOf` calls it.
fn sn_multiply(q1: [f32; 4], q2: [f32; 4]) -> [f32; 4] {
    sn_concatenate(q2, q1)
}

/// `System.Numerics.Quaternion.Conjugate`: the value part negated and the
/// scalar kept — `(-x, -y, -z, w)`, the ×(−1, −1, −1, +1) the probe recorded.
/// Negation is the exact sign flip the multiplication would be, a zero
/// component included (`-0.0` and `0.0` trade sign either way), and the
/// recorded bits below pin it.
fn sn_conjugate(q: [f32; 4]) -> [f32; 4] {
    [-q[0], -q[1], -q[2], q[3]]
}

/// `System.Numerics.Quaternion.CreateFromAxisAngle`: `(axis * sin(angle *
/// 0.5), cos(angle * 0.5))`. The axis is NOT normalised — OpenMetaverse's
/// same-named operator normalises it, and the provider calls the
/// System.Numerics one. `f32::sin`/`cos` are the runtime's `MathF.Sin`/
/// `MathF.Cos` bit for bit (the 200-value sweep digest in the tests below).
fn sn_axis_angle(axis: [f32; 3], angle: f32) -> [f32; 4] {
    let half = angle * 0.5;
    let s = half.sin();
    let c = half.cos();
    [axis[0] * s, axis[1] * s, axis[2] * s, c]
}

/// The length the provider's calls take: `sqrt(Sum(v * v))` with
/// System.Numerics' `Sum` the SSE horizontal add `z + (y + x)`. OpenMetaverse's
/// DPPS form `((x*x + y*y) + z*z)` gives the same bits for every vector the
/// two probes shared; this is the form the source computes.
fn sn_length(v: [f32; 3]) -> f32 {
    let x = v[0] * v[0];
    let y = v[1] * v[1];
    let z = v[2] * v[2];
    (z + (y + x)).sqrt()
}

/// A System.Numerics `vector / float`: the true division of every component.
/// The probe ran it against the reciprocal multiply — `x * (1 / len)` — and
/// the two differ in bits, so this is the division.
fn sn_div_scalar(v: [f32; 3], s: f32) -> [f32; 3] {
    [v[0] / s, v[1] / s, v[2] / s]
}

/// OpenMetaverse's `Vector3 * Quaternion` (Vector3.cs 1557-1582), the
/// doubling form the file carries: `x2 = 2x`, `wx2 = w * x2`, … and each
/// component the sum of three products. Transcribed term for term; the
/// probe ran it against the operator over thirty quaternion-vector pairs.
pub(crate) fn om_rotate(vec: [f32; 3], rot: [f32; 4]) -> [f32; 3] {
    let x2 = rot[0] + rot[0];
    let y2 = rot[1] + rot[1];
    let z2 = rot[2] + rot[2];
    let wx2 = rot[3] * x2;
    let wy2 = rot[3] * y2;
    let wz2 = rot[3] * z2;
    let xx2 = rot[0] * x2;
    let xy2 = rot[0] * y2;
    let xz2 = rot[0] * z2;
    let yy2 = rot[1] * y2;
    let yz2 = rot[1] * z2;
    let zz2 = rot[2] * z2;
    let (vx, vy, vz) = (vec[0], vec[1], vec[2]);
    [
        vx * (1.0 - yy2 - zz2) + vy * (xy2 - wz2) + vz * (xz2 + wy2),
        vx * (xy2 + wz2) + vy * (1.0 - xx2 - zz2) + vz * (yz2 - wx2),
        vx * (xz2 - wy2) + vy * (yz2 + wx2) + vz * (1.0 - xx2 - yy2),
    ]
}

/// OpenMetaverse's `Quaternion.Inverse`: the tree-order norm (the SSE4.1
/// DPPS order `(x*x + y*y) + (z*z + w*w)`), the under-1e-6 guard to the
/// identity, then the `−1/normsq` scaling with the w sign flip. The probe
/// ran the norm order against the alternatives; this is the one the runtime
/// computes, and the set-time chain test below closes it end to end.
fn om_inverse(q: [f32; 4]) -> [f32; 4] {
    let normsq = (q[0] * q[0] + q[1] * q[1]) + (q[2] * q[2] + q[3] * q[3]);
    if normsq < 1e-6 {
        return [0.0, 0.0, 0.0, 1.0];
    }
    let oonorm = -1.0 / normsq;
    [q[0] * oonorm, q[1] * oonorm, q[2] * oonorm, -q[3] * oonorm]
}

// ---------------------------------------------------------------------------
// The laws
// ---------------------------------------------------------------------------

/// `JoltPrim.PrimOrientationOf` (210-216): the body's rotation with the
/// part's axis correction taken off — `operator*(Conjugate(axis), body)`,
/// which is `Concatenate(body, Conjugate(axis))`. The correction is the
/// identity for a box, sphere or mesh part and the axis a cylinder was
/// cooked with; `native.rs` keeps it on the entry (`HeldPrim.axis`).
#[must_use]
pub(crate) fn prim_orientation(axis: [f32; 4], body_rotation: [f32; 4]) -> [f32; 4] {
    sn_multiply(sn_conjugate(axis), body_rotation)
}

/// The set-time turn of `JoltPrim.SetScriptForce`/`SetScriptTorque` (1663,
/// 1647): `force * Quaternion.Inverse(rotation)` — OpenMetaverse's vector
/// times quaternion, by the inverse of the prim's orientation. The result is
/// kept on the part and re-armed every update; it turns with the body from
/// there (the provider), while the region-axes vector stays as of the call.
#[must_use]
pub(crate) fn force_in_body(force: [f32; 3], orientation: [f32; 4]) -> [f32; 3] {
    om_rotate(force, om_inverse(orientation))
}

/// The provider's mid-step rotation (ScriptForceStepProvider.cs 118-124):
/// the body's rotation advanced by half the turn its angular velocity
/// carries over this collision slice. `turn = |spin| * h * 0.5`, and only
/// over the 1e-7 threshold is the half-turn concatenated on — the threshold
/// keeps a still body's zero spin off the division. The prim's axis
/// correction is applied by the caller ([`prim_orientation`]), which the C#
/// does one line later through the prim.
fn mid_step_rotation(body_rotation: [f32; 4], spin: [f32; 3], h: f32) -> [f32; 4] {
    let len = sn_length(spin);
    // The source's order: `spin.Length() * h * 0.5f`, left to right.
    let turn = len * h * 0.5;
    if turn > 1e-7f32 {
        let unit = sn_div_scalar(spin, len);
        sn_concatenate(body_rotation, sn_axis_angle(unit, turn))
    } else {
        body_rotation
    }
}

/// `JoltPrim.LimitForce` (1752-1763): an absurd but finite force is cut to
/// the one that brings the body from rest to the engine's speed cap
/// (`BodyMaxLinearSpeed`) in one step — `max = cap * mass / dt`, and a force
/// longer than `max` and non-zero is scaled to it. The engine caps the speed
/// there anyway; the cut keeps the engine's arithmetic finite.
#[must_use]
pub(crate) fn limit_force(force: [f32; 3], speed_cap: f32, mass: f32, dt: f32) -> [f32; 3] {
    let max = speed_cap * mass / dt;
    let len = sn_length(force);
    if len > max && len > 0.0 {
        scaled(force, max / len)
    } else {
        force
    }
}

/// The smallest positive diagonal of an inverse inertia, `None` when every
/// axis reads zero or less — every axis locked, which the mass surgery
/// (`native.rs`, `apply_mass_properties`) writes as an inverse near zero.
/// `JoltPrim` 1733-1739 and `LimitTorque` both read it this way.
#[must_use]
pub(crate) fn smallest_positive_inertia(inertia: [f32; 3]) -> Option<f32> {
    let mut smallest = f32::MAX;
    let mut found = false;
    for value in inertia {
        if value > 0.0 && value < smallest {
            smallest = value;
            found = true;
        }
    }
    found.then_some(smallest)
}

/// `JoltPrim.LimitTorque` (1765-1775): the same cut as [`limit_force`] about
/// the angular cap, scaled by the smallest positive inertia diagonal — and
/// unchanged when every axis is locked, because nothing turns it.
#[must_use]
pub(crate) fn limit_torque(
    torque: [f32; 3],
    angular_cap: f32,
    inertia: [f32; 3],
    dt: f32,
) -> [f32; 3] {
    let Some(smallest) = smallest_positive_inertia(inertia) else {
        return torque;
    };
    let max = angular_cap * smallest / dt;
    let len = sn_length(torque);
    if len > max && len > 0.0 {
        scaled(torque, max / len)
    } else {
        torque
    }
}

/// `ScriptForceStepProvider.Capped` (145-149): the impulse the same cut
/// applies per collision slice, at the provider's own cap.
fn capped(impulse: [f32; 3], max: f32) -> [f32; 3] {
    let len = sn_length(impulse);
    if len > max && len > 0.0 {
        scaled(impulse, max / len)
    } else {
        impulse
    }
}

/// A vector times a scalar — the per-component product both libraries'
/// `operator*(Vector3, float)` computes, one rounding per component.
fn scaled(v: [f32; 3], s: f32) -> [f32; 3] {
    [v[0] * s, v[1] * s, v[2] * s]
}

// ---------------------------------------------------------------------------
// The provider
// ---------------------------------------------------------------------------

/// The terms one update's [`ScriptForceProvider::arm`] writes: the two
/// prim-axes vectors in the prim's frame, the two per-slice impulse caps,
/// and the part's axis correction.
///
/// The axis rides the terms because the Rust provider cannot read the part:
/// the C# provider calls `_prim.PrimOrientationOf`, a field read on the
/// prim, and the contract this crate's providers live under forbids a call
/// back into the owner. The correction is constant for as long as a part
/// keeps its body — a re-cook recreates the body, and a recreated body takes
/// a fresh attachment — so re-arming every update carries the current one.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct ScriptTerms {
    /// The force in the prim's own axes, newtons (`_forceInBody`).
    pub force: [f32; 3],
    /// The torque in the prim's own axes, newton metres (`_torqueInBody`).
    pub torque: [f32; 3],
    /// The largest linear impulse one collision slice may give
    /// (`maxImpulse`): the speed cap times the body's mass.
    pub max_impulse: f32,
    /// The largest angular impulse one collision slice may give
    /// (`maxAngularImpulse`): the angular cap times the smallest positive
    /// inertia diagonal, and zero when every axis is locked.
    pub max_angular_impulse: f32,
    /// The part's axis correction (`HeldPrim.axis`).
    pub axis: [f32; 4],
}

/// `ScriptForceStepProvider` (ScriptForceStepProvider.cs 31-150): the
/// step provider of a script force or torque given in the object's own
/// axes. Armed once per update by `native.rs` before the step
/// (`JoltPrim.StepScriptForces`), it turns its vectors by the body's
/// rotation at the start of every collision slice and applies them as
/// changes of velocity, and the last slice of the update disarms it.
///
/// `on_step` takes no lock, allocates nothing and changes velocities only,
/// as the provider contract says (`StepForceProvider.cs`): the reads and
/// the two impulse calls are all Jolt's no-lock body interface, and every
/// value is a stack array. C#'s `try`/`finally` disarms on the last slice
/// whatever happens inside; a Rust provider has nothing to throw — one that
/// panics aborts the process, as the trait's contract says — so the disarm
/// is the plain tail of the call.
///
/// The C# provider object outlives its body (a recreate takes a fresh
/// attachment on the same object). The Rust box dies with its attachment,
/// and `native.rs` builds a fresh one per attach: the terms are rewritten
/// by the arm that follows every attach, so no readout can tell the two.
pub(crate) struct ScriptForceProvider {
    terms: ScriptTerms,
    armed: bool,
}

impl ScriptForceProvider {
    /// A provider with no terms and disarmed, as the C# object is before
    /// its first `Arm`.
    #[must_use]
    pub(crate) fn new() -> Self {
        Self {
            terms: ScriptTerms {
                force: [0.0; 3],
                torque: [0.0; 3],
                max_impulse: 0.0,
                max_angular_impulse: 0.0,
                axis: [0.0, 0.0, 0.0, 1.0],
            },
            armed: false,
        }
    }
}

impl StepForceProvider for ScriptForceProvider {
    fn on_step(&mut self, body: StepBody<'_>, step: StepInfo) {
        // C# 113-115: a disarmed provider is silent — the guard path
        // (`JoltPrim.StepScriptForces` 1700-1704) leaves it attached and
        // unarmed, and between two updates the last slice has disarmed it.
        if !self.armed {
            return;
        }
        // The middle of this collision step (C# 118-126): the vector turns
        // with the body, and the middle of the step is where a force held
        // through it acts on average — the start would lag a spinning body
        // by half a step, a lag that grows with the step.
        let h = step.delta_time;
        let mid = mid_step_rotation(body.rotation(), body.angular_velocity(), h);
        let rotation = prim_orientation(self.terms.axis, mid);
        if self.terms.force != [0.0; 3] {
            let rotated = om_rotate(self.terms.force, rotation);
            body.add_impulse(capped(scaled(rotated, h), self.terms.max_impulse));
        }
        // The torque needs a positive angular cap: a locked body's zero cap
        // turns nothing (C# 129).
        if self.terms.torque != [0.0; 3] && self.terms.max_angular_impulse > 0.0 {
            let rotated = om_rotate(self.terms.torque, rotation);
            body.add_angular_impulse(capped(scaled(rotated, h), self.terms.max_angular_impulse));
        }
        // The last collision step of the update disarms (C# 132-135).
        if step.is_last_step {
            self.armed = false;
        }
    }

    /// `Arm` (C# 58-68): the terms for this update, then armed. The C# also
    /// attaches here; `native.rs` owns the attachment and arms through the
    /// hub, so the attach runs before this and a failed attach never arms.
    fn arm(&mut self, terms: ScriptTerms) {
        self.terms = terms;
        self.armed = true;
    }

    /// `Disarm` (C# 70): silent until the next arm. The attachment stays —
    /// the guard path disarms and keeps it, and only the detaches take it
    /// off.
    fn disarm(&mut self) {
        self.armed = false;
    }

    /// `Armed` (C# 51), for the recording's readout.
    fn armed(&self) -> bool {
        self.armed
    }
}

// ---------------------------------------------------------------------------
// The recorded bits
// ---------------------------------------------------------------------------
//
// Every expected value below was recorded from the two runtimes over the
// same inputs: the C# side from the pin's exact assemblies (OpenMetaverse's
// `Vector3 * Quaternion` and `Quaternion.Inverse`, System.Numerics'
// `Concatenate`, `operator*`, `Conjugate`, `CreateFromAxisAngle`, `Length`,
// `operator/`, `MathF.Sin`/`Cos`) on .NET 10 for linux-x64, and the Rust
// side from `f32` on the same host. The two agreed bit for bit on every
// line before the port was written; the lines are pinned here so a later
// edit to an operation order cannot pass unnoticed.

#[cfg(test)]
mod tests {
    use super::*;

    fn bits(v: f32) -> u32 {
        v.to_bits()
    }

    /// The six probe quaternions, System.Numerics form — the exact inputs
    /// the C# `sqs` table ran. The unit-axis ones are also the OpenMetaverse
    /// form (their normalisation divides by an exact 1.0); `diag` and `tiny`
    /// are not, and the OM tables below carry those two as literals.
    ///
    /// The five System.Numerics-form quaternions are held as their recorded
    /// f32 bits, not recomputed with `sn_axis_angle`. That operator calls the
    /// platform `sin`/`cos`, whose last bit can differ off linux-x64 (D150),
    /// while every operator these tables exercise — `sn_concatenate`,
    /// `sn_conjugate`, `om_rotate`, `om_inverse` — is exactly-rounded
    /// IEEE-754 arithmetic that gives the same bits on every host. Held as
    /// literals the tables verify everywhere; `axis_angle_matches_the_recorded_bits`,
    /// gated to linux-x64 like the recording replay, is what checks
    /// `sn_axis_angle` produces these very bits from the runtime.
    fn identity() -> [f32; 4] {
        [0.0, 0.0, 0.0, 1.0]
    }
    fn spin_y_3() -> [f32; 4] {
        [
            f32::from_bits(0x00000000),
            f32::from_bits(0x3F7F5BD5),
            f32::from_bits(0x00000000),
            f32::from_bits(0x3D90DEAA),
        ]
    }
    fn small_y() -> [f32; 4] {
        [
            f32::from_bits(0x00000000),
            f32::from_bits(0x3C40622A),
            f32::from_bits(0x00000000),
            f32::from_bits(0x3F7FFB7B),
        ]
    }
    fn diag_sn() -> [f32; 4] {
        [
            f32::from_bits(0x3F142BE6),
            f32::from_bits(0x3F142BE6),
            f32::from_bits(0x3F142BE6),
            f32::from_bits(0x3F50C2DA),
        ]
    }
    /// The negated-Z probe quaternion: the recorded bits of
    /// `aa((0, 0, -1), E)`, the probe angle 2.7182818 being `E` to the bit.
    fn neg_z() -> [f32; 4] {
        [
            f32::from_bits(0x00000000),
            f32::from_bits(0x00000000),
            f32::from_bits(0xBF7A4988),
            f32::from_bits(0x3E571EDF),
        ]
    }
    fn tiny_sn() -> [f32; 4] {
        [
            f32::from_bits(0x30CE288F),
            f32::from_bits(0xB12BCC77),
            f32::from_bits(0x3009705F),
            f32::from_bits(0x3F800000),
        ]
    }

    /// `diag` in OpenMetaverse form: `CreateFromAxisAngle` normalises the
    /// axis, and the probe's normalisation section recorded the result —
    /// `gotX = 3EAB17FC`, `gotW = 3F50C2DA` for `aa(1,1,1,1.2345)`. The
    /// three value components are the same computation on the same inputs,
    /// so they are the same bits; the inverse line below (`BEAB17FC` ×3,
    /// `3F50C2DA` — the exact sign flip of a unit quaternion) confirms all
    /// four.
    fn diag_om() -> [f32; 4] {
        [
            f32::from_bits(0x3EAB17FC),
            f32::from_bits(0x3EAB17FC),
            f32::from_bits(0x3EAB17FC),
            f32::from_bits(0x3F50C2DA),
        ]
    }

    /// `tiny` in OpenMetaverse form, the same literal reading: the
    /// normalisation section recorded `gotX = 312E3C55`, `gotW = 3F800000`,
    /// and the inverse line (`B12E3C55 31913247 B0685071 3F800000`) is the
    /// exact sign flip of it — a unit quaternion's normsq rounds to 1.0, so
    /// the inverse's `oonorm` is exactly −1.0 and every component's flip is
    /// exact. `w` flips sign too: `−(−1.0 · 1.0) = 1.0` ✓ the recorded
    /// `3F800000`.
    fn tiny_om() -> [f32; 4] {
        [
            f32::from_bits(0x312E3C55),
            f32::from_bits(0xB1913247),
            f32::from_bits(0x30685071),
            f32::from_bits(0x3F800000),
        ]
    }

    /// The four probe vectors.
    fn fx() -> [f32; 3] {
        [25.0, 0.0, 0.0]
    }
    fn mix() -> [f32; 3] {
        [1.5, -2.25, 3.125]
    }
    fn unit_x() -> [f32; 3] {
        [1.0, 0.0, 0.0]
    }
    fn zero() -> [f32; 3] {
        [0.0, 0.0, 0.0]
    }

    /// One row of the recorded `Concatenate` table: the pair's names, the two
    /// quaternions, and the four words the runtime printed.
    type ConcatRow = (&'static str, [f32; 4], [f32; 4], [u32; 4]);

    /// The recorded `Concatenate` table: the six System.Numerics quaternions
    /// against each other, `"name1*name2"` and the four words the runtime
    /// printed.
    fn concatenate_table() -> Vec<ConcatRow> {
        let w = |x: u32, y: u32, z: u32, ww: u32| [x, y, z, ww];
        vec![
            (
                "identity*identity",
                identity(),
                identity(),
                w(0x00000000, 0, 0, 0x3F800000),
            ),
            (
                "identity*spinY3",
                identity(),
                spin_y_3(),
                w(0, 0x3F7F5BD5, 0, 0x3D90DEAA),
            ),
            (
                "identity*smallY",
                identity(),
                small_y(),
                w(0, 0x3C40622A, 0, 0x3F7FFB7B),
            ),
            (
                "identity*diag",
                identity(),
                diag_sn(),
                w(0x3F142BE6, 0x3F142BE6, 0x3F142BE6, 0x3F50C2DA),
            ),
            (
                "identity*negZ",
                identity(),
                neg_z(),
                w(0, 0, 0xBF7A4988, 0x3E571EDF),
            ),
            (
                "identity*tiny",
                identity(),
                tiny_sn(),
                w(0x30CE288F, 0xB12BCC77, 0x3009705F, 0x3F800000),
            ),
            (
                "spinY3*identity",
                spin_y_3(),
                identity(),
                w(0, 0x3F7F5BD5, 0, 0x3D90DEAA),
            ),
            (
                "spinY3*spinY3",
                spin_y_3(),
                spin_y_3(),
                w(0, 0x3E1081C3, 0, 0xBF7D7026),
            ),
            (
                "spinY3*smallY",
                spin_y_3(),
                small_y(),
                w(0, 0x3F7F8DC2, 0, 0x3D71BE83),
            ),
            (
                "spinY3*diag",
                spin_y_3(),
                diag_sn(),
                w(0xBF0951AF, 0x3F5AB82C, 0x3F1E4813, 0xBF05087B),
            ),
            (
                "spinY3*negZ",
                spin_y_3(),
                neg_z(),
                w(0x3F79A907, 0x3E5694EB, 0xBD8DA30E, 0x3C7378F2),
            ),
            (
                "spinY3*tiny",
                spin_y_3(),
                tiny_sn(),
                w(0xAFD7DB68, 0x3F7F5BD5, 0x30D280C6, 0x3D90DEAA),
            ),
            (
                "smallY*identity",
                small_y(),
                identity(),
                w(0, 0x3C40622A, 0, 0x3F7FFB7B),
            ),
            (
                "smallY*spinY3",
                small_y(),
                spin_y_3(),
                w(0, 0x3F7F8DC2, 0, 0x3D71BE83),
            ),
            (
                "smallY*smallY",
                small_y(),
                small_y(),
                w(0, 0x3CC05EC5, 0, 0x3F7FEDED),
            ),
            (
                "smallY*diag",
                small_y(),
                diag_sn(),
                w(0x3F126BE1, 0x3F169CD1, 0x3F15E6AF, 0x3F4F01C3),
            ),
            (
                "smallY*negZ",
                small_y(),
                neg_z(),
                w(0x3C3C171F, 0x3B21A9A4, 0xBF7A451D, 0x3E571B13),
            ),
            (
                "smallY*tiny",
                small_y(),
                tiny_sn(),
                w(0x30CD5659, 0x3C406227, 0x300E455E, 0x3F7FFB7B),
            ),
            (
                "diag*identity",
                diag_sn(),
                identity(),
                w(0x3F142BE6, 0x3F142BE6, 0x3F142BE6, 0x3F50C2DA),
            ),
            (
                "diag*spinY3",
                diag_sn(),
                spin_y_3(),
                w(0x3F1E4813, 0x3F5AB82C, 0xBF0951AF, 0xBF05087B),
            ),
            (
                "diag*smallY",
                diag_sn(),
                small_y(),
                w(0x3F15E6AF, 0x3F169CD1, 0x3F126BE1, 0x3F4F01C3),
            ),
            (
                "diag*diag",
                diag_sn(),
                diag_sn(),
                w(0x3F71A8E4, 0x3F71A8E6, 0x3F71A8E5, 0xBEAE164B),
            ),
            (
                "diag*negZ",
                diag_sn(),
                neg_z(),
                w(0x3F2FFE1D, 0xBEE3797E, 0xBF2CF990, 0x3F3CB8A2),
            ),
            (
                "diag*tiny",
                diag_sn(),
                tiny_sn(),
                w(0x3F142BE6, 0x3F142BE6, 0x3F142BE6, 0x3F50C2DA),
            ),
            (
                "negZ*identity",
                neg_z(),
                identity(),
                w(0, 0, 0xBF7A4988, 0x3E571EDF),
            ),
            (
                "negZ*spinY3",
                neg_z(),
                spin_y_3(),
                w(0xBF79A907, 0x3E5694EB, 0xBD8DA30E, 0x3C7378F2),
            ),
            (
                "negZ*smallY",
                neg_z(),
                small_y(),
                w(0xBC3C171F, 0x3B21A9A4, 0xBF7A451D, 0x3E571B13),
            ),
            (
                "negZ*diag",
                neg_z(),
                diag_sn(),
                w(0xBEE3797E, 0x3F2FFE1D, 0xBF2CF990, 0x3F3CB8A2),
            ),
            (
                "negZ*negZ",
                neg_z(),
                neg_z(),
                w(0, 0, 0xBED251F0, 0xBF696765),
            ),
            (
                "negZ*tiny",
                neg_z(),
                tiny_sn(),
                w(0x313D9EA2, 0x3081601B, 0xBF7A4988, 0x3E571EDF),
            ),
            (
                "tiny*identity",
                tiny_sn(),
                identity(),
                w(0x30CE288F, 0xB12BCC77, 0x3009705F, 0x3F800000),
            ),
            (
                "tiny*spinY3",
                tiny_sn(),
                spin_y_3(),
                w(0x302642C4, 0x3F7F5BD5, 0xB0C8C7EE, 0x3D90DEAA),
            ),
            (
                "tiny*smallY",
                tiny_sn(),
                small_y(),
                w(0x30CEF37D, 0x3C406227, 0x30049686, 0x3F7FFB7B),
            ),
            (
                "tiny*diag",
                tiny_sn(),
                diag_sn(),
                w(0x3F142BE6, 0x3F142BE6, 0x3F142BE6, 0x3F50C2DA),
            ),
            (
                "tiny*negZ",
                tiny_sn(),
                neg_z(),
                w(0xB1124F68, 0xB108DEC6, 0xBF7A4988, 0x3E571EDF),
            ),
            (
                "tiny*tiny",
                tiny_sn(),
                tiny_sn(),
                w(0x314E288F, 0xB1ABCC77, 0x3089705F, 0x3F800000),
            ),
        ]
    }

    /// The 36 `Concatenate` pairs, bit for bit against the runtime.
    #[test]
    fn concatenate_matches_the_recorded_bits() {
        for (label, q1, q2, want) in concatenate_table() {
            let got = sn_concatenate(q1, q2);
            assert_eq!(got.map(bits), want, "{label}");
        }
    }

    /// `operator*` is `Concatenate` with the arguments reversed — the source
    /// line, and the probe ran the reversed expansion against the operator
    /// over the same 36 pairs. The table's reversed labels pin it: an
    /// implementation that multiplied in the wrong order lands on the
    /// `"name2*name1"` row, which differs from `"name1*name2"` on every
    /// turning pair (the Y-spin pairs commute and cannot tell).
    #[test]
    fn multiply_is_concatenate_reversed() {
        for (label, q1, q2, _want) in concatenate_table() {
            // sn_multiply(q1, q2) == sn_concatenate(q2, q1): the row the
            // table holds for the reversed pair. The table is the full 6×6
            // cross product, so the reversed label is always there.
            let (a, b) = label.split_once('*').expect("the labels are pairs");
            let row = concatenate_table()
                .into_iter()
                .find(|(l, _, _, _)| *l == format!("{b}*{a}"))
                .expect("the table holds every pair");
            assert_eq!(sn_multiply(q1, q2).map(bits), row.3, "{label}");
        }
        // The asymmetric pair: spinY3 then diag is the table's diag*spinY3
        // row, not the spinY3*diag row — the two differ, so a port that
        // multiplied in the wrong order fails here.
        assert_eq!(
            sn_multiply(spin_y_3(), diag_sn()).map(bits),
            [0x3F1E4813, 0x3F5AB82C, 0xBF0951AF, 0xBF05087B],
            "operator* reverses: Multiply(spinY3, diag) = Concatenate(diag, spinY3)"
        );
    }

    /// The six `Conjugate` results, bit for bit.
    #[test]
    fn conjugate_matches_the_recorded_bits() {
        let table = [
            (
                "identity",
                identity(),
                [0x80000000, 0x80000000, 0x80000000, 0x3F800000],
            ),
            (
                "spinY3",
                spin_y_3(),
                [0x80000000, 0xBF7F5BD5, 0x80000000, 0x3D90DEAA],
            ),
            (
                "smallY",
                small_y(),
                [0x80000000, 0xBC40622A, 0x80000000, 0x3F7FFB7B],
            ),
            (
                "diag",
                diag_sn(),
                [0xBF142BE6, 0xBF142BE6, 0xBF142BE6, 0x3F50C2DA],
            ),
            (
                "negZ",
                neg_z(),
                [0x80000000, 0x80000000, 0x3F7A4988, 0x3E571EDF],
            ),
            (
                "tiny",
                tiny_sn(),
                [0xB0CE288F, 0x312BCC77, 0xB009705F, 0x3F800000],
            ),
        ];
        for (name, q, want) in table {
            assert_eq!(sn_conjugate(q).map(bits), want, "{name}");
        }
    }

    /// The five `CreateFromAxisAngle` results, System.Numerics form (no
    /// normalisation — every probe axis here is unit, where the two
    /// libraries' forms coincide, and the provider's own axis is
    /// `spin / |spin|`). Gated to linux-x64 like the recording replay: this
    /// is the one place `sn_axis_angle`'s own output is compared against the
    /// runtime, and its `sin`/`cos` are the platform libm, so those bits are
    /// only guaranteed where the recording was taken. The arithmetic tables
    /// above hold the results as literals and verify on every host.
    #[cfg(all(target_os = "linux", target_arch = "x86_64"))]
    #[test]
    fn axis_angle_matches_the_recorded_bits() {
        let table = [
            (
                ([0.0, 1.0, 0.0], 0.023484848f32),
                [0x00000000, 0x3C40622A, 0x00000000, 0x3F7FFB7B],
            ),
            (
                ([0.0, 1.0, 0.0], 3.0),
                [0x00000000, 0x3F7F5BD5, 0x00000000, 0x3D90DEAA],
            ),
            (
                ([1.0, 0.0, 0.0], 0.5),
                [0x3E7D5777, 0x00000000, 0x00000000, 0x3F780AA5],
            ),
            (
                ([0.0, 0.0, 1.0], -1.25),
                [0x80000000, 0x80000000, 0xBF15C8EF, 0x3F4F9B47],
            ),
            (
                ([0.6, 0.8, 0.0], 2.0),
                [0x3F013FFC, 0x3F2C5550, 0x00000000, 0x3F0A5140],
            ),
        ];
        for ((axis, angle), want) in table {
            assert_eq!(
                sn_axis_angle(axis, angle).map(bits),
                want,
                "{axis:?} {angle}"
            );
        }
        // The tiny probe quaternion's own axis-angle output, computed here
        // rather than read from the `tiny_sn()` literal the tables stand on,
        // so this cross-check is against the runtime and not against itself.
        assert_eq!(
            sn_axis_angle([0.3, -0.5, 0.1], 1e-8).map(bits),
            [0x30CE288F, 0xB12BCC77, 0x3009705F, 0x3F800000]
        );
    }

    /// The recorded `Vector3.Length` bits: all eleven rows the C# probe
    /// printed on the .NET 10 runtime on linux-x64, none of them the Rust
    /// side's own output. The last row pins the accumulation order the port
    /// claims — `Vector3.Sum`'s lane 0 is `z + (y + x)`, the (x, y) pair
    /// first — because for that input the two other pair-first orders,
    /// `x + (y + z)` and `y + (x + z)`, each print one ulp above the
    /// runtime's word while the source order prints it exactly.
    #[test]
    fn length_matches_the_recorded_bits() {
        let table = [
            // (input, expected) — every row the runtime printed.
            (fx(), 0x41C80000),
            (mix(), 0x40843E01),
            ([0.3, -0.5, 0.1], 0x3F17739F),
            ([0.0, 3.0, 0.0], 0x40400000),
            ([0.0, 3.0, 0.4375], 0x404207EB),
            ([1.0, 2.0, 3.0], 0x406F7751),
            ([-1.5, 2.25, -3.125], 0x40843E01),
            ([1e-20, 1e-20, 1.0], 0x3F800000),
            ([7.5, -0.25, 100.125], 0x42C8CFC7),
            ([0.1, 0.2, 0.3], 0x3EBF92A8),
            ([0.05, 0.05, 1.0], 0x3F8051D1),
        ];
        for (v, want) in table {
            assert_eq!(bits(sn_length(v)), want, "{v:?}");
        }
    }

    /// The vector/scalar division: true per-component division, not the
    /// reciprocal multiply — the probe ran `spin / len` against both and the
    /// runtime took the division.
    #[test]
    fn division_is_true_per_component() {
        let spin = [0.0, 3.0, 0.4375];
        let len = sn_length(spin);
        assert_eq!(bits(len), 0x404207EB);
        let div = sn_div_scalar(spin, len);
        assert_eq!(div.map(bits), [0x00000000, 0x3F7D5208, 0x3E13C52F]);
        let recip = [
            spin[0] * (1.0 / len),
            spin[1] * (1.0 / len),
            spin[2] * (1.0 / len),
        ];
        assert_ne!(
            recip.map(bits),
            div.map(bits),
            "the reciprocal multiply differs — a port that took it would not match"
        );
    }

    /// OpenMetaverse's `Vector3 * Quaternion`: the 24 recorded rows, the six
    /// OpenMetaverse-form quaternions (the two normalised ones as literals,
    /// see their builders) against the four probe vectors. The `zero` rows
    /// carry signed zeros — `0 * (1 - yy2 - zz2)` is `−0.0` when the factor
    /// is negative — which only an exact transcription reproduces.
    #[test]
    fn om_rotate_matches_the_recorded_bits() {
        let table = [
            (identity(), fx(), [0x41C80000, 0x00000000, 0x00000000]),
            (identity(), mix(), [0x3FC00000, 0xC0100000, 0x40480000]),
            (identity(), unit_x(), [0x3F800000, 0x00000000, 0x00000000]),
            (identity(), zero(), [0x00000000, 0x00000000, 0x00000000]),
            (spin_y_3(), fx(), [0xC1C5FF9E, 0x00000000, 0xC061CAC1]),
            (spin_y_3(), mix(), [0xBF85A16C, 0xC0100000, 0xC0538BC8]),
            (spin_y_3(), unit_x(), [0xBF7D7026, 0x00000000, 0xBE1081C3]),
            (spin_y_3(), zero(), [0x00000000, 0x00000000, 0x00000000]),
            (small_y(), fx(), [0x41C7F1E2, 0x00000000, 0xBF164A0A]),
            (small_y(), mix(), [0x3FC95713, 0xC0100000, 0x4045B0C6]),
            (small_y(), unit_x(), [0x3F7FEDEE, 0x00000000, 0xBCC05EC5]),
            (small_y(), zero(), [0x00000000, 0x00000000, 0x00000000]),
            (diag_om(), fx(), [0x415D54DD, 0x4199AB40, 0xC100AB5C]),
            (diag_om(), mix(), [0x407D1C07, 0xBF8C8180, 0xBEF6DA34]),
            (diag_om(), unit_x(), [0x3F0DA6F4, 0x3F44B23E, 0xBEA4B261]),
            (diag_om(), zero(), [0x00000000, 0x00000000, 0x00000000]),
            (neg_z(), fx(), [0xC1B658C8, 0xC1245004, 0x00000000]),
            (neg_z(), mix(), [0xC012ADD2, 0x3FB7B598, 0x40480000]),
            (neg_z(), unit_x(), [0xBF696766, 0xBED251F0, 0x00000000]),
            (neg_z(), zero(), [0x00000000, 0x80000000, 0x00000000]),
            (tiny_om(), fx(), [0x41C80000, 0x33357ED8, 0x3462DE8F]),
            (tiny_om(), mix(), [0x3FC00000, 0xC0100000, 0x40480000]),
            (tiny_om(), unit_x(), [0x3F800000, 0x30E85071, 0x32113247]),
            (tiny_om(), zero(), [0x00000000, 0x00000000, 0x00000000]),
        ];
        for (q, v, want) in table {
            assert_eq!(om_rotate(v, q).map(bits), want, "{v:?} by {q:08X?}");
        }
    }

    /// OpenMetaverse's `Quaternion.Inverse`: the six recorded rows, including
    /// the signed zeros the `−1/normsq` scaling leaves on a zero component.
    #[test]
    fn om_inverse_matches_the_recorded_bits() {
        let table = [
            (
                "identity",
                identity(),
                [0x80000000, 0x80000000, 0x80000000, 0x3F800000],
            ),
            (
                "spinY3",
                spin_y_3(),
                [0x80000000, 0xBF7F5BD5, 0x80000000, 0x3D90DEAA],
            ),
            (
                "smallY",
                small_y(),
                [0x80000000, 0xBC40622C, 0x80000000, 0x3F7FFB7D],
            ),
            (
                "diag",
                diag_om(),
                [0xBEAB17FC, 0xBEAB17FC, 0xBEAB17FC, 0x3F50C2DA],
            ),
            (
                "negZ",
                neg_z(),
                [0x80000000, 0x80000000, 0x3F7A4988, 0x3E571EDF],
            ),
            (
                "tiny",
                tiny_om(),
                [0xB12E3C55, 0x31913247, 0xB0685071, 0x3F800000],
            ),
        ];
        for (name, q, want) in table {
            assert_eq!(om_inverse(q).map(bits), want, "{name}");
        }
        // The guard: a normsq under 1e-6 inverts to the identity, so the
        // turn is the plain vector.
        let tiny_norm = [0.0, 0.0, 0.0, 1e-4];
        assert_eq!(om_inverse(tiny_norm), [0.0, 0.0, 0.0, 1.0]);
        assert_eq!(
            om_rotate(fx(), om_inverse(tiny_norm)).map(bits),
            fx().map(bits)
        );
    }

    /// The provider's mid-step chain end to end, over the recorded inputs:
    /// the body rotation `aa((0,1,0), 0.27272727)`, the spin `(0, 3, 0)`,
    /// the slice length 1/66 and the force `(25, 0, 0)`, with the identity
    /// axis correction. Every line is the runtime's. Gated to linux-x64 like
    /// the recording replay: `mid_step_rotation` composes the half-turn with
    /// `sn_axis_angle`, whose `sin`/`cos` are the platform libm, so the
    /// chain's bits are only guaranteed where the recording was taken. The
    /// set-time chain below is the arithmetic half and verifies on every host.
    #[cfg(all(target_os = "linux", target_arch = "x86_64"))]
    #[test]
    fn midstep_chain_matches_the_recorded_bits() {
        let body_rotation = sn_axis_angle([0.0, 1.0, 0.0], 0.27272727);
        let spin = [0.0, 3.0, 0.0];
        let h = 1.0f32 / 66.0;
        let mid = mid_step_rotation(body_rotation, spin, h);
        assert_eq!(
            mid.map(bits),
            [0x00000000, 0x3E16B91E, 0x00000000, 0x3F7D3631],
            "mid"
        );
        let prim = prim_orientation(identity(), mid);
        assert_eq!(
            prim.map(bits),
            [0x00000000, 0x3E16B91E, 0x00000000, 0x3F7D3631],
            "prim"
        );
        let rotated = om_rotate(fx(), prim);
        assert_eq!(
            rotated.map(bits),
            [0x41BF557F, 0x00000000, 0xC0E8F096],
            "rotated"
        );
        let impulse = scaled(rotated, h);
        assert_eq!(
            impulse.map(bits),
            [0x3EB98936, 0x00000000, 0xBDE1E18A],
            "impulse"
        );
        // The threshold: a still body takes no half-turn, and the rotation
        // is the body's own.
        let still = mid_step_rotation(body_rotation, [0.0, 0.0, 0.0], h);
        assert_eq!(still, body_rotation);
    }

    /// The set-time chain end to end: the prim's orientation `aa((0,1,0),
    /// π/4)` (unit axis, so the OpenMetaverse and System.Numerics forms
    /// coincide) and the force `(25, 0, 0)` — the recorded in-body vector.
    /// The recorded probe angle was 0.7853982, which is π/4 to the bit, and
    /// the orientation is held as its recorded bits, so `force_in_body` — pure
    /// IEEE-754 arithmetic over `om_inverse` and `om_rotate` — verifies on
    /// every host rather than only where the libm that built the orientation
    /// agrees. The `−w` sign of the inverse is in the z word: a port that
    /// dropped it lands on `C18D6BDF`, the probe caught exactly that.
    #[test]
    fn settime_chain_matches_the_recorded_bits() {
        let orientation = [
            f32::from_bits(0x00000000),
            f32::from_bits(0x3EC3EF16),
            f32::from_bits(0x00000000),
            f32::from_bits(0x3F6C835E),
        ];
        let in_body = force_in_body(fx(), orientation);
        assert_eq!(
            in_body.map(bits),
            [0x418D6BDD, 0x00000000, 0x418D6BDF],
            "inBody"
        );
    }

    /// `f32::sin`/`cos` against `MathF.Sin`/`MathF.Cos`: the 200-value
    /// sweep digest both runtimes printed, and the four recorded pairs.
    /// Gated to linux-x64: this compares the platform transcendental itself,
    /// the one thing the literal tables above cannot check, so its bits are
    /// only guaranteed where the recording was taken.
    #[cfg(all(target_os = "linux", target_arch = "x86_64"))]
    #[test]
    fn sin_cos_match_the_recorded_digest() {
        let mut digest: u32 = 0;
        for i in 0..200 {
            let a = (i as f32 * 0.0137 + 0.001) * if i % 2 == 0 { 1.0 } else { -1.0 };
            digest ^= bits(a.sin()) ^ bits(a.cos());
        }
        assert_eq!(digest, 0x815EB1A7, "the sweep digest");
        let pairs = [
            (0.011742424f32, 0x3C40622A, 0x3F7FFB7B),
            (1.5, 0x3F7F5BD5, 0x3D90DEAA),
            (-0.75, 0xBF2E7FE1, 0x3F3B4FF6),
            (1e-9, 0x3089705F, 0x3F800000),
        ];
        for (a, sin, cos) in pairs {
            assert_eq!(bits(a.sin()), sin, "sin({a})");
            assert_eq!(bits(a.cos()), cos, "cos({a})");
        }
    }

    /// `LimitForce`: under the cap unchanged, over it scaled to the cap, and
    /// a zero force untouched by either. The scaled result is checked within
    /// a rounding of `max` — `1e6 * (6875 / 1e6)` is two roundings, not the
    /// exact `6875`.
    #[test]
    fn limit_force_cuts_only_over_the_cap() {
        let dt = 1.0f32 / 11.0;
        // max = 500 * 1.25 / (1/11) = 6875.
        let under = [100.0, 0.0, 0.0];
        assert_eq!(limit_force(under, 500.0, 1.25, dt), under);
        let zero = [0.0, 0.0, 0.0];
        assert_eq!(
            limit_force(zero, 500.0, 1.25, dt),
            zero,
            "a zero force is left alone"
        );
        let over = [0.0, 0.0, 1.0e6];
        let cut = limit_force(over, 500.0, 1.25, dt);
        assert_eq!(cut[0], 0.0);
        assert_eq!(cut[1], 0.0);
        assert!(cut[2] > 0.0, "the direction is kept: {cut:?}");
        assert!(
            cut[2] <= 6875.0 * (1.0 + 1.0e-6) && cut[2] > 6875.0 * (1.0 - 1.0e-6),
            "the cut lands on max: {}",
            cut[2]
        );
        // Exactly at the cap is not over it: unchanged.
        let at = [0.0, 0.0, 6875.0];
        assert_eq!(limit_force(at, 500.0, 1.25, dt), at);
    }

    /// `smallest_positive_inertia`: the smallest positive diagonal, `None`
    /// when every axis reads zero or less. An anisotropic set tells the
    /// smallest readout from the largest — on the fixture's isotropic box
    /// the two coincide, and only an anisotropic input kills a port that
    /// read the wrong end.
    #[test]
    fn smallest_positive_inertia_reads_the_smallest_axis() {
        assert_eq!(smallest_positive_inertia([1.0, 0.5, 2.0]), Some(0.5));
        assert_eq!(smallest_positive_inertia([2.0, 2.0, 2.0]), Some(2.0));
        assert_eq!(smallest_positive_inertia([2.0, 0.0, 1.0]), Some(1.0));
        assert_eq!(smallest_positive_inertia([-1.0, 0.0, 2.0]), Some(2.0));
        // Every axis locked: nothing turns, and the caller passes the torque
        // through unchanged.
        assert_eq!(smallest_positive_inertia([0.0, 0.0, 0.0]), None);
        assert_eq!(smallest_positive_inertia([-1.0, -2.0, -3.0]), None);
    }

    /// `LimitTorque`: the same cut about the angular cap, scaled by the
    /// smallest positive inertia diagonal — and unchanged when every axis is
    /// locked, because nothing turns it.
    #[test]
    fn limit_torque_cuts_over_the_angular_cap() {
        let dt = 1.0f32 / 11.0;
        let cap = 0.25 * std::f32::consts::PI * 60.0;
        // Every axis locked: the torque passes through, cap or not.
        let torque = [0.0, 0.0, 1.0e6];
        let locked = [0.0, 0.0, 0.0];
        assert_eq!(limit_torque(torque, cap, locked, dt), torque);
        // One positive axis: cut to cap * 0.5 / dt.
        let inertia = [1.0, 0.5, 2.0];
        let max = cap * 0.5 / dt;
        let cut = limit_torque(torque, cap, inertia, dt);
        assert_eq!(cut[0], 0.0);
        assert_eq!(cut[1], 0.0);
        assert!(cut[2] > 0.0, "the direction is kept: {cut:?}");
        assert!(
            cut[2] <= max * (1.0 + 1.0e-6) && cut[2] > max * (1.0 - 1.0e-6),
            "the cut lands on cap * smallest / dt = {max}: got {}",
            cut[2]
        );
        // Under the cap: unchanged.
        let under = [0.0, 0.0, max * 0.5];
        assert_eq!(limit_torque(under, cap, inertia, dt), under);
        let zero = [0.0; 3];
        assert_eq!(limit_torque(zero, cap, inertia, dt), zero);
    }

    /// `Capped`: the per-slice cut, the same law at the provider's own cap —
    /// including the zero impulse, which stays zero whatever the cap (the
    /// `len > 0` guard), so a still body's slice applies nothing.
    #[test]
    fn capped_scales_only_over_the_cap() {
        let under = [3.0, 4.0, 0.0];
        assert_eq!(capped(under, 10.0), under);
        let zero = [0.0, 0.0, 0.0];
        assert_eq!(capped(zero, 10.0), zero, "a zero impulse stays zero");
        let over = [0.0, 0.0, 40.0];
        let cut = capped(over, 10.0);
        assert_eq!(cut[0], 0.0);
        assert_eq!(cut[1], 0.0);
        assert!(cut[2] > 0.0, "the direction is kept: {cut:?}");
        assert!(
            cut[2] <= 10.0 * (1.0 + 1.0e-6) && cut[2] > 10.0 * (1.0 - 1.0e-6),
            "the cut lands on the cap: {}",
            cut[2]
        );
    }

    /// The provider's state machine: new is disarmed with the identity
    /// correction and zero terms, `Arm` writes the terms and arms, `Disarm`
    /// keeps the terms (the guard path disarms and keeps the attachment —
    /// only the next arm rewrites), and a re-arm rewrites everything.
    #[test]
    fn the_provider_state_machine_matches_the_pins() {
        let mut provider = ScriptForceProvider::new();
        assert!(!provider.armed());
        assert_eq!(provider.terms.force, [0.0; 3]);
        assert_eq!(provider.terms.torque, [0.0; 3]);
        assert_eq!(provider.terms.axis, [0.0, 0.0, 0.0, 1.0]);
        let terms = ScriptTerms {
            force: [1.0, 2.0, 3.0],
            torque: [0.0, 0.0, 4.0],
            max_impulse: 10.0,
            max_angular_impulse: 5.0,
            axis: [0.0, 0.0, 0.0, 1.0],
        };
        provider.arm(terms);
        assert!(provider.armed());
        assert_eq!(provider.terms, terms);
        provider.disarm();
        assert!(!provider.armed(), "disarmed");
        assert_eq!(provider.terms, terms, "disarm keeps the terms");
        let rewritten = ScriptTerms {
            force: [9.0; 3],
            ..terms
        };
        provider.arm(rewritten);
        assert!(provider.armed());
        assert_eq!(provider.terms.force, [9.0; 3]);
        assert_eq!(provider.terms.max_impulse, 10.0);
    }
}
