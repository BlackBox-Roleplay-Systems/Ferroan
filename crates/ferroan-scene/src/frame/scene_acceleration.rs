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
// Cite Source/Phlox.ScriptEngine/LSLSystemAPI.cs 1-7 and 9-37, whose first
// block carries the OpenSimulator contributors' copyright and the file's
// `LSL_Api.cs` provenance beside the Halcyon one, and
// Source/OpenSim.Region.Framework/Scenes/SceneObjectPart.cs 1-26, whose header
// carries the OpenSimulator contributors' notice. The full Halcyon terms are
// in licenses/Halcyon.txt and the OpenSimulator terms in
// licenses/OpenSimulator-BSD-3-Clause.txt.
//
// This port remains available under the licences above and forms part of
// Ferroan's MIT-licensed work.
//
// Ported to Rust for Ferroan from
//   Source/Phlox.ScriptEngine/LSLSystemAPI.cs
//     (llGetAccel 2124-2133 with its three gates at 2130-2131 and the SL wiki
//       line at 2124-2126; llGetVel 2115-2122, llGetOmega 2139 and llGetMass
//       2372-2379, the three siblings no gate can be inferred from)
//   Source/OpenSim.Region.Framework/Scenes/SceneObjectPart.cs
//     (Acceleration 1123-1149 with its getter's refresh at 1131 and its
//       setter's non-finite guard at 1137-1141, m_acceleration 382, Stop()
//       5948-5954 with its zero at 5952, its two call sites in that file 2517
//       and 4977 — the pin's other two are `SceneObjectGroup.cs` 1442 and
//       1857 — and DoPhysicsPropertyUpdate 2494-2525, PhysicalPrims at 2499)
//   OpenSim-NGC/OpenSim-Tranquillity @
//     7dbaf74dd6d4c520d31875b7e37a31fade29323a
// Ferroan changes: Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

//! Q934 (P4.G8.2b): `llGetAccel`, the one readout of the velocity family whose
//! value no body keeps.
//!
//! The module is Q465b's next part and it is its own rather than an addition to
//! [`crate::frame::scene_velocity_mass`], because that module's row is the nine
//! Q465 readouts and writes and this one binds the tenth name of the family at
//! the id Q465 left free for it — 46501. [`crate::frame`] carries
//! only the `mod` line above, the one dispatch arm in name order and no body.
//!
//! The pin's body is `llGetAccel()` (`LSLSystemAPI.cs` 2128-2133 at Pin10
//! `7dbaf74dd6`), and the three lines below are that body **copied**, not
//! paraphrased, which is what makes the header's notices this file's and not a
//! citation alone:
//!
//! ```csharp
//! SceneObjectGroup group = m_host?.ParentGroup;
//! if (group == null || group.IsAttachment || group.RootPart != m_host) return Vector3.Zero;
//! return m_host.Acceleration;
//! ```
//!
//! Three gates and one read, and the three cannot be inferred from a sibling:
//! `llGetVel` (2115-2122) carries the attachment branch and no child gate,
//! `llGetOmega` (2139) carries neither and redirects to the root instead of
//! refusing, and `llGetMass` (2372-2379) answers the whole group from any part
//! of it. The pin states all three of its own at once in
//! `PhysicsStatusAndReadoutTests` 264-293, off a `NullPhysicsActor` stand-in
//! carrying `Accel`, and the SL wiki line at 2124-2126 names the two the gate
//! enforces: "it gives ZERO_VECTOR for attachments, and likewise for child
//! prims".
//!
//! ## The read and its two sources
//!
//! `m_host.Acceleration` (`SceneObjectPart.cs` 1123-1149) takes
//! `PhysicsActor actor = PhysActor` and refreshes its `m_acceleration` cache
//! from `actor.Acceleration` **only while `actor != null && actor.IsPhysical`**
//! (1128-1132), answering the cache otherwise (1133). The actor underneath is
//! `JoltPrim.Acceleration`, `_isPhysical ? _acceleration : Vector3.Zero`
//! (`JoltPrim.cs` 1989-1991), from a setter that discards its argument.
//!
//! The cache is a field with **three** writers and no initialiser (382), and
//! Q934's review round found this module knowing one of them. The restore writes
//! it: all three backends assign the persisted `AccelerationX/Y/Z` column
//! through the property's setter (`MySQLSimulationData.cs` 1120-1124,
//! `PGSQLSimulationData.cs` 1339-1342, `SQLiteSimulationData.cs` 1789-1793), so a
//! restored root that has never been physical carries its column and not zero.
//! The getter's refresh (1131) then overwrites whatever the restore loaded the
//! first time a physical actor is read, and `Stop()` (5948-5954) assigns
//! `Vector3.Zero` at 5952. Ferroan carries the refresh and the stop in a
//! `RuntimeObjects` overlay keyed by local id
//! ([`StoredScene::record_acceleration`] and
//! [`StoredScene::track_actor_edits`]), because an admitted part's snapshot is
//! immutable here and the snapshot is also what the restore's column lives in.
//! The overlay holds only what moved after the load and is absent otherwise, so
//! a restored value stands until something changes it, and no serializer writes
//! it — a save stores the column again, which
//! [docs/found/Q934.md](../../../docs/found/Q934.md) records as the divergence
//! it is.
//!
//! `Stop()` is one writer and the pin calls it from **four** places, which this
//! module's first draft called two. `DoPhysicsPropertyUpdate` 2517 and
//! `UpdatePrimFlags` 4977 are the two transitions out of a physical actor and
//! the two the overlay carries; `SceneObjectGroup.cs` 1857, `CrossAsyncCompleted`
//! for the group that **stays** — the pin's own word at 1845, and its one
//! caller at 1028 hands the method the `stayed` group `CrossAsync` returned
//! instead of null (1023-1024) — and 1442, `CrossAsyncCore`'s `isTeleport`
//! branch, are the two crossings. Ferroan carries the first of
//! those too — `StoredScene::end_crossing_kept` assigns `[0.0; 3]` to the kept
//! root's stored velocity, angular velocity and acceleration — and the overlay
//! needs no third writer for it: a nonzero figure has one writer,
//! [`StoredScene::record_acceleration`], which runs only while a physical actor
//! holds the part, and [`StoredScene::track_actor_edits`] zeroes it on the way
//! out — the two transitions above, plus `UpdatePrimFlags` 4974's phantom term
//! and its flexible term, whose `Stop()` at 4977 runs **whatever the actor was**
//! and so zeroes a part that never held a physical one either, and a solid
//! physical root the script turns flexible, which keeps its physics bit and
//! reaches 4977 by the curve term alone.
//!
//! A figure does not retire with the actor that wrote it. One read while a root
//! falls refreshes it at 1131 and it stands until a zero moves it, which is what
//! those two terms of 4974 carry: the fourth review round's case is a solid
//! physical root read as it falls and then made flexible by its own script,
//! which answered ⟨0, 0, −9.494384⟩ where the pin answers the zero `Stop()`
//! wrote. That round also falsified the reason this paragraph's first draft gave
//! for the overlay needing no third writer — that it holds a nonzero figure
//! *only while* a physical actor holds the part, so the read never consults one.
//! The premise is false and the conclusion stands on the two zeroes above rather
//! than on the actor's absence. A kept root that is no longer physical therefore
//! answers the zero the crossing wrote into the stored part, as the pin answers
//! the zero `Stop()` wrote into the one field.
//!
//! [`Scene::acceleration`] below is the same pair over the same two sources and
//! in the same order, and it selects between them the way the pin does: the
//! source is [`StoredScene::has_physical_actor`], the scene's tracked
//! `pa is not null && pa.IsPhysical` (`SceneObjectPart.cs` 1129), and **not** the
//! pair [`Scene::motion`] in `scene_velocity_mass.rs` uses for the velocity and
//! spin reads — the root's `PrimFlags.Physics` bit plus the part's actor
//! presence. The pair answers true for a part the region's `PhysicalPrims`
//! switch refuses, because `DoPhysicsPropertyUpdate` returns at 2499 on
//! `!Scene.PhysicalPrims && UsePhysics` before the actor turns physical: the
//! flag is set, the actor is not, and the placement still put a body under the
//! part whose drained figure is gravity's. The pin answers its cache there and so
//! must this read, and the tracked state is the one that knows. `motion`'s pair
//! stays as it is — Q465's row, and its own divergence is recorded there.
//!
//! What differs from `motion` is the cache's content, and the difference is the
//! reason this read is not the sibling's. A static part's scripted spin survives
//! a velocity read because `llTargetOmega` writes the part's own field and the
//! setter's actor write is skipped while the actor is not physical
//! (`LSLSystemAPI.cs` 11223-11224, `SceneObjectPart.cs` 1089-1094 and 1116) —
//! so preferring the body would answer zero over a spin the script set. The same
//! argument makes the cached arm a cache and not a column read: no script
//! reaches the pin's `Acceleration` setter, and Ferroan's `ObjectPart` carries no
//! `ScriptFieldEdit` variant for the field (Q465b's entry names the missing
//! writer), so the only things that move the field after a load are the refresh
//! and the stop above. A part that has never been physical answers the zero its
//! field is born with, which is the state the recording's `nonphysical` section
//! is in and the one state where the two sides agree.
//!
//! The worker's two silences are kept apart as [`Scene::motion`] keeps them, and
//! [`worker_silence`] here is the shape `scene_velocity_mass.rs`'s namesake
//! gives and the one Q480d's `gone_host` is duplicated across four modules for:
//! an `Err` is a worker that cannot be asked at all, which C# has no equivalent
//! of, and the call dies as one rather than answering a cache a dead worker
//! would leave standing. `Ok(None)` is a worker holding no body for the part,
//! the pin's `actor == null` arm, and answers the cache.
//!
//! ## What the drain behind it is
//!
//! `ScenePrimState::acceleration` is not a body read — Jolt keeps no
//! acceleration on one — but what `RegionScene::drain_accelerations`
//! (`crates/ferroan-physics/src/native.rs`) stored at the last heartbeat: the
//! change of velocity across the whole heartbeat over the heartbeat's own
//! duration, with the pin's `0.005` and `0.01` snaps and its sleep zeroing
//! (`JoltPrim.cs` `StepAcceleration` 1222-1234, its drain write at 727). Q934's
//! third finding is that Q465b's first half sampled it once per fixed step
//! instead, which hid an impulse applied earlier in a multi-step heartbeat, and
//! this handler reads the figure that finding repaired. A part that is not
//! physical, a welded child, or a body that has never drained answers the cache —
//! the zero a part that has never been physical is born with, and whatever a
//! refresh or a stop left there for one that has.

use super::*;

impl Scene {
    /// `llGetAccel` (`LSLSystemAPI.cs` 2128-2133): a null host, a null group, an
    /// attachment and a part that is not its group's root all answer
    /// `Vector3.Zero`, and a root answers [`Scene::acceleration`] — the drained
    /// value while a physical worker holds the part, and the stored cache
    /// otherwise.
    ///
    /// The four arms of the guard are the pin's one line at 2130 and are
    /// ordered as its `||` chain is. `m_host?.ParentGroup` is null when the
    /// script's owner names no live part, which [`Scene::scene_owner_local`]
    /// and [`StoredScene::describe`] both answer `None` for; a hidden part is
    /// the second of those, `describe` refusing one. Ferroan has no `ParentGroup`
    /// field to be null on its own, so the two `None`s carry the arm and the
    /// handler answers the pin's zero rather than the failure
    /// [`crate::frame::scene_velocity_mass`]'s `gone_host` gives for a gone
    /// host: the pin's guard is a read guard on a read that answers, and this
    /// row's brief asks for the pin's three gates and not a fourth.
    pub(super) fn scene_get_accel(
        &self,
        call: &SceneCall,
        physics: Option<&Physics>,
    ) -> SceneAnswer {
        let zero = SceneAnswer::Value(SceneValue::Vector([0.0; 3]));
        let Some(local_id) = self.scene_owner_local(&call.owner) else {
            return zero;
        };
        let Some(facts) = self.objects.describe(local_id) else {
            return zero;
        };
        // `group.IsAttachment` (2131) over `SceneObjectGroup.IsAttachment`, and
        // `group.RootPart != m_host` (2131) — the child gate. A solo runtime
        // prim is its own root (`describe`'s Q71 note), so a one-part linkset
        // passes the second gate and answers its own body.
        if facts.attachment || !facts.is_root {
            return zero;
        }
        match self.acceleration(physics, local_id) {
            Ok(linear) => SceneAnswer::Value(SceneValue::Vector(linear)),
            Err(error) => worker_silence("llGetAccel", error),
        }
    }

    /// One part's acceleration as `SceneObjectPart.Acceleration`'s getter
    /// (1126-1134, Pin10) answers it: the drained readout while a physical actor
    /// holds the part — which is also the one moment the getter's own refresh
    /// (1131) writes the part's cache from it — and the cache otherwise.
    ///
    /// The two-source rule is [`Scene::motion`]'s and the module doc above argues
    /// where this read parts company from it: the selector is
    /// [`StoredScene::has_physical_actor`], the pin's `actor != null &&
    /// actor.IsPhysical` (1129) over the scene's tracked actor state, and the
    /// cache is [`StoredScene::acceleration_cache`], the `RuntimeObjects` overlay
    /// over the restore's column. That reader is also the review's NIT: it names
    /// the field, where [`StoredScene::script_part`] clones the whole part —
    /// inventory and all — to reach three floats.
    ///
    /// [`Scene::motion`]: self::motion
    fn acceleration(
        &self,
        physics: Option<&Physics>,
        local: u32,
    ) -> Result<[f32; 3], ferroan_physics::NativeError> {
        // `actor != null && actor.IsPhysical` (1129), and the refresh at 1131 that
        // makes the cache the body's figure rather than the column's.
        if self.objects.has_physical_actor(local)
            && let Some(physics) = physics
            && let Some(state) = physics.scene_prim_state(local)?
        {
            self.objects.record_acceleration(local, state.acceleration);
            return Ok(state.acceleration);
        }
        // 1133: `return m_acceleration;` — the column the restore loaded, the
        // last refresh's figure, or the zero a `Stop()` left behind.
        Ok(self.objects.acceleration_cache(local).unwrap_or([0.0; 3]))
    }
}

/// A worker that cannot answer, where C# has no equivalent: its actors live in
/// the scene's own process, so a read that cannot be served is a Ferroan failure
/// and the call dies as one. The shape is `scene_velocity_mass.rs`'s `worker_silence`
/// for Q465's nine readouts and Q530's inertia read in `frame.rs`, duplicated
/// rather than shared the way `gone_host` is across the four modules that carry
/// it — a module-private three lines costs less than a second row's edit to a
/// file this row does not own, and the message is the one
/// `velocity_mass_worker.rs` 1482 already matches on.
fn worker_silence(name: &str, error: ferroan_physics::NativeError) -> SceneAnswer {
    SceneAnswer::Failed(format!("{name}: the worker did not answer: {error}").into())
}
