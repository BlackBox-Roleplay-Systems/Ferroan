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
//   Source/OpenSim.Region.Framework/Scenes/Scene.cs
//     (doObjectDuplicateOnRay, 3900-3967)
//   Source/OpenSim.Region.ClientStack.LindenUDP/LLClientView.cs
//     (HandleObjectDuplicateOnRay, 10079-10098)
//   OpenSim-NGC/OpenSim-Tranquillity @ 7dbaf74dd6d4c520d31875b7e37a31fade29323a
// Ferroan changes: Copyright (c) 2026 Ferroan contributors,
// SPDX-License-Identifier: MIT

//! The `ObjectDuplicateOnRay` row (Q864, P5.111): the region's post into the
//! frame's inbound queue and the frame's apply behind it —
//! [`TerrainFrame::object_duplicate_on_ray`] and [`Scene::duplicate_on_ray`],
//! the port of `Scene.doObjectDuplicateOnRay` (`Scene.cs` 3900–3967 at Pin10
//! `7dbaf74dd6`) over the client's `HandleObjectDuplicateOnRay`
//! (`LLClientView.cs` 10079–10098).
//!
//! This file exists while `frame.rs` is being split (Q795c): the row's new
//! scene methods land here and `frame.rs` carries only the `mod` line, the
//! busy-file rule the dispatcher set for this item, the shape
//! [`super::scene_object_owner`] does for Q757's. The copy itself is not
//! here — `SceneGraph.DuplicateObject`'s body is [`crate::link::plan_duplicate`]
//! and the commit is [`Scene::commit_duplicate`], both already carried by
//! [`Scene::duplicate_objects`] for packet 90, and this row's difference from
//! that packet is only where the copy lands and how it is turned.
//!
//! The ray's geometry is [`crate::obb::intersect_obb`], the port of
//! `SceneObjectPart.TestIntersectionOBB` the rez ray already falls through to;
//! `docs/found/Q864.md` records what the row leaves out.

use super::*;

impl TerrainFrame {
    /// `ObjectDuplicateOnRay` (91, Q864): the region's post, carrying the ray's
    /// two ends, the target prim's uuid and the packet's two copy flags, with
    /// every block's local id in packet order. One inbound slot, no answer; a
    /// full queue drops it, as the packet's other posts do.
    ///
    /// `BypassRaycast` and `RayEndIsIntersection` ride the packet and are not
    /// carried: `doObjectDuplicateOnRay` takes both as arguments and reads
    /// neither (`Scene.cs` 3900–3902, 3910–3967), the way
    /// [`SceneCall::ObjectOwner`] leaves `HeaderData.Override` behind.
    #[allow(clippy::too_many_arguments)]
    pub fn object_duplicate_on_ray(
        &self,
        agent: Uuid,
        group_id: Uuid,
        flags: u32,
        ray_start: [f32; 3],
        ray_end: [f32; 3],
        ray_target: Uuid,
        copy_centers: bool,
        copy_rotates: bool,
        local_ids: Vec<u32>,
    ) -> Result<(), TerrainError> {
        self.push(Inbound::ObjectDuplicateOnRay {
            agent,
            group_id,
            flags,
            ray_start,
            ray_end,
            ray_target,
            copy_centers,
            copy_rotates,
            local_ids,
        })
    }
}

impl Scene {
    /// `HandleObjectDuplicateOnRay` → `Scene.doObjectDuplicateOnRay` →
    /// `SceneGraph.DuplicateObject` (Q864). The packet's group folds through
    /// the membership cache here, as `IsGroupMember` does in the client
    /// (10085–10087), and every block runs the body once, as the client's loop
    /// at 10089–10097 does.
    ///
    /// The body resolves two parts and refuses on either being absent: the
    /// source, by the block's local id, and the ray target, by the packet's
    /// uuid (`Scene.cs` 3907–3908). It then casts the ray against the target's
    /// own box — `frontFacesOnly` is the const at 3905 and `CopyCenters` is the
    /// trace's last argument at 3926 — and does nothing when the trace misses,
    /// which is also what a direction the normalisation left zero does, every
    /// face's normal being perpendicular to it.
    ///
    /// On a hit the copy lands half a scale offset out along the hit's world
    /// normal, measured back against the source group's absolute position so
    /// that `plan_duplicate`'s `AbsolutePosition += offset` puts it there, and
    /// it takes the target's world rotation when the packet asks for one.
    /// Everything after that — `CanDuplicateObject`, the ownership block, the
    /// region bound and the commit — is packet 90's, and is not repeated here.
    #[allow(clippy::too_many_arguments)]
    pub(super) fn duplicate_on_ray(
        &self,
        agent: Uuid,
        group_id: Uuid,
        flags: u32,
        ray_start: [f32; 3],
        ray_end: [f32; 3],
        ray_target: Uuid,
        copy_centers: bool,
        copy_rotates: bool,
        local_ids: &[u32],
    ) {
        let membership = self.login_groups(agent);
        let rez_group = if membership.contains_key(&group_id) {
            group_id
        } else {
            Uuid::nil()
        };
        let create_selected = flags & rez::CREATE_SELECTED != 0;
        let clients = !self.viewers.is_empty();
        let propagate = self.objects.propagate_permissions();
        // 3908: `GetSceneObjectPart(RayTargetObj)` takes the packet's uuid, not
        // a local id, and resolves once for the packet because the ray and the
        // target are the same for every block the client's loop walks. A nil or
        // unknown target leaves `target2` null and the guard at 3912 refuses
        // every id, so the packet copies nothing.
        let Some(target) = self.objects.trace_of(ray_target) else {
            return;
        };
        // 3914–3915: `RayEnd - RayStart`, normalised. `Vector3.Normalize`
        // divides each component by the length and answers the zero vector at
        // or below the guard (docs/found/Q569a.md, Q471.md), so a segment no
        // longer than a millimetre leaves a zero direction and the trace below
        // misses every face — no copy, as the pin makes.
        let direction = crate::look_at::normalize_vec3([
            ray_end[0] - ray_start[0],
            ray_end[1] - ray_start[1],
            ray_end[2] - ray_start[2],
        ]);
        // 3926: `TestIntersectionOBB` against the target alone, not against the
        // scene, and `Quaternion.Identity` as the unused `parentrot` the port
        // documents.
        let Some(hit) =
            crate::obb::intersect_obb(ray_start, direction, &target, true, copy_centers)
        else {
            return;
        };
        // The bound and the budget read once for the packet, as the sibling
        // does: between the per-id checks only this packet's own commits move
        // the kept count (Q71).
        let mut budget = self.objects.room_budget();
        // One clone per root per packet, shared across the blocks that name it.
        let mut sources: HashMap<u32, Rc<[ObjectPart]>> = HashMap::new();
        for &local_id in local_ids {
            let Some(facts) = self.objects.describe(local_id) else {
                continue;
            };
            // 3907: the source part and its group. `Scale` is the part's own
            // shape scale (3930) and the group answers its root's absolute
            // position (3947), so both reads need the pair.
            let Some((part, root)) = self.objects.parts_of(local_id) else {
                continue;
            };
            // CanDuplicateObject reads the parcel at the source group's
            // position; a missing parcel refuses, as it does for packet 90.
            let position = root.group_position;
            let parcel = self
                .parcels
                .as_ref()
                .and_then(|parcels| parcels.at_metres(position[0], position[1]));
            if !self.allows_duplicate(agent, local_id, parcel) {
                continue;
            }
            let root_id = facts.root_local_id;
            let Some(ids) = self.objects.group_local_ids(root_id) else {
                continue;
            };
            if !budget.take(ids.len() as u64, "duplicate") {
                continue;
            }
            let source = match sources.get(&root_id) {
                Some(source) => Rc::clone(source),
                None => {
                    let Some(parts) = self.live_group_parts(root_id) else {
                        continue;
                    };
                    let source: Rc<[ObjectPart]> = Rc::from(parts);
                    sources.insert(root_id, Rc::clone(&source));
                    source
                }
            };
            // 3930–3940: the offset is half the source's scale on the last
            // non-zero axis of the hit's *local* face normal, 0.5 when the face
            // carries none, and the absolute value of whichever it lands on.
            let mut scale_offset = 0.5f32;
            if hit.aa_face[0] != 0.0 {
                scale_offset = part.shape.scale[0];
            }
            if hit.aa_face[1] != 0.0 {
                scale_offset = part.shape.scale[1];
            }
            if hit.aa_face[2] != 0.0 {
                scale_offset = part.shape.scale[2];
            }
            let offset = scale_offset.abs() / 2.0;
            // 3941–3947: the hit point pushed out along the hit's world normal
            // by that half, then measured back against the source group's
            // absolute position — the root's own group position, which is what
            // `plan_duplicate` adds to the copy's (TB441's reading of
            // `SceneObjectGroup.AbsolutePosition` 931–934).
            let offset = [
                hit.ipoint[0] + hit.normal[0] * offset - root.group_position[0],
                hit.ipoint[1] + hit.normal[1] * offset - root.group_position[1],
                hit.ipoint[2] + hit.normal[2] * offset - root.group_position[2],
            ];
            // 3949–3961: `CopyRotates` turns the copy to the target's world
            // rotation, which is the rotation the trace pose already carries —
            // a root's own offset rotation, a member's the root's times its own
            // — normalised the way the `RotationOffset` setter normalises what
            // `UpdateRotation` writes. Without the flag the copy keeps its
            // clone's rotation, as `Quaternion.Identity` leaves it.
            let rotation = if copy_rotates {
                pin_normalize(target.rotation)
            } else {
                IDENTITY_QUAT
            };
            let plan = link::plan_duplicate(
                &source,
                offset,
                rotation,
                agent,
                rez_group,
                create_selected,
                propagate,
                false,
                &mut || Uuid::new_v4(),
                &mut || self.local_ids.allocate(),
                clients,
            );
            // The copy persists and inherits the source group's inventory
            // metadata, as the memberwise clone leaves it (Q71).
            let meta = self.objects.group_meta(facts.root_local_id);
            self.commit_duplicate(&plan, meta);
            if plan.selected {
                self.objects.set_selected(plan.parts[0].local_id, true);
            }
            self.offer_scheduled(&plan.parts, &plan.schedules);
        }
    }
}
