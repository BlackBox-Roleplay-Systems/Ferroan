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
// `Source/Phlox.ScriptEngine/PhloxEngine.cs` — the source of
// [`Scene::filtered_colliders`] and of [`from_detected_object`] below — carries
// a second notice of its own, retained here in full as
// [docs/PORTING.md](../../../docs/PORTING.md) "File headers" asks of a file
// drawn from several sources:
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
// and the adaptation statement that follows it at 31-36 of that file:
//
// Phlox Script Engine Integration
// Adapted from InWorldz Halcyon EngineInterface.cs
// Copyright (c) InWorldz Halcyon Developers (original)
// Adapted 2026 by Legion Builds for OpenSim 0.9.3 .NET 8
//
// Cite PhloxEngine.cs 1–29 and 31–36. The full Halcyon terms are also in
// licenses/Halcyon.txt.
//
// Ported to Rust for Ferroan from
//   Source/OpenSim.Region.Framework/Scenes/SceneObjectPart.cs
//     (CollisionFilteredOut 2823-2845, CreateDetObject(SceneObjectPart)
//      2848-2862, CreateDetObject(ScenePresence) 2865-2884,
//      CreateColliderArgs 2903-2933, SendCollisionEvent 2937-2961)
//   Source/OpenSim.Framework/ColliderData.cs
//     (DetectedObject, the nine fields the three builders above write)
//   Source/OpenSim.Region.ScriptEngine.Shared/Helpers.cs
//     (DetectParams.Populate(Scene, DetectedObject) 255-317, and the
//      DetectParams constructor it starts from at 103-116 with
//      initializeSurfaceTouch 156-164)
//   Source/Phlox.ScriptEngine/PhloxEngine.cs
//     (FilteredColliders 1257-1276, FromDetectedObject 1278-1290)
//   OpenSim-NGC/OpenSim-Tranquillity @ 7dbaf74dd6d4c520d31875b7e37a31fade29323a
// Ferroan changes: Copyright (c) 2026 Ferroan contributors,
// SPDX-License-Identifier: MIT

//! The detect array one collision event carries and the route it travels
//! (Q928, P4.20d3d): `Scene::create_collider_args`, the three
//! `CreateDetObject` builders, `DetectParams.Populate` and
//! `PhloxEngine.FilteredColliders`, which together turn the collider set a
//! physics update named into the records a script's `llDetected*` reads
//! back, and `Scene::send_collision_event`, which builds the array for each
//! of the two parts `SendCollisionEvent` names and posts the one never-wait
//! route beside it.
//!
//! This file exists because the six methods are ports and `src/frame.rs` is
//! not: a file whose body follows a C# method's branches, order and replies
//! carries the original notice with its source files and the pin in its
//! header (docs/PORTING.md "File headers"), and a file of mostly original
//! code this large cannot. `src/frame.rs` carries the `mod` declaration, the
//! [`Inbound`] variant and its dispatch arm, and the public door
//! [`TerrainFrame::collision_events`]; the filter itself is
//! [`crate::collision_filter`]'s and the two route types are
//! `ferroan-scripting`'s.
//!
//! What is **not** here is the raise. `PhysicsCollision` (2982-3129) keeps
//! five lists between frames — the started, the ended, the continuing and the
//! two land halves — and calls `SendCollisionEvent` once per list with the
//! list it built; the three collision lists, that state and the mask gate are
//! Q932 (P4.20d3d), which has landed them in `scene_collision_raise.rs` and
//! takes the subscription that decides who is told in
//! `scene_contact_subscription.rs`. This file is the array and the route those
//! calls need, and [`TerrainFrame::collision_events`] is the door they reach
//! them through. `SendLandCollisionEvent` (2963-2980) and its
//! `CreateDetObjectForGround` (2887-2901) are still out, and Q932 landed
//! without them: the ground record has no builder-side caller before the land
//! raise does, and a port with no caller is dead code this crate's `-D
//! warnings` refuses. Which item takes them is open — the review of this row
//! records the 31 December ruling on Q928 naming Q932 and the 29 December
//! ruling with the held Q933 brief naming Q933 — so they go with whichever
//! item takes them.

use super::*;

use ferroan_physics::ScenePrimState;
use ferroan_scripting::{
    DETECT_TYPE_ACTIVE, DETECT_TYPE_AGENT, DETECT_TYPE_PASSIVE, DETECT_TYPE_SCRIPTED,
    DETECT_ZERO_ROTATION, DetectRecord, DetectVars, ObjectCollisionRoot, ObjectCollisionRoute,
    ObjectEvent,
};

/// `ColliderData.DetectedObject` (`Source/OpenSim.Framework/ColliderData.cs`
/// at Pin10 `7dbaf74dd6`): one collider's nine fields as the region's own
/// builders write them, before `DetectParams.Populate` reads them into a
/// record. The pin's class carries no behaviour and no constructor, so all
/// nine are written by every one of the three builders and nothing else reads
/// them except `Populate` and `FilteredColliders`'s fallback.
#[derive(Clone, Debug, PartialEq)]
pub(super) struct DetectedObject {
    /// `keyUUID`: the collider's own UUID, or the zero UUID for the ground.
    key: Uuid,
    /// `nameStr`: the part's `Name` or the presence's `ControllingClient.Name`.
    name: String,
    /// `ownerUUID`: the part's `OwnerID`, or the presence's own UUID.
    owner: Uuid,
    /// `posVector`: `AbsolutePosition` for a part or a presence.
    pos: [f32; 3],
    /// `rotQuat`: `GetWorldRotation()` for a part, `Rotation` for a presence.
    rot: [f32; 4],
    /// `velVector`: `Velocity` for a part, the presence's for an avatar.
    vel: [f32; 3],
    /// `colliderType`: zero for a part and for the ground,
    /// [`DETECT_TYPE_AGENT`] or [`COLLISION_NPC_BIT`] for an avatar, with
    /// [`DETECT_TYPE_PASSIVE`] or [`DETECT_TYPE_ACTIVE`] OR-ed in at
    /// 2879-2883. `Populate` recomputes it for a part and copies it for an
    /// avatar, so what a builder writes here is the avatar's answer alone.
    kind: i32,
    /// `groupUUID`: the part's `GroupID`, the presence's active group, or the
    /// zero UUID for the ground.
    group: Uuid,
    /// `linkNumber`: `LinkNum` — see [`Scene::create_collider_args`], which is
    /// the one field the two calls disagree about.
    link_number: i32,
}

/// `Quaternion.Identity` (`Quaternion.cs`), the ground record's rotation:
/// `Populate`'s land branch writes `Rotation.s = 1.0` (Helpers.cs 259) and
/// leaves the three vector components at the constructor's zeros, and the
/// record carries the quaternion in `(x, y, z, w)` order.
const GROUND_ROTATION: [f32; 4] = [0.0, 0.0, 0.0, 1.0];

/// The mask `Populate`'s avatar branch tests at Helpers.cs 264 —
/// `(obj.colliderType & 0x21) != 0`, whose own comment reads `// avatar or
/// npc` — and it is the **agent** bit and the collision NPC bit and nothing
/// else. [`DETECT_TYPE_PASSIVE`] is 4 and `0x21 & 4 == 0`, so the passive bit
/// lies outside the mask and takes no part in the branch a collider takes.
/// This comment said otherwise until the review of this row caught it;
/// `docs/found/Q928.md` records the correction and the test that now holds
/// the seated arm it described.
///
/// The two colliders that reach the branch do so on a **different** one of the
/// two bits: a seated avatar carries `AGENT | PASSIVE` (2879-2880) and comes
/// in on the agent bit it shares with every other avatar, and an NPC carries
/// `0x20` with no agent bit at all (2875) and comes in on the collision bit.
/// The passive bit is read afterwards and not here — 279 copies
/// `colliderType` into `Type` whole, and 281's `Type == AGENT` is then false
/// for a seated avatar, so the moving-avatar `ACTIVE` at 282 is not added to
/// one that is sitting.
const AVATAR_BITS: i32 = 0x21;

/// The bit `CreateDetObject(ScenePresence)` stamps an NPC with at 2875 —
/// `colliderType = av.IsNPC ? 0x20 : 0x1`, whose own comment names
/// `Helpers.cs`, the file that carries the `0x21` mask at 264. It is **not**
/// `ferroan_scripting::DETECT_TYPE_OS_NPC`, which is `0x0100_0000` and the flag a *sensor*
/// sweep reports for an NPC: it lies outside the mask, so a record stamped
/// with it would take `Populate`'s part branch at 286, where its key resolves
/// no part and the branch returns at 288 leaving the record at the
/// constructor's defaults. The bit has no name in the pin's own constants
/// (`Helpers.cs` 97-101 names five and none of them is `0x20`), so it is
/// named here, where the mask that tests it is.
pub(super) const COLLISION_NPC_BIT: i32 = 0x20;

/// The most collider ids one collision event's list may name (Q928), reported
/// under `physics.collider-list` and refused at the door
/// [`TerrainFrame::collision_events`](super::TerrainFrame::collision_events)
/// before `create_collider_args` runs.
///
/// The pin caps nothing here. `CreateColliderArgs`
/// (`SceneObjectPart.cs` 2903-2933 at Pin10 `7dbaf74dd6`) walks every id it is
/// handed, and the list behind it grows without a ceiling —
/// `AddCollider` (`PhysicsActor.cs` 137-155 at Pin9 `41f18f983b`) reaches
/// `m_objCollisionList` through `GetValueRefOrAddDefault` and removes nothing
/// itself, `Clear()` at 160-162 being the type's only removal — so this is
/// Ferroan's own bound and it is set at the contact ring's own ceiling,
/// `MaxContactConstraints * 2` = 32,768. That ceiling is compile-time
/// (`REGION_MAX_CONTACT_CONSTRAINTS` 16,384 at `native.rs` 537, the cap at
/// 2823, and the production dispatch passes that constant as its capacity at
/// `thread.rs` 3628), so no `[Jolt] ContactBufferMax` raises it and one frame's
/// admitted reports cannot pass it (`physics.contacts`). What is **not** proved
/// is that a delivered set stops there: `hold_all` and `hold_asleep`
/// (`collision.rs` 568-601) clone a previous frame's contacts in, so the list
/// is that carry-over unioned with this frame's reports, and no reachable case
/// past the ceiling was constructed.
///
/// **It is not `ferroan_physics::TOP_COLLIDER_CAP`.** That 25 caps a different
/// list: `JoltScene.GetTopColliders`'s scored view for the viewer
/// (`JoltScene.cs` 3866-3877 at Pin10), the `CollisionFrameTracker.TopColliders
/// (scored, 25)` the "top colliders" readout carries. It has never bounded a
/// delivery's collider set, and this row's comments said it did until the
/// review of the row caught it; [docs/found/Q928.md](../../../../docs/found/Q928.md)
/// records the correction.
///
/// Nor is it `script.object-post-detect`'s 64 records, which is a cap on the
/// *output* and applied after the destination's filter has dropped colliders:
/// a list of 100 that filters to 10 answers a valid post at the pin and must
/// keep answering it here. The bound the review asked for is the one on the
/// input, and the reason it is charged at the door rather than here is that
/// the array is reserved to the list's full length and walked twice — once for
/// the struck part and once for its root — so a list past the cap would be
/// spent in full and then refused at the script thread with no readout of its
/// own. [`TerrainError::LinkMessageText`](crate::TerrainError::LinkMessageText)
/// is the same shape one door over.
pub(super) const COLLIDER_LIST_CAP: usize = 32_768;

impl Scene {
    /// `CreateDetObject(SceneObjectPart obj)` (`SceneObjectPart.cs` 2848-2862
    /// at Pin10 `7dbaf74dd6`): one struck part as a detected object.
    ///
    /// `stamp` is the link number the record will carry, which is **not** this
    /// part's: `linkNumber = LinkNum` (2860) reads the instance field of the
    /// part `CreateColliderArgs` runs on, and that call runs on the part the
    /// update named whatever `dest` it is handed. [`Self::create_collider_args`]
    /// carries it for both of `SendCollisionEvent`'s two calls.
    ///
    /// `colliderType = 0` (2858) is the pin's and it is overwritten: the part
    /// branch of `Populate` types the record from the collider's own velocity
    /// and its root's scripts (Helpers.cs 291-315), so the zero here reaches no
    /// script.
    ///
    /// The three motion fields are the **actor's** and not the store's, each
    /// under its own gate. 2855-2857 read `AbsolutePosition`,
    /// `GetWorldRotation()` and `Velocity`, and each of those getters consults
    /// `PhysActor` while it lasts: `GroupPosition` takes `actor.Position` for a
    /// root (882) and `RotationOffset` takes `actor.Orientation` for a root
    /// whose `Shape.PCode != 9 || Shape.State == 0` (1007), both on the actor's
    /// presence alone, while `Velocity` (1055) takes `actor.Velocity` **only**
    /// while `actor.IsPhysical` and answers the part's own `m_velocity`
    /// otherwise. All three answer their own stored field when the actor is
    /// null.
    ///
    /// [`ferroan_physics::ScenePrimState`] is that actor's cache, and it carries
    /// the bit 1055 gates on as well as the three values, so the gate is applied
    /// here and not left to the readout: a non-physical part's cached velocity is
    /// the zero its own `IsPhysical` setter writes on the way out
    /// (`JoltPrim.cs` 1387, Pin10 `7dbaf74dd6`), **not** the `m_velocity` the
    /// part keeps, and reading the cache for one is how a still box with a
    /// stored velocity came to report `DETECT_TYPE_PASSIVE` at zero.
    /// `actor` is the readout [`Self::actor_states`] took for this collider, and
    /// `None` is this seam's null actor - a part the worker holds no state for -
    /// which answers the stored pose and velocity exactly as the pin's null
    /// `PhysActor` does.
    ///
    /// The stored pose is one read, [`StoredScene::part_pose`], which is the
    /// store's `AbsolutePosition` (1367) and `GetWorldRotation` (2760) reader
    /// and resolves a runtime linkset member against its live root as
    /// `parts_of` does. A part that resolved a moment ago and then answers no
    /// pose is the frame's own silence for a state its store does not produce,
    /// and the record carries the zeros rather than the pin's never-failing
    /// read; the collider is still added, as 2861 does.
    fn det_object_part(
        &self,
        obj: &ObjectPart,
        stamp: i32,
        actor: Option<&ScenePrimState>,
    ) -> DetectedObject {
        let pose = self.objects.part_pose(obj.local_id);
        let (pos, rot, vel) = match actor {
            Some(state) => {
                // 882 and 1007: the pose is the actor's whenever there is one.
                // 1055: the velocity is the actor's only while the part is
                // physical, and the part's own stored field for every other -
                // which is most of a region, and the case three cases in
                // `frame/tests/collision_detect.rs` hold a stored velocity for.
                let velocity = if state.physical {
                    state.velocity
                } else {
                    obj.velocity
                };
                (state.position, state.rotation, velocity)
            }
            None => (
                pose.map_or([0.0; 3], |pose| pose.world_position),
                pose.map_or(DETECT_ZERO_ROTATION, |pose| pose.world_rotation),
                obj.velocity,
            ),
        };
        DetectedObject {
            key: obj.uuid,
            name: obj.name.clone(),
            owner: obj.owner_id,
            pos,
            rot,
            vel,
            kind: 0,
            group: obj.group_id,
            link_number: stamp,
        }
    }

    /// `CreateDetObject(ScenePresence av)` (`SceneObjectPart.cs` 2865-2884 at
    /// Pin10 `7dbaf74dd6`): one struck avatar as a detected object.
    ///
    /// `name` is the presence's own, which the pin reads twice — `av.Name` at
    /// the filter consult of 2921 and `av.ControllingClient.Name` at 2869 —
    /// and `ScenePresence.Name` is the controlling client's
    /// `FirstName + " " + LastName` (`LLClientView.cs` 451), the same two
    /// parts [`Scene::presence_name_parts`] answers. The caller folds them
    /// once and passes the text, so the two reads cannot disagree.
    ///
    /// `groupUUID = av.ControllingClient.ActiveGroupId` (2876) is the active
    /// group the region holds for this presence when the event is raised, read
    /// through [`Scene::active_group_of`] — the reader `iwActiveGroup` answers
    /// from, so the two cannot disagree about one presence. For an NPC that is
    /// `NpcRecord.active_group_id`, written from the create input by `create_npc`
    /// (`frame.rs` 20282) at 20479, and it is the field `llDetectedGroup`
    /// compares with the host's own (`LSLSystemAPI.cs` 5228-5245 at Pin10
    /// `7dbaf74dd6`): a same-group host answers 1 there and answered 0 here
    /// while the record wrote the nil UUID for every avatar. For a viewer the
    /// frame tracks no active group — the field crosses the wire as
    /// `AgentData.active_group_id`
    /// (`crates/ferroan-region/src/simulation_client.rs` 320) and no inbound
    /// post carries it to the frame — so a viewer's record answers the nil group
    /// the pin's own field initial is, which is the divergence
    /// `docs/found/Q562.md` records and the answer [`Scene::active_group_of`]
    /// already gives for the same presence through `iwActiveGroup`.
    ///
    /// `IsSatOnObject` (2879) is [`Body::sits_on_object`], and the two OR-ed
    /// bits are the pin's: a seated avatar carries `AGENT | PASSIVE` and a
    /// moving one `AGENT | ACTIVE`, which is what `Populate`'s own
    /// `Type == AGENT` test at Helpers.cs 279 then reads.
    fn det_object_avatar(
        &self,
        agent: Uuid,
        avatar: &Avatar,
        name: &str,
        stamp: i32,
    ) -> DetectedObject {
        let mut kind = if avatar.presence == crate::npc::PresenceType::Npc {
            COLLISION_NPC_BIT
        } else {
            DETECT_TYPE_AGENT
        };
        if avatar.body.sits_on_object() {
            kind |= DETECT_TYPE_PASSIVE;
        } else if avatar.pose.velocity != [0.0; 3] {
            kind |= DETECT_TYPE_ACTIVE;
        }
        DetectedObject {
            key: agent,
            name: name.to_owned(),
            owner: agent,
            pos: avatar.pose.position,
            rot: avatar.pose.rotation,
            vel: avatar.pose.velocity,
            kind,
            // 2876, read at event time: the frame's own answer for this
            // presence's active group, which is the NPC record's group and the
            // nil UUID for a viewer the frame holds none for.
            group: self.active_group_of(agent),
            link_number: stamp,
        }
    }

    /// `CreateColliderArgs(SceneObjectPart dest, List<uint> colliders)`
    /// (`SceneObjectPart.cs` 2903-2933 at Pin10 `7dbaf74dd6`): the detected
    /// objects one collider set names, asked of one part's stored filter.
    ///
    /// `dest` supplies the filter — `dest.CollisionFilteredOut` at 2913 and
    /// 2921 — and `stamp` is the link number every record carries, the link
    /// number of the part `SendCollisionEvent` runs on. The two are different
    /// parts on the root's call: `CreateColliderArgs` is an instance method and
    /// `CreateDetObject` reads `LinkNum` off `this`, so the pin stamps the
    /// root's event with the **struck part's** link number (2860, 2877) and
    /// Ferroan does the same. That is the one thing that tells the two arrays
    /// apart, and it is the pin's own quirk rather than a copy's.
    ///
    /// The walk is the pin's, in the caller's order: id 0 is the terrain and
    /// is skipped (2908-2909), a local id that resolves a part takes the part
    /// branch (2911-2915) and one that does not takes the presence branch
    /// (2918-2927), where a presence the scene does not hold and a child agent
    /// are both passed over. `GetScenePresence(localId)` resolves by local id
    /// at the pin and by the seat the characters map holds here; the
    /// `!IsChildAgent` test is [`Scene::presence_is_child`], the pin's own flag
    /// and not the wider `presence_is_root`.
    ///
    /// The list is the caller's, and the bound on it is
    /// [`COLLIDER_LIST_CAP`], charged once at the door
    /// [`TerrainFrame::collision_events`](super::TerrainFrame::collision_events)
    /// and not here: this walk is the second of the two the caller runs on one
    /// list, and a second refusal would report the same hit twice for one
    /// event. Nothing reaches this method but that door and this row's tests,
    /// so the reservation below is always inside the cap.
    ///
    /// The post's own bound is a different one and not a substitute for it:
    /// `script.object-post-detect` counts the **records**
    /// [`Self::filtered_colliders`] returns, after the destination's filter has
    /// dropped colliders, so a list past 64 ids can still answer a valid post
    /// and must. [`ferroan_scripting::ScriptThread::post_object_collision`]
    /// refuses a longer array under that id.
    ///
    /// `actors` is the one round trip [`Self::actor_states`] made over the same
    /// list, and a collider it holds no entry for is the part branch's null
    /// actor: [`Self::det_object_part`] then answers the stored pose and
    /// velocity. It is keyed by local id and not walked in step with
    /// `colliders` because an id may appear twice and an avatar's id has no
    /// entry at all.
    pub(super) fn create_collider_args(
        &self,
        dest: &ObjectPart,
        stamp: i32,
        colliders: &[u32],
        actors: &HashMap<u32, ScenePrimState>,
    ) -> Vec<DetectedObject> {
        let mut colliding: Vec<DetectedObject> = Vec::with_capacity(colliders.len());
        for &local_id in colliders {
            // 2908-2909: terrain is not a detected object.
            if local_id == 0 {
                continue;
            }
            if let Some((obj, _root)) = self.objects.parts_of(local_id) {
                // 2911-2915: the part branch. The first filter consult, on the
                // destination's own stored filter and the collider's key and
                // name.
                if !crate::collision_filter::filtered_out(
                    dest.collision_filter_type,
                    &dest.collision_filter_name,
                    &obj.uuid.to_string(),
                    &obj.name,
                ) {
                    colliding.push(self.det_object_part(&obj, stamp, actors.get(&local_id)));
                }
                continue;
            }
            // 2918-2927: the presence branch. A local id that names no part
            // names an avatar, and the scene holds one only while it has a
            // character seat carrying that id.
            let Some(agent) = self.avatar_for_local_id(local_id) else {
                continue;
            };
            let Some(avatar) = self.presences.get(&agent) else {
                // `av != null` (2920): the seat outlived the presence by one
                // step.
                continue;
            };
            if self.presence_is_child(agent) {
                // `!av.IsChildAgent` (2920): a culled child is not a collider
                // a script hears.
                continue;
            }
            let (first, last) = self.presence_name_parts(agent, avatar);
            let name = format!("{first} {last}");
            // 2921: the same consult the part branch runs, on the presence's
            // own UUID and name.
            if crate::collision_filter::filtered_out(
                dest.collision_filter_type,
                &dest.collision_filter_name,
                &agent.to_string(),
                &name,
            ) {
                continue;
            }
            colliding.push(self.det_object_avatar(agent, avatar, &name, stamp));
        }
        colliding
    }

    /// `PhloxEngine.FilteredColliders` (`PhloxEngine.cs` 1257-1276 at Pin10
    /// `7dbaf74dd6`) with its `FromDetectedObject` (1278-1290): the detect
    /// records one post carries, after the host part's filter has had its
    /// second say.
    ///
    /// The second consult (1264) is [`crate::collision_filter`]'s other door
    /// and answers what the first one said: `CreateColliderArgs` asked the
    /// destination's filter of every collider and this asks the part the event
    /// is posted to — the same part, `notify`'s `localID` being `LocalId` for
    /// the first call and `rootID` for the second — of the same nine fields
    /// the builders copied off it. The pin runs it again because a collision
    /// can arrive by another door (its own comment at 1252-1255 names one),
    /// and Ferroan's route arrives only from [`Self::send_collision_event`],
    /// so the second answer is the first's and no record is dropped twice.
    ///
    /// **The first consult is therefore unobservable on this path, and a
    /// mutation that lifts it passes every test in this row.** That was
    /// measured rather than argued: replacing the part branch's test in
    /// [`Self::create_collider_args`] with `true` leaves the eight cases of
    /// `frame/tests/collision_detect.rs` green, because the same question is
    /// asked of the same part's stored filter a few lines later and the array
    /// the route gates on is the second answer's. It stays because the pin
    /// asks it twice and [`Self::create_collider_args`] is the port of the
    /// method that asks the first, not because a case here witnesses it;
    /// [docs/found/Q928.md](../../../docs/found/Q928.md) records the
    /// measurement. The one place the two could part company is a filter that
    /// changed between the two calls, and neither call can observe one.
    ///
    /// Each record starts at the `DetectParams` constructor (Helpers.cs
    /// 103-116 with `initializeSurfaceTouch`, 156-164), which
    /// [`DetectRecord::default`] is, takes the key (1266), and is then
    /// populated (1267). The three-way fallback at 1270-1272 is the pin's: a
    /// collider that left the region between the physics step and now populates
    /// nothing, and the entry keeps what the region saw rather than answering
    /// the nil key.
    ///
    /// An empty array answers [`DetectVars::empty`] and the handlers post
    /// nothing on it (1246, 1240, 1234), which is the same answer the route's
    /// own emptiness test gives (2945, 2957).
    pub(super) fn filtered_colliders(
        &self,
        host: &ObjectPart,
        args: &[DetectedObject],
    ) -> DetectVars {
        if args.is_empty() {
            return DetectVars::empty();
        }
        let mut records: Vec<DetectRecord> = Vec::with_capacity(args.len());
        for det in args {
            if crate::collision_filter::filtered_out(
                host.collision_filter_type,
                &host.collision_filter_name,
                &det.key.to_string(),
                &det.name,
            ) {
                continue;
            }
            let mut record = self.populate(det);
            // 1266 runs before 1267 and `populate` writes the same key, so the
            // three tests below are the pin's own and the fallback's.
            if record.name.is_empty()
                && !det.key.is_nil()
                && !self.presences.contains_key(&det.key)
                && self.objects.local_of_uuid(det.key).is_none()
            {
                from_detected_object(&mut record, det);
            }
            records.push(record);
        }
        DetectVars::many(records)
    }

    /// `DetectParams.Populate(Scene, DetectedObject)` (`Helpers.cs` 255-317 at
    /// Pin10 `7dbaf74dd6`): the three branches that turn a detected object
    /// into the record a script reads.
    ///
    /// The land branch (256-261) is the nil key: the position and the identity
    /// rotation and nothing else, so a ground record carries no key, no owner,
    /// no group, no name, no velocity and — the field the pin's
    /// `CreateDetObjectForGround` writes and this branch never reads — no link
    /// number either, which stays at the constructor's zero (110). No Ferroan
    /// path builds one before the land raise does.
    ///
    /// The avatar branch (264-282) tests `colliderType & 0x21` and returns
    /// when the scene holds no presence for the key, leaving the record at the
    /// constructor's defaults beside the key. It copies the type the region
    /// wrote and adds [`DETECT_TYPE_ACTIVE`] only when the type is exactly
    /// [`DETECT_TYPE_AGENT`] and the avatar moves (279-281), so a seated
    /// avatar's `AGENT | PASSIVE` reads back as it was written.
    ///
    /// The part branch (285-315) resolves the key through
    /// `GetSceneObjectPart` — [`StoredScene::local_of_uuid`] here, which
    /// answers the stored map first and the runtime layer second, the two
    /// layers a part rezzed this session lives in — types the record `PASSIVE`
    /// or `ACTIVE` off the collider's own velocity (295-298), and then walks
    /// the **root's** parts for scripts (301-315): the root carrying
    /// `PrimFlags.Physics` types `10`, script and active, and any other root
    /// with a script ORs [`DETECT_TYPE_SCRIPTED`] in. The scan reads the
    /// inventory-type column, `InvType == InventoryType.LSL`, which is
    /// `ContainsScripts`'s own (`SceneObjectPartInventory.cs` 1849-1856 over
    /// the `m_scripts` gather at 294-302) and
    /// [`StoredScene::group_script_items_with_parts`]'s, and not the asset-type
    /// column [`StoredScene::script_item_ids`] reads.
    ///
    /// Both rotations cross the pin's normalising conversion on their way to
    /// the record (`LSL_Types.cs` 722-731, which [`DetectRecord::rot`] names):
    /// an all-zero quaternion reads back as the identity and any other is
    /// normalised, so [`crate::look_at::normalize_quat`] is applied here and
    /// not left to the caller.
    fn populate(&self, det: &DetectedObject) -> DetectRecord {
        // 1266: `d.Key = detobj.keyUUID`, the canonical text the record
        // carries, written in one literal over the constructor's defaults
        // rather than after them: every branch below leaves the key, and the
        // land branch's is the nil key the constructor already wrote. The
        // literal is also the shape this crate builds a record in
        // (`frame/scene_grab.rs`'s touch record) and the one clippy's
        // `field_reassign_with_default` accepts, which
        // `frame/tests/instant_message_replay.rs` records the crate refusing
        // the default-then-assign shape for.
        let mut record = DetectRecord {
            key: det.key.to_string(),
            ..DetectRecord::default()
        };
        if det.key.is_nil() {
            // 256-261: the ground.
            record.pos = det.pos;
            record.rot = GROUND_ROTATION;
            return record;
        }
        if det.kind & AVATAR_BITS != 0 {
            // 264-282: an avatar or an NPC. The presence is read only for its
            // existence: the pin's branch copies the detected object's own
            // nine fields and nothing off the presence.
            if !self.presences.contains_key(&det.key) {
                return record;
            }
            record.owner = det.owner.to_string();
            record.group = det.group.to_string();
            record.name = det.name.clone();
            record.pos = det.pos;
            record.rot = crate::look_at::normalize_quat(det.rot);
            record.vel = det.vel;
            record.link_number = det.link_number;
            record.kind = det.kind;
            if record.kind == DETECT_TYPE_AGENT && det.vel != [0.0; 3] {
                record.kind |= DETECT_TYPE_ACTIVE;
            }
            return record;
        }
        // 285-315: a part. The key resolves through the UUID, not the local id
        // the walk above used.
        let Some(local_id) = self.objects.local_of_uuid(det.key) else {
            return record;
        };
        let Some((_part, root)) = self.objects.parts_of(local_id) else {
            return record;
        };
        record.owner = det.owner.to_string();
        record.group = det.group.to_string();
        record.name = det.name.clone();
        record.pos = det.pos;
        record.rot = crate::look_at::normalize_quat(det.rot);
        record.vel = det.vel;
        record.link_number = det.link_number;
        if det.vel == [0.0; 3] {
            record.kind = DETECT_TYPE_PASSIVE;
        } else {
            record.kind = DETECT_TYPE_ACTIVE;
        }
        // 301-315: the root's parts, and the root's own physics flag.
        if !self
            .objects
            .group_script_items_with_parts(root.local_id)
            .is_empty()
        {
            if root.flags & crate::prim_flags::PHYSICS != 0 {
                record.kind = DETECT_TYPE_ACTIVE | DETECT_TYPE_SCRIPTED;
            } else {
                record.kind |= DETECT_TYPE_SCRIPTED;
            }
        }
        record
    }

    /// `SendCollisionEvent` (`SceneObjectPart.cs` 2937-2961 at Pin10
    /// `7dbaf74dd6`) on the frame's side: build the detect array for each of
    /// the two parts the method names and post the one never-wait route
    /// carrying both.
    ///
    /// The gate the method opens with — `colliders.Count > 0` (2939) — is
    /// applied here, because the caller holds the list and the frame does not
    /// post an empty one. The two rules below it are the script thread's: the
    /// destination's subscription mask before its `PassCollisions`, then the
    /// root's, as [`ferroan_scripting::ScriptThread::post_object_collision`]
    /// documents. What this builds is the part the thread cannot: the arrays,
    /// asked of each of the two parts' own filters and stamped with the struck
    /// part's link number for both.
    ///
    /// Both arrays are built eagerly, where the pin builds the root's only
    /// inside its mask branch (2953-2959). The frame does not read the
    /// subscription masks to decide — the thread's scan of the held sessions
    /// answers that question over what is actually held (D256), and the touch
    /// route beside this one takes the same posture — and `CreateColliderArgs`
    /// is pure, so the divergence costs the root's walk and changes nothing a
    /// script reads. The walk is bounded by the collider list the caller
    /// passed, as in [`Self::create_collider_args`].
    ///
    /// A part the store does not resolve stands the post down: the pin's `this`
    /// is never null beside a delivery it resolved, and `PhysicsCollision`'s
    /// guard at 2983 drops a deleted or in-transit group ahead of the method.
    ///
    /// A struck part with **no** LSL rows does not stand the post down.
    /// 2942's `(ScriptEvents & ev) != 0` is then clear, the pin skips the whole
    /// branch - `PassCollisions` at 2948 and its `return` at 2949 included -
    /// and falls through to 2952, where a scripted root **is** notified; the
    /// caller's own gate at 2989, `ScriptEvents | ParentGroup.RootPart.ScriptEvents`,
    /// is the same fall-through read once. The route therefore carries the
    /// empty list and the thread's own gate answers it: with no items the
    /// destination is not handled and `to_root` is true whatever
    /// `pass_collisions` says, so the root hears the collision of a child that
    /// holds no script. `frame/tests/collision_detect.rs` holds that case.
    ///
    /// A refused post is logged and dropped, as the touch route's refusal is,
    /// and never blocks the frame: the post is the queue's own `try_send`.
    ///
    /// `physics` is the region's worker, read once per event by
    /// [`Self::actor_states`] for the colliders' actor values (Q928's first
    /// finding) and `None` for a post a test applied on its own, where every
    /// record answers the stored pose and velocity.
    pub(super) fn send_collision_event(
        &self,
        event: ObjectEvent,
        dest: u32,
        colliders: &[u32],
        physics: Option<&Physics>,
    ) {
        // 2939: an empty collider list posts nothing, and the frame does not
        // build an array for it.
        if colliders.is_empty() {
            return;
        }
        let Some((part, root)) = self.objects.parts_of(dest) else {
            // The struck part resolved a moment ago and the store no longer
            // holds it. The pin's own guard at `PhysicsCollision` 2983 -
            // `Scene == null || ParentGroup.IsDeleted || ParentGroup.inTransit` -
            // drops a deleted or in-transit group ahead of this method.
            return;
        };
        let Some(thread) = self.script_clock.thread.as_ref() else {
            // No script thread runs: nothing holds a session to post to, and
            // the pin's engine posts to no interpreter either.
            return;
        };
        // 2942's `(ScriptEvents & ev) != 0` for the struck part, which is the
        // subscription mask the thread reads and not this: a struck part with no
        // LSL rows carries an empty list here and still falls through to 2952,
        // where the pin asks the root's own mask. `PhysicsCollision`'s
        // `combinedEvents = ScriptEvents | ParentGroup.RootPart.ScriptEvents` at
        // 2989 is the caller's version of the same fall-through.
        let items = self
            .objects
            .script_item_ids(part.local_id)
            .unwrap_or_default();
        // `this` of 2937: the struck part, whose link number both arrays carry.
        let stamp = part.link_num;
        // 2855-2857's three getters consult the actor, so the read is taken
        // once for the whole list and both arrays are built over it: the pin
        // reads the same actor twice, once per `CreateColliderArgs` call, and
        // a body does not move between the two.
        let actors = self.actor_states(colliders, physics);
        let dest_detect = self.filtered_colliders(
            &part,
            &self.create_collider_args(&part, stamp, colliders, &actors),
        );
        // 2952-2954: the root, and the destination comparison the pin gates on.
        // A solo part is its own root and carries no second event.
        let root_route = (root.local_id != part.local_id)
            .then(|| {
                let root_items = self.objects.script_item_ids(root.local_id)?;
                let root_detect = self.filtered_colliders(
                    &root,
                    &self.create_collider_args(&root, stamp, colliders, &actors),
                );
                Some(ObjectCollisionRoot {
                    local_id: root.local_id,
                    items: root_items,
                    detect: root_detect,
                })
            })
            .flatten();
        let route = ObjectCollisionRoute {
            dest: part.local_id,
            pass_collisions: part.pass_collisions,
            items,
            detect: dest_detect,
            root: root_route,
        };
        if let Err(error) = thread.post_object_collision(event, route) {
            log::warn!("ferroan-scene: a collision event did not reach the script thread: {error}");
        }
    }

    /// The colliders' actor readouts, taken in **one** worker round trip for
    /// the whole list and not one per collider (Q928's first finding).
    ///
    /// `CreateDetObject`'s three motion getters read the actor live
    /// (`SceneObjectPart.cs` 882, 1007 and 1055 at Pin10
    /// `7dbaf74dd6`), and the actor's state lives on the physics worker, so
    /// the frame asks for it. [`ferroan_physics::Physics::scene_prim_states`]
    /// is the batched read [`Scene::inertia_answer`] already uses for the same
    /// purpose, and it is one post and one answer however long the list: the
    /// walk is bounded by [`COLLIDER_LIST_CAP`] at the one door that charges it,
    /// `TerrainFrame::collision_events`, and **not at the other door Q932's
    /// raise comes through** — `raise_object_events` reaches this function
    /// directly, so a delivery the pin delivers is walked and reserved here
    /// uncharged. The reason it is left uncharged is `docs/found/Q932.md`'s: a
    /// charge on that path refuses a delivery the pin delivers, and the state
    /// commit (`SceneObjectPart.cs` 3127-3128) falls after the raises, so
    /// neither side of it makes that refusal lossless. The worker is idle when
    /// the frame drains, because the frame is the only thread that drives it
    /// and waits for each heartbeat. A read is therefore one round trip per
    /// collision event and not per collider, and no work starts that the event
    /// did not ask for.
    ///
    /// A list with no worker - a post a test applied on its own - answers an
    /// empty map, and so does a read the worker refuses. The two refusals are
    /// not alike in what they report. A full queue is
    /// [`ferroan_diag`]'s `physics.request-queue`, raised by `try_post`
    /// (`crates/ferroan-physics/src/thread.rs` 3371-3390 at Pin10
    /// `7dbaf74dd6`) before it answers `Refusal::Full`; a worker that has gone
    /// answers `Refusal::Stopped` at 3387 with **no** readout, and so does the
    /// `recv` arm of the round trip itself at 2845. The `log::warn!` below is
    /// therefore the only readout a stopped worker leaves, and it is this
    /// seam's own and not a limit id's: nothing was bounded here, the reader
    /// simply was not there.
    ///
    /// Either way the records answer the stored pose and velocity, which is what
    /// the pin's three getters answer when `PhysActor` is null, and the post
    /// still goes: a refused read is this seam's null actor and not a reason to
    /// stand an event down.
    pub(super) fn actor_states(
        &self,
        colliders: &[u32],
        physics: Option<&Physics>,
    ) -> HashMap<u32, ScenePrimState> {
        let Some(physics) = physics else {
            return HashMap::new();
        };
        let Ok(read) = physics.scene_prim_states(colliders) else {
            log::warn!(
                "ferroan-scene: a collision event read no actor state for its colliders; \
                 the records answer the stored pose and velocity"
            );
            return HashMap::new();
        };
        colliders
            .iter()
            .copied()
            .zip(read)
            .filter_map(|(local, state)| state.map(|state| (local, state)))
            .collect()
    }

    /// The agent whose character seat carries one local id, the resolution the
    /// pin's `Scene.GetScenePresence(uint localId)` gives a collider id
    /// (`SceneObjectPart.cs` 2921 at Pin10 `7dbaf74dd6`). The frame's seats
    /// live in [`Scene::characters`], keyed by agent, so this walks them: the
    /// seat map is bounded by the region's viewer count and the ids walked
    /// against it by [`COLLIDER_LIST_CAP`] at the door that charges it, so the
    /// walk is inside two bounds the region already charges and no third one is
    /// owed there — and not at the door Q932's raise comes through, the other
    /// door [`Self::actor_states`] names and is left uncharged for the reason
    /// it gives.
    /// The pin's own read is a dictionary lookup and this is not; a delivery
    /// whose ids resolve no part pays one seat scan per id, and the cap is what
    /// keeps that bounded.
    fn avatar_for_local_id(&self, local_id: u32) -> Option<Uuid> {
        self.characters
            .iter()
            .find(|(_, seat)| seat.local_id == local_id)
            .map(|(agent, _)| *agent)
    }
}

/// `PhloxEngine.FromDetectedObject` (`PhloxEngine.cs` 1278-1290 at Pin10
/// `7dbaf74dd6`): the eight fields the region saw, written over a record
/// `Populate` left at its defaults because the collider left the region
/// between the physics step and the post.
///
/// The key is not among them: `FilteredColliders` wrote it at 1266 before it
/// populated, and the fallback's own test at 1270 reads it. The rotation
/// crosses the same normalising conversion the populated branches do.
fn from_detected_object(record: &mut DetectRecord, det: &DetectedObject) {
    record.name = det.name.clone();
    record.owner = det.owner.to_string();
    record.group = det.group.to_string();
    record.pos = det.pos;
    record.rot = crate::look_at::normalize_quat(det.rot);
    record.vel = det.vel;
    record.link_number = det.link_number;
    record.kind = det.kind;
}
