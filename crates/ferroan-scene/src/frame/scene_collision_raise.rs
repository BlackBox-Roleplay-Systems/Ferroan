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
// Ported to Rust for Ferroan from
//   Source/OpenSim.Region.Framework/Scenes/SceneObjectPart.cs
//     (PhysicsCollision 2982-3129, of which this file carries the empty
//      update's end raise 3001-3002, the started set the two arms of the
//      sound gate build at 3050-3053 and 3084-3086, the ended loop
//      3091-3096 and the three object raises 3100-3111)
//   OpenSim-NGC/OpenSim-Tranquillity @ 7dbaf74dd6d4c520d31875b7e37a31fade29323a
// Ferroan changes: Copyright (c) 2026 Ferroan contributors,
// SPDX-License-Identifier: MIT

//! The three collision events a prim raises from one physics update
//! (Q932, P4.20d3d): [`Scene::raise_collision_end_on_empty_update`], the empty
//! update's end raise at 3001-3002, and [`Scene::raise_object_events`], the
//! started set, the ended loop and the three `SendCollisionEvent` calls at
//! 3050-3111.
//!
//! This file exists because both bodies are ports and `src/frame.rs` is not: a
//! file whose body follows a C# method's branches, order and replies carries
//! the original notice with its source files and the pin in its header
//! ([docs/PORTING.md](../../../../docs/PORTING.md) "File headers"), and a file of
//! mostly original code this large cannot. `src/frame.rs` carries the `mod`
//! declaration, the two call sites in `Scene::collision_sound` — the empty
//! branch's, ahead of its clear, and the non-empty branch's, between the sound
//! play and the state commit at 3127-3128 — and the `physics` argument the two
//! take. The five lists are half here and half there and neither half is
//! new: [`crate::collision_sounds::PartSoundState`] already holds the pin's
//! `m_lastColliders` (363) and `m_lastLandCollide` (364), and
//! `Scene::collision_sound` already builds `thisHitColliders` and
//! `thisHitLand` on its sound walk, which is Q611's. What this file adds is
//! the two lists the sound walk does not build — `startedColliders` and
//! `endedColliders` — and the calls.
//!
//! What is **not** here is the mask. `PhysicsCollision` computes
//! `combinedEvents = ScriptEvents | ParentGroup.RootPart.ScriptEvents` at
//! 2990, recomputes it inside the empty branch at 2999 and again at 3099, and
//! gates on it at 3001 and 3004 in that branch and at 3100, 3102, 3104 and
//! 3110 after it. The frame has no mask to gate on and does not read one — the
//! approximation [D256](../../../../docs/decisions/D256-the-bridge-grows-five-needs.md)
//! records for the changed mask, and the one
//! [`Scene::send_collision_event`] takes for this route;
//! the gate is the route's own scan of the held sessions, which
//! [`Scene::send_collision_event`] posts to and
//! `ferroan_scripting`'s `PostObjectCollision` arm answers. That answer is the
//! pin's, and it is the same answer: `(combinedEvents & ev) != 0` holds exactly
//! when `(ScriptEvents & ev) != 0 || (RootPart.ScriptEvents & ev) != 0`, and
//! `SendCollisionEvent` notifies the destination on the first disjunct (2942)
//! and the root on the second (2954), so a gate that is clear notifies nobody
//! and a gate that is set notifies who the two inner tests name. 3001 is the
//! one that matters most here, because it is the test in front of the empty
//! update's end raise this file does port, and its two halves are answered in
//! two places: `m_lastColliders.Count > 0` by [`Scene::send_collision_event`]'s
//! 2939 early return over the same list, and the union by the route. The
//! raises therefore run unconditionally and the route decides, which is also
//! what makes 2948's `PassCollisions` read land where the pin puts it — inside
//! the destination's own branch and nowhere else.
//!
//! The land halves are not here either: 3113-3124 with
//! `SendLandCollisionEvent` (2963-2980) and `CreateDetObjectForGround`
//! (2887-2901), and the empty branch's land end at 3004-3005, are a later row.
//! [`Scene::raise_object_events`] takes no `thisHitLand` or `startLand` for
//! that reason, and the commit of those two fields stays in
//! `Scene::collision_sound` as it was.

use super::*;

impl Scene {
    /// `PhysicsCollision`'s empty-update branch (2993-3010) on one P3.18a
    /// delivery that named no collider: the `collision_end` raise at 3001-3002,
    /// over the list the *previous* delivery committed.
    ///
    /// The branch's own two tests are the caller's and stay there — 2995's
    /// `m_lastColliders.Count == 0 && !m_lastLandCollide` return and the clear
    /// at 3007-3008 — because they are the state half of the method and
    /// [`crate::collision_sounds::PartSoundState`] is where that state lives.
    /// What is left here is the one call, and its own list test: 3001's
    /// `m_lastColliders.Count > 0` is [`Scene::send_collision_event`]'s 2939
    /// early return over the same list, so the call stands down on an empty one
    /// without this file testing it twice.
    ///
    /// 3004-3005's land end is not here; see the module header.
    pub(super) fn raise_collision_end_on_empty_update(
        &self,
        prim: u32,
        last_colliders: &[u32],
        physics: Option<&Physics>,
    ) {
        // 3001-3002: `SendCollisionEvent(scriptEvents.collision_end,
        // m_lastColliders, eventManager.TriggerScriptCollidingEnd)`. The list
        // is the previous frame's committed one and not the empty delivery's,
        // which named nothing.
        self.send_collision_event(ObjectEvent::CollisionEnd, prim, last_colliders, physics);
    }

    /// `PhysicsCollision`'s started set, ended loop and three object raises
    /// (3050-3053, 3084-3086, 3091-3111) on one delivery that named at least
    /// one collider.
    ///
    /// `colliders` is the delivery's own set in the order the worker reported
    /// it, `last_colliders` the list the previous delivery committed at
    /// 3127-3128 and `this_hit_colliders` the list the caller's sound walk has
    /// already built (3015, 3050 and 3084). The pin builds all three in one
    /// place; Ferroan's sound walk builds the third because the sound list and
    /// the collision state read the same contacts, and this file builds the
    /// first two because only the raises read them. Both walks run over the
    /// same slice in the same order, so `this_hit_colliders` and the started
    /// set agree with what one walk would have produced.
    ///
    /// The order of the three calls is the pin's and is observable: 3102's
    /// start, 3104's end, then 3110's `collision`. A script that answers two of
    /// them sees them in that order, and `collision`'s list is the *previous*
    /// frame's — 3111 passes `m_lastColliders`, not `thisHitColliders`, so a
    /// collider that struck this frame and one that struck last frame are both
    /// told, and the new one is told by `collision_start` alone.
    ///
    /// 3108's `!VolumeDetectActive` is read here and nowhere else: a detector
    /// raises start and end but not `collision`, which is the one gate of the
    /// three raises the frame owns rather than the route.
    pub(super) fn raise_object_events(
        &self,
        prim: u32,
        colliders: &[(u32, ferroan_physics::KeptContact)],
        last_colliders: &[u32],
        this_hit_colliders: &[u32],
        physics: Option<&Physics>,
    ) {
        // 3108's gate. `VolumeDetectActive` is `m_flags & PrimFlags.JointLP2P`
        // (310-318), which the store carries as
        // [`crate::stored_scene::VOLUME_DETECT`]; the caller's sound walk reads
        // the same bit inside its 3021 gate and this reads it again because the
        // two gates are the pin's two and neither is the other's.
        let volume_detect = self
            .objects
            .parts_of(prim)
            .is_some_and(|(part, _root)| part.flags & crate::stored_scene::VOLUME_DETECT != 0);

        // 3050-3053 and 3084-3086: `startedColliders`, the ids this delivery
        // named that the previous one did not. Both arms of the 3021 sound gate
        // build it the same way, and the gate reaches neither this set nor
        // `this_hit_colliders`: the two 0.2 compares, 3056 inside the started
        // test (3051) and 3036 inside `startLand` (3033), decide only whether a
        // `CollisionForSoundInfo` is built — [`ferroan_physics::collision_sound`]
        // already is that test, `!started` returning false before it reads the
        // speed — and the gate's `else` arm at 3074-3089 has neither compare.
        // The set is therefore the same under the gate and outside it, which is
        // why it is built here unconditionally, the way
        // [`Scene::collision_sound`]'s own sound walk builds `started` outside
        // its `sound_gate`. Terrain's 0 is not an object collider and never
        // enters the list (3029 and 3077 take it down the land arm).
        let mut started_colliders: Vec<u32> = Vec::new();
        for (id, _) in colliders {
            if *id == 0 {
                continue;
            }
            if !last_colliders.contains(id) {
                started_colliders.push(*id);
            }
        }

        // 3091-3096: `endedColliders`, the ids the previous delivery committed
        // that this one did not name. The loop runs the previous list in its
        // own order, which is the order the previous delivery's contacts
        // arrived in, and not this delivery's.
        let mut ended_colliders: Vec<u32> = Vec::new();
        for id in last_colliders {
            if !this_hit_colliders.contains(id) {
                ended_colliders.push(*id);
            }
        }

        // 3100-3106, the mask gate answered by the route: start first, then
        // end. An empty list posts nothing (2939), so a delivery that named
        // only terrain raises neither.
        self.send_collision_event(
            ObjectEvent::CollisionStart,
            prim,
            &started_colliders,
            physics,
        );
        self.send_collision_event(ObjectEvent::CollisionEnd, prim, &ended_colliders, physics);

        // 3108-3111: `collision` over the previous frame's list, and only for
        // a part that is not a volume detector. The list is read before the
        // caller's commit at 3127-3128, which is why this call sits ahead of
        // it and not after.
        if !volume_detect {
            self.send_collision_event(ObjectEvent::Collision, prim, last_colliders, physics);
        }
    }
}
