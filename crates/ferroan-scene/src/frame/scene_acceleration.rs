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
//       5948-5954 and its two live call sites 2517 and 4977, and
//       DoPhysicsPropertyUpdate 2494-2525 with the PhysicalPrims return at
//       2499)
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
//! paraphrased, which is what makes the header's notices this file's and not
//! a citation alone:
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
//! (`JoltPrim.cs` 1989-1991), from a setter that discards its argument, so the
//! cache is written by nothing but that one refresh: it starts at the field's
//! own zero (382, no initialiser) and the pin never loads the persisted
//! `AccelerationX/Y/Z` column back into it.
//!
//! [`Scene::acceleration`] below is the same pair over the same two sources and
//! in the same order, with the two corrections [`Scene::motion`] in
//! `scene_velocity_mass.rs` already carries for the velocity and spin reads:
//! the actor's **existence** is the addressed part's own,
//! [`StoredScene::holds_actor`], while `IsPhysical` is the **group root's**
//! stored `PrimFlags.Physics` bit, [`StoredScene::root_uses_physics`], because
//! `ApplyPhysics` hands every member of a linkset the root's effective flags
//! (`SceneObjectGroup.cs` 3163-3178 over `GetEffectiveObjectFlags` at
//! `SceneObjectPart.cs` 2645-2651) and derives `isPhysical` from them (2350).
//!
//! What differs from `motion` is the cache's content, and the difference is the
//! reason this read is not the sibling's. A static part's scripted spin survives
//! a velocity read because `llTargetOmega` writes the part's own field and the
//! setter's actor write is skipped while the actor is not physical
//! (`LSLSystemAPI.cs` 11223-11224, `SceneObjectPart.cs` 1089-1094 and 1116) —
//! so preferring the body would answer zero over a spin the script set. Nothing
//! writes an acceleration at runtime on either side: the pin's setter is not
//! script-reachable and its actor's discards, and Ferroan's `ObjectPart`
//! carries no `ScriptFieldEdit` variant for the field (Q465b's entry names the
//! missing writer). So the cached arm answers the stored `ObjectPart`
//! `acceleration`, which the three backends load from `AccelerationX/Y/Z`
//! (`objects.rs` 1220, 2142 and 2911) and nothing else touches, and a part that
//! has never been physical answers the zero that field is created with — the
//! same answer the pin's unloaded `m_acceleration` gives.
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
//! physical, a welded child, or a body that has never drained answers the zero
//! the cache is born with.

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
    /// (1126-1134, Pin10) answers it: the drained readout while a physical
    /// worker holds the part, and the stored cache otherwise.
    ///
    /// The two-source rule and its two corrections are [`Scene::motion`]'s and
    /// are argued there at length; what this read adds is the cache's content,
    /// which the module doc above states. The `physical` pair is the pin's
    /// `actor != null && actor.IsPhysical` (1129) with `IsPhysical` read off the
    /// group root, as `ApplyPhysics` hands every member of a linkset the root's
    /// effective flags — so a child whose own stored bit is clear inside a
    /// physical root still reads its root's body here, and a child of a
    /// non-physical root reads the cache.
    ///
    /// [`Scene::motion`]: self::motion
    fn acceleration(
        &self,
        physics: Option<&Physics>,
        local: u32,
    ) -> Result<[f32; 3], ferroan_physics::NativeError> {
        let stored = self.objects.script_part(local);
        let physical = self.objects.root_uses_physics(local).unwrap_or(false)
            && self.objects.holds_actor(local);
        if physical
            && let Some(physics) = physics
            && let Some(state) = physics.scene_prim_state(local)?
        {
            return Ok(state.acceleration);
        }
        Ok(stored.as_ref().map_or([0.0; 3], |part| part.acceleration))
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
