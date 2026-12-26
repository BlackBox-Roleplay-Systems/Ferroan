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
//     (StandUp 3334-3436 with the pose 3358-3414, IsSatOnObject 1019,
//      HandleAgentRequestSit 3569-3605 with the stands at 3597 and 3600,
//      SendSitResponse 3483-3567 with the m_sitAvatarHeight sample 3500-3501
//      and the actor removal 3519-3520, HandleAgentSitOnGround 3943-3957,
//      HandleAgentUpdate's CONTROL_STAND_UP 2831-2843 and
//      TeleportWithMomentum's StandUp(false) 1877-1878)
//   OpenSim-NGC/OpenSim-Tranquillity @ 7dbaf74dd6d4c520d31875b7e37a31fade29323a
// Ferroan changes: Copyright (c) 2026 Ferroan contributors,
// SPDX-License-Identifier: MIT

//! The stand pose all three of Ferroan's stand routes run (Q199b, P3.79b).
//!
//! `StandUp` (3334–3436) is one method in the pin and three doors in Ferroan,
//! two of them because its two sit doors were ported by two items and keep two
//! seat records:
//!
//! - [`Scene::stand_up_presence`] — the NPC door's stand, the re-sit a
//!   `HandleAgentRequestSit` on another part runs first (3597), a ground sit's
//!   stand (3600) and a group's departure for an NPC seated on it. It reads the
//!   body's [`SitSeat`](crate::motion::SitSeat), which `handle_agent_sit` wrote
//!   (Q629), and it has computed the pose since Q629.
//! - [`Scene::clear_seat`] — the viewer's stand: the re-sit `sit_request` runs
//!   before [`Scene::send_sit_response`]'s refusals and the teleport's
//!   `StandUp(false)` (1877–1878). It reads the presence's
//!   [`ObjectSeat`](crate::sit::ObjectSeat), which `seat_avatar` and the engine
//!   seat wrote (Q198a, Q199a), and it dropped the claim, the parent and the
//!   body's sit flags and left the avatar at its current world position — the
//!   pose was Q199's, and Q199b is the half of it this row takes.
//!
//! [`Scene::release_object_seat_after_stand`] is the same viewer's stand reached
//! by the other door, the `CONTROL_STAND_UP` control's reconcile (2831–2843),
//! where the body half has already run and the packet's rotation has replaced
//! both of Ferroan's rotation stores. Its pose is gathered here too, but ahead
//! of the body half: `inbound.rs` gathers before `Body::apply` and hands the
//! pose to the reconcile, the pin's own order — `StandUp` reads `m_bodyRot`,
//! the sit's value, at 2831–2843, ahead of the packet rotation's write at
//! 2871. A viewer asking to stand must not land somewhere different according
//! to which door the ask came through.
//!
//! The pose itself is [`crate::sit::stand_pose`], the eight terms of 3361–3414
//! written once. What is here is the gather: the seat from whichever record holds
//! it, the part's figures from the store, and the two heights the branches read.
//! Every route calls [`Scene::stand_pose_for`], so a term that moves in the pin
//! moves for all of them.
//!
//! One route still does not pose, and [`docs/found/Q199b.md`](../../../../docs/found/Q199b.md)
//! carries what it costs: [`Scene::stand_up_sitter`], the deRez eviction, whose
//! viewer half stands after the group has left, so the part the seat names is out
//! of the store and the gather answers `None`. It is a data gap and not a scope
//! gap — closing it reorders the eviction, whose kills, claim removal and
//! wind-volume end all follow `remove_group` today.

use uuid::Uuid;

use super::scene_state::Scene;
use crate::sit::{StandPose, StandPoseFacts};

impl Scene {
    /// The seat a stand reads: the part it names and the group-relative offset
    /// (`m_pos`), from whichever of the two records holds it.
    ///
    /// The pin has one seat — `ParentPart` and `m_pos` — and Ferroan writes it
    /// twice. The two records are mutually exclusive in practice:
    /// [`Body::set_sit`](crate::motion::Body::set_sit) writes the body's on the
    /// NPC door and [`Body::set_object_seat`](crate::motion::Body::set_object_seat)
    /// a flag on the viewer's, and no route writes both — but a stand that read
    /// only one of them would gather a pose for the other's sitter from a stale
    /// offset or from none. The lookup prefers the viewer's record, which is the
    /// one [`Scene::clear_seat`] releases.
    ///
    /// `None` is 3338's `satOnObject == false` (`IsSatOnObject`, 1019): a ground
    /// sit, or a presence with no seat at all. 3344's branch does not run there
    /// and the pin recomputes nothing.
    ///
    /// Q468's push reads the same seat for the two places the pin names
    /// `ParentPart`: the pushee's position at `LSLSystemAPI.cs` 6610-6612 and
    /// the seat part's `GetWorldRotation` inside the presence's
    /// `GetWorldRotation` (1062-1073).
    pub(super) fn seated_stand_seat(&self, agent: Uuid) -> Option<(Uuid, [f32; 3])> {
        let avatar = self.presences.get(&agent)?;
        avatar
            .seat
            .as_ref()
            .map(|seat| (seat.part, seat.offset))
            .or_else(|| {
                avatar
                    .body
                    .sitting_on()
                    .map(|seat| (seat.part, seat.offset))
            })
    }

    /// The pose [`crate::sit::stand_pose`] answers for `agent`, gathered the way
    /// `StandUp` reads it (`ScenePresence.cs` 3358–3414 at Pin10).
    ///
    /// This is the one computation: [`Scene::stand_up_presence`],
    /// [`Scene::clear_seat`] and
    /// [`Scene::release_object_seat_after_stand`] all come through here.
    ///
    /// `None` is one of the pin's two "no pose" answers, and the routes tell them
    /// apart by the seat they already hold — 3338's `satOnObject` false, where
    /// [`Scene::seated_stand_seat`] answers `None`, and the seat's part having
    /// left the world, where 3347–3362 would read a null part and
    /// [`StoredScene::sit_facts`](crate::stored_scene::StoredScene::sit_facts)
    /// answers `None` for a uuid the store no longer holds.
    pub(super) fn stand_pose_for(&self, agent: Uuid) -> Option<StandPose> {
        let (part, seat_offset) = self.seated_stand_seat(agent)?;
        let facts = self.objects.sit_facts(part)?;
        let avatar = self.presences.get(&agent)?;
        // 3408: the appearance height, the NPC's own look or the viewer's, taken
        // through `arrival_avatar_height` — 5540-5542's zero default, which the
        // pin applies in `AddToPhysicalScene` before the actor is made and
        // Ferroan's stand-in has no actor to take for it. The sit reads the same
        // field through the same rule (`sit::sit_seat_height`), so one avatar's
        // height is one figure on both routes; a zero is 1.9 here exactly as it
        // is there. What 3408's `> 0` refuses — a negative, or a non-finite one,
        // D210 — reaches 3411's 0.9 as it does in the pin, and this guard does
        // not take D210's non-finite divergence, which is the seat's and not
        // 3411's. `None` is the pin's null `Appearance`.
        let appearance_height = avatar
            .npc
            .as_ref()
            .map(|npc| npc.look.height)
            .or_else(|| {
                self.viewers
                    .get(&agent)
                    .map(|viewer| viewer.link.look.height)
            })
            .map(crate::sit::arrival_avatar_height);
        Some(crate::sit::stand_pose(&StandPoseFacts {
            // 3361–3362: the seat group's root rotation and its absolute
            // position, which the zero-`StandOffset` branch stands from.
            root_rotation: facts.root_rotation,
            group_absolute: facts.group_absolute,
            // 3362: `m_pos`, the seat offset the sit wrote into whichever record
            // holds it.
            seat_offset,
            // 3364: the presence's own body rotation, the second factor — the
            // pin's one store `m_bodyRot`, whose Ferroan mirror is the pose's
            // rotation, the store the published block reads. The explicit sit
            // answered `Rotation = newRot` (3911, guarded at 958–981) with the
            // pose write alone (`seat_avatar`); the pin's actor is away while
            // the avatar sits (3519–3520), so the body's rotation store never
            // carries the sit; and `Body::apply` returns before its rotation
            // write while the seat flag holds. The control door's caller
            // gathers ahead of that write, the order 2831–2843 runs ahead of
            // 2871.
            body_rotation: avatar.pose.rotation,
            // 3368 and 3390–3392: the part's stand offset, which picks the
            // branch, and its world position and rotation, which the
            // zero-`StandOffset` branch never reads.
            stand_offset: facts.stand_offset,
            part_position: facts.position,
            part_rotation: facts.world_rotation,
            // 3386: `m_sitAvatarHeight`, sampled at 3500–3501 and kept across the
            // sit because 3519–3520 takes the actor away — which is why the
            // viewer's sit route samples it and the field is not left at its 2.0
            // default.
            sit_avatar_height: avatar.body.sit_avatar_height(),
            appearance_height,
        }))
    }
}
