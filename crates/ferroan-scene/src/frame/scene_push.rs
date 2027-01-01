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
// Also cited, under its own notice (BSD-3-Clause (Halcyon)):
//   Source/Phlox.ScriptEngine/LSLSystemAPI.cs.
// Also cited, under its own notice (Apache-2.0):
//   Source/InWorldz.Phlox/Glue/SyscallShim.cs.
// Also cited, under its own notice (MPL-2.0):
//   Source/OpenSim.Region.PhysicsModules.Jolt/JoltCharacter.cs,
//   Source/OpenSim.Region.PhysicsModules.Jolt/JoltScene.cs.
//
// Ported to Rust for Ferroan from
//   Source/Phlox.ScriptEngine/LSLSystemAPI.cs
//   Source/InWorldz.Phlox/Glue/SyscallShim.cs
//   Source/OpenSim.Region.Framework/Scenes/SceneObjectPart.cs
//   Source/OpenSim.Region.Framework/Scenes/SceneObjectGroup.cs
//   Source/OpenSim.Region.Framework/Scenes/ScenePresence.cs
//   Source/OpenSim.Region.PhysicsModules.Jolt/JoltCharacter.cs
//   Source/OpenSim.Framework/EstateSettings.cs
//   Source/OpenSim.Region.PhysicsModules.Jolt/JoltScene.cs
//   OpenSim-NGC/OpenSim-Tranquillity @ 7dbaf74dd6d4c520d31875b7e37a31fade29323a
// Ferroan changes: Copyright (c) 2026 Ferroan contributors,
// SPDX-License-Identifier: MIT

//! Q468 (P4.G8.5), the script push row: the `llPushObject` scene call, whose
//! avatar push in the physics already landed (Q149, #988) and whose script
//! side — who may push whom, the parcel's push restriction, the distance and
//! mass scaling and an attachment as the source — lands here.
//!
//! The row lands here and not in `frame.rs` because that file is busy: this
//! module is one `impl Scene` block beside the others Q795c split out, and
//! `frame.rs` carries only the one `mod` line and the dispatch arm that reach
//! it, the shape Q483's and Q480a's rows set.
//!
//! The pin's body is `LSLSystemAPI.cs` 6588-6695 at Pin10 `7dbaf74dd6`, and
//! its shim is `Shim_llPushObject` (`SyscallShim.cs` 2748-2757, table slot
//! 165, in `Source/InWorldz.Phlox/Glue/`): it pops the `local` integer, the
//! `ang_impulse` and the `impulse` vectors and the `id` string in reverse and
//! calls the body. The body refuses a null host, an id that does not parse or
//! a zero id (6590), resolves the target as an avatar
//! (`World.GetScenePresence`, 6601-6613: the target's `PhysicsActor`, the
//! god check at 6606 and the seat part's position at 6610-6612) or a prim
//! (`World.GetSceneObjectPart`, 6616-6621: the attachment-or-`PhysActor`
//! guard at 6618 and the position at 6619, with 6620 allowing a prim push at
//! once), runs the who-may-push rules for an avatar target (6623-6659, the
//! SL wiki's `LlPushObject` page the pin's own comment names), attenuates
//! past 17 m (6663-6674), turns the impulse by the target's own rotation when
//! `local` is set (6685-6686 on the avatar; 2234-2235 of
//! `SceneObjectPart.ApplyImpulse` on the prim) and delivers: `AddForce` with
//! the push form on an avatar (6687), `ApplyImpulse(applied, local != 0)` on
//! a prim (6690-6693). Both turns are `Vector3 * Quaternion`, the matrix form
//! [`crate::obb::rotate_vec`] transcribes and the polynomial rewrite
//! [`crate::motion::rotate_by_quat`] only approximates.
//!
//! The delivery chain past those two lines is the pin's own: a prim's
//! `ApplyImpulse` (`SceneObjectPart.cs` 2229-2238) returns for a group that is
//! in transit (2231-2232) — the port of `SceneObjectGroup.inTransit`, which
//! [`crate::stored_scene::StoredScene::in_transit`] answers over the ids a
//! crossing marked — and otherwise turns the impulse by the addressed part's
//! `GetWorldRotation` when `local` is set and hands it to the group; the
//! group's `applyImpulse` (`SceneObjectGroup.cs` 3626-3642)
//! forwards an attachment to its wearer's `ScenePresence.PushForce`
//! (`ScenePresence.cs` 6298-6301, `PhysicsActor?.AddForce(impulse, true)`)
//! and anything else to the root's actor as `AddForce(impulse, false)`,
//! "false to be applied as a impulse". On the avatar side
//! `JoltCharacter.AddForce` (`JoltCharacter.cs` 477-482) divides the force by
//! the character's mass — the seam [`ferroan_physics::Physics::
//! add_scene_character_force`] ports, mass and non-finite guard included —
//! and its `AddAngularForce` (483) is inert, which is why the body never
//! reads the third argument: `ang_impulse` crosses the binding as the
//! marker's second vector and this handler leaves it unread, as the pin's
//! does. The estate test the rules read is
//! `EstateSettings.IsEstateManagerOrOwner` (`EstateSettings.cs` 376-379: the
//! estate owner or a manager of the estate).
//!
//! The rules' land read is `World.LandChannel.GetLandObject` (6635, 6643),
//! which [`crate::parcels::ParcelMap::at_metres`] ports truncating, and the
//! parcel bit is `ParcelFlags.RestrictPushObject`
//! ([`crate::parcels::edit::flags::RESTRICT_PUSH_OBJECT`], the 1 << 21 bit —
//! not the region's `RestrictPushing` setting, which 6593 reads separately).
//! The attenuation distance is `(pusheePos - m_host.AbsolutePosition).
//! Length()`, and OpenMetaverse's `Vector3.Length()` is `MathF.Sqrt` — a
//! float sqrt on both its SSE4.1 and its scalar paths — so the port squares
//! left-to-right under a float sqrt, the shape [`crate::cast_ray`] and
//! [`crate::obb`] already carry, and **not** [`crate::sound::distance`],
//! which ports `Vector3.Distance`'s double sqrt.
//!
//! The last line of the body, `PhySleep()` (6694, "Halcyon's, once a push is
//! allowed"), is not modelled: the physics row's sleep bookkeeping is D147's,
//! and the frame's step consumes a pending push on its own schedule. The
//! divergence docs/found/Q468.md records, with the root-owner host id and the
//! one-frame placement window.
//!
//! The avatar's handle is the frame thread's own: 6605's `PhysicsActor` and
//! 6618's are read from [`Scene::characters`], Q153c's seat map, and the seat's
//! world rotation comes from [`Scene::seated_stand_seat`] over both of
//! Ferroan's sit doors, as `ScenePresence.GetWorldRotation` (1062-1073) reads
//! the pin's one `ParentPart`.

use super::*;

/// `PUSH_ATTENUATION_DISTANCE` (6665): past this many metres the push loses
/// force, the wiki's 17 m.
const PUSH_ATTENUATION_DISTANCE: f32 = 17.0;
/// `PUSH_ATTENUATION_SCALE` (6666): the metres over which the attenuation
/// ramps from none to the hyperbolic tail, the wiki's 5 m.
const PUSH_ATTENUATION_SCALE: f32 = 5.0;

/// What a delivered push reaches, and under which local id: the frame's two
/// worker seams, an avatar's Jolt character handle (6687's `AddForce` with
/// the push form) or a group's root (3639's `AddForce` with the impulse
/// form). `Copy` so the test record can carry it by value.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) enum PushTarget {
    /// The root part's local id, the group's actor under 3635-3639.
    Prim(u32),
    /// The avatar's Jolt character handle, `ScenePresence.PhysicsActor`'s
    /// counterpart (6605's guard and 6687's delivery read the same actor).
    Avatar(u32),
}

/// One delivered push, as [`Scene::push_forwarded`] records it. The pin's
/// own test recorder (`PushObjectTests.cs`'s `Recorder` actor, whose
/// `Forces` list the cases read) keeps what the handler hands the worker,
/// and the push replays compare the two.
#[cfg(test)]
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct PushForward {
    /// Where the push was delivered.
    pub target: PushTarget,
    /// The force after the attenuation and the `local` turn, the bits the
    /// recorder would hold.
    pub force: [f32; 3],
}

/// 6663-6674, the attenuation: the distance from the host to the pushee
/// under `Vector3.Length()`'s float sqrt (the module doc's paragraph on the
/// two OpenMetaverse norms), and past 17 m the hyperbolic ramp `1 /
/// (1 + (distance - 17) / 5)` against the impulse, component-wise — the
/// pin's `impulse * attenuation` is OpenMetaverse's scalar-times-vector,
/// which multiplies each component.
fn push_attenuated(impulse: [f32; 3], pushee_pos: [f32; 3], host_pos: [f32; 3]) -> [f32; 3] {
    let dx = pushee_pos[0] - host_pos[0];
    let dy = pushee_pos[1] - host_pos[1];
    let dz = pushee_pos[2] - host_pos[2];
    // `MathF.Sqrt` of the left-to-right squared length, the port
    // `cast_ray.rs` and `obb.rs` already carry for the same norm.
    let distance = (dx * dx + dy * dy + dz * dz).sqrt();
    if distance > PUSH_ATTENUATION_DISTANCE {
        let normalized = 1.0 + (distance - PUSH_ATTENUATION_DISTANCE) / PUSH_ATTENUATION_SCALE;
        let attenuation = 1.0 / normalized;
        [
            impulse[0] * attenuation,
            impulse[1] * attenuation,
            impulse[2] * attenuation,
        ]
    } else {
        impulse
    }
}

impl Scene {
    /// `llPushObject` (Q468, P4.G8.5): the pin's body at `LSLSystemAPI.cs`
    /// 6588-6695, in its own order. Every refusal — the null host, the id
    /// that does not parse or is zero, the avatar without its actor, the god
    /// another owner must not push, the unplaced prim, the rules' refusals —
    /// answers the pin's silence with nothing run, and the call's only
    /// answer shape is void, as the marker names. The three `Failed` shapes
    /// below are the internal mismatch a production call cannot carry: the
    /// generated dispatch checks the call's argument counts against the
    /// marker's `args` before this handler runs, and the bridge's readers
    /// raise on a wrong-typed or missing argument, so a missing key, vector
    /// or integer arrives only from a malformed direct call. An absent key is
    /// the third of those three and not a fourth shape beside them — 6590 is
    /// never reached without an id, and an id that is there but does not
    /// parse, or parses to the nil, is the `TryParse` failure 6590 answers
    /// with a silent return, which this handler refuses. The repo's key
    /// handlers' `Failed` guards (Q496's, Q573's) sit behind pins that answer
    /// a value this one never does.
    pub(super) fn scene_push_object(
        &mut self,
        call: &SceneCall,
        physics: Option<&Physics>,
    ) -> SceneAnswer {
        let refused = || SceneAnswer::Value(SceneValue::Void);
        // 6590, first condition: the null host. The stored scene's own
        // resolution answers it, as the collision filter's does.
        let Some(host_local) = self.scene_owner_local(&call.owner) else {
            return refused();
        };
        let Some(host) = self.objects.describe(host_local) else {
            return refused();
        };
        // The host's `AbsolutePosition` (6663), the addressed part's own
        // world position; a part the pose layers cannot read is absent as
        // the null host is (`PartPose`'s contract, Q432c).
        let Some(host_pose) = self.objects.part_pose(host_local) else {
            return refused();
        };
        // 6590's id: the parser Ferroan ports as `omv_uuid`, and the nil —
        // the unparseable and the zero key alike — for anything else, the
        // one shape 6590's two tests share.
        let Some(key) = call.args.texts.first() else {
            return SceneAnswer::Failed("llPushObject arrived without its id".into());
        };
        let Ok(text) = std::str::from_utf8(key) else {
            return refused();
        };
        let target = crate::omv_uuid(text);
        if target.is_nil() {
            return refused();
        }
        let Some(&impulse) = call.args.vectors.first() else {
            return SceneAnswer::Failed("llPushObject arrived without its impulse".into());
        };
        let Some(&local) = call.args.ints.first() else {
            return SceneAnswer::Failed("llPushObject arrived without its local flag".into());
        };
        // 6593: the region's setting, read once before the branches.
        let push_restricted = self.region_info.settings.restrict_pushing;
        // 6601: the avatar branch first, as the pin's presence lookup is.
        if let Some((position, rotation)) = self
            .presences
            .get(&target)
            .map(|avatar| (avatar.pose.position, avatar.pose.rotation))
        {
            // 6605: the avatar without its physics actor takes no push. The
            // actor's counterpart here is the Jolt character the frame thread
            // holds for this presence — Q153c's seat map, the frame half of
            // `JoltScene._avatars` (`JoltScene.cs` 1196-1197), keyed by the
            // agent id — and a seat the worker has not answered is that null
            // actor: there is nothing to push. A region the stand-in owns holds
            // no seats and refuses here too, as D38's default leaves it.
            let Some(handle) = self.placed_character(target) else {
                return refused();
            };
            // 6606: a god is pushed by no one but itself — the host's own
            // owner id, the root's on this side (the found doc's row).
            if self.viewer_is_god(target) && host.owner_id != target {
                return refused();
            }
            // The pin has one seat, `ParentPart`, and Ferroan writes it on two
            // doors; [`Scene::seated_stand_seat`] is the read the stand takes
            // over both, and 6610-6612's position and 6686's rotation read the
            // same part. [`crate::stored_scene::PartPose`] carries both reads of
            // it: `world_position` is `AbsolutePosition` (1367) and
            // `world_rotation` is `GetWorldRotation` (2760-2765).
            let seat_pose = self
                .seated_stand_seat(target)
                .and_then(|(part, _)| self.objects.local_id_of_uuid(part))
                .and_then(|part_local| self.objects.part_pose(part_local));
            // 6610-6612: the seat part's `AbsolutePosition` when seated,
            // the avatar's own otherwise; Ferroan's sit path stores the
            // seated world position on the pose as well
            // (`physics_sit.rs`'s `seated_world_position`), so an
            // unresolvable seat part falls back to the same number the
            // pin's second arm reads.
            let pushee_pos = seat_pose.map_or(position, |pose| pose.world_position);
            // 6623-6659: the rules, and 6661 their answer. The restricted
            // branch's null-land return (6636) and the `!pushAllowed`
            // return are the same observable refusal, so the helper
            // answers false for both.
            if !self.push_allowed_for_avatar(push_restricted, host.owner_id, target, pushee_pos) {
                return refused();
            }
            let applied = push_attenuated(impulse, pushee_pos, host_pose.world_position);
            // 6685-6686: `local` turns the impulse by the avatar's
            // `GetWorldRotation`, which (`ScenePresence.cs` 1062-1073) is the
            // seat part's `GetWorldRotation` **times** the presence's own while
            // it sits on an object, and the presence's own otherwise. The pose
            // keeps the latter on both sit doors — `physics_sit.rs` stores the
            // pre-root composition and `frame.rs` the sit target's — so the
            // handler composes the product, the read Q528's `osNpcGetRot`
            // already takes.
            let applied = if local != 0 {
                let world = seat_pose.map_or(rotation, |pose| {
                    crate::obb::quat_mul(pose.world_rotation, rotation)
                });
                // 2234-2235 turns with `Vector3 * Quaternion`, the matrix form
                // [`crate::obb::rotate_vec`] transcribes; the polynomial rewrite
                // [`crate::motion::rotate_by_quat`] makes rounds differently
                // and is not the pin's bits.
                crate::obb::rotate_vec(applied, world)
            } else {
                applied
            };
            // 6676-6687: the delivery re-reads the actor and refuses a null
            // one; nothing between 6605's guard and here can change it on
            // the frame thread, so the handle already in hand is the re-read,
            // and the pin's `pushforce` flag is what
            // [`ferroan_physics::Physics::add_scene_character_force`] and
            // the mass division it ports answer.
            self.send_push(physics, PushTarget::Avatar(handle), applied);
            return SceneAnswer::Value(SceneValue::Void);
        }
        // 6616-6621: the prim branch. The addressed part — any part of a
        // linkset, as `GetSceneObjectPart` resolves — and its group's facts.
        let Some(target_local) = self.objects.local_id_of_uuid(target) else {
            return refused();
        };
        let Some(facts) = self.objects.describe(target_local) else {
            return refused();
        };
        let Some(pushee_pose) = self.objects.part_pose(target_local) else {
            return refused();
        };
        // 6618: an unplaced part takes no push, an attachment does — its
        // delivery reads the wearer's actor instead (3630-3631). The placed
        // record is the worker's `PhysActor` counterpart here, as the sit
        // path's `part_has_actor` reads it, and the addressed part's own
        // record, as 6618 reads its `PhysActor`.
        if !facts.attachment
            && !self
                .physics_placed
                .get(&facts.root_local_id)
                .is_some_and(|prims| prims.iter().any(|prim| prim.local == target_local))
        {
            return refused();
        }
        // 6620: a prim is allowed at once — the rules above are the avatar's
        // — and 6619's position is the addressed part's own.
        let applied = push_attenuated(
            impulse,
            pushee_pose.world_position,
            host_pose.world_position,
        );
        // 2231-2232: `ApplyImpulse` returns for a group that is in transit,
        // ahead of its own turn and of `applyImpulse` at 2237. A crossing marks
        // every local id of the group and leaves the parts in the scene, and
        // the physics body is not taken for the crossing, so the part above
        // still reads placed and this is the guard that drops the push.
        if self.objects.in_transit(facts.root_local_id) {
            return refused();
        }
        // 2234-2235: `ApplyImpulse`'s own turn, by the addressed part's
        // `GetWorldRotation` — a root's own, a child's the root's times its
        // own, which [`crate::stored_scene::PartPose::world_rotation`]
        // already composes. The pin's operator is `Vector3 * Quaternion`, the
        // matrix form [`crate::obb::rotate_vec`] transcribes; the polynomial
        // rewrite [`crate::motion::rotate_by_quat`] makes rounds differently
        // and is not the pin's bits.
        let applied = if local != 0 {
            crate::obb::rotate_vec(applied, pushee_pose.world_rotation)
        } else {
            applied
        };
        if facts.attachment {
            // 3630-3631: the group forwards to its wearer's presence, whose
            // `PushForce` (6298-6301) is null-conditional twice over — no
            // wearer and no actor each take the push in silence, as the
            // pin's `?.` do. The actor is the wearer's character seat, read
            // the same way 6605 reads it.
            if let Some(wearer) = self.wearer_of(facts.root_local_id)
                && let Some(handle) = self.placed_character(wearer)
            {
                self.send_push(physics, PushTarget::Avatar(handle), applied);
            }
        } else {
            // 3635-3639: the root's actor, as the impulse form — the seam's
            // `push` flag false divides by the last step, the pin's `false`.
            self.send_push(physics, PushTarget::Prim(facts.root_local_id), applied);
        }
        SceneAnswer::Value(SceneValue::Void)
    }

    /// 6623-6659, the who-may-push rules for an avatar target: the host's
    /// owner may always (6629, which covers an attachment pushing its
    /// wearer — the host is the attachment's root's owner there, and the
    /// target the wearer); under the region's restriction (6633) the push
    /// needs the host's owner to be the owner of the land under the pushee
    /// or an estate manager or owner, and a null land refuses (6636);
    /// unrestricted (6641) a null land allows (6644-6646), the parcel's
    /// `RestrictPushObject` bit puts the same host-owner test over the push
    /// (6648-6652) and anything else allows (6654-6656). Both tests read
    /// `m_host.OwnerID` and never the pushee's (6637, 6650), so a stranger
    /// on the land of a parcel its own owner restricts is refused.
    fn push_allowed_for_avatar(
        &self,
        push_restricted: bool,
        host_owner: Uuid,
        target: Uuid,
        pushee_pos: [f32; 3],
    ) -> bool {
        if host_owner == target {
            return true;
        }
        // The land under the pushee, `GetLandObject`'s truncating port;
        // `None` is the pin's null land, and no land loaded is the same
        // shape as a position off the map.
        let land = self
            .parcels
            .as_deref()
            .and_then(|map| map.at_metres(pushee_pos[0], pushee_pos[1]))
            .map(|parcel| (parcel.owner, parcel.flags));
        if push_restricted {
            // 6633-6639: under the region's restriction a null land refuses
            // at once — the pin's early return at 6636, which 6661's
            // `!pushAllowed` return makes the same observable refusal.
            let Some((land_owner, _)) = land else {
                return false;
            };
            return self.is_land_owner_or_manager(host_owner, land_owner);
        }
        // 6641-6658: unrestricted, a null land allows; the parcel's bit puts
        // the same owner-or-estate test over the push, and anything else
        // allows.
        let Some((land_owner, land_flags)) = land else {
            return true;
        };
        if land_flags & crate::parcels::edit::flags::RESTRICT_PUSH_OBJECT != 0 {
            return self.is_land_owner_or_manager(host_owner, land_owner);
        }
        true
    }

    /// 6637-6638 and 6650-6651's shared test — the pin's own
    /// `isOwnerOrManager`, which both read `m_host.OwnerID` against: the
    /// host's owner being the owner of the land under the pushee, or the
    /// estate's owner or a manager of it (`EstateSettings.cs` 376-379,
    /// `IsEstateManagerOrOwner`).
    fn is_land_owner_or_manager(&self, host_owner: Uuid, land_owner: Uuid) -> bool {
        host_owner == land_owner
            || self.region_info.estate.owner == host_owner
            || self.region_info.estate.managers.contains(&host_owner)
    }

    /// The Jolt character handle 6605 and 6618 read, through the pin's
    /// `PhysicsActor`.
    ///
    /// The actor is the character the frame thread holds for this presence:
    /// [`Scene::characters`] is keyed by the agent id, as `JoltScene._avatars`
    /// is (`JoltScene.cs` 1196-1197), and the seat's handle is what
    /// [`super::character::CharacterSeat::placed`] says the worker returned. A presence with no
    /// seat, or one whose create the worker has not answered, has a null actor
    /// and refuses here — the same reading [`Body::steps`] gives the seat map,
    /// so a presence the worker is not stepping has nothing to push.
    fn placed_character(&self, agent: Uuid) -> Option<u32> {
        self.characters
            .get(&agent)
            .filter(|seat| seat.placed())
            .map(|seat| seat.handle)
    }

    /// The delivery, in [`Scene::forward_vehicle`]'s shape: the direct-call
    /// path has no worker to ask and returns before the record (Q432c), and
    /// a worker that refuses logs as the water and inertia and vehicle
    /// forwards log one — the test record takes the pair whether it accepted
    /// the force or not.
    fn send_push(&mut self, physics: Option<&Physics>, target: PushTarget, force: [f32; 3]) {
        let Some(physics) = physics else {
            return;
        };
        let sent = match target {
            PushTarget::Avatar(handle) => physics.add_scene_character_force(handle, force),
            PushTarget::Prim(root) => physics.add_scene_prim_force(root, force, false),
        };
        if let Err(error) = sent {
            log::error!("ferroan-scene: the push did not reach the worker: {error}");
        }
        #[cfg(test)]
        self.push_forwarded.push(PushForward { target, force });
    }
}
