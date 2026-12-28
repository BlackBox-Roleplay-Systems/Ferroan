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
//   Source/OpenSim.Region.Framework/Scenes/ScenePresence.cs
//     (PhysicsCollisionUpdate 5705-5797, of which the sound half is
//      RaiseCollisionScriptEvents 7220-7368: the parcel gate ahead of its
//      try 7222-7224 with both its tests, the empty-delivery clear
//      7231-7252, the sound-list block 7261-7311 with the dispatcher's two
//      0.2 compares at 7277 for the ground and 7296 for a part, the quiet
//      arm's else 7312-7328, and the two state fields the method commits at
//      7364-7365)
//   OpenSim-NGC/OpenSim-Tranquillity @ 7dbaf74dd6d4c520d31875b7e37a31fade29323a
// Ferroan changes: Copyright (c) 2026 Ferroan contributors,
// SPDX-License-Identifier: MIT

//! The avatar's collision door and the sounds it plays (Q842b2, P4.20d2b; the
//! sound half Q842b3, P4.20d2c): `Scene::avatar_collision_update`, which takes
//! the collision set the physics worker dispatched for one avatar, rebuilds
//! that presence's collision state and plays what
//! `ScenePresence.RaiseCollisionScriptEvents` selects for it.
//!
//! This file exists because the method is a port and `src/frame.rs` is not.
//! Q842b2 built the door in `src/frame.rs` and Q842b3 added the sound body to
//! it, and the review round of 27 December named the move: a file whose body
//! follows a C# method's branches, order and replies carries the original
//! notice with its source files and the pin in its header (docs/PORTING.md
//! "File headers"), and a file of mostly original code this large cannot. The
//! run comes out of `src/frame.rs` with one change, the method's visibility to
//! `pub(super)`, which is the scope a private method of `crate::frame` had and
//! what this crate's README's module layout asks of a move; every other line
//! is the same line. `src/frame.rs` carries the `mod` declaration, the caller
//! `apply_collision_delivery` and the prim door `Scene::collision_sound`
//! (Q611) beside it, and the door's tests stay where they are:
//! `src/frame/tests/collision_sound_behaviors.rs`, `collision_sound_replay.rs`
//! and `avatar_collision.rs`.

use super::*;

impl Scene {
    /// `ScenePresence.PhysicsCollisionUpdate` (`ScenePresence.cs` 5705-5797 at
    /// Pin10 `7dbaf74dd6`): the avatar's collision door. It receives the collision
    /// set the physics worker dispatched for this avatar, updates the avatar's
    /// collision state, and raises collision script events for the avatar's
    /// attachments.
    ///
    /// Q842b2 (P4.20d2b). The pin's method is subscribed to the physics actor's
    /// `OnCollisionUpdate` event and runs synchronously on the heartbeat thread.
    /// Ferroan's frame and physics worker are two threads (D6), so the collision
    /// data crosses a bounded post and the frame drains it on its own tick.
    ///
    /// The collision plane is already applied by `character::apply` from the
    /// `CharacterAnswer.planes` field; this method will handle the script events
    /// and damage. The pin's empty `catch` at 7367 is not copied — when the
    /// script events are wired, a fault that can happen will go to the
    /// diagnostics helper, and the empty catch is recorded as a bug under
    /// `docs/tranquillity-bugs/`.
    ///
    /// The pin gates this door twice: the `IsChildAgent || IsInTransit` return at
    /// 5707-5711 and the `!ParcelAllowThisAvatarSounds && m_attachments.Count == 0`
    /// return at 7222-7224. [D-Q842b2](../../../../docs/decisions/D-Q842b2-the-avatar-door-s-two-deferred-gates.md)
    /// is the register of the deferral both gates stood under when Q842b2 recorded
    /// it; Q842b3's sound half builds the parcel gate below, and the
    /// `IsChildAgent || IsInTransit` gate is still deferred.
    ///
    /// Q842b3 (P4.20d2c) added the sound this door plays: `RaiseCollisionScriptEvents`'s
    /// sound list (7261-7311), [`crate::collision_sounds::avatar_collision_sound`] and
    /// the send window every collision sound in the region runs through. It built
    /// the parcel gate's two tests too, so a wearer on a quiet parcel keeps its
    /// collision state through the pin's `else` at 7312-7328 and hears nothing
    /// there. The script events themselves are still not built.
    pub(super) fn avatar_collision_update(&mut self, delivery: &ferroan_physics::Delivery) {
        // Find the avatar by local id. The characters map is keyed by agent UUID
        // and carries the local id the worker knows the avatar by.
        let agent = self
            .characters
            .iter()
            .find(|(_, seat)| seat.local_id == delivery.prim)
            .map(|(agent, _)| *agent);

        let Some(agent) = agent else {
            // An avatar the frame does not hold. The worker answered only what it
            // was given, so this is a bug on this side; the delivery is dropped.
            return;
        };

        // Q842b2: the pin's PhysicsCollisionUpdate computes the collision plane
        // from the contact set (5718-5743 at Pin10). Ferroan's physics worker
        // already computed the plane and applied it via character::apply, so this
        // method does not recompute it. The pin's damage block (5747-5796) is
        // not built yet; that is a later row.

        // 7222-7224: the parcel gate, ahead of the pin's `try`. Its two tests
        // are the pin's own: `nattachments` is `m_attachments.Count`, answered
        // here by [`Scene::attachments_count`] from the presence's attachment
        // list, so the return belongs to a parcel that refuses the avatar's
        // sounds *and* an avatar wearing nothing. A wearer falls through to
        // 7226 with the parcel still quiet, and the `else` at 7312-7328 below
        // walks the same contacts into the two state fields and 7364-7365
        // commits them without playing anything. That is what makes a collider
        // which struck inside the quiet parcel read as *continuing* and not as
        // started when the parcel allows sounds again: the started flag at 7292
        // is the absence of the id from `m_lastColliders`, and the quiet arm
        // put it there. A non-wearer's return sits ahead of the state commit at
        // 7364-7365 too, so that presence keeps its previous state instead.
        // The wearer's half is `a_wearer_on_a_quiet_parcel_remembers_the_contact_and_sends_nothing`.
        // `ParcelAllowThisAvatarSounds` (250-273) answers true for an
        // avatar with no land under it and for one whose own lookup throws,
        // which is what [`Scene::parcel_allows_avatar_sounds`] answers for a
        // region with no parcel map.
        let sounds_allowed = self.parcel_allows_avatar_sounds(agent);
        if !sounds_allowed && self.attachments_count(agent) == 0 {
            return;
        }

        // The pin's 7226-7366 body. The frame cannot hold the presence borrow
        // across the sends: [`Scene::send_collision_sound`] reads the presence
        // map for its audience and may write a part's sound radius, and neither
        // can run while `avatar` is borrowed. So the sound list is built inside
        // one borrow, the sends run outside it, and the state commits in a
        // second. The pin plays before it commits (7310 against 7364-7365) and
        // this keeps that order; nothing a send reads or writes is one of the
        // avatar's two fields, so the order is not observable here, and it is
        // kept because the pin's is.
        let mut sound_infos: Vec<crate::collision_sounds::SoundInfo> = Vec::new();
        let mut this_hit_land = false;
        let mut this_hit_colliders: Vec<u32> = Vec::new();
        {
            let Some(avatar) = self.presences.get_mut(&agent) else {
                // The avatar left between the worker's dispatch and this drain.
                return;
            };

            if delivery.colliders.is_empty() {
                // 7231-7252 at Pin10: the empty-update path. If the last state was
                // also empty, nothing to do. Otherwise, send collision_end and
                // land_collision_end events to the attachments, then clear the state.
                if avatar.last_colliders.is_empty() && !avatar.last_land_collide {
                    return;
                }

                // The pin sends the end events to the attachments here. Q842b2 will
                // wire the script events; for now, just clear the state.
                avatar.last_colliders.clear();
                avatar.last_land_collide = false;
                return;
            }

            if sounds_allowed {
                // 7261-7311: the sound list. Both fields the pin tracks are built
                // here whatever the list holds — `thisHitColliders.Add` and
                // `thisHitLand = true` run ahead of the 0.2 compare (7291, 7271),
                // so a contact under the gate still commits its state. The compare
                // is `ferroan_physics::collision_sound`, the pin's
                // `Math.Abs(curcontact.RelativeSpeed) > 0.2` on the dispatcher's own
                // `double` (7277 for the ground, 7296 for a part), with the
                // started flag the pin reads beside it: `!m_lastLandCollide` for
                // the ground (7272, behind the `if (startLand)` at 7273 that the
                // ground's own sound needs) and `!m_lastColliders.Contains(id)` for
                // a part (7292). A part door builds the same list from the same two fields
                // (`Scene::collision_sound`, 3021-3072); the difference is that this
                // one has no sound-type gate of its own, an avatar carrying no
                // `CollisionSoundType`.
                //
                // The delivery's order is the order the worker's contact reports
                // first named these colliders, and both loops below copy it rather
                // than sorting it. `RaiseCollisionScriptEvents` appends to
                // `thisHitColliders` while it walks `coldata.Keys` in the
                // dictionary's enumeration order (7267 and 7291 at Pin10, 7257 and
                // 7281 at Pin9) and stores the list at 7365, and `CreateColliderArgs`
                // (7163 at Pin10, 7153 at Pin9) fills an attachment's detect entries
                // in the stored order, so index zero is the first collider the frame
                // reported and not the lowest id. Q842b2.
                for (id, contact) in &delivery.colliders {
                    if *id == 0 {
                        this_hit_land = true;
                        let start_land = !avatar.last_land_collide;
                        if ferroan_physics::collision_sound(
                            contact.relative_speed.to_bits(),
                            start_land,
                        ) {
                            sound_infos.push(crate::collision_sounds::SoundInfo {
                                collider_id: 0,
                                position: contact.position,
                                relative_vel: contact.relative_speed,
                            });
                        }
                    } else {
                        this_hit_colliders.push(*id);
                        let started = !avatar.last_colliders.contains(id);
                        if ferroan_physics::collision_sound(
                            contact.relative_speed.to_bits(),
                            started,
                        ) {
                            sound_infos.push(crate::collision_sounds::SoundInfo {
                                collider_id: *id,
                                position: contact.position,
                                relative_vel: contact.relative_speed,
                            });
                        }
                    }
                }
            } else {
                // 7312-7328: the quiet parcel's own walk over the same contacts.
                // It builds the two state fields and no sound list, so the
                // contact is remembered and nothing plays. The pin's `startLand`
                // and `startedColliders` on this arm feed only the script events
                // at 7356 and 7346, which are not built, so nothing else is
                // tracked here yet.
                for (id, _) in &delivery.colliders {
                    if *id == 0 {
                        this_hit_land = true;
                    } else {
                        this_hit_colliders.push(*id);
                    }
                }
            }
        }

        // 7309-7310: the list plays on a non-empty one only, and that test sits
        // inside the pin's allowed arm, so the quiet arm's walk above leaves the
        // list empty and this is the test that answers it. The door re-reads its
        // own first test (256) inside
        // [`crate::collision_sounds::avatar_collision_sound`].
        if !sound_infos.is_empty() {
            let resolve_other = |id: u32| -> Option<crate::collision_sounds::AvatarOtherFacts> {
                // 287: `av.Scene.GetSceneObjectPart(id)`. Unlike the prim door
                // there is no group guard behind this lookup — no `IsDeleted`,
                // no `inTransit`, no throttle — so a part that resolves is a
                // surface, whatever its group is doing.
                let (other, _other_root) = self.objects.parts_of(id)?;
                Some(crate::collision_sounds::AvatarOtherFacts {
                    local_id: id,
                    material: other.material,
                    sound_type: other.collision_sound_type,
                    sound: other.collision_sound,
                    volume: other.collision_sound_volume,
                })
            };
            let sends =
                crate::collision_sounds::avatar_collision_sound(&sound_infos, &resolve_other);
            for send in sends {
                self.send_collision_sound(send);
            }
        }

        // 7364-7365: the state the next delivery's started and land-start reads.
        // The write re-acquires the presence: the sends above released it, and
        // one of them may have moved an audience, which cannot touch these two
        // fields but is not worth proving twice.
        if let Some(avatar) = self.presences.get_mut(&agent) {
            avatar.last_colliders = this_hit_colliders;
            avatar.last_land_collide = this_hit_land;
        }
    }
}
