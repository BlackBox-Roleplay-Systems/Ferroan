// Copyright (c) 2015, InWorldz Halcyon Developers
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
// Cite LSLSystemAPI.cs 1–7 and 9–37, and the contributor lines and BSD grant at
// 1–3 of the OpenSimulator files named below. The full Halcyon terms are also in
// licenses/Halcyon.txt and the OpenSimulator terms in
// licenses/OpenSimulator-BSD-3-Clause.txt.
//
// This port remains available under the licences above and forms part of
// Ferroan's MIT-licensed work.
//
// Ported to Rust for Ferroan from
//   Source/Phlox.ScriptEngine/LSLSystemAPI.cs (llGetTorque 2141-2142,
//     llSetForce 2259-2283, llGetForce 2285-2293, llSetTorque 2295-2307,
//     llSetForceAndTorque 2309-2313, llApplyImpulse 2315-2334 and
//     llApplyRotationalImpulse 2336-2345)
//   Source/OpenSim.Region.Framework/Scenes/SceneObjectPart.cs (Force
//     1760-1781, Torque 1783-1804, ApplyImpulse 2229-2238, ApplyAngularImpulse
//     2298-2307, GetWorldRotation 2760-2765, SetForce 3809-3818, SetTorque
//     3823-3832 and the actor hand-off that carries both 5136-5148)
//   Source/OpenSim.Region.Framework/Scenes/SceneObjectGroup.cs (applyImpulse
//     3626-3642, ApplyAngularImpulse 3644-3655, GetTorque 3657-3660)
//   Source/OpenSim.Region.PhysicsModules.SharedBase/PhysicsActor.cs
//     (SetConstantForce 589, SetScriptForce 599, SetScriptTorque 606)
//   OpenMetaverse.Types/Vector3.cs 208-223 (LengthSquared), 816-845 (Normalize),
//     1557-1582 (operator*(Vector3, Quaternion))
//   OpenSim-NGC/OpenSim-Tranquillity @ 7dbaf74dd6d4c520d31875b7e37a31fade29323a
//   OpenSim-NGC/libopenmetaverse @ a3596616c1c8cf23d2cfb9c71e0b0b4dd36d7d6b
// Ferroan changes: Copyright (c) 2026 Ferroan contributors,
// SPDX-License-Identifier: MIT

//! Q464's forces, torque and the two impulses (P4.G8.1): the seven LSL calls a
//! script makes to push a prim or a wearer, and the two reads that answer what
//! `llSetForce` and `llSetTorque` left on the group's root.
//!
//! This module is the row's own, not a Q795c move, in the shape Q466's
//! `scene_targets.rs` and Q483's `scene_agent_information.rs` set: `frame.rs` is
//! busy, so the seven handlers live here from the start and that file carries
//! only the `mod` line, the seven dispatch arms and the `mod tests` line beside
//! it. The pin's bodies are `LSLSystemAPI.cs` 2141-2142 and 2259-2345 at Pin10
//! `7dbaf74dd6`, over `SceneObjectPart`'s two stored vectors (1760-1804,
//! 3809-3832), its two impulse methods (2229-2238, 2298-2307) and the actor
//! hand-off (5136-5148), and `SceneObjectGroup`'s two actor forwards
//! (3626-3655).
//!
//! Three of the seven are a store and a read of one pair, and the pair is the
//! row's whole scene state: `ScriptForces` on `RuntimeObjects`, keyed by the
//! root's local id because both the pin's writes (3811-3814, 3825-3828) and its
//! reads (1764-1767, 1787-1790) root-forward, and retired only where the part
//! leaves the region: a link and a delink keep it, the way the pin keeps
//! `m_force` and `m_torque` in two fields of the part (404-405) and its group
//! never assigns them. The pin **does** archive the pair: its writer emits a
//! `Force` and a `Torque` element for every part and its reader restores both
//! through the two property setters. Ferroan's writer emits the two elements as
//! fixed zeros and its reader lists them among the elements the object model
//! does not keep, so a stored force does not survive a round trip here. That gap
//! is the archive row's and not this one's — it predates `ScriptForces`, which
//! has no column and no serializer to restore into — and `docs/found/Q464.md`
//! section 4.6 records what closing it owes.
//!
//! The four writes that reach an actor go through four `Physics` seams in
//! `ferroan-physics`, and two of them are the row's:
//! `set_scene_prim_script_force` and `set_scene_prim_script_torque` are the
//! public route over the `RegionScene::set_script_force` and
//! `set_script_torque` pair Q127 (P3.46) ported and left `pub(crate)` and
//! dead-code-annotated until this row, while `add_scene_prim_force` and
//! `add_scene_prim_angular_force` were already public from P3.45 (Q126) for a
//! script to reach. Neither setter had a caller before this module. An impulse
//! stores nothing on the part at all: `SceneObjectGroup.applyImpulse` 3639 hands
//! it to `PhysActor.AddForce` and the next step consumes it, so the row's two
//! impulse calls leave no state for `llGetForce` to answer.
//!
//! [docs/found/Q464.md](../../../../docs/found/Q464.md) carries the survey: the
//! wearer route Ferroan has no input for (Q571a), the `PhysActor == null` guard
//! the frame answers by asking the worker which roots hold a body, the guards
//! the seven do not share, and the `PhySleep` throttle the pin runs on four of
//! the seven paths.

use super::*;

use crate::look_at::normalize_vec3;
use crate::obb::rotate_vec;
#[cfg(test)]
use crate::stored_scene::{ForceForward, ForceSeam};

/// `20000f`, the speed `llApplyImpulse` renormalizes an impulse down to
/// (`LSLSystemAPI.cs` 2329-2330). The pin compares the squared length against
/// `20000f * 20000f` and not against the length, so the comparison is made on
/// the product and not on a square root, and a vector whose squared length is
/// exactly the product is left alone.
const IMPULSE_CAP: f32 = 20000.0;

impl Scene {
    // ── Q464's forces, torque and the two impulses ──────────────────────────
    //
    // The seven handlers below run the pin's seven bodies in the order each one
    // runs its own guards, and the guards are not the same seven: `llSetForce`
    // (2270-2280) and `llApplyImpulse` (2324-2331) have a wearer branch,
    // `llSetTorque` (2299-2304), `llApplyRotationalImpulse` (2340-2342) and
    // `llApplyImpulse`'s flag test (2325) do not, only the two impulses test a
    // finite vector and only `llApplyImpulse` caps one, and the part's two
    // impulse methods add an `inTransit` test (2231, 2300) the LSL layer never
    // makes. The two reads have the fewest: `llGetForce` (2291-2292) and
    // `llGetTorque` (2142) test the host and nothing else, so a group that is
    // not physical, a child prim and a prim that stopped being physical all
    // answer what was stored on the root.

    /// The three resolutions the seven handlers open with (Q464): the calling
    /// part's local id, the group's root and the group's attachment fact. `None`
    /// for the gone or hidden part, which is the pin's `m_host?.ParentGroup ==
    /// null` at 2142, 2270, 2291, 2299, 2324 and 2340 together with its
    /// `IsDeleted` at 2270, 2299, 2324 and 2340.
    ///
    /// The pin reads `IsDeleted` in the five writes and not in the two reads, so
    /// a deleted group still answers `llGetForce` there while Ferroan's store
    /// holds no facts for it; the divergence is [docs/found/Q464.md]'s and the
    /// answer here is the null host the row's every other call gives a gone part.
    fn scene_force_part(&self, call: &SceneCall) -> Option<(u32, u32, bool)> {
        let local_id = self.scene_owner_local(&call.owner)?;
        let facts = self.objects.describe(local_id)?;
        Some((local_id, facts.root_local_id, facts.attachment))
    }

    /// `force *= m_host.GetWorldRotation()` — the turn at 2279 and 2303 for the
    /// two setters and at 2235 and 2304 for the part's two impulse methods, all
    /// four the same operator over the same absolute rotation: a root's own
    /// `RotationOffset` and a member's the root's times its own
    /// (`GetWorldRotation` 2760-2765), which `StoredScene::part_pose` answers as
    /// `world_rotation` through [`rotate_vec`], the pin's
    /// `operator*(Vector3, Quaternion)` (`Vector3.cs` 1557-1582) transcribed bit
    /// for bit.
    ///
    /// The turn is the **calling part's** and not the root's, so a local force
    /// given in a child prim is turned by the child's absolute rotation and then
    /// stored on the root (3811-3814), and the actor turns that stored vector
    /// back into the root's own frame for the body
    /// (`JoltPrim.SetScriptForce` 1883). `None` when the pose is gone, which
    /// after [`Scene::scene_force_part`] is unreachable — both exclude a hidden
    /// part — and answers the pin's null host rather than an unturned vector.
    fn turn_by_world_rotation(
        &self,
        value: [f32; 3],
        local_id: u32,
        local: bool,
    ) -> Option<[f32; 3]> {
        if !local {
            return Some(value);
        }
        let pose = self.objects.part_pose(local_id)?;
        Some(rotate_vec(value, pose.world_rotation))
    }

    /// The one argument pair the four writes read (Q464): the vector and the
    /// local flag, both bounded by the generated arm from the marker's
    /// `args=vi` or `args=vvi` before the bridge ran, so a call without either
    /// is a shape that check cannot produce and dies as an internal error.
    fn force_args(&self, call: &SceneCall) -> Option<([f32; 3], bool)> {
        let force = *call.args.vectors.first()?;
        let flag = *call.args.ints.first()?;
        Some((force, flag != 0))
    }

    /// `llSetForce` (Q464): `m_host.ParentGroup.RootPart.SetForce(force, local
    /// != 0)` (`LSLSystemAPI.cs` 2280) after the pin's four guards, the stored
    /// pair the row reads back and the forward the worker's actor keeps.
    ///
    /// The guards run in the pin's order. A gone or deleted group answers the
    /// pin's `void` (2270). A wearer branch (2271-2275) hands the vector to
    /// `World.GetScenePresence(AttachedAvatar).SetConstantForce` and returns
    /// before the flag is read, so nothing is stored on the group; Ferroan's
    /// group side carries no `AttachedAvatar` (Q571a) and there is no presence
    /// to name, so the branch answers and records
    /// ([docs/found/Q464.md](../../../../docs/found/Q464.md)). The physics flag
    /// (2276) and the actor's existence (2277-2278) are two tests here: the flag
    /// is the scene's own and `root_uses_physics` answers it, and the worker
    /// answers the actor's existence through `Physics::scene_prim_states` — a
    /// root it holds no body for is the pin's null `PhysActor`, and the call
    /// stores nothing and answers void. Two figures fall through to the store:
    /// a frame with no worker handle to ask, where the flag is the whole
    /// question, and an `Err` from the question, which the seam below takes as
    /// the stop it is.
    ///
    /// The store and the forward are the pin's two halves of `SetForce`
    /// (3816-3817) in its own order: `m_force` first, then
    /// `PhysActor?.SetScriptForce(force, local)`. Both take the vector **as the
    /// call turned it**, in region axes, and the flag says only that the script
    /// gave it in the prim's own axes — the worker keeps a second copy turned
    /// into the body's frame and turns it with the body on every step
    /// (`PhysicsActor.SetScriptForce` 599, `JoltPrim.cs` 1873-1888).
    fn set_force_value(
        &mut self,
        call: &SceneCall,
        force: [f32; 3],
        local: bool,
        physics: Option<&Physics>,
    ) -> SceneAnswer {
        let gone = SceneAnswer::Value(SceneValue::Void);
        let Some((local_id, root, attachment)) = self.scene_force_part(call) else {
            return gone;
        };
        if attachment {
            return gone;
        }
        if self.objects.root_uses_physics(root) != Some(true) {
            return gone;
        }
        // The pin's actor test (2277-2278): `PhysicsActor pa = RootPart.PhysActor;
        // if (pa == null) return;` — a root the worker holds no body for stores
        // nothing and answers void, before the turn and before the store. The
        // frame asks through `Physics::scene_prim_states`, the same worker round
        // trip the placement reconciliation rides. An `Err` falls through: the
        // seam below takes the same error, logs it and records the stop.
        if let Some(physics) = physics
            && let Ok(held) = physics.scene_prim_states(&[root])
            && matches!(held.as_slice(), [None])
        {
            return gone;
        }
        let Some(force) = self.turn_by_world_rotation(force, local_id, local) else {
            return gone;
        };
        self.objects.set_root_script_force(root, force);
        #[cfg(test)]
        self.objects
            .note_script_force_forward(ForceForward::Force { root, force, local });
        // The pin's setter answers nothing and keeps going on a refusal
        // (3817, `PhysActor?.SetScriptForce`), and the seam rides a refused
        // non-finite vector on `Ok(false)` with its own count
        // (`physics.prim-finite`), so an `Err` here is the worker being
        // stopped and is logged as the water push and the inertia hand-off
        // log theirs. What the seam answered is recorded test-build only, beside
        // the decision above, so the Q464 replay reads the delivery and not the
        // intent alone.
        if let Some(physics) = physics {
            let answer = physics.set_scene_prim_script_force(root, force, local);
            if let Err(error) = &answer {
                log::error!("ferroan-scene: the constant force did not reach the worker: {error}");
            }
            #[cfg(test)]
            self.objects.note_script_force_seam(match &answer {
                Ok(true) => ForceSeam::Took,
                Ok(false) => ForceSeam::Refused,
                Err(_) => ForceSeam::Stopped,
            });
        }
        gone
    }

    /// `llSetTorque` (Q464): `RootPart.SetTorque(torque, local != 0)`
    /// (`LSLSystemAPI.cs` 2304) after three guards, and the mirror of
    /// [`Scene::set_force_value`] in every respect but one — **it has no wearer
    /// branch**. The pin's `llSetForce` doc (2259-2264) says a worn attachment
    /// takes the force on its wearer, and `llSetTorque` (2295-2307) has no such
    /// line: an attached group's torque goes to the flag test and then to the
    /// actor, which a worn attachment has none of — the worker's body leaves
    /// with the wear, and the actor test answers the null for it the way it
    /// does for any root without a placed body (2301-2302). The asymmetry is
    /// the pin's and is recorded, not repaired.
    fn set_torque_value(
        &mut self,
        call: &SceneCall,
        torque: [f32; 3],
        local: bool,
        physics: Option<&Physics>,
    ) -> SceneAnswer {
        let gone = SceneAnswer::Value(SceneValue::Void);
        let Some((local_id, root, _attachment)) = self.scene_force_part(call) else {
            return gone;
        };
        if self.objects.root_uses_physics(root) != Some(true) {
            return gone;
        }
        // The pin's actor test (2301-2302), with no wearer branch ahead of it:
        // the same question to the same worker round trip as in
        // [`Scene::set_force_value`], and the same fall-through on an `Err`.
        if let Some(physics) = physics
            && let Ok(held) = physics.scene_prim_states(&[root])
            && matches!(held.as_slice(), [None])
        {
            return gone;
        }
        let Some(torque) = self.turn_by_world_rotation(torque, local_id, local) else {
            return gone;
        };
        self.objects.set_root_script_torque(root, torque);
        #[cfg(test)]
        self.objects
            .note_script_force_forward(ForceForward::Torque {
                root,
                torque,
                local,
            });
        if let Some(physics) = physics {
            let answer = physics.set_scene_prim_script_torque(root, torque, local);
            if let Err(error) = &answer {
                log::error!("ferroan-scene: the constant torque did not reach the worker: {error}");
            }
            #[cfg(test)]
            self.objects.note_script_force_seam(match &answer {
                Ok(true) => ForceSeam::Took,
                Ok(false) => ForceSeam::Refused,
                Err(_) => ForceSeam::Stopped,
            });
        }
        gone
    }

    /// `llSetForce` (Q464): the pin's body at `LSLSystemAPI.cs` 2266-2283, the
    /// argument pair out of the marker's `args=vi` and the rest to
    /// [`Scene::set_force_value`], which `llSetForceAndTorque` shares.
    pub(super) fn scene_set_force(
        &mut self,
        call: &SceneCall,
        physics: Option<&Physics>,
    ) -> SceneAnswer {
        match self.force_args(call) {
            Some((force, local)) => self.set_force_value(call, force, local, physics),
            None => SceneAnswer::Failed("llSetForce arrived without its pair".into()),
        }
    }

    /// `llGetForce` (Q464): `m_host.ParentGroup.RootPart.Force`
    /// (`LSLSystemAPI.cs` 2292), the root's stored `m_force` and nothing else —
    /// no deleted test (2291 tests the host alone), no physics flag, no actor.
    /// The pin's doc (2286-2287) says why: the answer is YEngine's stored vector
    /// "rather than the physics actor's, which an engine need not keep". A prim
    /// that is not physical, a child prim and a prim that stopped being physical
    /// all answer the root's stored vector, which is what the dispatch asked
    /// this row to pin.
    pub(super) fn scene_get_force(&self, call: &SceneCall) -> SceneAnswer {
        let Some((_, root, _)) = self.scene_force_part(call) else {
            // 2291: the null host answers the zero vector.
            return SceneAnswer::Value(SceneValue::Vector([0.0; 3]));
        };
        SceneAnswer::Value(SceneValue::Vector(self.objects.root_script_force(root)))
    }

    /// `llSetTorque` (Q464): the pin's body at 2295-2307, as
    /// [`Scene::scene_set_force`] is for the force.
    pub(super) fn scene_set_torque(
        &mut self,
        call: &SceneCall,
        physics: Option<&Physics>,
    ) -> SceneAnswer {
        match self.force_args(call) {
            Some((torque, local)) => self.set_torque_value(call, torque, local, physics),
            None => SceneAnswer::Failed("llSetTorque arrived without its pair".into()),
        }
    }

    /// `llGetTorque` (Q464): `m_host?.ParentGroup?.RootPart.Torque ??
    /// Vector3.Zero` (`LSLSystemAPI.cs` 2142), the root's stored `m_torque`, as
    /// [`Scene::scene_get_force`] is for the force. `SceneObjectGroup.GetTorque`
    /// (3657-3660) is the same read and no row calls it.
    pub(super) fn scene_get_torque(&self, call: &SceneCall) -> SceneAnswer {
        let Some((_, root, _)) = self.scene_force_part(call) else {
            return SceneAnswer::Value(SceneValue::Vector([0.0; 3]));
        };
        SceneAnswer::Value(SceneValue::Vector(self.objects.root_script_torque(root)))
    }

    /// `llSetForceAndTorque` (Q464): the pin's body is the two calls and nothing
    /// else — `llSetForce(force, local); llSetTorque(torque, local);`
    /// (`LSLSystemAPI.cs` 2311-2312) — so this runs the same two handlers in the
    /// same order over one `args=vvi` pair rather than merging their guards.
    /// The order is observable: a wearer group takes no constant force from the
    /// first, whose wearer branch answers before the store, and takes the torque
    /// from the second only while the worker still holds a body for it — wear
    /// retires the body before the next request is answered, so in production
    /// the second stops at the missing actor too (2301-2302), the way the pin
    /// does; a group that is not physical takes neither, each by its own flag.
    /// The pin answers a worn group's force the other way round — it reaches
    /// the presence (2271-2275), which Ferroan has no input for (Q571a) — which
    /// [docs/found/Q464.md](../../../../docs/found/Q464.md) 4.1 records.
    pub(super) fn scene_set_force_and_torque(
        &mut self,
        call: &SceneCall,
        physics: Option<&Physics>,
    ) -> SceneAnswer {
        let Some((force, torque)) = call.args.vectors.first().zip(call.args.vectors.get(1)) else {
            return SceneAnswer::Failed(
                "llSetForceAndTorque arrived without its two vectors".into(),
            );
        };
        let Some(flag) = call.args.ints.first() else {
            return SceneAnswer::Failed(
                "llSetForceAndTorque arrived without its local flag".into(),
            );
        };
        let local = *flag != 0;
        let force = self.set_force_value(call, *force, local, physics);
        let torque = self.set_torque_value(call, *torque, local, physics);
        // The pin's body answers the second call's `void` and discards the
        // first's, and neither handler can fail once its arguments arrived, so
        // the two answers are the same value and either is the row's.
        drop(force);
        torque
    }

    /// `llApplyImpulse` (Q464): `m_host.ApplyImpulse(force, local != 0)`
    /// (`LSLSystemAPI.cs` 2331) after the pin's four tests and its cap, then the
    /// part's own `inTransit` test (2231-2232) and turn (2234-2235), then the
    /// group's actor forward (`SceneObjectGroup.applyImpulse` 3635-3640) with the
    /// pin's `false` under its own comment "false to be applied as a impulse"
    /// (3638), which `JoltPrim.AddForce` reads as `force / _module.LastTimeStep`
    /// against a `true`'s `force * _module.PushForceScale` (`JoltPrim.cs` 2475).
    /// The wearer's branch is `ScenePresence.PushForce`'s `true` (6298-6301), a
    /// flag `JoltCharacter.AddForce` (477-482) does not read.
    ///
    /// The finite test (2328) runs **before** the cap (2329-2330) and the pin's
    /// own comment says why: the cap's comparison lets a NaN through, since
    /// `NaN > x` is false, and turns an infinity into a NaN, since
    /// `inf/inf` is a NaN. Both are dropped here as they are dropped there, with
    /// no readout — the pin reports nothing on either path and the drop is the
    /// reference's own, so no limit id enters ([docs/found/Q464.md]).
    ///
    /// The impulse stores nothing on the group. A wearer group pushes the
    /// wearer instead (3628-3632, `ScenePresence.PushForce`), and Ferroan has no
    /// route to a presence's push (Q571a), so that branch answers and records.
    /// A root the worker holds no body for is the group's null actor (3635-3636)
    /// as well: the impulse is dropped in silence rather than forwarded to the
    /// seam to be refused and logged, as the two setters' actor gate drops a
    /// constant force the worker holds no body for.
    pub(super) fn scene_apply_impulse(
        &mut self,
        call: &SceneCall,
        physics: Option<&Physics>,
    ) -> SceneAnswer {
        let gone = SceneAnswer::Value(SceneValue::Void);
        let Some((local_id, root, attachment)) = self.scene_force_part(call) else {
            return gone;
        };
        // 2325: `!IsAttachment && (Flags & Physics) == 0`. A worn group takes the
        // impulse with no physics flag; every other group needs it.
        if !attachment && self.objects.root_uses_physics(root) != Some(true) {
            return gone;
        }
        let Some(force) = call.args.vectors.first().copied() else {
            return SceneAnswer::Failed("llApplyImpulse arrived without its force".into());
        };
        let Some(flag) = call.args.ints.first() else {
            return SceneAnswer::Failed("llApplyImpulse arrived without its local flag".into());
        };
        // 2328, per component: `float.IsFinite` is the test on each of the three.
        if !force.iter().all(|component| component.is_finite()) {
            return gone;
        }
        // 2329-2330: `LengthSquared() > 20000f * 20000f`, then
        // `Vector3.Normalize(in force) * 20000f` — the unit vector's three
        // components each times the cap, and not the vector times a reciprocal,
        // which rounds differently (`look_at.rs`'s probe fixed the divide
        // shape). `LengthSquared` is the three squares summed left to right
        // (`Vector3.cs` 208-223), the order the pin's comparison reads.
        let squared = force[0] * force[0] + force[1] * force[1] + force[2] * force[2];
        let force = if squared > IMPULSE_CAP * IMPULSE_CAP {
            let unit = normalize_vec3(force);
            [
                unit[0] * IMPULSE_CAP,
                unit[1] * IMPULSE_CAP,
                unit[2] * IMPULSE_CAP,
            ]
        } else {
            force
        };
        // 2231-2232, the part's own guard, which the LSL layer never makes.
        if self.objects.in_transit(local_id) {
            return gone;
        }
        let Some(force) = self.turn_by_world_rotation(force, local_id, *flag != 0) else {
            return gone;
        };
        if attachment {
            // 3628-3632: `avatar?.PushForce(impulse)`. No Ferroan route (Q571a).
            return gone;
        }
        // The pin's actor test, in the group's non-attachment branch
        // (`SceneObjectGroup.applyImpulse` 3635-3636): `PhysicsActor pa =
        // RootPart.PhysActor; if (pa is not null) pa.AddForce(impulse, false);`.
        // A root the worker holds no body for is the pin's null actor: the impulse
        // is dropped in silence, not sent to the seam below to answer
        // `Err(NativeError::Body)` and log where the pin logs nothing. The same
        // question the setters ask in `set_force_value`, after the turn and in the
        // branch the wearer test left; an `Err` falls through, as it does there.
        if let Some(physics) = physics
            && let Ok(held) = physics.scene_prim_states(&[root])
            && matches!(held.as_slice(), [None])
        {
            return gone;
        }
        #[cfg(test)]
        self.objects
            .note_script_force_forward(ForceForward::Impulse { root, force });
        if let Some(physics) = physics {
            let answer = physics.add_scene_prim_force(root, force, false);
            if let Err(error) = &answer {
                log::error!("ferroan-scene: the impulse did not reach the worker: {error}");
            }
            #[cfg(test)]
            self.objects.note_script_force_seam(match &answer {
                Ok(()) => ForceSeam::Took,
                Err(_) => ForceSeam::Stopped,
            });
        }
        gone
    }

    /// `llApplyRotationalImpulse` (Q464): `m_host.ApplyAngularImpulse(force,
    /// local != 0)` (`LSLSystemAPI.cs` 2342) after two guards, then the part's
    /// `inTransit` test and turn (2300-2306), then the group's actor forward
    /// (`SceneObjectGroup.ApplyAngularImpulse` 3646-3654) with the pin's
    /// `false`.
    ///
    /// Two of the impulse's neighbours are absent here and the pin's own body is
    /// the reason: there is **no finite test and no cap** (contrast 2328-2330),
    /// so a non-finite torque travels to the worker and is refused there by
    /// `JoltPrim.AddAngularForce`'s own four-test guard, `_body.IsValid ||
    /// !_isPhysical || _selected || !force.IsFinite()` (2488-2489) — the same
    /// four tests `AddForce` carries at 2473-2474, and neither calls
    /// `NonFiniteGuard.Rejected`, so the pin drops one silently. The
    /// `LimitTorque` cut at 2490 is not what such a torque meets; it runs only
    /// on a finite torque past `BodyMaxAngularSpeed`. Ferroan's seam refuses with
    /// `NativeError::Bounds` and counts nothing, as the pin counts nothing, and
    /// the log line below is the one place the two differ out loud.
    ///
    /// There is also **no wearer branch**: the group's own method runs the actor
    /// test at 3646 before `!IsAttachment` at 3649, so a worn group -- whose body
    /// the wear retired to a null actor -- takes the flag test at 2341, the actor
    /// test, and then nothing. This handler asks the worker that same actor
    /// question ahead of its own attachment test, in the pin's order.
    pub(super) fn scene_apply_rotational_impulse(
        &mut self,
        call: &SceneCall,
        physics: Option<&Physics>,
    ) -> SceneAnswer {
        let gone = SceneAnswer::Value(SceneValue::Void);
        let Some((local_id, root, attachment)) = self.scene_force_part(call) else {
            return gone;
        };
        // 2341: the flag, with no attachment exception.
        if self.objects.root_uses_physics(root) != Some(true) {
            return gone;
        }
        let Some(torque) = call.args.vectors.first().copied() else {
            return SceneAnswer::Failed(
                "llApplyRotationalImpulse arrived without its torque".into(),
            );
        };
        let Some(flag) = call.args.ints.first() else {
            return SceneAnswer::Failed(
                "llApplyRotationalImpulse arrived without its local flag".into(),
            );
        };
        // 2300-2301, the part's own guard.
        if self.objects.in_transit(local_id) {
            return gone;
        }
        let Some(torque) = self.turn_by_world_rotation(torque, local_id, *flag != 0) else {
            return gone;
        };
        // The pin's actor test, which the group runs *before* its `!IsAttachment`
        // test (`SceneObjectGroup.ApplyAngularImpulse` 3646-3649): `PhysicsActor
        // pa = RootPart.PhysActor; if (pa is not null) { if (!IsAttachment)
        // pa.AddAngularForce(impulse, false); }`. A root the worker holds no body
        // for is the pin's null actor: the torque is dropped in silence, ahead of
        // the attachment test below in the pin's own order. The same question the
        // setters ask in `set_force_value`; an `Err` falls through, as it does there.
        if let Some(physics) = physics
            && let Ok(held) = physics.scene_prim_states(&[root])
            && matches!(held.as_slice(), [None])
        {
            return gone;
        }
        // 3649: `!IsAttachment`, after the actor test at 3646.
        if attachment {
            return gone;
        }
        #[cfg(test)]
        self.objects
            .note_script_force_forward(ForceForward::AngularImpulse { root, torque });
        if let Some(physics) = physics {
            let answer = physics.add_scene_prim_angular_force(root, torque, false);
            if let Err(error) = &answer {
                log::error!("ferroan-scene: the angular impulse did not reach the worker: {error}");
            }
            // A non-finite torque is refused here and not on `Ok(false)`: the
            // impulse seam carries no bool, so the guard's refusal is the `Err`
            // the note above records and not a `Refused`.
            #[cfg(test)]
            self.objects.note_script_force_seam(match &answer {
                Ok(()) => ForceSeam::Took,
                Err(_) => ForceSeam::Stopped,
            });
        }
        gone
    }
}
