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
// Ubit Umarov 2012
//
// Ported to Rust for Ferroan from
//   Source/OpenSim.Region.Framework/Scenes/ScenePresence.cs
//     (PhysicsSit 3673-3701, CanEnterLandPosition 3703-3713,
//      PhysicsSitResponse 3716-3793 at Pin10)
//   Source/OpenSim.Region.PhysicsModules.Jolt/JoltScene.cs
//     (SitAvatar 2481-2490 at Pin10: the `[Jolt] PhysicsSit` gate, the
//      `Util.FireAndForget` dispatch and the `return 1`)
//   Source/OpenSim.Region.PhysicsModules.SharedBase/PhysicsScene.cs
//     (SitAvatar 380-383: the base answer of 0 the gate-off path takes)
//   Source/OpenSim.Region.CoreModules/World/Land/LandObject.cs
//     (CanBeOnThisLand 809-830, IsBannedFromLand_inner 890-902)
//   OpenSim-NGC/OpenSim-Tranquillity @ 7dbaf74dd6d4c520d31875b7e37a31fade29323a
// Ferroan changes: Copyright (c) 2026 Ferroan contributors,
// SPDX-License-Identifier: MIT

//! The physics sit host (Q199a, P3.79a): the `[Jolt] PhysicsSit` gate, the
//! off-thread dispatch behind a bounded in-flight record, and the completion
//! pass that runs `PhysicsSitResponse`'s composition when the answer lands.
//!
//! What the pin runs, in order (`JoltScene.cs` 2481–2490 at Pin10, then
//! `ScenePresence.cs` 3716–3793): `PhysicsSit` sets `m_requestedSitTargetID`,
//! calls `PhysicsScene.SitAvatar` and answers with its return code — the Jolt
//! module checks `_joltConfig.PhysicsSit`, hands `new JoltSitAvatar(this).Sit(…)`
//! to `Util.FireAndForget` and `return 1` at once, so core's sit stops here and
//! the seat arrives later through the callback. The base `PhysicsScene.SitAvatar`
//! answers 0 (`PhysicsScene.cs` 380–383), which is the gate-off answer:
//! `PhysicsSit` then returns false and core seats the avatar at the clicked
//! point itself.
//!
//! `PhysicsSitResponse` answers a status below zero with a bare return
//! (3718–3719), status zero with the modal alert (3721–3725), a part the scene
//! no longer holds with a bare return (3727–3729), and a seat the land channel
//! refuses with its own alert (3731–3736); otherwise it runs the composition —
//! `RemoveFromPhysicalScene`, the zeroed velocities, `AddSittingAvatar`, the
//! parent and id, the child/root camera and offset composition (3755–3778),
//! `SendSitResponse` (3780–3781), `SendAvatarDataToAllAgents` (3783), the
//! `sitAnimation` the status picks and `SetMovementAnimations("SIT")` (3785–3790).
//!
//! The pin's two trailing script-side effects are not here, and both are
//! deferrals this module continues rather than starts.
//! `TriggerScriptChangedEvent(Changed.LINK)` (3791) does have a Ferroan door —
//! `Scene::post_part_changed` (`frame.rs` 20881, Q507's channel, with
//! `CHANGED_LINK` = 32 at 20839) — and the deferral is not an absent door but
//! the one [docs/found/Q629.md](../../../../docs/found/Q629.md) already records for
//! a sit's script side, which `frame.rs` 14046–14049 carries for `HandleAgentSit`'s
//! copy (3938–3939) and 33300–33301 for `StandUp`'s (3424–3427). The pin fires
//! the same pair from all three and has a fourth copy commented out at
//! 3565–3566, and Ferroan's direct seat fires neither, so posting it here and
//! nowhere else would make the engine seat and the fallback seat differ where
//! the pin does not. `TriggerParcelPrimCountTainted()` (3792) has no door at
//! all: nothing in the tree reads a parcel-count taint.
//! [docs/found/Q199a.md](../../../../docs/found/Q199a.md) carries the files, the
//! lines and what wiring it would take.
//!
//! The frame thread never waits. [`submit_sit_rays`] posts what the sit route
//! queued and runs the composition for whatever the worker answered, on the
//! frame loop's own turn beside the camera rays' hand-off; nothing blocks and
//! no query is waited for. A query whose avatar left or whose seat was deleted
//! is dropped without seating: the pin's callback would seat a presence the
//! scene no longer holds. A post the worker's queue refused answers the viewer
//! the way a missed sit ray is — the ray never ran and the route already told
//! the viewer the sit is in flight — while a query whose channel died with the
//! worker dies with it: a stopped worker answers nothing at all, and no seat
//! stays pending on a region that has stopped stepping.
//!
//! The in-flight record is Ferroan's bound, not the pin's: `Util.FireAndForget`
//! caps nothing, and [`SIT_INFLIGHT`] is one. A query past it is refused with
//! the readout `region.sit-inflight` and answered the way a missed sit ray is —
//! the status-zero alert — so no viewer is left waiting on a seat that was
//! never asked for.

use std::sync::mpsc;

use uuid::Uuid;

use ferroan_diag::{Kind, REGION_SIT_INFLIGHT, refuse};
use ferroan_physics::{Physics, Refusal, SitResponse};

use super::scene_state::Scene;
use crate::avatars::AvatarPacket;
use crate::objects::ObjectPart;
use crate::prim_flags::PHYS_NONE;

/// `ScenePresence.PhysicsSit` 3685 and `PhysicsSitResponse` 3723 at Pin10: the
/// modal `SendAlertMessage` of a sit the physics engine refused. The leading
/// space is the pin's, and it is the whole of the difference between this and
/// `HandleAgentRequestSit`'s `PRIM_SCRIPTED_SIT_ONLY` refusal at 3581 — the same
/// words with no leading space, which rides `SendAgentAlertMessage` and whose
/// text the circuit prefixes with "/" (`LLClientView.cs` 3232–3243). A
/// recording that carried the status alone would not tell the two apart, so
/// `fixtures/physics-sit` carries both as bytes.
pub(super) const NO_SUITABLE_SURFACE_PHYSICS: &str =
    " There is no suitable surface to sit on, try another spot.";

/// `PhysicsSitResponse` 3734 at Pin10: the modal alert of a seat whose target
/// the land channel refuses. No trailing period, unlike the other two.
pub(super) const RESTRICTED_LAND_SIT: &str = " Sit position on restricted land, try another spot";

/// Core's avatar sit offset, the `AvatarSize` argument of `SitAvatar`
/// (`ScenePresence.cs` 3695 at Pin10: `new Vector3(0.35f, 0, 0.65f)`).
pub(super) const AVATAR_SIT_OFFSET: [f32; 3] = [0.35, 0.0, 0.65];

/// Sit queries the frame holds at once, queued or unanswered —
/// `region.sit-inflight`. The pin caps nothing: every `SitAvatar` goes to the
/// `Util.FireAndForget` pool (`Util.cs` 3358) and core waits for no answer at
/// all. Ferroan bounds the record because the frame thread owns it and the
/// answers arrive on a later turn. The bound counts a region's viewers, not its
/// prims: one query per sit request, and the worker answers a sit ray on the
/// next heartbeat, so 128 covers a default region's `MaxAgents` (100, the
/// absent default `config.rs`'s `agent_capacity` keeps) with headroom for a
/// request whose answer has not landed yet.
pub(super) const SIT_INFLIGHT: usize = 128;

/// One sit query the viewer's route queued for the worker, as
/// `JoltScene.SitAvatar`'s `FireAndForget` delegate carries it (2481–2490):
/// the part's local id, the avatar's camera position and the clicked point
/// relative to the part. Core's avatar offset is [`AVATAR_SIT_OFFSET`], a
/// constant of 3695, so it is not carried.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct SitRequest {
    /// The avatar that asked. The composition seats this presence and no other.
    pub agent: Uuid,
    /// `part.LocalId`, the part the ray is cast against and the callback's
    /// `partID` (3695, `JoltSitAvatar.cs` 74).
    pub local: u32,
    /// The seat's camera position, `ScenePresence.CameraPosition` (3695).
    pub camera: [f32; 3],
    /// The viewer's own click offset relative to the part's position (3695).
    pub offset: [f32; 3],
}

/// A queued query the worker holds, and the channel its answer arrives on.
pub(super) struct SitWait {
    /// The avatar that asked.
    pub agent: Uuid,
    /// The answer channel [`Physics::sit_ray_post`] returned.
    pub reply: mpsc::Receiver<Result<SitResponse, Refusal>>,
}

/// The seat the callback named, read once while the object store is borrowed
/// and held as copies: the composition writes the presence afterwards, and a
/// borrow of the store cannot outlive that write.
#[derive(Clone, Copy, Debug, PartialEq)]
struct SeatGeometry {
    /// `part.UUID` (3749's `ParentPart`), the seat the presence records.
    uuid: Uuid,
    /// `root.LocalId`, which `CreateAvatarUpdateBlock` writes as the seated
    /// block's parent (`parentPart.ParentGroup.LocalId`, 7537–7541, read back
    /// at `frame.rs` 14763 in `full_of`). This is **not** 3750's `ParentID`, which is the
    /// seat part's own LocalId and so differs from it on a child: the presence
    /// Ferroan seats carries no `ParentID` field, and the recording holds 3750
    /// as a relation rather than a number.
    root_local: u32,
    /// `part.ParentGroup.UUID`, which `SendSitResponse` names as the seated
    /// object (3557, 3780) — the linkset root's own.
    group_uuid: Uuid,
    /// `sit_response_values`'s composition of 3755–3778: the seat offset
    /// (`m_pos`, 3776), the packet rotation and the two camera offsets.
    values: crate::sit::SitResponseValues,
    /// `m_bodyRot` (3775): the orientation after the child's composition and
    /// before the root's (3778), which is what the presence keeps.
    body_rotation: [f32; 4],
    /// The seated `AbsolutePosition` the getter derives from `m_pos` and the
    /// root's rotation (786–822), which the pose tracks.
    world: [f32; 3],
    /// `part.GetWorldPosition()` (2747–2753) and `part.GetWorldRotation()`
    /// (2760–2765), the land check's two reads (3731).
    land_position: [f32; 3],
    land_rotation: [f32; 4],
}

impl Scene {
    /// `PhysicsSit` (`ScenePresence.cs` 3673–3701) on the viewer's route, the
    /// call `SendSitResponse` makes at 3508–3511 before its ten-metre check.
    ///
    /// True means the sit is not the direct path's: either the physics engine
    /// took it — its answer comes later through [`Self::physics_sit_response`]
    /// — or the engine refused it here with its own alert. False lets the
    /// caller run the position fallback, which is what the base
    /// `PhysicsScene.SitAvatar`'s 0 gives the pin when `[Jolt] PhysicsSit` is
    /// off, and what a part with no actor and no `none` shape gives it.
    ///
    /// The attachment half (3675–3676) and the null-scene half (3678–3679) are
    /// the pin's: Ferroan reads an attachment the way `scene_prim` reads one
    /// (`stored_scene.rs` 461–462) and a region always has a physics scene, so
    /// neither can fire here today and both stay written.
    pub(super) fn physics_sit_seat(
        &mut self,
        agent: Uuid,
        part: &ObjectPart,
        root: &ObjectPart,
        offset: [f32; 3],
    ) -> bool {
        // 3675–3676: a missing part or an attachment is the physics engine's to
        // refuse. The route has already found the part, so only the second half
        // can fire.
        if root.shape.pcode == 9 && root.shape.state != 0 {
            return true;
        }
        // 3678–3679: no physics scene answers false and the direct path runs.
        // A region always has one.
        // 3681–3692: the part's actor. Ferroan's part holds an actor once
        // the worker holds a body for it, which `sync_prim_bodies` (`run.rs`
        // 48) places from the prims `physics_prims` collects
        // (`stored_scene.rs` 8239) and `scene_prim` answers — "A part that
        // gets no actor has no body" (450–451) — and which the sync's own
        // answer corrects the record to (Q199a, `part_has_actor`'s doc).
        if !self.part_has_actor(part, root) {
            if part.physics_shape_type == PHYS_NONE {
                // 3683–3685: a `none` shape with no actor is refused with the
                // modal alert, and the refusal ends the sit.
                self.sit_alert(agent, NO_SUITABLE_SURFACE_PHYSICS);
                return true;
            }
            // 3686–3690: every other shape without an actor answers false and
            // the direct path seats — the pin's non-physical phantom case,
            // whose alert is commented out at 3688.
            return false;
        }
        // 3694–3700: `m_requestedSitTargetID = part.LocalId`, then
        // `SitAvatar(...) != 0`. `PhysicsSitResponse` never reads the requested
        // target, so Ferroan's record carries the part instead.
        if !self.physics_sit_gate {
            // `JoltScene.cs` 2483–2484: the gate off answers 0, `PhysicsSit`
            // zeroes the requested target (3699) and returns false, and core
            // seats the avatar at the clicked point itself.
            return false;
        }
        let Some(camera) = self
            .presences
            .get(&agent)
            .map(|avatar| avatar.body.view().camera_center)
        else {
            // The presence went between the route's read and this one, and the
            // pin's callback would seat a presence the scene no longer holds.
            // The sit still stops here: 3696 answers 1 either way.
            return true;
        };
        if !self.queue_physics_sit(SitRequest {
            agent,
            local: part.local_id,
            camera,
            offset,
        }) {
            // The record is full: the dispatch is refused with its readout and
            // the viewer gets the answer a missed sit ray gives, so no seat is
            // ever pending on a query that was never posted.
            self.sit_alert(agent, NO_SUITABLE_SURFACE_PHYSICS);
        }
        // 3696: `SitAvatar` returned 1, so the sit stops here and the answer
        // comes through the completion pass.
        true
    }

    /// Whether the worker holds a body for `part`. `physics_placed` is the
    /// frame's own record of what `sync_prim_bodies` placed, by root, and
    /// what the worker's own answer left standing — a sync that placed fewer
    /// prims than it asked for, or that a gone worker did not answer at all,
    /// corrects the record to the bodies it really holds (`run.rs`'s
    /// `reconcile_placed` and `worker_is_gone`, Q199a) — so the read costs a
    /// lookup and no cast, and it reads the worker's state rather than the
    /// frame's request.
    ///
    /// A sit that arrives between the part becoming visible and the loop's
    /// next hand-off therefore reads the answer the pin's no-actor branch
    /// gives: `PhysicsSit` 3686–3690 answers false for every shape but
    /// `none`, and core seats the avatar at the clicked point. The pin has
    /// no such window — `AttachToScene` runs `ApplyPhysics` synchronously
    /// (`SceneObjectGroup.cs` 2378) — and the answer its no-actor parts get
    /// is the same false, so the window's seat matches the pin's no-actor
    /// seat and diverges from none of its branches.
    fn part_has_actor(&self, part: &ObjectPart, root: &ObjectPart) -> bool {
        self.physics_placed
            .get(&root.local_id)
            .is_some_and(|prims| prims.iter().any(|prim| prim.local == part.local_id))
    }

    /// `SendAlertMessage` (3685, 3723, 3734): the modal alert packet, whose text
    /// the circuit writes through `Util.StringToBytes256` with no "/" the
    /// non-modal agent alert's rule prepends (`LLClientView.cs` 3186–3192).
    fn sit_alert(&mut self, agent: Uuid, text: &str) {
        self.send(&agent, AvatarPacket::Alert(text.to_owned()));
    }

    /// Take one slot of [`SIT_INFLIGHT`] for a queued query. False refuses and
    /// reports through `region.sit-inflight`; the caller then answers the viewer
    /// the way a missed sit ray is answered.
    pub(super) fn queue_physics_sit(&mut self, request: SitRequest) -> bool {
        let held = self.sit_out.len() + self.sit_waiting.len();
        if held >= SIT_INFLIGHT {
            refuse(
                REGION_SIT_INFLIGHT,
                Kind::Hard,
                SIT_INFLIGHT as u64,
                held.saturating_add(1) as u64,
                "scene.sit",
            );
            return false;
        }
        self.sit_out.push(request);
        true
    }

    /// `CanEnterLandPosition` (`ScenePresence.cs` 3703–3713): the land channel's
    /// object at the target, its `NO_LAND` name, then `CanBeOnThisLand`
    /// (`LandObject.cs` 809–830).
    ///
    /// Ferroan reads the estate's four exemptions through
    /// [`crate::parcels::ParcelMap::exempts`] — `TaxFree`, the installed
    /// administrator rule, the estate owner, every manager and the parcel owner
    /// — and the ban clause through [`crate::parcels::ParcelMap::is_banned`],
    /// which is `IsBannedFromLand`'s own shape (`LandObject.cs` 873–902) and
    /// answers as `IsBannedFromLand_inner` (890–902) does once the exemptions
    /// have already returned true. The ban line's own height is the
    /// configured one (Q704): 823 reads the channel's `BanLineSafeHeight`,
    /// the scene's channel is the `LandManagementModule` itself
    /// (`LandManagementModule.cs` 160), and the module's field is the one
    /// 146's ini read wrote, so the clause reads the scene's
    /// `ban_lines.safe_height` — the same field the enforcement ceiling
    /// reads. `IsRestrictedFromLand_inner` (921–945), the
    /// other clause of 826, has no Ferroan reader: it reads the estate's
    /// `DoDenyMinors`/`DenyMinors`/`DoDenyAnonymous`/`DenyAnonymous` against the
    /// agent's `UserFlags`, and the frame holds no user flags. A seat the pin
    /// would refuse as restricted therefore seats here, and
    /// [docs/found/Q199a.md](../../../../docs/found/Q199a.md) records it.
    fn can_enter_land_position(&self, agent: Uuid, target: [f32; 3]) -> bool {
        let Some(map) = self.parcels.as_ref() else {
            // 3706–3708: no land channel, or no land object at the point.
            return true;
        };
        let Some(parcel) = map.at_metres(target[0], target[1]) else {
            return true;
        };
        if parcel.name == "NO_LAND" {
            return true;
        }
        if map.exempts(agent, parcel.owner) {
            return true;
        }
        let now = self.wall_now().secs as i32;
        // 823–827: under the ban line the ban list decides the seat, and
        // nothing else refuses one here — `IsRestrictedFromLand_inner` (826),
        // the other clause, has no Ferroan reader (this method's doc). The
        // line is the configured height, not a constant (Q704): 823 reads the
        // channel's `BanLineSafeHeight` and the channel is the module (160),
        // whose field 146's ini read wrote — the scene's `ban_lines`.
        !(target[2] < self.ban_lines.safe_height && map.is_banned(parcel, agent, now))
    }

    /// `PhysicsSitResponse` (`ScenePresence.cs` 3716–3793): what core does with
    /// the answer the sit ray gave. `answer` is the callback's four arguments;
    /// `agent` is the presence that asked, which the record carries because the
    /// callback does not.
    pub(super) fn physics_sit_response(&mut self, agent: Uuid, answer: SitResponse) {
        // 3718–3719: a status below zero is ignored.
        if answer.status < 0 {
            return;
        }
        // 3721–3725: no suitable surface.
        if answer.status == 0 {
            self.sit_alert(agent, NO_SUITABLE_SURFACE_PHYSICS);
            return;
        }
        // Ferroan's own guard, which the pin has no need of: the callback runs
        // on a later turn than the request and the avatar may have left. The
        // pin's would dereference a presence `RemoveClient` took.
        if !self.presences.contains_key(&agent) {
            return;
        }
        // 3727–3729: `GetSceneObjectPart(partID)` answers null when the seat is
        // gone, and the callback returns without seating.
        let Some(geometry) = self.seat_geometry(answer.part_id, answer.offset, answer.orientation)
        else {
            return;
        };
        // 3731–3736: the land channel's refusal of the seat's target, which is
        // the part's world position plus the offset turned by its world
        // rotation.
        let target = Self::add3(
            geometry.land_position,
            crate::obb::rotate_vec(answer.offset, geometry.land_rotation),
        );
        if !self.can_enter_land_position(agent, target) {
            self.sit_alert(agent, RESTRICTED_LAND_SIT);
            return;
        }
        self.seat_from_physics(agent, &geometry, answer.status);
    }

    /// The seat's read half: the part, its root, the composition of 3755–3778
    /// and the two poses the write half stores. `None` is the pin's null part
    /// (3727–3729).
    fn seat_geometry(
        &self,
        local: u32,
        offset: [f32; 3],
        orientation: [f32; 4],
    ) -> Option<SeatGeometry> {
        let (part, root) = self.objects.parts_of(local)?;
        let is_root = part.local_id == root.local_id;
        // `GetWorldRotation` (2760–2765): a child composes the root's rotation
        // into its own, and a root keeps its own.
        let land_rotation = if is_root {
            root.rotation
        } else {
            crate::obb::quat_mul(root.rotation, part.rotation)
        };
        // 3775–3778: `m_bodyRot = Orientation` before `Orientation =
        // RootPart.RotationOffset * Orientation`, so the presence keeps the
        // orientation after the child's composition (3757's `part.RotationOffset
        // * Orientation`) and before the root's, and the packet carries the
        // root-composed one `sit_response_values` returns.
        let body_rotation = if is_root {
            orientation
        } else {
            crate::obb::quat_mul(part.rotation, orientation)
        };
        let values = crate::sit::sit_response_values(&part, &root, false, offset, orientation);
        Some(SeatGeometry {
            uuid: part.uuid,
            root_local: root.local_id,
            group_uuid: root.uuid,
            world: crate::sit::seated_world_position(&root, values.position),
            body_rotation,
            land_position: Self::part_world(&part, &root),
            land_rotation,
            values,
        })
    }

    /// The composition's write half (3738–3790): the actor leaves the physical
    /// scene, the move in progress ends, both velocities zero, the parent and
    /// the id, the seat offset and rotation, the response, the broadcast and the
    /// animator's pair.
    fn seat_from_physics(&mut self, agent: Uuid, geometry: &SeatGeometry, status: i32) {
        let Some(avatar) = self.presences.get_mut(&agent) else {
            // The presence went between the guard and the write.
            return;
        };
        // 3738: `RemoveFromPhysicalScene`. Ferroan's stand-in keeps the actor
        // flag and the tick skips a seated presence, as the engine seat's does.
        avatar.body.set_object_seat(true);
        // 3740–3741: `m_movingToTarget` ends, which also clears the control
        // flags and settles the animator.
        avatar.body.halt_command();
        // 3743–3744: `Velocity` and `m_AngularVelocity` zero.
        avatar.body.zero_velocities();
        // 3747: `AddSittingAvatar`. A part with no sit target records no claim
        // in Ferroan's stand-in, as the engine seat's does not either; the
        // sitter list the pin keeps has no stored stand-in of its own.
        // 3749–3750: `ParentPart` and `ParentID`. The seat carries the part's
        // UUID; the block's parent is the **root's** LocalId
        // (`parentPart.ParentGroup.LocalId`, 7537–7541, read back at
        // `frame.rs` 14763 in `full_of`), which is not 3750's — that is the seat part's own
        // and differs from it on a child. Ferroan's presence keeps no
        // `ParentID` field, so only the root's is stored. 3775–3776:
        // `m_bodyRot` and `m_pos`. The tracked world position is the one the
        // seated `AbsolutePosition` getter derives.
        avatar.seat = Some(crate::sit::ObjectSeat {
            part: geometry.uuid,
            root_local: geometry.root_local,
            offset: geometry.values.position,
        });
        avatar.pose.position = geometry.world;
        // The presence's `Rotation` setter keeps the previous rotation when the
        // composed one is not usable (965–992), the rule `seat_avatar` carries
        // through `motion::usable_rotation`.
        if crate::motion::usable_rotation(geometry.body_rotation) {
            avatar.pose.rotation = geometry.body_rotation;
        }
        // 3785–3790: the sit animation the status picks — `"SIT_GROUND"`
        // against a wide top, `"SIT"` otherwise — then
        // `SetMovementAnimations("SIT")`, which plays it.
        if status == ferroan_physics::STATUS_WIDE_TOP {
            avatar.body.sit_on_object_named("SIT_GROUND");
        } else {
            avatar.body.sit_on_object();
        }
        // The presence borrow ends here; the response and the broadcast take
        // the scene afresh. 3780–3781: `SendSitResponse` names the linkset root
        // as the seated object (3557's `part.ParentGroup.UUID`).
        let response = ferroan_protocol::msgs::AvatarSitResponse {
            sit_object: ferroan_protocol::msgs::avatar_sit_response::SitObject {
                id: geometry.group_uuid,
            },
            sit_transform: ferroan_protocol::msgs::avatar_sit_response::SitTransform {
                auto_pilot: true,
                sit_position: geometry.values.position.into(),
                sit_rotation: glam::Quat::from_array(geometry.values.rotation),
                camera_eye_offset: geometry.values.camera_eye.into(),
                camera_at_offset: geometry.values.camera_at.into(),
                force_mouselook: geometry.values.force_mouselook,
            },
        };
        self.send(&agent, AvatarPacket::SitResponse(response));
        // 3783: `SendAvatarDataToAllAgents`.
        self.send_avatar_data_to_all(agent);
    }

    /// The completion pass: run the composition for every query the worker has
    /// answered, and drop the ones whose channel is gone. A stopped worker
    /// answers nothing, so its queries die with it and no seat stays pending on
    /// a region that has stopped stepping.
    pub(super) fn deliver_sit_replies(&mut self) {
        if self.sit_waiting.is_empty() {
            return;
        }
        let mut answered = Vec::new();
        self.sit_waiting.retain(|wait| match wait.reply.try_recv() {
            Ok(result) => {
                answered.push((wait.agent, result));
                false
            }
            Err(mpsc::TryRecvError::Empty) => true,
            Err(mpsc::TryRecvError::Disconnected) => false,
        });
        for (agent, result) in answered {
            if let Ok(answer) = result {
                self.physics_sit_response(agent, answer);
            }
        }
    }
}

/// The frame loop's sit hand-off, in the same call as the camera rays'
/// (`run.rs`'s `hand_to_physics`): post what the sit route queued, run the
/// composition for anything the worker answered at once, and keep the rest in
/// flight.
///
/// [`Physics::sit_ray_post`] is the pin's `Util.FireAndForget` without the
/// wait: it answers a post that did not land on the receiver at once, with the
/// refusal `try_post` already reported, so a record here never waits on a job
/// the worker will not take.
pub(super) fn submit_sit_rays(physics: &Physics, scene: &mut Scene) {
    if scene.sit_out.is_empty() && scene.sit_waiting.is_empty() {
        return;
    }
    for request in std::mem::take(&mut scene.sit_out) {
        let reply = physics.sit_ray_post(
            request.local,
            request.camera,
            request.offset,
            AVATAR_SIT_OFFSET,
        );
        take_sit_answer(scene, request.agent, reply);
    }
    scene.deliver_sit_replies();
}

/// One posted query's answer, taken without waiting: an answer that landed at
/// once is composed at once, as a camera ray the worker answers at once is
/// delivered at once; a post that did not land answers the viewer at once with
/// the refusal `try_post` reported through `physics.request-queue` — the ray
/// never ran and the route already told the viewer the sit is in flight, so the
/// refusal owes the reply a missed sit ray gives, as the record's full refusal
/// does; an answer that has not landed stays in the record for a later turn,
/// which is the arm that keeps the frame thread from ever waiting for a sit
/// ray; and a receiver that died without an answer is the worker's own death,
/// whose query dies with the channel, as `region.sit-inflight`'s row registers.
///
/// Named and not inlined in [`submit_sit_rays`] because the held arm is the
/// one a real worker cannot be made to reach deterministically: it holds no body
/// for a test seat and answers the ignore status, so the query is composed or
/// dropped before the drain runs and the record never shows it held.
pub(super) fn take_sit_answer(
    scene: &mut Scene,
    agent: Uuid,
    reply: mpsc::Receiver<Result<SitResponse, Refusal>>,
) {
    match reply.try_recv() {
        Ok(Ok(answer)) => scene.physics_sit_response(agent, answer),
        Ok(Err(_)) => {
            // The worker's queue refused the post, so the ray never ran. The
            // route answered 3696's 1 — the sit is in flight as far as the
            // viewer knows — so the refusal owes the reply a missed sit ray
            // gives, the status-zero alert, exactly as the record's full
            // refusal does (`queue_physics_sit`), and no viewer waits on a
            // query that was never posted.
            scene.sit_alert(agent, NO_SUITABLE_SURFACE_PHYSICS);
        }
        // The channel died without an answer: the worker's own death, and the
        // registered arm — a stopped worker's queries die with the channel and
        // no seat stays pending on a region that has stopped stepping.
        Err(mpsc::TryRecvError::Disconnected) => {}
        Err(mpsc::TryRecvError::Empty) => scene.sit_waiting.push(SitWait { agent, reply }),
    }
}
