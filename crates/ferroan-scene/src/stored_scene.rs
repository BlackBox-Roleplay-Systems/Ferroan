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
// Copyright (c) 2006-2016, openmetaverse.co
// All rights reserved.
//
// - Redistribution and use in source and binary forms, with or without
//   modification, are permitted provided that the following conditions are met:
//
// - Redistributions of source code must retain the above copyright notice, this
//   list of conditions and the following disclaimer.
// - Neither the name of the openmetaverse.co nor the names
//   of its contributors may be used to endorse or promote products derived from
//   this software without specific prior written permission.
//
// THIS SOFTWARE IS PROVIDED BY THE COPYRIGHT HOLDERS AND CONTRIBUTORS "AS IS"
// AND ANY EXPRESS OR IMPLIED WARRANTIES, INCLUDING, BUT NOT LIMITED TO, THE
// IMPLIED WARRANTIES OF MERCHANTABILITY AND FITNESS FOR A PARTICULAR PURPOSE
// ARE DISCLAIMED. IN NO EVENT SHALL THE COPYRIGHT OWNER OR CONTRIBUTORS BE
// LIABLE FOR ANY DIRECT, INDIRECT, INCIDENTAL, SPECIAL, EXEMPLARY, OR
// CONSEQUENTIAL DAMAGES (INCLUDING, BUT NOT LIMITED TO, PROCUREMENT OF
// SUBSTITUTE GOODS OR SERVICES; LOSS OF USE, DATA, OR PROFITS; OR BUSINESS
// INTERRUPTION) HOWEVER CAUSED AND ON ANY THEORY OF LIABILITY, WHETHER IN
// CONTRACT, STRICT LIABILITY, OR TORT (INCLUDING NEGLIGENCE OR OTHERWISE)
// ARISING IN ANY WAY OUT OF THE USE OF THIS SOFTWARE, EVEN IF ADVISED OF THE
// POSSIBILITY OF SUCH DAMAGE.
//
// Ported from SceneGraph.AddSceneObject, SceneObjectGroup.AttachToScene,
// SendFullAnimUpdateToClient and DeleteGroupFromScene, Scene.Inventory.cs
// DeRezObjects, and SceneObjectPart.ApplyPhysics, AddToPhysics, ClampScale
// and SendUpdateToClient at Tranquillity
// c401bceecd1684832ae8ba86a31b5ee01a4ded7b, and Utils.Clamp at libopenmetaverse
// a3596616c1c8cf23d2cfb9c71e0b0b4dd36d7d6b.

// SceneObjectPart.PhysicsCost at Tranquillity 41f18f983bb2bfc82e033fed410d361ba57d5aa4.
//
// Source/Phlox.ScriptEngine/LSLSystemAPI.cs 1–7 and 9–37 and
// Source/Phlox.ScriptEngine/PhloxEngine.cs 1–29 carry (c) 2015, InWorldz
// Halcyon Developers under the BSD-3-Clause:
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
// Source/Phlox.ScriptEngine/LinksetDataPhloxExtensions.cs 1–6 carries
// (c) 2026 Legion Builds under the Mozilla Public License, v. 2.0:
//
// Copyright (c) 2026 Legion Builds
//
// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.
//
// The Q440 block ports the five `llLinksetData*` bodies and the
// `linkset_data` post from LSLSystemAPI.cs (17110–17131, 17147–17183,
// 17244–17255) and PhloxEngine.cs (`DrainPrimLane` 2022-2058,
// `PostObjectLinksetDataEvent` 2070–2088), and the Phlox extensions' SL
// code maps from LinksetDataPhloxExtensions.cs (35–66), at
// OpenSim-NGC/OpenSim-Tranquillity 7dbaf74dd6d4c520d31875b7e37a31fade29323a.
// The full Halcyon terms are also in licenses/Halcyon.txt and the full MPL
// terms in licenses/MPL-2.0.txt.

//! Restored world objects share one set of local IDs and cache revisions across viewers.

use std::collections::{BTreeMap, HashMap, HashSet};
use std::sync::atomic::{AtomicBool, AtomicI64, AtomicU32, AtomicU64, Ordering};
use std::sync::{Arc, Mutex, MutexGuard};
use uuid::Uuid;

use ferroan_diag::{Kind, OBJECT_MEDIA_LLSD, OBJECT_TASK_ITEMS, REGION_OBJECTS, refuse};
use ferroan_scripting::ItemFacts;
use ferroan_types::TextureEntry;

use crate::PhysicsInertia;
use crate::client_flags::LinksetPermissions;
use crate::collision_sounds::PartSoundState;
use crate::entity_queue::{FULL_UPDATE, FULL_UPDATE_WITH_ANIM, MATERIAL_OVR};
use crate::linkset_store::{self, LinksetStore};
use crate::motion::rotate_by_quat;
use crate::obb::{quat_mul, rotate_vec};
use crate::object_change::{self, Applied, Change, EditDecision, LinkPart, ScaleLimits};
use crate::object_owner::OwnerPlan;
use crate::objects::{InventoryItem, MAX_REGION_OBJECTS, MAX_TASK_ITEMS};
use crate::prim_update::{LinksetUpdateFlags, PrimUpdateError, StoredPrimUpdate};
use crate::viewer_cache::{self, CacheView};
use crate::{KeyframeMotion, ObjectAnimation, ObjectGroup, ObjectPart, PriorityEntity, Vehicle};

const PHYSICS: u32 = 1; // PrimFlags.Physics
const PHANTOM: u32 = 0x400; // PrimFlags.Phantom
/// `PrimFlags.Scripted`: the bit `CreateScriptInstance` adds to a part whose
/// inventory gains a script (`SceneObjectPartInventory.cs` 492 at Pin10) and
/// `RemoveInventoryItem` takes back when the last script item leaves
/// (1487). `AddFlag` sets the bit and schedules nothing
/// (`SceneObjectPart.cs` 2158-2169), so the write rides the block the
/// replacement's own schedule revises.
const SCRIPTED: u32 = 0x40;
/// The largest `mask` argument `llSetInventoryPermMask` writes (Q448):
/// `MASK_NEXT` (`SlConst.cs` 153 at Pin10), the pin's `default: return`
/// (`LSLSystemAPI.cs` 5550-5551) leaving every index past it writing nothing.
const PERM_MASK_ITEM_NEXT: u8 = 4;
pub(crate) const VOLUME_DETECT: u32 = 0x4000; // PrimFlags.JointLP2P, read by VolumeDetectActive
const PHYS_SHAPE_NONE: u8 = 1; // PhysShapeType.none
const PHYS_SHAPE_CONVEX: u8 = 2; // PhysShapeType.convex
const FLEXIBLE: u8 = 0x80; // Extrusion.Flexible
const TEMPORARY_ON_REZ: u32 = 0x2000_0000; // PrimFlags.TemporaryOnRez
/// `SceneObjectPart` cuts Description to 127 UTF-8 bytes on assignment.
const DESCRIPTION_LIMIT: usize = 127;
/// `AssetType.LSLText`: the asset type a script's own inventory item carries,
/// the check the pin makes on the item it finds in `GetInventorySelf`
/// (`TaskInventoryItem.Type`, `LSLSystemAPI.cs` 544 at Pin10 — Q476) and in
/// `DrainPrimLane`'s link-message walk (`PhloxEngine.cs` 2042 — Q243). It is
/// the **asset-type** column (`TaskInventoryItem.Type`, filled from the
/// `assetType` column at `SQLiteSimulationData.cs` 1979), not the
/// inventory-type column beside it, and the two are independent: the object
/// XML carries `<InvType>` and `<Type>` as separate elements
/// (`SceneObjectSerializer.cs` 557, 569). The value is `AssetType.LSLText`
/// itself, read from the OpenMetaverse assembly the harness links (Q476's
/// probe; `fixtures/script-oracle/animation.txt`'s `atype lsltext 10` head
/// line).
pub(crate) const ASSET_TYPE_LSL_TEXT: i32 = 10;

/// The grant one task-inventory row carries, as the pin's `GetInventorySelf`
/// reads it (Q476): the row with the given item id whose asset type is
/// `AssetType.LSLText`, and nothing else — an item the part does not hold, or
/// one that is not a script item, is the pin's null item.
fn script_item_grant(items: &[InventoryItem], item_id: Uuid) -> Option<(Uuid, i32)> {
    items
        .iter()
        .find(|item| item.item_id == item_id && item.asset_type == ASSET_TYPE_LSL_TEXT)
        .map(|item| (item.perms_granter, item.perms_mask))
}

/// The name of the one script item the given rows hold under `item_id` (Q495),
/// the same row and the same `Type == 10` test [`script_item_grant`] reads and
/// the pin's `GetInventorySelf` (`LSLSystemAPI.cs` 527-555) applies before
/// `llGetScriptName` (1850) answers the item's `Name`.
fn script_item_name(items: &[InventoryItem], item_id: Uuid) -> Option<String> {
    items
        .iter()
        .find(|item| item.item_id == item_id && item.asset_type == ASSET_TYPE_LSL_TEXT)
        .map(|item| item.name.clone())
}

/// The ids of one inventory's `AssetType.LSLText` rows, in the inventory's own
/// order — the filter the pin's `DrainPrimLane` posts under (Q440's fan-out
/// walk): `kvp.Value.Type == (int)AssetType.LSLText`, with the redundant
/// `|| kvp.Value.Type == 10` disjunct the same figure spelled twice
/// (`PhloxEngine.cs` 2036-2044 at Pin10, the clone-and-walk the row's limit
/// line cites). The read takes the id and nothing else: where the pin's lane
/// clones the part's whole task inventory per prim before filtering it, this
/// helper copies no row, so the walk's per-event figure is the ids it holds
/// and not the inventory it reads.
fn lsl_item_ids(items: &[InventoryItem]) -> Vec<Uuid> {
    items
        .iter()
        .filter(|item| item.asset_type == ASSET_TYPE_LSL_TEXT)
        .map(|item| item.item_id)
        .collect()
}

/// The OSSL gate's item facts off the row the given item id names (Q533's
/// review round): the four `TaskInventoryItem` fields the pin's
/// `OsslGate.Test` reads — `OwnerID`, `CreatorID`, `GroupID` and
/// `CurrentPermissions` (`OsslGate.cs` 216, 224-245 at Pin10) — the creator
/// read as the pin's `TaskInventoryItem.CreatorID` carries it, the
/// `CreatorIdentification` text through
/// [`crate::object_properties::creator_uuid`]. Unlike [`script_item_grant`]'s
/// read this makes no asset-type check: the `Type == 10` test belongs to the
/// pin's `GetInventorySelf` — the permission path, Q476 — and the gate's own
/// resolution, `OsslItem => m_host?.Inventory?.GetInventoryItem(m_itemID)`
/// (`LSLSystemAPI.cs` 11746 at Pin10), has no counterpart of it.
fn gate_item_facts(items: &[InventoryItem], item_id: Uuid) -> Option<ItemFacts> {
    items
        .iter()
        .find(|item| item.item_id == item_id)
        .map(|item| ItemFacts {
            owner_id: item.owner_id,
            creator_id: crate::object_properties::creator_uuid(&item.creator_id),
            group_id: item.group_id,
            current_permissions: item.current_permissions,
            experience_id: item.experience_id,
        })
}

/// The `ExperienceID` one task-inventory row carries, as
/// `GetMetadataPostHandler` 1007 reads it (Q669): the row with the given item
/// id and nothing else, with no asset-type check — `GetInventoryItem`'s only
/// refusal is a row the part does not hold, the same resolution
/// [`gate_item_facts`]'s read makes. A held row answers its id even when that
/// id is the zero UUID; the handler's empty map for a zero id is the
/// capability's, not the row's. An item the part does not hold is the pin's
/// null item, whose undef the handler answers at 1017.
fn item_experience_of(items: &[InventoryItem], item_id: Uuid) -> Option<Uuid> {
    items
        .iter()
        .find(|item| item.item_id == item_id)
        .map(|item| item.experience_id)
}

/// `region.object-media-llsd`, the reply cap `ObjectMedia::handle` enforces
/// (`crates/ferroan-region/src/object_media.rs` `MAX_LLSD`). The read bounds
/// the stored media list against it before `live_part` copies the part, so a
/// get on a column too long to answer never spends the copy. The two numbers
/// this and `object_media.rs` each hold are the same; the cap and the smallest
/// face are measured there from the recording, and
/// `the_read_pre_filter_matches_the_reply_cap` ties them so neither can move
/// alone.
pub const MEDIA_REPLY_CAP: usize = 2 * 1024 * 1024;
/// The smallest face the reply's face list can write: a nulled one, `<undef />`
/// in the spaced form the pin uses (`MoapModule.cs` 335), which is what
/// `object_media.rs` measures as `UNDEF_FACE_BYTES`. Every entry of a stored
/// list writes at least this many bytes into the reply, so a list whose count
/// times it cannot fit [`MEDIA_REPLY_CAP`] cannot answer inside the cap.
pub const MEDIA_MIN_FACE_BYTES: usize = b"<undef />".len();

/// `region.objects`. A derived default stays at the production cap.
struct ObjectCap(AtomicU64);

impl Default for ObjectCap {
    fn default() -> Self {
        Self(AtomicU64::new(MAX_REGION_OBJECTS))
    }
}

/// One packet pass's `region.objects` budget: the bound and the kept count
/// read once, then every listed group's prims taken against them. A
/// duplicate packet re-checks the updated count per listed id
/// (`a_duplicate_packet_counts_each_copy_against_the_updated_bound`), and
/// between the checks only the packet's own commits move the kept count, so
/// one read answers every id — a packet naming thousands of ids would
/// otherwise pay the runtime scan and the hidden-set clone per id, on the
/// frame thread (Q71).
pub(crate) struct RoomBudget {
    cap: u64,
    kept: u64,
}

impl RoomBudget {
    /// Takes `count` prims against the budget, refusing and reporting when
    /// the take would pass the bound. A refusal does not spend the budget:
    /// a later id in the same packet still sees the prims it kept.
    pub(crate) fn take(&mut self, count: u64, route: &str) -> bool {
        if self.kept.saturating_add(count) > self.cap {
            refuse(
                REGION_OBJECTS,
                Kind::Hard,
                self.cap,
                self.kept.saturating_add(count),
                route,
            );
            return false;
        }
        self.kept = self.kept.saturating_add(count);
        true
    }
}

/// `GroupRotation * OffsetPosition`. Identity rotation leaves the offset.
fn rotate_offset(rotation: [f32; 4], offset: [f32; 3]) -> [f32; 3] {
    let [x, y, z, w] = rotation;
    let [vx, vy, vz] = offset;
    let tx = 2.0 * (y * vz - z * vy);
    let ty = 2.0 * (z * vx - x * vz);
    let tz = 2.0 * (x * vy - y * vx);
    [
        vx + w * tx + (y * tz - z * ty),
        vy + w * ty + (z * tx - x * tz),
        vz + w * tz + (x * ty - y * tx),
    ]
}

/// World position, name and owner of a live part against its linkset root:
/// the root's group position for the root itself, the root position plus the
/// root-turned offset for a member (Q71).
/// `SceneObjectPart.AbsolutePosition`: the root's group position for a root
/// (`_parentID == 0`), and the root's group position plus the turned offset
/// for a child. [`StoredScene::speaker`] reads it for a chat speaker; a sound
/// reads it for the position it sends.
pub(crate) fn absolute_position(part: &ObjectPart, root: &ObjectPart) -> [f32; 3] {
    world_speaker(part, root).0
}

fn world_speaker(part: &ObjectPart, root: &ObjectPart) -> ([f32; 3], String, Uuid) {
    let position = if part.local_id == root.local_id {
        root.group_position
    } else {
        let turned = rotate_offset(root.rotation, part.offset);
        [
            root.group_position[0] + turned[0],
            root.group_position[1] + turned[1],
            root.group_position[2] + turned[2],
        ]
    };
    (position, part.name.clone(), part.owner_id)
}

impl ObjectPart {
    /// Physics cost reported by this scene part. A Jolt actor supplies a shape count.
    /// A missing actor uses SceneObjectPart's default cost and physical scale factor.
    pub fn physics_cost(
        &self,
        actor: Option<(&ferroan_physics::Physics, usize)>,
    ) -> Result<f32, ferroan_physics::Refusal> {
        if self.physics_shape_type == PHYS_SHAPE_NONE {
            return Ok(0.0);
        }
        if let Some((worker, index)) = actor
            && let Some(count) = worker.shape_count(index)?
        {
            return Ok(count);
        }
        let cost = if self.flags & PHYSICS != 0 {
            0.1 * (1.0 + 0.01333 * self.shape.scale.iter().map(|v| v * v).sum::<f32>())
        } else {
            0.1
        };
        Ok(cost)
    }
}

/// Effective nonphysical scale limits when ClampPrimSize is enabled.
#[derive(Debug, Copy, Clone, PartialEq)]
pub struct PrimScaleLimits {
    pub min: f32,
    pub max: f32,
}

impl PrimScaleLimits {
    fn apply(self, scale: &mut [f32; 3]) {
        for axis in scale {
            // Utils.Clamp tests the upper bound first, including for reversed limits.
            *axis = if *axis < self.max {
                axis.max(self.min)
            } else {
                self.max
            };
        }
    }
}

/// Physical and nonphysical size limits from Scene's fields.
///
/// [`Default`] is those fields before configuration is read: nonphysical
/// 0.001 to 256, physical 0.01 to 10.
#[derive(Debug, Copy, Clone, PartialEq)]
pub struct PhysicsScaleLimits {
    pub nonphys_min: f32,
    pub nonphys_max: f32,
    pub phys_min: f32,
    pub phys_max: f32,
}

impl Default for PhysicsScaleLimits {
    fn default() -> Self {
        Self {
            nonphys_min: 0.001,
            nonphys_max: 256.0,
            phys_min: 0.01,
            phys_max: 10.0,
        }
    }
}

/// ClampScale assigns an axis below `min` to `min`, else an axis above `max` to `max`.
fn pose_of(part: &ObjectPart, root: &ObjectPart) -> crate::obb::TracePart {
    // `IsRoot` is the two parts being the same part, the test `part_pose_of`
    // makes. `part.parent_id` is the pin's `ParentID` word and carries the
    // wearer's local id on a worn root (`AttachmentsModule.cs` 1144), so it is
    // not the selector (`obb::world_pose`, Q571c).
    let is_root = part.local_id == root.local_id;
    crate::obb::world_pose(
        part.group_position,
        part.rotation,
        part.offset,
        part.shape.scale,
        is_root,
        root.group_position,
        root.rotation,
    )
}

/// One part as [`ferroan_modules::Prim`]: the pose [`pose_of`] answers, plus
/// the shape fields `MapImageModule.DrawObjectVolume` reads beside it and the
/// parsed default face's colour. See [`StoredScene::map_prims`].
fn map_prim(part: &ObjectPart, root: &ObjectPart) -> ferroan_modules::Prim {
    let pose = pose_of(part, root);
    let texture = crate::prim_appearance::parsed_entry(&part.shape.texture)
        .default_view()
        .map(|face| {
            let rgba = face.rgba;
            [rgba.r, rgba.g, rgba.b, rgba.a]
        });
    ferroan_modules::Prim {
        local_id: part.local_id,
        position: pose.position,
        rotation: pose.rotation,
        // `world_pose` carries `Shape.Scale` through unchanged, which is the
        // field 390 reads into the draw (311 is the one-metre test).
        scale: pose.scale,
        pcode: part.shape.pcode,
        texture_rgba: texture,
    }
}

fn clamp_scale(scale: &mut [f32; 3], min: f32, max: f32) {
    for axis in scale {
        if *axis < min {
            *axis = min;
        } else if *axis > max {
            *axis = max;
        }
    }
}

/// AddToPhysics runs ClampScale only for a part that would receive an actor.
fn actor_clamps_scale(
    part: &ObjectPart,
    is_root: bool,
    root_flags: u32,
    attachment: bool,
    collidable: bool,
) -> bool {
    if !collidable {
        return false;
    }
    // A root stored as none is replaced with the default shape and still clamped.
    // A child stored as none returns before ClampScale.
    if part.physics_shape_type == PHYS_SHAPE_NONE && !is_root {
        return false;
    }
    let physical = root_flags & PHYSICS != 0;
    let phantom = root_flags & PHANTOM != 0;
    // The column and the JointLP2P bit are the same VolumeDetectActive flag after a load.
    let volume = part.volume_detect || part.flags & VOLUME_DETECT != 0;
    (!phantom || physical || volume) && !attachment && part.shape.path_curve != FLEXIBLE
}

/// `AddToPhysics` → `ClampScale` for one part that would receive an actor, with
/// the **group's** flags and attachment state. `ApplyPhysicsToParts`
/// (`SceneObjectGroup.cs` 3163–3188 at Pin10 `7dbaf74dd6`) hands a group of
/// more than one part `m_rootPart.GetEffectiveObjectFlags()` to the root and to
/// every member, and `ClampScale` (`SceneObjectPart.cs` 3252, reached at 5042)
/// picks its bound from that same flag, so a child's own physics flag never
/// reaches the choice: a physical root clamps a collidable child with the
/// physical bounds whether or not the child is physical itself. `is_root` is
/// the part's role in the group, not a fact about its shape.
fn clamp_actor_scale(
    part: &mut ObjectPart,
    is_root: bool,
    root_flags: u32,
    attachment: bool,
    collidable: bool,
    physics: PhysicsScaleLimits,
) {
    if !actor_clamps_scale(part, is_root, root_flags, attachment, collidable) {
        return;
    }
    let physical = root_flags & PHYSICS != 0;
    let (min, max) = if physical {
        (physics.phys_min, physics.phys_max)
    } else {
        (physics.nonphys_min, physics.nonphys_max)
    };
    clamp_scale(&mut part.shape.scale, min, max);
}

/// `SceneObjectPart.ApplyPhysics` then `AddPrimShape` for one part, with
/// what `CookPrimShape` builds (`JoltScene.cs` 1217–1290). A part that gets
/// no actor has no body. An uncut box, sphere or cylinder is the analytic
/// fast path. Any other part made from its own profile and path goes to the
/// mesher. A mesh or sculpt part is its bounding box: its shape is its
/// asset's, which the region scene does not hold.
fn scene_prim(
    part: &ObjectPart,
    root: &ObjectPart,
    collidable: bool,
    buoyancy: f32,
) -> Option<ferroan_physics::ScenePrim> {
    let is_root = part.local_id == root.local_id;
    // `IsAttachmentCheckFull`, as admission reads it.
    let attachment = root.shape.pcode == 9 && root.shape.state != 0;
    if !actor_clamps_scale(part, is_root, root.flags, attachment, collidable) {
        return None;
    }
    let shape = &part.shape;
    let size = shape.scale;
    let cuts = ferroan_physics::PrimCuts {
        profile_begin: shape.profile_begin,
        profile_end: shape.profile_end,
        profile_hollow: shape.profile_hollow,
        path_twist: shape.path_twist,
        path_twist_begin: shape.path_twist_begin,
        path_begin: shape.path_begin,
        path_end: shape.path_end,
        path_taper_x: shape.path_taper_x,
        path_taper_y: shape.path_taper_y,
        path_scale_x: shape.path_scale_x,
        path_scale_y: shape.path_scale_y,
        path_shear_x: shape.path_shear_x,
        path_shear_y: shape.path_shear_y,
    };
    let cooked = if crate::xml::extra_sculpt(&shape.extra_params).is_some() {
        ferroan_physics::ScenePrimShape::Bounds {
            half: size.map(|side| side * 0.5),
        }
    } else if let Some(analytic) =
        // `ProfileShape` is the low nibble of `ProfileCurve`.
        ferroan_physics::analytic_shape(
            shape.profile_curve & 0x0F,
            shape.path_curve,
            cuts,
            size,
        )
    {
        ferroan_physics::ScenePrimShape::Analytic(analytic)
    } else {
        ferroan_physics::ScenePrimShape::Profile(ferroan_physics::ProfilePrim {
            profile_begin: shape.profile_begin,
            profile_end: shape.profile_end,
            path_begin: shape.path_begin,
            path_end: shape.path_end,
            profile_curve: shape.profile_curve,
            path_curve: shape.path_curve,
            profile_hollow: shape.profile_hollow,
            path_scale_x: shape.path_scale_x,
            path_scale_y: shape.path_scale_y,
            path_shear_x: shape.path_shear_x,
            path_shear_y: shape.path_shear_y,
            path_twist: shape.path_twist,
            path_twist_begin: shape.path_twist_begin,
            path_taper_x: shape.path_taper_x,
            path_taper_y: shape.path_taper_y,
            path_skew: shape.path_skew,
            path_radius_offset: shape.path_radius_offset,
            path_revolutions: shape.path_revolutions,
            size,
        })
    };
    let pose = pose_of(part, root);
    let physical = root.flags & PHYSICS != 0;
    Some(ferroan_physics::ScenePrim {
        local: part.local_id,
        shape: cooked,
        position: pose.position,
        rotation: pose.rotation,
        // `AddToPhysics` sets `SetVolumeDetect(1)`. The column and the
        // JointLP2P bit are the same flag after a load.
        sensor: part.volume_detect || part.flags & VOLUME_DETECT != 0,
        // The group's flags are the root's.
        phantom: root.flags & PHANTOM != 0,
        physical,
        convex: part.physics_shape_type == PHYS_SHAPE_CONVEX,
        // `PRIM_PHYSICS_SHAPE_NONE`: the part counts nothing toward the
        // object's complexity (`JoltPrim.ComplexityCount`, `JoltPrim.cs`
        // 269–277). What a NONE part's body is stays with the shape-type
        // row (P3.51).
        shape_none: part.physics_shape_type == PHYS_SHAPE_NONE,
        // Every part of a physical group is a dynamic body: a lone part its
        // own, a linkset's parts welded into their root's compound. The
        // region scene steps it, so a camera ray meets it where it has
        // fallen. `Buoyancy` is not a region store column: the OAR reader
        // skips the element, and a restored part's actor starts at 0. What
        // Q466a adds is the runtime overlay — the root's `m_buoyancy` a
        // `llSetBuoyancy` stored — which every member's actor takes at
        // placement, as the pin's actor creation reads the root's `Buoyancy`
        // getter for each part (`SceneObjectPart.cs` 5076, the getter's root
        // routing at 1730-1737).
        dynamics: physical.then_some(ferroan_physics::PrimDynamics {
            density: part.density,
            gravity_modifier: part.gravity_modifier,
            buoyancy,
        }),
        link_root: root.local_id,
        // `pa.Friction = Friction; pa.Restitution = Restitution`
        // (`SceneObjectPart.cs` 5074–5075).
        friction: part.friction,
        restitution: part.restitution,
        // `AddToPhysics` hands the byte to the root part only
        // (`SceneObjectPart.cs` 5078–5082), and `SetAxisRotation` writes the
        // root's part only (`SceneObjectGroup.cs` 6147–6183), so a child
        // never carries locks of its own: the stored byte is the root's
        // (`ObjectPart.rotation_axis_locks`, the `RotationAxisLocks` column),
        // and the scene masks it as `LockAngularMotion` masks it.
        rotation_axis_locks: if part.local_id == root.local_id {
            part.rotation_axis_locks
        } else {
            0
        },
        // `hassound`, the half of `UpdatePhysicsSubscribedEvents`' subscribe
        // rule Ferroan can carry (`SceneObjectPart.cs` 5423, Pin9):
        // `!VolumeDetectActive && CollisionSoundType >= 0 && (m_flags &
        // PrimFlags.Physics) != 0`. `VolumeDetectActive` is
        // [`crate::prim_flags::volume_on`], which the `sensor` field above
        // already ORs, and `m_flags` is this part's own flags column, which
        // `update_prim_flags` writes on every part of the group. The other
        // half, `CombinedEvents != 0`, needs a per-group aggregated event
        // mask this region does not hold; Q842b (P4.20d2) owns it.
        wants_contact_events: part.collision_sound_type >= 0
            && part.flags & crate::prim_flags::PHYSICS != 0
            && !crate::prim_flags::volume_on(part),
    })
}

/// Held across a rez, a removal or an edit, which may change the physical
/// part count. Dropping it on any return clears the cached count, after the
/// change, so a count taken meanwhile is not kept.
struct PhysicalRecount<'a>(&'a Mutex<Option<u64>>);

impl Drop for PhysicalRecount<'_> {
    fn drop(&mut self) {
        *self.0.lock().unwrap_or_else(|poison| poison.into_inner()) = None;
    }
}

/// `ApplyPhysics` with the root's flags, then `AddToPhysics` counting a
/// physical actor: `actor_clamps_scale` is the actor test.
fn gets_physical_actor(
    part: &ObjectPart,
    is_root: bool,
    root: &ObjectPart,
    collidable: bool,
) -> bool {
    let attachment = root.shape.pcode == 9 && root.shape.state != 0;
    root.flags & PHYSICS != 0
        && actor_clamps_scale(part, is_root, root.flags, attachment, collidable)
}

/// A part's physics actor as `UpdatePrimFlags` sees it: none, nonphysical,
/// or physical with the actor's own phantom state (`PhysicsActor.Phantom`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Actor {
    None,
    Nonphysical,
    Physical { phantom: bool },
}

/// Parts whose actor no longer follows their flags after a flag edit. A part
/// is in at most one set, so the region object cap bounds them all.
#[derive(Default)]
struct ActorOverrides {
    /// The flags ask for physics; the actor stayed nonphysical because
    /// `physical_prim` is off. Not counted.
    held: HashSet<u32>,
    /// The flags give an actor; a cleared physics flag removed it. Not
    /// counted, and the next edit that keeps an actor makes a new one.
    removed: HashSet<u32>,
    /// A physical actor whose phantom state is not the flag's, because
    /// `DoPhysicsPropertyUpdate` returned before copying it.
    phantom: HashMap<u32, bool>,
}

impl ActorOverrides {
    fn forget(&mut self, id: u32) {
        self.held.remove(&id);
        self.removed.remove(&id);
        self.phantom.remove(&id);
    }

    /// The actor before an edit of `part`, from the flags and what this
    /// tracked.
    fn actor(&self, part: &ObjectPart, has_actor: bool, root_flags: u32) -> Actor {
        let id = part.local_id;
        if !has_actor || self.removed.contains(&id) {
            Actor::None
        } else if root_flags & PHYSICS == 0 || self.held.contains(&id) {
            Actor::Nonphysical
        } else {
            let phantom = self
                .phantom
                .get(&id)
                .copied()
                .unwrap_or_else(|| actor_phantom(part, root_flags));
            Actor::Physical { phantom }
        }
    }

    /// Keeps where `actor` differs from what flags `root_flags` give `part`
    /// when it has an actor.
    fn record(&mut self, part: &ObjectPart, actor: Actor, root_flags: u32) {
        let id = part.local_id;
        self.forget(id);
        let physical = root_flags & PHYSICS != 0;
        match actor {
            Actor::None => {
                self.removed.insert(id);
            }
            Actor::Nonphysical if physical => {
                self.held.insert(id);
            }
            Actor::Physical { phantom } if phantom != actor_phantom(part, root_flags) => {
                self.phantom.insert(id, phantom);
            }
            _ => {}
        }
    }

    /// Parts with no physical actor whatever their flags say.
    fn uncounted(&self) -> impl Iterator<Item = u32> + '_ {
        self.held.iter().chain(self.removed.iter()).copied()
    }
}

/// `UpdatePrimFlags` returns before touching the actor when the physics,
/// temporary, phantom and volume-detect states are all unchanged
/// (`SceneObjectPart.cs` 4937–4941).
fn flag_edit_changes(before: &ObjectPart, after: &ObjectPart) -> bool {
    const WATCHED: u32 = PHYSICS | PHANTOM | TEMPORARY_ON_REZ;
    before.flags & WATCHED != after.flags & WATCHED || prim_volume(before) != prim_volume(after)
}

/// `VolumeDetectActive`: the column, or the JointLP2P bit after a load.
fn prim_volume(part: &ObjectPart) -> bool {
    part.volume_detect || part.flags & VOLUME_DETECT != 0
}

/// The phantom state the flags give `part`'s actor. `ApplyPhysics` makes a
/// volume detector's actor phantom even when the stored Phantom flag is clear
/// (`SceneObjectPart.cs` 2350–2360); an edit that sets volume detection also
/// sets the flag (4943–4959), so the flag alone is short only after a load.
fn actor_phantom(part: &ObjectPart, root_flags: u32) -> bool {
    root_flags & PHANTOM != 0 || prim_volume(part)
}

struct PreparedPart {
    group: usize,
    part: usize,
    flags: u32,
    physical_root: bool,
    update: Arc<Result<StoredPrimUpdate, PrimUpdateError>>,
    snapshot: Arc<ObjectPart>,
}

/// The queue flags of a part rezzed from inventory, as admission gives a
/// stored root: `ScheduleGroupForUpdate(FullUpdatewithAnimMatOvr)`
/// (`InventoryAccessModule.cs` 1117) sends the animations of an animated mesh
/// root and the material overrides only where the part has them.
pub(crate) fn rezzed_update_flags(part: &ObjectPart) -> u32 {
    let (mesh_flags, probe) = crate::xml::shape_update_entries(&part.shape.extra_params);
    let mut flags = if part.animations.is_some() && mesh_flags {
        FULL_UPDATE_WITH_ANIM
    } else {
        FULL_UPDATE
    };
    let overrides = part
        .shape
        .materials
        .as_ref()
        .and_then(|materials| materials.overrides.as_ref())
        .is_some_and(|entries| !entries.is_empty());
    if overrides && !probe {
        flags |= MATERIAL_OVR;
    }
    flags
}

/// One rezzed prim for the parcel tally. The sitting set and the attachment
/// registry are keyed by [`Self::root`] (Q656).
pub(crate) struct LiveCount {
    /// The root's local id: the key the sitting and attachment sets use.
    pub root: u32,
    /// The root's local id. The tally ignores it; the parcel selection (Q705)
    /// forces it onto a viewer.
    pub local_id: u32,
    pub position: [f32; 3],
    pub owner: Uuid,
    pub group: Uuid,
    /// Prims the record stands for: one for a solo, the member count for a
    /// runtime linkset counted at its root (Q71).
    pub parts: i32,
    pub temporary: bool,
    pub selected: bool,
}

/// The look-at a script has running on one root part (Q467): the pin's
/// `m_APIDTarget`, `m_APIDStrength`, `m_APIDDamp` and `m_APIDActive` on
/// `SceneObjectPart` (332-335 at Pin10), which `TryGetLookAt` (770-776) reads
/// and `RotLookAt` (3345-3358) and `StopLookAt` (3389-3393) write. The
/// defaults are the fields' own initializers: the identity target, zero
/// strength and damping, and the inactive flag.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct LookAtArm {
    pub target: [f32; 4],
    pub strength: f32,
    pub damping: f32,
    pub active: bool,
}

impl Default for LookAtArm {
    fn default() -> Self {
        Self {
            target: [0.0, 0.0, 0.0, 1.0],
            strength: 0.0,
            damping: 0.0,
            active: false,
        }
    }
}

/// One position target a script has registered on a root (Q466): the pin's
/// `scriptPosTarget` (`SceneObjectGroup.cs` 161-166 at Pin10), whose four
/// public fields are the target, the tolerance, the handle and the script.
/// `tolerance_sq` is the pin's stored `tolerance * tolerance` (6322), so a
/// negative tolerance arrives squared and a comparison against it is against
/// the square.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct PosTarget {
    pub handle: i32,
    pub target: [f32; 3],
    pub tolerance_sq: f32,
    /// The script's item id, the pin's `m_itemID` the registry is keyed by.
    /// `None` is never stored: every registration carries its script, and the
    /// field stays an `Option` only so a record read out of a test can be
    /// compared without unwrapping.
    pub script: Option<Uuid>,
}

/// One rotation target a script has registered on a root (Q466): the pin's
/// `scriptRotTarget` (`SceneObjectGroup.cs` 168-173 at Pin10). `tolerance` is
/// stored **raw in radians** (6270) — the position kind's is squared — and is
/// compared against an angle in radians (6448).
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct RotTarget {
    pub handle: i32,
    pub target: [f32; 4],
    pub tolerance: f32,
    pub script: Option<Uuid>,
}

/// The pin's `m_scriptMoveActive`/`m_scriptMoveTarget`/`m_scriptMoveTau`
/// group fields (Q466a), as `MoveToTarget` leaves them
/// (`SceneObjectGroup.cs` 3663-3696): a tau of 0 or less — NaN included,
/// `tau > 0` being false for it — runs nothing and leaves an earlier target
/// as it is, and a stop clears only the active flag (3698-3720, the clear at
/// 3709 — before the grabbed check and the actor write, so the clear runs
/// whatever the root holds). The pin writes the remember only for a group
/// whose root holds an actor (3680-3685); the handler's actor-presence
/// guard is Ferroan's own read of that.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(crate) struct MoveState {
    /// `m_scriptMoveActive`.
    pub active: bool,
    /// `m_scriptMoveTarget`.
    pub target: [f32; 3],
    /// `m_scriptMoveTau`.
    pub tau: f32,
}

/// The pin's hover group fields (Q466a), as `SetHoverHeight` leaves them
/// (`SceneObjectGroup.cs` 3866-3911): a nonzero height remembers all five
/// (3885-3892), a zero height only clears the active flag, and `llStopHover`
/// is the zero height (`SceneObjectPart.cs` 2778-2781). The type is the
/// pin's `PIDHoverType`: 0 `Ground`, 1 `GroundAndWater` —
/// `llSetHoverHeight`'s and `llGroundRepel`'s water flag picks it
/// (`LSLSystemAPI.cs` 2406-2413, 2420-2429).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(crate) struct HoverState {
    /// `m_scriptHoverActive`.
    pub active: bool,
    /// `m_scriptHoverHeight`.
    pub height: f32,
    /// `m_scriptHoverType`, the pin's `PIDHoverType` value.
    pub hover_type: u8,
    /// `m_scriptHoverTau`.
    pub tau: f32,
    /// `m_scriptHoverRepel`: `llGroundRepel`'s flag, false for every other
    /// hover call.
    pub repel: bool,
}

/// The constant force and torque `llSetForce` and `llSetTorque` left on one
/// group root (Q464, P4.G8.1): the pin's `SceneObjectPart.m_force` and
/// `m_torque` (`SceneObjectPart.cs` 404-405 at Pin10 `7dbaf74dd6`), which
/// `SetForce` (3809-3818) and `SetTorque` (3823-3832) store on the root and
/// `Force` (1760-1781) and `Torque` (1783-1804) read back, and which
/// `llGetForce` and `llGetTorque` answer (`LSLSystemAPI.cs` 2289-2293 and
/// 2142). Both vectors are in region axes: a local force arrives already turned
/// by the caller (`LSLSystemAPI.cs` 2279 and 2303), so what is stored is the
/// vector the read answers and not the script's argument.
///
/// Keyed by the **root's** local id, as `sale` and `linkset` are: the pin's two
/// writes root-forward before they store and its two reads root-forward too, so
/// a child prim's address answers and writes the root's pair and a child never
/// carries one of its own.
///
/// The pair does not survive an archive round trip in Ferroan, and the gap is
/// the archive row's and not this one's. The pin **does** persist both:
/// `SceneObjectSerializer.cs` 1759-1760 writes a `Force` and a `Torque` element
/// for every part, through the two property getters and so root-forward for a
/// child, and 501-502 with 1196-1203 read them back through the two property
/// setters, so a restore lands on `m_force` and pushes it to a live actor as
/// well (1779 and 1802). That route is the `Force` property and not
/// `SetScriptForce`, and the property clears the actor's local flag
/// (`JoltPrim.cs` 1898, 1848), so a restored vector reaches a new body without
/// the flag it was given under. Ferroan's writer emits the two elements as fixed
/// zeros (`crate::xml` 470-471) and its reader lists them among the elements the
/// object model does not keep (`crate::xml_read` 462-463), so neither half
/// carries a stored force today.
/// [docs/found/Q464.md](../../../docs/found/Q464.md) carries the survey and what
/// each half would owe.
///
/// An entry is present only while one of the two is not zero, and a write that
/// leaves both zero retires it. The pin stores the zero and answers it, and the
/// two agree on the answer while the map stays bounded by the roots a script has
/// a force running on rather than by every root it ever touched. It survives a
/// link and a delink, because the pin keeps `m_force` and `m_torque` on the part
/// itself (`SceneObjectPart.cs` 404-405) and `SceneObjectGroup.cs` never
/// assigns them: after a link the surviving root's vector is still there, and
/// after a delink the part's own vector is still there, an absorbed member's
/// orphaned under its own id until the day it delinks and surfaces again —
/// harmless, because local ids come from one region-wide allocator and are never
/// reused. It retires only where the part leaves the region: at the
/// `remove_group` sites, beside `look_at`, for the reason `look_at`'s own note
/// gives — a root that leaves and another that takes its id must not inherit the
/// first one's force.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(crate) struct ScriptForces {
    /// `m_force`, in region axes, in newtons.
    pub force: [f32; 3],
    /// `m_torque`, in region axes.
    pub torque: [f32; 3],
}

/// Why the frame's physics sync was asked for a root, which is the pin's
/// `applyDynamics` argument to `SceneObjectPart.AddToPhysics` (5039 at Pin10
/// `7dbaf74dd6`) and nothing else. The pair `pa.Force = Force; pa.Torque =
/// Torque;` at 5136–5148 is made inside that argument, so a mark that carries
/// one says which of the pin's two `AddToPhysics` routes placed the actor the
/// sync is now placing, and the two routes disagree about a root that had no
/// actor before: the pair is given on one and not on the other. The pin has
/// those two call sites of `AddToPhysics` and no third.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum PhysicsDirty {
    /// `UpdatePrimFlags`' missing-actor arm, `AddToPhysics(UsePhysics,
    /// SetPhantom, building, false)` (`SceneObjectPart.cs` 4990–4992), together
    /// with every edit, rez, link and removal route, none of which passes
    /// `applyDynamics`: a new actor is given neither stored vector and starts at
    /// the worker's zero pair while the part keeps both, so `llGetForce` goes on
    /// answering a body that never received them. The default, as it is the arm
    /// the pin's own flag update takes.
    #[default]
    Flags,
    /// `SceneObjectGroup.ApplyPhysics` (3150), which reaches
    /// `SceneObjectPart.ApplyPhysics` (2335) and passes `isPhysical` for
    /// `applyDynamics` (2360), so a physical root's new actor is given the part's
    /// pair at 5143–5146 whether or not it had one before. Its one live caller in
    /// the pin tree is the ground detach's `so.ApplyPhysics()`
    /// (`AttachmentsModule.cs` 882), which runs after `AttachToAgent` removed an
    /// actor from every part at 1138–1142; `SceneObjectGroup.DetachToGround`
    /// (2816–2842) calls it too and has no caller of its own.
    ///
    /// The part-level method 2360 sits in has one family of callers this row does
    /// not carry: the duplicate copy at `SceneObjectGroup.cs` 3464 reaches it
    /// under `building` true for a `userExposed` dupe, whose `MemberwiseClone`
    /// (2384) carries `m_force` and `m_torque`, so a duplicated physical part's
    /// new actor is given the copied pair. Ferroan has no copy or duplicate route
    /// today, so no mark here carries that reason; the row that adds one owes it
    /// this variant and a witness.
    ApplyPhysics,
}

/// Records `reason` for `root` in the sync's dirty map. A root marked twice in
/// one batch keeps [`PhysicsDirty::ApplyPhysics`], which is the merge
/// [`RuntimeObjects::physics_dirty`]'s note gives and the reason this is one
/// function and not ten `insert` calls: the pin's `ApplyPhysics` pushes the pair
/// onto the actor that exists then, and every later route that keeps that actor
/// keeps the pair with it, while a later route that destroys the actor leaves the
/// root with no prims and the sync places nothing.
fn mark_physics_dirty(dirty: &mut BTreeMap<u32, PhysicsDirty>, root: u32, reason: PhysicsDirty) {
    if !matches!(dirty.get(&root), Some(PhysicsDirty::ApplyPhysics)) {
        dirty.insert(root, reason);
    }
}

/// One forward a Q464 (P4.G8.1) force handler decided to send to the worker,
/// recorded test-build only in [`StoredScene::script_force_forwards`]. The
/// worker keeps its own copy of a constant force and torque
/// ([`ferroan_physics::Physics::set_scene_prim_script_force`]) and an impulse
/// is consumed by the next step and stored nowhere at all, so on a frame with no
/// worker — every unit-test frame, and the direct-call path — this record is the
/// only observation that the handler ran the forward, in the shape the Q533
/// float-on-water record and the Q472 vehicle record give theirs
/// (`frame/scene_state.rs`'s `float_on_water_forwarded` and `vehicle_forwarded`).
///
/// It is the handler's *decision*, made whether or not a worker is present: the
/// pin's `PhysActor` is a field of the part and always there once the group is
/// physical, while Ferroan's worker is a handle the frame may not hold, and the
/// two answers differ only on the path that has no worker to differ with.
#[cfg(test)]
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum ForceForward {
    /// `Physics::set_scene_prim_script_force`, from `llSetForce` or
    /// `llSetForceAndTorque`.
    Force {
        root: u32,
        force: [f32; 3],
        local: bool,
    },
    /// `Physics::set_scene_prim_script_torque`, from `llSetTorque` or
    /// `llSetForceAndTorque`.
    Torque {
        root: u32,
        torque: [f32; 3],
        local: bool,
    },
    /// `Physics::add_scene_prim_force`, from `llApplyImpulse`. Its `push` is
    /// the pin's own `false` at `SceneObjectGroup.applyImpulse` 3639, which is
    /// why the variant carries no flag: the group method takes the impulse and
    /// nothing else, so there is no argument for a local flag to reach.
    Impulse { root: u32, force: [f32; 3] },
    /// `Physics::add_scene_prim_angular_force`, from
    /// `llApplyRotationalImpulse`, with the pin's own `false` at
    /// `SceneObjectGroup.ApplyAngularImpulse` 3652.
    AngularImpulse { root: u32, torque: [f32; 3] },
}

/// What one Q464 (P4.G8.1) seam call **answered**, recorded test-build only in
/// [`StoredScene::script_force_seams`]. [`ForceForward`] is the handler's
/// *decision* and is pushed before the call that decision is about, so on its own
/// it witnesses the intent and not the delivery: a handler that stopped calling
/// [`ferroan_physics::Physics::set_scene_prim_script_force`] and its three
/// siblings would leave every forward in place, every stored pair written and the
/// write log the recording is compared against unchanged. This record is pushed
/// from the four call sites after the seam returned, so a replay comparing the
/// two witnesses that a worker was reached and what it said.
///
/// The two setters answer `Result<bool>` and the two impulse seams answer
/// `Result<()>`, so the variants name what an answer means and not which seam
/// gave it. An impulse's `Ok(())` is the whole success it can carry, and its
/// refusals arrive as `Err`: `NativeError::Bounds` for a vector that is not
/// finite and `NativeError::Body` for a root the worker does not hold as
/// dynamic. A setter refuses on `Ok(false)` and counts it on `physics.prim-finite`.
#[cfg(test)]
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum ForceSeam {
    /// The seam answered its success: `Ok(true)` from a setter, whose worker took
    /// the pair, and `Ok(())` from an impulse seam.
    Took,
    /// A setter seam answered `Ok(false)`: the worker's own finite guard refused
    /// the vector, or the root was not in the worker. An impulse seam cannot
    /// answer this — it carries no bool — so a refused impulse is `Stopped`.
    Refused,
    /// A seam answered `Err`: the worker stopped, or an impulse's own guard
    /// refused the vector. The handler logs the reason. The pin's guard drops a
    /// non-finite impulse silently and counts nothing, which is the divergence
    /// `scene_forces.rs`'s angular-impulse note records.
    Stopped,
}

/// A prim rezzed after startup. The admitted groups stay the startup set.
struct RuntimePrim {
    part: ObjectPart,
    update: Arc<Result<StoredPrimUpdate, PrimUpdateError>>,
    flags: u32,
    selected: bool,
}

/// `LLScriptEngine.PrimOmegaSet` (`LSLSystemAPI.cs` 11229 at Pin10
/// 7dbaf74dd6): the axis, spin rate and gain `PrimTargetOmega` last set on one
/// prim, and the angular velocity that write gave it. Q504's `PRIM_OMEGA` rule
/// and Q467's `llTargetOmega` are its two writers, and `PrimOmega` (11244-11259)
/// its one reader; the record's `Omega` is what tells a write the prim still
/// spins from one the physics engine, a drag or a region restart has since
/// changed.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct OmegaSet {
    /// The axis the write named, **not normalised** — the pin's own doc at
    /// 11211-11217 says so, quoting SL's "Use llVecNorm on axis so that
    /// spinrate actually represents the rate of rotation".
    pub axis: [f32; 3],
    /// The spin rate the write named, also unnormalised.
    pub spinrate: f32,
    /// The gain the write named.
    pub gain: f32,
    /// `part.AngularVelocity` as `UpdateAngularVelocity` left it, which is the
    /// non-physical branch's omega past the setter's NaN and infinity guard
    /// (`SceneObjectPart.cs` 1110-1113).
    pub omega: [f32; 3],
}

/// `Vector3.operator/` (`OpenMetaverse.Types.cs`), component-wise, for the two
/// divisions `PrimOmega` runs (`LSLSystemAPI.cs` 11250 and 11256 at Pin10
/// 7dbaf74dd6): a zero-length vector reads as the zero vector rather than
/// three NaNs, which is the guard both call sites carry. The reciprocal is not
/// taken first — the pin divides, and `1.0 / length` then a multiply is a
/// different rounding.
fn divide_axis(axis: [f32; 3], length: f32) -> [f32; 3] {
    if length > 0.0 {
        [axis[0] / length, axis[1] / length, axis[2] / length]
    } else {
        [0.0, 0.0, 0.0]
    }
}

#[derive(Default)]
struct RuntimeObjects {
    parts: HashMap<u32, RuntimePrim>,
    /// A part of a runtime linkset and the local id of that linkset's root
    /// (`SceneObjectPart.ParentID` after `LinkToGroup`). The live state of a
    /// member stays in `parts` even when the part was admitted with the region,
    /// so every reader resolves a member here before the admitted structure.
    link_of: HashMap<u32, u32>,
    /// A runtime linkset root and its member local ids in link order, root
    /// first. Solo runtime prims and delinked parts have no entry. Every
    /// member, the root included, maps to the root in `link_of`.
    link_order: HashMap<u32, Vec<u32>>,
    /// A runtime linkset root's group inventory metadata (`FromItemID`,
    /// rez parameters). The C# group object carries these through a merge and
    /// a new group around a delinked part starts without them, so a commit
    /// supplies them and a solo drops them (Q71).
    link_meta: HashMap<u32, (Uuid, Option<String>)>,
    /// `FromItemID` a ground detach zeroed on an admitted root
    /// (`AttachmentsModule.cs` 866), keyed by the root's local id. An admitted
    /// group's metadata is its immutable startup row and carries no
    /// group-level field to write, so the pin's clear lands as an overlay of
    /// its own — the shape `StoredScene::set_sale`'s `sale` and `text` already
    /// give a write onto an admitted part. The two readers of the admitted
    /// row, `StoredScene::group_meta` and `StoredScene::snapshot_group`,
    /// consult it, so the frame's read, the viewer replies, a crossing, a take,
    /// a buy copy and the backup all carry the cleared id and no store puts
    /// the deleted inventory row back. No commit site retires it: a link commit
    /// or a solo carries the pair forward in the metadata its caller reads from
    /// `group_meta`. `remove_group` does, on the arm that drops a runtime group
    /// and on the arm that drops an admitted one, because local ids come from
    /// one region-wide allocator and are never reused, so an entry that
    /// outlived its root could only mark the next group handed that id. (Q571d)
    from_item_zeroed: HashSet<u32>,
    /// `FromItemID` an attach's inventory copy set on an admitted root
    /// (`AttachmentsModule.cs` 1205), keyed by the root's local id. The pin
    /// writes the field on the group object whatever kind of group it holds, so
    /// a fresh scripted attach has to read its own item back on the next call —
    /// which is what the two ground-drop doors test at 844–846 before they will
    /// lift one — and an admitted group's row is immutable, so the set lands as
    /// [`Self::from_item_zeroed`]'s overlay in the other direction. The two are
    /// mutually exclusive by construction: each writer retires the other's entry
    /// on the same root, so a reader takes whichever overlay is there and the row
    /// behind it, and a set after a clear reads the set and a clear after a set
    /// reads the clear. Retired where `from_item_zeroed` is retired, for the same
    /// reason: local ids come from one region-wide allocator. (Q512)
    from_item_named: HashMap<u32, Uuid>,
    /// Selection for admitted parts. Their groups stay immutable.
    selected: HashSet<u32>,
    /// Name and description written onto an admitted part.
    text: HashMap<u32, (Option<String>, Option<String>)>,
    /// Sale type and price written onto an admitted root
    /// (`BuySellModule.ObjectSaleInfo`). Keyed by the root's local id: the
    /// pin re-reads `RootPart` before the write, so a child's address lands
    /// on the root.
    sale: HashMap<u32, (u8, i32)>,
    /// The pin's `Animations`/`AnimationsNames` pair on a part after a
    /// script touched it (Q477): the slot-structured set the materialized
    /// `ObjectPart.animations` list is projected from. Keyed by the part's
    /// local id — the pair lives on the part, as `m_host`'s does — and
    /// retired with it at every site that drops a part's runtime state,
    /// because local ids come from one region-wide allocator.
    anims: HashMap<u32, AnimationSet>,
    /// `SoundRadius` written onto an admitted part by `SoundModule.TriggerSound`
    /// when the part held 0 (`SoundModule.cs` 192–196). No column carries it,
    /// so a restored part is 0 again, and XML2 and the compressed sound block
    /// read what a trigger left here. `PlayAttachedSound` 128–129 and
    /// `PreloadSound` 281–285 write the same field the same way (Q613).
    sound_radius: HashMap<u32, f64>,
    /// `SoundFlags` written onto an admitted part by
    /// `SoundModule.PlayAttachedSound` 130 — `part.SoundFlags = 0;`, the one
    /// plain field write of the four sound methods that clears rather than
    /// sets (`StopSound` 269's write rides the scheduled path, which rebuilds
    /// the block). No column carries it, as `sound_radius` carries none, and
    /// it retires with the part's runtime state at every site that drops one
    /// (Q613).
    sound_flags: HashMap<u32, u8>,
    /// `SoundQueueing` written onto an admitted part by
    /// `SoundModule.SetSoundQueueing` 458–459, the pin's only writer of the
    /// flag the object XML carries. No column carries it, so a restored part
    /// answers what its archive held until a script row calls it, and
    /// `LoopSound`'s and `PlayAttachedSound`'s queue bit read what sits here
    /// (Q613).
    sound_queueing: HashMap<u32, bool>,
    /// The look-at a script has running on a root (Q467): the pin's APID
    /// fields, which only the root is ever armed — a child's `RotLookAt`
    /// delegates through the group (3339-3343), and a child's own fields
    /// answer the defaults. No column carries it and no update block does: a
    /// transient controller state, as `sound_radius` carries the triggered
    /// sound radius. It retires with the part's runtime state at every site
    /// that drops one — `commit_link`, `commit_solo` and the three paths
    /// through `remove_group` — because local ids come from one region-wide
    /// allocator: a root that leaves and another that takes its id must not
    /// inherit the first one's active flag, target, strength and damping, and
    /// the map would otherwise grow by one entry per armed-then-removed root
    /// with no bound of its own.
    look_at: HashMap<u32, LookAtArm>,
    /// The constant force and torque `llSetForce` and `llSetTorque` left on a
    /// root (Q464): the pin's `SceneObjectPart.m_force` and `m_torque`, keyed by
    /// the root's local id. It retires at the write that takes both vectors to
    /// zero and at the three `remove_group` sites, where its `remove` sits beside
    /// the `look_at` and `targets` removes, and at those alone: a link and a
    /// delink keep it where `look_at` above retires, the way the pin keeps the
    /// two vectors on the part itself. No column carries it, so it is absent for
    /// every root the region admitted and for every restored one
    /// ([`ScriptForces`]).
    script_forces: HashMap<u32, ScriptForces>,
    /// The waypoint targets a script has registered on a root (Q466): the
    /// pin's `m_targets`, `m_rotTargets` and `m_targetsByScript` on
    /// `SceneObjectGroup` (562-564 at Pin10), which live on the group and not
    /// on the part — a child prim's script puts its target on the whole
    /// linkset, keyed by the script's item id, and the check reads the root's
    /// pose (`SceneObjectGroup.cs` 6396 and 6438). Keyed by the root's local
    /// id, as `look_at` is. No column carries it and no update block does: a
    /// transient controller state, and nothing persists it across a save, a
    /// copy or a restart, which is the pin's own answer — no serializer, OAR
    /// writer or database column touches the three fields
    /// ([docs/found/Q466.md]). It retires with the root's runtime state at
    /// every site that drops one — `commit_link`, `commit_solo` and the three
    /// paths through `remove_group` — beside `look_at`, for the same reason:
    /// local ids come from one region-wide allocator, so a root that leaves
    /// and another that takes its id must not inherit the first one's
    /// waypoints, and the map would otherwise grow by one entry per
    /// armed-then-removed root.
    targets: HashMap<u32, crate::targets::TargetRegistries>,
    /// The pin's `m_scriptMoveActive`/`m_scriptMoveTarget`/`m_scriptMoveTau`
    /// group fields (Q466a), by root local id: what `llMoveToTarget` asked of
    /// the group and what `llStopMoveToTarget` cleared. Absent means the
    /// fields hold their defaults (inactive, zero). The actor half of the
    /// request rides the physics worker's own record
    /// ([`ferroan_physics::Physics::set_scene_prim_move`]); these are the
    /// group's. It retires with the root's runtime state at every site that
    /// drops one, beside `targets`, for the same reason.
    move_state: HashMap<u32, MoveState>,
    /// The pin's `m_scriptHoverActive`/`m_scriptHoverHeight`/
    /// `m_scriptHoverType`/`m_scriptHoverTau`/`m_scriptHoverRepel` group
    /// fields (Q466a), by root local id: what `llSetHoverHeight`,
    /// `llGroundRepel` and `llStopHover` asked of the group. Absent means
    /// the fields hold their defaults (inactive, zero), and the entry
    /// retires as [`Self::move_state`]'s does.
    hover_state: HashMap<u32, HoverState>,
    /// The pin's `SceneObjectGroup.lastTouchTime` (Q859): the millisecond
    /// instant a grab last blocked the group's drag, keyed by the root's local
    /// id. `ObjectGrabHandler` (`SceneObjectGroup.cs` 2970–2987) stamps it when
    /// the part the hand landed on, or the root, holds an `anytouch` script
    /// event, and `GrabMovement`'s non-physical branch (4923–4936) reads it as
    /// the 250 ms window and clears it to 0 when a drag is admitted. Absent
    /// means the field holds its own initialiser 0 (4850), which the window
    /// reads as "a long time ago" once the region has run for 250 ms and as
    /// "just now" for the first 250 ms of one — the pin's own arithmetic on a
    /// boot clock, reproduced. No column carries it, so a restored group reads
    /// 0 again. It retires with the root's runtime state as the three above
    /// do, for the reason `look_at` above names.
    last_touch: HashMap<u32, i64>,
    /// The pin's root part `m_buoyancy` (Q466a), by root local id: the value
    /// `llSetBuoyancy` stored on the root whatever prim the script ran on
    /// (`SceneObjectPart.cs` 1730-1758's setter, which every part writes the
    /// root's field through). No column carries it — the region store and
    /// the OAR reader skip the element, as the placement's own note reads —
    /// so a restored root reads 0 again. The placement's `PrimDynamics`
    /// takes the value from here, and the actor's own copy (legacy-clamped,
    /// gravity-factored and woken) rides the physics worker
    /// ([`ferroan_physics::Physics::set_scene_prim_buoyancy`]). It retires
    /// with the root's runtime state as the two above do; nothing persists
    /// the overlay, so a value does not come back across a link and a
    /// delink, the pin's part-object artifact having no counterpart here.
    buoyancy: HashMap<u32, f32>,
    /// A part's collision-sound runtime state (Q611): `m_lastColliders`,
    /// `m_lastLandCollide` and `LastColSoundSentTime`
    /// (`SceneObjectPart.cs` 363-364, 428), which no column carries and the
    /// pin keeps on the part object. Keyed by the part's local id — the state
    /// rides the part that took the delivery, a welded linkset's child
    /// included — and retired with its owner at every `remove_group` branch,
    /// beside `sound_radius`: local ids come from one region-wide allocator
    /// and are never reused, so an entry that outlived its part could only
    /// ever be stale. A part with no entry holds the default, which is the
    /// pin's fresh state except for the constructor stamps
    /// ([`crate::collision_sounds::PartSoundState`], Q611).
    collision_parts: HashMap<u32, PartSoundState>,
    /// `SceneObjectGroup.m_lastCollisionSoundMS` (2172), the group's
    /// collision-sound throttle stamp in milliseconds, by the group root's
    /// local id, read and written by `CollisionSoundThrottled`
    /// (6948-6971). `None` is never stamped, which passes; the pin's
    /// constructor grace (`SceneObjectGroup.cs` 2240-2243, 2251) has no
    /// Ferroan chokepoint and is recorded as a divergence in
    /// [docs/found/Q611.md](../../../docs/found/Q611.md). Retired at every
    /// `remove_group` branch beside `collision_parts`.
    collision_groups: HashMap<u32, f64>,
    /// The linkset data store a group's scripts have written (Q440): the
    /// pin's `SceneObjectPart.LinksetData`, which
    /// `SceneObjectGroup.LinksetData` (556-559 at Pin10) re-reads off the
    /// root part and every `llLinksetData*` call addresses through
    /// `ParentGroup`. Keyed by the root's local id, as `sale` is — a child's
    /// address lands on the root. Absent means the pin's null store: the LLS
    /// bodies answer their null figures, and a non-empty write creates the
    /// store the way `??= new LinksetData()` (17175) does. The parsed
    /// payload `ObjectPart.linkset` is a different figure — the store the
    /// object XML read carried and the link plan's collection merged
    /// (`payloads::merge_linkset_data`, `link.rs` 452) — and the two are
    /// bridged at the column since Q668 (P5.50a): [`Self::admit`] reads a
    /// stored cell into this overlay and [`Self::stamp_linkset_column`] routes
    /// it back into the `prims.linksetdata` cell as the backup prepares the
    /// group, the two ends the pin reads and writes the column at, so an
    /// emptied store writes no cell and a child keeps the text the load read
    /// ([Q668's note](../../../docs/found/Q668.md)). The entry retires with its owner at
    /// `commit_link`, where the pin's `LinkPartsToGroup` 4335-4350 merge
    /// runs on it, and at every site that drops a group's runtime state.
    /// `commit_solo` keeps it: the pin's delink path touches no store —
    /// `LinkPartsToGroup` is its only site — so a part carries its own
    /// store across a delink untouched.
    linkset: HashMap<u32, LinksetStore>,
    /// `timeLastChanged` for a root. Absent means the group has not been edited.
    changed: HashMap<u32, i64>,
    /// `RootPart.Rezzed` in `DateTime` ticks (Q707): stamped when the region
    /// admits a part this session ([`Self::insert_runtime`], the pin's part
    /// constructor at `SceneObjectPart.cs` 461, which every new part chains to),
    /// when a duplicate stamps its copy's root (`SceneGraph.cs` 2202, via
    /// [`Self::stamp_rezzed`]) and after a non-root shape edit
    /// (`SceneObjectPart.cs` 5237). Absent means the group arrived with the
    /// region: a restored part's `Rezzed` is its restore time (the same
    /// constructor), which the frame answers with its start — the autoreturn
    /// sweep reads the pair. A delinked solo carries the old root's value the
    /// way the pin's `DelinkFromGroup` hands it over (`SceneObjectGroup.cs`
    /// 4632, via [`Self::carry_rezzed`]); a stored group's root carries no
    /// session stamp, so its delinked solo falls back to the start like a
    /// restored group (docs/found/Q71.md).
    rezzed: HashMap<u32, i64>,
    /// `SceneObjectPart.Expires` in `DateTime` ticks (Q849): the deadline
    /// `Scene.CleanTempObjects` compares against `DateTime.UtcNow` before it
    /// deletes a temporary group (`Scene.cs` 6012, 6024 at Pin10), and the one
    /// `SceneObjectPart.ResetExpire` writes a minute ahead of the moment the
    /// `TemporaryOnRez` bit turned on (`SceneObjectPart.cs` 2153-2156, the
    /// `new TimeSpan(600000000)` that `persist.rs`'s `TICKS_PER_MINUTE` carries
    /// the same figure as). Keyed by the part that carries the deadline, the
    /// way the pin's `m_expires` is a field of every part: `UpdatePrimFlags`
    /// stamps a whole linkset (`SceneObjectGroup.cs` 5443-5455) while the sweep
    /// reads only its root's, so a child's entry is the pin's own dead data kept
    /// for the one thing it decides — a delinked part carries its deadline across
    /// the split untouched, as the pin's reused part object does, and the frame's
    /// sweep reads the new root's.
    ///
    /// Written where the bit turns on and nowhere else: [`Self::insert_runtime`]
    /// and [`Self::commit_link`]/[`Self::commit_solo`] for a part that arrives
    /// with it, [`Self::apply_flag_edit`] on a 0→1 transition of a part's bit
    /// (`frame/scene_attachments.rs`'s crossing restore sets the bit before it
    /// commits, so it arrives here), and an edit that leaves the bit on does not
    /// extend it, as `AddFlag`'s clear-bit guard does (2158-2170). Retired with
    /// its owner at [`Self::remove_group`] and at the sweep, which drops an entry
    /// whose bit has come off — the pin's `RemFlag` leaves the stale value behind
    /// (3207-3210) and its sweep's flag gate is what makes that harmless.
    ///
    /// The table is the sweep's whole candidate set, so its cost per pass is the
    /// parts of the region's temporary groups and not the region's object count.
    /// A part carrying the bit with no entry is not swept: the pin's `m_expires`
    /// has no initialiser (`SceneObjectPart.cs` 562), so such a part reads
    /// `DateTime.MinValue` and its first sweep deletes it. Ferroan reaches that
    /// state only through a stored row or an archive it did not write, since a
    /// temporary group is never stored (`persist.rs`'s backup guard, the pin's
    /// `SimulationDataService.StoreObject` 73-79) and the OAR writer drops one
    /// (`oar/save_bodies.rs`, the pin's `ArchiveWriteRequest.cs` 238).
    temp_expiry: HashMap<u32, i64>,
    /// An admitted part after a move, rotation or scale. The startup snapshot stays.
    posed: HashMap<u32, PosedPart>,
    /// Roots `HasGroupChanged` has marked since the last queued backup.
    dirty: HashSet<u32>,
    /// `timeFirstChanged` and the window captured when the root became dirty.
    windows: HashMap<u32, (i64, i64, i64)>,
    /// Root uuids `DeleteFromStorage` still has to remove.
    pending_delete: Vec<Uuid>,
    /// Roots whose physics bodies the frame has not yet brought up to date, and
    /// the reason each was marked ([`PhysicsDirty`]), which is the pin's
    /// `applyDynamics` and so decides whether a new actor is given the stored
    /// pair. At most one entry per live or removed root. A root marked twice in
    /// one batch keeps [`PhysicsDirty::ApplyPhysics`], for the reason
    /// [`mark_physics_dirty`] gives.
    physics_dirty: BTreeMap<u32, PhysicsDirty>,
    /// An admitted part's keyframed motion, written by its own script
    /// (Q470's `llSetKeyframedMotion`). The admitted group stays immutable, so
    /// a script's motion rides here and [`StoredScene::part_keyframe`] reads it
    /// over the stored blob; a runtime part carries its motion on its own live
    /// part and has no entry. Retired with its owner, beside `text` and `sale`.
    keyframe: HashMap<u32, Option<KeyframeMotion>>,
    /// `SceneObjectGroup.Damage` written onto an admitted root by `llSetDamage`
    /// (Q474, P4.G8.11). The admitted group stays immutable, so the value a
    /// script sets rides here and [`StoredScene::part_damage`] reads it over the
    /// stored snapshot, whose `m_damage` is the `-1.0` the field initializer
    /// leaves (`SceneObjectPart.cs` 359 at Pin10); a runtime part carries its
    /// damage on its own live part and has no entry. No column and no XML
    /// element carries it, so a restored part reads `-1.0` again. Keyed by the
    /// root's local id, because the pin writes the root and reads it back
    /// through the root (`SceneObjectGroup.cs` 2069-2074). Retired with its
    /// owner, beside `keyframe` and `sound_radius`, because local ids come from
    /// one region-wide allocator.
    damage: HashMap<u32, f32>,
    /// The spin `PrimTargetOmega` last set on a prim (Q504's `PRIM_OMEGA` and
    /// Q467's `llTargetOmega`), as the pin's `s_primOmegas` holds it
    /// (`LSLSystemAPI.cs` 11235). The pin's table is a
    /// `ConditionalWeakTable<SceneObjectPart, PrimOmegaSet>`, so it is keyed by
    /// the **prim** and not by the root — a child carries its own entry — and it
    /// saves nothing: "Not saved… the scene keeps only the angular velocity".
    /// Ferroan keeps only the angular velocity too, on the part, and this
    /// overlay is the unsaved half; an absent entry is the pin's absent one,
    /// and [`Self::part_omega`] answers `None` for it. Keyed by the addressed
    /// part's local id, retired with its owner beside `damage`, because local
    /// ids come from one region-wide allocator and a reused id would otherwise
    /// read a spin the new prim never took.
    omega: HashMap<u32, OmegaSet>,
    /// A part's vehicle parameter store, written by its own script (Q472): the
    /// pin's `SceneObjectPart.m_vehicleParams`, an `SOPVehicle` that exists
    /// only once `SetVehicleType` runs a type other than `TYPE_NONE`
    /// (`SceneObjectPart.cs` 3874-3897) and is `null` — `None` here — before
    /// that and after a `TYPE_NONE`. Keyed by the part's local id: the pin
    /// holds it on the group's root and every script call addresses
    /// `RootPart`, so the writers key it by the root. Retired with the part at
    /// every site that drops a part's runtime state, as `keyframe` is, because
    /// local ids come from one region-wide allocator.
    vehicle: HashMap<u32, Option<Vehicle>>,
    /// `SceneObjectGroup.IsAttachment` (`m_isAttachment`), the group-side flag
    /// the readers read, by root local id, with the attachment point the
    /// `AttachmentPoint` setter wrote into the root's one-byte `Shape.State`.
    /// `ScenePresence.m_attachments` is the presence-side list (Q571a); this is
    /// the group-side half a presence query cannot answer for an admitted group.
    /// Its only writer is [`StoredScene::set_attachment`], reached from the one
    /// attach path. The bound is one id, `region.attachments` — 38 per presence,
    /// the pin's `Constants.MaxAgentAttachments` (`OpenSim.Framework/Constants.cs`
    /// 33); the refusal, its `docs/LIMITS.md` row and its diag const belong to
    /// P2.13c, the first part that can hit the bound, so this map names the id
    /// and grows only through `set_attachment`. It is retired with its owner:
    /// `remove_group` drops a leaving group's entry beside the rest of its
    /// runtime state, so no entry outlives the root it marks (Q571a).
    attachments: HashMap<u32, u8>,
}

impl RuntimeObjects {
    /// Take `id` out of its current linkset structure: a member leaves its
    /// root's order, and a root dissolves its whole order, freeing every
    /// member. A solo is untouched (Q71).
    fn dissolve(&mut self, id: u32) {
        if let Some(order) = self.link_order.remove(&id) {
            for member in order {
                self.link_of.remove(&member);
            }
        }
        if let Some(&root) = self.link_of.get(&id) {
            self.link_of.remove(&id);
            if root == id {
                return;
            }
            if let Some(order) = self.link_order.get_mut(&root) {
                order.retain(|member| *member != id);
                if order.is_empty() {
                    self.link_order.remove(&root);
                }
            }
        }
    }
}

/// The pin's `Animations`/`AnimationsNames` dictionary pair on one part
/// (`SceneObjectPart.cs` 5996-6076 at Pin10 7dbaf74dd6), as Ferroan holds
/// it once a script has touched it (Q477): the live entries in the .NET
/// `Dictionary`'s enumeration order — insertion order, deleted slots
/// skipped — plus the LIFO free list .NET reuses, the most recently
/// deleted slot first. The probes that settled the order are in
/// docs/found/Q477.md; a plain `Vec` would append a re-added entry where
/// the pin reuses the deleted slot, and the recording's order cases tell
/// the two apart. A deleted slot is `None`; the sequence number rides the
/// entry, as `Animations`' value does, and the name is `AnimationsNames`'
/// value. The pair is written and read together under one lock in the pin
/// (6006, 6047), and here too: one set, never two.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct AnimationSet {
    /// The part's slots in array order.
    slots: Vec<Option<ObjectAnimation>>,
    /// Deleted slot indices, most recently deleted first.
    free: Vec<usize>,
}

impl AnimationSet {
    /// The set the load leaves: every stored entry live in blob order and no
    /// deleted slot, as `DeSerializeAnimations` (`SceneObjectPart.cs`
    /// 6152-6197) inserts them.
    fn from_entries(entries: &[ObjectAnimation]) -> Self {
        Self {
            slots: entries.iter().cloned().map(Some).collect(),
            free: Vec::new(),
        }
    }

    /// `Animations.ContainsKey` (6011): any live entry carries the id.
    fn contains(&self, id: Uuid) -> bool {
        self.entries().any(|entry| entry.id == id)
    }

    /// The set plays nothing: `Animations.Count == 0` (6049), the live
    /// entries' absence whether the dictionaries are null or emptied.
    fn plays_nothing(&self) -> bool {
        self.slots.iter().flatten().next().is_none()
    }

    /// `AddAnimation`'s insert (6014-6016): a duplicate id answers false and
    /// changes nothing; otherwise the most recently freed slot takes the
    /// entry, and a set with none freed appends.
    fn add(&mut self, anim: ObjectAnimation) -> bool {
        if self.contains(anim.id) {
            return false;
        }
        match self.free.pop() {
            Some(index) => self.slots[index] = Some(anim),
            None => self.slots.push(Some(anim)),
        }
        true
    }

    /// `RemoveAnimation`'s removal (6031-6036, 6067-6072): the live slot the
    /// id holds becomes a deleted slot and joins the free list's head.
    fn remove(&mut self, id: Uuid) -> bool {
        let Some(index) = self
            .slots
            .iter()
            .position(|slot| slot.as_ref().is_some_and(|entry| entry.id == id))
        else {
            return false;
        };
        self.slots[index] = None;
        self.free.push(index);
        true
    }

    /// `RemoveAnimation(string)`'s name scan (6057-6064): the first live
    /// slot in enumeration order whose name matches case-insensitively.
    fn find_name(&self, name: &str) -> Option<Uuid> {
        self.slots
            .iter()
            .flatten()
            .find(|entry| same_anim_name(&entry.name, name))
            .map(|entry| entry.id)
    }

    /// The live entries in enumeration order — what `GetAnimations` (6096)
    /// copies out for the packet, what `SerializeAnimations` (6118) writes
    /// to the store, and what `llGetObjectAnimationNames` (16985-16993)
    /// reads the names of.
    fn entries(&self) -> impl Iterator<Item = &ObjectAnimation> + '_ {
        self.slots.iter().flatten()
    }
}

/// `StringComparison.InvariantCultureIgnoreCase` on two animation names
/// (`SceneObjectPart.cs` 6059). ASCII folds exactly; beyond it the lowercase
/// fold is the closest Rust gives to the invariant culture's simple casing,
/// and the residual the Q477 probe records is the U+0130 class, where .NET's
/// invariant fold lowercases to one `i` and Rust's full casing to `i` plus a
/// combining dot (docs/found/Q477.md).
fn same_anim_name(a: &str, b: &str) -> bool {
    if a.is_ascii() && b.is_ascii() {
        a.eq_ignore_ascii_case(b)
    } else {
        a.to_lowercase() == b.to_lowercase()
    }
}

/// The pin's `UUID.TryParse` on the stop argument (`SceneObjectPart.cs`
/// 6052), the libopenmetaverse grammar the Q477 probes settled
/// (docs/found/Q477.md): surrounding spaces only — a tab, a newline or a
/// non-breaking space is not a space to this parser — then either 32 hex
/// digits or the dashed 8-4-4-4-12 form, in either case. A braced, urn or
/// otherwise styled text answers `None`, as the pin's does, and a parsed id
/// the part does not play stops the call without the name scan (6067-6072),
/// which is why the distinction between a miss and a failed parse matters.
fn parse_stop_key(text: &str) -> Option<Uuid> {
    let text = text.trim_matches(' ');
    let hex = |span: &str| span.bytes().all(|byte| byte.is_ascii_hexdigit());
    let simple = text.len() == 32 && hex(text);
    let dashed = text.len() == 36
        && text.as_bytes()[8] == b'-'
        && text.as_bytes()[13] == b'-'
        && text.as_bytes()[18] == b'-'
        && text.as_bytes()[23] == b'-'
        && hex(&text[..8])
        && hex(&text[9..13])
        && hex(&text[14..18])
        && hex(&text[19..23])
        && hex(&text[24..]);
    if simple || dashed {
        Uuid::parse_str(text).ok()
    } else {
        None
    }
}

/// Where a committed animation list rides: the runtime prim's own field, or
/// a posed insert over the admitted entry the way `store_edit`'s stored
/// branch (3016-3022) writes one. The update block carries no animation, so
/// the block the part already holds rides along unrevised — as the `Stored`
/// variant's `base`, the part the insert revises, which only that branch
/// reads. The box keeps the enum a pair of pointers: `ObjectPart` is wide
/// and the runtime variant carries nothing.
enum AnimTarget {
    Runtime,
    Stored {
        update: Arc<Result<StoredPrimUpdate, PrimUpdateError>>,
        base: Box<ObjectPart>,
    },
}

/// The names of a part's materialized list, in enumeration order; the null
/// and empty collections both read as the empty list
/// (`LSLSystemAPI.cs` 16988-16989).
fn animation_names_of(animations: Option<&[ObjectAnimation]>) -> Vec<String> {
    animations.map_or_else(Vec::new, |entries| {
        entries.iter().map(|entry| entry.name.clone()).collect()
    })
}

struct PosedPart {
    part: Arc<ObjectPart>,
    update: Arc<Result<StoredPrimUpdate, PrimUpdateError>>,
}

/// One of the two parts [`StoredScene::with_linkset_parts`] resolved, held the
/// way the store holds it, so that a reader which needs an owned part can take
/// the one the store already has instead of allocating another.
///
/// The two arms differ in what is shareable. An admitted part's snapshot is an
/// [`Arc<ObjectPart>`] the store owns for as long as the part is in the region,
/// so [`PartAt::owned`] hands out a refcount and no part. A runtime prim's live
/// part is a value inside `runtime.parts`, and the runtime guard is the only
/// thing that can hand out a reference to it, so an owned answer has to copy it —
/// the copy [`StoredScene::view`], [`StoredScene::parts_of`] and
/// [`StoredScene::group_parts`] have always made for the same reason. Making the
/// runtime arm share too means making that field an `Arc`, which every in-place
/// write to a live part would then have to go through `Arc::make_mut` and every
/// `prim.part.clone()` read would silently start sharing; that is a change of its
/// own row's, not this one's (Q856's review of 28 December 2026).
enum PartAt<'a> {
    /// A runtime prim's live part, owned by `runtime.parts` behind the guard.
    Live(&'a ObjectPart),
    /// An admitted part's snapshot and the store's own [`Arc`] over it.
    Stored(&'a Arc<ObjectPart>),
}

impl PartAt<'_> {
    /// The part itself, by reference. Every reader of the walk's answer goes
    /// through this, so no arm's resolution is duplicated.
    fn part(&self) -> &ObjectPart {
        match self {
            Self::Live(part) => part,
            Self::Stored(snapshot) => snapshot,
        }
    }

    /// The part as an owned [`Arc<ObjectPart>`]: the store's own for an admitted
    /// part, and one copy of the live part for a runtime prim.
    fn owned(&self) -> Arc<ObjectPart> {
        match self {
            Self::Live(part) => Arc::new((*part).clone()),
            Self::Stored(snapshot) => Arc::clone(snapshot),
        }
    }

    /// True when this and `other` name the same part. A solo prim puts the same
    /// part in both of the walk's slots on either arm, and an owned answer for it
    /// is then one allocation and not two.
    fn is_same_as(&self, other: &Self) -> bool {
        std::ptr::eq(self.part(), other.part())
    }
}

/// The group a crossing sends, taken when the crossing starts.
pub(crate) struct CrossStart {
    pub root_id: Uuid,
    pub die_at_edge: bool,
    /// `HasGroupChanged`, sent as `modified`.
    pub modified: bool,
    pub group: ObjectGroup,
    /// Every part's local id, root first.
    pub ids: Vec<u32>,
}

/// The region's X and Y size, for `CrossAsyncCompleted`'s clamp and the
/// Q466a `llMoveToTarget` clamp. The pin reads `World.RegionInfo.RegionSizeX/Y`
/// (`LSLSystemAPI.cs` 2353); both clamps here read this constant: `D-Q466a`.
pub(crate) const REGION_EDGE: [f32; 2] = [256.0, 256.0];

/// `Utils.Clamp(value, 0.5f, size - 0.5f)`. A NaN stays NaN, as in C#.
fn clamp_inside(value: f32, size: f32) -> f32 {
    let max = size - 0.5;
    if value < 0.5 {
        0.5
    } else if value > max {
        max
    } else {
        value
    }
}

/// What [`StoredScene::take_copy_prepare`] computed for one admitted root:
/// the snapshot the copy worker serializes, and the live write the frame
/// applies only once the job is queued. C# narrows the live `RootPart` inside
/// the copy that always runs (`InventoryAccessModule.cs` 538–545), so a job a
/// refused take queue never delivers must narrow nothing.
pub(crate) struct TakePrepare {
    pub group: crate::ObjectGroup,
    commit: Option<TakeCommit>,
}

/// The deferred live write: the narrowed root part and its full update
/// revised at the CRC the adjust already advanced.
struct TakeCommit {
    root: u32,
    part: ObjectPart,
    update: Arc<Result<StoredPrimUpdate, PrimUpdateError>>,
}

/// What [`StoredScene::add_task_item`] did with one item, as the pin's
/// `AddInventoryItemExclusive` and its caller read the outcome
/// (`SceneObjectPartInventory.cs` 1041-1108 at Pin10, cited by Q452's
/// remote-load handler). The frame answers the trampoline's codes from this:
/// [`TaskItemAdd::Added`] is the passing path's copy landing,
/// [`TaskItemAdd::Cap`] the Ferroan-only refusal code 11, and
/// [`TaskItemAdd::Silent`] the pin's own silent no-add — the item the script
/// asked for never lands, the start the pin's `CreateScriptInstance` would
/// have posted finds no item to rez (`StoreScriptError` "TaskItem ID … could
/// not be found", `SceneObjectPartInventory.cs` 504), no chat is spoken,
/// and the LSL call still reports the pin's success.
///
/// Every variant carries the id the exclusive removal took out of the
/// addressed part, or `None` when the part held no item of the name (Q799's
/// review FIX, the second round). The removal runs before every abort — the
/// pin's at 1053, ahead of the add's own gates at 1058 and its length gate at
/// 1074 — so all three outcomes can leave the part with one item fewer, and
/// the frame ends that item's `Control` record with it: `RemoveInventoryItem`
/// (`SceneObjectPartInventory.cs` 1472-1514) drops the instance the record is
/// a word of at 1482 and raises `TriggerRemoveScript` for an LSL row at 1497,
/// while the part stays in the region, so no group door will ever enumerate
/// the item again. The four refusals [`StoredScene::add_task_item`] answers
/// ahead of the removal — a destination it cannot resolve to a stored part, a
/// groupless one, one it holds no view of, and one its group's list does not
/// carry — carry `None`, nothing having left.
pub(crate) enum TaskItemAdd {
    /// The pin's `TryAdd` accepted the item: it is in the part's inventory
    /// under the name `FindAvailableInventoryName` chose, the inventory
    /// serial stepped once for the add and once more for the removal, the
    /// `Scripted` bit set for a script item, the group marked changed and
    /// the addressed part's block revised. The exclusive removal the pin ran
    /// first — and with it the one CRC step the pin's `RemoveInventoryItem`
    /// schedules (1494) — is part of the write; a fresh part adds with none.
    /// The payload is that removal's id, and `None` when the part held no
    /// item of the name.
    Added(Option<Uuid>),
    /// Ferroan's own cap, the one the pin does not have: the part's task
    /// inventory is at [`MAX_TASK_ITEMS`] and the add would pass it. The
    /// count is reported on `object.task-items` with the remote-load route
    /// before the refusal answers, past the cap as the store load's own
    /// count reads it (`objects.rs` 643-660). An exclusive removal that ran
    /// stands committed, as the pin's removal commits before every abort of
    /// the add (1053 before 1058); the copy is what the cap refuses. The
    /// payload is that committed removal's id, and `None` when the part held
    /// no item of the name.
    Cap(Option<Uuid>),
    /// The pin's silent no-add, after any exclusive removal already ran and
    /// committed: `AddInventoryItem`'s length gate
    /// (`SceneObjectPartInventory.cs` 1074-1076) dropped the empty name —
    /// the 256 suffixes ran out (1011-1024) or a free `""` original passed
    /// through unchanged (1012-1013) — or `TryAdd` found the random item id
    /// already taken. Neither is a refusal the script hears; the frame
    /// answers the pin's passing code and posts no start. The payload is that
    /// committed removal's id, and `None` when the part held no item of the
    /// name — or when the store answered one of its four ahead-of-the-removal
    /// refusals above, nothing having left.
    Silent(Option<Uuid>),
}

/// One part's live state as a link or delink commit installs it (Q71). The
/// frame computes the three fields from the C# schedules: the part after the
/// merge or split, its full-update block revised at the CRC the schedules
/// advanced, and the entity-queue flags word the last schedule left. The
/// selection carries over from the part's current state.
pub(crate) struct LinkMember {
    pub part: ObjectPart,
    pub update: Arc<Result<StoredPrimUpdate, PrimUpdateError>>,
    pub flags: u32,
}

enum EditBack {
    Runtime {
        part: Box<ObjectPart>,
        update: Arc<Result<StoredPrimUpdate, PrimUpdateError>>,
    },
    Stored {
        parts: Vec<ObjectPart>,
        updates: Vec<Arc<Result<StoredPrimUpdate, PrimUpdateError>>>,
    },
    /// A runtime linkset (Q71): every member's live state stays in the
    /// runtime set, root first as `link_order`.
    Linkset {
        parts: Vec<ObjectPart>,
        updates: Vec<Arc<Result<StoredPrimUpdate, PrimUpdateError>>>,
    },
}

impl EditBack {
    fn root_part_mut(&mut self) -> Option<&mut ObjectPart> {
        match self {
            Self::Runtime { part, .. } => Some(part),
            Self::Stored { parts, .. } | Self::Linkset { parts, .. } => parts.first_mut(),
        }
    }

    /// The gathered part one script write addresses (Q467): the runtime
    /// variant holds the part itself, the linkset variants hold the group with
    /// the root first.
    fn part_mut(&mut self, local_id: u32) -> Option<&mut ObjectPart> {
        match self {
            Self::Runtime { part, .. } => {
                if part.local_id == local_id {
                    Some(part.as_mut())
                } else {
                    None
                }
            }
            Self::Stored { parts, .. } | Self::Linkset { parts, .. } => {
                parts.iter_mut().find(|part| part.local_id == local_id)
            }
        }
    }

    fn root_local(&self) -> u32 {
        match self {
            Self::Runtime { part, .. } => part.local_id,
            Self::Stored { parts, .. } | Self::Linkset { parts, .. } => {
                parts.first().map(|part| part.local_id).unwrap_or(0)
            }
        }
    }

    /// Paints the gathered links back onto the parts. The group position every
    /// part takes is the group's own and not the root's alone: the pin's
    /// `GroupPosition` getter answers a child with its root's and writes that
    /// into the child's field before returning it (`SceneObjectPart.cs`
    /// 873-897), and `UpdateGroupPosition` then restuffs the new value into
    /// every child SOP of the linkset (`SceneObjectGroup.cs` 976-984), "because
    /// physics may not have linksets but just loose SOPs in world". Ferroan has
    /// no getter for its readers to fall back on — the prims row binds each
    /// part's own column, the sit-target offset subtracts the field
    /// (`ScenePresence.cs` 3917-3920, whose `part.GroupPosition` is the
    /// getter's answer) and every update block reads it — so the writer keeps
    /// the field true, the way the incoming-create path's placed-position loop
    /// already does. A root takes its link's position and a child takes the
    /// root's, which is the value the pin's getter would have answered and its
    /// writer persisted.
    fn paint(&mut self, links: &[LinkPart]) {
        let Some(root) = links.first() else {
            return;
        };
        match self {
            Self::Runtime { part, .. } => paint_part(part, root, root.position),
            Self::Stored { parts, .. } | Self::Linkset { parts, .. } => {
                for (part, link) in parts.iter_mut().zip(links) {
                    paint_part(part, link, root.position);
                }
            }
        }
    }
}

fn paint_part(part: &mut ObjectPart, link: &LinkPart, group_position: [f32; 3]) {
    part.group_position = group_position;
    part.offset = link.offset;
    part.rotation = link.rotation;
    part.shape.scale = link.scale;
}

/// The ground detach's four writes to the root's own part:
/// `RootPart.Shape.LastAttachPoint` (`AttachmentsModule.cs` 863),
/// `rootPart.SetParentLocalId(0)` (873), `AbsolutePosition`'s
/// `m_rootPart.GroupPosition` (975) and
/// `rootPart.RemFlag(PrimFlags.TemporaryOnRez)` (880), the last of which is
/// the pin's bare `m_flags &= ~flag` (SceneObjectPart.cs 3206–3209) and
/// schedules nothing of its own. The 873 reset returns the word 1144 gave a
/// worn root — the wearer's local id — to the world root's 0, so the next
/// full update sends 0 and not the stale wearer's (Q571c).
fn ground_root_writes(part: &mut ObjectPart, point: u8, pos: [f32; 3]) {
    part.shape.last_attach_point = point;
    part.parent_id = 0;
    part.group_position = pos;
    part.flags &= !TEMPORARY_ON_REZ;
}

/// [`StoredScene::attach_to_agent`]'s four root writes, the mirror of
/// [`ground_root_writes`] with the parent set to the wearer's local id where
/// that resets it to 0, `attached_pos` added and `last_attach_point`
/// dropped. The source shows why: the wear writes `AttachmentPoint` at 710 and
/// 1146, and that property is `Shape.State` alone (`SceneObjectGroup.cs`
/// 450–457). `LastAttachPoint` has three writers and the attach path reaches
/// only the third, which is not in this module: the detach's 863, the two rez
/// loops (`Scene.Inventory.cs` 3440 and 3524, both guarded by
/// `IsAttachment == false`), and `InventoryAccessModule.CopyBundleToInventory`
/// 521–529, which writes `Shape.LastAttachPoint = (byte)AttachmentPoint` under
/// the comment "Restore attachment data after trip through the sim" and runs
/// only on the leg whose `FromItemID` is nil, because that is the leg 751–753
/// copies and 1198–1203 reaches it through. The pin's 1144 gives the root the
/// wearer's local id as its parent, which a root's own `parent_id` of 0 does not
/// carry.
///
/// The attach round settled what the detach round left open, and the answer is
/// the third writer's: `fixtures/attachments/attach.txt` carries
/// `before last-attach-point 0` against `after last-attach-point 1` with
/// `from-item-id zero` → `set` on every case whose group was copied, and `0`
/// against `0` on the one whose actor is a second presence and whose copy leg
/// therefore never ran. Ferroan's copy is Q212's take job on the region's take
/// worker and `TakeJob` carries no reply channel (D6), so the leg it cannot
/// complete is the leg that writes the byte, and this part writes neither.
/// `docs/found/Q571c.md` records the gap and names its owner. (Q571c)
fn attach_root_writes(part: &mut ObjectPart, pos: [f32; 3], parent: u32) {
    part.parent_id = parent;
    part.group_position = pos;
    part.attached_pos = pos;
    part.flags &= !TEMPORARY_ON_REZ;
}

fn link_of(part: &ObjectPart) -> LinkPart {
    LinkPart {
        local_id: part.local_id,
        position: part.group_position,
        offset: part.offset,
        rotation: part.rotation,
        scale: part.shape.scale,
    }
}

fn untouched() -> Applied {
    Applied {
        offers: Vec::new(),
        changed: false,
        cross: None,
    }
}

pub(crate) fn copy_update_error(err: &PrimUpdateError) -> PrimUpdateError {
    PrimUpdateError {
        field: err.field,
        length: err.length,
        maximum: err.maximum,
    }
}

/// One part and its shared full-update block, after the runtime lock is dropped.
pub(crate) struct PartView {
    flags: u32,
    pub part: Arc<ObjectPart>,
    pub update: Arc<Result<StoredPrimUpdate, PrimUpdateError>>,
}

/// Facts the frame needs after it drops the part borrow.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct PartFacts {
    pub root_local_id: u32,
    /// Owner of the root. `CanDeleteObject` matches the agent against that owner.
    pub owner_id: Uuid,
    pub is_root: bool,
    /// `SceneObjectGroup.IsAttachment` (`m_isAttachment`). The setter is the
    /// only writer, and a group restored from the store never calls it.
    pub attachment: bool,
}

/// The pose facts Q497's position and rotation scene calls read: the addressed
/// part and its group's root, resolved through the same layers — runtime, then
/// the posed overlay, then the admitted snapshot — as [`Self::part_scale`] and
/// [`Self::script_part`], so a pose the part's own script wrote reads back. A
/// hidden or unknown part is absent, and the null host answers for it (Q432c).
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct PartPose {
    /// The addressed part's `AbsolutePosition` (`SceneObjectPart.cs` 1367): a
    /// root's group position, a child's group position plus its offset turned
    /// by the root's rotation.
    pub world_position: [f32; 3],
    /// The addressed part's `PartLocalPos` (`LSLSystemAPI.cs` 7606): a root's
    /// region position — an attachment's, its `AttachedPos` — a child's
    /// offset.
    pub local_position: [f32; 3],
    /// The addressed part's `GetWorldRotation` (`SceneObjectPart.cs` 2760): a
    /// root's own rotation, a child's the root's times its own.
    pub world_rotation: [f32; 4],
    /// The addressed part's `RotationOffset` (`SceneObjectPart.cs` 997): its
    /// local rotation, a child's relative to the root.
    pub local_rotation: [f32; 4],
    /// The group's region position, `ParentGroup.AbsolutePosition` — the root's
    /// `GroupPosition`.
    pub root_position: [f32; 3],
    /// The root's `GetWorldRotation`, the root's own rotation.
    pub root_rotation: [f32; 4],
    /// Whether the addressed part is the group's root.
    pub is_root: bool,
    /// `SceneObjectGroup.IsAttachment` (`m_isAttachment`).
    pub attachment: bool,
    /// The root's `AttachedPos` (`SceneObjectPart.cs` 302), an attachment's
    /// offset from the attach point.
    pub attached_pos: [f32; 3],
    /// The group's owner id, which `CanRezObject` matches the parcel against.
    pub owner_id: Uuid,
}

/// The [`PartPose`] one part and its root report. `part` is the addressed
/// part, `root` its group's root, and the two are the same part for a root.
fn part_pose_of(part: &ObjectPart, root: &ObjectPart, attachment: bool) -> PartPose {
    let is_root = part.local_id == root.local_id;
    // `AbsolutePosition` (1367): a root stands at its group position, a member
    // at the root's group position plus its offset turned by the root's
    // rotation. The turn is `OffsetPosition * RootPart.RotationOffset`
    // (`Vector3.cs` 1557-1583, the matrix form `obb::rotate_vec` transcribes
    // bit for bit), not the `v + 2w(q×v) + 2(q×(q×v))` rewrite `rotate_offset`
    // makes: the two are equal in exact arithmetic and round differently in
    // float, and `rotate_vec` is the one the pin's operator produces.
    let world_position = if is_root {
        root.group_position
    } else {
        let turned = crate::obb::rotate_vec(part.offset, root.rotation);
        [
            root.group_position[0] + turned[0],
            root.group_position[1] + turned[1],
            root.group_position[2] + turned[2],
        ]
    };
    // `GetWorldRotation` (2760): a root's own, a member's the root's times its
    // own.
    let world_rotation = if is_root {
        part.rotation
    } else {
        crate::obb::quat_mul(root.rotation, part.rotation)
    };
    // `PartLocalPos` (7606): a root's region position — an attachment's, its
    // `AttachedPos` — a member's offset.
    let local_position = if is_root {
        if attachment {
            root.attached_pos
        } else {
            world_position
        }
    } else {
        part.offset
    };
    PartPose {
        world_position,
        local_position,
        world_rotation,
        // `RotationOffset` (997): the part's own local rotation, a member's
        // relative to the root.
        local_rotation: part.rotation,
        root_position: root.group_position,
        root_rotation: root.rotation,
        is_root,
        attachment,
        attached_pos: root.attached_pos,
        owner_id: root.owner_id,
    }
}

/// What the NPC sit paths read from the part a sit names (Q629): the columns
/// of `SceneObjectPart` and of its group that `FindNextAvailableSitTarget`
/// (`ScenePresence.cs` 3438–3481), `PhysicsSit` (3672–3701),
/// `SendSitResponse` (3483–3567), `HandleAgentSit` (3795–3941) and `StandUp`
/// (3334–3436) read at Pin10.
///
/// The read is a copy, not the admitted `Arc`: an admitted group is shared with
/// the simulation service, so a write would copy every group in the region per
/// sit, as [docs/found/Q608.md](../../../docs/found/Q608.md) records for the
/// media read. The sit paths write nothing here either — the occupancy a sit
/// leaves rides the scene, not the part, as `AddSittingAvatar`'s
/// `SitTargetAvatar` write (5863–5875) does in the pin.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct SitFacts {
    /// `part.LocalId` (1619's neighbour), the occupancy key and what
    /// `m_requestedSitTargetID` carries (3560).
    pub local_id: u32,
    /// `part.UUID`, which the already-sitting-here check compares (3586–3588).
    pub uuid: Uuid,
    /// `part.IsRoot` (144–147): the reference equality with the group root.
    pub is_root: bool,
    /// `part.LinkNum`, the `LinkNum < 2` fast path of the linkset walk
    /// (3465–3467).
    pub link_num: i32,
    /// `part.IsSitTargetSet` (159–172).
    pub sit_target_set: bool,
    /// `part.SitTargetPosition` (1403–1414), raw and unrotated.
    pub sit_target_position: [f32; 3],
    /// `part.SitTargetOrientation` (1390–1401).
    pub sit_target_rotation: [f32; 4],
    /// `part.SitActiveRange` (1469): negative refuses, above `1e-5` bounds the
    /// sit distance (3489–3498).
    pub sit_active_range: f32,
    /// `part.StandOffset`, which picks `StandUp`'s two pose paths (3368–3412).
    pub stand_offset: [f32; 3],
    /// `part.ScriptedSitOnly`, which a manual sit refuses (3579–3583) and the
    /// linkset walk skips (3459–3460).
    pub scripted_sit_only: bool,
    /// `part.PhysicsShapeType` (1929–1947), which `PhysicsSit`'s no-actor
    /// branch compares against `PhysShapeType.none` = 1 (3683–3685).
    pub physics_shape_type: u8,
    /// `part.AbsolutePosition` (1367–1374), the world position: the root's
    /// group position, and a child's group position plus its offset turned by
    /// the root rotation. `part.GetWorldPosition()` (2747–2753) is the same
    /// read, which `StandUp`'s stand-offset path takes at 3390.
    pub position: [f32; 3],
    /// `part.GroupPosition` (873–897): the group's position, the root's own for
    /// a root and the root's for a child. The no-sit-target pose subtracts it
    /// from `m_pos` (3919).
    pub group_position: [f32; 3],
    /// `part.OffsetPosition` (933–936), added to the pose at 3909.
    pub offset: [f32; 3],
    /// `part.RotationOffset` (997–1010), which turns a child's pose (3905–3906).
    pub rotation: [f32; 4],
    /// `part.GetWorldRotation()` (2760–2765), the stand-offset path's rotation
    /// base (3392).
    pub world_rotation: [f32; 4],
    /// `part.ParentGroup.IsAttachment`, which `HandleAgentSit` refuses
    /// (3808–3815) and `PhysicsSit` refuses (3672–3673). [`Self::describe`]
    /// answers false for every part Ferroan holds — `ObjectAdd` never sets the
    /// flag and a group restored from the store never calls its setter — so the
    /// refusal stands unread until the attachments rows (P2.13a–g, Q571) rez
    /// one.
    pub attachment: bool,
    /// `part.ParentGroup.LocalId` (2026–2029): the root's local id, which the
    /// avatar block's `ParentID` field carries (`LLClientView.cs` 7537–7539).
    pub group_local_id: u32,
    /// `part.ParentGroup.RootPart.RotationOffset` (3361), the stand rotation
    /// base (3362), and the seated world position the `AbsolutePosition`
    /// getter recomposes from it (812–819).
    pub root_rotation: [f32; 4],
    /// `part.ParentGroup.AbsolutePosition` (3362) — `SceneObjectGroup.cs`
    /// 931–934: the root's group position.
    pub group_absolute: [f32; 3],
    /// `part.ParentGroup.Parts` (695–699), root first: the linkset walk at
    /// 3451–3480 and `ScriptedSitOnlyRefusesManualSit` (3636–3647).
    pub group: Vec<GroupSitFacts>,
}

/// One member of the group walk `FindNextAvailableSitTarget` and
/// `ScriptedSitOnlyRefusesManualSit` scan (`ScenePresence.cs` 3451–3480,
/// 3636–3647).
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct GroupSitFacts {
    /// `LocalId`, the key `SitTargetAvatar` is stored under (5863–5875), so
    /// the walk can read the occupancy of every member it scans.
    pub local_id: u32,
    /// `UUID`, what a walk answers when this member wins (3468, 3480).
    pub uuid: Uuid,
    /// `LinkNum` (3465).
    pub link_num: i32,
    /// `IsSitTargetSet` (3461).
    pub sit_target_set: bool,
    /// `ScriptedSitOnly` (3459–3460), which a manual sit skips.
    pub scripted_sit_only: bool,
    /// `SitActiveRange` (3461), which an available target must not refuse.
    pub sit_active_range: f32,
}

/// What `NPCAvatar.Touch` (`NPCAvatar.cs` 168–194 at Pin10
/// `7dbaf74dd6`) reads from the part a bot's touch names (Q636). `None` is the
/// pin's null part, which 170–172 answers `false` for, as [`Self::sit_facts`]
/// answers `None` for the sit's missing part.
///
/// The resolution is [`Self::sit_facts`]'s and [`Self::script_part`]'s — the
/// stored uuid map first, the runtime layer second, a hidden or removed part
/// absent — because the pin's two reads are one call: `GetSceneObjectPart` for
/// the sit (`Scene.cs` 3575, at `ScenePresence.cs` 3569–3605) and
/// `GetSceneObjectPart(target)` for the touch (170). Neither carries the other's
/// fields, so the sit path reads [`SitFacts`] and this reads its own.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct TouchFacts {
    /// `part.LocalId` (188, 192): the id the grab's first and third calls carry
    /// and the key `ProcessObjectGrab` and `ProcessObjectDeGrab` resolve by
    /// (`Scene.PacketHandlers.cs` 315–353, 400–429).
    pub local_id: u32,
    /// `part.UUID` (191): the id the grab's second call carries and
    /// `ProcessObjectGrabUpdate` resolves by (355–398).
    pub uuid: Uuid,
    /// `part.IsRoot` (174): whether the touchability test has its second step.
    pub is_root: bool,
    /// `part.OffsetPosition` (186), which the avatar negates into the grab's
    /// offset (`Vector3 offset = part.OffsetPosition * -1.0f`).
    pub offset: [f32; 3],
    /// `part.PassTouches`, which `ProcessObjectGrab` reads after the touched
    /// part's own `touch_start` test and before the root's
    /// (`Scene.PacketHandlers.cs` 315–353), so a child that passes touches lets
    /// the root's scripts hear the touch as well.
    pub pass_touches: bool,
    /// Whether the part holds an LSL script item, the pin's first
    /// `hasTouchEvents` step (174, 196–199) as Ferroan answers it. The pin
    /// tests the part's own aggregated mask, which
    /// `SceneObjectPart.aggregateScriptEvents` (5451–5465) ORs over the masks
    /// the part's scripts registered with the engine; Ferroan holds no such
    /// mask on the frame thread, so [`Self::script_item_ids`] — the part's LSL
    /// rows, the same list the pin's fan-out walk posts to
    /// (`PhloxEngine.cs` 2036–2044) — is the test, and which of the three touch
    /// events a script actually declares is the engine's own gate at delivery.
    pub scripted: bool,
    /// `part.ParentGroup.RootPart.LocalId` (176, 191): the id the root's
    /// scripts are posted to when the touched part is a child, as the pass rule
    /// and the second touchability step both read it.
    pub root_local_id: u32,
    /// `part.ParentGroup.RootPart.GroupPosition` (191): the position the grab's
    /// second call carries, and the one `ProcessObjectGrabUpdate` measures its
    /// grab offset from against the touched part's absolute position (381).
    pub root_group_position: [f32; 3],
    /// Whether the root holds an LSL script item, the pin's second
    /// `hasTouchEvents` step (176) as Ferroan answers it.
    pub root_scripted: bool,
}

/// One part's stored media, as the `ObjectMedia` capability get reads it
/// (`MoapModule.cs` 295–333 at Pin10). The capability does the face filter,
/// the version choice and the LLSD; this is the scene's half of the read.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MediaFacts {
    /// `part.GetNumberOfSides()` (`MoapModule.cs` 295). Not a count read from
    /// stored data: `prim_appearance::number_of_sides` computes it from the
    /// prim type and the cut, hollow and path fields, and the only wide inputs
    /// those are — the two `u16` profile cuts — are divided by 12 500 or
    /// compared with two fixed thresholds, so the result cannot leave −4..=9
    /// whatever a stored row or an archive holds. Nine is a box or an opened
    /// tube with both profile cuts plus the hollow face; eight is the pin's
    /// fixed mesh-sculpt answer; −4 is a closed tube whose two cuts each divide
    /// to five, which this read answers as no faces and the pin answers with an
    /// exception from `new MediaEntry[nsides]` (323) that its handler turns into
    /// the bad request. The test `the_side_count_is_bounded` in
    /// `prim_appearance` enumerates every equivalence class of those inputs
    /// and reaches both ends, so the bound is measured rather than argued and
    /// `region.object-media-llsd` needs no separate id for it.
    pub sides: i32,
    /// `part.Shape.Media` (`MoapModule.cs` 297). `None` is the pin's null
    /// list. An entry is the pin's `MediaEntry`, and `None` inside the list is
    /// its null entry: the object reader never stores one, but a media update
    /// or a `SetMediaEntry` does. The get's reply writes `<undef />` for every
    /// face that is not a stored entry with its `MediaFlags` on: 299 keeps the
    /// array's own nulls and 311 nulls the unflagged faces, so a null entry
    /// answers `<undef />` whatever its flag says.
    pub entries: Option<Vec<Option<crate::payloads::MediaFace>>>,
    /// `TextureEntry.GetFace(face).MediaFlags` for every face below `sides`
    /// (`MoapModule.cs` 307–314), in face order.
    pub flags: Vec<bool>,
    /// `part.MediaUrl` (`MoapModule.cs` 330). Empty when the stored cell is null.
    pub media_url: String,
}

/// What `SoundModule.TriggerSound` and `TriggerSoundLimited` read off
/// `Scene.TryGetSceneObjectPart`'s result. [`StoredScene::sound_target`]
/// builds it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct SoundTarget {
    /// The addressed part's own local id. A radius write-back names this, not
    /// the root, because `SceneObjectPart.SoundRadius` is a field of the part.
    pub local_id: u32,
    /// `SceneObjectPart.OwnerID`, which `TriggerSoundLimited` sends.
    pub owner_id: Uuid,
    /// `SceneObjectPart.UUID`, the `objectID` `TriggerSoundLimited` sends.
    pub uuid: Uuid,
    /// `SceneObjectPart.ParentGroup.UUID`, the `parentID` it sends.
    pub parent_id: Uuid,
    /// `SceneObjectPart.AbsolutePosition`: the position the distance tests use
    /// and the packet carries.
    pub position: [f32; 3],
    /// `SceneObjectPart.SoundRadius`.
    pub sound_radius: f64,
    /// `SceneObjectGroup.IsAttachment`.
    pub attachment: bool,
    /// `SceneObjectPart.SoundQueueing` (`SceneObjectPart.cs` 278), which
    /// `LoopSound` 335–336 and 357–358 reads to set the `QUEUE` flag bit.
    pub sound_queueing: bool,
}

/// A live linkset's root and the rest of it, children in link order. Owned
/// because a runtime linkset member lives behind the runtime lock (Q71).
/// Test builds only: the production delete and take checks resolve through
/// `with_linkset_gate_target` and `with_target`, and the link tests read this.
#[cfg(test)]
pub(crate) struct LiveLinkset {
    pub root: ObjectPart,
    pub children: Vec<ObjectPart>,
}

/// A hidden part of a removed group, for the deleted-update kill conversion.
pub(crate) struct RemovedPart {
    pub root_local_id: u32,
    pub is_root: bool,
}

/// One admitted linkset. Members are the contiguous `parts` slice in link order.
/// Bounds are fixed at admission: a restored part does not move.
#[derive(Clone, Copy)]
pub(crate) struct GroupSpan {
    pub root_local_id: u32,
    pub attachment: bool,
    pub radius: f32,
    pub center: [f32; 3],
    start: usize,
    len: usize,
}

#[derive(Default)]
pub(crate) struct StoredScene {
    pub(crate) groups: Arc<Vec<ObjectGroup>>,
    // Allocation and initial viewer delivery both use this stable link order.
    parts: Vec<PreparedPart>,
    by_local_id: HashMap<u32, usize>,
    by_uuid: HashMap<Uuid, u32>,
    /// Group index → member range. Empty groups stay absent.
    spans: Vec<Option<GroupSpan>>,
    /// In-memory hide. The store row stays. A lookup pretends the part is gone.
    removed: Mutex<HashSet<u32>>,
    /// Every part of a group a crossing has taken (`SceneObjectGroup.inTransit`).
    /// A viewer pass drops their queued updates (`LLClientView.cs` 5070) and
    /// backup skips the root. Its own lock: a viewer pass reads it under the
    /// entity-queue lock.
    transit: Mutex<HashSet<u32>>,
    runtime: Mutex<RuntimeObjects>,
    prim_limits: Option<PrimScaleLimits>,
    physics_limits: PhysicsScaleLimits,
    collidable_prims: bool,
    object_cap: ObjectCap,
    /// `GetRootAgentCount() == 0`. The frame sets this before it stamps a change.
    empty_region: AtomicBool,
    /// Scene persistence window, in ticks. Zero is the refill inside `isTimeToPersist`.
    backup_min: AtomicI64,
    backup_max: AtomicI64,
    /// `m_physicalPrim` as of the last count. A rez, a removal or an edit
    /// clears it, and the next read counts again.
    physical_parts: Mutex<Option<u64>>,
    /// `[Startup] physical_prim = false` (`Scene.PhysicalPrims`, `Scene.cs`
    /// 1010). False, the default, lets a flag edit make an actor physical.
    physical_prims_disabled: AtomicBool,
    /// `Scene.m_linksetCapacity`: the configured `[Startup] LinksetPrims`
    /// (`Scene.cs` 1048). Zero, the default, leaves the D42 hard cap as the
    /// only bound a link runs into (Q71).
    linkset_capacity: AtomicU32,
    /// `Permissions.PropagatePermissions()` for a duplicate's inventory, the
    /// region's resolved value: the `propagate_permissions` key under
    /// enforcement, false under bypass, true without the permissions module
    /// (Q71).
    propagate_permissions: AtomicBool,
    /// `Permissions.BypassPermissions()` for the buy's `SetOwner` fold gate
    /// (`SceneObjectGroup.cs` 3934): the module's `m_bypassPermissions`
    /// (`PermissionsModule.cs` 158), true while server-side object
    /// permissions are off, and true with no module at all, where
    /// `Scene.Permissions.BypassPermissions` finds no handler and answers
    /// true (`Scene.Permissions.cs` 221–233). The region resolves the config
    /// and calls [`Self::set_bypass_permissions`] once at startup (Q711).
    bypass_permissions: AtomicBool,
    /// `PermissionsModule.m_allowedScriptEditors == UserSet.Administrators`
    /// (`PermissionsModule.cs` 102, 177-178), the one value `CanEditScript`
    /// tests (1426-1427): an ordinary owner may not toggle a script, only an
    /// administrator may. The region resolves the `allowed_script_editors` key
    /// and calls [`Self::set_script_editors_admins_only`] once at startup
    /// (Q846), as it does for the two above.
    script_editors_admins_only: AtomicBool,
    /// Parts whose actor a flag edit left apart from their flags
    /// ([`Self::track_actor_edits`]).
    actor_overrides: Mutex<ActorOverrides>,
    /// `DateTime.UtcNow` for `HasGroupChanged` and `IsViewerCachable`.
    clock: viewer_cache::Clock,
    /// How many times [`Self::take_copy_prepare`] ran. Test builds only: the
    /// take refusal tests read it to prove a refused call copies no group.
    #[cfg(test)]
    take_prepared: std::sync::atomic::AtomicUsize,
    /// Every forward the Q464 force handlers decided to send to the worker, in
    /// call order ([`ForceForward`]). Test builds only, and behind a lock of its
    /// own rather than the runtime one: the handlers run on the frame thread and
    /// the read-back on the test thread, and the runtime lock is held across the
    /// stored-scene read the same handler makes, so sharing it would nest.
    #[cfg(test)]
    script_force_forwards: Mutex<Vec<ForceForward>>,
    /// What each Q464 seam call answered, in call order ([`ForceSeam`]). Test
    /// builds only, and behind a lock of its own for the reason the record above
    /// gives. One entry per forward the frame went on to hand a worker, so a
    /// handler that stopped calling the seam leaves this short of
    /// `script_force_forwards` and the Q464 replay reads the gap.
    #[cfg(test)]
    script_force_seams: Mutex<Vec<ForceSeam>>,
}

/// One part `GetBoundsRadius` reads. A re-entry enqueues `CancelKill`, so the
/// stored flags are not part of this view.
pub(crate) struct CullMember {
    pub local_id: u32,
    pub uuid: Uuid,
    pub is_root: bool,
}

/// A live linkset in link order, for `CheckGroupsInView`.
pub(crate) struct CullGroup {
    pub root_local_id: u32,
    pub root_uuid: Uuid,
    pub group_position: [f32; 3],
    /// `IsAttachmentCheckFull`'s shape half: primitive pcode and a nonzero state.
    /// The group flag is not in it; see the construction site.
    pub attachment: bool,
    pub physical: bool,
    /// `GetBoundsRadius`, cached at admission.
    pub radius: f32,
    /// `getCenterOffset`, cached at admission.
    pub center: [f32; 3],
    pub members: Vec<CullMember>,
}

/// One part of `GetBoundsRadius`: offset, scale, and whether it is the root.
pub(crate) struct BoundsPart {
    pub offset: [f32; 3],
    pub scale: [f32; 3],
    pub root: bool,
}

/// `GetBoundsRadius` and `getCenterOffset`. The root contributes nothing to
/// the offset sum and still counts in the average. The center is the root
/// position plus that offset rotated by the root rotation.
pub(crate) fn bounds_radius_and_center(
    root_position: [f32; 3],
    root_rotation: [f32; 4],
    parts: &[BoundsPart],
) -> (f32, [f32; 3]) {
    let mut radius = 0.0f32;
    let mut offset = [0.0f32; 3];
    for part in parts {
        let mut part_r = 0.5 * length3(part.scale);
        if !part.root {
            part_r += length3(part.offset);
            offset[0] += part.offset[0];
            offset[1] += part.offset[1];
            offset[2] += part.offset[2];
        }
        if part_r > radius {
            radius = part_r;
        }
    }
    if parts.len() > 1 {
        let count = parts.len() as f32;
        offset[0] /= count;
        offset[1] /= count;
        offset[2] /= count;
    }
    let rotated = rotate_by_quat(offset, root_rotation);
    (
        radius,
        [
            root_position[0] + rotated[0],
            root_position[1] + rotated[1],
            root_position[2] + rotated[2],
        ],
    )
}

fn length3(value: [f32; 3]) -> f32 {
    (value[0] * value[0] + value[1] * value[1] + value[2] * value[2]).sqrt()
}

/// `SceneObjectGroup.GetGeometricCenter` (`SceneObjectGroup.cs`
/// 6481-6502), which `llGetGeometricCenter` reaches through
/// `SceneObjectPart.GetGeometricCenter` (`SceneObjectPart.cs` 2703-2710):
/// the average of every non-root part's offset, the root contributing
/// nothing to the sum and still counting in the divisor, and zero below two
/// parts. Root-relative and unrotated, which is the `getCenterOffset` half
/// of [`bounds_radius_and_center`] before that function turns it by the root
/// rotation and adds the root position. `parts` is the group's live parts,
/// root first; the root is found by local id, as the pin finds it by
/// reference to `RootPart`.
pub(crate) fn geometric_center(parts: &[ObjectPart]) -> [f32; 3] {
    let Some(root_id) = parts.first().map(|root| root.local_id) else {
        return [0.0; 3];
    };
    if parts.len() < 2 {
        return [0.0; 3];
    }
    let mut centre = [0.0f32; 3];
    for part in parts {
        if part.local_id == root_id {
            continue;
        }
        centre[0] += part.offset[0];
        centre[1] += part.offset[1];
        centre[2] += part.offset[2];
    }
    // The pin divides by `parts.Length`, the root included, so the average
    // is over every part and not over the ones it summed.
    let count = parts.len() as f32;
    for value in centre.iter_mut() {
        *value /= count;
    }
    centre
}

/// `SceneObjectGroup.GetBoundingBox` (`SceneObjectGroup.cs` 2461-2526), the
/// box `llGetBoundingBox` answers (`LSLSystemAPI.cs` 11578). A third
/// algorithm beside [`bounds_radius_and_center`]'s sphere and centre and
/// `coalesced`'s world box: it seeds from the root's own half scale,
/// axis-aligned and unrotated, then extends for every other part by that
/// part's offset plus its half scale dotted with the absolute values of its
/// **own** rotation axes — `RotationOffset`, not the world rotation, so a
/// linkset is measured in the root's frame and the root's rotation never
/// enters. `ObjectPart`'s offset, scale and rotation are the pin's
/// `OffsetPosition`, `Scale` and `RotationOffset`, and the axes are
/// `Matrix4.CreateFromQuaternion`'s `AtAxis`, `LeftAxis` and `UpAxis` as
/// [`crate::inventory_rez::matrix_axes`] reads them, the same three
/// `GetAxisAlignedBoundingBoxRaw` uses. `parts` is the group's live parts,
/// root first.
pub(crate) fn group_bounding_box(root: &ObjectPart, parts: &[ObjectPart]) -> ([f32; 3], [f32; 3]) {
    let root_half = [
        root.shape.scale[0] * 0.5,
        root.shape.scale[1] * 0.5,
        root.shape.scale[2] * 0.5,
    ];
    let mut low = [-root_half[0], -root_half[1], -root_half[2]];
    let mut high = root_half;
    for part in parts {
        if part.local_id == root.local_id {
            continue;
        }
        let half = [
            part.shape.scale[0] * 0.5,
            part.shape.scale[1] * 0.5,
            part.shape.scale[2] * 0.5,
        ];
        for (index, axis) in crate::inventory_rez::matrix_axes(part.rotation)
            .into_iter()
            .enumerate()
        {
            let extent =
                axis[0].abs() * half[0] + axis[1].abs() * half[1] + axis[2].abs() * half[2];
            let centre = part.offset[index];
            if centre - extent < low[index] {
                low[index] = centre - extent;
            }
            if centre + extent > high[index] {
                high[index] = centre + extent;
            }
        }
    }
    (low, high)
}

/// .NET's `Math.Min` for floats, as the pin's two factor folds read it
/// (Q498). The probe is committed: `tools/scale-fold-oracle` transcribes
/// the pin's two fold expressions, hard-checks the runtime, reproduces
/// the recording's eight fold answers bit for bit, and then prints the
/// corners below (`dotnet run --project tools/scale-fold-oracle --
/// fixtures/script-oracle`). Probed on .NET 10.0.14 — the runtime the
/// script oracle builds against — on 14 December 2026, and in agreement
/// with Q345's probe of the two zeros (`docs/found/Q345.md`) and with
/// `vehicle_math`'s `dotnet_min_f`: a NaN operand passes through with its
/// payload and its sign, the first NaN argument answering when both are
/// NaN; a min of two zeros answers `-0` when either argument carries the
/// negative sign and `+0` only when both are `+0`; otherwise the smaller.
/// It is not IEEE `minNum`, which answers the non-NaN operand, and not
/// Rust's `min`, which answers the non-NaN operand too — the zero-tie
/// `-0` alone the two share (probed: Rust 1.100.0's `min` answers `-0`
/// for both zero orders). The folds below keep the pin's own argument
/// order regardless.
fn net_min(a: f32, b: f32) -> f32 {
    if a.is_nan() {
        return a;
    }
    if b.is_nan() {
        return b;
    }
    if a == 0.0 && b == 0.0 {
        return if a.is_sign_negative() || b.is_sign_negative() {
            -0.0
        } else {
            0.0
        };
    }
    if a < b { a } else { b }
}

/// `(float)Math.Round(value, 5)` (`LSLSystemAPI.cs` 2090 and 2108 at Pin10,
/// Q498): the float widens to the double .NET rounds, to the nearest value
/// at five decimal places with ties to even — .NET's default
/// `MidpointRounding.ToEven` — and the double casts back. A NaN and an
/// infinity pass through, as `Math.Round` answers them. The scaled product
/// of the pin's own shape; no recorded value lands on a tie, so the tie rule
/// and the scale-then-round error both stay unreachable from a recording
/// (`docs/found/Q498.md`) — the unit test pins the tie rule directly instead,
/// with probe-confirmed ties (0.015625 → 0.01562, -0.015625 → -0.01562).
fn round5(value: f32) -> f32 {
    let wide = f64::from(value);
    if wide.is_nan() || wide.is_infinite() {
        return value;
    }
    let scaled = wide * 1e5;
    let rounded = scaled.round_ties_even();
    let unscaled = rounded / 1e5;
    unscaled as f32
}

/// The pin's `llGetMaxScaleFactor` fold (`LSLSystemAPI.cs` 2077-2091 at
/// Pin10, Q498): the smallest maximum factor `llScaleByFactor` could use —
/// `64 / axis` folded over every part with [`net_min`], the pin's own nesting
/// — and the fold rounded to five places. The untouched maximum is the
/// sentinel: a group whose every axis is zero divides to infinity, which
/// `Math.Min` never takes below `float.MaxValue`, and the pin answers 1. A
/// NaN axis divides to NaN, which [`net_min`] passes through, so the
/// part's fold — and with it the answer — is NaN, exactly as the probe of
/// the pin's own fold expression answers; the sentinel survives only while
/// the fold stays at `float.MaxValue`, and NaN never does.
pub(crate) fn max_scale_factor(parts: &[ObjectPart]) -> f32 {
    let mut max_factor = f32::MAX;
    for part in parts {
        let scale = part.shape.scale;
        let fx = 64.0 / scale[0];
        let fy = 64.0 / scale[1];
        let fz = 64.0 / scale[2];
        let part_min = net_min(fx, net_min(fy, fz));
        max_factor = net_min(max_factor, part_min);
    }
    if max_factor == f32::MAX {
        1.0
    } else {
        round5(max_factor)
    }
}

/// The pin's `llGetMinScaleFactor` fold (`LSLSystemAPI.cs` 2092-2109 at
/// Pin10, Q498): the smallest factor `llScaleByFactor` could use before some
/// axis drops under 0.01 — `axis / 0.01` folded over every part with
/// [`net_min`], and the fold's reciprocal rounded to five places. The
/// untouched maximum, and any fold at or below zero — a zero or negative axis
/// lands there — answer 1, as the pin's guard does; a NaN axis folds to NaN
/// through [`net_min`], passes the guard (both of its tests are false) and
/// answers the rounded reciprocal's NaN, exactly as the probe of the pin's
/// own fold expression answers.
pub(crate) fn min_scale_factor(parts: &[ObjectPart]) -> f32 {
    let mut min_factor = f32::MAX;
    for part in parts {
        let scale = part.shape.scale;
        let fx = scale[0] / 0.01;
        let fy = scale[1] / 0.01;
        let fz = scale[2] / 0.01;
        let part_min = net_min(fx, net_min(fy, fz));
        min_factor = net_min(min_factor, part_min);
    }
    if min_factor == f32::MAX || min_factor <= 0.0 {
        1.0
    } else {
        round5(1.0 / min_factor)
    }
}

fn group_spans(groups: &[ObjectGroup], parts: &[PreparedPart]) -> Vec<Option<GroupSpan>> {
    let mut spans = vec![None; groups.len()];
    let mut index = 0;
    while index < parts.len() {
        let group_index = parts[index].group;
        let start = index;
        while index < parts.len() && parts[index].group == group_index {
            index += 1;
        }
        let Some(group) = groups.get(group_index) else {
            continue;
        };
        let Some(root) = group.parts.first() else {
            continue;
        };
        let slice = &parts[start..index];
        let bounds: Vec<BoundsPart> = slice
            .iter()
            .filter_map(|prepared| {
                let part = group.parts.get(prepared.part)?;
                Some(BoundsPart {
                    offset: part.offset,
                    scale: part.shape.scale,
                    root: prepared.part == 0,
                })
            })
            .collect();
        let (radius, center) =
            bounds_radius_and_center(root.group_position, root.rotation, &bounds);
        spans[group_index] = Some(GroupSpan {
            root_local_id: root.local_id,
            attachment: root.shape.pcode == 9 && root.shape.state != 0,
            radius,
            center,
            start,
            len: slice.len(),
        });
    }
    spans
}

/// One script field write, as the pin's `Prim*` helpers and sit-flag setter
/// leave it (Q506). The float text's cut to the 254-byte cap (the
/// `osUTF8(254)` the setter builds) happens in [`StoredScene::apply_script_field`];
/// the color arrives packed as the ARGB `SetText` computes, because its clamp
/// and packing are `PrimSetText`'s and `SetText`'s argument work, not the
/// stored field's.
pub(crate) enum ScriptFieldEdit {
    /// `PrimSetText` + `SceneObjectPart.SetText`: the floating text and its
    /// ARGB color.
    Text { text: String, color: u32 },
    /// `llSetTouchText`: the context-menu touch label.
    TouchText { text: String },
    /// `llSetObjectName` (Q495): the part's name, already cut by the pin's
    /// `CapPrimName` (`LSLSystemAPI.cs` 1821-1825) to 63 UTF-16 units before it
    /// reaches here. `SceneObjectPart.Name`'s setter (`SceneObjectPart.cs`
    /// 699-718) stores that value **uncapped** in `osUTF8LargeName`, the field
    /// its getter at 697 serves, and keeps a second 63-unit copy in
    /// `osUTF8Name`; Ferroan's stored `name` is the large field, cut only when
    /// the property block is encoded (`object_properties.rs`), so no cut runs
    /// here and the caller's cap is the whole of it.
    Name { name: String },
    /// `llSetObjectDesc` (Q495): the part's description, handed over as the
    /// script wrote it and cut here. `SceneObjectPart.Description`'s setter
    /// (`SceneObjectPart.cs` 1156-1157) applies `osUTF8(value, 127)` for every
    /// writer, so this is the row's one description bound; the LSL body's
    /// `CapPrimDesc` (`LSLSystemAPI.cs` 1832-1840) is the same 127 UTF-8 bytes
    /// with a split character dropped whole, and a handler applying it too —
    /// one that does not report, which is the shape this handler carried before
    /// the cut moved here — would leave the value inside this bound and the
    /// truncation unreported. An empty one is stored as the pin stores null and
    /// read back as the empty string.
    Description { desc: String },
    /// `llSetSitText`: the context-menu sit label.
    SitText { text: String },
    /// `PrimSetClickAction`, the PAY fallback already applied by the frame
    /// (Ferroan has no declared-event mask to check).
    ClickAction { action: u8 },
    /// `AddNewParticleSystem`'s bytes — or the empty vector
    /// `RemoveParticleSystem` stores for the empty rules list.
    Particles { blob: Vec<u8> },
    /// `PartSetSitFlags`: the two property bits and the stored mask.
    SitFlags { flags: i32 },
    /// `PRIM_ALLOW_UNSIT` (Q504): `SceneObjectPart.AllowUnsit`'s setter
    /// (`SceneObjectPart.cs` 1435-1445 at Pin10 7dbaf74dd6), which stores the
    /// bit and marks the group changed and runs nothing else - no schedule and
    /// no properties push - so the bit reaches a viewer with the next full
    /// update the object gets for another reason. The same property
    /// `llSetLinkSitFlags`'s [`ScriptFieldEdit::SitFlags`] writes and the
    /// region's sit path reads; there is no second store.
    AllowUnsit { on: bool },
    /// `PRIM_SCRIPTED_SIT_ONLY` (Q504): `SceneObjectPart.ScriptedSitOnly`'s
    /// setter (`SceneObjectPart.cs` 1457-1467), the allow-unsit property's
    /// twin - stores, marks the group, schedules nothing.
    ScriptedSitOnly { on: bool },
    /// `PrimSetSitTarget` (Q479, `LSLSystemAPI.cs` 4058-4068): the part's sit
    /// target as `SceneObjectPart.SetSitTarget` (`SceneObjectPart.cs`
    /// 211-216) leaves it — the active flag, the offset and the rotation, the
    /// three fields that setter writes and nothing else. The callers
    /// (`llSitTarget` and `llLinkSitTarget`'s frame handlers) hold the offset
    /// to SL's [-300, 300] m on each axis and normalise the rotation
    /// (`NormalizedRot`, `LSLSystemAPI.cs` 2028-2032: its own test at 2031
    /// reads a length under 1e-6 — zero included — or a NaN one as identity)
    /// before the edit arrives, and pass the zero offset with the identity
    /// rotation for a removed target, as the pin's
    /// inactive branch does. The mark and the one scheduled full update are the
    /// pin's `HasGroupChanged` and `ScheduleFullUpdate` (4066-4067).
    ///
    /// `PRIM_SIT_TARGET` (Q504) writes the same three fields through this one
    /// arm, over the same `SetSitTarget` (211-216) and the clamp and
    /// `NormalizedRot` (2028-2032) `PrimSetSitTarget` runs first (4061-4063),
    /// and a `false` state arrives with the zero offset and the identity
    /// rotation its else branch substitutes (4064-4065).
    /// The state is one boolean where the pin keeps a `bool?`: `SetSitTarget`
    /// always assigns it explicitly, so the read (`IsSitTargetSet`, 159-172)
    /// never reaches its derive-from-offset branch on this path, and the derive
    /// is what a part loaded without the column answers.
    SitTarget {
        active: bool,
        offset: [f32; 3],
        rotation: [f32; 4],
    },
    /// `PRIM_COLLISION_SOUND` (Q504): the part's `CollisionSound` and
    /// `CollisionSoundVolume`, as `PrimSetCollisionSound` (`LSLSystemAPI.cs`
    /// 9875-9904 at Pin10 7dbaf74dd6) leaves them through the two setters at
    /// `SceneObjectPart.cs` 1693-1728. `sound` is the key the caller resolved —
    /// the empty string's `invalidCollisionSoundUUID`, a parsed key, or a
    /// sound item's asset id from the addressed part's own task inventory — and
    /// the volume is already clamped to SL's 0.0-1.0. The setter derives
    /// `CollisionSoundType` from the key alone (1702-1707: `-1` for the
    /// all-ones key, `0` for the zero key, `1` for any other), so the type is
    /// not carried and the arm recomputes it; `CollisionSoundVolume`'s setter
    /// stores `0.0f` for any volume that fails `value >= 0` (1721-1724), and the
    /// clamp above it does **not** make that branch unreachable. .NET's
    /// `Math.Clamp` compares with the operators, so the NaN `llSqrt(-1.0)`
    /// produces passes it exactly as it passes `PrimSetDamage`'s clamp (9877,
    /// which this row's `dm-nan` case measures against the pin), and a NaN fails
    /// `>= 0` in C# and in Rust alike and stores `0.0` in both. A finite negative
    /// the clamp does refuse, so the arm keeps the branch for the NaN and not for
    /// the negative, and `the_collision_sound_write_derives_the_type_and_guards_the_volume`
    /// holds both. The pin's
    /// `aggregateScriptEvents()` (5451-5502) rebuilds the part's script-event
    /// mask and schedules one full update for a **child**; Ferroan carries no
    /// declared-event mask, so that half is not here, and the arm carries the
    /// group mark the two setters set on a real change plus the child's one CRC
    /// step, which the pin's child branch takes unconditionally (Q504's review).
    CollisionSound { sound: Uuid, volume: f32 },
    /// `SoundModule.LoopSound` (`SoundModule.cs` 338–342, 360–364): the part's
    /// `Sound`, `SoundGain` and `SoundFlags`, and its `SoundRadius` when the
    /// pin wrote `MaxDistance` back over a zero. `radius` is `None` when the
    /// part's radius was not zero and the pin left it standing.
    ///
    /// The gain arrives already as the `double` the pin stores — `LoopSound`
    /// clamps nothing — and the flags are the word [`crate::sound`] built from
    /// the pin's own enum.
    Sound {
        sound: Uuid,
        gain: f64,
        flags: u8,
        radius: Option<f64>,
    },
    /// `llSetStatus`'s `STATUS_CAST_SHADOWS` bit (Q469): the host part's own
    /// `AddFlag`/`RemFlag` (`SceneObjectPart.cs` 2158-2168 and 3207-3210),
    /// which stores the bit and runs nothing else - no group mark and no
    /// schedule, so the bit reaches a viewer with the next full update the
    /// object gets for another reason.
    CastShadows { on: bool },
    /// `llSetStatus`'s two grab bits (Q469): the host part's `BlockGrab`
    /// (`SceneObjectPart.cs` 226, a plain property), which either bit writes
    /// and both reads (`LSLSystemAPI.cs` 2477-2478 and 2529-2531).
    BlockGrab { on: bool },
    /// `llSetStatus`'s `STATUS_DIE_AT_EDGE` bit (Q469), as `SetDieAtEdge`
    /// (`SceneObjectPart.cs` 3781-3789) writes it: the ROOT part's field, and
    /// the group's `DieAtVoidEdge` cleared when the bit goes off (3787-3788).
    /// Ferroan's group carries no `DieAtVoidEdge` - the region's edge machinery
    /// is not this row's - so neither half of the pair is carried: the write
    /// clears nothing, and the read (`GetDieAtEdge`, 2595-2602, whose answer at
    /// 2601 ORs the group's flag with the root's) answers the root's field
    /// alone. [D-Q469-the-group-void-edge-flag-is-not-carried](../../../docs/decisions/D-Q469-the-group-void-edge-flag-is-not-carried.md)
    /// records it; Q450b's row met the same missing field from the rez side.
    DieAtEdge { on: bool },
    /// `llSetStatus`'s `STATUS_RETURN_AT_EDGE` bit (Q469), as
    /// `SetReturnAtEdge` (`SceneObjectPart.cs` 2612-2618) writes the ROOT
    /// part's field.
    ReturnAtEdge { on: bool },
    /// `llSetStatus`'s `STATUS_SANDBOX` bit (Q469), as `SetStatusSandbox`
    /// (`SceneObjectPart.cs` 2620-2626) writes the ROOT part's field and
    /// snapshots `StatusSandboxPos` from the root's position (2624). The
    /// snapshot is the sandbox module's 10 m leash anchor and no store carries
    /// it, so this row keeps the flag alone and
    /// [D-Q469-the-sandbox-position-snapshot-is-not-taken](../../../docs/decisions/D-Q469-the-sandbox-position-snapshot-is-not-taken.md)
    /// records it, with the pin's three readers of the anchor.
    StatusSandbox { on: bool },
    /// `llSetStatus`'s three axis bits (Q469), as
    /// `SceneObjectGroup.SetAxisRotation` (`SceneObjectGroup.cs` 6212-6247)
    /// leaves the ROOT part's `RotationAxisLocks` byte: the bits the word
    /// named set when the axes lock and cleared when they are free
    /// (`rotate10 == 0` is the lock), the other bits standing.
    AxisLocks { axes: u8, locked: bool },
    /// `llCollisionFilter` (Q469): the host part's packed filter, as
    /// `SetCollisionFilter` (`SceneObjectPart.cs` 2787-2815) writes it through
    /// [`crate::collision_filter::pack`]. The name arrives folded and the id
    /// as the text the LSL body resolved, both as `LSLSystemAPI.cs`
    /// 11338-11347 hands them over. The name is stored uncut, as the pin stores
    /// it, and is the one script text in this match with no field limit:
    /// [D-Q469-the-collision-filter-name-is-not-cut](../../../docs/decisions/D-Q469-the-collision-filter-name-is-not-cut.md)
    /// records why, and where the two bounds that do apply to it live.
    CollisionFilter {
        access: bool,
        name: String,
        id: String,
    },
    /// `llPassCollisions` (Q469): the host part's `PassCollisions`
    /// (`SceneObjectPart.cs` 737-750), whose setter marks the group changed on
    /// a real change and schedules nothing. The collision door reads it
    /// (`SendCollisionEvent`, 2937-2961).
    PassCollisions { on: bool },
    /// `llSetPhysicsMaterial` (Q469): the host part's four material fields, as
    /// `PrimSetPhysicsMaterial` (`LSLSystemAPI.cs` 2656-2669) and
    /// `UpdateExtraPhysics` (`SceneObjectPart.cs` 4902-4922) leave them - the
    /// mask's bits pick the values, the shape holds, and each setter ignores a
    /// value outside its own range without storing it (1978-2068). Every field
    /// that changes marks the group and schedules one full update. Each setter
    /// pushes the value it stored to the part's `PhysActor` when the part has
    /// one, and an admitted part has none, so nothing is pushed here;
    /// [D-Q469-the-phy-sleep-and-the-actor-pushes-are-not-carried](../../../docs/decisions/D-Q469-the-phy-sleep-and-the-actor-pushes-are-not-carried.md)
    /// records that and the `PhySleep` the pin runs after an accepted write.
    PhysicsMaterial {
        mask: i32,
        gravity: f32,
        restitution: f32,
        friction: f32,
        density: f32,
    },
    /// `PRIM_PHYSICS_SHAPE_TYPE` (Q504): `PrimSetPhysicsShapeType`
    /// (`LSLSystemAPI.cs` 7643-7654 at Pin10 7dbaf74dd6), which assigns
    /// `part.PhysicsShapeType`, marks the group and runs
    /// `SendPropertiesToAllClients` - no `ScheduleFullUpdate`, so no CRC step.
    /// The type arrives already narrowed to the pin's three admitted values and
    /// past its two refusals (the root's `PRIM_PHYSICS_SHAPE_NONE`, and a type
    /// the part already carries, which marks and pushes nothing); the arm
    /// carries the last of those, because the pin's early return at 7650 runs
    /// before both and so leaves the write with nothing to report.
    ///
    /// The scene's setter rebuilds or drops the prim's physics actor, which is
    /// the physics row's (D147) as it is for the flag writes above; what this
    /// carries is the stored byte and the properties reply that takes it to a
    /// viewer.
    PhysicsShapeType { shape: u8 },
    /// `llSetCameraEyeOffset` (Q480d): `SceneObjectPart.SetCameraEyeOffset`
    /// (`SceneObjectPart.cs` 5509-5512 at Pin10 7dbaf74dd6), which assigns
    /// `m_cameraEyeOffset` and nothing else. The pin's body
    /// (`LSLSystemAPI.cs` 3627-3630) is that one call, so the write carries no
    /// CRC step, pushes no properties and marks the group nothing. The value
    /// arrives as the LSL vector is — no clamp and no finiteness test, because
    /// the setter runs neither — and reaches a viewer through the sit response
    /// (`ScenePresence.cs` 3530-3531, 3556-3558) and the part's own columns
    /// (`PGSQLSimulationData.cs` 1901-1903).
    CameraEye { eye: [f32; 3] },
    /// `llSetCameraAtOffset` (Q480d): `SceneObjectPart.SetCameraAtOffset`
    /// (`SceneObjectPart.cs` 5504-5507), the eye offset's twin — `m_cameraAtOffset`
    /// and nothing else (`LSLSystemAPI.cs` 3632-3635), so the same three
    /// empties and the same two readers (`ScenePresence.cs` 3530, 3556-3558;
    /// `PGSQLSimulationData.cs` 1905-1907).
    CameraAt { at: [f32; 3] },
    /// `llForceMouselook` (Q480d): `SceneObjectPart.SetForceMouselook`
    /// (`SceneObjectPart.cs` 5514-5517), which assigns `m_forceMouselook` and
    /// nothing else. The pin's body (`LSLSystemAPI.cs` 3691-3694) is
    /// `m_host.SetForceMouselook(mouselook != 0)`, so the caller hands over the
    /// comparison's result and every non-zero integer, negative ones included,
    /// stores true. The column is `PGSQLSimulationData.cs` 1909-1912 and the
    /// sit response reads it at `ScenePresence.cs` 3533 and 3556-3558.
    ForceMouselook { on: bool },
    /// `llSetVelocity` (Q465): `SceneObjectPart.Velocity`'s setter
    /// (`SceneObjectPart.cs` 1062-1072 at Pin10 7dbaf74dd6), which assigns
    /// `m_velocity` and writes the actor only while its actor is physical. The
    /// caller — `frame/scene_velocity_mass.rs` — has already run the pin's
    /// five `SetVelocity` guards (2241-2260) and its
    /// `Util.IsNanOrInfinity` replacement, so the value arrives finite, turned
    /// into the frame the call asked for, and aimed at the group's root. The
    /// setter marks the group nothing and schedules nothing, so this carries
    /// the same three empties as Q480d's plain part writes. The column is
    /// `VelocityX`/`VelocityY`/`VelocityZ` and the outbound encoders read it
    /// (`prim_update.rs` 234-236, `terse.rs` 462, `xml.rs` 412,
    /// `persist_pgsql.rs` 350).
    Velocity { velocity: [f32; 3] },
    /// `llSetAngularVelocity` (Q465): `SceneObjectPart.AngularVelocity`'s
    /// setter (`SceneObjectPart.cs` 1108-1120), the velocity setter's twin
    /// with the actor write narrowed to the root — `actor != null &&
    /// actor.IsPhysical && ParentGroup.RootPart == this` — which the caller's
    /// guard already holds, since it aims at the root. Same three empties, and
    /// the same two readers as its twin — `xml.rs` 413's `AngularVelocity`
    /// element and `persist_pgsql.rs` 353-355's three bindings.
    AngularVelocity { angular: [f32; 3] },
    /// `osSetSitActiveRange` and `osSetLinkSitActiveRange` (Q542, P4.G21.3): the
    /// addressed part's `SitActiveRange`, a plain auto-property
    /// (`SceneObjectPart.cs` 1469 at Pin10 7dbaf74dd6) with no setter body, no
    /// schedule, no properties and no packet, which is why this arm carries no
    /// CRC step and pushes nothing. Both API bodies
    /// (`LSLSystemAPI.cs` 12843-12848 and 12851-12859) compare the field first
    /// and mark the group only where the two differ, so the comparison runs here
    /// as [`ScriptFieldEdit::PassCollisions`]' does and the mark follows it; the
    /// link form's one `changed` flag over the whole selection lands the same
    /// way, because [`StoredScene::stamp_changed`] keeps the first dirty
    /// timestamp and a per-part mark on one root is that mark. The `if (v > 128f)
    /// v = 128f;` cap belongs to the API body and not to the field, so the frame
    /// handler runs it and this stores what it is given. The readers are the sit
    /// decision (`ScenePresence.cs` 3489-3498, which refuses a negative range
    /// outright and applies its distance test only above `1e-5f`) and
    /// `osGetSitActiveRange` (14162), which answers the `0f` a part no writer
    /// touched carries.
    SitActiveRange { range: f32 },
    /// `osSetStandTarget` and `osSetLinkStandTarget` (Q542): the addressed part's
    /// `StandOffset`, the other plain auto-property (`SceneObjectPart.cs` 1470),
    /// with no bound at all — the pin leaves the question open in a
    /// `// todo add limits ?` comment on both its own bodies
    /// (`OSSL_Api.cs` 6140 and 6149) — so a NaN or an infinity lands in the part
    /// as it does in the two camera offsets above. Both API bodies write first
    /// and compare after (`LSLSystemAPI.cs` 12865-12867 and 12876-12878): the
    /// assignment runs unconditionally and only the group mark reads
    /// `!old.ApproxEquals(v)`. This arm compares the three components exactly,
    /// which agrees with `ApproxEquals` on a NaN and differs inside its
    /// tolerance; [docs/found/Q542.md](../../../docs/found/Q542.md) records the
    /// gap. The reader is the stand pose, which tests the offset against the
    /// origin before it poses anybody standing
    /// (`crate::sit::stand_pose`), and `osGetStandTarget` (14173).
    StandOffset { offset: [f32; 3] },
}

/// What one script field write did: the `ScheduleFullUpdate` counts as CRC
/// steps and the `SendPropertiesToAllClients` parts. Empty when the part was
/// gone or hidden — the pin's null host runs nothing.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct ScriptWriteEffect {
    /// `(local id, ScheduleFullUpdate increments)` — the frame offers a full
    /// update where the count is non-zero, as `offer_flag_effect` does for
    /// the flag path.
    pub crc_delta: Vec<(u32, u32)>,
    /// Parts whose `SendPropertiesToAllClients` runs (the two labels).
    pub properties: Vec<u32>,
}

impl ScriptWriteEffect {
    fn none() -> Self {
        Self {
            crc_delta: Vec::new(),
            properties: Vec::new(),
        }
    }
}

/// The part state Q506's replay test reads back through the frame: the fields
/// the recording compares, with the sit flags computed as `llGetLinkSitFlags`
/// would answer them.
#[cfg(test)]
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct PartState {
    pub text: Vec<u8>,
    pub color: u32,
    pub touch_name: Vec<u8>,
    pub sit_name: Vec<u8>,
    pub click_action: u8,
    pub particles: Vec<u8>,
    /// The part's texture-animation blob (Q432d's worked example, Q500's
    /// row): the 16 bytes the pin's `AddTextureAnimation` stores, empty
    /// when the mode is `ANIM_OFF` — the recording reads the pin's own
    /// `TextureAnimation` property, the replay this.
    pub texture_animation: Vec<u8>,
    pub allow_unsit: bool,
    pub scripted_sit_only: bool,
    pub sit_flags_stored: i32,
    pub sit_target_active: bool,
    pub sit_flags: i32,
    /// The live wire CRC — the pin's `PseudoCRC` counterpart, advanced by
    /// every scheduled full update (`ScheduleFullUpdate` 3402-3408 counts
    /// them; `revise_steps` carries the same steps here). `None` when the
    /// part's update block could not be built, which no recording section
    /// produces.
    pub crc: Option<u32>,
}

/// The rotation, spin and look-at state Q467's replay test reads back through
/// the frame: the fields the recording compares — the stored rotation bits,
/// the stored angular velocity bits and the addressed part's look-at arm,
/// which a child answers as the defaults, as the pin's `TryGetLookAt` does for
/// the part itself (770-776). Tests only.
#[cfg(test)]
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct PartLookAtState {
    pub rotation: [f32; 4],
    pub angular_velocity: [f32; 3],
    pub look_at: LookAtArm,
}

/// The status, volume-detect, material, collision-filter and pass-collisions
/// state Q469's replay test reads back through the frame: the fields the
/// recording's `flags`, `status`, `filter`, `pass` and `material` lines
/// compare, read off the live part the way the pin's own reads answer them.
/// Tests only.
#[cfg(test)]
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct PartStatusState {
    /// The stored flag word, as the recording's `flags` line's bits are read
    /// from it.
    pub flags: u32,
    pub physics: bool,
    pub phantom: bool,
    pub volume_detect: bool,
    pub cast_shadows: bool,
    pub block_grab: bool,
    pub die_at_edge: bool,
    pub return_at_edge: bool,
    pub status_sandbox: bool,
    pub axis_locks: u8,
    pub pass_collisions: bool,
    pub collision_filter_type: i32,
    pub collision_filter_name: String,
    pub gravity_modifier: f32,
    pub restitution: f32,
    pub friction: f32,
    pub density: f32,
}

/// The three part-camera fields Q480d's replay reads back through the frame:
/// `ObjectPart.camera_eye`, `camera_at` and `force_mouselook`
/// (`objects.rs` 228-230), the stored counterparts of the pin's
/// `m_cameraEyeOffset`, `m_cameraAtOffset` and `m_forceMouselook`
/// (`SceneObjectPart.cs` 418-420 at Pin10 7dbaf74dd6). No LSL function reads
/// any of the three back — the pin's only readers are the sit response
/// (`ScenePresence.cs` 3530-3533, 3556-3558) and the part's own columns
/// (`PGSQLSimulationData.cs` 1901-1912) — so the recording cannot carry a
/// value and the replay compares these. Tests only.
#[cfg(test)]
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct PartCameraState {
    pub camera_eye: [f32; 3],
    pub camera_at: [f32; 3],
    pub force_mouselook: bool,
}

// The Q440 linkset data figures: the pin's answer codes and event actions,
// and the two answers the frame's handlers read. They sit at module scope
// because an `impl` block holds no types; the five methods that produce
// them are `StoredScene`'s Q440 block below.

/// The pin's `ScriptBaseClass.LINKSETDATA_*` answer codes
/// (`LSL_Constants.cs` 1152-1157), which the Phlox extensions map the
/// store's native answers onto (`LinksetDataPhloxExtensions.cs` 40-66).
const LINKSETDATA_OK: i32 = 0;
const LINKSETDATA_EMEMORY: i32 = 1;
const LINKSETDATA_ENOKEY: i32 = 2;
const LINKSETDATA_EPROTECTED: i32 = 3;
const LINKSETDATA_NOTFOUND: i32 = 4;
const LINKSETDATA_NOUPDATE: i32 = 5;

/// The pin's `LINKSETDATA_RESET`/`UPDATE`/`DELETE` event actions
/// (`LSL_Constants.cs` 1147-1149). The fourth, `MULTIDELETE` (3), is
/// Q442's and no body here posts it.
const LINKSETDATA_EVENT_RESET: i32 = 0;
const LINKSETDATA_EVENT_UPDATE: i32 = 1;
const LINKSETDATA_EVENT_DELETE: i32 = 2;

/// The `linkset_data` post a successful write or reset leaves for the
/// frame's fan-out (Q440): the group's root the event walks from, and
/// the action the pin's `PostLinksetData` (17147-17154) carries.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct LinksetPost {
    /// The group's root local id, the address the fan-out walks from.
    pub root: u32,
    /// The store action: 0 a reset, 1 an update, 2 a delete.
    pub action: i32,
}

/// The answer of one `llLinksetDataWrite` (17156-17183 at Pin10): the
/// code the LSL call answers and the post the pin made when that code
/// was 0.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct LinksetWriteAnswer {
    /// The code the call answers, one of the pin's `LINKSETDATA_*`.
    pub code: i32,
    /// [`None`] unless the answer was `LINKSETDATA_OK`, in which case
    /// the post carries the action the pin posted with it: 1 an update
    /// with the written value, 2 a delete with the empty value.
    pub posted: Option<LinksetPost>,
}

impl StoredScene {
    pub(crate) fn admit(
        mut groups: Arc<Vec<ObjectGroup>>,
        limits: Option<PrimScaleLimits>,
        physics: PhysicsScaleLimits,
        collidable_prims: bool,
        compress: bool,
        mut allocate: impl FnMut() -> u32,
    ) -> Self {
        let mut parts = Vec::new();
        let mut by_local_id = HashMap::new();
        let mut by_uuid = HashMap::new();
        let mut link_order = Vec::new();
        for (group_index, group) in Arc::make_mut(&mut groups).iter_mut().enumerate() {
            // `IsAttachmentCheckFull()`'s flag half is false here: a group
            // admitted from storage has no `m_isAttachment` yet, and the registry
            // this would read is built after `admit` (Q571a). The shape half is
            // inside `viewer_cachable`. P2.13f's crossing receiver is the path
            // that seats a restored group and will pass the live fact.
            let cachable = crate::compressed_update::viewer_cachable(group, false);
            let Some((root, children)) = group.parts.split_first() else {
                continue;
            };
            let permissions = LinksetUpdateFlags::from_parts(root, children);
            // IsAttachmentCheckFull recognizes a stored primitive with a nonzero
            // attachment state. Vegetation uses State to identify its species.
            let attachment = root.shape.pcode == 9 && root.shape.state != 0;
            let root_flags = root.flags;
            let physical_root = collidable_prims
                && root_flags & PHYSICS != 0
                && root.shape.path_curve != FLEXIBLE
                && !attachment;
            let root_id = allocate();
            let mut full = FULL_UPDATE;
            // PartsInLinkOrder keeps the root first and breaks ties by storage
            // order. The store-facing group retains its original array.
            link_order.clear();
            link_order.extend(0..group.parts.len());
            link_order.sort_by_key(|&index| (index != 0, group.parts[index].link_num));
            for &index in &link_order {
                let part = &mut group.parts[index];
                // ClampPrimSize, when enabled, clamps every part to the nonphysical
                // limits. AttachToScene then ClampScales each part that would get an actor.
                if let Some(limits) = limits {
                    limits.apply(&mut part.shape.scale);
                }
                clamp_actor_scale(
                    part,
                    index == 0,
                    root_flags,
                    attachment,
                    collidable_prims,
                    physics,
                );
                let (mesh_flags, probe) =
                    crate::xml::shape_update_entries(&part.shape.extra_params);
                if index == 0 {
                    part.local_id = root_id;
                    part.parent_id = 0;
                    if mesh_flags {
                        full = FULL_UPDATE_WITH_ANIM;
                    }
                } else {
                    part.local_id = allocate();
                    part.parent_id = root_id;
                }
                let overrides = part
                    .shape
                    .materials
                    .as_ref()
                    .and_then(|m| m.overrides.as_ref())
                    .is_some_and(|entries| !entries.is_empty());
                let update_flags = if part.animations.is_some() {
                    full
                } else {
                    FULL_UPDATE
                };
                let flags = if overrides && !probe {
                    update_flags | MATERIAL_OVR
                } else {
                    update_flags
                };
                let update = Arc::new(StoredPrimUpdate::from_stored_part(
                    part,
                    &permissions,
                    part.local_id,
                    root_id,
                    compress,
                    compress && cachable,
                    // A group admitted from storage has no `m_isAttachment`: the
                    // registry this reads is built after `admit`, and nothing
                    // marks a restored group until the attach writer does
                    // (Q571a). P2.13f's crossing receiver is the path that will
                    // seat a restored group, and it will pass the live fact.
                    None,
                ));
                let snapshot = Arc::new(part.clone());
                by_uuid.insert(part.uuid, part.local_id);
                by_local_id.insert(part.local_id, parts.len());
                parts.push(PreparedPart {
                    group: group_index,
                    part: index,
                    flags,
                    physical_root,
                    update,
                    snapshot,
                });
            }
        }
        let spans = group_spans(&groups, &parts);
        let scene = Self {
            groups,
            parts,
            by_local_id,
            by_uuid,
            spans,
            removed: Mutex::new(HashSet::new()),
            transit: Mutex::new(HashSet::new()),
            runtime: Mutex::new(RuntimeObjects::default()),
            prim_limits: limits,
            physics_limits: physics,
            collidable_prims,
            object_cap: ObjectCap::default(),
            empty_region: AtomicBool::new(false),
            backup_min: AtomicI64::new(0),
            backup_max: AtomicI64::new(0),
            physical_parts: Mutex::new(None),
            physical_prims_disabled: AtomicBool::new(false),
            linkset_capacity: AtomicU32::new(0),
            propagate_permissions: AtomicBool::new(true),
            bypass_permissions: AtomicBool::new(true),
            script_editors_admins_only: AtomicBool::new(false),
            actor_overrides: Mutex::new(ActorOverrides::default()),
            clock: viewer_cache::Clock::default(),
            #[cfg(test)]
            take_prepared: std::sync::atomic::AtomicUsize::new(0),
            #[cfg(test)]
            script_force_forwards: Mutex::new(Vec::new()),
            #[cfg(test)]
            script_force_seams: Mutex::new(Vec::new()),
        };
        // Q668, the read half of the column bridge: every admitted root's
        // `prims.linksetdata` cell is read into the overlay here, which is
        // where the pin reads it — `BuildPrim` on MySQL (`MySQLSimulationData.cs`
        // 1286–1290) and on PostgreSQL (`PGSQLSimulationData.cs` 1484–1491)
        // each assign `DeserializeLinksetData` of the cell, and
        // `SQLiteSimulationData.cs` does the same at 1952–1958. The write half
        // is [`Self::stamp_linkset_column`], which the backup calls.
        //
        // A cell that is NULL, whitespace, or not a document the pin's
        // `DeserializeLinksetData` 69–115 answers a store for leaves no entry,
        // and the pin's null store answers the same through every
        // `llLinksetData*` call, so the two figures stay equal. A cell past
        // [`LinksetStore::from_column`]'s bound is refused there and reports
        // through `region.linkset-column-bytes`, and also leaves no entry.
        {
            let mut runtime = scene.runtime();
            for group in scene.groups.iter() {
                let Some(root) = group.parts.first() else {
                    continue;
                };
                let Some(text) = root.raw.linkset_data.as_deref() else {
                    continue;
                };
                if let Some(store) = LinksetStore::from_column(text) {
                    runtime.linkset.insert(root.local_id, store);
                }
            }
        }
        scene
    }

    /// The ticks `IsViewerCachable` compares against and `HasGroupChanged`
    /// stamps: one clock for both sides of the five-minute eligibility.
    pub(crate) fn now_ticks(&self) -> i64 {
        self.clock.now()
    }

    /// Pin the cache clock so a test drives the eligibility age across the
    /// five-minute boundary. `0` reads the real clock again.
    #[cfg(test)]
    pub(crate) fn pin_clock_ticks(&self, ticks: i64) {
        self.clock.pin(ticks);
    }

    /// `Scene.PhysicalPrims`, from `[Startup] physical_prim` (default true).
    /// Off, a flag edit still stores the physics flag, but
    /// `DoPhysicsPropertyUpdate` returns before the actor turns physical and
    /// before `AddPhysicalPrim` (`SceneObjectPart.cs` 2499–2500). A restore or
    /// a rez still gives a physical actor (`AddToPhysics`, 5115–5119).
    pub(crate) fn set_physical_prims(&self, enabled: bool) {
        let _recount = PhysicalRecount(&self.physical_parts);
        self.physical_prims_disabled
            .store(!enabled, Ordering::Relaxed);
    }

    /// `Scene.m_linksetCapacity`, from `[Startup] LinksetPrims` (default 0).
    /// The region calls this once at startup, before logins. Zero leaves the
    /// D42 hard cap as the only bound (Q71).
    pub(crate) fn set_linkset_capacity(&self, capacity: u32) {
        self.linkset_capacity.store(capacity, Ordering::Relaxed);
    }

    /// The configured linkset capacity a link plan reads.
    pub(crate) fn linkset_capacity(&self) -> u32 {
        self.linkset_capacity.load(Ordering::Relaxed)
    }

    /// `Permissions.PropagatePermissions()` for a duplicate's inventory. The
    /// region resolves the config key, the bypass flag and the missing
    /// permissions module, and calls this once at startup (Q71).
    pub(crate) fn set_propagate_permissions(&self, propagate: bool) {
        self.propagate_permissions
            .store(propagate, Ordering::Relaxed);
    }

    /// The resolved `PropagatePermissions()` a duplicate plan reads.
    pub(crate) fn propagate_permissions(&self) -> bool {
        self.propagate_permissions.load(Ordering::Relaxed)
    }

    /// `Permissions.BypassPermissions()` for the buy's `SetOwner` fold gate
    /// and the contents move's removal gate. The region resolves the config
    /// and calls this once at startup, before logins (Q711).
    pub(crate) fn set_bypass_permissions(&self, bypass: bool) {
        self.bypass_permissions.store(bypass, Ordering::Relaxed);
    }

    /// The resolved `BypassPermissions()` the buy path reads.
    pub(crate) fn bypass_permissions(&self) -> bool {
        self.bypass_permissions.load(Ordering::Relaxed)
    }

    /// `PermissionsModule.m_allowedScriptEditors == UserSet.Administrators`
    /// (`PermissionsModule.cs` 1426-1427), which refuses an ordinary owner at
    /// the script checkbox. The region resolves the `allowed_script_editors`
    /// key and calls this once at startup, before logins (Q846).
    pub(crate) fn set_script_editors_admins_only(&self, admins_only: bool) {
        self.script_editors_admins_only
            .store(admins_only, Ordering::Relaxed);
    }

    /// The resolved value the script edit gate reads.
    pub(crate) fn script_editors_admins_only(&self) -> bool {
        self.script_editors_admins_only.load(Ordering::Relaxed)
    }

    fn actor_overrides(&self) -> MutexGuard<'_, ActorOverrides> {
        self.actor_overrides
            .lock()
            .unwrap_or_else(|poison| poison.into_inner())
    }

    /// `UpdatePrimFlags` for each part of an edited group
    /// (`SceneObjectPart.cs` 4930–5020), tracked where the actor stops
    /// following the flags:
    ///
    /// - A part whose flags did not change returns at once (4937–4941).
    /// - A part the flags leave without an actor loses it (4974–4983).
    /// - A part with no actor gets one through `AddToPhysics(UsePhysics)`,
    ///   physical when the edit asks for physics (4988–4998, 5115–5119).
    /// - With `physical_prim` off, `DoPhysicsPropertyUpdate` returns before
    ///   an existing actor turns physical, and before its phantom state is
    ///   copied from the flags (2499–2500, 2564–2566).
    /// - Clearing physics on a physical actor whose own phantom state is set
    ///   removes the actor unless it detects volume (2513–2523), whatever the
    ///   flags now say. The next edit that keeps an actor makes a new one.
    ///   A restored volume detector's actor is phantom even with the Phantom
    ///   flag clear (2350–2360), so clearing physics and volume detection
    ///   together removes it too.
    fn track_actor_edits(&self, before: &[ObjectPart], after: &[ObjectPart]) {
        let (Some(before_root), Some(after_root)) = (before.first(), after.first()) else {
            return;
        };
        let collidable = self.collidable_prims;
        let disabled = self.physical_prims_disabled.load(Ordering::Relaxed);
        let attachment = |root: &ObjectPart| root.shape.pcode == 9 && root.shape.state != 0;
        let (before_attachment, after_attachment) =
            (attachment(before_root), attachment(after_root));
        let use_physics = after_root.flags & PHYSICS != 0;
        let set_phantom = after_root.flags & PHANTOM != 0;
        let mut overrides = self.actor_overrides();
        for (index, (previous, part)) in before.iter().zip(after.iter()).enumerate() {
            let is_root = index == 0;
            let id = part.local_id;
            let keeps_actor = actor_clamps_scale(
                part,
                is_root,
                after_root.flags,
                after_attachment,
                collidable,
            );
            if !keeps_actor {
                overrides.forget(id);
                continue;
            }
            if !flag_edit_changes(previous, part) {
                continue;
            }
            let had_actor = actor_clamps_scale(
                previous,
                is_root,
                before_root.flags,
                before_attachment,
                collidable,
            );
            let actor = overrides.actor(previous, had_actor, before_root.flags);
            let next = match actor {
                Actor::None if use_physics => Actor::Physical {
                    phantom: set_phantom,
                },
                Actor::None => Actor::Nonphysical,
                current if disabled && use_physics => current,
                Actor::Physical { phantom } if !use_physics => {
                    if phantom && !prim_volume(part) {
                        Actor::None
                    } else {
                        Actor::Nonphysical
                    }
                }
                _ if use_physics => Actor::Physical {
                    phantom: set_phantom,
                },
                _ => Actor::Nonphysical,
            };
            overrides.record(part, next, after_root.flags);
        }
    }

    /// Whether the part has a physics actor that is physical — the pin's
    /// `pa is not null && pa.IsPhysical`, where `pa` is the **root's**
    /// `PhysActor` and the test selects the drag's branch
    /// (`SceneObjectGroup.cs` 4902-4904) and the turn's (5284-5286) alike.
    ///
    /// The root's flags alone do not answer it. A part that clamps no scale has
    /// no actor at all — a region with collidable prims off, an attachment, a
    /// flexible root, a phantom that is neither physical nor a volume detector
    /// (`actor_clamps_scale`, 461-481) — and an actor whose state stopped
    /// following its flags is tracked where the edit made it
    /// ([`Self::track_actor_edits`]): held nonphysical while `physical_prim`
    /// is off, or removed by a cleared physics flag. An unresolvable or hidden
    /// part answers false, the null actor's stand-in.
    ///
    /// The attachment half reads [`Self::is_attachment`] and not the root's
    /// state byte, because the pin's half of the same question does: whether an
    /// actor exists is `SceneObjectPart.cs` 4974–4983, whose attachment term is
    /// `ParentGroup.IsAttachment` — the property (`m_isAttachment`,
    /// `SceneObjectGroup.cs` 319–331), the one [`Self::is_attachment`] ports —
    /// and not `IsAttachmentCheckFull` (816–820), whose shape half this reads.
    /// The two differ for a group that arrived: an arriving group never carries
    /// the property, since the deserializer does not set it and `ObjectAdd`
    /// never does (`arrival.rs` 181–184, which is why `attachment_shaped` reads
    /// the byte alone), so an archived attachment-shaped root answers attached
    /// to the byte and not attached to the registry. The pin gives that root an
    /// actor — 4974's term is false, so the else at 4987 adds one — and takes
    /// the physical branch at 4904, which steers and writes no pose. Reading the
    /// byte here would answer no actor for the same root and let both callers
    /// take the direct write the branch selection exists to refuse.
    ///
    /// [`Self::track_actor_edits`] still reads the byte for its own attachment
    /// term, and the divergence is inert: that reader only suppresses an
    /// override, `keeps_actor` false taking the `forget` and `continue` at
    /// 3223–3226, and `Actor::actor`'s gate is `!has_actor || removed` (708), so
    /// a suppressed override leaves the flags to decide rather than contradicting
    /// them.
    pub(crate) fn has_physical_actor(&self, local_id: u32) -> bool {
        let Some(root) = self.script_part(local_id) else {
            return false;
        };
        let attachment = self.is_attachment(root.local_id);
        let had_actor =
            actor_clamps_scale(&root, true, root.flags, attachment, self.collidable_prims);
        let overrides = self.actor_overrides();
        matches!(
            overrides.actor(&root, had_actor, root.flags),
            Actor::Physical { .. }
        )
    }

    /// Link-order parts of every live group, for `CheckGroupsInView`.
    ///
    /// A hidden group is omitted. Restored groups have no sitters and no
    /// crossing hide, so those C# skips do not apply here. The walk is one
    /// slice per admitted group.
    pub(crate) fn cull_groups(&self) -> Vec<CullGroup> {
        let mut groups = Vec::new();
        for index in 0..self.spans.len() {
            if let Some(group) = self.cull_group_at(index) {
                groups.push(group);
            }
        }
        groups
    }

    /// Admission bounds for the linkset that contains `local_id`. A runtime
    /// prim or linkset member has none: a runtime linkset is not culled, as a
    /// rezzed group is not (Q71).
    pub(crate) fn group_span(&self, local_id: u32) -> Option<GroupSpan> {
        if self.hidden(local_id) {
            return None;
        }
        if self.runtime().parts.contains_key(&local_id) {
            return None;
        }
        let entry = self.parts.get(*self.by_local_id.get(&local_id)?)?;
        self.spans.get(entry.group)?.as_ref().copied()
    }

    /// The linkset that contains `local_id`, or nothing when that part is hidden.
    pub(crate) fn cull_group(&self, local_id: u32) -> Option<CullGroup> {
        if self.hidden(local_id) {
            return None;
        }
        let entry = self.parts.get(*self.by_local_id.get(&local_id)?)?;
        self.cull_group_at(entry.group)
    }

    fn cull_group_at(&self, group_index: usize) -> Option<CullGroup> {
        let span = self.spans.get(group_index)?.as_ref()?;
        let group = self.groups.get(group_index)?;
        let root = group.parts.first()?;
        if self.hidden(root.local_id) {
            return None;
        }
        if self.runtime().parts.contains_key(&root.local_id) {
            // The group was merged into a runtime linkset or delinked into
            // runtime solos, so every part left the admitted structure. A
            // runtime linkset is not culled, as a rezzed group is not (Q71).
            return None;
        }
        let mut members = Vec::with_capacity(span.len);
        let mut physical = false;
        for prepared in &self.parts[span.start..span.start + span.len] {
            let Some(part) = group.parts.get(prepared.part) else {
                continue;
            };
            if prepared.part == 0 {
                physical = prepared.physical_root;
            }
            members.push(CullMember {
                local_id: part.local_id,
                uuid: part.uuid,
                is_root: prepared.part == 0,
            });
        }
        Some(CullGroup {
            root_local_id: span.root_local_id,
            root_uuid: root.uuid,
            group_position: root.group_position,
            // `IsAttachmentCheckFull()`'s shape half alone (816–820). The group
            // flag is deliberately not folded in here: this field feeds
            // `member_entity` (`terse.rs`), whose `PriorityEntity::Prim` is what
            // `best_avatar_responsiveness` answers from (`Prioritizer.cs` 100, 233
            // and 257), and P2.13a's row names eight readers and not that one.
            // `CheckGroupsInView`'s skip and `cull_dequeued` each read the registry
            // themselves. Recorded in `docs/found/Q571a.md`. (Q571a)
            attachment: span.attachment,
            physical,
            radius: span.radius,
            center: span.center,
            members,
        })
    }

    pub(crate) fn initial_parts(&self) -> impl Iterator<Item = (PriorityEntity, u32, u32)> {
        let hidden = self
            .removed
            .lock()
            .unwrap_or_else(|poison| poison.into_inner())
            .clone();
        let runtime = self.runtime();
        let mut out = Vec::new();
        for prepared in &self.parts {
            let group = &self.groups[prepared.group];
            let root = &group.parts[0];
            let part = &group.parts[prepared.part];
            if hidden.contains(&part.local_id) {
                continue;
            }
            if runtime.parts.contains_key(&part.local_id) {
                // Shadowed by a runtime linkset or a delinked solo: queued
                // through the runtime set below, once (Q71).
                continue;
            }
            let position = runtime
                .posed
                .get(&root.local_id)
                .map(|posed| posed.part.group_position)
                .unwrap_or(root.group_position);
            out.push((
                PriorityEntity::Prim {
                    id: part.uuid,
                    linkset: root.uuid,
                    position,
                    attachment: false,
                    physical: prepared.physical_root,
                },
                part.local_id,
                prepared.flags,
            ));
        }
        for (id, prim) in &runtime.parts {
            // A runtime linkset member queues under its linkset root, as an
            // admitted part queues under its group root (Q71).
            let root_id = runtime.link_of.get(id).copied().unwrap_or(*id);
            let root = runtime
                .parts
                .get(&root_id)
                .map(|root| &root.part)
                .unwrap_or(&prim.part);
            out.push((
                PriorityEntity::Prim {
                    id: prim.part.uuid,
                    linkset: root.uuid,
                    position: root.group_position,
                    attachment: false,
                    physical: false,
                },
                prim.part.local_id,
                prim.flags,
            ));
        }
        out.into_iter()
    }

    /// The priority entity for one queued local id. A stored part uses its
    /// root. A moved root uses the posed group position, the same position
    /// `initial_parts` and the edit offer read. A runtime prim uses its own
    /// id, and a runtime linkset member the linkset root's uuid and position,
    /// the same fields `initial_parts` queues (Q71).
    /// Attachments are not in this store. An unknown id is absent so the
    /// queue walk can continue. Hidden stored parts stay visible to this
    /// walk: the queue already holds them.
    pub(crate) fn priority_entity(&self, local_id: u32) -> Option<PriorityEntity> {
        {
            // A runtime prim, and every member of a runtime linkset, keeps
            // its live state here: a member queues under its linkset root
            // (Q71).
            let runtime = self.runtime();
            if let Some(prim) = runtime.parts.get(&local_id) {
                let root_id = runtime.link_of.get(&local_id).copied().unwrap_or(local_id);
                let root = runtime.parts.get(&root_id).map(|root| &root.part);
                return Some(PriorityEntity::Prim {
                    id: prim.part.uuid,
                    linkset: root.map_or(prim.part.uuid, |root| root.uuid),
                    position: root.map_or(prim.part.group_position, |root| root.group_position),
                    attachment: false,
                    physical: false,
                });
            }
        }
        if let Some(&index) = self.by_local_id.get(&local_id) {
            let prepared = &self.parts[index];
            let group = &self.groups[prepared.group];
            let root = &group.parts[0];
            let part = &group.parts[prepared.part];
            let root_local = root.local_id;
            let stored_position = root.group_position;
            let id = part.uuid;
            let linkset = root.uuid;
            let physical = prepared.physical_root;
            let position = self
                .runtime()
                .posed
                .get(&root_local)
                .map(|posed| posed.part.group_position)
                .unwrap_or(stored_position);
            return Some(PriorityEntity::Prim {
                id,
                linkset,
                position,
                attachment: false,
                physical,
            });
        }
        None
    }

    /// The full-update flags `RequestPrim` queues. An unknown local id is absent.
    /// `Scene.PacketHandlers.cs` 177–181 adds `MaterialOvr` whenever
    /// `RenderMaterials` is not null, including an empty override list and a
    /// reflection probe. Arrival's flags omit that bit for those parts.
    pub(crate) fn request_update(&self, id: u32) -> Option<(PriorityEntity, u32)> {
        let view = self.view(id)?;
        let mut flags = view.flags & !MATERIAL_OVR;
        if view.part.shape.materials.is_some() {
            flags |= MATERIAL_OVR;
        }
        Some((self.priority_entity(id)?, flags))
    }

    pub(crate) fn view(&self, id: u32) -> Option<PartView> {
        if self.hidden(id) {
            return None;
        }
        // A runtime prim, and every member of a runtime linkset, keeps its
        // live state here. The admitted entry of a shadowed part stays for the
        // counts and the spans; this view wins over it (Q71).
        {
            let runtime = self.runtime();
            if let Some(prim) = runtime.parts.get(&id) {
                return Some(PartView {
                    flags: prim.flags,
                    part: Arc::new(prim.part.clone()),
                    update: Arc::clone(&prim.update),
                });
            }
        }
        if let Some(&index) = self.by_local_id.get(&id) {
            // A posed stored part keeps the flags it was admitted with.
            let posed = self.runtime().posed.get(&id).map(|posed| PartView {
                flags: self.parts[index].flags,
                part: Arc::clone(&posed.part),
                update: Arc::clone(&posed.update),
            });
            if let Some(view) = posed {
                return Some(view);
            }
            let entry = &self.parts[index];
            return Some(PartView {
                flags: entry.flags,
                part: Arc::clone(&entry.snapshot),
                update: Arc::clone(&entry.update),
            });
        }
        None
    }

    pub(crate) fn contains(&self, id: u32) -> bool {
        self.view(id).is_some()
    }

    /// The part and its root. A removed id is absent. The root stays `parts[0]`.
    /// A member of a runtime linkset reports the linkset's root (Q71).
    pub(crate) fn parts_of(&self, local_id: u32) -> Option<(Arc<ObjectPart>, Arc<ObjectPart>)> {
        if self.hidden(local_id) {
            return None;
        }
        {
            let runtime = self.runtime();
            if let Some(prim) = runtime.parts.get(&local_id) {
                let part = Arc::new(prim.part.clone());
                if let Some(&root_id) = runtime.link_of.get(&local_id) {
                    let root = runtime.parts.get(&root_id)?;
                    return Some((Arc::clone(&part), Arc::new(root.part.clone())));
                }
                return Some((Arc::clone(&part), part));
            }
        }
        if let Some(&index) = self.by_local_id.get(&local_id) {
            let entry = self.parts.get(index)?;
            let root_local = self.groups[entry.group].parts[0].local_id;
            let &root_index = self.by_local_id.get(&root_local)?;
            let root = &self.parts[root_index];
            let part = self
                .runtime()
                .posed
                .get(&local_id)
                .map(|posed| Arc::clone(&posed.part))
                .unwrap_or_else(|| Arc::clone(&entry.snapshot));
            let root_part = self
                .runtime()
                .posed
                .get(&root_local)
                .map(|posed| Arc::clone(&posed.part))
                .unwrap_or_else(|| Arc::clone(&root.snapshot));
            return Some((self.with_edits(part), self.with_edits(root_part)));
        }
        None
    }

    /// The group's part local ids, root first, for one worker state read. A
    /// hidden or unknown address is absent, as in [`Self::parts_of`]. A
    /// runtime linkset member resolves to the link order, root first (Q71),
    /// as [`Self::group_local_ids`] does: the pin's group method walks the
    /// whole group its address sits in, and the runtime layer wins over the
    /// admitted entry a merged member still keeps for the counts.
    pub(crate) fn group_locals(&self, local_id: u32) -> Option<Vec<u32>> {
        if self.hidden(local_id) {
            return None;
        }
        {
            let runtime = self.runtime();
            if let Some(&root_id) = runtime.link_of.get(&local_id) {
                return runtime.link_order.get(&root_id).cloned();
            }
            if runtime.parts.contains_key(&local_id) {
                return Some(vec![local_id]);
            }
        }
        if let Some(&index) = self.by_local_id.get(&local_id) {
            let group = &self.groups[self.parts[index].group];
            return Some(group.parts.iter().map(|part| part.local_id).collect());
        }
        None
    }

    /// The addressed part's group with the root first: the live (posed) part
    /// for each store position, the runtime linkset's live parts in link
    /// order for a member (Q71), or the rezzed prim alone. A hidden or
    /// unknown address is absent.
    ///
    /// The sit walk reads it (Q629): `FindNextAvailableSitTarget` scans
    /// `ParentGroup.Parts` (`ScenePresence.cs` 3451–3480) and
    /// `ScriptedSitOnlyRefusesManualSit` the same array (3636–3647), so a
    /// group is enumerated per sit rather than per viewer update.
    pub(crate) fn group_parts(
        &self,
        local_id: u32,
    ) -> Option<(Arc<ObjectPart>, Vec<Arc<ObjectPart>>)> {
        if self.hidden(local_id) {
            return None;
        }
        {
            let runtime = self.runtime();
            if let Some(&root_id) = runtime.link_of.get(&local_id) {
                // A runtime linkset member: the live parts in link order,
                // root first, as the pin's group walk sees them (Q71). The
                // admitted entry of a merged member stays for the counts and
                // the spans; this resolution wins over it.
                let order = runtime.link_order.get(&root_id)?;
                let mut parts = Vec::with_capacity(order.len());
                for id in order {
                    let prim = runtime.parts.get(id)?;
                    parts.push(Arc::new(prim.part.clone()));
                }
                let root = parts.first().cloned()?;
                return Some((root, parts));
            }
            if let Some(prim) = runtime.parts.get(&local_id) {
                let part = Arc::new(prim.part.clone());
                return Some((Arc::clone(&part), vec![part]));
            }
        }
        if let Some(&index) = self.by_local_id.get(&local_id) {
            let group_index = self.parts[index].group;
            let runtime = self.runtime();
            let group = &self.groups[group_index];
            let mut parts = Vec::with_capacity(group.parts.len());
            for stored in &group.parts {
                let part = match runtime.posed.get(&stored.local_id) {
                    Some(posed) => Arc::clone(&posed.part),
                    None => {
                        let part_index = *self.by_local_id.get(&stored.local_id)?;
                        Arc::clone(&self.parts[part_index].snapshot)
                    }
                };
                parts.push(part);
            }
            let root = parts.first().cloned()?;
            return Some((root, parts));
        }
        None
    }

    /// Every LSL script item id on every part of the group `local_id` sits in,
    /// in the order the pin's `AttachmentScripts` walks them (Q474,
    /// P4.G8.11): `foreach (SceneObjectGroup attachment in
    /// presence.GetAttachments())` skipping a deleted group, then `foreach
    /// (SceneObjectPart part in attachment.Parts)` — the group's parts with the
    /// root first, as [`Self::group_parts`] resolves them — and inside each, the
    /// `TaskInventory` rows whose `Type` is `AssetType.LSLText` or 10
    /// (`PhloxEngine.cs` 1938-1956 at Pin10 7dbaf74dd6), in the inventory's
    /// enumeration order, which Ferroan's stored order is.
    ///
    /// The pin's `IsDeleted` skip needs no branch here: a deleted group's parts
    /// are in [`StoredScene::hidden`], and [`Self::group_parts`] answers none
    /// for one, so the walk finds nothing and returns empty — the same answer
    /// the skip gives. An unknown or removed address is empty for the same
    /// reason, and the two the pin cannot tell apart.
    pub(crate) fn group_script_items(&self, local_id: u32) -> Vec<Uuid> {
        let mut items = Vec::new();
        let Some((_root, parts)) = self.group_parts(local_id) else {
            return items;
        };
        for part in parts {
            for item in &part.items {
                if item.asset_type == ASSET_TYPE_LSL_TEXT {
                    items.push(item.item_id);
                }
            }
        }
        items
    }

    /// `SceneObjectGroup.GetInertiaData` (`SceneObjectGroup.cs` 6547–6571).
    /// The physical branch — the root carries the `Physics` flag and the
    /// worker reports its actor — forwards the actor's base data: the mass,
    /// the centre of mass minus the position, and zero inertia and aux, as
    /// `PhysicsActor.GetInertiaData` (`PhysicsActor.cs` 631–641) does and the
    /// Jolt module never overrides. The computed branch walks the group's
    /// parts in store order: each part's mass is its actor's mass or zero,
    /// each part's centre is its actor's or its absolute position, the sum is
    /// weighted by `1/total` when the total is not zero (C#'s `Ptot *=
    /// totmass`, which zeroes a massless group without dividing), the group
    /// position comes off, and the result rotates by the conjugate of the
    /// root rotation — the `Vector3 * Quaternion` matrix form
    /// ([`crate::obb::rotate_vec`]), whose association order the recorded
    /// centre bits in `fixtures/regionstore/inertia.json` pin. `states` holds
    /// what the worker reports for the group's part locals.
    pub(crate) fn inertia_data(
        &self,
        local_id: u32,
        states: &HashMap<u32, ferroan_physics::ScenePrimState>,
    ) -> Option<PhysicsInertia> {
        let (root, parts) = self.group_parts(local_id)?;
        let root_state = states.get(&root.local_id);
        if root.flags & PHYSICS != 0
            && let Some(state) = root_state
        {
            return Some(PhysicsInertia {
                mass: state.mass,
                center: [
                    state.center_of_mass[0] - state.position[0],
                    state.center_of_mass[1] - state.position[1],
                    state.center_of_mass[2] - state.position[2],
                ],
                inertia: [0.0; 3],
                rotation: [0.0; 4],
            });
        }
        // The root rotation the C# getter reads (`SceneObjectPart.cs`
        // 997–1010): the live orientation for a root with an actor, unless
        // the shape is the one exception (`Shape.PCode != 9 || Shape.State ==
        // 0`), and the stored rotation otherwise.
        let root_rotation = match root_state {
            Some(state) if root.shape.pcode != 9 || root.shape.state == 0 => state.rotation,
            _ => root.rotation,
        };
        let mut ptot = [0.0f32; 3];
        let mut totmass = 0.0f32;
        for part in &parts {
            let state = states.get(&part.local_id);
            let mass = state.map(|state| state.mass).unwrap_or(0.0);
            let center = state.map(|state| state.center_of_mass).unwrap_or_else(|| {
                // `AbsolutePosition` (`SceneObjectPart.cs` 1367–1374):
                // the root's group position, and a child's group position
                // plus its offset turned by the root rotation.
                if part.local_id == root.local_id {
                    part.group_position
                } else {
                    let turned = rotate_vec(part.offset, root_rotation);
                    [
                        root.group_position[0] + turned[0],
                        root.group_position[1] + turned[1],
                        root.group_position[2] + turned[2],
                    ]
                }
            });
            ptot = [
                ptot[0] + center[0] * mass,
                ptot[1] + center[1] * mass,
                ptot[2] + center[2] * mass,
            ];
            totmass += mass;
        }
        // `TotalMass = GetMass()` sums the same masses before the weight, and
        // `if (totmass == 0) totmass = 0; else totmass = 1 / totmass;` keeps
        // a massless group's sum at zero without dividing.
        let total = totmass;
        let divisor = if totmass == 0.0 { 0.0 } else { 1.0 / totmass };
        ptot = [ptot[0] * divisor, ptot[1] * divisor, ptot[2] * divisor];
        let mut center = [
            ptot[0] - root.group_position[0],
            ptot[1] - root.group_position[1],
            ptot[2] - root.group_position[2],
        ];
        // `CenterOfMass *= Quaternion.Conjugate(in rootRotation)`: the
        // conjugate is the pure sign flip, and the multiply is the matrix
        // form above.
        center = rotate_vec(
            center,
            [
                -root_rotation[0],
                -root_rotation[1],
                -root_rotation[2],
                root_rotation[3],
            ],
        );
        Some(PhysicsInertia {
            mass: total,
            center,
            inertia: [0.0; 3],
            rotation: [0.0; 4],
        })
    }

    pub(crate) fn describe(&self, local_id: u32) -> Option<PartFacts> {
        if self.hidden(local_id) {
            return None;
        }
        {
            let runtime = self.runtime();
            if runtime.parts.contains_key(&local_id) {
                // A member reports the linkset's root and owner; a solo runtime
                // prim is its own root (Q71).
                let root_id = runtime.link_of.get(&local_id).copied().unwrap_or(local_id);
                let root = runtime.parts.get(&root_id)?;
                return Some(PartFacts {
                    root_local_id: root_id,
                    owner_id: root.part.owner_id,
                    is_root: local_id == root_id,
                    // `IsAttachment` is `m_isAttachment` (Q571a): the registry the
                    // attach writer fills, read here under the runtime lock already
                    // held. `IsAttachmentCheckFull` (primitive, nonzero state) stays
                    // the physics test.
                    attachment: runtime.attachments.contains_key(&root_id),
                });
            }
        }
        if let Some(&index) = self.by_local_id.get(&local_id) {
            let entry = self.parts.get(index)?;
            let group = &self.groups[entry.group];
            let root = &group.parts[0];
            return Some(PartFacts {
                root_local_id: root.local_id,
                owner_id: root.owner_id,
                is_root: entry.part == 0,
                // `IsAttachment` is `m_isAttachment` (Q571a). A group restored from
                // the store is never an attachment until the attach writer marks it.
                attachment: self.is_attachment(root.local_id),
            });
        }
        None
    }

    /// The addressed part, with the root first in `parts`. A removed id is
    /// absent. A runtime linkset member resolves through the runtime layer (Q71).
    #[cfg(test)]
    pub(crate) fn live_linkset(&self, local_id: u32) -> Option<LiveLinkset> {
        if self.hidden(local_id) {
            return None;
        }
        {
            let runtime = self.runtime();
            if let Some(prim) = runtime.parts.get(&local_id) {
                if let Some(&root_id) = runtime.link_of.get(&local_id) {
                    let root = runtime.parts.get(&root_id)?.part.clone();
                    let order = runtime.link_order.get(&root_id)?;
                    let children = order
                        .iter()
                        .filter(|id| **id != root_id)
                        .filter_map(|id| runtime.parts.get(id))
                        .map(|prim| prim.part.clone())
                        .collect();
                    return Some(LiveLinkset { root, children });
                }
                let part = prim.part.clone();
                return Some(LiveLinkset {
                    root: part,
                    children: Vec::new(),
                });
            }
        }
        let index = *self.by_local_id.get(&local_id)?;
        let entry = self.parts.get(index)?;
        let group = &self.groups[entry.group];
        // The admitted entry must still resolve; a stale index answers None,
        // as the delete check's `?` did before Q213 replaced it.
        group.parts.get(entry.part)?;
        let root = group.parts.first()?.clone();
        let children = group.parts.iter().skip(1).cloned().collect();
        Some(LiveLinkset { root, children })
    }

    /// A queued update whose part was hidden with its group. `ProcessEntityUpdates`
    /// turns the root's update into one kill and drops a child.
    pub(crate) fn removed_part(&self, local_id: u32) -> Option<RemovedPart> {
        if !self.hidden(local_id) {
            return None;
        }
        let index = *self.by_local_id.get(&local_id)?;
        let entry = self.parts.get(index)?;
        let root = self.groups[entry.group].parts.first()?;
        Some(RemovedPart {
            root_local_id: root.local_id,
            is_root: entry.part == 0,
        })
    }

    /// Name, owner and world position of a live part. A root is its group
    /// position, including when that part stores a nonzero offset. A child is
    /// the group position plus the root rotation of its offset. A removed id
    /// is absent.
    ///
    /// The uuid resolves as [`Self::local_of_uuid`] does — the stored map
    /// first, the runtime layer second — because the pin's object say reads
    /// the speaker off the script's own host part as it says
    /// (`LSLSystemAPI.cs` 670-677, `HostSimChat`: `m_host.AbsolutePosition`,
    /// `m_host.Name`, `m_host.UUID`), and a prim rezzed in this session is a
    /// live part whose script says under it, existing only in the runtime
    /// layer until the next backup. Before Q450b no say could come from such
    /// a part: region starts ran stored items only, and the rez worker's
    /// first rezzed script say reached nobody through a lookup that answered
    /// `None` for it.
    pub(crate) fn speaker(&self, uuid: Uuid) -> Option<([f32; 3], String, Uuid)> {
        let local_id = self.local_of_uuid(uuid)?;
        {
            // A runtime linkset member or solo reports its live state against
            // its live root (Q71).
            let runtime = self.runtime();
            if let Some(prim) = runtime.parts.get(&local_id) {
                let root_id = runtime.link_of.get(&local_id).copied().unwrap_or(local_id);
                if let Some(root) = runtime.parts.get(&root_id) {
                    return Some(world_speaker(&prim.part, &root.part));
                }
            }
        }
        let entry = self.parts.get(*self.by_local_id.get(&local_id)?)?;
        let group = &self.groups[entry.group];
        let root = group.parts.first()?;
        let part = group.parts.get(entry.part)?;
        // Pin9 AbsolutePosition returns GroupPosition for a root (`_parentID == 0`).
        let position = if entry.part == 0 {
            root.group_position
        } else {
            let turned = rotate_offset(root.rotation, part.offset);
            [
                root.group_position[0] + turned[0],
                root.group_position[1] + turned[1],
                root.group_position[2] + turned[2],
            ]
        };
        Some((position, part.name.clone(), part.owner_id))
    }

    /// Root local id of a live part. A child and its root share that id, in
    /// either layer: the stored map answers through [`Self::describe`], and the
    /// runtime layer walks `link_of` the way `describe`'s runtime branch does.
    /// A prim rezzed or duplicated this session is absent from `by_uuid` —
    /// [`Self::admit`] is the map's only insert — so answering the part's own
    /// local id names a link member as its own group's root, and the reads that
    /// would miss every runtime link child are the autoreturn sitter set, the
    /// three removal stand-up walks, the properties family's root, the
    /// pay-price lookup (Q707) and the parcel tally's sitting roots (Q656). A
    /// runtime part with no `link_of` entry is a solo and answers its own id,
    /// the reading [`Self::return_candidates`] takes.
    ///
    /// The hidden mark stays out of the runtime branch, although [`Self::describe`]
    /// applies it at its head: the stand-up walks read a seat's part while its
    /// group is leaving, and dropping a hidden part's seat would leave the
    /// sitter the pin stands up (`DeleteGroupFromScene` 3014-3032) seated on a
    /// part that has gone.
    ///
    /// A stored row that describes nothing — a group a delete left the region
    /// with, its mark [`Self::remove_group`] writes — falls through to the
    /// runtime branch instead of answering `None` beside it. [`Self::admit`]
    /// is the map's only insert, so the row outlives the group, where the
    /// pin's own map sheds the uuid at the delete (`SceneGraph.cs` 593's
    /// `m_scenePartsByID.Remove`). A uuid the scene graph holds again under a
    /// runtime twin — the crossing back Q571i lands, where 356's delete-first
    /// takes the old dress out and the new group arrives with the same uuid —
    /// would otherwise answer absent while the runtime layer carries it, and
    /// the duplicate gate that reads this beside the landing would miss the
    /// twin it just took and let a second element of the same batch land.
    pub(crate) fn root_of_uuid(&self, uuid: Uuid) -> Option<u32> {
        if let Some(local_id) = self.by_uuid.get(&uuid).copied()
            && let Some(facts) = self.describe(local_id)
        {
            return Some(facts.root_local_id);
        }
        let runtime = self.runtime();
        let local_id = runtime
            .parts
            .values()
            .find(|prim| prim.part.uuid == uuid)?
            .part
            .local_id;
        Some(runtime.link_of.get(&local_id).copied().unwrap_or(local_id))
    }

    /// What the NPC sit paths read from the part a sit names (Q629), as
    /// [`SitFacts`]. `None` is the pin's missing part: `Scene.GetSceneObjectPart`
    /// (3575) answers null and `HandleAgentRequestSit` returns at 3576,
    /// so an unknown uuid, a removed part and a group the store no longer holds
    /// all refuse the sit without a word.
    pub(crate) fn sit_facts(&self, uuid: Uuid) -> Option<SitFacts> {
        // The uuid resolution, as `media_facts` reads it: the stored map
        // first, the runtime layer second. `describe` refuses a removed part
        // and answers the group root for either layer.
        let local_id = match self.by_uuid.get(&uuid) {
            Some(local_id) => *local_id,
            None => {
                let runtime = self.runtime();
                runtime
                    .parts
                    .values()
                    .find(|prim| prim.part.uuid == uuid)?
                    .part
                    .local_id
            }
        };
        let facts = self.describe(local_id)?;
        let part = self.live_part(local_id)?;
        let root = self.live_part(facts.root_local_id)?;
        let (_, group) = self.group_parts(local_id)?;
        let is_root = root.local_id == part.local_id;
        // `SceneObjectPart.AbsolutePosition` (1367–1374), the read
        // `GetWorldPosition` (2747–2753) gives and `StandUp` takes at 3390.
        let position = if is_root {
            part.group_position
        } else {
            let turned = rotate_vec(part.offset, root.rotation);
            [
                root.group_position[0] + turned[0],
                root.group_position[1] + turned[1],
                root.group_position[2] + turned[2],
            ]
        };
        // `GetWorldRotation` (2760–2765): a root's own offset rotation, a
        // child's turned by the root's.
        let world_rotation = if is_root {
            part.rotation
        } else {
            quat_mul(root.rotation, part.rotation)
        };
        // `GroupPosition` (873–897): the root's own for a root, the root's for
        // a child, and the physics actor's position overrides both when one is
        // held — Ferroan's parts hold none.
        let group_position = if is_root {
            part.group_position
        } else {
            root.group_position
        };
        Some(SitFacts {
            local_id: part.local_id,
            uuid: part.uuid,
            is_root,
            link_num: part.link_num,
            sit_target_set: part.sit_target_active,
            sit_target_position: part.sit_target_position,
            sit_target_rotation: part.sit_target_rotation,
            sit_active_range: part.sit_active_range,
            stand_offset: part.stand_offset,
            scripted_sit_only: part.scripted_sit_only,
            physics_shape_type: part.physics_shape_type,
            position,
            group_position,
            offset: part.offset,
            rotation: part.rotation,
            world_rotation,
            attachment: facts.attachment,
            group_local_id: root.local_id,
            root_rotation: root.rotation,
            group_absolute: root.group_position,
            group: group
                .iter()
                .map(|member| GroupSitFacts {
                    local_id: member.local_id,
                    uuid: member.uuid,
                    link_num: member.link_num,
                    sit_target_set: member.sit_target_active,
                    scripted_sit_only: member.scripted_sit_only,
                    sit_active_range: member.sit_active_range,
                })
                .collect(),
        })
    }

    /// What `NPCAvatar.Touch` (`NPCAvatar.cs` 168–194, Q636) reads from the
    /// part a bot's touch names, as [`TouchFacts`]. `None` is the pin's null
    /// part at 170–172: an unknown uuid, a removed part and a group the store
    /// no longer holds all refuse the touch without a word, as they refuse the
    /// sit.
    pub(crate) fn touch_facts(&self, uuid: Uuid) -> Option<TouchFacts> {
        // The uuid resolution, as `sit_facts` reads it: the stored map first,
        // the runtime layer second. `describe` refuses a removed part and
        // answers the group root for either layer, which is the root the
        // touchability test's second step and the grab's second call read.
        let local_id = match self.by_uuid.get(&uuid) {
            Some(local_id) => *local_id,
            None => {
                let runtime = self.runtime();
                runtime
                    .parts
                    .values()
                    .find(|prim| prim.part.uuid == uuid)?
                    .part
                    .local_id
            }
        };
        let facts = self.describe(local_id)?;
        let part = self.live_part(local_id)?;
        let root = self.live_part(facts.root_local_id)?;
        // `is_root` is the same test `sit_facts` makes: the group root's own
        // local id against the addressed part's, which is the pin's
        // `part.IsRoot` (SceneObjectPart.cs) and the branch 174 takes.
        let is_root = root.local_id == part.local_id;
        Some(TouchFacts {
            local_id: part.local_id,
            uuid: part.uuid,
            is_root,
            offset: part.offset,
            pass_touches: part.pass_touches,
            scripted: !self.script_item_ids(part.local_id)?.is_empty(),
            root_local_id: root.local_id,
            root_group_position: root.group_position,
            root_scripted: !self.script_item_ids(root.local_id)?.is_empty(),
        })
    }

    /// The local id a live part answers to by UUID, `None` when no live part
    /// carries it. A removed part is hidden, as [`Self::speaker`] reads it,
    /// and answers `None`: the scene call's part owner resolves through this
    /// and the null host answers for it (Q432c). A region-start session's
    /// part is an admitted part, which this index covers; a runtime-only
    /// part answers through its local id instead.
    pub(crate) fn local_id_of_uuid(&self, uuid: Uuid) -> Option<u32> {
        let local_id = *self.by_uuid.get(&uuid)?;
        (!self.hidden(local_id)).then_some(local_id)
    }

    /// The part UUIDs the region holds, the set the pin's `IsLocal` answers for
    /// (Q370): `EmailModule.IsLocal(objectID)` walks every scene the module was
    /// initialised with and asks `GetSceneObjectPart` (`EmailModule.cs`
    /// 316-327 at Pin10 `7dbaf74dd6`), which in one region is this store. A
    /// hidden part is absent, as every live read here is.
    ///
    /// The pin bounds nothing — the walk is per lookup over the whole population
    /// — and this copies it across a channel, so the caller passes the cap and
    /// the second answer is the population when it passed it: `Some(n)` is the
    /// region holding `n` parts against a cap of [`ferroan_scripting::LOCAL_PRIM_CAP`],
    /// which the frame reports on `email.local-prims` and answers with the first
    /// `cap` visible UUIDs in the store's own order. `None` is a population the
    /// cap carries whole.
    pub(crate) fn local_prims(&self, cap: usize) -> (Vec<Uuid>, Option<usize>) {
        // The population the cap is measured against is the store's whole map,
        // hidden parts included: the cap bounds what crosses the channel, and
        // the pin's walk answers for every part a scene holds, so a region that
        // holds more than the cap has passed it whether or not the extra parts
        // are hidden.
        let population = self.by_uuid.len();
        let mut out = Vec::with_capacity(population.min(cap));
        for (uuid, local_id) in &self.by_uuid {
            if out.len() >= cap {
                break;
            }
            if !self.hidden(*local_id) {
                out.push(*uuid);
            }
        }
        (out, (population > cap).then_some(population))
    }

    /// The scale the addressed part reports to its own script (Q432c's
    /// `llGetScale`: `m_host.Scale`, `LSLSystemAPI.cs` 2033 — the pin's
    /// `m_host` is the part itself, so a child answers the child's scale).
    /// A runtime part reports its live scale; a stored part the state the
    /// edit authority reads and writes (`gather_edit`: the posed overlay
    /// over the admitted snapshot), so a scale the part's own script wrote
    /// reads back. A hidden part is absent, as every live-state read is.
    pub(crate) fn part_scale(&self, local_id: u32) -> Option<[f32; 3]> {
        if self.hidden(local_id) {
            return None;
        }
        {
            let runtime = self.runtime();
            if let Some(prim) = runtime.parts.get(&local_id) {
                return Some(prim.part.shape.scale);
            }
        }
        let &index = self.by_local_id.get(&local_id)?;
        let entry = self.parts.get(index)?;
        let part = self
            .runtime()
            .posed
            .get(&local_id)
            .map(|posed| Arc::clone(&posed.part))
            .unwrap_or_else(|| Arc::clone(&entry.snapshot));
        Some(part.shape.scale)
    }

    /// The side count and the parsed texture entry of the addressed part, for
    /// a scene call's colour and alpha reads and writes (Q499):
    /// `GetNumberOfSides` (`SceneObjectPart.cs` 4031 at Pin10 7dbaf74dd6)
    /// through [`crate::prim_appearance::number_of_sides`], and
    /// `Shape.Textures` through [`crate::prim_appearance::parsed_entry`], which
    /// is what the part's own getter answers for bytes that do not parse. The
    /// read is the view the edit authority writes — runtime, then posed, then
    /// snapshot — as [`Self::part_scale`] does, so a colour or an alpha the
    /// part's own script wrote reads back. A hidden part is absent, as every
    /// live-state read is.
    pub(crate) fn part_texture(&self, local_id: u32) -> Option<(i32, TextureEntry)> {
        if self.hidden(local_id) {
            return None;
        }
        let view = self.view(local_id)?;
        Some((
            crate::prim_appearance::number_of_sides(&view.part.shape),
            crate::prim_appearance::parsed_entry(&view.part.shape.texture),
        ))
    }

    /// The side count alone, for the two side-count reads (Q499): the count
    /// `GetNumberOfSides` (`SceneObjectPart.cs` 4031 at Pin10 7dbaf74dd6)
    /// gives without the texture entry those reads do not parse. A hidden or
    /// unknown part is absent, as every live-state read is.
    pub(crate) fn part_sides(&self, local_id: u32) -> Option<i32> {
        if self.hidden(local_id) {
            return None;
        }
        let view = self.view(local_id)?;
        Some(crate::prim_appearance::number_of_sides(&view.part.shape))
    }

    /// The addressed part's `OffsetPosition` (`SceneObjectPart.cs` 928-936
    /// at Pin10), the field `llScaleByFactor` scales on every non-root part
    /// (`LSLSystemAPI.cs` 2070-2071, Q498). The same read authority
    /// [`Self::part_scale`] runs — a runtime part's live state, a stored part
    /// the posed overlay over its admitted snapshot — so a scale the part's
    /// own script wrote reads back, and a hidden part is absent. Tests only:
    /// the Q498 replay compares the recording's child-offset lines through it.
    #[cfg(test)]
    pub(crate) fn part_offset(&self, local_id: u32) -> Option<[f32; 3]> {
        self.view(local_id).map(|view| view.part.offset)
    }

    /// `m_host.AbsolutePosition` and `m_host.GetWorldPosition()` of the
    /// addressed part, the two properties the ground functions read
    /// (`SceneObjectPart.cs` 1367-1374 and 2747-2753 at Pin10, cited by
    /// `llGround` at `LSLSystemAPI.cs` 10133 and by `GroundPoint` at 10202).
    /// For a root and a linkset child the two are the same point. A root
    /// answers its group position for both — its own offset is not read —
    /// and a child's `GroupPosition` getter overwrites the part's own stored
    /// value with the root's before returning it (`SceneObjectPart.cs`
    /// 873-897: `m_groupPosition = ParentGroup.RootPart.GroupPosition`), so
    /// `AbsolutePosition` (the root's group position plus the root-turned
    /// offset) and `GetWorldPosition` (the group's absolute position,
    /// `SceneObjectGroup.cs` 931-934, plus the same turned offset) agree. A
    /// child whose own stored group position differs from the root's — the
    /// link absorb's `LinkNonRootPart` path leaves one — still answers at
    /// the root-relative position, as the pin does; the part's own field is
    /// dead state for both reads. A runtime part reports its live state and
    /// a stored part the state the edit authority reads, as
    /// [`Self::part_scale`] does, and a hidden part is absent.
    ///
    /// The pin's rotation for both is `ParentGroup.RootPart.RotationOffset`,
    /// which for a root without a physics actor is its `GroupRotation` — the
    /// rotation this scene holds. No row of this family places a physical
    /// prim, and the recording carries none.
    ///
    /// The pair is `(absolute, world)`; the two entries are equal for every
    /// part, and each handler reads the entry its pin body names.
    pub(crate) fn part_positions(&self, local_id: u32) -> Option<([f32; 3], [f32; 3])> {
        let (part, root) = self.parts_of(local_id)?;
        if part.local_id == root.local_id {
            return Some((root.group_position, root.group_position));
        }
        let turned = rotate_offset(root.rotation, part.offset);
        let position = [
            root.group_position[0] + turned[0],
            root.group_position[1] + turned[1],
            root.group_position[2] + turned[2],
        ];
        Some((position, position))
    }

    /// The keyframed motion the addressed part carries right now (Q470's
    /// `llSetKeyframedMotion`). The pin holds it on `SceneObjectPart
    /// .KeyframeMotion` (`SceneObjectPart.cs` 434-437, a plain auto-property):
    /// the field the region store persists as a KFM1 blob and the viewer cache
    /// refuses to cache a group with (`compressed_update.rs` 92's
    /// `root.keyframe.is_none()`). A runtime part reports its live motion; an
    /// admitted part reports the motion its own script wrote
    /// (`runtime.keyframe`), over the stored blob the region load read. The
    /// posed overlay is not consulted: a keyframe motion is not a viewer edit,
    /// so no `apply_change` writes one. A hidden part is absent, as every
    /// live-state read is.
    pub(crate) fn part_keyframe(&self, local_id: u32) -> Option<KeyframeMotion> {
        if self.hidden(local_id) {
            return None;
        }
        {
            let runtime = self.runtime();
            if let Some(prim) = runtime.parts.get(&local_id) {
                return prim.part.keyframe.clone();
            }
            if let Some(motion) = runtime.keyframe.get(&local_id) {
                return motion.clone();
            }
        }
        let &index = self.by_local_id.get(&local_id)?;
        let entry = self.parts.get(index)?;
        entry.snapshot.keyframe.clone()
    }

    /// One part's keyframed motion, as `llSetKeyframedMotion` leaves it
    /// (Q470). The pin assigns `SceneObjectPart.KeyframeMotion` and marks no
    /// group changed, so this stamps nothing either and the write reaches a
    /// backup with the next edit that does dirty the root, as in C#. A runtime
    /// part takes the motion on its live part; an admitted part takes it on the
    /// runtime overlay [`Self::part_keyframe`] reads back, the admitted group
    /// staying immutable. A hidden or unknown part changes nothing and answers
    /// false, the pin's null host.
    pub(crate) fn set_keyframe(&self, local_id: u32, motion: Option<KeyframeMotion>) -> bool {
        if self.hidden(local_id) {
            return false;
        }
        let stored = self.by_local_id.contains_key(&local_id);
        let mut runtime = self.runtime();
        if let Some(prim) = runtime.parts.get_mut(&local_id) {
            prim.part.keyframe = motion;
            return true;
        }
        if !stored {
            return false;
        }
        runtime.keyframe.insert(local_id, motion);
        true
    }

    /// `SceneObjectGroup.Damage` for the group the addressed part sits in
    /// (Q474): the root part's `m_damage`, which is the one the group property
    /// reads (`SceneObjectGroup.cs` 2069-2074 at Pin10) and the one
    /// `PrimDamage` answers through `Math.Max(0f, part.ParentGroup?.Damage ??
    /// 0f)` (`LSLSystemAPI.cs` 6716). The pin keeps `-1.0` for "none" and deals
    /// only damage above 0, so this answers the held value and not the clamped
    /// one; the clamp is the write's, in [`Self::set_part_damage`]. A hidden or
    /// unknown part is absent, as every live-state read is, and a part whose
    /// group is gone is absent with it.
    ///
    /// `PRIM_DAMAGE`'s amount is the production caller (Q504): the getter case
    /// at `LSLSystemAPI.cs` 9162-9166 answers `PrimDamage(part)` and
    /// `DAMAGE_TYPE_GENERIC`, and `PrimDamage` (6716) is
    /// `Math.Max(0f, part.ParentGroup?.Damage ?? 0f)`. The pin reads the value
    /// back through the same helper for `llDetectedDamage`'s detect record,
    /// which is Q493's and not merged, and the scene's collision damage reads
    /// `ParentGroup.Damage` too, where Ferroan's collision batch takes its
    /// contacts from a caller callback and so has no seat for it.
    pub(crate) fn part_damage(&self, local_id: u32) -> Option<f32> {
        if self.hidden(local_id) {
            return None;
        }
        let root = self.root_local(local_id)?;
        {
            let runtime = self.runtime();
            if let Some(prim) = runtime.parts.get(&root) {
                return Some(prim.part.damage);
            }
            if let Some(&value) = runtime.damage.get(&root) {
                return Some(value);
            }
        }
        let &index = self.by_local_id.get(&root)?;
        Some(self.parts[index].snapshot.damage)
    }

    /// `group.Damage = Math.Clamp(damage, 0f, 100f)` as `PrimSetDamage` writes
    /// it (`LSLSystemAPI.cs` 6708-6714 at Pin10, through `llSetDamage`'s
    /// `if (m_host == null) return;` at 6696-6700), the clamp the caller has
    /// already run — this stores what it is handed, on the root, as the pin's
    /// group property does. The pin marks no group changed and keeps no column,
    /// so this stamps nothing either and the write reaches a backup with the
    /// next edit that does dirty the root, as in C#. A runtime part takes the
    /// value on its live part; an admitted part takes it on the runtime overlay
    /// [`Self::part_damage`] reads back, the admitted group staying immutable. A
    /// hidden or unknown part changes nothing and answers false, the pin's null
    /// host; so does a part whose group is gone, because the pin's
    /// `part.ParentGroup` null check returns before the write.
    pub(crate) fn set_part_damage(&self, local_id: u32, damage: f32) -> bool {
        if self.hidden(local_id) {
            return false;
        }
        let Some(root) = self.root_local(local_id) else {
            return false;
        };
        let stored = self.by_local_id.contains_key(&root);
        let mut runtime = self.runtime();
        if let Some(prim) = runtime.parts.get_mut(&root) {
            prim.part.damage = damage;
            return true;
        }
        if !stored {
            return false;
        }
        runtime.damage.insert(root, damage);
        true
    }

    // ── Q504's spin overlay: `s_primOmegas` ──────────────────────────────
    //
    // The pin's table is `ConditionalWeakTable<SceneObjectPart, PrimOmegaSet>`
    // (`LSLSystemAPI.cs` 11235 at Pin10 7dbaf74dd6), keyed by the prim and
    // holding "Not saved… the scene keeps only the angular velocity". Ferroan
    // keeps the angular velocity on the part, as Q467 already does, and this
    // overlay is the unsaved half beside it.

    /// `PrimTargetOmega`'s `s_primOmegas.AddOrUpdate` (11218-11226): the spin
    /// set Q504's `PRIM_OMEGA` rule and Q467's `llTargetOmega` last wrote on one
    /// prim. The caller has already run `UpdateAngularVelocity` and so knows the
    /// omega the part now holds; `set.omega` arrives as that value, past the
    /// `AngularVelocity` setter's NaN and infinity guard (`SceneObjectPart.cs`
    /// 1110-1113), which is what the pin reads back off `part.AngularVelocity`
    /// for the same purpose at 11225.
    ///
    /// The pin updates the entry **whatever** `UpdateAngularVelocity` did with
    /// the omega — its `NotEqual` gate (1081-1082) skips the write and not the
    /// table — so this stores unconditionally too. A hidden or unknown part takes
    /// no entry: the pin's null host runs no rule at all, and a part the region
    /// does not hold has no live field for the entry to describe.
    pub(crate) fn note_omega(&self, local_id: u32, set: OmegaSet) {
        if self.hidden(local_id) {
            return;
        }
        if !self.by_local_id.contains_key(&local_id)
            && !self.runtime().parts.contains_key(&local_id)
        {
            return;
        }
        self.runtime().omega.insert(local_id, set);
    }

    /// `s_primOmegas.TryGetValue` (11247): the entry for one prim, or `None`
    /// for the pin's absent one — a prim no script has spun since the region
    /// started, or one whose entry retired with it.
    pub(crate) fn omega_set(&self, local_id: u32) -> Option<OmegaSet> {
        if self.hidden(local_id) {
            return None;
        }
        self.runtime().omega.get(&local_id).copied()
    }

    /// `PrimOmega` (11244-11259), `PRIM_OMEGA`'s read in SL's form: the axis
    /// normalised and the spin rate multiplied by the magnitude of the vector
    /// the write named, then the gain. Where the overlay still holds the write
    /// the prim spins from — its `omega` equal to the part's live angular
    /// velocity, compared component-wise the way C#'s `Vector3` equality is, so
    /// a NaN never matches itself — that is what was set, and a zero-length axis
    /// reads as the zero vector with the stored spin rate times zero. Otherwise
    /// the scene has only the angular velocity: its own direction and its own
    /// rate, and a gain of 1 for a spin and 0 for none.
    ///
    /// A hidden or unknown part is absent, as every live-state read is. The
    /// physical-actor branch the pin's `AngularVelocity` getter takes (1101-1105)
    /// has no counterpart here — D147 puts the actor seam with the physics row —
    /// so the live value is the part's own field.
    pub(crate) fn prim_omega(&self, local_id: u32) -> Option<([f32; 3], f32, f32)> {
        let omega = self.script_part(local_id)?.angular_velocity;
        if let Some(set) = self.omega_set(local_id)
            && set.omega == omega
        {
            let length = set.axis.iter().map(|c| c * c).sum::<f32>().sqrt();
            return Some((
                divide_axis(set.axis, length),
                set.spinrate * length,
                set.gain,
            ));
        }
        let rate = omega.iter().map(|c| c * c).sum::<f32>().sqrt();
        Some((
            divide_axis(omega, rate),
            rate,
            if rate > 0.0 { 1.0 } else { 0.0 },
        ))
    }

    // ── The Q467 look-at and spin writes ─────────────────────────────────
    //
    // The pin's bodies these run: `SceneObjectPart.RotLookAt` (3329-3359 at
    // Pin10) arms the root's APID fields, `SceneObjectGroup.StopLookAt`
    // (3846-3859) and `SceneObjectPart.StopLookAt` (3377-3394) switch a
    // running look-at off and zero the root's spin only when it was active,
    // `SceneObjectPart.UpdateRotation` (5188-5199) through the
    // `RotationOffset` setter (1011-1042) is the script's own rotation write,
    // and `UpdateAngularVelocity`/`ApplyAngularVelocity` (1076-1094) is the
    // spin write. The frame's handlers own the guards the pin runs before
    // them — the null host, the deleted group, `UsesPhysics`,
    // `IsAttachment` — because those read the root's flags and the attach
    // registry, not the part.

    /// `RotLookAt`'s field writes (3345-3358): damping, strength and target
    /// go in whatever they are, and the activation rides the refusal's own
    /// comparison — the pin returns at `APIDStrength <= 0` (3349-3353) after
    /// the fields are written, so a part armed before keeps its active flag,
    /// one never armed stays inactive, and a NaN strength falls through the
    /// comparison and arms with the NaN standing in its field. The actor
    /// writes the pin comments out (3820-3828) have no counterpart, and
    /// `QueueForUpdateCheck` (3358) feeds the per-frame `UpdateLookAt` pump
    /// (5659) this turn does not run: [docs/found/Q467.md] records both
    /// gaps.
    pub(crate) fn arm_look_at(&self, root_id: u32, target: [f32; 4], strength: f32, damping: f32) {
        let mut runtime = self.runtime();
        let arm = runtime.look_at.entry(root_id).or_default();
        arm.damping = damping;
        arm.strength = strength;
        arm.target = target;
        // The pin's own refusal (3349-3353), in the pin's own shape: return
        // at `<= 0` after the fields are written. A NaN strength is
        // incomparable - the comparison false for it - and falls through to
        // the activation, which a `> 0` test would leave below.
        if strength <= 0.0 {
            return;
        }
        arm.active = true;
    }

    /// `StopLookAt`'s switch-off (3389-3393): answers whether the root's
    /// look-at was active and lowers the flag either way. The pin zeroes the
    /// angular velocity only when the part was active, no rotate-drag holds
    /// a spin and no actor-held target was released; the drag never exists
    /// here, and the release answers false every turn — no per-frame pump
    /// gives an actor a rotation target, so `ReleaseRotationTarget` (5783-
    /// 5795) always finds nothing — which leaves the active flag as the
    /// whole condition. The group-level actor switch (3852-3855) is inert
    /// the same turn: no `PhysActor` holds a target.
    pub(crate) fn stop_look_at(&self, root_id: u32) -> bool {
        let mut runtime = self.runtime();
        let Some(arm) = runtime.look_at.get_mut(&root_id) else {
            return false;
        };
        let active = arm.active;
        arm.active = false;
        active
    }

    /// The arm one part's own look-at state reads as, for Q467's replay
    /// read-back: the pin's `TryGetLookAt` (770-776) answers the addressed
    /// part's fields, and only the root is ever armed, so a child answers
    /// the defaults.
    #[cfg(test)]
    pub(crate) fn look_at_arm(&self, local_id: u32) -> LookAtArm {
        self.runtime()
            .look_at
            .get(&local_id)
            .copied()
            .unwrap_or_default()
    }

    /// `llTarget`'s registration (Q466): the pin's
    /// `RegisterTargetWaypoint` (`SceneObjectGroup.cs` 6316-6347 at Pin10),
    /// which stores the tolerance squared, grows the script's shared handle
    /// list under the eight cap and answers the handle the region's one id
    /// allocator gave it. `handle` is `SceneBase.AllocateIntId`'s answer
    /// (295-298), the counter `AllocateLocalId` shares, so the handles
    /// interleave with the prims' local ids as the pin's do.
    pub(crate) fn register_pos_target(
        &self,
        root_id: u32,
        script: Uuid,
        target: [f32; 3],
        tolerance: f32,
        handle: i32,
    ) -> crate::targets::Registered {
        let mut runtime = self.runtime();
        let registries = runtime.targets.entry(root_id).or_default();
        registries.register_pos(script, target, tolerance, handle)
    }

    /// `llRotTarget`'s registration (Q466): the pin's
    /// `RegisterRotTargetWaypoint` (6264-6295), which stores the tolerance raw
    /// in radians and shares the position kind's handle list and cap.
    pub(crate) fn register_rot_target(
        &self,
        root_id: u32,
        script: Uuid,
        target: [f32; 4],
        tolerance: f32,
        handle: i32,
    ) -> crate::targets::Registered {
        let mut runtime = self.runtime();
        let registries = runtime.targets.entry(root_id).or_default();
        registries.register_rot(script, target, tolerance, handle)
    }

    /// `llTargetRemove` (Q466): the pin's `UnregisterTargetWaypoint`
    /// (6349-6367). A handle the position registry does not hold removes
    /// nothing and answers false, and the rotation registry is never consulted.
    pub(crate) fn unregister_pos_target(&self, root_id: u32, handle: i32) -> bool {
        let mut runtime = self.runtime();
        let Some(registries) = runtime.targets.get_mut(&root_id) else {
            return false;
        };
        let removed = registries.unregister_pos(handle);
        // The pin's trailing test (6364): the group leaves the scene's walk
        // only once both registries are empty. The walk's membership is this
        // map's, so an emptied root leaves it here rather than in a separate
        // set, and the two agree because nothing else inserts a waypoint.
        if registries.is_empty() {
            runtime.targets.remove(&root_id);
        }
        removed
    }

    /// `llRotTargetRemove` (Q466): the pin's `UnRegisterRotTargetWaypoint`
    /// (6297-6314), the mirror image.
    pub(crate) fn unregister_rot_target(&self, root_id: u32, handle: i32) -> bool {
        let mut runtime = self.runtime();
        let Some(registries) = runtime.targets.get_mut(&root_id) else {
            return false;
        };
        let removed = registries.unregister_rot(handle);
        if registries.is_empty() {
            runtime.targets.remove(&root_id);
        }
        removed
    }

    /// The pin's `RemoveScriptTargets` (6369-6387), reached from
    /// `SceneObjectPart.RemoveScriptEvents` (3212-3229) when the script's own
    /// event mask carried `anyTarget` (`SceneObjectGroup.cs` 156): the script
    /// leaving, the object derezzing or a crossing taking it. Every handle the
    /// script holds leaves both registries.
    ///
    /// The pin also takes the group out of the scene's walk here,
    /// unconditionally and outside the `if` (6385), so one script leaving can
    /// stop the check for another script's surviving targets on the same
    /// object; this keeps that over-reach by dropping the root's entry only
    /// when both registries are empty, and [docs/found/Q466.md](../../../docs/found/Q466.md)
    /// records the divergence and the case that would show it.
    ///
    /// Nothing calls it yet, and the reason is the frame's shape rather than an
    /// oversight this row can close: the pin reaches this from the part that
    /// owns the item, and Ferroan's script derez runs on the script thread over
    /// the held id — the `Request::DerezScript` arm at `frame.rs` 12841, which
    /// hands the item to `thread.derez_async` and touches no stored state — so
    /// no frame-thread path learns that one script left while its object
    /// stayed. A root whose script left keeps its entry and its handles. The
    /// cost is that memory and the walk's arithmetic over it, and not a post to
    /// a script that is gone: the thread looks the item up in its own started
    /// set (`ferroan_scripting::thread`'s `Command::PostTarget` arm) and drops a
    /// post to an item it no longer holds, as the pin's `PostScriptEvent`
    /// answers false and the pump ignores it. §4 of the found doc records the
    /// gap.
    #[allow(dead_code)]
    pub(crate) fn remove_script_targets(&self, root_id: u32, script: Uuid) {
        let mut runtime = self.runtime();
        let Some(registries) = runtime.targets.get_mut(&root_id) else {
            return;
        };
        registries.remove_script(script);
        if registries.is_empty() {
            runtime.targets.remove(&root_id);
        }
    }

    /// The pin's event-mask clear (3090-3116): when the object's scripts
    /// between them advertise neither of a kind's two events, that kind's whole
    /// registry is emptied for every script on the object. Ferroan has no
    /// per-group aggregated event mask this turn, so this has no production
    /// trigger yet; [docs/found/Q466.md](../../../docs/found/Q466.md) records
    /// the gap.
    ///
    /// Until that row lands a registry the pin would have cleared keeps its
    /// waypoints, and the walk's per-session handler-mask gate
    /// (`ferroan_scripting::executor::session_handles_target`) is what keeps the
    /// part a recording observes right: a script that declares no handler for an
    /// event hears nothing from it either way.
    #[allow(dead_code)]
    pub(crate) fn clear_target_kind(&self, root_id: u32, rot: bool) {
        let mut runtime = self.runtime();
        let Some(registries) = runtime.targets.get_mut(&root_id) else {
            return;
        };
        registries.clear_kind(rot);
        if registries.is_empty() {
            runtime.targets.remove(&root_id);
        }
    }

    /// The roots that hold a waypoint, in local-id order — the counterpart of
    /// the pin's `m_groupsWithTargets` walk (`Scene.cs` 2048-2082), whose own
    /// iteration is a `HashSet<UUID>`'s and so unordered. The order matters
    /// only across roots, and a recording that carries more than one root with
    /// targets would be recording the pin's hash order;
    /// [docs/found/Q466.md](../../../docs/found/Q466.md) records it. An empty
    /// answer costs one map lookup and no allocation, which is the whole cost
    /// of the per-frame walk in a region with no targets.
    pub(crate) fn target_roots(&self) -> Vec<u32> {
        let runtime = self.runtime();
        let mut roots: Vec<u32> = runtime
            .targets
            .keys()
            .filter(|root| !runtime.targets[*root].is_empty())
            .copied()
            .collect();
        roots.sort_unstable();
        roots
    }

    /// One root's registries, for the walk's check. A clone, bounded by the
    /// eight-per-script cap times the object's scripts; the walk runs only for
    /// the roots [`Self::target_roots`] answered.
    pub(crate) fn targets_of(&self, root_id: u32) -> Option<crate::targets::TargetRegistries> {
        self.runtime().targets.get(&root_id).cloned()
    }

    // ── Q466a: move-to-target, hover and buoyancy (P4.G8.3a) ─────────────
    //
    // The pin's group-level half of the split row: `SceneObjectGroup`'s
    // `m_scriptMove*` fields (3663-3720) and its `SetHoverHeight` remember
    // (3866-3911) at Pin10 7dbaf74dd6, plus the root part's `m_buoyancy`
    // (`SceneObjectPart.cs` 1730-1758). The actor-level half rides the
    // physics worker. Every writer takes the root's local id: the pin's
    // calls all route through `ParentGroup` and its `RootPart`, so a child's
    // address lands on the root here too, as the frame's handlers resolve it
    // before calling.

    /// The pin's `m_scriptMove*` write (Q466a): `MoveToTarget`'s remember,
    /// active with the target and the tau (`SceneObjectGroup.cs` 3683-3685).
    pub(crate) fn set_move_state(&self, root: u32, state: MoveState) {
        self.runtime().move_state.insert(root, state);
    }

    /// The pin's `StopMoveToTarget` clear (Q466a): `m_scriptMoveActive =
    /// false`, the remembered target and tau staying (3698-3720, the clear
    /// at 3709 — before the grabbed check and the actor write, so the clear
    /// runs whatever the root holds). A root that never asked keeps no
    /// entry.
    pub(crate) fn clear_move_active(&self, root: u32) {
        let mut runtime = self.runtime();
        if let Some(state) = runtime.move_state.get_mut(&root) {
            state.active = false;
        }
    }

    /// The pin's `ScheduleTerseUpdate` (SceneObjectPart.cs 3442-3469) as a
    /// ride with no content change: `llStopMoveToTarget`'s terse update —
    /// "send a stop information" (SceneObjectGroup.cs 3718) — runs on the
    /// non-attachment path whatever the root holds, and its observable
    /// effect is the pseudo-CRC bump and `HasGroupChanged` the update
    /// machinery reads. The counterpart is the block revise and the root
    /// stamp `store_edit` rides — the same ride
    /// [`Self::script_update_rotation`] and [`Self::script_angular_velocity`]
    /// take, with no field written. A hidden or unknown root runs nothing,
    /// as the pin's null-parent, deleted and null-scene guards do.
    pub(crate) fn schedule_terse_update(&self, local_id: u32) {
        if self.hidden(local_id) {
            return;
        }
        if let Some((_links, back)) = self.gather_edit(local_id) {
            self.store_edit(back);
        }
    }

    /// One root's move state for the replay's read-back (Q466a): `None` for
    /// the untouched group, whose pin fields hold their defaults. Tests only:
    /// production reads the group's ask through the worker's own record, and
    /// the frame's check reads the registries, not this.
    #[cfg(test)]
    pub(crate) fn move_state(&self, root: u32) -> Option<MoveState> {
        self.runtime().move_state.get(&root).copied()
    }

    /// The pin's `m_scriptHover*` write (Q466a): `SetHoverHeight`'s remember
    /// (`SceneObjectGroup.cs` 3885-3892) — a nonzero height remembers all
    /// five fields, a zero height only clears the active flag, so `StopHover`
    /// and a zero-height set leave the remembered height, type, tau and
    /// repel as they were.
    pub(crate) fn set_hover_state(
        &self,
        root: u32,
        height: f32,
        hover_type: u8,
        tau: f32,
        repel: bool,
    ) {
        let mut runtime = self.runtime();
        let mut state = runtime.hover_state.get(&root).copied().unwrap_or_default();
        // `m_scriptHoverActive = height != 0f` and the remember inside it
        // (3885-3892): NaN is not zero, so a NaN height remembers as active,
        // exactly as C#'s `!=` reads it.
        state.active = height != 0.0;
        if state.active {
            state.height = height;
            state.hover_type = hover_type;
            state.tau = tau;
            state.repel = repel;
        }
        runtime.hover_state.insert(root, state);
    }

    /// One root's hover state for the replay's read-back (Q466a): `None` for
    /// the untouched group, whose pin fields hold their defaults. Tests only,
    /// as [`Self::move_state`]'s is.
    #[cfg(test)]
    pub(crate) fn hover_state(&self, root: u32) -> Option<HoverState> {
        self.runtime().hover_state.get(&root).copied()
    }

    /// The pin's root `m_buoyancy` write (Q466a): the part setter's last step
    /// (`SceneObjectPart.cs` 1730-1758), which every path that reaches the
    /// root stores — actor or not, attachment routed to the wearer or not.
    pub(crate) fn set_buoyancy(&self, root: u32, value: f32) {
        self.runtime().buoyancy.insert(root, value);
    }

    /// One root's stored buoyancy (Q466a), 0 for a root no set touched — the
    /// placement's `PrimDynamics` reads the overlay through `physics_prims`,
    /// and this is the test's read-back, beside that read. Tests only, as
    /// [`Self::move_state`]'s is.
    #[cfg(test)]
    pub(crate) fn buoyancy(&self, root: u32) -> f32 {
        self.runtime().buoyancy.get(&root).copied().unwrap_or(0.0)
    }

    /// The pin's `lastTouchTime` stamp (Q859): `ObjectGrabHandler`
    /// (`SceneObjectGroup.cs` 2970-2987) writes `Util.GetTimeStampMS()` when the
    /// grabbed part — or, for a root grab, the root alone — holds an `anytouch`
    /// script event, and `GrabMovement`'s non-physical branch (4923-4936) writes
    /// the same reading when it refuses a drag inside the window and 0 when it
    /// admits one. The clock is the one `Scene::collision_now_ms` reads, which
    /// `frame/scene_state.rs` records as carrying the pin's `GetTimeStampMS` for
    /// the group windows.
    pub(crate) fn set_last_touch(&self, root: u32, when_ms: i64) {
        self.runtime().last_touch.insert(root, when_ms);
    }

    /// One root's stored `lastTouchTime` (Q859), 0 for a root no grab stamped —
    /// the field's own initialiser at 4850, which the window reads as "just now"
    /// only while the region has run for less than 250 ms. `GrabMovement`'s
    /// non-physical branch reads it on every drag update.
    pub(crate) fn last_touch(&self, root: u32) -> i64 {
        self.runtime().last_touch.get(&root).copied().unwrap_or(0)
    }

    /// `UpdateRotation` (5188-5199) through the `RotationOffset` setter
    /// (1011-1042): the raw target is gated against the stored rotation with
    /// C#'s component `!=` — a NaN target differs from anything, a positive
    /// zero does not differ from a negative one — and the stored rotation is
    /// the target normalized by the library's own formula
    /// ([`crate::look_at::normalize_quat`], the setter's `Normalize` at
    /// 1014-1015). The write revises the held block at the CRC
    /// `ScheduleTerseUpdate` (3442-3469) advances and stamps the root the
    /// way `HasGroupChanged` does; the actor writes (1017-1035) have no
    /// counterpart this turn. `false` is the pin's no-write: a hidden or
    /// unknown part, or the gate refusing an equal target.
    pub(crate) fn script_update_rotation(&self, local_id: u32, rot: [f32; 4]) -> bool {
        if self.hidden(local_id) {
            return false;
        }
        let Some((_links, mut back)) = self.gather_edit(local_id) else {
            return false;
        };
        let Some(part) = back.part_mut(local_id) else {
            return false;
        };
        if part.rotation == rot {
            return false;
        }
        part.rotation = crate::look_at::normalize_quat(rot);
        self.store_edit(back);
        true
    }

    /// `ApplyAngularVelocity` (1089-1094): the guarded store — the setter's
    /// `IsNanOrInfinity` zeroing (1110-1113, `Util.cs` 673) — and the block
    /// revision and root stamp the pin's `ScheduleTerseUpdate` and
    /// `HasGroupChanged` ride with. The `NotEqual` gate at 1081 and the
    /// rotate-drag's `RecordScriptOmega` refusal (5165-5177) belong to the
    /// caller and to a drag this scene never holds; the actor write
    /// (1109-1113) has no counterpart this turn. `false` is the pin's null
    /// host: a hidden or unknown part.
    pub(crate) fn script_angular_velocity(&self, local_id: u32, omega: [f32; 3]) -> bool {
        if self.hidden(local_id) {
            return false;
        }
        let Some((_links, mut back)) = self.gather_edit(local_id) else {
            return false;
        };
        let Some(part) = back.part_mut(local_id) else {
            return false;
        };
        part.angular_velocity = if crate::look_at::is_nan_or_infinity(omega) {
            [0.0, 0.0, 0.0]
        } else {
            omega
        };
        self.store_edit(back);
        true
    }

    /// `StopLookAt`'s zeroing (3391): `AngularVelocity = Vector3.Zero` is a
    /// direct property set — no `ScheduleTerseUpdate`, no `HasGroupChanged` —
    /// so this writes the state and revises, offers and stamps nothing. The
    /// held block keeps the omega it was last revised with, and the next edit
    /// that revises a block carries the zero, as the pin's next scheduled
    /// update does. A runtime part takes the zero on its live field; an
    /// admitted part takes it on the posed overlay over the block it already
    /// holds, the way the animation insert rides one. The setter's actor
    /// write (1109-1113) has no counterpart this turn.
    pub(crate) fn zero_angular_velocity_silent(&self, local_id: u32) {
        if self.hidden(local_id) {
            return;
        }
        {
            let mut runtime = self.runtime();
            if let Some(prim) = runtime.parts.get_mut(&local_id) {
                prim.part.angular_velocity = [0.0; 3];
                return;
            }
        }
        let Some(&index) = self.by_local_id.get(&local_id) else {
            return;
        };
        let Some(entry) = self.parts.get(index) else {
            return;
        };
        let mut runtime = self.runtime();
        let mut part = (*entry.snapshot).clone();
        let mut update = Arc::clone(&entry.update);
        if let Some(posed) = runtime.posed.get(&local_id) {
            part = (*posed.part).clone();
            update = Arc::clone(&posed.update);
        }
        part.angular_velocity = [0.0; 3];
        runtime.posed.insert(
            local_id,
            PosedPart {
                part: Arc::new(part),
                update,
            },
        );
    }

    /// The rotation, spin and look-at state Q467's replay reads back after
    /// the script's calls landed: the part through [`Self::script_part`]'s
    /// resolution, the arm through the runtime map. A hidden or unknown part
    /// is absent, as every live-state read is.
    #[cfg(test)]
    pub(crate) fn part_look_at_state(&self, local_id: u32) -> Option<PartLookAtState> {
        let part = self.script_part(local_id)?;
        Some(PartLookAtState {
            rotation: part.rotation,
            angular_velocity: part.angular_velocity,
            look_at: self.look_at_arm(local_id),
        })
    }

    /// The status state Q469's replay reads back after the script's calls
    /// landed: the part through [`Self::script_part`]'s resolution, the flag
    /// bits read the way the recording's lines carry them — `physics`,
    /// `phantom` and `cast_shadows` off the stored word, `volume_detect`
    /// through [`crate::prim_flags::volume_on`], the pin's
    /// `VolumeDetectActive` bit (`SceneObjectPart.cs` 310-312), and the four
    /// material floats as stored. A hidden or unknown part is absent, as every
    /// live-state read is.
    #[cfg(test)]
    pub(crate) fn part_status_state(&self, local_id: u32) -> Option<PartStatusState> {
        let part = self.script_part(local_id)?;
        Some(PartStatusState {
            flags: part.flags,
            physics: part.flags & crate::prim_flags::PHYSICS != 0,
            phantom: part.flags & crate::prim_flags::PHANTOM != 0,
            volume_detect: crate::prim_flags::volume_on(&part),
            cast_shadows: part.flags & crate::prim_flags::CAST_SHADOWS != 0,
            block_grab: part.block_grab,
            die_at_edge: part.die_at_edge,
            return_at_edge: part.return_at_edge,
            status_sandbox: part.status_sandbox,
            axis_locks: part.rotation_axis_locks,
            pass_collisions: part.pass_collisions,
            collision_filter_type: part.collision_filter_type,
            collision_filter_name: part.collision_filter_name.clone(),
            gravity_modifier: part.gravity_modifier,
            restitution: part.restitution,
            friction: part.friction,
            density: part.density,
        })
    }

    /// The three part-camera fields Q480d's replay reads back after the
    /// script's calls landed: the part through [`Self::script_part`]'s
    /// resolution, so a runtime part reports its live state and an admitted
    /// one the state its own script wrote, exactly as
    /// [`Self::part_status_state`] does for Q469's. A hidden or unknown part is
    /// absent, as every live-state read is.
    #[cfg(test)]
    pub(crate) fn part_camera_state(&self, local_id: u32) -> Option<PartCameraState> {
        let part = self.script_part(local_id)?;
        Some(PartCameraState {
            camera_eye: part.camera_eye,
            camera_at: part.camera_at,
            force_mouselook: part.force_mouselook,
        })
    }

    /// The vehicle parameter store the addressed part carries right now (Q472's
    /// `llGetVehicleFlags`). The pin holds it on `SceneObjectPart.VehicleParams`
    /// (`SceneObjectPart.cs` 3847-3859, a plain property over `m_vehicleParams`),
    /// `null` until `SetVehicleType` runs a type other than `TYPE_NONE`
    /// (3874-3897), and the region store persists it as the `Vehicle` column.
    /// A runtime part reports its live store; an admitted part reports the store
    /// its own script wrote (`runtime.vehicle`), over the record the region load
    /// read. The posed overlay is not consulted: a vehicle store is not a viewer
    /// edit, so no `apply_change` writes one. A hidden part is absent, as every
    /// live-state read is.
    pub(crate) fn part_vehicle(&self, local_id: u32) -> Option<Option<Vehicle>> {
        if self.hidden(local_id) {
            return None;
        }
        {
            let runtime = self.runtime();
            if let Some(prim) = runtime.parts.get(&local_id) {
                return Some(prim.part.vehicle.clone());
            }
            if let Some(store) = runtime.vehicle.get(&local_id) {
                return Some(store.clone());
            }
        }
        let &index = self.by_local_id.get(&local_id)?;
        let entry = self.parts.get(index)?;
        Some(entry.snapshot.vehicle.clone())
    }

    /// Whether the addressed part is a vehicle, as the pin's hand-off reads it:
    /// `m_vehicleParams` exists with a `Type` other than `TYPE_NONE`
    /// (`SceneObjectPart.cs` 5143 at Pin10), the test that keeps a stored force
    /// and torque off a new vehicle actor. [`Self::part_vehicle`] answers the
    /// store, and a script's `TYPE_NONE` leaves it `None` (3874-3897), so the
    /// kind this reads is a store a region load restored rather than one it
    /// wrote. A hidden or unknown part answers false; the sync that asks this
    /// places no body for one either, [`Self::physics_prims`] answering no
    /// prims for a hidden root.
    pub(crate) fn root_is_vehicle(&self, local_id: u32) -> bool {
        match self.part_vehicle(local_id) {
            Some(Some(vehicle)) => vehicle.kind != crate::vehicle::TYPE_NONE,
            _ => false,
        }
    }

    /// One part's vehicle parameter store, as a script's vehicle call leaves it
    /// (Q472). The pin assigns `SceneObjectPart.m_vehicleParams` and marks no
    /// group changed — `SetVehicleType`, `SetVehicleFlags` and the three
    /// parameter setters (3874-3962) stamp nothing — so this stamps nothing
    /// either and the write reaches a backup with the next edit that does dirty
    /// the root, as in C#. A runtime part takes the store on its live part; an
    /// admitted part takes it on the runtime overlay [`Self::part_vehicle`]
    /// reads back, the admitted group staying immutable. A hidden or unknown
    /// part changes nothing and answers false, the pin's null host.
    pub(crate) fn set_vehicle(&self, local_id: u32, store: Option<Vehicle>) -> bool {
        if self.hidden(local_id) {
            return false;
        }
        let stored = self.by_local_id.contains_key(&local_id);
        let mut runtime = self.runtime();
        if let Some(prim) = runtime.parts.get_mut(&local_id) {
            prim.part.vehicle = store;
            return true;
        }
        if !stored {
            return false;
        }
        runtime.vehicle.insert(local_id, store);
        true
    }

    /// The part a scene call reads render materials and overrides from
    /// (Q505), and the live part Q506's sit-flag, UUID and part-state reads
    /// see: the live runtime part, the posed overlay over the admitted
    /// snapshot, or the snapshot — the resolution [`Self::part_scale`] runs for
    /// `llGetScale`, so a render material or override the part's own script
    /// wrote reads back. A hidden or unknown part is absent, and the null host
    /// answers for it.
    pub(crate) fn script_part(&self, local_id: u32) -> Option<ObjectPart> {
        if self.hidden(local_id) {
            return None;
        }
        {
            let runtime = self.runtime();
            if let Some(prim) = runtime.parts.get(&local_id) {
                return Some(prim.part.clone());
            }
        }
        let &index = self.by_local_id.get(&local_id)?;
        let entry = self.parts.get(index)?;
        let part = self
            .runtime()
            .posed
            .get(&local_id)
            .map(|posed| Arc::clone(&posed.part))
            .unwrap_or_else(|| Arc::clone(&entry.snapshot));
        Some((*part).clone())
    }

    /// The ids of the addressed part's script items, in the inventory's own
    /// order (Q440's fan-out walk): the rows the pin's `DrainPrimLane` posts
    /// to, its `AssetType.LSLText` filter (`PhloxEngine.cs` 2036-2044 at
    /// Pin10, the clone-and-walk the row's limit line cites). The read
    /// resolves with [`Self::script_part`]'s order — runtime first, then the
    /// posed overlay over the admitted snapshot, then the snapshot — and
    /// clones neither the part nor its inventory: the walk runs on the frame
    /// thread once per `linkset_data` post over a group of up to
    /// `region.linkset-prims` parts, and where the pin's own lane clones the
    /// part's whole task inventory per prim, this read takes only the id of
    /// each row it offers, so the per-event work stays inside the group's
    /// stored inventory the two factor bounds name — `region.linkset-prims`
    /// parts and `object.task-items` items per part — with the ids the event
    /// holds bounded by the fan-out's own count. `None` when the part is
    /// hidden or unknown, as [`Self::script_part`] answers for it; `Some`
    /// empty when the part holds no script row.
    pub(crate) fn script_item_ids(&self, local_id: u32) -> Option<Vec<Uuid>> {
        if self.hidden(local_id) {
            return None;
        }
        {
            let runtime = self.runtime();
            if let Some(prim) = runtime.parts.get(&local_id) {
                return Some(lsl_item_ids(&prim.part.items));
            }
        }
        let &index = self.by_local_id.get(&local_id)?;
        let entry = self.parts.get(index)?;
        {
            let runtime = self.runtime();
            if let Some(posed) = runtime.posed.get(&local_id) {
                return Some(lsl_item_ids(&posed.part.items));
            }
        }
        Some(lsl_item_ids(&entry.snapshot.items))
    }

    /// The grant one script item of the addressed part carries (Q476): the
    /// `TaskInventoryItem.PermsGranter` and `PermsMask` the pin's
    /// `GetInventorySelf` hands to the permission-gated calls
    /// (`LSLSystemAPI.cs` 527-554 at Pin10 — the item the script is stored
    /// in, and only an item whose asset type is `AssetType.LSLText`). `None`
    /// when the part is hidden or unknown, the item is not the part's, or the
    /// item is not a script item: the pin's null item, whose branches the
    /// gated calls answer silent. The resolution is [`Self::script_part`]'s —
    /// runtime first, then the posed overlay over the admitted snapshot, then
    /// the snapshot — without cloning the part: the two words read here are
    /// runtime-only state the stores never keep (`objects::InventoryItem`).
    pub(crate) fn part_item_grant(&self, local_id: u32, item_id: Uuid) -> Option<(Uuid, i32)> {
        if self.hidden(local_id) {
            return None;
        }
        {
            let runtime = self.runtime();
            if let Some(prim) = runtime.parts.get(&local_id) {
                return script_item_grant(&prim.part.items, item_id);
            }
        }
        let &index = self.by_local_id.get(&local_id)?;
        let entry = self.parts.get(index)?;
        {
            let runtime = self.runtime();
            if let Some(posed) = runtime.posed.get(&local_id) {
                return script_item_grant(&posed.part.items, item_id);
            }
        }
        script_item_grant(&entry.snapshot.items, item_id)
    }

    /// The name of the inventory row the addressed part holds under `item_id`,
    /// when that row is a script item (Q495): `GetInventorySelf`
    /// (`LSLSystemAPI.cs` 527-555 at Pin10) reads the host's task inventory
    /// under `m_itemID` and answers the row only when `item.Type == 10`, the
    /// LSLText asset type, and `llGetScriptName` (1850) answers that row's
    /// `Name`. `None` when the part is hidden or unknown, holds no such row,
    /// or holds one that is not a script item — the pin's null item, whose
    /// caller answers the empty string. The resolution is
    /// [`Self::script_item_facts`]'s: runtime first, then the posed overlay
    /// over the admitted snapshot, then the snapshot, and the asset-type test
    /// is [`script_item_grant`]'s, as the pin's is the same `Type == 10`.
    pub(crate) fn script_item_name(&self, local_id: u32, item_id: Uuid) -> Option<String> {
        if self.hidden(local_id) {
            return None;
        }
        {
            let runtime = self.runtime();
            if let Some(prim) = runtime.parts.get(&local_id) {
                return script_item_name(&prim.part.items, item_id);
            }
        }
        let &index = self.by_local_id.get(&local_id)?;
        let entry = self.parts.get(index)?;
        {
            let runtime = self.runtime();
            if let Some(posed) = runtime.posed.get(&local_id) {
                return script_item_name(&posed.part.items, item_id);
            }
        }
        script_item_name(&entry.snapshot.items, item_id)
    }

    /// The OSSL gate's item facts for one inventory row of the addressed
    /// part (Q533's review round): the row the pin's `OsslItem` names —
    /// `m_host?.Inventory?.GetInventoryItem(m_itemID)` (`LSLSystemAPI.cs`
    /// 11746 at Pin10), the host's inventory row under the item id the
    /// drive's context carries (Q476) — resolved with
    /// [`Self::script_part`]'s order: runtime first, then the posed overlay
    /// over the admitted snapshot, then the snapshot. The four fields are
    /// [`gate_item_facts`]'s, and as there the read makes no asset-type
    /// check — the pin's gate path goes through `GetInventoryItem`, whose
    /// only refusal is a row the part does not hold. `None` when the part is
    /// hidden or unknown or holds no such row: the pin's null item, whose
    /// branches the gate refuses.
    pub(crate) fn script_item_facts(&self, local_id: u32, item_id: Uuid) -> Option<ItemFacts> {
        if self.hidden(local_id) {
            return None;
        }
        {
            let runtime = self.runtime();
            if let Some(prim) = runtime.parts.get(&local_id) {
                return gate_item_facts(&prim.part.items, item_id);
            }
        }
        let &index = self.by_local_id.get(&local_id)?;
        let entry = self.parts.get(index)?;
        {
            let runtime = self.runtime();
            if let Some(posed) = runtime.posed.get(&local_id) {
                return gate_item_facts(&posed.part.items, item_id);
            }
        }
        gate_item_facts(&entry.snapshot.items, item_id)
    }

    /// The `ExperienceID` of one task-inventory item of the addressed part,
    /// as `GetMetadataPostHandler` 996-1010 reads it (Q669):
    /// `m_Scene.GetSceneObjectPart(object_id)` and then
    /// `scene_object.Inventory.GetInventoryItem(item_id)`. The part resolves
    /// with [`Self::local_of_uuid`], the `GetSceneObjectPart` resolution
    /// (`Scene.cs` 5894), and the item reads in [`Self::script_item_facts`]'s
    /// layer order — runtime first, then the posed overlay over the admitted
    /// snapshot, then the snapshot — through [`item_experience_of`], whose
    /// read makes no asset-type check. `None` is the pin's undef: a part the
    /// scene does not hold (998) or an item the part does not hold (1002), a
    /// hidden part included. A held row answers its id even when the id is the
    /// zero UUID; the capability's empty map for a zero id is not this read's.
    pub(crate) fn item_experience(&self, object: Uuid, item: Uuid) -> Option<Uuid> {
        let local_id = self.local_of_uuid(object)?;
        if self.hidden(local_id) {
            return None;
        }
        {
            let runtime = self.runtime();
            if let Some(prim) = runtime.parts.get(&local_id) {
                return item_experience_of(&prim.part.items, item);
            }
        }
        let &index = self.by_local_id.get(&local_id)?;
        let entry = self.parts.get(index)?;
        {
            let runtime = self.runtime();
            if let Some(posed) = runtime.posed.get(&local_id) {
                return item_experience_of(&posed.part.items, item);
            }
        }
        item_experience_of(&entry.snapshot.items, item)
    }

    /// The root's `PrimFlags.Physics` bit for the addressed part, as
    /// `ParentGroup.UsesPhysics` reads it (`SceneObjectGroup.cs`
    /// 510-514, cited by `llSetScale`'s physical-prim no-op,
    /// `LSLSystemAPI.cs` 2043). A runtime member reports its live root and
    /// a stored child its group's root, resolving exactly as
    /// [`Self::describe`] does. A hidden part is absent.
    pub(crate) fn root_uses_physics(&self, local_id: u32) -> Option<bool> {
        self.root_flag_bit(local_id, PHYSICS)
    }

    /// `SceneObjectGroup.IsPhantom` (`SceneObjectGroup.cs` 498-501): the root
    /// part's `PrimFlags.Phantom` bit, read through the resolution
    /// [`Self::root_flag_bit`] runs. `OBJECT_PHANTOM` answers it (Q496).
    pub(crate) fn root_is_phantom(&self, local_id: u32) -> Option<bool> {
        self.root_flag_bit(local_id, PHANTOM)
    }

    /// `SceneObjectGroup.IsTemporary` (`SceneObjectGroup.cs` 523-526): the
    /// root part's `PrimFlags.TemporaryOnRez` bit, read the same way.
    /// `OBJECT_TEMP_ON_REZ` answers it (Q496).
    pub(crate) fn root_is_temporary(&self, local_id: u32) -> Option<bool> {
        self.root_flag_bit(local_id, TEMPORARY_ON_REZ)
    }

    /// One bit of the addressed part's group root's `PrimFlags`, as
    /// `ParentGroup.UsesPhysics`, `IsPhantom` and `IsTemporary` read theirs
    /// (`SceneObjectGroup.cs` 510-514, 498-501, 523-526). A runtime member
    /// reports its live root and a stored child its group's root, resolving
    /// exactly as [`Self::describe`] does. A hidden part is absent.
    fn root_flag_bit(&self, local_id: u32, bit: u32) -> Option<bool> {
        if self.hidden(local_id) {
            return None;
        }
        {
            let runtime = self.runtime();
            if runtime.parts.contains_key(&local_id) {
                // A member reports the linkset's root; a solo runtime prim
                // is its own root (Q71).
                let root_id = runtime.link_of.get(&local_id).copied().unwrap_or(local_id);
                let root = runtime.parts.get(&root_id)?;
                return Some(root.part.flags & bit != 0);
            }
        }
        let &index = self.by_local_id.get(&local_id)?;
        let entry = self.parts.get(index)?;
        // The group index is admitted and immutable, so this `.get` cannot
        // miss today; on a corrupt one it answers the missing part as `None`
        // — the pin's null host — instead of panicking the frame thread, as
        // `local_id_of_uuid` and `part_scale` beside it do.
        let group = self.groups.get(entry.group)?;
        let root = group.parts.first()?;
        // The admitted root's bit goes stale once a viewer toggles physics on
        // a stored group: the edit lands in the posed overlay
        // (`apply_flag_edit`), not the admitted group, while the pin's
        // `UsesPhysics` reads the live `RootPart.Flags`
        // (`SceneObjectGroup.cs` 510-514). Resolve the root's local id as
        // `describe` does and read the view the edit authority writes —
        // runtime, then posed, then snapshot — as `part_scale` and
        // `group_parts` beside it do.
        let view = self.view(root.local_id)?;
        Some(view.part.flags & bit != 0)
    }

    /// The pose the addressed part and its group's root report to their own
    /// scripts (Q497's position and rotation reads). The part resolves through
    /// the same layers as [`Self::part_scale`] — runtime, then the posed
    /// overlay, then the admitted snapshot — and the root through
    /// [`Self::view`], the view the edit authority writes, so a pose the part's
    /// own script wrote reads back. A hidden or unknown part is absent, and the
    /// null host answers for it (Q432c).
    pub(crate) fn part_pose(&self, local_id: u32) -> Option<PartPose> {
        if self.hidden(local_id) {
            return None;
        }
        {
            let runtime = self.runtime();
            if let Some(prim) = runtime.parts.get(&local_id) {
                // A member reports its live part against its live root; a solo
                // runtime prim is its own root (Q71). The attachment fact is
                // read under the lock already held, as `describe` reads it —
                // `is_attachment` takes this same mutex and is not reentrant.
                let root_id = runtime.link_of.get(&local_id).copied().unwrap_or(local_id);
                let root = runtime.parts.get(&root_id)?;
                let attachment = runtime.attachments.contains_key(&root_id);
                return Some(part_pose_of(&prim.part, &root.part, attachment));
            }
        }
        let &index = self.by_local_id.get(&local_id)?;
        let entry = self.parts.get(index)?;
        let part = self
            .runtime()
            .posed
            .get(&local_id)
            .map(|posed| Arc::clone(&posed.part))
            .unwrap_or_else(|| Arc::clone(&entry.snapshot));
        // The root resolves through the view the edit authority writes, as
        // `root_uses_physics` reads it: a stored group's root edit lands in the
        // posed overlay, not the admitted snapshot. The attachment fact is read
        // after the view's lock is dropped, for the same reentrance reason.
        let root = {
            let group = self.groups.get(entry.group)?;
            let root = group.parts.first()?;
            self.view(root.local_id)?.part
        };
        let attachment = self.is_attachment(root.local_id);
        Some(part_pose_of(&part, &root, attachment))
    }

    /// The local id a media read or write resolves its uuid to: the admitted
    /// rows first, then the runtime parts, a removed part answering `None`
    /// like a missing one. `GetSceneObjectPart` (351, 471, and the script
    /// doors' callers) finds every part in the region, and the get's missing
    /// part (286–292) is the same answer the update and the navigate give
    /// their bad request for.
    pub(crate) fn media_local_id(&self, uuid: Uuid) -> Option<u32> {
        if let Some(local_id) = self.by_uuid.get(&uuid) {
            let local_id = *local_id;
            if self.hidden(local_id) {
                return None;
            }
            return Some(local_id);
        }
        let runtime = self.runtime();
        runtime
            .parts
            .values()
            .find(|prim| prim.part.uuid == uuid)
            .map(|prim| prim.part.local_id)
    }

    /// What `MoapModule.HandleObjectMediaRequest` reads from one part
    /// (`MoapModule.cs` 284–333 at Pin10): the side count, the stored media
    /// list, the `MediaFlags` bit of every face below that count, and the
    /// stored `MediaUrl`. `None` is the pin's missing part (286–292), which the
    /// capability answers with its bad request.
    ///
    /// The read does not apply the pin's own clearing at 315–319. That writes
    /// `part.Shape.Media = null`, and the admitted groups are one `Arc` shared
    /// with the simulation service, so a write would copy every group in the
    /// region per request. [docs/found/Q608.md](../../../docs/found/Q608.md)
    /// records the difference and the one stored shape where it shows.
    pub(crate) fn media_facts(&self, uuid: Uuid) -> Option<MediaFacts> {
        let local_id = self.media_local_id(uuid)?;
        // The reply cap bounds the reply, not this read: a stored list whose
        // entry count alone cannot fit it — every entry writes at least one
        // nulled face, [`MEDIA_MIN_FACE_BYTES`], into the face list — is
        // refused here, before `live_part` copies the part, so a repeatable
        // get never spends a deep copy of a column too long to answer. The
        // count times the smallest face is a lower bound on the body, so this
        // refuses nothing `ObjectMedia::handle`'s floor would have accepted,
        // and both report `region.object-media-llsd` (docs/LIMITS.md).
        if let Some(count) = self.live_media_count(local_id) {
            let floor = count.saturating_mul(MEDIA_MIN_FACE_BYTES);
            if floor > MEDIA_REPLY_CAP {
                refuse(
                    OBJECT_MEDIA_LLSD,
                    Kind::Hard,
                    MEDIA_REPLY_CAP as u64,
                    floor as u64,
                    "ObjectMedia",
                );
                return None;
            }
        }
        let part = self.live_part(local_id)?;
        let sides = crate::prim_appearance::number_of_sides(&part.shape);
        let textures = crate::prim_appearance::parsed_entry(&part.shape.texture);
        // The side count is computed from the shape rather than read as one, so
        // it cannot leave −4..=9 whatever a stored row or an archive holds and
        // neither this loop nor the `Vec<bool>` needs a bound of its own: the
        // widest is a box or tube with both profile cuts plus the hollow face.
        // `MediaFacts::sides` says where that is proved, and a negative count —
        // a box or a closed tube whose two cuts each reach 62 500 — answers no
        // faces here, where the pin throws on `new MediaEntry[nsides]` and its
        // handler answers the bad request.
        let limit = if sides < 0 { 0 } else { sides as usize };
        let flags = (0..limit)
            .map(|face| crate::prim_appearance::face_media_flags(&textures, face))
            .collect();
        Some(MediaFacts {
            sides,
            // `part` is owned here, so the list moves out of it instead of
            // being deep-copied a second time: `live_part` already gave this
            // read its own copy of the part, and the facts hand that copy to
            // the capability.
            entries: part.shape.media_entries,
            flags,
            media_url: part.media_url.clone(),
        })
    }

    /// One live part by local id, from the runtime layer first — the runtime
    /// set, then the posed overlay an admitted part's edits land in, the same
    /// two layers [`Self::view`] reads — and then from the admitted groups.
    /// A read on the frame thread sees every edit the frame has applied (D6),
    /// so a media write to an admitted part shows up here the way it shows up
    /// in `view`.
    fn live_part(&self, local_id: u32) -> Option<ObjectPart> {
        {
            let runtime = self.runtime();
            if let Some(prim) = runtime.parts.get(&local_id) {
                return Some(prim.part.clone());
            }
            if let Some(posed) = runtime.posed.get(&local_id) {
                return Some((*posed.part).clone());
            }
        }
        let entry = self.parts.get(*self.by_local_id.get(&local_id)?)?;
        self.groups.get(entry.group)?.parts.get(entry.part).cloned()
    }

    /// One task-inventory item, the part that holds it and the group's root,
    /// as the live layers hold them now (Q450b): [`Self::live_part`]'s own
    /// order — the runtime set first, a rezzed object's script among them,
    /// then the posed overlay and the admitted groups the region start
    /// walks. The root is the part itself when it is one — `IsRoot`, which
    /// stays true for a worn object (`SceneObjectPart.cs` 144–148) — else the
    /// live part its `parent_id` names, and `None` when no layer holds that
    /// root — a linkset member whose root is gone, which the start's gate
    /// facts then answer with the nil host: the frame maps
    /// `crate::region_start::gate_facts_from` over that root, and a rootless
    /// part carries no facts — the start drives with the nil host, as the
    /// pin's rootless group refuses.
    /// `None` overall when no layer holds the part, a hidden one, or an item
    /// the part no longer carries: the pin re-reads the item at the start
    /// (`m_items.TryGetValue`, `SceneObjectPartInventory.cs` 500-513) and
    /// the frame answers `Stopped` for what that finds nothing.
    pub(crate) fn live_item(
        &self,
        part_id: Uuid,
        item_id: Uuid,
    ) -> Option<(ObjectPart, Option<ObjectPart>, InventoryItem)> {
        let local_id = self.local_of_uuid(part_id)?;
        let part = self.live_part(local_id)?;
        let item = part
            .items
            .iter()
            .find(|item| item.item_id == item_id)?
            .clone();
        // `IsRoot`, and the stored word alone does not answer it: 1144 gives a
        // worn root the wearer's local id, which names no part, so reading the
        // word for rootness returned this part with no root. A member of a worn
        // group is not caught by the second arm, because the registry is keyed
        // by root local id and [`Self::is_attachment`] resolves a member to its
        // root first (Q571c).
        let root = if part.parent_id == 0 || self.is_seated_root(local_id) {
            Some(part.clone())
        } else {
            self.live_part(part.parent_id)
        };
        Some((part, root, item))
    }

    /// Whether `local_id` is itself the root the attachment registry seats.
    /// [`Self::is_attachment`] answers for the group a part belongs to and so
    /// resolves a member to its root; this answers for the part, which is what
    /// a reader of `IsRoot` needs (Q571c).
    fn is_seated_root(&self, local_id: u32) -> bool {
        self.runtime().attachments.contains_key(&local_id)
    }

    /// The stored media list length of one live part, read by reference so a
    /// get can bound the list before [`Self::live_part`] copies it. The
    /// runtime layers are checked first, in the order `live_part` checks
    /// them; `None` is a part no layer holds and `Some(0)` a part with no
    /// stored list.
    fn live_media_count(&self, local_id: u32) -> Option<usize> {
        {
            let runtime = self.runtime();
            if let Some(prim) = runtime.parts.get(&local_id) {
                return Some(prim.part.shape.media_entries.as_ref().map_or(0, Vec::len));
            }
            if let Some(posed) = runtime.posed.get(&local_id) {
                return Some(posed.part.shape.media_entries.as_ref().map_or(0, Vec::len));
            }
        }
        let entry = self.parts.get(*self.by_local_id.get(&local_id)?)?;
        self.groups
            .get(entry.group)?
            .parts
            .get(entry.part)
            .map(|part| part.shape.media_entries.as_ref().map_or(0, Vec::len))
    }

    /// The part's own local id for a full UUID, as `GetSceneObjectPart` resolves
    /// it (`Scene.cs` 5894), which the sit's clicked target needs: a child part
    /// is a valid sit target in its own right. A removed group is absent, as
    /// [`Self::root_of_uuid`] is.
    pub(crate) fn local_of_uuid(&self, uuid: Uuid) -> Option<u32> {
        if let Some(local_id) = self.by_uuid.get(&uuid).copied() {
            return if self.hidden(local_id) {
                None
            } else {
                Some(local_id)
            };
        }
        let runtime = self.runtime();
        runtime
            .parts
            .values()
            .find(|prim| prim.part.uuid == uuid)
            .map(|prim| prim.part.local_id)
    }
    /// `Scene.TryGetSceneObjectPart(objectID)` with the seven things the two
    /// sound methods read off the result: the part's own local id, owner, uuid
    /// and `AbsolutePosition`, its root's uuid (`ParentGroup.UUID`), its
    /// `SoundRadius`, and `SceneObjectGroup.IsAttachment`. The uuid resolution
    /// is [`Self::local_of_uuid`]'s — the stored map first, the runtime layer
    /// second, because a prim rezzed in this session is live for the pin's
    /// lookup and exists only there — and the overlays [`Self::with_edits`]
    /// applies are already in the part, so a radius a trigger wrote back
    /// reads as the pin reads it.
    pub(crate) fn sound_target(&self, uuid: Uuid) -> Option<SoundTarget> {
        let local_id = self.local_of_uuid(uuid)?;
        let (part, root) = self.parts_of(local_id)?;
        let facts = self.describe(local_id)?;
        Some(SoundTarget {
            local_id,
            owner_id: part.owner_id,
            uuid: part.uuid,
            parent_id: root.uuid,
            position: absolute_position(&part, &root),
            sound_radius: part.sound_radius,
            attachment: facts.attachment,
            sound_queueing: part.sound_queueing,
        })
    }

    pub(crate) fn insert_runtime(
        &self,
        part: ObjectPart,
        update: Result<StoredPrimUpdate, PrimUpdateError>,
        flags: u32,
        selected: bool,
    ) {
        let _recount = PhysicalRecount(&self.physical_parts);
        let local_id = part.local_id;
        let temporary = part.flags & TEMPORARY_ON_REZ != 0;
        let window = self.persist_sample();
        let mut runtime = self.runtime();
        // The pin assigns the part's store when it reads the asset and not when
        // it reads the region store's cell, so a part installed here brings
        // whatever its asset carried; [`Self::seed_root_linkset`] records the
        // two figures and why only the root is seeded. This is the door a
        // **one**-part group takes: `Scene::rez_inventory` sends a group of more
        // than one part through `commit_link` and keeps a group of one on its own
        // arm, and without the seed a single prim rezzed out of an item that
        // holds a key answers every `llLinksetData*` call with an empty store and
        // writes a null cell for it. A part built here rather than read from an
        // asset carries no payload and the seed is a no-op.
        self.seed_root_linkset(&mut runtime, local_id, &part);
        if temporary {
            runtime.changed.insert(local_id, self.clock.now());
        } else {
            self.stamp_changed(&mut runtime, local_id, window);
        }
        // `SceneObjectPart.cs` 461: every constructed part carries
        // `Rezzed = DateTime.UtcNow`, the main constructor chaining to the
        // no-arg one, and the autoreturn age reads it (`persist.rs`), so a
        // part admitted this session ages from its admission. The wall clock,
        // as the shape-edit stamp above the map reads it (Q387).
        let rezzed_at = viewer_cache::utc_ticks();
        runtime.rezzed.insert(local_id, rezzed_at);
        if temporary {
            // `SceneObjectPart.AddFlag` (2158-2170) writes `ResetExpire` (2153-2156)
            // when the bit was clear, and the read side does the same to a part
            // that arrives with it — `FromXml` re-stamps a temporary part at
            // 2585-2592 — so a temporary part this session inserts arrives with a
            // fresh minute and not with the deadline of whatever it came from
            // (Q849). The duplicate path is the one exception, and it corrects
            // the stamp afterwards rather than reaching here: a clone takes the
            // source's `m_expires` with its `MemberwiseClone`
            // (`SceneObjectPart.cs` 2384) and nothing in `DuplicateObject`
            // resets it (`SceneGraph.cs` 2188-2203), so
            // [`Self::carry_temp_expiry`] overwrites this entry from the source's.
            runtime
                .temp_expiry
                .insert(local_id, rezzed_at + crate::persist::TICKS_PER_MINUTE);
        }
        runtime.parts.insert(
            local_id,
            RuntimePrim {
                part,
                update: Arc::new(update),
                flags,
                selected,
            },
        );
        mark_physics_dirty(&mut runtime.physics_dirty, local_id, PhysicsDirty::Flags);
    }

    /// The live store one arriving root carries, seeded from the `LinksetData`
    /// element its asset XML held.
    ///
    /// The pin turns that element into the part's store when it reads the XML,
    /// not when it reads the region store's cell:
    /// `SceneObjectSerializer.ProcessLinksetData` 923–936 at Pin10
    /// `7dbaf74dd6` calls `SceneObjectPart.DeserializeLinksetData` 6209–6215,
    /// which assigns `LinksetData` on the part, and every script read then goes
    /// to the root's (`LSL_Api.cs` 21401, `m_host.ParentGroup.RootPart`). A part
    /// that arrives by asset therefore already holds what the asset carried, and
    /// the overlay is where the read looks — so a commit that installed the
    /// parsed parts and left the overlay empty lost the key to every
    /// `llLinksetData*` call, and the backup wrote a null cell for it
    /// (`SQLiteSimulationData.cs` 2391–2394, which serialises the live field).
    ///
    /// Only the root is seeded. A script read resolves to the root
    /// ([`Self::linkset_root`]), so a member's own payload is unreachable
    /// through any call, and the backup stamps the root's cell alone for the
    /// reason [`Self::stamp_linkset_column`] gives: a member's cell is not
    /// addressable, and seeding members would move their keys onto the root
    /// through the merge below — a merge the pin runs on `LinkObjects`, not on
    /// the rez path, which never reaches it: the private `LinkPartsToGroup`
    /// 4277 has one caller, `LinkToGroup` 4269, and that is reached only from
    /// `LinkObjects` (`SceneGraph.cs` 1940) at its 1986 call, the upload link
    /// (`UploadObjectAssetModule.cs` 289) and the script link APIs
    /// (`LSL_Api.cs` 4983 and 5077).
    ///
    /// Seeded only where the overlay holds no store for the root **and the
    /// root is not already live**, so a store the scripts already wrote is
    /// never rolled back to the asset's text: the part's payload is what its
    /// asset said once, and the overlay is what the session has since made of
    /// it.
    ///
    /// The second half of that test is Q851's unlink probe. Every caller seeds
    /// *before* it installs the part — [`Self::insert_runtime`] at 5420 ahead
    /// of 5432, [`Self::commit_link`] at 5532 ahead of 5606,
    /// [`Self::commit_solo`] at 5648 ahead of 5687 — and
    /// [`RuntimeObjects::dissolve`] never takes a part out of `parts`, so
    /// `runtime.parts` answers "this root has already been admitted once"
    /// identically at all three. A root that has been is a root the session has
    /// already seeded or reset, and the pin re-reads no payload for it:
    /// `LinkPartsToGroup` 4335–4350 moves the members' **live** stores, and
    /// `DelinkFromGroup` 4554–4679 names no store at all, so the only two
    /// writers of a part's `LinksetData` are the XML element at
    /// `SceneObjectPart.cs` 6209–6215 and the region store's cell at
    /// `SQLiteSimulationData.cs` 1958, and both run at load.
    /// [`Self::linkset_reset`] nulls the reference after that, as
    /// `llLinksetDataReset` does at `LSLSystemAPI.cs` 17244–17248 — the Phlox
    /// engine the P4.G4.1 recording names at
    /// `fixtures/script-oracle/linkset-data.txt` 3, whose own `store root null`
    /// line 73 is the witness — and nothing puts it back. Seeding an
    /// already-admitted root from `part.linkset` is what returned the asset's
    /// key after the owner unlinked the child.
    fn seed_root_linkset(&self, runtime: &mut RuntimeObjects, root: u32, part: &ObjectPart) {
        let Some(payload) = part.linkset.as_ref() else {
            return;
        };
        if runtime.linkset.contains_key(&root) {
            return;
        }
        if runtime.parts.contains_key(&root) {
            return;
        }
        if let Some(store) = LinksetStore::from_payload(payload) {
            runtime.linkset.insert(root, store);
        }
    }

    /// Install `members` as the runtime linkset rooted at the first member
    /// (`SceneGraph.LinkObjects` merging whole groups, Q71). The list is link
    /// order, root first, with at least two members, and it must carry every
    /// part of every group being merged: a member left out keeps a stale
    /// parent id with no structure behind it.
    ///
    /// Every member leaves any structure it was in. Admitted members are
    /// shadowed: their live state moves into the runtime set, their posed,
    /// text and selection overlays fold away, and the admitted entries stay
    /// for the counts. `meta` is the inventory metadata the merged C# group
    /// object carries; the root takes the `HasGroupChanged` dirty mark the
    /// merge leaves. A malformed list or a hidden member returns false and
    /// changes nothing. A member still inside another linkset leaves it
    /// through the dissolve: the delink re-link commits a remainder whose old
    /// root is not in the list, and whatever the list does not take stays
    /// behind consistently (Q71).
    pub(crate) fn commit_link(
        &self,
        members: Vec<LinkMember>,
        meta: (Uuid, Option<String>),
    ) -> bool {
        let _recount = PhysicalRecount(&self.physical_parts);
        if members.len() < 2 {
            return false;
        }
        let root = members[0].part.local_id;
        if root == 0 || members.iter().any(|member| member.part.local_id == 0) {
            return false;
        }
        if self.hidden(root)
            || members
                .iter()
                .any(|member| self.hidden(member.part.local_id))
        {
            return false;
        }
        let ids: Vec<u32> = members.iter().map(|member| member.part.local_id).collect();
        let mut runtime = self.runtime();
        for id in &ids {
            runtime.dissolve(*id);
        }
        // The root's own store, from the `LinksetData` element its asset held,
        // seeded before the merge below so a member's keys join it and the
        // root's cell carries both.
        if let Some(first) = members.first() {
            self.seed_root_linkset(&mut runtime, root, &first.part);
        }
        // The pin's `LinkPartsToGroup` 4335-4350 merge, on the overlay
        // (Q440): the root keeps its own store, and an absorbed member's
        // store merges into it — moved in when the root holds none,
        // `LinksetStore::merge` when it does, this store's own key winning
        // — and the member's then clears. `payloads::merge_linkset_data`
        // already ran on the parsed payload fields in the plan's collection
        // (`link.rs` 452); this is the live store's mirror of the same
        // block, and the pin's guard on the incoming store (not null and
        // `Count() > 0`) runs here too. The pin leaves the cleared store
        // non-null and empty; removing the entry is the observationally
        // equal figure — through every `llLinksetData*` call a null store
        // and an empty store answer the same: the limit and 0 and the empty
        // text on the three reads, `NOTFOUND` on the empty-value delete,
        // silence on the reset.
        for id in ids.iter().skip(1) {
            let Some(mut child) = runtime.linkset.remove(id) else {
                continue;
            };
            if child.count() > 0 {
                match runtime.linkset.get_mut(&root) {
                    None => {
                        runtime.linkset.insert(root, child);
                    }
                    Some(store) => {
                        store.merge(&mut child);
                    }
                }
            }
        }
        let mut overrides = self.actor_overrides();
        for (id, member) in ids.iter().zip(members) {
            if *id != root {
                // An absorbed part is no longer a root of its own.
                runtime.changed.remove(id);
                runtime.dirty.remove(id);
                runtime.windows.remove(id);
                runtime.rezzed.remove(id);
                runtime.link_meta.remove(id);
            }
            // `SceneObjectGroup.UpdatePartFlags` runs `UpdatePrimFlags` over
            // every part of the group (`SceneObjectGroup.cs` 5443-5455), and
            // `LinkPartsToGroup` runs it over each absorbed part twice (4426,
            // 4435), so the bit read here is the one the link just aligned to the
            // parent root's. Each part's `AddFlag` stamps its own `Expires` while
            // the bit was clear (`SceneObjectPart.cs` 2158-2170), which is what
            // the `entry` below reproduces: a part holding a deadline while its
            // bit stayed on keeps it, as `AddFlag` does not re-stamp, and a part
            // whose bit the link turned on takes a fresh minute, because the clear
            // that ended the earlier period dropped the entry
            // (`note_temporary_expiry`). A part arriving with the bit off drops
            // any entry of its own here, so the table holds one exactly while the
            // bit is on and no later link can re-arm a deadline from a period that
            // ended (Q849). The deadline is a field of the part in the pin, so an
            // absorbed part keeps the value it arrived with and a later delink
            // hands it on untouched; that value is unobservable while the bit is
            // off, which is the case this `else` retires.
            if member.part.flags & TEMPORARY_ON_REZ != 0 {
                runtime.temp_expiry.entry(*id).or_insert_with(|| {
                    viewer_cache::utc_ticks() + crate::persist::TICKS_PER_MINUTE
                });
            } else {
                runtime.temp_expiry.remove(id);
            }
            // The selection carries over: the runtime prim's when the part
            // already had one, the admitted set's otherwise (Q71).
            let selected = match runtime.parts.get(id) {
                Some(prim) => prim.selected,
                None => runtime.selected.contains(id),
            };
            runtime.text.remove(id);
            runtime.sale.remove(id);
            runtime.keyframe.remove(id);
            runtime.vehicle.remove(id);
            runtime.sound_radius.remove(id);
            // Q474: the damage overlay retires with the rest, as `keyframe`
            // and `sound_radius` do. A part absorbed into a runtime linkset
            // takes the live part's own `m_damage`, which is the snapshot's
            // -1.0 — the same loss the two overlays beside it take, and the
            // pin's own `LinkToGroup` rebuilds the part around.
            runtime.damage.remove(id);
            // Q504: the spin overlay retires with the rest, and a part absorbed
            // into a runtime linkset loses its entry the way the pin's weak
            // table loses a prim it no longer holds.
            runtime.omega.remove(id);
            runtime.sound_flags.remove(id);
            runtime.sound_queueing.remove(id);
            runtime.selected.remove(id);
            runtime.posed.remove(id);
            runtime.anims.remove(id);
            runtime.look_at.remove(id);
            runtime.targets.remove(id);
            runtime.move_state.remove(id);
            runtime.hover_state.remove(id);
            runtime.buoyancy.remove(id);
            runtime.last_touch.remove(id);
            // The stored pair is not retired here (Q464): the pin
            // keeps `m_force` and `m_torque` on the part (`SceneObjectPart.cs`
            // 404-405) and the group never assigns them, so after a link the
            // surviving root's vector is still there, and an absorbed member's
            // entry orphaned under its own id surfaces again when it delinks.
            overrides.forget(*id);
            runtime.parts.insert(
                *id,
                RuntimePrim {
                    part: member.part,
                    update: member.update,
                    flags: member.flags,
                    selected,
                },
            );
        }
        for id in &ids {
            runtime.link_of.insert(*id, root);
        }
        runtime.link_order.insert(root, ids);
        runtime.link_meta.insert(root, meta);
        let window = self.persist_sample();
        self.stamp_changed(&mut runtime, root, window);
        mark_physics_dirty(&mut runtime.physics_dirty, root, PhysicsDirty::Flags);
        true
    }

    /// Install `member` as a solo runtime prim: the delinked part of a split
    /// (`DelinkFromGroup` making a new group around it, Q71), a delink
    /// remainder group (`SceneGraph.DelinkObjects` keeping the C# group
    /// object), or a rezzed prim. The part leaves any linkset structure — as
    /// a member, or by dissolving its own order — and takes the dirty mark
    /// the C# schedules leave on the group. `meta` is the inventory metadata
    /// the C# group object carries: a remainder keeps the original group's,
    /// a new group around a delinked part passes the nil metadata a fresh C#
    /// group starts with. A hidden part returns false and changes nothing.
    pub(crate) fn commit_solo(&self, member: LinkMember, meta: (Uuid, Option<String>)) -> bool {
        let _recount = PhysicalRecount(&self.physical_parts);
        let id = member.part.local_id;
        if id == 0 || self.hidden(id) {
            return false;
        }
        let mut runtime = self.runtime();
        runtime.dissolve(id);
        // The store is not retired (Q440), and this seeds one only where the
        // overlay holds none. A solo part is its own root, so a part arriving by
        // asset takes its `LinksetData` element the same way `commit_link`
        // gives its root, and [`Self::seed_root_linkset`] records why.
        self.seed_root_linkset(&mut runtime, id, &member.part);
        runtime.changed.remove(&id);
        runtime.dirty.remove(&id);
        runtime.windows.remove(&id);
        runtime.rezzed.remove(&id);
        // `Expires` is a field of the part, so a delink hands it on untouched:
        // `DelinkFromGroup` reuses the part object and copies `Rezzed` onto it at
        // `SceneObjectGroup.cs` 4632 and nothing else of the kind, and a part
        // that arrives here as a solo with the bit set takes a fresh minute the
        // way the pin's `FromXml` re-stamp does (`SceneObjectPart.cs` 2585-2592).
        // The entry is therefore neither overwritten nor retired while the bit is
        // on — the `entry` keeps the deadline a delinked part carried and stamps
        // the one a new temporary part needs — and it is retired when the bit is
        // off, so that a later link under a temporary root cannot re-arm the
        // deadline of the period that ended before it (`commit_link` above,
        // `note_temporary_expiry`) (Q849).
        if member.part.flags & TEMPORARY_ON_REZ != 0 {
            runtime
                .temp_expiry
                .entry(id)
                .or_insert_with(|| viewer_cache::utc_ticks() + crate::persist::TICKS_PER_MINUTE);
        } else {
            runtime.temp_expiry.remove(&id);
        }
        runtime.link_meta.insert(id, meta);
        // The selection carries over (Q71).
        let selected = match runtime.parts.get(&id) {
            Some(prim) => prim.selected,
            None => runtime.selected.contains(&id),
        };
        runtime.text.remove(&id);
        runtime.sale.remove(&id);
        runtime.keyframe.remove(&id);
        runtime.vehicle.remove(&id);
        runtime.sound_radius.remove(&id);
        // Q474: retired with the rest, as in `commit_link` above.
        runtime.damage.remove(&id);
        // Q504: the spin overlay with it.
        runtime.omega.remove(&id);
        runtime.sound_flags.remove(&id);
        runtime.sound_queueing.remove(&id);
        runtime.selected.remove(&id);
        runtime.posed.remove(&id);
        runtime.anims.remove(&id);
        runtime.look_at.remove(&id);
        runtime.targets.remove(&id);
        runtime.move_state.remove(&id);
        runtime.hover_state.remove(&id);
        runtime.buoyancy.remove(&id);
        runtime.last_touch.remove(&id);
        // The stored pair is not retired here (Q464): a delinked
        // part keeps the vector its own scripts wrote, the way it keeps its
        // linkset store below (Q440) — `m_force` and `m_torque` are fields of
        // the part (`SceneObjectPart.cs` 404-405) and the C# delink path
        // touches neither.
        // The linkset store is not retired here (Q440): the pin's delink
        // path touches no store — `LinkPartsToGroup` 4335-4350 is its only
        // site in `SceneObjectGroup.cs`, and it ran at `commit_link` — so a
        // part carries its own `LinksetData` field across a delink
        // untouched, and a solo root keeps the store its scripts wrote.
        self.actor_overrides().forget(id);
        runtime.parts.insert(
            id,
            RuntimePrim {
                part: member.part,
                update: member.update,
                flags: member.flags,
                selected,
            },
        );
        let window = self.persist_sample();
        self.stamp_changed(&mut runtime, id, window);
        mark_physics_dirty(&mut runtime.physics_dirty, id, PhysicsDirty::Flags);
        true
    }

    /// The queue flags word a runtime prim was admitted with — the word
    /// [`rezzed_update_flags`] handed [`Self::insert_runtime`]. Tests read it
    /// to pin what a rez leaves on the part.
    #[cfg(test)]
    pub(crate) fn runtime_flags(&self, local_id: u32) -> Option<u32> {
        self.runtime().parts.get(&local_id).map(|prim| prim.flags)
    }

    /// The update a runtime part carries, as the drain hands it to one viewer.
    /// Tests read it to pin the one-shot `CreateSelected` bit
    /// (`LLClientView.cs` 7580–7587) without queueing a second full update:
    /// `block_for` is what `CreatePrimUpdateBlock` reaches, and the `swap`
    /// inside it is the pin's `part.CreateSelected = false`.
    #[cfg(test)]
    pub(crate) fn runtime_update(
        &self,
        local_id: u32,
    ) -> Option<Arc<Result<StoredPrimUpdate, PrimUpdateError>>> {
        self.runtime()
            .parts
            .get(&local_id)
            .map(|prim| Arc::clone(&prim.update))
    }

    /// `ClampPrimSize`, then `ClampScale` for a part that would receive an
    /// actor. The part is its own group's root here, so its flags are the
    /// group's flags.
    pub(crate) fn clamp_new_part(&self, part: &mut ObjectPart) {
        if let Some(limits) = self.prim_limits {
            limits.apply(&mut part.shape.scale);
        }
        let attachment = part.shape.pcode == 9 && part.shape.state != 0;
        clamp_actor_scale(
            part,
            true,
            part.flags,
            attachment,
            self.collidable_prims,
            self.physics_limits,
        );
    }

    /// The same pair for a group of several parts, and the two halves are the
    /// pin's two and in the pin's order: `SceneGraph.AddSceneObject`'s
    /// `m_clampPrimSize` loop (474–487) clamps **every** part with the
    /// non-physical bounds and only then calls `AttachToScene`, which reaches
    /// `ApplyPhysicsToParts` (`SceneObjectGroup.cs` 3163–3188) and clamps each
    /// part that would receive an actor from the **root's** flags and the
    /// group's attachment state. `parts[0]` is the root, as on every runtime
    /// add path: the local ids are allocated from it right after this call.
    ///
    /// `attachment` is `IsAttachmentCheckFull` (`SceneObjectGroup.cs`
    /// 816–819) for the group about to be admitted —
    /// `IsAttachment || (the root is a prim && its shape state is not 0)`.
    /// [`None`] answers the second half alone, which is all a group read off
    /// the store or off the wire can say; [`Some`] overrides it with what the
    /// caller already knows. The wear path passes [`Some`], because the pin
    /// sets the group's flag **before** insertion
    /// (`InventoryAccessModule.cs` 1094, the `else` of `if (!attachment)`,
    /// ahead of `AddNewSceneObject` at 1120) and a first wear has a root whose
    /// stored shape carries no attachment point: the shape half answers false
    /// and the flag answers true, and the actor clamp the flag skips would
    /// otherwise shrink the child to the physical bound. It skips because
    /// `SceneObjectPart.cs` 2356–2360 denies an attached part
    /// `AddToPhysics`, and `ClampScale` 3252–3294 is reached only from it at
    /// 5042. The general size clamp below is **not** skipped for an attachment:
    /// 474–487 tests no attachment state, and a worn group reaches it through
    /// `Scene.cs` 2841 → `SceneGraph.cs` 376–378.
    pub(crate) fn clamp_new_group(&self, parts: &mut [ObjectPart], attachment: Option<bool>) {
        let Some(root) = parts.first() else {
            return;
        };
        let root_flags = root.flags;
        // `IsAttachmentCheckFull`, as admission reads it: the group's state and
        // not the part's, so a worn group clamps no member at all.
        let attachment = attachment.unwrap_or(root.shape.pcode == 9 && root.shape.state != 0);
        if let Some(limits) = self.prim_limits {
            for part in parts.iter_mut() {
                limits.apply(&mut part.shape.scale);
            }
        }
        for (index, part) in parts.iter_mut().enumerate() {
            clamp_actor_scale(
                part,
                index == 0,
                root_flags,
                attachment,
                self.collidable_prims,
                self.physics_limits,
            );
        }
    }

    /// Refuse an operation that would add `count` prims once stored plus
    /// runtime prims plus those prims pass `region.objects`. A rez adds one
    /// part, so a count of 1 keeps the original reading: refuse once the kept
    /// prims reach the cap. A duplicate counts its whole copy (Q71). Pin8's
    /// default modules have no prim-limit check. This is the bound. A pass
    /// that lists several ids takes [`Self::room_budget`], so the scan behind
    /// `live_prim_count` runs once per packet, not once per id.
    pub(crate) fn room_for(&self, count: u64, route: &str) -> bool {
        self.room_budget().take(count, route)
    }

    /// One [`RoomBudget`] pass: the bound and the kept count, read once for
    /// the entries that check several listed ids in a single packet.
    pub(crate) fn room_budget(&self) -> RoomBudget {
        RoomBudget {
            cap: self.object_cap.0.load(Ordering::Relaxed),
            kept: self.live_prim_count(),
        }
    }

    /// The rez bound for `count` new parts: refused when the kept prims plus
    /// `count` would pass `region.objects`. A count of zero, the asset that
    /// held no object, always has room.
    pub(crate) fn room_for_parts(&self, count: usize) -> bool {
        let cap = self.object_cap.0.load(Ordering::Relaxed);
        let kept = self.live_prim_count();
        let wanted = kept.saturating_add(u64::try_from(count).unwrap_or(u64::MAX));
        if count > 0 && wanted > cap {
            refuse(REGION_OBJECTS, Kind::Hard, cap, wanted, "rez");
            return false;
        }
        true
    }

    /// `SceneGraph.GetActiveObjectsCount`: the live parts with a physical
    /// actor. Pin9 keeps `m_physicalPrim` as actors become physical or stop
    /// being so (`AddPhysicalPrim`, `RemovePhysicalPrim`). Ferroan does not
    /// make those actors yet, so this counts the parts `ApplyPhysics` would
    /// give one with the root's physical flag (`SceneObjectPart.cs`
    /// 2335–2368, 5115–5119): collidable prims, a root or a part whose shape
    /// type is not none, not an attachment and not flexible. A part whose
    /// actor a flag edit left nonphysical or removed is left out
    /// ([`Self::track_actor_edits`]).
    pub(crate) fn physical_part_count(&self) -> u64 {
        let mut cached = self
            .physical_parts
            .lock()
            .unwrap_or_else(|poison| poison.into_inner());
        if let Some(count) = *cached {
            return count;
        }
        let count = self.count_physical_parts();
        *cached = Some(count);
        count
    }

    fn count_physical_parts(&self) -> u64 {
        if !self.collidable_prims {
            return 0;
        }
        let mut hidden = self
            .removed
            .lock()
            .unwrap_or_else(|poison| poison.into_inner())
            .clone();
        hidden.extend(self.actor_overrides().uncounted());
        let runtime = self.runtime();
        let current = |entry: &PreparedPart| -> Arc<ObjectPart> {
            runtime.posed.get(&entry.snapshot.local_id).map_or_else(
                || Arc::clone(&entry.snapshot),
                |posed| Arc::clone(&posed.part),
            )
        };
        let mut count = 0_u64;
        for entry in &self.parts {
            let id = entry.snapshot.local_id;
            if hidden.contains(&id) {
                continue;
            }
            if runtime.parts.contains_key(&id) {
                // Shadowed by a runtime linkset or a delinked solo: counted
                // through the runtime set below, against the live root (Q71).
                continue;
            }
            let root_id = self.groups[entry.group].parts[0].local_id;
            let Some(&root_index) = self.by_local_id.get(&root_id) else {
                continue;
            };
            let root = current(&self.parts[root_index]);
            let part = current(entry);
            if gets_physical_actor(&part, entry.part == 0, &root, self.collidable_prims) {
                count = count.saturating_add(1);
            }
        }
        for (id, prim) in &runtime.parts {
            if hidden.contains(id) {
                continue;
            }
            // A member is counted against its linkset root's flags, as the
            // admitted loop counts a child against its root (Q71).
            let root_id = runtime.link_of.get(id).copied().unwrap_or(*id);
            let root = if root_id == *id {
                &prim.part
            } else {
                runtime.parts.get(&root_id).map_or(&prim.part, |r| &r.part)
            };
            if gets_physical_actor(&prim.part, root_id == *id, root, self.collidable_prims) {
                count = count.saturating_add(1);
            }
        }
        count
    }

    pub(crate) fn live_prim_count(&self) -> u64 {
        let hidden = self
            .removed
            .lock()
            .unwrap_or_else(|poison| poison.into_inner())
            .clone();
        let runtime = self.runtime();
        // A shadowed admitted part is counted once, through the runtime set
        // that holds its live state (Q71). The scan runs over the runtime
        // set and answers the admitted side through `by_local_id`, so its
        // cost follows the runtime prims rather than the stored region; the
        // two formulas intersect the same ids, hidden ones excluded.
        let shadowed = runtime
            .parts
            .keys()
            .filter(|id| self.by_local_id.contains_key(id) && !hidden.contains(id))
            .count();
        let live = (self.parts.len() as u64)
            .saturating_sub(hidden.len() as u64)
            .saturating_sub(shadowed as u64);
        live + runtime.parts.len() as u64
    }

    #[cfg(test)]
    pub(crate) fn set_object_cap(&self, cap: u64) {
        self.object_cap.0.store(cap, Ordering::Relaxed);
    }

    #[cfg(test)]
    pub(crate) fn runtime_ids(&self) -> Vec<u32> {
        let mut ids: Vec<_> = self.runtime().parts.keys().copied().collect();
        ids.sort_unstable();
        ids
    }

    /// Every root the runtime layer holds, sorted: a part whose `parent_id` is
    /// none, and not the members of its linkset.
    ///
    /// The runtime layer and nothing else. A group the region admitted from
    /// storage has no runtime part — [`Self::admit`] leaves `runtime.parts`
    /// empty and then fills from the stored layer only the linkset overlay — so
    /// a walk over this is *not* a walk over the scene's objects, however
    /// `SceneGraph.Entities` answers one entity per group. The caller that needs
    /// every live root reads [`Self::live_roots`] (Q219b).
    ///
    /// Since the clear moved onto [`Self::live_roots`] no production caller
    /// reads this one; the replay tests are its callers.
    #[cfg_attr(not(test), allow(dead_code))]
    pub(crate) fn runtime_roots(&self) -> Vec<u32> {
        let mut ids: Vec<_> = self
            .runtime()
            .parts
            .iter()
            .filter(|(_, prim)| prim.part.parent_id == 0)
            .map(|(id, _)| *id)
            .collect();
        ids.sort_unstable();
        ids
    }

    /// `IsViewerCachable` for the group that contains `local_id`.
    /// P2.5b1 is the production reader. Rez, selection and edits stamp the clock.
    pub(crate) fn viewer_cachable(&self, local_id: u32, now: i64) -> bool {
        let Some(root_id) = self.root_local(local_id) else {
            return false;
        };
        let Some((part, _)) = self.parts_of(root_id) else {
            return false;
        };
        let (mesh, _) = crate::xml::shape_update_entries(&part.shape.extra_params);
        // `IsAttachmentCheckFull()` (816–820): the group flag (Q571a) or the
        // stored primitive shape test. A non-primitive attachment is caught by the
        // flag half, which the shape test alone misses.
        let attachment =
            self.is_attachment(root_id) || (part.shape.pcode == 9 && part.shape.state != 0);
        CacheView {
            backup: !attachment,
            temporary: part.flags & TEMPORARY_ON_REZ != 0,
            in_transit: self.in_transit(root_id),
            physical: part.flags & PHYSICS != 0,
            selected: self.group_selected(root_id),
            attachment,
            mesh,
            keyframe: part.keyframe.is_some(),
            changed: self.changed_ticks(root_id),
        }
        .cachable_at(now)
    }

    /// Mesh-flags entry on the root after `edited` has taken this extra write.
    pub(crate) fn root_mesh_flags(&self, local_id: u32, edited: &ObjectPart) -> bool {
        let root_id = self.root_local(local_id).unwrap_or(local_id);
        if root_id == local_id {
            return crate::xml::shape_update_entries(&edited.shape.extra_params).0;
        }
        self.parts_of(root_id)
            .is_some_and(|(root, _)| crate::xml::shape_update_entries(&root.shape.extra_params).0)
    }

    /// Mesh-flags entry on the stored root right now. `ProcessEntityUpdates`
    /// checks this again immediately before `ObjectAnimation`
    /// (`LLClientView.cs` 5698–5700).
    pub(crate) fn root_has_mesh_flags(&self, local_id: u32) -> bool {
        let Some(root_id) = self.root_local(local_id) else {
            return false;
        };
        self.parts_of(root_id)
            .is_some_and(|(root, _)| crate::xml::shape_update_entries(&root.shape.extra_params).0)
    }

    pub(crate) fn root_local(&self, local_id: u32) -> Option<u32> {
        {
            let runtime = self.runtime();
            if let Some(&root_id) = runtime.link_of.get(&local_id) {
                return runtime.parts.contains_key(&root_id).then_some(root_id);
            }
            if runtime.parts.contains_key(&local_id) {
                return Some(local_id);
            }
        }
        if let Some(&index) = self.by_local_id.get(&local_id) {
            let group = self.parts[index].group;
            return Some(self.groups[group].parts[0].local_id);
        }
        None
    }

    #[cfg_attr(not(test), allow(dead_code))]
    fn changed_ticks(&self, root: u32) -> i64 {
        self.runtime().changed.get(&root).copied().unwrap_or(0)
    }

    #[cfg(test)]
    pub(crate) fn group_selected_for_test(&self, local_id: u32) -> bool {
        self.root_local(local_id)
            .is_some_and(|root| self.group_selected(root))
    }

    /// `timeLastChanged` for the group that contains `local_id`. Zero means unset.
    #[cfg(test)]
    pub(crate) fn changed_ticks_for_test(&self, local_id: u32) -> i64 {
        self.root_local(local_id)
            .map(|root| self.changed_ticks(root))
            .unwrap_or(0)
    }

    /// Write `timeLastChanged` and nothing else: no revision, no dirty mark.
    /// The oracle sets `SceneObjectGroup.timeLastChanged` by reflection to stand
    /// on either side of the five-minute eligibility, and a replay of that
    /// record needs the same write (Q387).
    #[cfg(test)]
    pub(crate) fn set_changed_ticks_for_test(&self, local_id: u32, ticks: i64) {
        let Some(root) = self.root_local(local_id) else {
            return;
        };
        self.runtime().changed.insert(root, ticks);
    }

    #[cfg_attr(not(test), allow(dead_code))]
    fn group_selected(&self, root: u32) -> bool {
        let runtime = self.runtime();
        if let Some(prim) = runtime.parts.get(&root) {
            return prim.selected;
        }
        let Some(&index) = self.by_local_id.get(&root) else {
            return false;
        };
        let group = self.parts[index].group;
        self.groups[group]
            .parts
            .iter()
            .any(|part| runtime.selected.contains(&part.local_id))
    }

    fn persist_sample(&self) -> (i64, i64, bool) {
        (
            self.backup_min.load(Ordering::Relaxed),
            self.backup_max.load(Ordering::Relaxed),
            self.empty_region.load(Ordering::Relaxed),
        )
    }

    /// `HasGroupChanged`. The first dirty timestamp stays. Every later edit
    /// refreshes the minimum and maximum from the region at that edit.
    fn stamp_changed(&self, runtime: &mut RuntimeObjects, root: u32, window: (i64, i64, bool)) {
        let now = self.clock.now();
        runtime.changed.insert(root, now);
        let first = runtime
            .windows
            .get(&root)
            .map(|(first, _, _)| *first)
            .unwrap_or(now);
        let (min, max) = crate::persist::persist_window(window.0, window.1, window.2);
        runtime.windows.insert(root, (first, min, max));
        runtime.dirty.insert(root);
        mark_physics_dirty(&mut runtime.physics_dirty, root, PhysicsDirty::Flags);
    }

    /// Write a name, a description, or both. A missing part is left alone.
    /// The description is cut to 127 UTF-8 bytes. A name keeps its full text.
    /// Either edit sets `HasGroupChanged` on the root.
    pub(crate) fn set_text(
        &self,
        local_id: u32,
        name: Option<String>,
        description: Option<String>,
    ) -> bool {
        if self.hidden(local_id) {
            return false;
        }
        let description = description.map(|text| cut_description(&text));
        let Some(root) = self.root_local(local_id) else {
            return false;
        };
        let stored = self.by_local_id.contains_key(&local_id);
        let window = self.persist_sample();
        let mut runtime = self.runtime();
        if runtime.parts.contains_key(&local_id) {
            if let Some(prim) = runtime.parts.get_mut(&local_id) {
                if let Some(name) = name {
                    prim.part.name = name;
                }
                if let Some(description) = description {
                    prim.part.description = description;
                }
            }
            self.stamp_changed(&mut runtime, root, window);
            return true;
        }
        if !stored {
            return false;
        }
        {
            let slot = runtime.text.entry(local_id).or_default();
            if let Some(name) = name {
                slot.0 = Some(name);
            }
            if let Some(description) = description {
                slot.1 = Some(description);
            }
        }
        self.stamp_changed(&mut runtime, root, window);
        true
    }

    /// `BuySellModule.ObjectSaleInfo` (`BuySellModule.cs` 97–102) on the
    /// group root: the sale type and price are stored as they arrive — the
    /// pin's `SalePrice` and `ObjectSaleType` are plain fields, so a negative
    /// price and every sale-type byte land unchanged — and `HasGroupChanged`
    /// marks the root, which stamps `timeLastChanged` and the backup window
    /// the way the other viewer edits do. The caller resolves the root: a
    /// child's address lands on the root, as the pin's `RootPart` re-read
    /// does. A runtime part takes the write on its live part; an admitted
    /// root takes it on the overlay [`Self::with_edits`] applies, so the
    /// properties reply, the backup and the later rebuilds all carry it.
    /// A hidden or unknown root returns false and changes nothing.
    pub(crate) fn set_sale(&self, root: u32, sale_type: u8, sale_price: i32) -> bool {
        if self.hidden(root) {
            return false;
        }
        let stored = self.by_local_id.contains_key(&root);
        let window = self.persist_sample();
        let mut runtime = self.runtime();
        if let Some(prim) = runtime.parts.get_mut(&root) {
            prim.part.sale_type = sale_type;
            prim.part.sale_price = sale_price;
            self.stamp_changed(&mut runtime, root, window);
            return true;
        }
        if !stored {
            return false;
        }
        runtime.sale.insert(root, (sale_type, sale_price));
        self.stamp_changed(&mut runtime, root, window);
        true
    }

    /// `SceneObjectGroup.HasGroupChanged = true` (SceneObjectGroup.cs
    /// 232–269) for the group that contains `local_id`: stamps
    /// `timeLastChanged`, the first-change and backup windows and the dirty
    /// marks the way the other edits do, and changes no data. The pin's
    /// setter also fires `FireChangeBackup` while `Backup` is on (238–239);
    /// the backup policy's fan-out is Ferroan's persist row's, and a stamp
    /// here joins the windows the other edits stamp. A hidden or unknown
    /// address answers false and changes nothing. (Q571b)
    pub(crate) fn mark_changed(&self, local_id: u32) -> bool {
        let Some(root) = self.root_local(local_id) else {
            return false;
        };
        if self.hidden(root) {
            return false;
        }
        let window = self.persist_sample();
        let mut runtime = self.runtime();
        self.stamp_changed(&mut runtime, root, window);
        true
    }

    /// The root's `AttachedPos` on its live part —
    /// `SceneObjectGroup.UpdateGroupPosition`'s attachment branch
    /// (SceneObjectGroup.cs 5861–5863). A hidden, unknown or admitted-only
    /// root answers false: an admitted root has no attached-position overlay,
    /// and attachments are runtime rezzes at this part (Q571a), so the
    /// branch's write has a live part to take. (Q571b)
    pub(crate) fn set_attached_pos(&self, root: u32, pos: [f32; 3]) -> bool {
        if self.hidden(root) {
            return false;
        }
        let mut runtime = self.runtime();
        let Some(prim) = runtime.parts.get_mut(&root) else {
            return false;
        };
        prim.part.attached_pos = pos;
        true
    }

    // ── The Q440 linkset data writes and reads ───────────────────────────
    //
    // The pin's bodies are the Phlox shim's `LSLSystemAPI.cs` 17112-17117
    // (`llLinksetDataAvailable`), 17119-17124 (`llLinksetDataCountKeys`),
    // 17126-17131 (`llLinksetDataRead`), 17156-17183
    // (`llLinksetDataWrite`) and 17244-17255 (`llLinksetDataReset`) at Pin10
    // 7dbaf74dd6, over `SceneObjectGroup.LinksetData` (556-559) — the root
    // part's store — with the Phlox extensions' SL code maps
    // (`LinksetDataPhloxExtensions.cs` 35-66). Every body reads
    // `m_host?.ParentGroup?.LinksetData`: a null host answers the null
    // figures, and the write's lazy `??= new LinksetData()` (17175) creates
    // the overlay entry a non-empty value lands in. The success stamps are
    // the pin's `HasGroupChanged = true` (17169, 17180 and 17253), which
    // here is [`Self::stamp_changed`]. The event the pin posts on a 0
    // (`PostLinksetData` 17147-17154) comes back as the [`LinksetPost`]
    // at module scope above; the frame's handler fans it out.

    /// The root a call addresses: [`Self::root_local`] for the calling part,
    /// and [`None`] for the pin's null host — a part the frame no longer
    /// holds, or one [`Self::hidden`] marks removed, whose group is gone the
    /// way a deleted part's is. The five bodies all read
    /// `m_host?.ParentGroup?.LinksetData` through this figure.
    fn linkset_root(&self, calling: Option<u32>) -> Option<u32> {
        calling
            .and_then(|id| self.root_local(id))
            .filter(|root| !self.hidden(*root))
    }

    /// `llLinksetDataAvailable` (17112-17117): a null host or a null store
    /// answers `LinksetDataLimit` (17110), which is
    /// `LinksetData.LINKSETDATA_MAX` (`LinksetData.cs` 15), and a live store
    /// answers the Phlox `Free` extension (`LinksetDataPhloxExtensions.cs`
    /// 35) over `BytesFree`, clamped at 0 by the account
    /// (`LinksetDataAccountingDelta` 385-392).
    pub(crate) fn linkset_available(&self, calling: Option<u32>) -> i32 {
        match self.linkset_root(calling) {
            None => linkset_store::LINKSETDATA_MAX,
            Some(root) => self
                .runtime()
                .linkset
                .get(&root)
                .map_or(linkset_store::LINKSETDATA_MAX, |store| store.bytes_free()),
        }
    }

    /// `llLinksetDataCountKeys` (17119-17124): a null host or a null store
    /// answers 0, and a live store the Phlox `Count` over `Data.Count`
    /// (52-58), which here is [`LinksetStore::count`].
    pub(crate) fn linkset_count_keys(&self, calling: Option<u32>) -> i32 {
        self.linkset_root(calling)
            .and_then(|root| self.runtime().linkset.get(&root).map(|store| store.count()))
            .unwrap_or(0)
    }

    /// `llLinksetDataRead` (17126-17131): a null host, a null store or a
    /// null/empty name answers the empty text, and a live store the Phlox
    /// `Get` extension (37-38) over `ReadLinksetData` (364-378), which
    /// answers the empty text for a key it does not hold — so a missing key
    /// reads back empty either way. The unprotected read supplies the empty
    /// pass; an entry whose stored password is not empty answers the empty
    /// text until Q441's protected read carries a pass that matches.
    pub(crate) fn linkset_read(&self, calling: Option<u32>, name: &str) -> String {
        if name.is_empty() {
            return String::new();
        }
        match self.linkset_root(calling) {
            None => String::new(),
            Some(root) => self
                .runtime()
                .linkset
                .get(&root)
                .map_or_else(String::new, |store| store.read_key(name, "").to_owned()),
        }
    }

    /// `llLinksetDataWrite` (17156-17183) over the root's overlay store:
    ///
    /// - an empty name answers `LINKSETDATA_ENOKEY` (2) and touches nothing
    ///   (17158-17159);
    /// - an empty value is a delete (17161-17172): a null store answers
    ///   `LINKSETDATA_NOTFOUND` (4), else the store's
    ///   `DeleteLinksetDataKey` (170-195) runs with the empty pass and the
    ///   Phlox `Remove` extension (55-66) maps its {0, 1, -1} to SL {0, 3,
    ///   4}; a 0 posts DELETE (2) with the empty value and stamps
    ///   `HasGroupChanged` (17169);
    /// - a non-empty value (17174-17182): a null group answers
    ///   `LINKSETDATA_EMEMORY` (1), else the store is created the way
    ///   `??=` does — before the add runs, so a blank-key or over-limit
    ///   answer leaves the entry behind, as the pin leaves its created
    ///   store — and the store's `AddOrUpdateLinksetDataKey` (127-158) runs
    ///   with the empty pass and the Phlox `AddOrUpdate` extension (40-52)
    ///   maps its {0, 1, 2, -1} to SL {0, 1, 5, 3}; a 0 posts UPDATE (1)
    ///   with the written value and stamps `HasGroupChanged` (17180).
    ///
    /// A native -1 maps to `LINKSETDATA_EPROTECTED` (3) on both paths, and
    /// neither is reachable with the empty pass this row's unprotected calls
    /// supply — a stored password is only ever set by Q441's protected
    /// write, and `CheckPassword` (417-422) accepts any pass against an
    /// empty stored one — and the maps carry it anyway, so the codes a
    /// later row's entry can produce are already here. A blank-but-not-empty
    /// name (`" "`) is not `IsNullOrEmpty`: it runs the store's blank-key
    /// test and answers `LINKSETDATA_NOUPDATE` (5), posting nothing.
    pub(crate) fn linkset_write(
        &self,
        calling: Option<u32>,
        name: &str,
        value: &str,
    ) -> LinksetWriteAnswer {
        // 17158-17159: the empty name runs before any host figure.
        if name.is_empty() {
            return LinksetWriteAnswer {
                code: LINKSETDATA_ENOKEY,
                posted: None,
            };
        }
        let Some(root) = self.linkset_root(calling) else {
            // 17163-17165: the empty value against a null store answers
            // NOTFOUND; 17174: a non-empty value against a null group
            // answers EMEMORY. Neither creates anything.
            return LinksetWriteAnswer {
                code: if value.is_empty() {
                    LINKSETDATA_NOTFOUND
                } else {
                    LINKSETDATA_EMEMORY
                },
                posted: None,
            };
        };
        let window = self.persist_sample();
        let mut runtime = self.runtime();
        if value.is_empty() {
            // 17163-17171: the delete. The store's own answer is the native
            // one; the extension's map is SL.
            let Some(store) = runtime.linkset.get_mut(&root) else {
                return LinksetWriteAnswer {
                    code: LINKSETDATA_NOTFOUND,
                    posted: None,
                };
            };
            match store.delete_key(name, "") {
                linkset_store::delete::REMOVED => {
                    self.stamp_changed(&mut runtime, root, window);
                    LinksetWriteAnswer {
                        code: LINKSETDATA_OK,
                        posted: Some(LinksetPost {
                            root,
                            action: LINKSETDATA_EVENT_DELETE,
                        }),
                    }
                }
                linkset_store::delete::PROTECTED => LinksetWriteAnswer {
                    code: LINKSETDATA_EPROTECTED,
                    posted: None,
                },
                _ => LinksetWriteAnswer {
                    code: LINKSETDATA_NOTFOUND,
                    posted: None,
                },
            }
        } else {
            // 17175-17182: the write, with the pin's `??=` creating the
            // entry before the add runs.
            let store = runtime.linkset.entry(root).or_default();
            match store.add_or_update_key(name, value, "") {
                linkset_store::code::OK => {
                    self.stamp_changed(&mut runtime, root, window);
                    LinksetWriteAnswer {
                        code: LINKSETDATA_OK,
                        posted: Some(LinksetPost {
                            root,
                            action: LINKSETDATA_EVENT_UPDATE,
                        }),
                    }
                }
                linkset_store::code::NO_MEMORY => LinksetWriteAnswer {
                    code: LINKSETDATA_EMEMORY,
                    posted: None,
                },
                linkset_store::code::NO_UPDATE => LinksetWriteAnswer {
                    code: LINKSETDATA_NOUPDATE,
                    posted: None,
                },
                _ => LinksetWriteAnswer {
                    code: LINKSETDATA_EPROTECTED,
                    posted: None,
                },
            }
        }
    }

    /// `llLinksetDataReset` (17244-17255): a null store returns without
    /// posting and without changing the group; else `changed` is the
    /// store's `Count` (52-58) above 0, the store reference is nulled — the
    /// entry's removal is the equal figure, null and empty answering the
    /// same through every call — and a store that held keys posts RESET (0)
    /// with both texts empty and stamps `HasGroupChanged` (17253). An empty
    /// store's reset is silent.
    pub(crate) fn linkset_reset(&self, calling: Option<u32>) -> Option<LinksetPost> {
        let root = self.linkset_root(calling)?;
        let window = self.persist_sample();
        let mut runtime = self.runtime();
        let changed = runtime
            .linkset
            .get(&root)
            .is_some_and(|store| store.count() > 0);
        // The pin nulls the reference whether or not keys were held.
        runtime.linkset.remove(&root);
        if !changed {
            return None;
        }
        self.stamp_changed(&mut runtime, root, window);
        Some(LinksetPost {
            root,
            action: LINKSETDATA_EVENT_RESET,
        })
    }

    /// The linkset store a part's root carries, for the Q440 replay's
    /// `store` line: the entry count and both account figures, or [`None`]
    /// where the pin's part carries no store. Test-only — the production
    /// readers are the five LLS bodies above, and the replay is the only
    /// reader of the store from outside them.
    #[cfg(test)]
    pub(crate) fn linkset_account_for_test(&self, local_id: u32) -> Option<(i32, i32, i32)> {
        let root = self.root_local(local_id)?;
        let runtime = self.runtime();
        let store = runtime.linkset.get(&root)?;
        Some((store.count(), store.bytes_used(), store.bytes_free()))
    }

    /// The names the part plays, for `llGetObjectAnimationNames` (Q477;
    /// `LSLSystemAPI.cs` 16985-16993 at Pin10): the live entries in the
    /// dictionary's enumeration order, `None` for the gone or hidden part —
    /// the pin's null host reads `m_host?.AnimationsNames` as null and
    /// answers the empty list, which the handler turns into it. The read is
    /// the resolved part's own, runtime first as every live-state read is
    /// (Q71): a committed mutation materializes the enumeration order onto
    /// the part, so the overlay and the part never disagree here.
    pub(crate) fn object_animation_names(&self, local_id: u32) -> Option<Vec<String>> {
        if self.hidden(local_id) {
            return None;
        }
        {
            let runtime = self.runtime();
            if let Some(prim) = runtime.parts.get(&local_id) {
                return Some(animation_names_of(prim.part.animations.as_deref()));
            }
        }
        let &index = self.by_local_id.get(&local_id)?;
        let entry = self.parts.get(index)?;
        let part = self
            .runtime()
            .posed
            .get(&local_id)
            .map(|posed| Arc::clone(&posed.part))
            .unwrap_or_else(|| Arc::clone(&entry.snapshot));
        Some(animation_names_of(part.animations.as_deref()))
    }

    /// `SceneObjectPart.AddAnimation` (`SceneObjectPart.cs` 6000-6019 at
    /// Pin10), the mutation behind `llStartObjectAnimation` (Q477): a zero
    /// id, an empty name, a gone or hidden part, a group in transit and a
    /// duplicate id all answer false and change nothing; otherwise the entry
    /// joins the set with the next animation sequence number
    /// (`NextObjectAnimationSequenceNumber`, 5981-5994 — the same static
    /// counter the load's `DeSerializeAnimations` draws on), the part's
    /// materialized list takes the enumeration order, and the root takes
    /// `HasGroupChanged` as `ScheduleUpdate` gives it (3471-3500). The wire
    /// offer is the frame's, after this answers true (D39: the frame owns
    /// the scene state, and the pin schedules the part, not a viewer edit —
    /// this write does not ride `apply_change`, which is the viewer's
    /// `ClientChangeObject` path).
    pub(crate) fn add_object_animation(&self, local_id: u32, id: Uuid, name: &str) -> bool {
        // The pin's guards (6002-6004): a zero id or an empty name, and a
        // group that is null, deleted (`ParentGroup == null || IsDeleted`,
        // the gone or hidden part here) or `inTransit`.
        if self.hidden(local_id) || id.is_nil() || name.is_empty() || self.in_transit(local_id) {
            return false;
        }
        let Some(root) = self.root_local(local_id) else {
            return false;
        };
        let window = self.persist_sample();
        let mut runtime = self.runtime();
        let Some((mut set, target)) = self.animation_part(&mut runtime, local_id) else {
            return false;
        };
        if set.contains(id) {
            // The pin's duplicate refusal (6011-6012): the id already
            // plays, and nothing was assigned — `NextObjectAnimationSequenceNumber`
            // is drawn only after the refusal (6014), so a refused start
            // leaves the counter untouched.
            return false;
        }
        if !set.add(ObjectAnimation {
            id,
            name: name.to_owned(),
            sequence: crate::payloads::next_object_animation_sequence(),
        }) {
            return false;
        }
        self.commit_animations(&mut runtime, local_id, set, target, root, window);
        true
    }

    /// `SceneObjectPart.RemoveAnimation(string)` (`SceneObjectPart.cs`
    /// 6042-6076 at Pin10), behind `llStopObjectAnimation` (Q477): a null or
    /// whitespace argument, a gone or hidden part, a group in transit, and a
    /// part that plays nothing (the dictionaries null or empty, 6049-6050)
    /// answer false and change nothing. The argument parses as the pin's
    /// `UUID.TryParse` first (6052, [`parse_stop_key`]); a parsed id the
    /// part does not play answers false without the name scan (6067-6072),
    /// and a miss scans the playing names case-insensitively (6057-6064). A
    /// removal deletes the slot, joins the free list, materializes the
    /// enumeration order — an emptied collection still materializes, as the
    /// pin's non-null empty dictionary still schedules and still sends its
    /// zero-count packet — and marks the root, as [`Self::add_object_animation`]
    /// does.
    pub(crate) fn remove_object_animation(&self, local_id: u32, arg: &str) -> bool {
        if self.hidden(local_id) || arg.trim().is_empty() || self.in_transit(local_id) {
            return false;
        }
        let Some(root) = self.root_local(local_id) else {
            return false;
        };
        let window = self.persist_sample();
        let mut runtime = self.runtime();
        let Some((mut set, target)) = self.animation_part(&mut runtime, local_id) else {
            return false;
        };
        if set.plays_nothing() {
            return false;
        }
        // The pin's order (6052-6064): the parse first, and a parse that
        // succeeded answers on its own — the name scan below runs only for
        // an argument that is not a key.
        let played = match parse_stop_key(arg) {
            Some(id) => {
                if set.contains(id) {
                    Some(id)
                } else {
                    return false;
                }
            }
            None => set.find_name(arg),
        };
        let Some(played) = played else {
            return false;
        };
        if !set.remove(played) {
            return false;
        }
        self.commit_animations(&mut runtime, local_id, set, target, root, window);
        true
    }

    /// The set the pin's dictionaries hold for the part right now — the
    /// runtime overlay once a script touched it, else the set seeded from
    /// the resolved part's materialized state — with the write-back target,
    /// which carries the base part the stored branch revises. `None` when
    /// the part resolves to nothing, the gone or hidden part the pin's null
    /// host is.
    fn animation_part(
        &self,
        runtime: &mut RuntimeObjects,
        local_id: u32,
    ) -> Option<(AnimationSet, AnimTarget)> {
        if let Some(prim) = runtime.parts.get(&local_id) {
            let set = runtime.anims.get(&local_id).cloned().unwrap_or_else(|| {
                AnimationSet::from_entries(prim.part.animations.as_deref().unwrap_or(&[]))
            });
            return Some((set, AnimTarget::Runtime));
        }
        let &index = self.by_local_id.get(&local_id)?;
        let entry = self.parts.get(index)?;
        let posed = runtime.posed.get(&local_id);
        let animations = posed
            .map(|posed| posed.part.animations.as_deref())
            .unwrap_or(entry.snapshot.animations.as_deref())
            .unwrap_or(&[]);
        let set = runtime
            .anims
            .get(&local_id)
            .cloned()
            .unwrap_or_else(|| AnimationSet::from_entries(animations));
        let base: ObjectPart = match posed {
            Some(posed) => (*posed.part).clone(),
            None => (*entry.snapshot).clone(),
        };
        Some((
            set,
            AnimTarget::Stored {
                update: Arc::clone(posed.map(|posed| &posed.update).unwrap_or(&entry.update)),
                base: Box::new(base),
            },
        ))
    }

    /// The commit half of the pin's `ScheduleUpdate(PrimUpdateFlags.Animations)`
    /// (3471-3500) that lives in the stored scene: the overlay in place, the
    /// materialized enumeration order onto the part every reader resolves,
    /// and `HasGroupChanged` on the root. The wire offer is the frame's
    /// (D39), after the mutation answers true.
    fn commit_animations(
        &self,
        runtime: &mut RuntimeObjects,
        local_id: u32,
        set: AnimationSet,
        target: AnimTarget,
        root: u32,
        window: (i64, i64, bool),
    ) {
        let entries: Vec<ObjectAnimation> = set.entries().cloned().collect();
        runtime.anims.insert(local_id, set);
        match target {
            AnimTarget::Runtime => {
                if let Some(prim) = runtime.parts.get_mut(&local_id) {
                    prim.part.animations = Some(entries);
                }
            }
            AnimTarget::Stored { update, base } => {
                let mut part = *base;
                part.animations = Some(entries);
                runtime.posed.insert(
                    local_id,
                    PosedPart {
                        part: Arc::new(part),
                        update,
                    },
                );
            }
        }
        self.stamp_changed(runtime, root, window);
    }

    /// `SceneObjectGroup.SetInertiaData` (`SceneObjectGroup.cs` 6573–6590):
    /// a negative `TotalMass` nulls the root part's `PhysicsInertia`, any
    /// other value stores it, and `HasGroupChanged` stays false — the probe in
    /// `fixtures/regionstore/inertia.json` records the flag false for every
    /// case, cleared included. This edit therefore does not stamp the dirty
    /// set: the value reaches a backup only once another edit dirties the
    /// root, as in C#. The address may be any part of the group, and the
    /// override always lands on the group root's part, as the pin's
    /// `RootPart.PhysicsInertia` does: the root of an admitted group takes it
    /// on its stored part, posed the way the other stored edits are, and a
    /// rezzed prim or a runtime linkset member takes it on the root's live
    /// part — Q71's `ObjectLink` made a runtime linkset reachable, so a
    /// member's address resolves to the linkset root here as `root_local`
    /// does. The field rides on the part from there: the take, copy,
    /// duplicate, crossing and backup all serialize it the way
    /// `SceneObjectSerializer.cs` 1766 does for every part, and the wire
    /// block it rides on is untouched — the wire carries no inertia.
    /// `docs/found/Q573.md` records the evidence. The answer is that root's
    /// local id, or `None` for a hidden or unknown part.
    pub(crate) fn set_inertia_data(&self, local_id: u32, data: &PhysicsInertia) -> Option<u32> {
        if data.mass < 0.0 {
            self.write_inertia(local_id, None)
        } else {
            self.write_inertia(local_id, Some(data))
        }
    }

    fn write_inertia(&self, local_id: u32, data: Option<&PhysicsInertia>) -> Option<u32> {
        if self.hidden(local_id) {
            return None;
        }
        let root = self.root_local(local_id)?;
        {
            let mut runtime = self.runtime();
            if runtime.parts.contains_key(&root) {
                // A rezzed prim and every runtime linkset member keeps its
                // live state here; the pin's group method writes
                // `RootPart.PhysicsInertia`, so the value lands on the
                // root's live part even when the address named a member.
                if let Some(prim) = runtime.parts.get_mut(&root) {
                    prim.part.phys_inertia = data.cloned();
                    prim.part.raw.phys_inertia = data.map(crate::xml::inertia_cell);
                }
                return Some(root);
            }
        }
        if !self.by_local_id.contains_key(&local_id) {
            return None;
        }
        // The pin's field is a plain part field every serializer carries —
        // `SceneObjectSerializer.cs` 1766 writes `sop.PhysicsInertia?.ToXml2(writer)`
        // for the take, copy and OAR, and `SceneObjectPart.Copy`'s
        // MemberwiseClone carries it to duplicates — so the override lands on
        // the root's stored part the way the posed edits do. `view`, the
        // take, the crossing, the backup and Q71's link and duplicate all
        // carry it from there; the posed entry keeps the current wire block,
        // which the inertia never touches.
        let current = self.view(root)?;
        let mut part = (*current.part).clone();
        part.phys_inertia = data.cloned();
        part.raw.phys_inertia = data.map(crate::xml::inertia_cell);
        let mut runtime = self.runtime();
        runtime.posed.insert(
            root,
            PosedPart {
                part: Arc::new(part),
                update: Arc::clone(&current.update),
            },
        );
        Some(root)
    }

    /// Tests only: the root's stored `SetInertiaData` override as its part
    /// carries it — parsed and as the exact cell text the backup writer
    /// persists. `None` is a hidden or unknown root; the inner `None`s a
    /// cleared override or one never set.
    #[cfg(test)]
    pub(crate) fn inertia_stored_for_test(
        &self,
        root: u32,
    ) -> Option<(Option<PhysicsInertia>, Option<String>)> {
        let part = self.view(root)?.part;
        Some((part.phys_inertia.clone(), part.raw.phys_inertia.clone()))
    }

    /// `SceneObjectPart.Force` (1760-1781) as `llGetForce` answers it (Q464,
    /// P4.G8.1): the group root's stored vector, in region axes, and zero for a
    /// part the region no longer holds or a root with no entry. The pin's guard
    /// is `m_host?.ParentGroup == null` (`LSLSystemAPI.cs` 2291), and
    /// [`Self::hidden`] answers for every id [`Self::remove_group`] marked; a
    /// script does not run on a group the region has deleted, so the two agree
    /// on every call the pin can answer.
    ///
    /// The address may be any part of the group and the answer is always the
    /// root's, as the pin's root-forwarding getter does: a child prim's own
    /// `m_force` is never written and never read.
    pub(crate) fn root_script_force(&self, local_id: u32) -> [f32; 3] {
        self.script_forces(local_id)
            .map_or([0.0; 3], |held| held.force)
    }

    /// `SceneObjectPart.Torque` (1783-1804) as `llGetTorque` answers it (Q464),
    /// through `SceneObjectGroup.GetTorque` (3657-3660), which reads
    /// `RootPart.Torque`. The same resolution and the same zero as
    /// [`Self::root_script_force`].
    pub(crate) fn root_script_torque(&self, local_id: u32) -> [f32; 3] {
        self.script_forces(local_id)
            .map_or([0.0; 3], |held| held.torque)
    }

    fn script_forces(&self, local_id: u32) -> Option<ScriptForces> {
        if self.hidden(local_id) {
            return None;
        }
        let root = self.root_local(local_id)?;
        self.runtime().script_forces.get(&root).copied()
    }

    /// `SceneObjectPart.SetForce` (3809-3818) as `llSetForce` reaches it (Q464):
    /// the region-axes vector the root stores for `llGetForce`. The pin's method
    /// root-forwards before it stores and then hands the pair to the actor
    /// (`PhysActor?.SetScriptForce`, 3817); the hand-off is the frame's, through
    /// the physics worker's own seam, and this is the store. The guards ahead of
    /// it — the deleted group, the attachment, the physics flag and the missing
    /// actor — are the LSL layer's and live in the handler, not here.
    ///
    /// A vector that leaves the root's pair both zero retires its entry, as
    /// [`ScriptForces`] states; `false` is a part the region no longer holds.
    pub(crate) fn set_root_script_force(&self, local_id: u32, force: [f32; 3]) -> bool {
        self.write_script_forces(local_id, Some(force), None)
    }

    /// `SceneObjectPart.SetTorque` (3823-3832) as `llSetTorque` reaches it
    /// (Q464), with the same resolution, the same retirement and the same
    /// division of labour as [`Self::set_root_script_force`].
    pub(crate) fn set_root_script_torque(&self, local_id: u32, torque: [f32; 3]) -> bool {
        self.write_script_forces(local_id, None, Some(torque))
    }

    fn write_script_forces(
        &self,
        local_id: u32,
        force: Option<[f32; 3]>,
        torque: Option<[f32; 3]>,
    ) -> bool {
        if self.hidden(local_id) {
            return false;
        }
        let Some(root) = self.root_local(local_id) else {
            return false;
        };
        let mut runtime = self.runtime();
        let mut held = runtime
            .script_forces
            .get(&root)
            .copied()
            .unwrap_or_default();
        held.force = force.unwrap_or(held.force);
        held.torque = torque.unwrap_or(held.torque);
        if held.force == [0.0; 3] && held.torque == [0.0; 3] {
            runtime.script_forces.remove(&root);
        } else {
            runtime.script_forces.insert(root, held);
        }
        true
    }

    /// Record one forward the Q464 force handlers decided to send to the worker
    /// ([`ForceForward`]). Test builds only; the production build carries no
    /// field and this call is not compiled.
    #[cfg(test)]
    pub(crate) fn note_script_force_forward(&self, forward: ForceForward) {
        if let Ok(mut held) = self.script_force_forwards.lock() {
            held.push(forward);
        }
    }

    /// Every forward [`Self::note_script_force_forward`] took, in call order.
    /// Test builds only.
    #[cfg(test)]
    pub(crate) fn script_force_forwards(&self) -> Vec<ForceForward> {
        self.script_force_forwards
            .lock()
            .map(|held| held.clone())
            .unwrap_or_default()
    }

    /// Record what one Q464 seam call answered ([`ForceSeam`]). Test builds only;
    /// the production build carries no field and this call is not compiled.
    #[cfg(test)]
    pub(crate) fn note_script_force_seam(&self, seam: ForceSeam) {
        if let Ok(mut held) = self.script_force_seams.lock() {
            held.push(seam);
        }
    }

    /// Every answer [`Self::note_script_force_seam`] took, in call order, and one
    /// per entry of [`Self::script_force_forwards`] the frame handed a worker.
    /// Test builds only.
    #[cfg(test)]
    pub(crate) fn script_force_seams(&self) -> Vec<ForceSeam> {
        self.script_force_seams
            .lock()
            .map(|held| held.clone())
            .unwrap_or_default()
    }

    pub(crate) fn set_selected(&self, local_id: u32, selected: bool) -> bool {
        if self.hidden(local_id) {
            return false;
        }
        let stored = self.by_local_id.contains_key(&local_id);
        let mut runtime = self.runtime();
        if let Some(prim) = runtime.parts.get_mut(&local_id) {
            prim.selected = selected;
            return true;
        }
        if !stored {
            return false;
        }
        if selected {
            runtime.selected.insert(local_id);
        } else {
            runtime.selected.remove(&local_id);
        }
        true
    }

    /// `part.SoundRadius = value` (`SoundModule.cs` 195), the write-back a
    /// zero radius gets. A runtime part takes it directly; an admitted part
    /// keeps it in the overlay [`Self::with_edits`] applies, because its
    /// group is immutable. A removed or hidden part refuses, as
    /// `TryGetSceneObjectPart` would not have found it.
    pub(crate) fn set_sound_radius(&self, local_id: u32, radius: f64) -> bool {
        if self.hidden(local_id) {
            return false;
        }
        let stored = self.by_local_id.contains_key(&local_id);
        let mut runtime = self.runtime();
        if let Some(prim) = runtime.parts.get_mut(&local_id) {
            prim.part.sound_radius = radius;
            return true;
        }
        if !stored {
            return false;
        }
        runtime.sound_radius.insert(local_id, radius);
        true
    }

    /// `part.SoundFlags = flags`, the plain field write
    /// `SoundModule.PlayAttachedSound` 130 makes — `0` from every caller it
    /// has — with the same shape as [`Self::set_sound_radius`]: a runtime part
    /// takes it directly, an admitted part keeps it in the overlay
    /// [`Self::with_edits`] applies, and a removed or hidden part refuses.
    /// Nothing is scheduled and no update is offered, because the pin's method
    /// calls neither `ScheduleFullUpdate` nor `SendFullUpdateToAllClients`.
    /// (Q613)
    pub(crate) fn set_sound_flags(&self, local_id: u32, flags: u8) -> bool {
        if self.hidden(local_id) {
            return false;
        }
        let stored = self.by_local_id.contains_key(&local_id);
        let mut runtime = self.runtime();
        if let Some(prim) = runtime.parts.get_mut(&local_id) {
            prim.part.sound_flags = flags;
            return true;
        }
        if !stored {
            return false;
        }
        runtime.sound_flags.insert(local_id, flags);
        true
    }

    /// `part.SoundQueueing = queueing`, the write
    /// `SoundModule.SetSoundQueueing` 458–459 makes and the pin's only writer
    /// of the flag, with the same shape as [`Self::set_sound_radius`]. The
    /// property is a plain auto-property (`SceneObjectPart.cs` 278) — no
    /// group mark, no schedule and no update ride the pin's write, and none
    /// ride this one. (Q613)
    pub(crate) fn set_sound_queueing(&self, local_id: u32, queueing: bool) -> bool {
        if self.hidden(local_id) {
            return false;
        }
        let stored = self.by_local_id.contains_key(&local_id);
        let mut runtime = self.runtime();
        if let Some(prim) = runtime.parts.get_mut(&local_id) {
            prim.part.sound_queueing = queueing;
            return true;
        }
        if !stored {
            return false;
        }
        runtime.sound_queueing.insert(local_id, queueing);
        true
    }

    /// A part's collision-sound runtime state (Q611). No entry reads as the
    /// default: nothing was ever stamped, and no collider was ever delivered
    /// to the part. The state rides the part's local id — a welded linkset's
    /// child carries its own, as the pin's part objects do — and
    /// [`Self::remove_group`] retires it with the owner.
    pub(crate) fn part_sound_state(&self, local_id: u32) -> PartSoundState {
        self.runtime()
            .collision_parts
            .get(&local_id)
            .cloned()
            .unwrap_or_default()
    }

    /// Writes a part's collision-sound state. The frame thread is the only
    /// writer, reaching it only through a resolved, not-hidden part.
    pub(crate) fn set_part_sound_state(&self, local_id: u32, state: PartSoundState) {
        self.runtime().collision_parts.insert(local_id, state);
    }

    /// `SceneObjectGroup.m_lastCollisionSoundMS` for the group rooted at
    /// `root_local_id` (Q611). `None` is never stamped, which passes every
    /// window; the frame thread is the only writer.
    pub(crate) fn group_collision_stamp(&self, root_local_id: u32) -> Option<f64> {
        self.runtime().collision_groups.get(&root_local_id).copied()
    }

    /// The stamp write `CollisionSoundThrottled` makes when a check passes
    /// (6969), keyed by the group root.
    pub(crate) fn set_group_collision_stamp(&self, root_local_id: u32, now_ms: f64) {
        self.runtime()
            .collision_groups
            .insert(root_local_id, now_ms);
    }

    /// `ClientChangeObject` and `doChangeObject` for one live part.
    /// A rezzed prim has no physics actor, so the scale clamp is the nonphysical limit.
    pub(crate) fn apply_change(
        &self,
        local_id: u32,
        change: Change,
        decision: EditDecision,
    ) -> Applied {
        let _recount = PhysicalRecount(&self.physical_parts);
        if self.hidden(local_id) {
            return untouched();
        }
        let Some((mut links, mut back)) = self.gather_edit(local_id) else {
            return untouched();
        };
        // `IsAttachment` is `m_isAttachment` (Q571a): the registry the attach
        // writer fills, read for the group the edit addresses. `doChangeObject`
        // and `ScheduleTerseUpdate` take this branch for a worn group.
        let attachment = self.is_attachment(local_id);
        let limits = ScaleLimits {
            min: self.physics_limits.nonphys_min,
            max: self.physics_limits.nonphys_max,
        };
        let applied = object_change::apply(
            &mut links,
            local_id,
            change,
            decision,
            limits,
            [256.0, 256.0],
            attachment,
        );
        if applied.changed {
            back.paint(&links);
            self.store_edit(back);
        }
        applied
    }

    /// The pin's `llScaleByFactor` write (`LSLSystemAPI.cs` 2049-2076 at
    /// Pin10, Q498): the whole group the addressed part sits in scales by one
    /// factor, or nothing does. The pin's null host, deleted group and
    /// at-or-below-zero factor all answer 0 before a part is read — the frame
    /// handler carries the host's own answers — and its part check, the
    /// resize of every part, the non-root offset scaling and the full-update
    /// schedules run in [`object_change::scale_by_factor`], which the write
    /// applies through the same `gather_edit`/`store_edit` path
    /// [`Self::apply_change`] runs, in frame order (D39). `None` is the pin's
    /// 0: the group stays exactly as it was.
    ///
    /// The clamp is the nonphysical limit the recording verifies: the pin's
    /// `Resize` (`SceneObjectPart.cs` 3304-3327) reads the part's physics
    /// actor and takes `m_minPhys`/`m_maxPhys` for one that is physical, but
    /// the harness that records the row makes no actors ("the scene never sees
    /// a physical part here", `tools/script-oracle/Sets/Scale.cs`), so every
    /// recorded part takes the nonphysical limit, and the pin's factor check
    /// already holds every written axis inside [0.01, 64] — within the
    /// nonphysical [0.001, 256] — so the clamp only ever acts on a NaN factor,
    /// which rides to the maximum exactly as `llSetScale`'s does. `docs/found/
    /// Q498.md` records the actor branch as unreachable from a recording, and D244 records the live-region divergence it leaves and the physical-prim check that would see it.
    pub(crate) fn apply_scale_by_factor(&self, local_id: u32, factor: f32) -> Option<Applied> {
        let _recount = PhysicalRecount(&self.physical_parts);
        if self.hidden(local_id) {
            return None;
        }
        let (mut links, mut back) = self.gather_edit(local_id)?;
        let limits = ScaleLimits {
            min: self.physics_limits.nonphys_min,
            max: self.physics_limits.nonphys_max,
        };
        let applied = object_change::scale_by_factor(&mut links, factor, limits)?;
        back.paint(&links);
        self.store_edit(back);
        Some(applied)
    }

    fn gather_edit(&self, local_id: u32) -> Option<(Vec<LinkPart>, EditBack)> {
        {
            // The runtime set is the authority for the ids it holds: a member
            // edits its whole linkset, root first, and a solo — including a
            // delinked part whose admitted entry stays behind — edits itself
            // (Q71).
            let runtime = self.runtime();
            if let Some(prim) = runtime.parts.get(&local_id) {
                if let Some(&root_id) = runtime.link_of.get(&local_id) {
                    let order = runtime.link_order.get(&root_id)?;
                    let mut seeds = Vec::with_capacity(order.len());
                    for id in order {
                        let prim = runtime.parts.get(id)?;
                        seeds.push((prim.part.clone(), Arc::clone(&prim.update)));
                    }
                    let links = seeds.iter().map(|(part, _)| link_of(part)).collect();
                    return Some((
                        links,
                        EditBack::Linkset {
                            parts: seeds.iter().map(|(part, _)| part.clone()).collect(),
                            updates: seeds.into_iter().map(|(_, update)| update).collect(),
                        },
                    ));
                }
                let part = prim.part.clone();
                let update = Arc::clone(&prim.update);
                return Some((
                    vec![link_of(&part)],
                    EditBack::Runtime {
                        part: Box::new(part),
                        update,
                    },
                ));
            }
        }
        if let Some(&index) = self.by_local_id.get(&local_id) {
            let group = self.parts[index].group;
            let mut seeds = Vec::new();
            for entry in self.parts.iter().filter(|entry| entry.group == group) {
                seeds.push(((*entry.snapshot).clone(), Arc::clone(&entry.update)));
            }
            let runtime = self.runtime();
            for (part, update) in &mut seeds {
                if let Some(posed) = runtime.posed.get(&part.local_id) {
                    *part = (*posed.part).clone();
                    *update = Arc::clone(&posed.update);
                }
            }
            drop(runtime);
            let links = seeds.iter().map(|(part, _)| link_of(part)).collect();
            return Some((
                links,
                EditBack::Stored {
                    parts: seeds.iter().map(|(part, _)| part.clone()).collect(),
                    updates: seeds.into_iter().map(|(_, update)| update).collect(),
                },
            ));
        }
        None
    }

    fn store_edit(&self, back: EditBack) {
        let window = self.persist_sample();
        let root = back.root_local();
        // Read the attachment fact before the guard below: `is_attachment` takes
        // the same mutex and `std::sync::Mutex` is not reentrant, so calling it
        // under the guard deadlocks the frame thread. All three branches ask
        // about this same root, so one read serves them (Q571a).
        let attachment = self.attachment(root);
        let mut runtime = self.runtime();
        match back {
            EditBack::Runtime { part, update } => {
                let local_id = part.local_id;
                let Some(prim) = runtime.parts.get_mut(&local_id) else {
                    return;
                };
                prim.part = *part;
                let linkset = LinksetUpdateFlags::from_parts(&prim.part, &[]);
                let revised = match update.as_ref() {
                    Ok(block) => block.revise(&prim.part, &linkset, local_id, attachment),
                    Err(err) => Err(copy_update_error(err)),
                };
                prim.update = Arc::new(revised);
            }
            EditBack::Stored { parts, updates } => {
                let Some(root_part) = parts.first() else {
                    return;
                };
                let root_id = root_part.local_id;
                let linkset = LinksetUpdateFlags::from_parts(root_part, &parts[1..]);
                for (part, update) in parts.into_iter().zip(updates) {
                    let revised = match update.as_ref() {
                        Ok(block) => block.revise(&part, &linkset, root_id, attachment),
                        Err(err) => Err(copy_update_error(err)),
                    };
                    runtime.posed.insert(
                        part.local_id,
                        PosedPart {
                            part: Arc::new(part),
                            update: Arc::new(revised),
                        },
                    );
                }
            }
            EditBack::Linkset { parts, updates } => {
                let Some(root_part) = parts.first() else {
                    return;
                };
                let root_id = root_part.local_id;
                let linkset = LinksetUpdateFlags::from_parts(root_part, &parts[1..]);
                for (part, update) in parts.into_iter().zip(updates) {
                    let revised = match update.as_ref() {
                        Ok(block) => block.revise(&part, &linkset, root_id, attachment),
                        Err(err) => Err(copy_update_error(err)),
                    };
                    // A runtime linkset member keeps its live state in the
                    // runtime set (Q71).
                    if let Some(prim) = runtime.parts.get_mut(&part.local_id) {
                        prim.part = part;
                        prim.update = Arc::new(revised);
                    }
                }
            }
        }
        self.stamp_changed(&mut runtime, root, window);
    }

    /// Drop one task-inventory item from a part's inventory: the half of
    /// `SceneObjectPartInventory.RemoveInventoryItem`
    /// (`SceneObjectPartInventory.cs` 1472-1502 at Pin10) that a script's
    /// OSSL remove writes (Q536, `osRemoveLinkInventory`). The removal rides
    /// the same edit path a move, rotation or scale rides — `gather_edit`
    /// collects the part, `store_edit` writes it back with its block
    /// revised, which is also where the pin's `HasGroupChanged` stamp and
    /// its `ScheduleFullUpdate` revision step come from
    /// (`SceneObjectPart.cs` 3399-3412) — so the part every read returns,
    /// the runtime part, the posed part or the snapshot, carries the
    /// removal. The inventory serial steps with the removal, as the pin's
    /// `m_inventorySerial++` does.
    ///
    /// `false` leaves the part alone: a gone or hidden part, or one holding
    /// no item with this id — the pin answers -1 and changes nothing then.
    ///
    /// The pin's script bookkeeping is not here: the `m_scripts` removal,
    /// the `Scripted` flag, `TriggerRemoveScript` and the changed event all
    /// hang on the removed item being a script. What the row's *recording*
    /// removes is notecards — the remove section's `child-items` after the
    /// removal is `cfg,gesture1,script1`, the script surviving it — but the
    /// reachable input is not, because the same child holds `script1` at
    /// `type 10` (recording line 12) and a script can name it. What happens
    /// then is the registered divergence and not a measurement: the item is
    /// removed, the serial steps and no script session is stopped, because
    /// the stored scene models none and the path from this edit into the
    /// scripting thread is outside this row's eight functions and its id
    /// block. Refusing a script item instead would be a divergence the pin
    /// does not have: `osRemoveLinkInventory` (`LSLSystemAPI.cs`
    /// 12177-12185) has no script branch, resolving the part, finding the
    /// item by name and calling `RemoveInventoryItem(item.ItemID)` whatever
    /// it is (docs/found/Q536.md).
    pub(crate) fn remove_inventory_item(&self, local_id: u32, item_id: Uuid) -> bool {
        if self.hidden(local_id) {
            return false;
        }
        let Some((links, mut back)) = self.gather_edit(local_id) else {
            return false;
        };
        // An inventory change paints no geometry: the gathered link views
        // stay as the gather found them.
        let _ = links;
        let Some(target) = back.part_mut(local_id) else {
            return false;
        };
        let before = target.items.len();
        target.items.retain(|item| item.item_id != item_id);
        if target.items.len() == before {
            // No such item on this part: nothing removed, nothing stored.
            return false;
        }
        // The pin's `m_inventorySerial++`, inside the branch that removed an
        // item and unconditional within it (`SceneObjectPartInventory.cs`
        // 1477-1490), so an emptied part still steps. The step is the one the
        // link and owner paths take — the field's own value, 0 when the store
        // load left it unset, wrapping at the type's maximum as the pin's
        // unchecked `uint` `++` does (Q71, `crates/ferroan-scene/src/link.rs`)
        // — and not the object XML writer's spelled default, which is what
        // goes on the wire when the field is unset and not a counter.
        target.inventory_serial = Some(target.inventory_serial.unwrap_or(0).wrapping_add(1));
        self.store_edit(back);
        true
    }

    /// Texture, shape, extra parameters, click action or material.
    /// A denied size and a texture that did not change leave the part alone.
    /// A child shape edit stamps the root rez clock.
    pub(crate) fn apply_appearance(
        &self,
        local_id: u32,
        edit: &crate::prim_appearance::AppearanceEdit,
    ) -> crate::prim_appearance::AppearanceEffect {
        let _recount = PhysicalRecount(&self.physical_parts);
        let none = crate::prim_appearance::AppearanceEffect {
            stored: false,
            full: false,
            anim: false,
            physics: false,
            child_shape: false,
            // Every arm that stores a `changed` mask also stores, so the effect
            // this returns never carries one.
            changed: 0,
        };
        if self.hidden(local_id) {
            return none;
        }
        let Some(view) = self.view(local_id) else {
            return none;
        };
        let mut part = (*self.with_edits(Arc::clone(&view.part))).clone();
        let mut effect = crate::prim_appearance::apply_edit(&mut part, edit);
        // `UpdateExtraParam` calls `ScheduleFullAnimUpdate` after the shape write.
        if matches!(edit, crate::prim_appearance::AppearanceEdit::Extra { .. }) && effect.full {
            effect.anim = crate::prim_appearance::extra_full_with_anim(
                part.animations.is_some(),
                self.root_mesh_flags(local_id, &part),
            );
        }
        if !effect.stored {
            return none;
        }
        let root = self.root_local(local_id).unwrap_or(local_id);
        let linkset = self.linkset_for_edit(local_id, &part);
        let revised = match view.update.as_ref() {
            Ok(block) => block.revise(&part, &linkset, root, self.attachment(root)),
            Err(err) => Err(copy_update_error(err)),
        };
        let revised = Arc::new(revised);
        let window = self.persist_sample();
        let mut runtime = self.runtime();
        if let Some(prim) = runtime.parts.get_mut(&local_id) {
            prim.part = part;
            prim.update = revised;
        } else if self.by_local_id.contains_key(&local_id) {
            runtime.posed.insert(
                local_id,
                PosedPart {
                    part: Arc::new(part),
                    update: revised,
                },
            );
        } else {
            return none;
        }
        if effect.child_shape && local_id != root {
            runtime.rezzed.insert(root, viewer_cache::utc_ticks());
        }
        // `HasGroupChanged`, and the one appearance write that never sets it.
        // `PRIM_TYPE` case 7's curve survives the sculpt helper's 8942 `return`
        // (`LSLSystemAPI.cs` 8481), and the helper's `UpdateShape` — the only
        // writer of the flag (`SceneObjectPart.cs` 5239) — does not run, so the
        // group stays clean: the part above keeps the byte and its cached update
        // block keeps the curve, and the root stays out of `dirty` for the next
        // `collect_backup` to take. Every other edit here reaches a part setter
        // that sets it, which is what `AppearanceEdit::marks_group` reads.
        if edit.marks_group() {
            self.stamp_changed(&mut runtime, root, window);
        }
        effect
    }

    /// One prim media write — an UPDATE, a navigate or a script-driven set —
    /// applied the way [`Self::apply_appearance`] applies an appearance edit:
    /// the live part is cloned, `mutate` runs the pin's write against the
    /// clone, and a clone the write changed replaces the live part with its
    /// revised update block. A write that changed nothing — a refusal before
    /// its first face, or the `SetMediaEntry` no-op a null entry on a
    /// listless prim takes — leaves the part alone.
    ///
    /// A refused write that had already changed something keeps those
    /// changes: the pin mutates the live part in place and an exception cut
    /// short keeps whatever was written before it (docs/found/Q609.md), so
    /// the clone writes back and the change stamps the cache clock like any
    /// other edit. The one difference is the save: the pin's own `HasGroupChanged`
    /// never runs for a write that threw, and its in-memory partial state is
    /// lost at a region restart, while Ferroan's persists. The viewer offer
    /// is the frame's to make, and it offers only on success — the pin's
    /// schedule never runs for a throw either.
    ///
    /// `None` is the pin's missing part: a part that left between the
    /// caller's resolve and this write, or one the hidden set already holds.
    pub(crate) fn apply_media(
        &self,
        local_id: u32,
        mutate: impl FnOnce(&mut ObjectPart) -> crate::media_write::MediaRun,
    ) -> Option<crate::media_write::MediaRun> {
        let _recount = PhysicalRecount(&self.physical_parts);
        if self.hidden(local_id) {
            return None;
        }
        let view = self.view(local_id)?;
        let mut part = (*self.with_edits(Arc::clone(&view.part))).clone();
        let run = mutate(&mut part);
        if !run.wrote {
            return Some(run);
        }
        let root = self.root_local(local_id).unwrap_or(local_id);
        let linkset = self.linkset_for_edit(local_id, &part);
        let revised = match view.update.as_ref() {
            Ok(block) => block.revise(&part, &linkset, root, self.attachment(root)),
            Err(err) => Err(copy_update_error(err)),
        };
        let revised = Arc::new(revised);
        let window = self.persist_sample();
        let mut runtime = self.runtime();
        if let Some(prim) = runtime.parts.get_mut(&local_id) {
            prim.part = part;
            prim.update = revised;
        } else if self.by_local_id.contains_key(&local_id) {
            runtime.posed.insert(
                local_id,
                PosedPart {
                    part: Arc::new(part),
                    update: revised,
                },
            );
        } else {
            // The part left between the resolve and this write; the pin's
            // request would have missed it too.
            return None;
        }
        self.stamp_changed(&mut runtime, root, window);
        Some(run)
    }

    /// Applies one render-material edit to a part (Q505): the entries and the
    /// overrides [`crate::gltf`] moved, then the `MatOvrd` column re-serialized
    /// from the override list the edit left, so the runtime part and the stored
    /// column agree. A hidden or gone part is left alone, and an edit that
    /// changed nothing leaves the part alone. `true` when the part changed, so
    /// the caller offers the `MaterialOvr | FullUpdate` the pin's
    /// `ScheduleOverrideUpdate` schedules. Render materials move no physics, so
    /// this does not run the physical recount an appearance edit does.
    pub(crate) fn apply_render_materials(
        &self,
        local_id: u32,
        op: impl FnOnce(&mut ObjectPart) -> bool,
    ) -> bool {
        if self.hidden(local_id) {
            return false;
        }
        let Some(view) = self.view(local_id) else {
            return false;
        };
        let mut part = (*self.with_edits(Arc::clone(&view.part))).clone();
        if !op(&mut part) {
            return false;
        }
        part.raw.mat_ovrd = crate::xml::materials_mat_ovrd(&part.shape.materials);
        let root = self.root_local(local_id).unwrap_or(local_id);
        let linkset = self.linkset_for_edit(local_id, &part);
        let revised = match view.update.as_ref() {
            Ok(block) => block.revise(&part, &linkset, root, self.attachment(root)),
            Err(err) => Err(copy_update_error(err)),
        };
        let revised = Arc::new(revised);
        let window = self.persist_sample();
        let mut runtime = self.runtime();
        if let Some(prim) = runtime.parts.get_mut(&local_id) {
            prim.part = part;
            prim.update = revised;
        } else if self.by_local_id.contains_key(&local_id) {
            runtime.posed.insert(
                local_id,
                PosedPart {
                    part: Arc::new(part),
                    update: revised,
                },
            );
        } else {
            return false;
        }
        self.stamp_changed(&mut runtime, root, window);
        true
    }

    /// One part's dynamic-texture face write (Q604):
    /// [`crate::dynamic_texture::update_part`] runs against a clone of the
    /// live part, and the clone replaces it with its revised update block
    /// only when the pin's dirty gate let the stored entry change. A write
    /// the gate refused leaves the part alone. Texture writes move no
    /// physics, so this does not run the physical recount. `None` is the
    /// hidden or gone part; the caller then answers without a write.
    pub(crate) fn apply_dynamic_texture(
        &self,
        local_id: u32,
        texture_id: Uuid,
        face: i32,
    ) -> Option<crate::dynamic_texture::PartTextureUpdate> {
        if self.hidden(local_id) {
            return None;
        }
        let view = self.view(local_id)?;
        let mut part = (*self.with_edits(Arc::clone(&view.part))).clone();
        let update = crate::dynamic_texture::update_part(&mut part, texture_id, face);
        if !update.changed {
            return Some(update);
        }
        let root = self.root_local(local_id).unwrap_or(local_id);
        let linkset = self.linkset_for_edit(local_id, &part);
        let revised = match view.update.as_ref() {
            Ok(block) => block.revise(&part, &linkset, root, self.attachment(root)),
            Err(err) => Err(copy_update_error(err)),
        };
        let revised = Arc::new(revised);
        let window = self.persist_sample();
        let mut runtime = self.runtime();
        if let Some(prim) = runtime.parts.get_mut(&local_id) {
            prim.part = part;
            prim.update = revised;
        } else if self.by_local_id.contains_key(&local_id) {
            runtime.posed.insert(
                local_id,
                PosedPart {
                    part: Arc::new(part),
                    update: revised,
                },
            );
        } else {
            return None;
        }
        self.stamp_changed(&mut runtime, root, window);
        Some(update)
    }

    /// Applies one part's texture-animation blob (Q432d's worked example,
    /// Q500's row): the 16 bytes the pin's `AddTextureAnimation` writes —
    /// empty when the mode is `ANIM_OFF` — onto the part, the update block
    /// re-serialized from it (`TextureAnim` column, prim_update's own
    /// clone). A hidden or gone part is left alone. The pin fires the part's
    /// full update for every prim its selection wrote, even when the bytes
    /// are the part already carried (`SceneObjectPart.cs` 7544-7546), so
    /// this does not gate on equality: `true` when the part existed and the
    /// write landed, and the caller offers the full update as the pin's
    /// `ScheduleUpdate(PrimUpdateFlags.FullUpdate)` does. Texture animation
    /// moves no physics, so this does not run the physical recount an
    /// appearance edit does.
    pub(crate) fn apply_texture_anim(&self, local_id: u32, blob: Vec<u8>) -> bool {
        if self.hidden(local_id) {
            return false;
        }
        let Some(view) = self.view(local_id) else {
            return false;
        };
        let mut part = (*self.with_edits(Arc::clone(&view.part))).clone();
        part.texture_animation = blob;
        let root = self.root_local(local_id).unwrap_or(local_id);
        let linkset = self.linkset_for_edit(local_id, &part);
        let revised = match view.update.as_ref() {
            Ok(block) => block.revise(&part, &linkset, root, self.attachment(root)),
            Err(err) => Err(copy_update_error(err)),
        };
        let revised = Arc::new(revised);
        let window = self.persist_sample();
        let mut runtime = self.runtime();
        if let Some(prim) = runtime.parts.get_mut(&local_id) {
            prim.part = part;
            prim.update = revised;
        } else if self.by_local_id.contains_key(&local_id) {
            runtime.posed.insert(
                local_id,
                PosedPart {
                    part: Arc::new(part),
                    update: revised,
                },
            );
        } else {
            // The part left between the resolve and this write; the pin's
            // request would have missed it too.
            return false;
        }
        self.stamp_changed(&mut runtime, root, window);
        true
    }

    /// Whether one of the pin's two group status writes would leave every part
    /// of the addressed part's group exactly as it stands, so
    /// [`Self::apply_flag_edit`] can be left alone (Q504's FIX 4).
    ///
    /// The pin runs `PRIM_PHYSICS`, `PRIM_PHANTOM` and `PRIM_TEMP_ON_REZ` once
    /// per selected part and each application reaches the group's `UpdateFlags`
    /// over the group's own word (`LSLSystemAPI.cs` 8017-8032,
    /// `SceneObjectGroup.cs` 3601-3614), so a repeat over a group that already
    /// stands changes nothing there either: `UpdatePrimFlags` returns before its
    /// flag writes, its `HasGroupChanged` and its `ScheduleFullUpdate`
    /// (`SceneObjectPart.cs` 4937-4941). Ferroan's `apply_flag_edit` reaches the
    /// same verdict the hard way — it copies the group's whole parts, inventory
    /// included, twice, runs `apply_group`, and only then finds the edit stored
    /// nothing — and the prim-params walk pays that per selected part, which is
    /// what made one unchanged flag on a 128-prim object cost 54.8 ms with all
    /// 128 selected. This reads the four bits instead of copying the parts.
    ///
    /// The target is computed exactly as `prim_flags::apply_group` computes it
    /// for these two variants: the bit the write names, and the other three off
    /// the group's root, which `UpdateFlags` reads from `RootPart.Flags`
    /// (`SceneObjectGroup.cs` 498-527). Every part is then compared against
    /// that target through [`Self::view`], the same resolution the write itself
    /// reads, and the volume-detect bit through `prim_flags::volume_on` so a
    /// part whose field and flag bit disagree reads as the write reads it. The
    /// comparison is deliberately
    /// conservative: `update_prim_flags` forces phantom on with volume detect
    /// and off when volume detect goes off (`SceneObjectPart.cs` 4943-4949),
    /// and a part that would take either change differs from the unadjusted
    /// target, so the guard answers `false` and the write runs.
    ///
    /// `false` whenever the part or its group cannot be resolved — the same
    /// cases [`Self::apply_flag_edit`] answers with the empty effect, which the
    /// caller offers as nothing. Two things the write would otherwise run are
    /// left behind, and neither is observable here: `track_actor_edits` skips a
    /// part whose flags did not change (2967-2969), and the storage dance
    /// [`Self::note_temporary_storage`] runs is idempotent — a queued delete is
    /// already queued, and a group that stands permanent has no delete to
    /// cancel, because every path that set the bit cancels it again on the way
    /// back and `persist::persists` keeps a temporary group out of the save
    /// batch whatever the queue holds.
    pub(crate) fn group_flag_write_is_a_noop(
        &self,
        edit: &crate::prim_flags::PrimFlagEdit,
    ) -> bool {
        let (local_id, named_physics, named_temporary, named_phantom) = match *edit {
            crate::prim_flags::PrimFlagEdit::ScriptStatusFlags {
                local_id,
                use_physics,
                phantom,
            } => (local_id, Some(use_physics), None, Some(phantom)),
            crate::prim_flags::PrimFlagEdit::ScriptTemporaryStatus {
                local_id,
                temporary,
            } => (local_id, None, Some(temporary), None),
            _ => return false,
        };
        if local_id == 0 || self.hidden(local_id) {
            return false;
        }
        let Some(ids) = self.group_local_ids(local_id) else {
            return false;
        };
        // `ids[0]` is the root: the runtime link order and the admitted group
        // both list it first, as `apply_flag_edit`'s `split_first` assumes.
        let Some(root) = self.view(ids[0]) else {
            return false;
        };
        let (want_physics, want_phantom, want_temporary) = (
            named_physics.unwrap_or(root.part.flags & PHYSICS != 0),
            named_phantom.unwrap_or(root.part.flags & PHANTOM != 0),
            named_temporary.unwrap_or(root.part.flags & TEMPORARY_ON_REZ != 0),
        );
        let want_volume = crate::prim_flags::volume_on(&root.part);
        ids.iter().all(|id| {
            self.view(*id).is_some_and(|part| {
                (part.part.flags & PHYSICS != 0) == want_physics
                    && (part.part.flags & PHANTOM != 0) == want_phantom
                    && (part.part.flags & TEMPORARY_ON_REZ != 0) == want_temporary
                    && crate::prim_flags::volume_on(&part.part) == want_volume
            })
        })
    }

    /// Flags, extra physics columns, a permission-mask edit, or a transfer.
    /// A missing part is left alone. A permission edit revises the root and
    /// stamps the cache clock even when no mask changes (`ScheduleFullUpdate`).
    pub(crate) fn apply_flag_edit(
        &self,
        edit: &crate::prim_flags::PrimFlagEdit,
    ) -> crate::prim_flags::FlagEffect {
        let _recount = PhysicalRecount(&self.physical_parts);
        let local_id = edit.local_id();
        if local_id == 0 || self.hidden(local_id) {
            return crate::prim_flags::FlagEffect::none();
        }
        let Some(ids) = self.group_local_ids(local_id) else {
            return crate::prim_flags::FlagEffect::none();
        };
        let Some(views) = ids
            .iter()
            .map(|id| self.view(*id))
            .collect::<Option<Vec<_>>>()
        else {
            return crate::prim_flags::FlagEffect::none();
        };
        let mut parts: Vec<ObjectPart> = views
            .iter()
            .map(|view| (*self.with_edits(Arc::clone(&view.part))).clone())
            .collect();
        let before = parts.clone();
        let effect = crate::prim_flags::apply_group(&mut parts, edit);
        self.track_actor_edits(&before, &parts);
        self.note_temporary_storage(&parts, edit);
        self.note_temporary_expiry(&before, &parts);
        if !effect.stored && effect.crc_delta.iter().all(|(_, steps)| *steps == 0) {
            return effect;
        }
        let root = ids[0];
        let Some((root_part, children)) = parts.split_first() else {
            return effect;
        };
        let linkset = LinksetUpdateFlags::from_parts(root_part, children);
        for (view, (part, previous)) in views.iter().zip(parts.iter().zip(before.iter())) {
            let steps = effect
                .crc_delta
                .iter()
                .find(|(id, _)| *id == part.local_id)
                .map(|(_, steps)| *steps)
                .unwrap_or(0);
            if part == previous && steps == 0 {
                continue;
            }
            let revised = match view.update.as_ref() {
                Ok(block) => block.revise_steps(part, &linkset, root, steps, self.attachment(root)),
                Err(err) => Err(copy_update_error(err)),
            };
            let revised = Arc::new(revised);
            let mut runtime = self.runtime();
            if let Some(prim) = runtime.parts.get_mut(&part.local_id) {
                prim.part = part.clone();
                prim.update = revised;
            } else if self.by_local_id.contains_key(&part.local_id) {
                runtime.posed.insert(
                    part.local_id,
                    PosedPart {
                        part: Arc::new(part.clone()),
                        update: revised,
                    },
                );
            }
        }
        let window = self.persist_sample();
        self.stamp_changed(&mut self.runtime(), root, window);
        effect
    }

    /// `llSetObjectPermMask`'s write (`LSLSystemAPI.cs` 11641-11650 at
    /// Pin10): the **addressed part's** own mask field, set verbatim to
    /// `(uint)value`. No masking against the base, no god fold and no child
    /// adjustment — those are `prim_flags::apply_permissions`'s, the
    /// viewer's `ClientChangeObjectPermissions` edit, and this function is
    /// not it. `field` is the pin's switch index: 0 Base, 1 Owner, 2 Group,
    /// 3 Everyone, 4 NextOwner; any other index answers without writing, as
    /// the pin's `default: return` does. `None` is the gone or hidden part,
    /// which the pin's null-host return covers.
    ///
    /// The pin ends the write with `m_host.ParentGroup?.InvalidateDeepEffectivePerms()`
    /// (`SceneObjectGroup.Inventory.cs` 281-288), which flips the group's two
    /// cached-aggregate flags under its lock and **schedules no update**: the
    /// masks change in the scene and the viewers learn them at whatever full
    /// update comes next. Ferroan caches no aggregate to flip —
    /// `client_flags::LinksetPermissions::from_parts` folds on read — so its
    /// counterpart is the half that is observable here: the write lands on
    /// the live part, the part's stored update block is rebuilt from it so
    /// the scene's own state carries the new masks, the CRC takes no steps
    /// because the pin calls `ScheduleFullUpdate` nowhere on this path, and
    /// the persistence window is stamped so the change is saved. The frame
    /// offers nothing, as the pin sends nothing. docs/found/Q496.md records
    /// the shape (D222).
    pub(crate) fn set_object_perm_mask(&self, local_id: u32, field: u8, value: u32) -> Option<()> {
        if local_id == 0 || self.hidden(local_id) {
            return None;
        }
        let ids = self.group_local_ids(local_id)?;
        let views = ids
            .iter()
            .map(|id| self.view(*id))
            .collect::<Option<Vec<_>>>()?;
        let mut parts: Vec<ObjectPart> = views
            .iter()
            .map(|view| (*self.with_edits(Arc::clone(&view.part))).clone())
            .collect();
        let before = parts.clone();
        // The pin writes `m_host`, the calling part itself, so the addressed
        // part is the one the call names and not the group's root.
        let addressed = parts.iter_mut().find(|part| part.local_id == local_id)?;
        match field {
            0 => addressed.base_mask = value,
            1 => addressed.owner_mask = value,
            2 => addressed.group_mask = value,
            3 => addressed.everyone_mask = value,
            4 => addressed.next_owner_mask = value,
            _ => return None,
        }
        let root = ids[0];
        let (root_part, children) = parts.split_first()?;
        let linkset = LinksetUpdateFlags::from_parts(root_part, children);
        let attachment = self.attachment(root);
        for (view, (part, previous)) in views.iter().zip(parts.iter().zip(before.iter())) {
            if part == previous {
                continue;
            }
            let revised = match view.update.as_ref() {
                Ok(block) => block.revise_steps(part, &linkset, root, 0, attachment),
                Err(err) => Err(copy_update_error(err)),
            };
            let revised = Arc::new(revised);
            let mut runtime = self.runtime();
            if let Some(prim) = runtime.parts.get_mut(&part.local_id) {
                prim.part = part.clone();
                prim.update = revised;
            } else if self.by_local_id.contains_key(&part.local_id) {
                runtime.posed.insert(
                    part.local_id,
                    PosedPart {
                        part: Arc::new(part.clone()),
                        update: revised,
                    },
                );
            }
        }
        let window = self.persist_sample();
        self.stamp_changed(&mut self.runtime(), root, window);
        Some(())
    }

    /// `llAllowInventoryDrop`'s write (Q448): the pin's
    /// `m_host.ParentGroup.RootPart.AllowedDrop = (add != 0)`
    /// (`LSLSystemAPI.cs` 5695 at Pin10) on the linkset's **root**, not the
    /// calling part, followed by `RootPart.aggregateScriptEvents()` (5698).
    /// The aggregation (`SceneObjectPart.cs` 5451-5502) folds the part's
    /// `AllowedDrop` field into `m_localFlags` as `PrimFlags.AllowInventoryDrop`
    /// (5478-5483, the bit 65536 in the pin's OpenMetaverse dependency) and,
    /// called on the root, takes the `ParentGroup.RootPart == this` branch
    /// (5491-5493) into the group's own aggregation
    /// (`SceneObjectGroup.cs` 3076-3129), which ends at
    /// `ScheduleGroupForFullUpdate()` (3128, 4047-4063): with a viewer
    /// connected that runs `ScheduleFullUpdate` on the root and on every child,
    /// and `ScheduleFullUpdate` increments `PseudoCRC` before the send
    /// (`SceneObjectPart.cs` 3399-3414).
    ///
    /// Both halves land here, each where the pin keeps it. The stored
    /// `AllowedDrop` field is written — it is the column and the archive
    /// element that persist (`MySQLSimulationData.cs` 171, 1187 and
    /// 1692-1695 bind it separately from `flags`) — and the group's wire CRC
    /// takes one step per part, the group schedule's per-part
    /// `++PseudoCRC`. The stored flags word takes **no** bit: the pin's `Flags`
    /// setter strips `Touch`, `Money` and `AllowInventoryDrop` from every
    /// stored word (`SceneObjectPart.cs` 1605-1615), the bit lives only in
    /// `m_localFlags`, and the wire word ORs it in at send time through
    /// `GetEffectiveObjectFlags` (2644-2651) into `GenerateClientFlags`
    /// (`Scene.Permissions.cs` 204) and every `ObjectUpdate` and
    /// `ObjectUpdateCompressed` (`LLClientView.cs` 7571-7589, 8133-8151).
    /// Ferroan has no `m_localFlags`; `prim_update.rs`'s `from_store` derives
    /// the bit from the field at block build, which is what puts it on the
    /// wire for a part an archive or database load restored with the field
    /// set and the word clear — the state both loaders leave, the pin's
    /// `Flags` setter and Ferroan's own strips keeping the bit out of the
    /// word (`objects.rs` 1126, 2027, 2808; `xml_read.rs` `FLAG_STRIP`). The
    /// pin gates the bit on the part's own fold having run — `m_localFlags`
    /// is runtime-only, no load path re-derives it, and the fold's triggers
    /// are the part's script events and the drop call itself — while the
    /// derivation here is ungated because Ferroan tracks no script events to
    /// fold on; `docs/decisions/D-Q448-the-drop-bit-rides-without-the-fold-gate.md`
    /// records the gate and the window it opens.
    ///
    /// The pin's group schedule returns before any step while no client is
    /// connected (`SceneObjectGroup.cs` 4051-4052); `StoredScene` keeps no
    /// client state and the frame's offer reaches nobody without a viewer, so
    /// the step is unconditional here and its residue — a runtime block CRC
    /// with no offer behind it — is neither sent nor persisted: the persisted
    /// seed `part.pseudo_crc` takes no mutator's steps, as it takes none from
    /// any of them. `docs/decisions/D-Q448-the-drop-step-ignores-the-clients-gate.md`
    /// records the deviation, the residue and why the step is not gated.
    ///
    /// The shape is [`Self::set_object_perm_mask`]'s — hidden check, the
    /// group's views, `with_edits` clones, the addressed part mutated, revised
    /// blocks, the runtime write, the stamp — with the root as the addressed
    /// part, since the pin's body addresses `RootPart` and not `m_host`, and
    /// with every part of the group revised where that shape revises only the
    /// changed ones, because the group schedule steps every part's CRC and not
    /// only the addressed part's. `None` is the gone, hidden or partless local
    /// id, which the pin's null guards (5694) answer.
    pub(crate) fn set_allowed_drop(&self, local_id: u32, allow: bool) -> Option<()> {
        if local_id == 0 || self.hidden(local_id) {
            return None;
        }
        let root = self.root_local(local_id)?;
        let ids = self.group_local_ids(root)?;
        let views = ids
            .iter()
            .map(|id| self.view(*id))
            .collect::<Option<Vec<_>>>()?;
        let mut parts: Vec<ObjectPart> = views
            .iter()
            .map(|view| (*self.with_edits(Arc::clone(&view.part))).clone())
            .collect();
        // The pin's aggregation runs on the root, so the root is the part that
        // carries the field. The stored word takes no bit: the pin's `Flags`
        // setter strips it (`SceneObjectPart.cs` 1612) and the wire word
        // derives it from the field at build time (`from_store`, Q448).
        let root_part = parts.first_mut()?;
        root_part.allowed_drop = allow;
        let root_local = ids[0];
        let (root_only, children) = parts.split_first()?;
        let linkset = LinksetUpdateFlags::from_parts(root_only, children);
        let attachment = self.attachment(root_local);
        // `ScheduleGroupForFullUpdate` runs `ScheduleFullUpdate` on the root
        // and on every child (`SceneObjectGroup.cs` 4047-4063), and each steps
        // that part's `PseudoCRC` once (`SceneObjectPart.cs` 3404), so every
        // part is revised with one step even where its content does not move.
        for (view, part) in views.iter().zip(parts.iter()) {
            let revised = match view.update.as_ref() {
                Ok(block) => block.revise_steps(part, &linkset, root_local, 1, attachment),
                Err(err) => Err(copy_update_error(err)),
            };
            let revised = Arc::new(revised);
            let mut runtime = self.runtime();
            if let Some(prim) = runtime.parts.get_mut(&part.local_id) {
                prim.part = part.clone();
                prim.update = revised;
            } else if self.by_local_id.contains_key(&part.local_id) {
                runtime.posed.insert(
                    part.local_id,
                    PosedPart {
                        part: Arc::new(part.clone()),
                        update: revised,
                    },
                );
            }
        }
        let window = self.persist_sample();
        self.stamp_changed(&mut self.runtime(), root_local, window);
        Some(())
    }

    /// One linkset's `ObjectOwner` commit (Q757): the pin's `Scene.ObjectOwner`
    /// (`Scene.Inventory.cs` 3581–3653) resolves a listed id to its group, runs
    /// one of the two branches over that group and then schedules a full update
    /// for every part of it. This is the branch's body over the store, for the
    /// one group the frame admitted; the frame runs it once per distinct group
    /// the packet's list names, and the second properties walk is the frame's
    /// alone.
    ///
    /// The shape is [`Self::set_allowed_drop`]'s — hidden check, the group's
    /// views, `with_edits` clones, the plan applied, revised blocks, the
    /// runtime write, the stamp — with the pin's per-part writes replaced by
    /// [`OwnerPlan::apply`] and the step count taken from
    /// [`OwnerPlan::steps`] rather than fixed at one, because the god branch's
    /// `SetGroup` steps every part's `PseudoCRC` itself (`SceneObjectPart.cs`
    /// 4224) before the schedule does. `None` is the gone, hidden or partless
    /// local id, which the pin's `GetSceneObjectPart` null guards (3595–3596,
    /// 3649–3650) answer with a `continue`.
    pub(crate) fn object_owner(&self, local_id: u32, plan: &OwnerPlan) -> Option<()> {
        if local_id == 0 || self.hidden(local_id) {
            return None;
        }
        let root = self.root_local(local_id)?;
        let ids = self.group_local_ids(root)?;
        let views = ids
            .iter()
            .map(|id| self.view(*id))
            .collect::<Option<Vec<_>>>()?;
        let mut parts: Vec<ObjectPart> = views
            .iter()
            .map(|view| (*self.with_edits(Arc::clone(&view.part))).clone())
            .collect();
        // The pin's two branches write every part of `sog.Parts` (3609, 3637),
        // the root included, and `Parts` is the insertion order with the root
        // first (2900), which the store's link order already is.
        plan.apply(&mut parts);
        // Bounded the way the two other callers in this file that take a root
        // from `group_local_ids` bound it — `set_item_grant` and
        // `clear_script_perms`, both `?.first()?`. That method's `Some` carries
        // no length with it, and the `split_first` on the line below already
        // answers `None` for the same shape, so the index was the one
        // unguarded read on the path a packet's id list reaches. Taking the
        // root from the list `parts` came from also keeps this mark and the
        // part `from_parts` treats as the root in agreement.
        let &root_local = ids.first()?;
        let (root_only, children) = parts.split_first()?;
        let linkset = LinksetUpdateFlags::from_parts(root_only, children);
        let attachment = self.attachment(root_local);
        // `ScheduleGroupForFullUpdate` runs `ScheduleFullUpdate` on the root
        // and on every other part (`SceneObjectGroup.cs` 4047–4063), and each
        // of those increments that part's `PseudoCRC` once
        // (`SceneObjectPart.cs` 3404), so every part is revised with the
        // branch's own steps even where its content does not move.
        let steps = plan.steps();
        for (view, part) in views.iter().zip(parts.iter()) {
            let revised = match view.update.as_ref() {
                Ok(block) => block.revise_steps(part, &linkset, root_local, steps, attachment),
                Err(err) => Err(copy_update_error(err)),
            };
            let revised = Arc::new(revised);
            let mut runtime = self.runtime();
            if let Some(prim) = runtime.parts.get_mut(&part.local_id) {
                prim.part = part.clone();
                prim.update = revised;
            } else if self.by_local_id.contains_key(&part.local_id) {
                runtime.posed.insert(
                    part.local_id,
                    PosedPart {
                        part: Arc::new(part.clone()),
                        update: revised,
                    },
                );
            }
        }
        // The owner and the group are persisted columns, so the stamp is what
        // carries a deed across a restart.
        let window = self.persist_sample();
        self.stamp_changed(&mut self.runtime(), root_local, window);
        Some(())
    }

    /// `llSetInventoryPermMask`'s write (Q448): one task-inventory item's
    /// permission word, found by name under the pin's
    /// `m_host.Inventory.GetInventoryItem(itemName)` (`LSLSystemAPI.cs` 5530
    /// at Pin10), written through `LSLPermToPermissionMask` (5560-5571) and
    /// `FixedCopyTransfer` (5573-5574). `field` is the `mask` argument and
    /// picks the item's category — 0 base, 1 owner (the pin's
    /// `CurrentPermissions`), 2 group, 3 everyone, 4 next — and a value
    /// outside 0..=4 is the pin's `default: return` (5550-5551), which writes
    /// nothing and invalidates nothing, so this answers `None` for it before
    /// touching a part.
    ///
    /// The shape is [`Self::set_object_perm_mask`]'s, with the addressed part
    /// the one the call names (the pin writes `m_host.Inventory`, the calling
    /// part's own) and the item the first row whose name matches, the walk
    /// [`Self::script_part`] and Q447's by-name reads run unsorted. The CRC
    /// takes no steps and the frame offers nothing, and **that offer is a
    /// recorded divergence and not a match**. Where `llSetObjectPermMask` ends
    /// at `InvalidateDeepEffectivePerms()` alone (11650), this body ends at
    /// `InvalidateDeepEffectivePerms()` **and** `AggregatePerms()` (5554-5555),
    /// and `AggregatePerms` (`SceneObjectGroup.Inventory.cs` 346) recomputes
    /// each part's `AggregatedInner*Perms` from the inventory
    /// (`AggregatedInnerPermsForGroup`, `SceneObjectPart.cs` 2683-2701, folding
    /// `Inventory.AggregateInnerPerms`) and ends at
    /// `if (needUpdate) RootPart.ScheduleFullUpdate()` (442-443). The fold
    /// reads `CurrentPermissions`, `GroupPermissions` and `EveryonePermissions`
    /// of every non-landmark item (1773-1783), so a write to slot 1, 2 or 3
    /// moves a word the aggregates are folded from and the pin schedules the
    /// root's full update, while slots 0 and 4 write words the fold reads
    /// nothing of and the pin leaves unscheduled. Ferroan caches no effective
    /// permissions to compare against — `client_flags::LinksetPermissions::from_parts`
    /// folds the linkset's on read, off the very item rows this writes, so the
    /// next read already answers the new fold — and so cannot see that the
    /// aggregate moved; it offers neither the schedule the pin makes nor the
    /// withholding it makes when the aggregate does not move.
    /// `docs/decisions/D-Q448-inventory-perm-mask-schedule.md` is that record and
    /// carries the two ways to close it, and `docs/found/Q448.md` carries the
    /// measurement beside it. `Some(false)` is the name the part holds nothing
    /// under (5531), `Some(true)` the write.
    pub(crate) fn set_item_perm_mask(
        &self,
        local_id: u32,
        name: &str,
        field: u8,
        value: u32,
    ) -> Option<bool> {
        if local_id == 0 || self.hidden(local_id) || field > PERM_MASK_ITEM_NEXT {
            return None;
        }
        let ids = self.group_local_ids(local_id)?;
        let views = ids
            .iter()
            .map(|id| self.view(*id))
            .collect::<Option<Vec<_>>>()?;
        let mut parts: Vec<ObjectPart> = views
            .iter()
            .map(|view| (*self.with_edits(Arc::clone(&view.part))).clone())
            .collect();
        let before = parts.clone();
        let addressed = parts.iter_mut().find(|part| part.local_id == local_id)?;
        let Some(item) = addressed.items.iter_mut().find(|item| item.name == name) else {
            return Some(false);
        };
        let old = match field {
            0 => item.base_permissions,
            1 => item.current_permissions,
            2 => item.group_permissions,
            3 => item.everyone_permissions,
            _ => item.next_permissions,
        };
        // BASE, OWNER and NEXT run the value through `FixedCopyTransfer`; the
        // other two take it as it comes (5533-5552).
        let fixed = if matches!(field, 0 | 1 | 4) {
            crate::inventory_edits::fixed_copy_transfer(value as i32) as u32
        } else {
            value
        };
        let written = crate::inventory_edits::lsl_perm_to_permission_mask(fixed as i32, old);
        match field {
            0 => item.base_permissions = written,
            1 => item.current_permissions = written,
            2 => item.group_permissions = written,
            3 => item.everyone_permissions = written,
            _ => item.next_permissions = written,
        }
        let root = ids[0];
        let (root_part, children) = parts.split_first()?;
        let linkset = LinksetUpdateFlags::from_parts(root_part, children);
        let attachment = self.attachment(root);
        for (view, (part, previous)) in views.iter().zip(parts.iter().zip(before.iter())) {
            if part == previous {
                continue;
            }
            let revised = match view.update.as_ref() {
                Ok(block) => block.revise_steps(part, &linkset, root, 0, attachment),
                Err(err) => Err(copy_update_error(err)),
            };
            let revised = Arc::new(revised);
            let mut runtime = self.runtime();
            if let Some(prim) = runtime.parts.get_mut(&part.local_id) {
                prim.part = part.clone();
                prim.update = revised;
            } else if self.by_local_id.contains_key(&part.local_id) {
                runtime.posed.insert(
                    part.local_id,
                    PosedPart {
                        part: Arc::new(part.clone()),
                        update: revised,
                    },
                );
            }
        }
        let window = self.persist_sample();
        self.stamp_changed(&mut self.runtime(), root, window);
        Some(true)
    }

    /// `PermsChange`'s write of the release's grant end (`LSLSystemAPI.cs`
    /// 3201-3221 at Pin10, Q475): the calling script's own task item's
    /// `PermsGranter` and `PermsMask`, the two words the pin's `WhileOurs`
    /// block writes when the grant changed. The pin ends the write with
    /// `ForceInventoryPersistence` and `HasGroupChanged = true` and schedules
    /// no update; Ferroan's counterpart is the persistence stamp, as
    /// [`Self::set_object_perm_mask`]'s is (D222's reading,
    /// docs/found/Q496.md), and the group flag has no aggregate here to
    /// flip. The item's two words are not part of the part's update block,
    /// so the block is not revised and the viewers are offered nothing, as
    /// the pin offers nothing. `None` is the gone, hidden or itemless part —
    /// the pin's null item writes nothing either.
    pub(crate) fn set_item_grant(
        &self,
        local_id: u32,
        item_id: Uuid,
        granter: Uuid,
        mask: i32,
    ) -> Option<()> {
        if local_id == 0 || self.hidden(local_id) {
            return None;
        }
        let &root = self.group_local_ids(local_id)?.first()?;
        let view = self.view(local_id)?;
        let mut owned = (*self.with_edits(Arc::clone(&view.part))).clone();
        let item = owned
            .items
            .iter_mut()
            .find(|item| item.item_id == item_id)?;
        item.perms_granter = granter;
        item.perms_mask = mask;
        // The runtime guard drops before `stamp_changed` re-locks: the mutex
        // is not reentrant, and a second `self.runtime()` under the first
        // guard deadlocks the frame thread (`Self::set_object_perm_mask`
        // scopes its guard the same way, inside its loop).
        {
            let mut runtime = self.runtime();
            if let Some(prim) = runtime.parts.get_mut(&local_id) {
                prim.part = owned;
            } else if self.by_local_id.contains_key(&local_id) {
                runtime.posed.insert(
                    local_id,
                    PosedPart {
                        part: Arc::new(owned),
                        update: Arc::clone(&view.update),
                    },
                );
            }
        }
        let window = self.persist_sample();
        self.stamp_changed(&mut self.runtime(), root, window);
        Some(())
    }

    // ── The script field writes (Q506) ────────────────────────────────────
    //
    // The eight P4.G12.9 functions write part fields the pin's
    // `LSLSystemAPI` reaches through `SceneObjectPart`'s setters and the
    // `Prim*` helpers: the floating text and its color, the two context-menu
    // labels, the click action, the particle blob and the sit flags. The
    // writes follow [`Self::apply_appearance`]'s shape — hidden check, view,
    // `with_edits` clone, mutate, revise, runtime write, stamp — with the
    // pin's own `ScheduleFullUpdate` counts as the CRC steps and the pin's
    // `SendPropertiesToAllClients` as the properties the frame pushes. The
    // link-number selection is [`Self::link_parts`], `GetLinkParts`'s port.

    /// The link-number constants (`SlConst.cs` 134-138).
    const LINK_SET: i32 = -1;
    const LINK_ALL_OTHERS: i32 = -2;
    const LINK_ALL_CHILDREN: i32 = -3;
    const LINK_THIS: i32 = -4;
    const LINK_ROOT: i32 = 1;

    /// The sit-flag bits (`SlConst.cs` 378-382). `SIT_FLAG_SIT_TARGET` is
    /// derived, never stored; the two stored bits are the mask
    /// `SitFlagsStored` keeps.
    const SIT_FLAG_SIT_TARGET: i32 = 1;
    const SIT_FLAG_ALLOW_UNSIT: i32 = 2;
    const SIT_FLAG_SCRIPTED_ONLY: i32 = 4;
    const SIT_FLAG_NO_COLLIDE: i32 = 16;
    const SIT_FLAG_NO_DAMAGE: i32 = 32;

    /// `llSetPhysicsMaterial`'s mask bits (`SlConst.cs` 61-64): each names one
    /// of the four fields the call may write, and a bit it does not name keeps
    /// the part's current value.
    const MATERIAL_DENSITY: i32 = 1;
    const MATERIAL_FRICTION: i32 = 2;
    const MATERIAL_RESTITUTION: i32 = 4;
    const MATERIAL_GRAVITY: i32 = 8;

    /// One script field write on one part. Each arm answers the schedule
    /// counts, the properties to push and whether the write marks the group
    /// changed, and the mark follows the pin's own path for that edit: there
    /// is no one rule over the arms, so the flag is answered per arm and not
    /// assumed from the write reaching a part.
    ///
    /// The Q506 field writes all mark it, each through the pin's own
    /// `HasGroupChanged = true` — the floating text through `PrimSetText`
    /// (`LSLSystemAPI.cs` 7572), which marks whether or not `SetText`'s own
    /// conditional mark fired (`SceneObjectPart.cs` 4323 and 4332, each behind
    /// the colour-or-bytes compare at 4321/4330), the touch label and the
    /// click action through `llSetTouchText` (4150) and `PrimSetClickAction`
    /// (4180), the particle blob through `PrimParticleSystem`'s two branches
    /// (9966 and 10091), the sit label through `llSetSitText` (4136), and the
    /// sit flags through `PartSetSitFlags`'s (17048-17053) `AllowUnsit` and
    /// `ScriptedSitOnly` setters (`SceneObjectPart.cs` 1443 and 1465 —
    /// `SitFlagsStored`, 1454, is a plain property and marks nothing).
    ///
    /// The Q469 status writes mark it only where the pin's own setter or flag
    /// call does: `PassCollisions` on a real change (`737-750`, the mark at
    /// 746-747) and each material setter per changed field (`1978-2068`, the
    /// marks at 1990, 2013, 2036 and 2059). `AddFlag` and `RemFlag`
    /// (`2158-2168` and `3207-3210`), the plain `BlockGrab` property (`226`),
    /// the edge and sandbox fields (`SetDieAtEdge` `3781-3789`,
    /// `SetReturnAtEdge` `2612-2618`, `SetStatusSandbox` `2620-2626`), the
    /// axis-lock byte (`SceneObjectGroup.SetAxisRotation` `6212-6247`, over
    /// the plain `RotationAxisLocks` field at `307`, and its
    /// `SetPhysicsAxisRotation` at `4246-4249`, which reaches the physics
    /// actor and no group) and the filter's two fields (`SetCollisionFilter`
    /// `2787-2815`) mark nothing.
    ///
    /// The sound write is the one arm whose mark is not the pin's: `LoopSound`
    /// (`SoundModule.cs` `338-345`) writes four plain fields, schedules and
    /// sends, and sets no `HasGroupChanged`, so that arm keeps the stamp every
    /// edit carried before this flag existed.
    ///
    /// The schedule counts are the pin's: the floating text only when its
    /// color or bytes changed (`SceneObjectPart.cs` 4321/4330), the touch
    /// label and the click action and the particle blob always
    /// (`LSLSystemAPI.cs` 4151, 4181, 10093 — the particle schedule runs on
    /// both the empty and the rules branch), and the sit label and the sit
    /// flags never (`4128-4138` schedules nothing). The sit and touch labels
    /// also push the part's object properties, which carry both names
    /// (`object_properties.rs`).
    pub(crate) fn apply_script_field(
        &self,
        local_id: u32,
        edit: &ScriptFieldEdit,
    ) -> ScriptWriteEffect {
        let _recount = PhysicalRecount(&self.physical_parts);
        if self.hidden(local_id) {
            return ScriptWriteEffect::none();
        }
        let Some(view) = self.view(local_id) else {
            return ScriptWriteEffect::none();
        };
        let mut part = (*self.with_edits(Arc::clone(&view.part))).clone();
        // Each arm answers the schedule counts and the properties to push, and
        // whether the write marks the group changed. The mark follows the pin's
        // own path for that edit and is not one rule over the arms, as the
        // method's doc cites per family: the Q506 field writes all mark it, and
        // the Q469 status writes do only where the pin's own setter or flag
        // call marks it - `PassCollisions` on a real change and the four
        // material setters per changed field - while `AddFlag`/`RemFlag`, the
        // plain properties, the edge and sandbox fields, the axis-lock byte and
        // the filter's two fields mark nothing. The sound write is the arm that
        // marks where the pin does not.
        // Resolved before the match because one arm's schedule turns on it: the
        // pin's `aggregateScriptEvents` branches on whether the addressed part
        // is its own group's root, and every other arm ignores the answer.
        let root = self.root_local(local_id).unwrap_or(local_id);
        let (steps, properties, stamp) = match edit {
            ScriptFieldEdit::Text { text, color } => {
                let stored = crate::object_properties::cut_stored_text(
                    "Text",
                    text.clone(),
                    crate::object_properties::TEXT_LIMIT,
                );
                let changed = part.text != stored || part.color != *color;
                part.text = stored;
                part.color = *color;
                (u32::from(changed), false, true)
            }
            ScriptFieldEdit::TouchText { text } => {
                part.touch_name = crate::object_properties::cut_stored_text(
                    "TouchName",
                    text.clone(),
                    crate::object_properties::TOUCH_LIMIT,
                );
                (1, true, true)
            }
            ScriptFieldEdit::SitText { text } => {
                part.sit_name = crate::object_properties::cut_stored_text(
                    "SitName",
                    text.clone(),
                    crate::object_properties::SIT_LIMIT,
                );
                (0, true, true)
            }
            // Q495's two: `SceneObjectPart.Name`'s setter (`SceneObjectPart.cs`
            // 699-718) and `Description`'s (1152-1158) both schedule nothing,
            // so neither write carries a CRC step and both push the part's
            // object properties, which is what `llSetObjectName` and
            // `llSetObjectDesc`'s `SendPropertiesToAllClients` run
            // (`LSLSystemAPI.cs` 1803, 1812). The name is stored as the cap
            // left it — the pin's large-name field is uncapped — and the
            // description through the same 127-byte cut its setter applies.
            // The mark is the third element of the answer, and the pin gives
            // it for both: each API body sets `ParentGroup.HasGroupChanged`
            // (`LSLSystemAPI.cs` 1802, 1811) before it pushes the properties,
            // so both arms stamp the root the way the other property-pushing
            // writes above do.
            ScriptFieldEdit::Name { name } => {
                part.name = name.clone();
                (0, true, true)
            }
            ScriptFieldEdit::Description { desc } => {
                part.description = crate::object_properties::cut_stored_text(
                    "Description",
                    desc.clone(),
                    crate::object_properties::DESCRIPTION_LIMIT,
                );
                (0, true, true)
            }
            ScriptFieldEdit::ClickAction { action } => {
                part.click_action = *action;
                (1, false, true)
            }
            ScriptFieldEdit::Particles { blob } => {
                part.particles = blob.clone();
                (1, false, true)
            }
            ScriptFieldEdit::SitFlags { flags } => {
                part.allow_unsit = flags & Self::SIT_FLAG_ALLOW_UNSIT != 0;
                part.scripted_sit_only = flags & Self::SIT_FLAG_SCRIPTED_ONLY != 0;
                part.sit_flags_stored =
                    flags & (Self::SIT_FLAG_NO_COLLIDE | Self::SIT_FLAG_NO_DAMAGE);
                (0, false, true)
            }
            // Q504's two property setters, `AllowUnsit` and `ScriptedSitOnly`
            // (`SceneObjectPart.cs` 1435-1445 and 1457-1467): each stores its
            // bit and marks the group, and neither schedules nor pushes, so
            // both carry one stamp and nothing else. `SitTarget`, whose arm
            // Q479's two writes and Q504's `PRIM_SIT_TARGET` share, is
            // `SetSitTarget`'s three assignments (211-216), which mark nothing
            // themselves, under `PrimSetSitTarget`'s `HasGroupChanged = true;
            // ScheduleFullUpdate()` (`LSLSystemAPI.cs` 4066-4067) - the one CRC
            // step, the stamp, and no properties push, the pin running neither
            // there.
            ScriptFieldEdit::AllowUnsit { on } => {
                part.allow_unsit = *on;
                (0, false, true)
            }
            ScriptFieldEdit::ScriptedSitOnly { on } => {
                part.scripted_sit_only = *on;
                (0, false, true)
            }
            ScriptFieldEdit::SitTarget {
                active,
                offset,
                rotation,
            } => {
                part.sit_target_active = *active;
                part.sit_target_position = *offset;
                part.sit_target_rotation = *rotation;
                (1, false, true)
            }
            // Q504's collision sound, over the two setters at
            // `SceneObjectPart.cs` 1693-1728 and the one call after them:
            // `CollisionSound` derives `CollisionSoundType` from the key alone
            // and `CollisionSoundVolume` takes a negative volume as `0.0f`, each
            // marking the group on a real change and scheduling nothing, and
            // `PrimSetCollisionSound` then runs `aggregateScriptEvents()`
            // (`LSLSystemAPI.cs` 9903) whether or not either setter changed
            // anything. That branches on the addressed part
            // (`SceneObjectPart.cs` 5491-5501): a root reaches
            // `SceneObjectGroup.aggregateScriptEvents()`, the group copy TB458
            // records, which schedules nothing and of which Ferroan carries
            // neither half; a child reaches `UpdatePhysicsSubscribedEvents();
            // ScheduleFullUpdate();`, whose `++PseudoCRC` (3404) runs
            // unconditionally past the null-group guard at 3401-3402, so the
            // child's step does not follow the comparison. The event mask the
            // child's first call rebuilds has no counterpart here
            // (docs/found/Q504.md).
            ScriptFieldEdit::CollisionSound { sound, volume } => {
                let volume = if *volume >= 0.0 { *volume } else { 0.0 };
                let changed = part.collision_sound != *sound
                    || part.collision_sound_type
                        != crate::collision_sounds::collision_sound_type(*sound)
                    || part.collision_sound_volume != volume;
                part.collision_sound = *sound;
                part.collision_sound_type = crate::collision_sounds::collision_sound_type(*sound);
                part.collision_sound_volume = volume;
                (u32::from(root != local_id), false, changed)
            }
            ScriptFieldEdit::Sound {
                sound,
                gain,
                flags,
                radius,
            } => {
                part.sound = *sound;
                part.sound_gain = *gain;
                part.sound_flags = *flags;
                if let Some(radius) = radius {
                    part.sound_radius = *radius;
                }
                // `LoopSound` 344–345 and 366–367 calls
                // `ScheduleFullUpdate` and then `SendFullUpdateToAllClients`,
                // and each increments `PseudoCRC` on its own way past the null
                // group (`SceneObjectPart.cs` 3404 and 3581). A part this
                // method reached has a group — `view` and the hidden check
                // above already answered — so both increments land and the
                // count is two. `ScheduleFullUpdate`'s zero-client early return
                // at 3405–3406 sits after its increment, so the count does not
                // depend on who is logged in; its null-group guard at
                // 3401–3402 sits before one, and this method never reaches a
                // part whose group is gone.
                (2, false, true)
            }
            ScriptFieldEdit::CastShadows { on } => {
                // `AddFlag` and `RemFlag` (`SceneObjectPart.cs` 2158-2168 and
                // 3207-3210): the bit and nothing else.
                if *on {
                    part.flags |= crate::prim_flags::CAST_SHADOWS;
                } else {
                    part.flags &= !crate::prim_flags::CAST_SHADOWS;
                }
                (0, false, false)
            }
            ScriptFieldEdit::BlockGrab { on } => {
                part.block_grab = *on;
                (0, false, false)
            }
            ScriptFieldEdit::DieAtEdge { on } => {
                part.die_at_edge = *on;
                (0, false, false)
            }
            ScriptFieldEdit::ReturnAtEdge { on } => {
                part.return_at_edge = *on;
                (0, false, false)
            }
            ScriptFieldEdit::StatusSandbox { on } => {
                part.status_sandbox = *on;
                (0, false, false)
            }
            ScriptFieldEdit::AxisLocks { axes, locked } => {
                // `SetAxisRotation` (`SceneObjectGroup.cs` 6212-6247): the
                // bits the word named, set to lock and cleared to free, the
                // other bits standing. The pin's three `NOT_STATUS_ROTATE_*`
                // masks are the complements of 2, 4 and 8 in a byte.
                let mut locks = part.rotation_axis_locks;
                for (bit, clear) in [(2u8, 0xFDu8), (4u8, 0xFBu8), (8u8, 0xF7u8)] {
                    if axes & bit == 0 {
                        continue;
                    }
                    locks = if *locked { locks | bit } else { locks & clear };
                }
                part.rotation_axis_locks = locks;
                (0, false, false)
            }
            ScriptFieldEdit::CollisionFilter { access, name, id } => {
                let (filter_type, filter_name) = crate::collision_filter::pack(*access, name, id);
                part.collision_filter_type = filter_type;
                part.collision_filter_name = filter_name;
                (0, false, false)
            }
            ScriptFieldEdit::PassCollisions { on } => {
                // The setter (`SceneObjectPart.cs` 737-750) marks the group
                // changed on a real change and schedules nothing.
                let changed = part.pass_collisions != *on;
                part.pass_collisions = *on;
                (0, false, changed)
            }
            ScriptFieldEdit::PhysicsMaterial {
                mask,
                gravity,
                restitution,
                friction,
                density,
            } => {
                // `PrimSetPhysicsMaterial` (`LSLSystemAPI.cs` 2656-2669) hands
                // `UpdateExtraPhysics` (4902-4922) the mask's values and the
                // part's current ones for the bits it did not name, so the
                // shape holds and only the four compares run. Each setter
                // (`SceneObjectPart.cs` 1978-2068) ignores a value outside its
                // own range, and each field that changes marks the group and
                // calls `ScheduleFullUpdate` once.
                let before = (
                    part.density,
                    part.gravity_modifier,
                    part.friction,
                    part.restitution,
                );
                if mask & Self::MATERIAL_GRAVITY != 0 {
                    crate::prim_flags::set_gravity(&mut part, *gravity);
                }
                if mask & Self::MATERIAL_RESTITUTION != 0 {
                    crate::prim_flags::set_restitution(&mut part, *restitution);
                }
                if mask & Self::MATERIAL_FRICTION != 0 {
                    crate::prim_flags::set_friction(&mut part, *friction);
                }
                if mask & Self::MATERIAL_DENSITY != 0 {
                    crate::prim_flags::set_density(&mut part, *density);
                }
                let steps = u32::from(before.0 != part.density)
                    + u32::from(before.1 != part.gravity_modifier)
                    + u32::from(before.2 != part.friction)
                    + u32::from(before.3 != part.restitution);
                (steps, false, steps > 0)
            }
            // Q504's shape type: `PrimSetPhysicsShapeType` 7643-7654. The
            // pin's early return at 7650 — a type the part already carries —
            // runs before the mark and the push, so an admitted write that
            // changes nothing answers all three empties and one that changes
            // the byte marks the group and pushes the part's properties without
            // scheduling a full update.
            ScriptFieldEdit::PhysicsShapeType { shape } => {
                if part.physics_shape_type == *shape {
                    (0, false, false)
                } else {
                    part.physics_shape_type = *shape;
                    (0, true, true)
                }
            }
            // Q480d's three part-camera writes. Each is the pin's setter and
            // nothing else (`SceneObjectPart.cs` 5504-5517 at Pin10
            // 7dbaf74dd6): the field is assigned, no group is marked, no full
            // update is scheduled and no script changed event is raised, so
            // all three arms carry `(0, false, false)` — the shape the Q469
            // plain-property writes above carry. The value is stored as the LSL
            // vector arrived, with no clamp and no finiteness test, because the
            // setters run neither, so a NaN or an infinity lands in the part as
            // the pin's would: the recording's `non-finite` section carries one
            // NaN and both infinities, in the root's eye, the root's at and the
            // child's eye, and the replay compares all three. The
            // region-store columns are past these setters and `persist.rs`
            // 723-728 binds the six floats as plain parameters, so what a
            // backend makes of a non-finite value there is not settled here.
            ScriptFieldEdit::CameraEye { eye } => {
                part.camera_eye = *eye;
                (0, false, false)
            }
            ScriptFieldEdit::CameraAt { at } => {
                part.camera_at = *at;
                (0, false, false)
            }
            ScriptFieldEdit::ForceMouselook { on } => {
                part.force_mouselook = *on;
                (0, false, false)
            }
            // Q465's two motion writes. The pin's setters
            // (`SceneObjectPart.cs` 1062-1072 and 1108-1120) assign the cache
            // and reach the actor, and mark the group nothing and schedule
            // nothing, so both arms carry the same three empties as Q480d's
            // plain part writes above. The finiteness replacement the setters
            // run (`Util.IsNanOrInfinity`) is the caller's, which normalises
            // once before it reaches either half, so a non-finite value never
            // arrives here.
            ScriptFieldEdit::Velocity { velocity } => {
                part.velocity = *velocity;
                (0, false, false)
            }
            ScriptFieldEdit::AngularVelocity { angular } => {
                part.angular_velocity = *angular;
                (0, false, false)
            }
            // Q542's two sit writes. Neither field is in the update block, so
            // both arms carry no CRC step and push no properties, and both mark
            // the group where the pin's own body does — the comparison before
            // the assignment for the range (`LSLSystemAPI.cs` 12847) and the
            // assignment before the comparison for the offset (12866-12867),
            // which is the order the pin runs them in and the only difference
            // between the two arms.
            ScriptFieldEdit::SitActiveRange { range } => {
                // `if (m_host.SitActiveRange != v) { ...; HasGroupChanged = true; }`
                // (12847): a plain `float` comparison, so a NaN range differs
                // from every value including itself and marks, as it does on the
                // pin. The 128 cap is the API body's and ran before this.
                let changed = part.sit_active_range != *range;
                part.sit_active_range = *range;
                (0, false, changed)
            }
            ScriptFieldEdit::StandOffset { offset } => {
                // `Vector3 old = m_host.StandOffset; m_host.StandOffset = v; if
                // (!old.ApproxEquals(v) && ...) HasGroupChanged = true;`
                // (12865-12867): the write is unconditional and only the mark
                // reads the comparison, so the before-image is taken here and
                // the components compared exactly. `ApproxEquals`' tolerance
                // lives in a binary reference assembly with no source at Pin10
                // and no LSL-readable figure exposes the mark it gates, so the
                // two readings cannot be told apart by a recording;
                // docs/found/Q542.md records the gap and the exact comparison
                // Ferroan runs in its place.
                let changed = part.stand_offset != *offset;
                part.stand_offset = *offset;
                (0, false, changed)
            }
        };
        let linkset = self.linkset_for_edit(local_id, &part);
        let revised = match view.update.as_ref() {
            Ok(block) => block.revise_steps(&part, &linkset, root, steps, self.attachment(root)),
            Err(err) => Err(copy_update_error(err)),
        };
        let revised = Arc::new(revised);
        let window = self.persist_sample();
        let mut runtime = self.runtime();
        if let Some(prim) = runtime.parts.get_mut(&local_id) {
            prim.part = part;
            prim.update = revised;
        } else if self.by_local_id.contains_key(&local_id) {
            runtime.posed.insert(
                local_id,
                PosedPart {
                    part: Arc::new(part.clone()),
                    update: revised,
                },
            );
        } else {
            return ScriptWriteEffect::none();
        }
        // A `Sound` edit rewrites the fields it carries, so the part it
        // commits becomes the single store for them: the direct-write overlay
        // entries those fields held were consumed by the fold above and drop
        // here, the way a link commit bakes them into the live part and drops
        // the entries (Q71, Q710). Left standing, a stale entry shadows the
        // committed word on every later read — a `PlayAttachedSound` 130
        // write-back would answer 0 after a `LoopSound` or `StopSound`
        // replaced it. The queue flag rides no `Sound` edit and its entry
        // stands. (Q613)
        if let ScriptFieldEdit::Sound { radius, .. } = edit {
            runtime.sound_flags.remove(&local_id);
            if radius.is_some() {
                runtime.sound_radius.remove(&local_id);
            }
        }
        if stamp {
            self.stamp_changed(&mut runtime, root, window);
        }
        ScriptWriteEffect {
            crc_delta: vec![(local_id, steps)],
            properties: if properties {
                vec![local_id]
            } else {
                Vec::new()
            },
        }
    }

    /// `GetLinkParts` (LSLSystemAPI.cs 7050-7079): the parts a link number
    /// selects, or empty when the host resolves no group. The pin keeps two
    /// orders apart and so does this: the set-shaped cases walk
    /// `group.Parts.OrderBy(p => p.LinkNum)` (LSLSystemAPI.cs 7057-7064) and
    /// sort, while `GetLinkNumPart` reads `m_parts.GetArray()` and stays in
    /// storage order. `LINK_SET` is every prim including the script's own;
    /// `LINK_ALL_OTHERS` every prim but it; `LINK_ALL_CHILDREN` every prim but
    /// the root; `LINK_THIS` the script's own prim; `0` and `LINK_ROOT` the
    /// root. The group's own order is link order root-first (Q71), and the
    /// stable sort by the resolved link number keeps that answer even where a
    /// stored order and the link numbers disagree. A positive number takes the
    /// default branch's `1 < n <= PrimCount` guard (LSLSystemAPI.cs
    /// 7072-7077) and then — inside that guard only — `GetLinkNumPart`'s
    /// position-then-scan lookup (SceneObjectGroup.cs 4192-4215) in storage
    /// order: a number past the part count selects nothing even where a stored
    /// part carries that LinkNum, as the pin's script path never calls the
    /// scan outside the guard, and two stored parts sharing a link number
    /// resolve to the one the storage order puts at the index or at the scan's
    /// hit, not to the one the sorted order puts there. An unknown negative
    /// number selects nothing, as the pin's default branch does.
    pub(crate) fn link_parts(&self, host: u32, link_number: i32) -> Vec<u32> {
        // Storage order: the admitted rows for a stored group, `link_order`
        // for a runtime one. This is the order `m_parts.GetArray()` gives the
        // pin (MapAndArray.cs 168-179 copies `m_dict.Values`), and the order
        // `GetLinkNumPart`'s position check and its scan both read
        // (SceneObjectGroup.cs 4201-4213).
        let Some(stored) = self.group_local_ids(host) else {
            return Vec::new();
        };
        let mut ordered: Vec<(i32, u32)> = stored
            .iter()
            .map(|&id| (self.part_link_num(id).unwrap_or(0), id))
            .collect();
        ordered.sort_by_key(|(link_num, _)| *link_num);
        let ids: Vec<u32> = ordered.into_iter().map(|(_, id)| id).collect();
        let Some(&first) = ids.first() else {
            return Vec::new();
        };
        let root = self.root_local(host).unwrap_or(first);
        match link_number {
            Self::LINK_SET => ids,
            Self::LINK_ALL_OTHERS => ids.into_iter().filter(|&id| id != host).collect(),
            Self::LINK_ALL_CHILDREN => ids.into_iter().filter(|&id| id != root).collect(),
            Self::LINK_THIS => vec![host],
            0 | Self::LINK_ROOT => vec![root],
            n if n > Self::LINK_ROOT => {
                let Some(n) = usize::try_from(n).ok() else {
                    return Vec::new();
                };
                // The guard is the pin's own: GetLinkParts' default branch
                // resolves a positive number only inside
                // `1 < n <= PrimCount` (LSLSystemAPI.cs 7072-7077,
                // PrimCount = m_parts.Count, SceneObjectGroup.cs 620-624),
                // and the comment at 7047 says a number past the last prim
                // selects nothing. GetLinkNumPart's scan (4192-4215) would
                // not bounds-check, but the script path never calls it
                // outside the guard — and a stored child can carry a LinkNum
                // past the part count: the OAR read keeps it (finish_parts'
                // original branch) and the MySQL loader keeps it (objects.rs'
                // group build), where the pin's script path still selects
                // nothing for it.
                // Both of `GetLinkNumPart`'s reads are in storage order: the
                // position check `parts[linknum - 1]` (SceneObjectGroup.cs
                // 4201-4207) and the scan under it (4209-4213). Sorting before
                // either answers a different part wherever two stored parts
                // share a link number — for `[2, 2, 1]` in storage order the
                // pin's `parts[1]` is the second 2 while the sorted vector
                // puts the first at index 1, and for `[2, 3, 2]` the pin's
                // scan reaches the first 2 while the sorted vector's index 1
                // holds the later one — so `llSetLinkColor` and
                // `llSetLinkAlpha` would paint the other part. The two vectors
                // hold the same count, so the guard above reads the same
                // either way.
                if n > stored.len() {
                    return Vec::new();
                }
                let at = stored[n - 1];
                if self.part_link_num(at) == Some(n as i32) {
                    return vec![at];
                }
                stored
                    .into_iter()
                    .find(|&id| self.part_link_num(id) == Some(n as i32))
                    .into_iter()
                    .collect()
            }
            _ => Vec::new(),
        }
    }

    /// A part's `LinkNum` (SceneObjectPart.cs 1204): the runtime part's own,
    /// else the stored group's row for it — the position the prepared part
    /// carries. Admission builds the local-id index, the position and the
    /// snapshot together from the same row and the group's array stays
    /// immutable, so the position is the row's own and the lookup is the
    /// media count's, not a scan: `link_parts` asks about every member of
    /// every group, and the stored-only state is the steady one — the
    /// runtime starts empty at region startup and only the rez and link
    /// commits fill it. The link number never changes at runtime, so the
    /// stored row answers for a part the runtime does not hold; a part
    /// nowhere answers `None`, which [`Self::link_parts`] sorts as the
    /// lowest — the position a group Ferroan builds never reaches.
    pub(crate) fn part_link_num(&self, local_id: u32) -> Option<i32> {
        {
            let runtime = self.runtime();
            if let Some(prim) = runtime.parts.get(&local_id) {
                return Some(prim.part.link_num);
            }
        }
        let &index = self.by_local_id.get(&local_id)?;
        let entry = self.parts.get(index)?;
        let group = self.groups.get(entry.group)?;
        group.parts.get(entry.part).map(|part| part.link_num)
    }

    /// `PartSitFlags` (LSLSystemAPI.cs 17034-17041): the stored NO_COLLIDE
    /// and NO_DAMAGE bits, then the derived sit-target, allow-unsit and
    /// scripted-only bits. `None` for a gone or hidden part — the read
    /// answers the missing part as the pin's null host answers 0.
    pub(crate) fn part_sit_flags(&self, local_id: u32) -> Option<i32> {
        self.script_part(local_id)
            .map(|part| Self::sit_flags_of(&part))
    }

    fn sit_flags_of(part: &ObjectPart) -> i32 {
        let mut flags =
            part.sit_flags_stored & (Self::SIT_FLAG_NO_COLLIDE | Self::SIT_FLAG_NO_DAMAGE);
        if part.sit_target_active {
            flags |= Self::SIT_FLAG_SIT_TARGET;
        }
        if part.allow_unsit {
            flags |= Self::SIT_FLAG_ALLOW_UNSIT;
        }
        if part.scripted_sit_only {
            flags |= Self::SIT_FLAG_SCRIPTED_ONLY;
        }
        flags
    }

    /// A part's `UUID`. The `SRC_TARGET_KEY` fallback names the part the
    /// rules apply to (`LSLSystemAPI.cs` 10055-10060), so the link particle
    /// write resolves it per part; a gone or hidden part answers `None`.
    /// `Scene.RequestTaskInventory` stamps it as the task id
    /// (`SceneObjectPartInventory.cs` 1678), and the contents cache and the
    /// download engine's byte charge are keyed by it.
    ///
    /// It answers through [`Self::with_task_inventory_source`] rather than
    /// through [`Self::script_part`], which is the same resolution order but
    /// hands back `(*part).clone()` — a deep copy of the whole part, every
    /// inventory name and description in it, made to read one word of it. A
    /// caller that needs the UUID before it can ask for the part's inventory
    /// reads it here and then reads the source, so the two cannot part company:
    /// one resolution order, one existence test, and no copy on either.
    pub(crate) fn part_uuid(&self, local_id: u32) -> Option<Uuid> {
        self.with_task_inventory_source(local_id, |uuid, _, _| uuid)
    }

    /// A part's `LastOwnerID` (SceneObjectPart.cs 1547-1555), which
    /// `iwGetLastOwner` (`LSLSystemAPI.cs` 5125 at Pin10) answers whole: the
    /// field a transfer writes, seeded from the owner when the part is built
    /// (486) and kept apart from `OwnerID`, the creator's and every task
    /// item's own last owner. A part the store does not hold answers `None`,
    /// and the read answers that with the zero key — the pin has no null-host
    /// arm and `m_host.` would throw there, the divergence `docs/found/Q557.md`
    /// records.
    pub(crate) fn part_last_owner(&self, local_id: u32) -> Option<Uuid> {
        Some(self.script_part(local_id)?.last_owner_id)
    }

    #[cfg(test)]
    pub(crate) fn part_state(&self, local_id: u32) -> Option<PartState> {
        let part = self.script_part(local_id)?;
        // The live wire CRC off the view's update block: the admitted entry
        // carries the restored baseline before any write, the runtime entry
        // the revised one after.
        let crc = self
            .view(local_id)
            .and_then(|view| match view.update.as_ref() {
                Ok(update) => Some(update.crc()),
                Err(_) => None,
            });
        Some(PartState {
            text: part.text.clone().into_bytes(),
            color: part.color,
            touch_name: part.touch_name.clone().into_bytes(),
            sit_name: part.sit_name.clone().into_bytes(),
            click_action: part.click_action,
            particles: part.particles.clone(),
            texture_animation: part.texture_animation.clone(),
            allow_unsit: part.allow_unsit,
            scripted_sit_only: part.scripted_sit_only,
            sit_flags_stored: part.sit_flags_stored,
            sit_target_active: part.sit_target_active,
            sit_flags: Self::sit_flags_of(&part),
            crc,
        })
    }

    /// P3.61 (Q181): the `PhysicsTooComplex` guard (`SceneObjectGroup.cs`
    /// 3462–3465) for one complexity refusal: a deleted group (`hidden`) or
    /// a group that is already non-physical (`!UsesPhysics`, 510–514) carries
    /// nothing out, and the frame alerts nobody for it. `Some` is the owner
    /// the alert goes to; `None` is the guard and an id that names no group.
    pub(crate) fn refusal_target(&self, root: u32) -> Option<Uuid> {
        if root == 0 || self.hidden(root) {
            return None;
        }
        self.group_local_ids(root)?;
        let view = self.view(root)?;
        (view.part.flags & PHYSICS != 0).then_some(view.part.owner_id)
    }

    /// P3.61 (Q181): the engine-driven non-physical result —
    /// `CarryOutPhysicsRefusal`'s `ScriptSetPhysicsStatus(false)`
    /// (`SceneObjectGroup.cs` 3528–3534, 3536–3544), which is
    /// `UpdateFlags(false, IsTemporary, IsPhantom, IsVolumeDetect)`: the
    /// PHYSICS bit clears through the same stored path a viewer's flag edit
    /// takes, so the changed parts advance their wire CRC and the frame
    /// offers their full updates, and the root is marked physics dirty so
    /// the frame's sync gives every part its static body. The temporary and
    /// phantom bits ride along as the group holds them (498–502, 523–527),
    /// as C# passes `IsTemporary` and `IsPhantom` unchanged.
    ///
    /// The guard is [`Self::refusal_target`]: a group it refuses is left
    /// alone, so a second refusal for the same object raises nothing.
    pub(crate) fn clear_physics_refusal(&self, root: u32) -> Option<crate::prim_flags::FlagEffect> {
        let _recount = PhysicalRecount(&self.physical_parts);
        self.refusal_target(root)?;
        let view = self.view(root)?;
        let edit = crate::prim_flags::PrimFlagEdit::Flags {
            local_id: root,
            use_physics: false,
            temporary: view.part.flags & TEMPORARY_ON_REZ != 0,
            phantom: view.part.flags & PHANTOM != 0,
            extra: None,
        };
        let effect = self.apply_flag_edit(&edit);
        // `DoPhysicsPropertyUpdate` takes the parts out of physics
        // (`SceneObjectPart.cs` 2494+). The frame's sync is this port's
        // actor path, and it re-syncs the roots marked dirty; the frame
        // calls it again in the same tick, so the static bodies land there.
        mark_physics_dirty(&mut self.runtime().physics_dirty, root, PhysicsDirty::Flags);
        Some(effect)
    }

    /// `BuySellModule.BuyObject`'s original branch (123–156) over one
    /// admitted or rezzed group: [`crate::buy::apply_set_owner`] for the
    /// ownership and the fold, [`crate::buy::apply_propagate_inventory`] for
    /// the propagate loop, the root's sale reset to Not, 10 and click action
    /// 0, `HasGroupChanged`, and the two `ScheduleFullUpdate` steps the
    /// branch leaves on the root — `SetOwner`'s and the branch's own, each
    /// stepping the wire CRC once and taking the `FullUpdate` word when a
    /// client is connected (the frame offers the full update per open
    /// viewer, as the schedules do elsewhere). The sale overlay the
    /// `ObjectSaleInfo` writes leaves the root here: the reset lands on the
    /// part itself, and a stale overlay would reapply over it.
    /// `cgroup` is the packet-less group id the module passes
    /// (`remoteClient.ActiveGroupId`, zero by default). A hidden or unknown
    /// root changes nothing and answers false.
    pub(crate) fn buy_original(
        &self,
        root: u32,
        buyer: Uuid,
        cgroup: Uuid,
        propagate: bool,
        bypass: bool,
    ) -> bool {
        if root == 0 || self.hidden(root) {
            return false;
        }
        let Some(ids) = self.group_local_ids(root) else {
            return false;
        };
        let Some(views) = ids
            .iter()
            .map(|id| self.view(*id))
            .collect::<Option<Vec<_>>>()
        else {
            return false;
        };
        let mut parts: Vec<ObjectPart> = views
            .iter()
            .map(|view| (*self.with_edits(Arc::clone(&view.part))).clone())
            .collect();
        let before = parts.clone();
        crate::buy::apply_set_owner(&mut parts, buyer, cgroup, bypass);
        if propagate {
            crate::buy::apply_propagate_inventory(&mut parts, buyer);
        }
        // The root's sale reset (148–150).
        if let Some(root_part) = parts.first_mut() {
            root_part.sale_type = crate::buy::SALE_TYPE_NOT;
            root_part.sale_price = 10;
            root_part.click_action = 0;
        }
        // The two schedules both land on the root (154 and `SetOwner`'s
        // 3941); no child part is scheduled.
        let mut steps: Vec<(u32, u32)> = Vec::new();
        if let Some(root_part) = parts.first() {
            steps.push((root_part.local_id, 2));
        }
        let Some((root_part, children)) = parts.split_first() else {
            return false;
        };
        let linkset = LinksetUpdateFlags::from_parts(root_part, children);
        for (view, (part, previous)) in views.iter().zip(parts.iter().zip(before.iter())) {
            let taken = steps
                .iter()
                .find(|(id, _)| *id == part.local_id)
                .map(|(_, steps)| *steps)
                .unwrap_or(0);
            if part == previous && taken == 0 {
                continue;
            }
            let revised = match view.update.as_ref() {
                Ok(block) => block.revise_steps(part, &linkset, root, taken, self.attachment(root)),
                Err(err) => Err(copy_update_error(err)),
            };
            let revised = Arc::new(revised);
            let mut runtime = self.runtime();
            if let Some(prim) = runtime.parts.get_mut(&part.local_id) {
                prim.part = part.clone();
                prim.update = revised;
            } else if self.by_local_id.contains_key(&part.local_id) {
                runtime.posed.insert(
                    part.local_id,
                    PosedPart {
                        part: Arc::new(part.clone()),
                        update: revised,
                    },
                );
            }
            if part.local_id == root {
                // The reset owns the sale now.
                runtime.sale.remove(&root);
            }
        }
        // `HasGroupChanged = true` (152).
        let window = self.persist_sample();
        self.stamp_changed(&mut self.runtime(), root, window);
        true
    }

    /// `LSLSystemAPI.GiveToTempWearer`'s store half (3977–4010 at Pin10): the
    /// group moved to a temp wearer who is not its owner, the way the scene
    /// sells an object as original. [`crate::buy::apply_set_owner`] carries
    /// the ownership and the fold (3981's `SetOwner`),
    /// [`crate::buy::apply_propagate_inventory`] the propagate loop (3983–4000:
    /// `ChangeInventoryOwner` and `ApplyNextOwnerPermissions` per part), the
    /// grant zeroing lands for every item of every part, the root's sale
    /// resets to Not and 10 (4004–4005), and the two wire-CRC steps
    /// `SetOwner`'s schedule (3941) and the branch's own (4008) leave on the
    /// root step once each, taking the `FullUpdate` word when a client is
    /// connected. The sale overlay the `ObjectSaleInfo` writes leaves the root
    /// here, as on [`Self::buy_original`]: the reset lands on the part itself.
    ///
    /// The grant zeroing is the pin's two branches' one effect:
    /// `ChangeInventoryOwner`'s per-item `PermsMask = 0, PermsGranter =
    /// UUID.Zero` on the propagate branch (`SceneObjectPartInventory.cs`
    /// 234–261) and the else branch's own walk (3992–3997, whose comment at
    /// 3992 carries why it zeroes by hand). Ferroan's propagate helper does
    /// not zero, so the method zeroes every item here after the owner moves;
    /// the fold reads none of the two words —
    /// [`crate::prim_flags::apply_next_owner`] narrows the base masks and the
    /// items' `*_permissions`, not the grant — so the order against it is
    /// free. The pin's `item` parameter reaches only through `PermsChange`
    /// (4002, 3201–3221), which zeroes the same two words on the calling
    /// script's own row, so this method takes no item and the blanket covers it.
    ///
    /// Three of the pin's words have no counterpart, as on the buy path:
    /// `InvalidateDeepEffectivePerms` (4001) — the effective masks are computed
    /// on read and no cache waits to be invalidated; `ForgetExperienceGrant`
    /// inside `PermsChange` (4002) — no experience rides a grant here (Q571c);
    /// and `HasGroupChanged` (4006) — no aggregate to flip, and the
    /// persistence stamp carries its read ([`Self::set_item_grant`]'s
    /// registered reading). The `Changed.OWNER` event per part (3999) and the
    /// root's properties and full update (4007–4008) are the frame's to post
    /// and offer, and its caller does both after this method returns true.
    ///
    /// The owner-changed trigger `SetOwner` ends with (3943; its
    /// `TriggerOwnerOrGroupChanged` 410–421 reaches `PhloxEngine.cs` 478's
    /// subscription and the handler at 1358–1363, which queue
    /// `RequestOwnerChanged` 2637–2640 — the comment there says a new owner
    /// ends every grant and the controls the old grants took) has no
    /// counterpart on Ferroan's owner-change paths either: the buy commits
    /// and ends no permissions, and the one sender of `Request::PermsEnd` is
    /// the drive's reset arm. The grants' half lands here as the zeroing
    /// above, and `docs/found/Q478.md` registers the divergence.
    ///
    /// The pin's one false (3979) is the missing transfer right, which the
    /// frame's caller reads off `LinksetPermissions::from_parts` before it
    /// gets here; the false that remains is Ferroan's own structural one, a
    /// hidden or unknown root, and nothing changes for it. `cgroup` is the
    /// packet-less group id the caller passes (`wearer.ControllingClient
    /// .ActiveGroupId`, zero by default — Ferroan's frame tracks no active
    /// group), as on [`Self::buy_original`].
    pub(crate) fn give_to_temp_wearer(
        &self,
        root: u32,
        wearer: Uuid,
        cgroup: Uuid,
        propagate: bool,
        bypass: bool,
    ) -> bool {
        if root == 0 || self.hidden(root) {
            return false;
        }
        let Some(ids) = self.group_local_ids(root) else {
            return false;
        };
        let Some(views) = ids
            .iter()
            .map(|id| self.view(*id))
            .collect::<Option<Vec<_>>>()
        else {
            return false;
        };
        let mut parts: Vec<ObjectPart> = views
            .iter()
            .map(|view| (*self.with_edits(Arc::clone(&view.part))).clone())
            .collect();
        let before = parts.clone();
        crate::buy::apply_set_owner(&mut parts, wearer, cgroup, bypass);
        if propagate {
            crate::buy::apply_propagate_inventory(&mut parts, wearer);
        }
        // The grant zeroing both branches carry (3987's
        // `ChangeInventoryOwner` and 3992–3997's own walk).
        for part in &mut parts {
            for item in &mut part.items {
                item.perms_granter = Uuid::nil();
                item.perms_mask = 0;
            }
        }
        // The root's sale reset (4004–4005): the type to Not and the price
        // to 10 — and not the click action, which the buy's reset zeroes
        // (148–150) and `GiveToTempWearer` leaves.
        if let Some(root_part) = parts.first_mut() {
            root_part.sale_type = crate::buy::SALE_TYPE_NOT;
            root_part.sale_price = 10;
        }
        // The two schedules both land on the root (`SetOwner`'s 3941 and the
        // branch's own 4008); no child part is scheduled.
        let mut steps: Vec<(u32, u32)> = Vec::new();
        if let Some(root_part) = parts.first() {
            steps.push((root_part.local_id, 2));
        }
        let Some((root_part, children)) = parts.split_first() else {
            return false;
        };
        let linkset = LinksetUpdateFlags::from_parts(root_part, children);
        for (view, (part, previous)) in views.iter().zip(parts.iter().zip(before.iter())) {
            let taken = steps
                .iter()
                .find(|(id, _)| *id == part.local_id)
                .map(|(_, steps)| *steps)
                .unwrap_or(0);
            if part == previous && taken == 0 {
                continue;
            }
            let revised = match view.update.as_ref() {
                Ok(block) => block.revise_steps(part, &linkset, root, taken, self.attachment(root)),
                Err(err) => Err(copy_update_error(err)),
            };
            let revised = Arc::new(revised);
            let mut runtime = self.runtime();
            if let Some(prim) = runtime.parts.get_mut(&part.local_id) {
                prim.part = part.clone();
                prim.update = revised;
            } else if self.by_local_id.contains_key(&part.local_id) {
                runtime.posed.insert(
                    part.local_id,
                    PosedPart {
                        part: Arc::new(part.clone()),
                        update: revised,
                    },
                );
            }
            if part.local_id == root {
                // The reset owns the sale now.
                runtime.sale.remove(&root);
            }
        }
        // `HasGroupChanged = true` (4006).
        let window = self.persist_sample();
        self.stamp_changed(&mut self.runtime(), root, window);
        true
    }

    /// The group's live parts for the buy's readings: the root first, then the
    /// children, each with the pending text and sale overlays applied — the
    /// state `BuyObject` reads off the group it holds (`EffectiveOwnerPerms`
    /// at `BuySellModule.cs` 124 and 159, the sale fields the module's checks
    /// compare, and the task inventory the contents branch walks). A missing,
    /// hidden or shadowed root is absent, as [`Self::parts_of`] is.
    pub(crate) fn buy_parts(&self, root: u32) -> Option<(ObjectPart, Vec<ObjectPart>)> {
        let ids = self.group_local_ids(root)?;
        let views = ids
            .iter()
            .map(|id| self.view(*id))
            .collect::<Option<Vec<_>>>()?;
        let parts: Vec<ObjectPart> = views
            .iter()
            .map(|view| (*self.with_edits(Arc::clone(&view.part))).clone())
            .collect();
        let (root_part, children) = parts.split_first()?;
        Some((root_part.clone(), children.to_vec()))
    }

    /// The copy branch's snapshot (`BuySellModule.cs` 176–188): the live group
    /// with the sale reset the serializer sees already applied — the root's
    /// sale type Not, price 10 and click action 0. The reset is not written
    /// back: C# restores the sale fields before the branch ends, so the live
    /// object keeps its sale and only the copy sees the reset.
    pub(crate) fn buy_copy_snapshot(&self, root: u32) -> Option<crate::ObjectGroup> {
        let mut group = self.snapshot_group(root)?;
        if let Some(part) = group.parts.first_mut() {
            part.sale_type = crate::buy::SALE_TYPE_NOT;
            part.sale_price = 10;
            part.click_action = 0;
        }
        Some(group)
    }

    /// The inventory detach's snapshot (`AttachmentsModule.cs` 1257–1271 at
    /// Pin10 `7dbaf74dd6`): the live group with `UpdateDetachedObject`'s two
    /// un-attach writes already applied — the root's parent word back to 0
    /// (1262, `SetParentLocalId(0)`) and every part's group position set to the
    /// root's attached position (1269, `ForEachPart(x => x.GroupPosition =
    /// RootPart.AttachedPos)`, the root included) — so the asset the region's
    /// save worker stores carries them.
    ///
    /// The pin writes those two after `DeleteSceneObject` (1257) and serializes
    /// after them (1067), so the two orders agree on the bytes and differ on
    /// where they land: Ferroan's `remove_group` retires every per-root runtime
    /// map this snapshot reads, `link_meta` among them, so the writes have to
    /// be on the snapshot before the group leaves and the frame thread posts
    /// the snapshot rather than the group.
    ///
    /// 1263's `so.IsAttachment = false` is not written here and needs no
    /// counterpart: the group-side attachment registry leaves with
    /// `remove_group`, and nothing the serializer reads is keyed off the part's
    /// own copy of the flag.
    ///
    /// `None` for a child id and a hidden part, which is `snapshot_group`'s own
    /// answer, and the frame thread does not post a save for one: a worn root
    /// is the group's root, and the presence's list holds roots
    /// (`ScenePresence.GetAttachments` 5882–5886 returns the groups it wears).
    pub(crate) fn attachment_save_snapshot(&self, root: u32) -> Option<crate::ObjectGroup> {
        let mut group = self.snapshot_group(root)?;
        // 1269 reads the root's attached position, so it is taken before the
        // writes below rather than through the borrow the writes hold.
        let attached = group.parts.first().map(|part| part.attached_pos)?;
        // 1262: the root's parent word back to 0. A worn root carries the
        // wearer's local id there from `AttachToAgent`'s 1144.
        if let Some(part) = group.parts.first_mut() {
            part.parent_id = 0;
        }
        // 1269: every part, the root included, at the root's attached position.
        // The pin's comment above it (1267–1268) is why this reads
        // `AttachedPos` and not the group's absolute position: crossing the
        // prim as it detaches would move the part.
        for part in &mut group.parts {
            part.group_position = attached;
        }
        Some(group)
    }

    /// `RemoveInventoryItem`'s scene half (`SceneObjectPartInventory.cs`
    /// 1472–1495), run once the region's buy worker has the move queued
    /// (`RemoveNonCopyTaskItemFromPrim` 2028–2047 over the bought group's
    /// root) or the frame places a script rez (`Scene.RezObject` 3364–3368
    /// takes a no-copy row out of the calling part's own
    /// `sourcePart.Inventory`): each id leaves the task inventory of the part `part`
    /// names — the item gone, that part's inventory serial stepped, the
    /// group's changed flag stamped on the group's root as
    /// `ParentGroup.HasGroupChanged` stamps it — and each removal's
    /// `ScheduleFullUpdate` steps that part's wire CRC once and takes the
    /// `FullUpdate` word. The answer is the number of items that left, which
    /// is the holder's step count for the frame's full-update offer. An id
    /// the part does not hold is skipped, as the C# null-item return
    /// (2030–2031) is. `HasInventoryChanged` is the pin's scene-side
    /// inventory dirty flag; Ferroan keeps no counterpart, and the changed
    /// flag and schedules are the whole of what the wire sees.
    pub(crate) fn remove_task_items(&self, part: u32, item_ids: &[Uuid]) -> usize {
        if part == 0 || self.hidden(part) || item_ids.is_empty() {
            return 0;
        }
        // The group the part belongs to: the rows leave the part itself and
        // the group's changed flag lands on its root, as the pin's
        // `m_part.Inventory` and `ParentGroup.HasGroupChanged` split them.
        let Some(root) = self.root_local(part) else {
            return 0;
        };
        // The holder's block rebuilds with the group's linkset flags, as the
        // flag edits do; only the holder's block is revised and scheduled,
        // the removals all landing on it.
        let Some(ids) = self.group_local_ids(part) else {
            return 0;
        };
        let Some(views) = ids
            .iter()
            .map(|id| self.view(*id))
            .collect::<Option<Vec<_>>>()
        else {
            return 0;
        };
        // The group's ids run root first, so the holder is wherever the part
        // sits in it; a part the group does not place has no block to revise.
        let Some(held) = ids.iter().position(|id| *id == part) else {
            return 0;
        };
        let mut parts: Vec<ObjectPart> = views
            .iter()
            .map(|view| (*self.with_edits(Arc::clone(&view.part))).clone())
            .collect();
        let mut removed = 0usize;
        {
            let holder = &mut parts[held];
            for item_id in item_ids {
                if let Some(position) = holder
                    .items
                    .iter()
                    .position(|item| &item.item_id == item_id)
                {
                    holder.items.remove(position);
                    removed += 1;
                }
            }
            if removed == 0 {
                return 0;
            }
            // The serial steps once per removal (1490), and the wire reading
            // of an unset serial over items is the 1 the C# counter reaches
            // after its first step from zero.
            holder.inventory_serial = Some(
                holder
                    .inventory_serial
                    .unwrap_or(0)
                    .wrapping_add(removed as u32),
            );
        }
        let linkset = LinksetUpdateFlags::from_parts(&parts[0], &parts[1..]);
        let revised = match views[held].update.as_ref() {
            Ok(block) => block.revise_steps(
                &parts[held],
                &linkset,
                root,
                removed as u32,
                self.attachment(root),
            ),
            Err(err) => Err(copy_update_error(err)),
        };
        let revised = Arc::new(revised);
        let holder = parts[held].clone();
        {
            // The guard scopes to the write: `stamp_changed` takes the same
            // lock below, and it is not reentrant.
            let mut runtime = self.runtime();
            if let Some(prim) = runtime.parts.get_mut(&part) {
                prim.part = holder;
                prim.update = revised;
            } else if self.by_local_id.contains_key(&part) {
                runtime.posed.insert(
                    part,
                    PosedPart {
                        part: Arc::new(holder),
                        update: revised,
                    },
                );
            }
        }
        let window = self.persist_sample();
        self.stamp_changed(&mut self.runtime(), root, window);
        removed
    }

    /// `llSetRemoteScriptAccessPin` (Q452): the pin's whole body is the one
    /// statement `m_host.ScriptAccessPin = pin` (`LSLSystemAPI.cs`
    /// 2961-2964 at Pin10), and the property is a plain field set
    /// (`SceneObjectPart.cs` 813-816) — no `HasGroupChanged`, no scheduled
    /// update, no viewer offer, and the pin is not a wire field: no update
    /// block carries it. The write therefore lands on the part the call names
    /// (`m_host`, the calling script's own part and not the group's root, as
    /// [`Self::set_object_perm_mask`] writes), revises the stored block with
    /// zero CRC steps — the posed layer takes a block, and the revised block
    /// is the bytes the pin's unscheduled state leaves — and stamps nothing
    /// changed: as in the pin, the column reaches the store on the group's
    /// next edit or full save, and `timeLastChanged` stays. A hidden, unknown
    /// or unresolvable part answers no write, the null-host shape the other
    /// scene writes answer.
    pub(crate) fn set_script_access_pin(&self, local_id: u32, pin: i32) -> bool {
        if local_id == 0 || self.hidden(local_id) {
            return false;
        }
        let Some(view) = self.view(local_id) else {
            return false;
        };
        let mut part = (*self.with_edits(Arc::clone(&view.part))).clone();
        part.script_access_pin = pin;
        let root = self.root_local(local_id).unwrap_or(local_id);
        let linkset = self.linkset_for_edit(local_id, &part);
        let revised = match view.update.as_ref() {
            Ok(block) => block.revise_steps(&part, &linkset, root, 0, self.attachment(root)),
            Err(err) => Err(copy_update_error(err)),
        };
        let revised = Arc::new(revised);
        let mut runtime = self.runtime();
        if let Some(prim) = runtime.parts.get_mut(&local_id) {
            prim.part = part;
            prim.update = revised;
        } else if self.by_local_id.contains_key(&local_id) {
            runtime.posed.insert(
                local_id,
                PosedPart {
                    part: Arc::new(part),
                    update: revised,
                },
            );
        } else {
            return false;
        }
        true
    }

    /// The commit the pin's exclusive removal leaves standing when the add
    /// that follows it aborts: `RemoveInventoryItem` (1472-1514 at Pin10) has
    /// already run when `AddInventoryItem` answers the empty name (1075-1076),
    /// Ferroan's cap or a taken item id (1098-1099), so the removal's own
    /// effects answer with it — the item gone, the inventory serial stepped
    /// once (1490), the group's changed flag stamped (1493) and the removal's
    /// `ScheduleFullUpdate` (1494) stepping the addressed part's wire CRC once
    /// and revising the block. This is the same commit
    /// [`Self::remove_task_items`] performs for the removal flows, for the one
    /// removal; the pin's other removal effects — the replaced item's script
    /// stop (`RemoveScriptInstance`, 1050-1051), the `Scripted` bit reclaim
    /// (1487) and the deep permission invalidation (1489) — are the
    /// no-counterpart set docs/found/Q452.md records.
    fn commit_exclusive_removal(
        &self,
        local_id: u32,
        part: &mut ObjectPart,
        update: &Arc<Result<StoredPrimUpdate, PrimUpdateError>>,
        root: u32,
    ) {
        // The serial steps once per removal (1490), and the wire reading of
        // an unset serial over items is the 1 the C# counter reaches after
        // its first step from zero, as in [`Self::remove_task_items`].
        part.inventory_serial = Some(part.inventory_serial.unwrap_or(0).wrapping_add(1));
        let linkset = self.linkset_for_edit(local_id, part);
        let revised = match update.as_ref() {
            Ok(block) => block.revise_steps(part, &linkset, root, 1, self.attachment(root)),
            Err(err) => Err(copy_update_error(err)),
        };
        let revised = Arc::new(revised);
        let part = part.clone();
        {
            // The guard scopes to the write: `stamp_changed` takes the same
            // lock below, and it is not reentrant.
            let mut runtime = self.runtime();
            if let Some(prim) = runtime.parts.get_mut(&local_id) {
                prim.part = part;
                prim.update = revised;
            } else if self.by_local_id.contains_key(&local_id) {
                runtime.posed.insert(
                    local_id,
                    PosedPart {
                        part: Arc::new(part),
                        update: revised,
                    },
                );
            }
        }
        let window = self.persist_sample();
        self.stamp_changed(&mut self.runtime(), root, window);
    }

    /// The scene half of the pin's `RezScriptFromPrim` copy
    /// (`Scene.Inventory.cs` 2753-2856 at Pin10): one item lands in the
    /// addressed part's task inventory as `AddInventoryItemExclusive`
    /// (`SceneObjectPartInventory.cs` 1041-1059) lands it. The pin's
    /// exclusive removal of the first same-name item (1046-1056) runs first —
    /// its `RemoveInventoryItem` (1472-1514) commits before the add — then
    /// `AddInventoryItem` (1072-1108): the name
    /// `FindAvailableInventoryName` (1011-1024) chooses, `ParentID`,
    /// `ParentPartID` and `GroupID` from the part (1078-1081), the random id
    /// in under `TryAdd` (1085), the inventory serial stepped once for the add
    /// (1093) and once more for the removal (1490), so a same-name
    /// replacement steps it twice, the `Scripted` bit set for a script item
    /// (492 — the pin sets it in `CreateScriptInstance`, which the frame
    /// defers to its worker and the worker cannot write part state, so the
    /// bit rides the item's landing), the group marked changed (1107) and the
    /// addressed part's block revised at the CRC steps the pin's removal
    /// scheduled (1494) — the add itself schedules nothing.
    ///
    /// An add that aborts at its own gate — the empty name (1075-1076),
    /// Ferroan's cap, the taken item id (1098-1099) — answers with the
    /// removal standing: the pin's removal committed before the add ran (1053
    /// before 1058), so [`Self::commit_exclusive_removal`] carries the gap to
    /// the part, the serial and the wire block, and the group's changed flag,
    /// and only the copy fails to land.
    ///
    /// Four things the pin runs here have no Ferroan counterpart, and each is
    /// recorded in docs/found/Q452.md: the exclusive removal stops the
    /// replaced item's running script (`RemoveScriptInstance`, 1050-1051),
    /// and Ferroan has no stop path for a replaced item's session; the
    /// removal takes the `Scripted` bit back when the last script leaves
    /// (1487), which this add's own bit-setting masks wherever the add lands
    /// and which has no counterpart on the abort paths the removal now stands
    /// on, as in [`Self::remove_task_items`]; `HasInventoryChanged` (1094) is
    /// the pin's scene-side dirty flag, as in [`Self::remove_task_items`];
    /// and `TriggerScriptChangedEvent(Changed.INVENTORY)` with
    /// `AggregateInnerPerms` (1104-1106) have no delivery or permission
    /// recompute path yet.
    ///
    /// The handler's check chain resolves the part before the call, so a
    /// hidden, unknown or partless destination here answers
    /// [`TaskItemAdd::Silent`] — the pin's own no-chat shape — rather than
    /// invent a refusal the pin cannot speak.
    pub(crate) fn add_task_item(&self, local_id: u32, mut item: InventoryItem) -> TaskItemAdd {
        if local_id == 0 || self.hidden(local_id) {
            return TaskItemAdd::Silent(None);
        }
        let Some(ids) = self.group_local_ids(local_id) else {
            return TaskItemAdd::Silent(None);
        };
        let Some(views) = ids
            .iter()
            .map(|id| self.view(*id))
            .collect::<Option<Vec<_>>>()
        else {
            return TaskItemAdd::Silent(None);
        };
        let mut parts: Vec<ObjectPart> = views
            .iter()
            .map(|view| (*self.with_edits(Arc::clone(&view.part))).clone())
            .collect();
        let Some(index) = parts.iter().position(|part| part.local_id == local_id) else {
            return TaskItemAdd::Silent(None);
        };
        // The exclusive removal (1046-1056): the first item of the same name
        // leaves before the add. The pin's dictionary enumeration order is
        // its insertion order for a dictionary without removals, which is the
        // stored order the vector keeps.
        let part = &mut parts[index];
        let wanted = item.name.clone();
        let mut removed = None;
        if let Some(position) = part.items.iter().position(|i| i.name == wanted) {
            // The id, not the row: the frame's only use of the removal is the
            // item's `Control` record, and the row's own words are already in
            // the committed removal's stamps (`commit_exclusive_removal`).
            removed = Some(part.items.remove(position).item_id);
        }
        // The add's gates, in the pin's order. The pin's removal has already
        // committed when they run (1053 before the add at 1058), so an abort
        // at any of them answers with the removal standing —
        // [`Self::commit_exclusive_removal`] carries its item, serial, wire
        // CRC step and changed stamps — and only the copy fails to land.
        let mut abort: Option<TaskItemAdd> = None;
        // `FindAvailableInventoryName` (1011-1024, called at 1074): the name
        // as it stands when free, else the original with the next free
        // numeric suffix, "name 1" through "name 255", and `String.Empty`
        // (1023) when the suffixes run out.
        let mut name = wanted;
        if part.items.iter().any(|i| i.name == name) {
            let mut chosen = None;
            let mut suffix = 1;
            while suffix < 256 {
                let try_name = format!("{name} {suffix}");
                if !part.items.iter().any(|i| i.name == try_name) {
                    chosen = Some(try_name);
                    break;
                }
                suffix += 1;
            }
            match chosen {
                Some(chosen) => name = chosen,
                None => name = String::new(),
            }
        }
        // `AddInventoryItem`'s length gate (1074-1076), the one place the
        // pin drops the add, and it catches both producers of the empty
        // string: the exhausted search above, and a free `""` original —
        // `FindAvailableInventoryName` returns a free name unchanged
        // (1012-1013), so a free `""` reaches the gate as `""` (a taken
        // `""` runs its " 1" through " 255" suffixes out and ends at the
        // same empty string). The add returns before `TryAdd`, after the
        // removal above has already run and committed, as the pin's does:
        // `CreateScriptInstance` then finds no item (500-509) and the call
        // posts no start.
        if name.is_empty() {
            abort = Some(TaskItemAdd::Silent(removed));
        }
        // Ferroan's own cap, the one the pin does not have: the observed
        // count is the length the add would make, past the cap as the store
        // load's own count reads it (`objects.rs` 643-660), reported on
        // `object.task-items` with this row's route.
        if abort.is_none() {
            let observed = part.items.len() as u64 + 1;
            if observed > MAX_TASK_ITEMS {
                refuse(
                    OBJECT_TASK_ITEMS,
                    Kind::Hard,
                    MAX_TASK_ITEMS,
                    observed,
                    "remote-load",
                );
                abort = Some(TaskItemAdd::Cap(removed));
            } else if part.items.iter().any(|i| i.item_id == item.item_id) {
                // `TryAdd`'s refusal (1085, 1098-1099): the random item id
                // already taken adds nothing and marks nothing. The pin's
                // `UUID.Random()` makes this all but unreachable; the shape
                // is the pin's.
                abort = Some(TaskItemAdd::Silent(removed));
            }
        }
        if let Some(abort) = abort {
            if removed.is_some() {
                self.commit_exclusive_removal(local_id, part, &views[index].update, ids[0]);
            }
            return abort;
        }
        let is_script = item.asset_type == ASSET_TYPE_LSL_TEXT;
        // `AddInventoryItem`'s overwrites (1078-1081): the part's own ids
        // and group, and the name `FindAvailableInventoryName` chose.
        item.parent_id = part.uuid;
        item.parent_part_id = part.uuid;
        item.name = name;
        item.group_id = part.group_id;
        part.items.push(item);
        if is_script {
            part.flags |= SCRIPTED;
        }
        // The serial steps once per add (1093) and once more for the removal's
        // own step (1490): a same-name replacement steps it twice. The wire
        // reading of an unset serial over items is the 1 the C# counter
        // reaches after its first step from zero, as in
        // [`Self::remove_task_items`].
        part.inventory_serial = Some(
            part.inventory_serial
                .unwrap_or(0)
                .wrapping_add(1 + u32::from(removed.is_some())),
        );
        let root = ids[0];
        let linkset = self.linkset_for_edit(local_id, part);
        let revised = match views[index].update.as_ref() {
            Ok(block) => block.revise_steps(
                part,
                &linkset,
                root,
                u32::from(removed.is_some()),
                self.attachment(root),
            ),
            Err(err) => Err(copy_update_error(err)),
        };
        let revised = Arc::new(revised);
        let part = part.clone();
        {
            // The guard scopes to the write: `stamp_changed` takes the same
            // lock below, and it is not reentrant.
            let mut runtime = self.runtime();
            if let Some(prim) = runtime.parts.get_mut(&local_id) {
                prim.part = part;
                prim.update = revised;
            } else if self.by_local_id.contains_key(&local_id) {
                runtime.posed.insert(
                    local_id,
                    PosedPart {
                        part: Arc::new(part),
                        update: revised,
                    },
                );
            }
        }
        let window = self.persist_sample();
        self.stamp_changed(&mut self.runtime(), root, window);
        TaskItemAdd::Added(removed)
    }

    /// `osMakeNotecard`'s item write (`SceneObjectPartInventory.cs`
    /// 1072-1108 `AddInventoryItem` with `allowedDrop` false, at Pin10): the
    /// addressed part's own task inventory gains one notecard item, the
    /// requested name taking [`crate::notecard::find_available_name`]'s next
    /// free `"name 1"` through `"name 255"` when the prim already holds it,
    /// and nothing at all when the resolved name is empty — the pin's
    /// `if (name.Length == 0) return;` (1074-1076), the one check that
    /// refuses both an empty request the prim does not hold and the
    /// exhausted scan, with the call still answering void and the asset the
    /// pin stored before the add staying orphaned there exactly as it stays
    /// here.
    ///
    /// The write follows [`Self::set_object_perm_mask`]'s shape — hidden
    /// check, views, `with_edits` clones, the addressed part mutated, revised
    /// blocks, runtime write, stamp — with the pin's own zero
    /// `ScheduleFullUpdate` count as the CRC steps: `AddInventoryItem`
    /// schedules nothing, its `TriggerScriptChangedEvent` (1101-1104) reaching
    /// scripts and no wire, and `AggregateInnerPerms` and
    /// `InvalidateDeepEffectivePerms` (1108 and `SceneObjectPart.cs`
    /// 2661-2680) flipping cached aggregates Ferroan caches none of
    /// (`client_flags::LinksetPermissions::from_parts` folds on read). The
    /// addressed part's stored update block rebuilds from it — the part's
    /// inventory serial steps once per add (1093), wrapping as the pin's
    /// unchecked increment does, the way [`Self::remove_task_items`] steps it
    /// per removal — and the persistence window is stamped so the change is
    /// saved. The frame offers nothing, as the pin sends nothing.
    ///
    /// The item's fields are the pin's `TaskInventoryItem` initializer
    /// (`OSSL_Api.cs` 2289-2310, `LSLSystemAPI.cs` 12256-12276) with
    /// `AddInventoryItem`'s own overrides (1078-1081) and `ResetIDs`
    /// (`TaskInventoryItem.cs` 163-170): a random item id where the pin draws
    /// `UUID.Random()`, the part's uuid as parent and parent-part, the
    /// notecard type codes, the description the call passes, the part's owner
    /// as owner and creator and the part's group, and `All|Export` for base
    /// and current with `All` for next. `running: true` is the pin's
    /// constructor's, not a Ferroan default: `TaskInventoryItem`'s
    /// parameterless constructor (`TaskInventoryItem.cs` 172-176) sets
    /// `ScriptRunning = true` and the initializer never touches `Running` or
    /// `ScriptRunning` — no mention of either occurs in `OSSL_Api.cs` — so
    /// the pin's notecard items carry `ScriptRunning = true` too. `None` is
    /// the gone or hidden part, which the pin's null-host return
    /// (`LSLSystemAPI.cs` 12237) covers, and the full name scan.
    pub(crate) fn add_notecard_item(
        &self,
        local_id: u32,
        spec: &crate::notecard::NotecardSpec,
    ) -> Option<crate::notecard::AddedNotecard> {
        self.add_notecard_item_with_masks(
            local_id,
            spec,
            ferroan_types::PERM_ALL,
            ferroan_types::PERM_ALL_AND_EXPORT,
            ferroan_types::PERM_ALL_AND_EXPORT,
        )
    }

    /// Q561's `iwMakeNotecard` variant of [`Self::add_notecard_item`]: the
    /// same write — the same scan, the same serial step, the same revised
    /// blocks and stamp — with the item's three permission fields all at
    /// `PermissionMask.All` (581632): the pin's initializer sets `Base-
    /// Permissions`, `CurrentPermissions` and `NextPermissions` alike to
    /// `All` (`LSLSystemAPI.cs` 5748-5751 at Pin10), Export included in none
    /// of them, where the os item carries `All|Export` for base and current.
    /// The description differs the same way — the caller passes the pin's
    /// capitalized `Script Generated Notecard` (5724, 5743) in the spec — and
    /// with it every other field, the two bodies sharing no line at the pin
    /// (`docs/found/Q537.md` records the trap the name similarity is).
    pub(crate) fn add_iw_notecard_item(
        &self,
        local_id: u32,
        spec: &crate::notecard::NotecardSpec,
    ) -> Option<crate::notecard::AddedNotecard> {
        self.add_notecard_item_with_masks(
            local_id,
            spec,
            ferroan_types::PERM_ALL,
            ferroan_types::PERM_ALL,
            ferroan_types::PERM_ALL,
        )
    }

    /// The shared item write the two notecard adds run, the three permission
    /// fields the callers' pins differ on: next, current and base in the
    /// order the pin's initializer sets them. Everything else — the hidden
    /// and gone refusals, the views and edit clones, the next-free-name scan,
    /// the serial step, the revised blocks, the runtime write and the stamp —
    /// is the two bodies' own and identical between them.
    fn add_notecard_item_with_masks(
        &self,
        local_id: u32,
        spec: &crate::notecard::NotecardSpec,
        next_permissions: u32,
        current_permissions: u32,
        base_permissions: u32,
    ) -> Option<crate::notecard::AddedNotecard> {
        if local_id == 0 || self.hidden(local_id) {
            return None;
        }
        let ids = self.group_local_ids(local_id)?;
        let views = ids
            .iter()
            .map(|id| self.view(*id))
            .collect::<Option<Vec<_>>>()?;
        let mut parts: Vec<ObjectPart> = views
            .iter()
            .map(|view| (*self.with_edits(Arc::clone(&view.part))).clone())
            .collect();
        let before = parts.clone();
        // The pin adds to `m_host`, the part the call addresses, so the item
        // lands on the addressed part and not the group's root.
        let addressed = parts.iter_mut().find(|part| part.local_id == local_id)?;
        let owner_id = addressed.owner_id;
        let group_id = addressed.group_id;
        let names = addressed.items.iter().map(|item| item.name.as_str());
        let name = crate::notecard::find_available_name(names, &spec.name)?;
        let item_id = Uuid::new_v4();
        addressed.items.push(InventoryItem {
            item_id,
            parent_part_id: addressed.uuid,
            asset_id: spec.asset_id,
            parent_id: addressed.uuid,
            inv_type: crate::notecard::INV_TYPE_NOTECARD,
            asset_type: crate::notecard::ASSET_TYPE_NOTECARD,
            name: name.clone(),
            description: spec.description.clone(),
            creation_date: spec.creation_date,
            creator_id: owner_id.to_string(),
            xml_creator_data: None,
            owner_id,
            last_owner_id: Uuid::nil(),
            group_id,
            next_permissions,
            current_permissions,
            base_permissions,
            everyone_permissions: 0,
            group_permissions: 0,
            flags: 0,
            experience_id: Uuid::nil(),
            running: true,
            perms_granter: Uuid::nil(),
            perms_mask: 0,
        });
        // The serial steps once per add (1093), and the wire reading of an
        // unset serial over items is the 1 the C# counter reaches after its
        // first step from zero, as the removals read it.
        addressed.inventory_serial = Some(addressed.inventory_serial.unwrap_or(0).wrapping_add(1));
        let root = ids[0];
        let (root_part, children) = parts.split_first()?;
        let linkset = LinksetUpdateFlags::from_parts(root_part, children);
        let attachment = self.attachment(root);
        for (view, (part, previous)) in views.iter().zip(parts.iter().zip(before.iter())) {
            if part == previous {
                continue;
            }
            let revised = match view.update.as_ref() {
                Ok(block) => block.revise_steps(part, &linkset, root, 0, attachment),
                Err(err) => Err(copy_update_error(err)),
            };
            let revised = Arc::new(revised);
            let mut runtime = self.runtime();
            if let Some(prim) = runtime.parts.get_mut(&part.local_id) {
                prim.part = part.clone();
                prim.update = revised;
            } else if self.by_local_id.contains_key(&part.local_id) {
                runtime.posed.insert(
                    part.local_id,
                    PosedPart {
                        part: Arc::new(part.clone()),
                        update: revised,
                    },
                );
            }
        }
        let window = self.persist_sample();
        self.stamp_changed(&mut self.runtime(), root, window);
        Some(crate::notecard::AddedNotecard {
            item_id,
            name,
            owner_id,
            group_id,
        })
    }

    /// The `CopyBundleToInventory` preparation for one admitted group
    /// (`InventoryAccessModule.cs` 538–545): narrow the root's next-owner mask
    /// to Copy, Transfer, Modify and Export plus Move, and snapshot the group
    /// for the serialization the region task runs. The narrowing stays on the
    /// group; C# restores only the position and rotation afterwards, and for a
    /// non-attachment group those restores change nothing.
    ///
    /// The C# worker mutates the live group before the frame that builds the
    /// scheduled full update reads it, so the update carries the narrowed mask.
    /// The root's block is revised at the CRC the adjust already advanced
    /// (zero extra steps); the mutation itself schedules nothing, as C#'s
    /// direct field write does not.
    ///
    /// The live write is deferred into [`TakePrepare`]: C# narrows inside the
    /// copy that always runs, and a job a refused take queue never delivers
    /// must leave the live part and its pending update alone. The frame applies
    /// the write with [`Self::take_copy_commit`] once the job is queued. A
    /// `None` is a missing or hidden root, or a group whose stored parts are
    /// empty: it has no root to narrow, and the frame skips it whole as it
    /// skips a vanished one — no copy, and for a Take no kill either.
    pub(crate) fn take_copy_prepare(&self, root: u32) -> Option<TakePrepare> {
        let _recount = PhysicalRecount(&self.physical_parts);
        #[cfg(test)]
        self.take_prepared.fetch_add(1, Ordering::AcqRel);
        if root == 0 || self.hidden(root) {
            return None;
        }
        let ids = self.group_local_ids(root)?;
        let views = ids
            .iter()
            .map(|id| self.view(*id))
            .collect::<Option<Vec<_>>>()?;
        let mut parts: Vec<ObjectPart> = views
            .iter()
            .map(|view| (*self.with_edits(Arc::clone(&view.part))).clone())
            .collect();
        // The split below guards this same list; an empty one would index past
        // its end on a database-derived id. `admit` prepares no part for an
        // empty group and a removal only hides, so the list is never empty
        // today; the guard keeps the function total regardless, as
        // `group_spans` and `rewrite_attach_state` keep theirs.
        let (root_part, _) = parts.split_first_mut()?;
        let before = root_part.clone();
        crate::take::copy_next_owner_mask(root_part);
        let mut group = self.snapshot_group(root)?;
        if *root_part == before {
            return Some(TakePrepare {
                group,
                commit: None,
            });
        }
        let (root_part, children) = parts.split_first()?;
        let linkset = LinksetUpdateFlags::from_parts(root_part, children);
        let revised = match views[0].update.as_ref() {
            Ok(block) => block.revise_steps(root_part, &linkset, root, 0, self.attachment(root)),
            Err(err) => Err(copy_update_error(err)),
        };
        // The snapshot reads the same stored list the parts above came from,
        // so it carries the root too; the guard keeps the write total.
        let group_root = group.parts.first_mut()?;
        *group_root = (*root_part).clone();
        Some(TakePrepare {
            group,
            commit: Some(TakeCommit {
                root,
                part: (*root_part).clone(),
                update: Arc::new(revised),
            }),
        })
    }

    /// How many times [`Self::take_copy_prepare`] ran. Test builds only: the
    /// take refusal tests read it to prove a refused call copies no group.
    #[cfg(test)]
    pub(crate) fn take_prepared(&self) -> usize {
        self.take_prepared.load(Ordering::Acquire)
    }

    /// Applies the live write [`Self::take_copy_prepare`] deferred: the
    /// narrowed root part and its full update revised at the CRC the adjust
    /// already advanced. The frame calls this for each job the take queue
    /// admitted, and only for those; a refused job narrows nothing.
    pub(crate) fn take_copy_commit(&self, prepare: &TakePrepare) {
        let Some(commit) = &prepare.commit else {
            return;
        };
        let mut runtime = self.runtime();
        if let Some(prim) = runtime.parts.get_mut(&commit.root) {
            prim.part = commit.part.clone();
            prim.update = Arc::clone(&commit.update);
        } else if self.by_local_id.contains_key(&commit.root) {
            runtime.posed.insert(
                commit.root,
                PosedPart {
                    part: Arc::new(commit.part.clone()),
                    update: Arc::clone(&commit.update),
                },
            );
        }
    }

    pub(crate) fn group_local_ids(&self, local_id: u32) -> Option<Vec<u32>> {
        {
            let runtime = self.runtime();
            if let Some(&root_id) = runtime.link_of.get(&local_id) {
                // A runtime linkset member: the link order, root first (Q71).
                return runtime.link_order.get(&root_id).cloned();
            }
            if runtime.parts.contains_key(&local_id) {
                return Some(vec![local_id]);
            }
        }
        if let Some(&index) = self.by_local_id.get(&local_id) {
            let group = self.parts[index].group;
            return Some(
                self.groups[group]
                    .parts
                    .iter()
                    .map(|part| part.local_id)
                    .collect(),
            );
        }
        None
    }

    /// The inventory metadata of the group that contains `root` now: a runtime
    /// prim carries what its commit supplied — the linkset metadata or the
    /// solo's own — and an admitted group its startup metadata, less a
    /// `FromItemID` a ground detach zeroed (866) or an attach's inventory copy
    /// set (1205), which the `from_item_zeroed` and `from_item_named` overlays
    /// carry over the row. A runtime solo a delink made around a part passes the
    /// nil metadata a fresh C# group starts with (Q71).
    pub(crate) fn group_meta(&self, root: u32) -> (Uuid, Option<String>) {
        {
            let runtime = self.runtime();
            if runtime.parts.contains_key(&root) {
                return runtime
                    .link_meta
                    .get(&root)
                    .cloned()
                    .unwrap_or((Uuid::nil(), None));
            }
        }
        if let Some(&index) = self.by_local_id.get(&root)
            && let Some(stored) = self.groups.get(self.parts[index].group)
        {
            // The row is immutable, so a clear the detach raised (866) or a set
            // the attach's inventory copy raised (1205) lands in an overlay and
            // is read here ahead of it (Q571d, Q512). The two are mutually
            // exclusive, so the order below only decides which one is there.
            let runtime = self.runtime();
            let from_item_id = if let Some(&named) = runtime.from_item_named.get(&root) {
                named
            } else if runtime.from_item_zeroed.contains(&root) {
                Uuid::nil()
            } else {
                stored.from_item_id
            };
            return (from_item_id, stored.rez_parameter.clone());
        }
        (Uuid::nil(), None)
    }

    fn linkset_for_edit(&self, local_id: u32, edited: &ObjectPart) -> LinksetUpdateFlags {
        {
            let runtime = self.runtime();
            if let Some(&root_id) = runtime.link_of.get(&local_id) {
                // A runtime linkset member: the live members, root first, with
                // the edited part in place (Q71).
                let mut parts: Vec<ObjectPart> = Vec::new();
                if let Some(order) = runtime.link_order.get(&root_id) {
                    for id in order {
                        if *id == local_id {
                            parts.push(edited.clone());
                        } else if let Some(prim) = runtime.parts.get(id) {
                            parts.push(prim.part.clone());
                        }
                    }
                }
                return match parts.split_first() {
                    Some((root, children)) => LinksetUpdateFlags::from_parts(root, children),
                    None => LinksetUpdateFlags::from_parts(edited, &[]),
                };
            }
        }
        let Some(&index) = self.by_local_id.get(&local_id) else {
            return LinksetUpdateFlags::from_parts(edited, &[]);
        };
        let group = self.parts[index].group;
        let borrowed: Vec<(u32, Arc<ObjectPart>)> = {
            let runtime = self.runtime();
            self.parts
                .iter()
                .filter(|entry| entry.group == group)
                .map(|entry| {
                    let id = entry.snapshot.local_id;
                    let part = if id == local_id {
                        Arc::new(edited.clone())
                    } else if let Some(posed) = runtime.posed.get(&id) {
                        Arc::clone(&posed.part)
                    } else {
                        Arc::clone(&entry.snapshot)
                    };
                    (id, part)
                })
                .collect()
        };
        let mut parts = Vec::with_capacity(borrowed.len());
        for (id, part) in borrowed {
            if id == local_id {
                parts.push((*part).clone());
            } else {
                parts.push((*self.with_edits(part)).clone());
            }
        }
        let Some((root, children)) = parts.split_first() else {
            return LinksetUpdateFlags::from_parts(edited, &[]);
        };
        LinksetUpdateFlags::from_parts(root, children)
    }

    /// `RootPart.Rezzed` for the group `local_id` belongs to, in ticks, the
    /// autoreturn sweep's read (Q707). `None` is the group the region admitted
    /// at startup — a restored part's `Rezzed` is its restore time — and the
    /// caller answers it with its own start.
    pub(crate) fn rezzed_ticks(&self, local_id: u32) -> Option<i64> {
        let root = self.root_local(local_id).unwrap_or(local_id);
        self.runtime().rezzed.get(&root).copied()
    }

    /// Stamps `RootPart.Rezzed` for a root the region just made this session:
    /// `SceneGraph.DuplicateObject` 2202's `copy.RootPart.Rezzed =
    /// DateTime.UtcNow` on the duplicate's copy (Q707). The wall clock, as the
    /// map's other writers read it (Q387).
    pub(crate) fn stamp_rezzed(&self, root: u32) {
        self.runtime()
            .rezzed
            .insert(root, viewer_cache::utc_ticks());
    }

    /// Hands a part the `RootPart.Rezzed` the group it left carried: the
    /// delink's `DelinkFromGroup` writes the old root's value onto the
    /// unlinked part once the scene has stood the new group up around it
    /// (`SceneObjectGroup.cs` 4632 in the part overload, which
    /// `SceneGraph.DelinkObjects` calls at 2071 and 2094; the list overload's
    /// 4735 sits inside the commented-out block that runs 4678-4781 and does
    /// not compile), so a delinked solo ages from the group it left and not
    /// from the region's start (Q707). The delink's commits retire the entries
    /// first — [`Self::commit_link`] drops a member's and [`Self::commit_solo`]
    /// the part it installs as a solo's — and the frame writes them back with
    /// the old root's stamp.
    pub(crate) fn carry_rezzed(&self, local_id: u32, ticks: i64) {
        self.runtime().rezzed.insert(local_id, ticks);
    }

    /// `RootPart.Rezzed` for the group `local_id` belongs to. Zero means the
    /// group has not had one.
    #[cfg(test)]
    pub(crate) fn rezzed_for_test(&self, local_id: u32) -> i64 {
        let root = self.root_local(local_id).unwrap_or(local_id);
        self.runtime().rezzed.get(&root).copied().unwrap_or(0)
    }

    /// Writes the `RootPart.Rezzed` entry the production writers would have
    /// written — [`Self::stamp_rezzed`] and the shape-edit stamp write the wall
    /// clock at the rez or the edit — at a tick the test picks, so the
    /// autoreturn sweep tests (Q707) age a box across the `OtherCleanTime`
    /// threshold inside one run instead of waiting out the minutes the pin's
    /// block compares.
    #[cfg(test)]
    pub(crate) fn set_rezzed_for_test(&self, root: u32, ticks: i64) {
        self.runtime().rezzed.insert(root, ticks);
    }

    /// `SceneObjectPart.Expires` for the part `local_id`, in ticks (Q849).
    /// `None` is a part with no deadline: a permanent one, or a temporary one
    /// Ferroan did not stamp.
    pub(crate) fn temp_expiry_ticks(&self, local_id: u32) -> Option<i64> {
        self.runtime().temp_expiry.get(&local_id).copied()
    }

    /// The parts holding a pending temporary deadline that are roots of their
    /// own group (Q849). A linkset member leaves at its root, so this is the
    /// sweep's whole candidate set and not the region's object count; the sort
    /// keeps a pass's deletions in local-id order, the way the pin's entity
    /// order is at least stable within one snapshot.
    ///
    /// Rootness is resolved by [`Self::is_expiry_root`], which asks
    /// [`Self::root_local`] and so reads the runtime layer before the admitted
    /// structure. The pin never has to ask, because `GetEntities()` answers groups
    /// and `CleanTempObjects` tests `obj is SceneObjectGroup` (6015) before it
    /// reads a root part, so a child is not a candidate there in any dress.
    /// Ferroan's candidate list *is* the deadline table, and a flag edit on a
    /// group the region admitted stamps every part it changed
    /// (`note_temporary_expiry`) without putting them in `link_of` — the edit
    /// lands in the posed overlay (`apply_flag_edit`) — so the store has to answer
    /// the question the pin's entity list answers for it. The order is the one
    /// that answers it after a delink: `DelinkFromGroup` builds the new group
    /// around the part (`SceneObjectGroup.cs` 4630-4632) and the pin's pass then
    /// offers that group's root (6024), while a group the region admitted with two
    /// parts holds no `link_of` entry for either until the frame links them, so a
    /// filter reading the admitted structure alone would go on calling a delinked
    /// child a member of the root it left and the box would never expire.
    ///
    /// A member's own entry stays where it is. The sweep's retirement is for a
    /// bit that came off, and dropping a member's deadline here would take away
    /// the figure a later delink inherits: `DelinkFromGroup` builds the new part
    /// with `new(linkPart)` (`SceneObjectGroup.cs` 4630) and the pin copies no
    /// deadline field, so the part carries the `m_expires` it already holds into
    /// the group of one it becomes, where `commit_solo`'s `entry` would otherwise
    /// stamp it a fresh minute.
    pub(crate) fn temp_expiry_roots(&self) -> Vec<u32> {
        let held: Vec<u32> = self.runtime().temp_expiry.keys().copied().collect();
        let mut roots: Vec<u32> = held
            .into_iter()
            .filter(|id| self.is_expiry_root(*id))
            .collect();
        roots.sort_unstable();
        roots
    }

    /// Whether `local_id` is the root of the group it is in now (Q849), as
    /// [`Self::temp_expiry_roots`] reads it.
    ///
    /// [`Self::root_local`] answers it, and its order is the point: the runtime
    /// link map and the runtime solos first, then the admitted structure, and an
    /// id in neither layer is a rezzed prim answering its own id. A delinked part
    /// is in `runtime.parts` and out of `link_of` — `dissolve` takes the member's
    /// entry with it — so it resolves to its own id here however the structure it
    /// was admitted with still reads, which is the reading `root_mesh_flags` and
    /// `root_of_uuid`'s runtime branch take for the same question. Reading the
    /// admitted structure alone — the membership question this replaced — would
    /// leave a child delinked from a startup-loaded group a member of the root it
    /// left for the life of the region: `dissolve` removes no entry the group
    /// never had, the admitted twin still names the old root, and the deadline the
    /// delink handed on would sit in the table with no pass offering it.
    fn is_expiry_root(&self, local_id: u32) -> bool {
        self.root_local(local_id)
            .is_none_or(|root| root == local_id)
    }

    /// Writes `SceneObjectPart.Expires` for a part whose `TemporaryOnRez` bit
    /// turned on: `ResetExpire` (`SceneObjectPart.cs` 2153-2156), the minute
    /// `persist.rs`'s `TICKS_PER_MINUTE` carries added to the wall clock the
    /// rest of this table reads (Q387, Q849).
    ///
    /// The write is unconditional and the guard belongs to the caller: `AddFlag`
    /// tests the bit itself (2158-2170) and [`Self::note_temporary_expiry`]
    /// reproduces that test before calling, so a second call for a bit that is
    /// already on never reaches here. What matters is that this is an `insert`
    /// and not an `entry`: the entry the clear dropped is gone, so a part whose
    /// bit came off and on again is stamped afresh here exactly as the pin's
    /// clear-bit guard re-stamps `ResetExpire` (2160-2166), and a part that never
    /// lost the bit never reaches this at all. The two commit sites above are the
    /// other shape, `entry` and not `insert`, because a delink has no clear-bit
    /// test to run — it inherits the part object and with it the deadline, and
    /// `AddFlag` on a bit that stayed on does not re-stamp.
    pub(crate) fn stamp_temp_expiry(&self, local_id: u32) {
        let mut runtime = self.runtime();
        runtime.temp_expiry.insert(
            local_id,
            viewer_cache::utc_ticks() + crate::persist::TICKS_PER_MINUTE,
        );
    }

    /// Drops a part's deadline. Every site that clears the `TemporaryOnRez` bit
    /// calls this with the part it cleared, so the table holds an entry exactly
    /// while the bit is on: the flag edit (`note_temporary_expiry`), the two
    /// commits (`commit_link`, `commit_solo`), the ground detach and the wear
    /// (`detach_to_ground`, `attach_to_agent`), and the sweep itself, which finds
    /// a bit that came off between two passes. The pin's `RemFlag` (3207-3210)
    /// leaves the stale value and its flag gate is what makes that harmless
    /// (`Scene.cs` 6022); an entry outliving its bit is not harmless here,
    /// because the two commits read it with `entry` and would hand the earlier
    /// period's deadline to a part the link made temporary again (Q849). The
    /// retirement paths call it with their owners as well.
    pub(crate) fn retire_temp_expiry(&self, local_id: u32) {
        self.runtime().temp_expiry.remove(&local_id);
    }

    /// Carries the source's deadline to the duplicate made from it (Q849).
    /// `SceneObjectPart.Copy` (`SceneObjectPart.cs` 2379-2412) is a
    /// `MemberwiseClone` (2384) and so takes `m_expires` (562) with the part;
    /// nothing in `SceneObjectGroup.Copy` (3398-3450) writes a deadline and the
    /// only fields `SceneGraph.DuplicateObject` resets on the copy are the root
    /// `Rezzed` (2202) and `RezzerID` (2203). A source with fifteen seconds left
    /// therefore gives a copy with fifteen seconds left, and one already past its
    /// minute gives a copy the next sweep takes with its source.
    ///
    /// The commit cannot know that by itself: every copy draws a fresh local id
    /// and [`Self::insert_runtime`] stamps the `AddFlag` minute for a part that
    /// arrives with the bit on (5428-5438), which is the right shape for an
    /// arrival and the wrong one for a clone. This overwrites those stamps from
    /// the source's own entries, `copies` and `sources` being
    /// [`crate::link::DuplicatePlan::parts`] and its `sources`, equal in length
    /// and in order — the plan builds the two together, so the `zip` below pairs
    /// every copy with the part it was cloned from.
    ///
    /// A source holding no entry leaves the copy's stamp alone. The pin's
    /// `m_expires` is a `DateTime` a part that was never temporary carries as
    /// its zero, which `Expires <= now` (6024) reads as already past, but the
    /// flag gate above it (6022) keeps such a part off the candidate list and
    /// Ferroan holds no entry for a part whose bit is off; the pin never stores
    /// one either (`SimulationDataService.cs` 72-79, `ArchiveWriteRequest.cs`
    /// 238, the two the candidate-list divergence above cites), so the case is a
    /// permanent source and the copy's own bit and stamp decide for it.
    pub(crate) fn carry_temp_expiry(&self, copies: &[ObjectPart], sources: &[u32]) {
        let mut runtime = self.runtime();
        for (copy, source) in copies.iter().zip(sources) {
            if let Some(expires) = runtime.temp_expiry.get(source).copied() {
                runtime.temp_expiry.insert(copy.local_id, expires);
            }
        }
    }

    /// Writes the deadline the production writers would have written at a tick
    /// the test picks, so the sweep tests (Q849) age a temporary box across its
    /// minute inside one run instead of waiting out the sixty seconds the pin's
    /// `ResetExpire` adds. The seam `set_rezzed_for_test` is for `Rezzed`.
    #[cfg(test)]
    pub(crate) fn set_temp_expiry_for_test(&self, local_id: u32, ticks: i64) {
        self.runtime().temp_expiry.insert(local_id, ticks);
    }

    /// Hide every part of the group whose root has `root_local_id`.
    /// A child id, an unknown id, and a second call return false.
    /// A runtime linkset root or a rezzed prim leaves the runtime set instead;
    /// its admitted-origin members are hidden with it, so the startup entries
    /// do not resurface (Q71).
    ///
    /// Every per-root runtime map is retired here, the attachment registry
    /// included (Q571a). A group that leaves the region must not leave its
    /// `IsAttachment` mark behind: local ids come from one region-wide
    /// allocator (`frame.rs` `LocalIds`), so an entry outliving its group would
    /// mark the next group handed that id as an attachment. The middle branch —
    /// a root in neither `runtime.parts` nor `by_local_id` — needs no entry of
    /// its own: the writer's gate is [`Self::parts_of`], which resolves neither,
    /// so no mark can exist for an id that reaches it.
    pub(crate) fn remove_group(&self, root_local_id: u32) -> bool {
        let _recount = PhysicalRecount(&self.physical_parts);
        {
            let mut runtime = self.runtime();
            if runtime.parts.contains_key(&root_local_id) {
                // A member is not a root: its linkset leaves at the root.
                if runtime
                    .link_of
                    .get(&root_local_id)
                    .is_some_and(|root| *root != root_local_id)
                {
                    return false;
                }
                let members: Vec<u32> = runtime
                    .link_order
                    .get(&root_local_id)
                    .cloned()
                    .unwrap_or_else(|| vec![root_local_id]);
                let mut overrides = self.actor_overrides();
                for id in &members {
                    if self.by_local_id.contains_key(id) {
                        self.removed
                            .lock()
                            .unwrap_or_else(|poison| poison.into_inner())
                            .insert(*id);
                    }
                    runtime.changed.remove(id);
                    runtime.dirty.remove(id);
                    runtime.windows.remove(id);
                    runtime.rezzed.remove(id);
                    runtime.temp_expiry.remove(id);
                    runtime.link_meta.remove(id);
                    runtime.from_item_zeroed.remove(id);
                    // Beside the cleared id, the one the attach's inventory copy
                    // set (Q512): the same reason, an id never reused.
                    runtime.from_item_named.remove(id);
                    runtime.text.remove(id);
                    runtime.sale.remove(id);
                    runtime.keyframe.remove(id);
                    runtime.vehicle.remove(id);
                    runtime.sound_radius.remove(id);
                    // Q474: the damage overlay retires with the rest, beside
                    // the two above it.
                    runtime.damage.remove(id);
                    // Q504: the spin overlay with it.
                    runtime.omega.remove(id);
                    runtime.sound_flags.remove(id);
                    runtime.sound_queueing.remove(id);
                    runtime.selected.remove(id);
                    runtime.posed.remove(id);
                    runtime.anims.remove(id);
                    runtime.look_at.remove(id);
                    runtime.targets.remove(id);
                    runtime.move_state.remove(id);
                    runtime.hover_state.remove(id);
                    runtime.buoyancy.remove(id);
                    runtime.last_touch.remove(id);
                    runtime.script_forces.remove(id);
                    runtime.linkset.remove(id);
                    runtime.link_of.remove(id);
                    runtime.attachments.remove(id);
                    runtime.collision_parts.remove(id);
                    overrides.forget(*id);
                }
                runtime.collision_groups.remove(&root_local_id);
                runtime.link_order.remove(&root_local_id);
                for id in &members {
                    runtime.parts.remove(id);
                }
                mark_physics_dirty(
                    &mut runtime.physics_dirty,
                    root_local_id,
                    PhysicsDirty::Flags,
                );
                return true;
            }
        }
        let Some(&index) = self.by_local_id.get(&root_local_id) else {
            let mut runtime = self.runtime();
            runtime.changed.remove(&root_local_id);
            runtime.dirty.remove(&root_local_id);
            runtime.windows.remove(&root_local_id);
            runtime.rezzed.remove(&root_local_id);
            runtime.temp_expiry.remove(&root_local_id);
            runtime.link_meta.remove(&root_local_id);
            runtime.anims.remove(&root_local_id);
            runtime.collision_parts.remove(&root_local_id);
            runtime.collision_groups.remove(&root_local_id);
            runtime.look_at.remove(&root_local_id);
            runtime.targets.remove(&root_local_id);
            runtime.move_state.remove(&root_local_id);
            runtime.hover_state.remove(&root_local_id);
            runtime.buoyancy.remove(&root_local_id);
            runtime.last_touch.remove(&root_local_id);
            runtime.script_forces.remove(&root_local_id);
            runtime.linkset.remove(&root_local_id);
            self.actor_overrides().forget(root_local_id);
            let removed = runtime.parts.remove(&root_local_id).is_some();
            if removed {
                mark_physics_dirty(
                    &mut runtime.physics_dirty,
                    root_local_id,
                    PhysicsDirty::Flags,
                );
            }
            return removed;
        };
        if self.parts[index].part != 0 {
            return false;
        }
        let group = self.parts[index].group;
        // The group's members come from the span admission built for it, the
        // contiguous run `group_spans` (2490-2529) leaves, and not from a walk of
        // every admitted part (Q849). One frame's sweep deletes its due groups one
        // after another, so a walk per group made the step quadratic in the
        // region: a thousand expired solos in a hundred-thousand-part region cost
        // a hundred million part visits for this alone. The run *is* the set of
        // entries whose group matches, in the order the walk found them, so the
        // ids and their order are the walk's — `cull_group_at` above reads the
        // same run for the same question. A `None` span is a group whose admitted
        // parts are empty or whose index is out of range, and both made the walk
        // below index out of range too; the answer here is the false the rest of
        // this function gives a group that is not there.
        let Some(span) = self.spans.get(group).and_then(Option::as_ref) else {
            return false;
        };
        let ids: Vec<u32> = self.parts[span.start..span.start + span.len]
            .iter()
            .map(|prepared| self.groups[group].parts[prepared.part].local_id)
            .collect();
        let mut removed = self
            .removed
            .lock()
            .unwrap_or_else(|poison| poison.into_inner());
        if removed.contains(&root_local_id) {
            return false;
        }
        removed.extend(ids.iter().copied());
        drop(removed);
        {
            let mut overrides = self.actor_overrides();
            for id in &ids {
                overrides.forget(*id);
            }
        }
        let mut runtime = self.runtime();
        for id in ids {
            runtime.posed.remove(&id);
            runtime.anims.remove(&id);
            runtime.look_at.remove(&id);
            runtime.targets.remove(&id);
            runtime.move_state.remove(&id);
            runtime.hover_state.remove(&id);
            runtime.buoyancy.remove(&id);
            runtime.last_touch.remove(&id);
            runtime.script_forces.remove(&id);
            runtime.linkset.remove(&id);
            runtime.attachments.remove(&id);
            // Q474: this admitted-only path retires the damage overlay too.
            // The local ids come from one region-wide allocator, so an entry
            // left here would answer for the next part to take the id; the
            // overlays above are retired on the paths that drop a runtime
            // part, and this one does not drop any, so nothing else rides here.
            runtime.damage.remove(&id);
            // Q504: the spin overlay is retired on this path too, for the same
            // reason — a reused local id must not read a spin the new part
            // never took, and the pin's weak table drops the entry with the prim.
            runtime.omega.remove(&id);
            runtime.collision_parts.remove(&id);
            // Q849: the deadline retires here on the same argument the damage
            // overlay above is retired on. This path drops no runtime part, so a
            // group that arrived from the store and was marked temporary in this
            // session holds an entry with no runtime row behind it, and the local
            // ids come from one region-wide allocator: an entry left here would
            // answer for the next part to take the id and sweep it a minute after
            // it arrived.
            runtime.temp_expiry.remove(&id);
        }
        runtime.collision_groups.remove(&root_local_id);
        runtime.dirty.remove(&root_local_id);
        runtime.windows.remove(&root_local_id);
        runtime.rezzed.remove(&root_local_id);
        // The admitted root's cleared item id leaves with the group (Q571d), and
        // so does the one its attach's inventory copy set (Q512).
        runtime.from_item_zeroed.remove(&root_local_id);
        runtime.from_item_named.remove(&root_local_id);
        mark_physics_dirty(
            &mut runtime.physics_dirty,
            root_local_id,
            PhysicsDirty::Flags,
        );
        true
    }

    /// Every live root the region holds, sorted by local id: the stored spans
    /// that are not hidden and not already in the runtime layer, plus the
    /// runtime layer's roots. An admitted group merged into a runtime linkset or
    /// delinked leaves at its root; a runtime linkset member is not a root, and
    /// its linkset syncs once at the root (Q71).
    ///
    /// This is the walk `Scene.DeleteAllSceneObjects` runs over
    /// `Entities.GetEntities()` (`Scene.cs` 2890 at Pin10): the pin holds one
    /// entity per group whether the group arrived from the store —
    /// `LoadPrimsFromStorage` (`Scene.cs` 2466-2487) hands every row it read to
    /// `AddRestoredSceneObject(group, true, true)` at 2477, which reaches
    /// `Entities.Add` at `SceneGraph.cs` 501 — or was added at runtime, so its
    /// clear reaches an admitted group and not only a live one.
    /// [`Self::runtime_roots`] answers the runtime layer alone, and a caller
    /// that wants the scene's objects rather than its runtime parts must not
    /// read those (Q219b).
    pub(crate) fn live_roots(&self) -> Vec<u32> {
        let runtime = self.runtime();
        let mut roots: Vec<u32> = self
            .spans
            .iter()
            .flatten()
            .map(|span| span.root_local_id)
            .filter(|root| !self.hidden(*root))
            .filter(|root| !runtime.parts.contains_key(root))
            .collect();
        roots.extend(
            runtime
                .parts
                .keys()
                .copied()
                .filter(|id| runtime.link_of.get(id).is_none_or(|root| *root == *id)),
        );
        roots.sort_unstable();
        roots
    }

    /// Every live root, for the frame's first physics sync. The enumeration is
    /// [`Self::live_roots`], which answers the same set the clear's walk over
    /// `Entities` does; this is that set under the name the sync reads it by, so
    /// the two doors cannot drift apart into one seeing a root the other does
    /// not (Q71, Q219b).
    pub(crate) fn physics_roots(&self) -> Vec<u32> {
        self.live_roots()
    }

    /// Roots edited, rezzed or removed since the last call, each with the reason
    /// it was marked ([`PhysicsDirty`]) and in local-id order, as the `BTreeMap`
    /// the set was. The frame's sync reads the reason to decide whether a root it
    /// is placing for the first time is given the stored pair; every other reader
    /// takes the roots and drops it.
    pub(crate) fn take_physics_dirty(&self) -> Vec<(u32, PhysicsDirty)> {
        std::mem::take(&mut self.runtime().physics_dirty)
            .into_iter()
            .collect()
    }

    /// The region-scene bodies for the live group whose root is `root`, as
    /// `SceneObjectGroup.ApplyPhysics` would make them now. A removed or
    /// unknown root has none.
    pub(crate) fn physics_prims(&self, root: u32) -> Vec<ferroan_physics::ScenePrim> {
        if self.hidden(root) {
            return Vec::new();
        }
        // A worn group has no `PhysActor` to simulate: `AttachToAgent` removes
        // one from every part that has it (`AttachmentsModule.cs` 1138–1142 at
        // Pin10 `7dbaf74dd6`) and the detach puts it back with `ApplyPhysics`
        // (882), which is the mark `detach_to_ground` leaves after
        // `clear_attachment` lifted the registry entry this reads. So the sync's
        // next pass over a rooted mark finds no prims here and removes the
        // bodies the group had, which is what 1138–1142 asks for and what a
        // frame that kept simulating a HUD would not do (Q571c).
        if self.is_attachment(root) {
            return Vec::new();
        }
        let collidable = self.collidable_prims;
        {
            // The runtime set is the authority for the ids it holds: a runtime
            // linkset root builds the prims of every member against the live
            // root, as the admitted branch does, and a member id resolves to
            // its linkset (Q71). A solo is its own only prim.
            let runtime = self.runtime();
            if runtime.parts.contains_key(&root) {
                let root_id = runtime.link_of.get(&root).copied().unwrap_or(root);
                let Some(root_prim) = runtime.parts.get(&root_id) else {
                    return Vec::new();
                };
                let members: Vec<u32> = runtime
                    .link_order
                    .get(&root_id)
                    .cloned()
                    .unwrap_or_else(|| vec![root_id]);
                // Q466a: the root's stored buoyancy, every member's actor
                // taking it at placement as the pin's creation reads the
                // root's getter (the comment on `scene_prim`'s dynamics).
                let buoyancy = runtime.buoyancy.get(&root_id).copied().unwrap_or(0.0);
                return members
                    .iter()
                    .filter_map(|id| runtime.parts.get(id))
                    .filter_map(|member| {
                        scene_prim(&member.part, &root_prim.part, collidable, buoyancy)
                    })
                    .collect();
            }
        }
        if let Some(&index) = self.by_local_id.get(&root) {
            let group = &self.groups[self.parts[index].group];
            let (posed, buoyancy) = {
                let runtime = self.runtime();
                let posed = group
                    .parts
                    .iter()
                    .map(|part| {
                        runtime
                            .posed
                            .get(&part.local_id)
                            .map(|posed| Arc::clone(&posed.part))
                    })
                    .collect::<Vec<_>>();
                // Q466a: the root's stored buoyancy, as the runtime branch
                // reads it.
                let buoyancy = runtime.buoyancy.get(&root).copied().unwrap_or(0.0);
                (posed, buoyancy)
            };
            let live: Vec<&ObjectPart> = group
                .parts
                .iter()
                .zip(&posed)
                .map(|(part, posed)| posed.as_deref().unwrap_or(part))
                .collect();
            let Some(root_part) = live.first().copied() else {
                return Vec::new();
            };
            return live
                .iter()
                .filter_map(|part| scene_prim(part, root_part, collidable, buoyancy))
                .collect();
        }
        Vec::new()
    }

    /// Whether the region places a physics actor for the part at `local_id` —
    /// the pin's `PhysActor != null`, which is what the six drive calls read:
    /// the root's in `MoveToTarget` and `StopMoveToTarget`
    /// (`SceneObjectGroup.cs` 3679-3680 and 3713-3714) and in
    /// `SetHoverHeight` (3876-3878), and the calling part's in the hover
    /// trio's LSL bodies (`LSLSystemAPI.cs` 2408, 2417 and 2424).
    ///
    /// The test is the admission one [`Self::physics_prims`] runs, not the
    /// part's own `PrimFlags.Physics` bit. `ApplyPhysics` hands every part of
    /// a linkset the ROOT's effective flags (`SceneObjectGroup.cs`
    /// 3163-3178, over `GetEffectiveObjectFlags` at `SceneObjectPart.cs`
    /// 2645-2651), and a part that is neither phantom nor physical still
    /// receives an actor — `AddToPhysics` with `isPhysical` false
    /// (`SceneObjectPart.cs` 2350-2366) — so a plain box whose Physics bit is
    /// clear holds one, and the bit is the dynamic flag rather than the
    /// actor. What does hold no actor: a child stored with no shape type
    /// (2342-2348), a worn group's parts (`IsAttachmentCheckFull`), a phantom
    /// part that is not physical and does not detect volume (2357-2366), and
    /// every part of a region whose collidable prims are off.
    pub(crate) fn holds_actor(&self, local_id: u32) -> bool {
        if self.hidden(local_id) {
            return false;
        }
        let collidable = self.collidable_prims;
        // `IsAttachmentCheckFull`, as the placement reads it.
        let attachment = |root: &ObjectPart| root.shape.pcode == 9 && root.shape.state != 0;
        {
            let runtime = self.runtime();
            if let Some(member) = runtime.parts.get(&local_id) {
                // A member resolves to its linkset's root and is read against
                // that root, as [`Self::physics_prims`] walks it (Q71).
                let root_id = runtime.link_of.get(&local_id).copied().unwrap_or(local_id);
                let Some(root) = runtime.parts.get(&root_id) else {
                    return false;
                };
                return actor_clamps_scale(
                    &member.part,
                    local_id == root_id,
                    root.part.flags,
                    attachment(&root.part),
                    collidable,
                );
            }
        }
        let Some(&index) = self.by_local_id.get(&local_id) else {
            return false;
        };
        let group = &self.groups[self.parts[index].group];
        let (Some(root), Some(part)) = (
            group.parts.first(),
            group.parts.iter().find(|part| part.local_id == local_id),
        ) else {
            return false;
        };
        // The posed overlay the placement reads, when one exists.
        let runtime = self.runtime();
        let rooted = runtime
            .posed
            .get(&root.local_id)
            .map(|posed| Arc::as_ref(&posed.part))
            .unwrap_or(root);
        let member = runtime
            .posed
            .get(&part.local_id)
            .map(|posed| Arc::as_ref(&posed.part))
            .unwrap_or(part);
        actor_clamps_scale(
            member,
            member.local_id == rooted.local_id,
            rooted.flags,
            attachment(rooted),
            collidable,
        )
    }

    /// World poses for the geometric rez ray. Hidden parts are skipped.
    /// Runtime prims pose against their linkset root; a stored part shadowed
    /// by the runtime set poses there instead. A stored part that has been
    /// moved uses its posed overlay. The arcs are cloned under the runtime
    /// lock, and that lock is dropped before the stored walk.
    pub(crate) fn trace_parts(&self) -> Vec<crate::obb::TracePart> {
        let hidden = self
            .removed
            .lock()
            .unwrap_or_else(|poison| poison.into_inner())
            .clone();
        let mut out = Vec::with_capacity(self.parts.len());
        let (posed, shadowed) = {
            let runtime = self.runtime();
            out.reserve(runtime.parts.len());
            for (id, prim) in &runtime.parts {
                // A runtime linkset member poses against its live root (Q71).
                let root_id = runtime.link_of.get(id).copied().unwrap_or(*id);
                let root = if root_id == *id {
                    &prim.part
                } else {
                    runtime.parts.get(&root_id).map_or(&prim.part, |r| &r.part)
                };
                out.push(pose_of(&prim.part, root));
            }
            let posed = runtime
                .posed
                .iter()
                .map(|(id, posed)| (*id, Arc::clone(&posed.part)))
                .collect::<HashMap<_, _>>();
            let shadowed = runtime.parts.keys().copied().collect::<HashSet<_>>();
            (posed, shadowed)
        };
        for group in self.groups.iter() {
            let Some(root) = group.parts.first() else {
                continue;
            };
            let root_part = posed.get(&root.local_id).map(Arc::as_ref).unwrap_or(root);
            for part in &group.parts {
                if hidden.contains(&part.local_id) || shadowed.contains(&part.local_id) {
                    // A shadowed part posed through the runtime set above.
                    continue;
                }
                let part_ref = posed.get(&part.local_id).map(Arc::as_ref).unwrap_or(part);
                out.push(pose_of(part_ref, root_part));
            }
        }
        out
    }

    /// Every part the scene holds, as the map tile's prim pass reads them
    /// (Q675, P5.59): [`ferroan_modules::Prim`] per part, in the scene's own
    /// order.
    ///
    /// The walk is [`Self::trace_parts`]'s — a hidden part and a shadowed
    /// runtime member stay out, a moved stored part poses through its overlay
    /// and a runtime linkset member poses against its live root — because the
    /// pin's walk enumerates `whichScene.GetEntities()` (`MapImageModule.cs`
    /// 288, inside `DrawObjectVolume` 282–631), skips anything that is not a
    /// `SceneObjectGroup` (300) and then loops the group's parts (305); a part
    /// this scene holds is one of those groups' parts. The method has no
    /// deleted, attachment or phantom test of its own — unlike the pin's
    /// `GetSceneObjectGroups` walks, which skip a deleted, attachment or
    /// phantom group — and this adds none, so an attached part is drawn on
    /// both sides or on neither. The pin's `part.Shape == null` skip (322) has
    /// nothing to skip either: every [`crate::objects::ObjectPart`] carries a
    /// shape.
    ///
    /// The six fields are the ones `DrawObjectVolume` reads per part:
    /// `LocalId` (557–558, the two z-sort lists), `GetWorldPosition` (365) and
    /// `GetWorldRotation` (397), through [`pose_of`] and `obb::world_pose`,
    /// `Shape.Scale` (the one-metre test at 311 and the read into the draw at
    /// 390), `Shape.PCode` (325, and the only read of it: the tree, new-tree
    /// and grass skip) and `Shape.Textures.DefaultTexture.RGBA` (330, 332 and
    /// 335). The texture is the parsed default face of the part's stored entry,
    /// read the way [`Self::part_texture`] reads it, so a short buffer is
    /// [`crate::prim_appearance::parsed_entry`]'s documented zero texture and
    /// not a null default face: every stored part carries a colour, and the
    /// `None` the pass honours as the pin's null texture skip at 332–333 is an
    /// input a stored `Vec<u8>` — never null — cannot express.
    ///
    /// The list is bounded by the scene itself — the stored groups and the
    /// runtime parts are what a region load and a rez between two refreshes
    /// leave — and [`crate::prim_pass`] refuses one past
    /// `maptile.prim-count` rather than this method capping it: a cap here
    /// would drop parts from the tile silently, where the pass's refusal is
    /// the reported one.
    pub(crate) fn map_prims(&self) -> Vec<ferroan_modules::Prim> {
        let hidden = self
            .removed
            .lock()
            .unwrap_or_else(|poison| poison.into_inner())
            .clone();
        let mut out = Vec::with_capacity(self.parts.len());
        let (posed, shadowed) = {
            let runtime = self.runtime();
            out.reserve(runtime.parts.len());
            for (id, prim) in &runtime.parts {
                // A runtime linkset member poses against its live root (Q71).
                let root_id = runtime.link_of.get(id).copied().unwrap_or(*id);
                let root = if root_id == *id {
                    &prim.part
                } else {
                    runtime.parts.get(&root_id).map_or(&prim.part, |r| &r.part)
                };
                out.push(map_prim(&prim.part, root));
            }
            let posed = runtime
                .posed
                .iter()
                .map(|(id, posed)| (*id, Arc::clone(&posed.part)))
                .collect::<HashMap<_, _>>();
            let shadowed = runtime.parts.keys().copied().collect::<HashSet<_>>();
            (posed, shadowed)
        };
        for group in self.groups.iter() {
            let Some(root) = group.parts.first() else {
                continue;
            };
            let root_part = posed.get(&root.local_id).map(Arc::as_ref).unwrap_or(root);
            for part in &group.parts {
                if hidden.contains(&part.local_id) || shadowed.contains(&part.local_id) {
                    // A shadowed part posed through the runtime set above.
                    continue;
                }
                let part_ref = posed.get(&part.local_id).map(Arc::as_ref).unwrap_or(part);
                out.push(map_prim(part_ref, root_part));
            }
        }
        out
    }

    /// World poses per group for the follow path's sight test
    /// (`SomethingBetween`, `BotManager.cs` 1247–1261, Q634): the pin walks
    /// `scene.GetSceneObjectGroups()`, skips a deleted, attachment or phantom
    /// group (`SceneObjectGroup.IsDeleted` and its two flags), and asks each
    /// group for its closest part hit (`SceneObjectGroup.TestIntersection`,
    /// `SceneObjectGroup.cs` 2415–2460, no distance bound of its own). The
    /// walk mirrors [`Self::trace_parts`] — hidden parts and shadowed runtime
    /// members stay out, a moved stored part poses through its overlay — but
    /// keeps the parts per group, so the closest-hit rule holds inside each
    /// group and a low part nearer than a tall one behind it is the hit the
    /// pin's group answers. A group whose root is removed or phantom is
    /// skipped whole, as the pin's two group flags skip it, and the runtime
    /// pass reads the same root-level rule: a hidden member stays out of its
    /// group and a hidden child never drops the root's live group. Ferroan
    /// holds no attachment — every `describe` answers false (docs/found/Q629.md)
    /// — so `sog.IsAttachment` has nothing to skip here.
    pub(crate) fn sight_groups(&self) -> Vec<Vec<crate::obb::TracePart>> {
        let hidden = self
            .removed
            .lock()
            .unwrap_or_else(|poison| poison.into_inner())
            .clone();
        let mut out = Vec::new();
        let (posed, shadowed) = {
            let runtime = self.runtime();
            // A runtime linkset is one group under its root and a solo prim a
            // group of one, as `trace_parts` resolves each part's root.
            let mut by_root: HashMap<u32, Vec<crate::obb::TracePart>> = HashMap::new();
            let mut group_root: HashMap<u32, (bool, bool)> = HashMap::new();
            for (id, prim) in &runtime.parts {
                let root_id = runtime.link_of.get(id).copied().unwrap_or(*id);
                let root = if root_id == *id {
                    &prim.part
                } else {
                    runtime.parts.get(&root_id).map_or(&prim.part, |r| &r.part)
                };
                let entry = group_root.entry(root_id).or_default();
                if root_id == *id {
                    entry.0 |= hidden.contains(id);
                }
                entry.1 = root.flags & PHANTOM != 0;
                if hidden.contains(id) {
                    // A hidden member stays out of its group and a hidden
                    // child never drops the group: the skip reads the root's
                    // own flags, as the pin's two group flags do and as the
                    // stored walk below reads them.
                    continue;
                }
                by_root
                    .entry(root_id)
                    .or_default()
                    .push(pose_of(&prim.part, root));
            }
            let posed = runtime
                .posed
                .iter()
                .map(|(id, posed)| (*id, Arc::clone(&posed.part)))
                .collect::<HashMap<_, _>>();
            let shadowed = runtime.parts.keys().copied().collect::<HashSet<_>>();
            for (root_id, parts) in by_root {
                let (removed, phantom) = group_root[&root_id];
                if !removed && !phantom {
                    out.push(parts);
                }
            }
            (posed, shadowed)
        };
        for group in self.groups.iter() {
            let Some(root) = group.parts.first() else {
                continue;
            };
            if hidden.contains(&root.local_id) || root.flags & PHANTOM != 0 {
                continue;
            }
            let root_part = posed.get(&root.local_id).map(Arc::as_ref).unwrap_or(root);
            let mut parts = Vec::with_capacity(group.parts.len());
            for part in &group.parts {
                if hidden.contains(&part.local_id) || shadowed.contains(&part.local_id) {
                    // A shadowed part posed through the runtime set above.
                    continue;
                }
                let part_ref = posed.get(&part.local_id).map(Arc::as_ref).unwrap_or(part);
                parts.push(pose_of(part_ref, root_part));
            }
            out.push(parts);
        }
        out
    }

    /// World pose of one part, when the scene still has it. A moved stored
    /// part uses the posed overlay, including its root.
    pub(crate) fn trace_of(&self, uuid: Uuid) -> Option<crate::obb::TracePart> {
        if uuid.is_nil() {
            return None;
        }
        if let Some(local_id) = self.by_uuid.get(&uuid).copied() {
            if self.hidden(local_id) {
                return None;
            }
            {
                // A runtime linkset member or solo poses against its live root
                // (Q71).
                let runtime = self.runtime();
                if let Some(prim) = runtime.parts.get(&local_id) {
                    let root_id = runtime.link_of.get(&local_id).copied().unwrap_or(local_id);
                    let root = runtime
                        .parts
                        .get(&root_id)
                        .map_or(&prim.part, |root| &root.part);
                    return Some(pose_of(&prim.part, root));
                }
            }
            let &index = self.by_local_id.get(&local_id)?;
            let entry = &self.parts[index];
            let group = &self.groups[entry.group];
            let root_id = group.parts[0].local_id;
            let runtime = self.runtime();
            let posed_part = runtime
                .posed
                .get(&local_id)
                .map(|posed| Arc::clone(&posed.part));
            let posed_root = runtime
                .posed
                .get(&root_id)
                .map(|posed| Arc::clone(&posed.part));
            drop(runtime);
            let part = posed_part.as_deref().unwrap_or(&group.parts[entry.part]);
            let root = posed_root.as_deref().unwrap_or(&group.parts[0]);
            return Some(pose_of(part, root));
        }
        let runtime = self.runtime();
        let prim = runtime.parts.values().find(|prim| prim.part.uuid == uuid)?;
        let root_id = runtime
            .link_of
            .get(&prim.part.local_id)
            .copied()
            .unwrap_or(prim.part.local_id);
        let root = runtime
            .parts
            .get(&root_id)
            .map_or(&prim.part, |root| &root.part);
        Some(pose_of(&prim.part, root))
    }

    /// `ParentGroup.AttachmentPoint`: the seated point when the registry holds
    /// one, else the root's shape state, for every part. Only those are read.
    /// The part is not cloned. The registry answers first because
    /// [`Self::set_attachment`] writes it for every root but the state byte
    /// only for a runtime root, and the pin's getter reads `m_rootPart.Shape
    /// .State` (`SceneObjectGroup.cs` 448–451) — the byte the pin's setter
    /// wrote on a mutable part (453–457), so the two agree there and the
    /// registry is Ferroan's mutable half for an admitted root. An unseated
    /// root keeps reading its byte, as the pin's getter does for every group,
    /// worn or not. (Q571a)
    pub(crate) fn attachment_point(&self, local_id: u32) -> u8 {
        if self.hidden(local_id) {
            return 0;
        }
        {
            // A runtime linkset member or solo: its root's entry, else the
            // root's live shape state (Q71).
            let runtime = self.runtime();
            let root_local = match runtime.link_of.get(&local_id) {
                Some(&root) => Some(root),
                None if runtime.parts.contains_key(&local_id) => Some(local_id),
                None => None,
            };
            if let Some(root_local) = root_local {
                if let Some(&point) = runtime.attachments.get(&root_local) {
                    return point;
                }
                if let Some(prim) = runtime.parts.get(&root_local) {
                    return prim.part.shape.state;
                }
            }
        }
        if let Some(&index) = self.by_local_id.get(&local_id) {
            let Some(entry) = self.parts.get(index) else {
                return 0;
            };
            let Some(root_local) = self
                .groups
                .get(entry.group)
                .and_then(|group| group.parts.first())
                .map(|root| root.local_id)
            else {
                return 0;
            };
            {
                let runtime = self.runtime();
                if let Some(&point) = runtime.attachments.get(&root_local) {
                    return point;
                }
                if let Some(posed) = runtime.posed.get(&root_local) {
                    return posed.part.shape.state;
                }
            }
            return self
                .by_local_id
                .get(&root_local)
                .and_then(|root_index| self.parts.get(*root_index))
                .map(|root| root.snapshot.shape.state)
                .unwrap_or(0);
        }
        self.runtime()
            .parts
            .get(&local_id)
            .map(|prim| prim.part.shape.state)
            .unwrap_or(0)
    }

    /// `SceneObjectGroup.IsAttachment` (`m_isAttachment`,
    /// `SceneObjectGroup.cs` 319–331) for the group that contains `local_id`.
    /// The presence-side list (`ScenePresence.m_attachments`) answers for a
    /// presence; this answers for the group, an admitted one included, which a
    /// presence query cannot see (Q571a). A member resolves to its root, the
    /// only part the C# setter writes.
    pub(crate) fn is_attachment(&self, local_id: u32) -> bool {
        let root = self.root_local(local_id).unwrap_or(local_id);
        self.runtime().attachments.contains_key(&root)
    }

    /// [`Self::is_attachment`] and the group's [`Attachment`], as one read: the
    /// registry entry the root holds, or `None` when the group is not an
    /// attachment. Both halves of the pair the pin's `AttachmentPoint` setter
    /// writes live in that one entry (`SceneObjectGroup.cs` 453–457), and
    /// `FromItemID` comes from [`Self::group_meta`], the one reader of it, so a
    /// block built here carries the same fact a block built from
    /// [`Self::is_attachment`] would have permissioned on (Q571c).
    pub(crate) fn attachment(&self, local_id: u32) -> Option<crate::prim_update::Attachment> {
        let root = self.root_local(local_id).unwrap_or(local_id);
        let point = self.runtime().attachments.get(&root).copied()?;
        Some(crate::prim_update::Attachment {
            point,
            from_item: self.group_meta(root).0,
        })
    }

    /// `SceneObjectGroup.IsAttachmentCheckFull()` (816–820): the group flag, or
    /// the stored primitive shape test `PCode == Primitive && State != 0`. The
    /// shape half is what admission and the compressed block already compute;
    /// the flag half is the registry, so a non-primitive attachment is caught
    /// too (Q571a).
    #[cfg_attr(not(test), allow(dead_code))]
    pub(crate) fn attachment_check_full(&self, local_id: u32) -> bool {
        if self.is_attachment(local_id) {
            return true;
        }
        let root = self.root_local(local_id).unwrap_or(local_id);
        self.parts_of(root)
            .is_some_and(|(part, _)| part.shape.pcode == 9 && part.shape.state != 0)
    }

    /// The group-side half of the attach writer: mark `root` an attachment at
    /// `point` — the registry every reader queries and
    /// [`Self::attachment_point`] answers the seated point from — and — when
    /// the root is a live runtime prim — write that same point into its
    /// one-byte `Shape.State`. Those two are the `AttachmentPoint` setter's
    /// whole body (`SceneObjectGroup.cs` 453–457). The pin's getter reads that
    /// byte off a mutable part, where the setter always wrote it; an admitted
    /// root's stored byte is immutable here, so the registry is the one source
    /// of the seated point for every root, and the byte is what an unseated
    /// root reads back.
    ///
    /// Both halves then rebuild the group's cached update blocks with the live
    /// fact ([`Self::revise_attachment_blocks`]): the permission word every
    /// part's block carries comes from `IsAttachment` (`PermissionsModule.cs`
    /// 961 and 1014 return 0 for a worn group that is not the viewer's), and
    /// the root's `State` byte changed with the seat — a runtime root's live
    /// byte is rewritten here, and an admitted root's block is revised from a
    /// clone carrying the registry's point, its stored byte being immutable —
    /// so the next full update — which the pin schedules at `AttachToAgent`
    /// 1175, and P2.13c's attach path schedules here — must not carry the
    /// world prim's word or the old byte.
    ///
    /// The attach's other field writes are **not** this part's: the parent,
    /// `AttachedPos`, the group position, `AttachedAvatar` and the experience id
    /// are `AttachToAgent`'s (`AttachmentsModule.cs` 1144–1150, P2.13c), the
    /// full-update schedule is 1175's, and `LastAttachPoint` is the *detach's*
    /// save (863), read by the attach point-resolution chain at 637–668
    /// (P2.13c/d). An admitted root is immutable here, so the registry and the
    /// presence list carry the fact and the pose lands with P2.13c.
    ///
    /// `Scene::add_attachment` is the one caller, and the bound is one id,
    /// `region.attachments` (38 per presence); P2.13c adds the refusal. A
    /// deleted group's entry is retired with it: [`Self::remove_group`] drops
    /// every per-root runtime map, this one included (Q571a). The wearer-logout
    /// half is not here and cannot be: the pin lifts the list only inside
    /// `DeRezAttachments` (`AttachmentsModule.cs` 546, whose
    /// `sp.ClearAttachments()` is at 572) and `DeleteAttachmentsFromScene`
    /// (576, at 591), and each deletes the groups in the same call, so lifting
    /// the marks alone would leave attachment groups in the region that no
    /// longer reports itself as one. Those two are wired at `Scene.cs` 4083 and
    /// `ScenePresence.cs` 7590 and 7626, which are P2.13c's detach and P2.13f's
    /// logout derez. Recorded in `docs/found/Q571a.md`. The writer has had a
    /// production caller since Q571c: `Scene::attach_to_agent`
    /// (`frame/scene_attachments.rs`) writes the point 1146's
    /// `so.AttachmentPoint = attachmentpoint` writes, through
    /// [`Self::set_attachment`] rather than through the byte alone, so the
    /// registry and the state byte move together as the pin's setter moves them.
    /// Clearing is [`Self::clear_attachment`], and that one stays test-only
    /// until P2.13f's logout derez lands. (Q571a)
    pub(crate) fn set_attachment(&self, root: u32, point: u8) {
        {
            let mut runtime = self.runtime();
            runtime.attachments.insert(root, point);
            if let Some(prim) = runtime.parts.get_mut(&root) {
                prim.part.shape.state = point;
            }
        }
        // The guard above is dropped first: the rebuild reads views and the
        // fact through locks that are not reentrant (Q571a).
        self.revise_attachment_blocks(root);
    }

    /// Lift an attachment mark and undo the point byte [`Self::set_attachment`]
    /// wrote, as `AttachmentPoint = 0` does (`SceneObjectGroup.cs` 453–457) and
    /// `ClearPartAttachmentData` (476–490) completes. The physics, inventory,
    /// parcel and `AttachedPos` halves of a detach are P2.13d's, and
    /// `ClearPartAttachmentData` zeroes every part's state byte where this
    /// zeroes only the root's, matching what `set_attachment` wrote. The
    /// registry is the group-side half of `ScenePresence.m_attachments`, and
    /// the lift rebuilds the group's cached blocks the way the seat does, so
    /// the next full update carries the world prim's permission word and the
    /// zeroed byte again. (Q571a)
    #[cfg_attr(not(test), allow(dead_code))]
    pub(crate) fn clear_attachment(&self, root: u32) {
        {
            let mut runtime = self.runtime();
            runtime.attachments.remove(&root);
            if let Some(prim) = runtime.parts.get_mut(&root) {
                prim.part.shape.state = 0;
            }
        }
        self.revise_attachment_blocks(root);
    }

    /// `SceneObjectGroup.ClearPartAttachmentData` (476–490) whole — 478's
    /// `AttachmentPoint = 0` leg over the root, and 488–489's every-part clear
    /// behind the tree skip at 480–484 — together with the four writes the
    /// ground detach makes to the group around it (`AttachmentsModule.cs` 863,
    /// 873, 874 and 880): one edit pass over those five, which land inside one
    /// lock with no read between them.
    /// The 882 dirty mark the door raises after the pass is not one of the
    /// five; the caller's account of the door counts it, and so counts six.
    ///
    /// `point` is the attachment point the root carried before the lift, which
    /// the pin saves into `RootPart.Shape.LastAttachPoint` (863) from
    /// `so.AttachmentPoint`, the root's `Shape.State` (445–451), before
    /// `ClearPartAttachmentData` zeroes it. `pos` is the absolute position the
    /// 874 write takes, which the group's `AbsolutePosition` setter lands as
    /// `m_rootPart.GroupPosition` (975); Ferroan derives every child's
    /// absolute position from the root's `group_position` turned against its
    /// own `offset` ([`absolute_position`], 239–255), so the root's write IS
    /// the setter's per-child restuff (977–984) and not one more field.
    ///
    /// The setter's own legs are not here and cannot be at this part: the
    /// crossing branch (937–954) belongs to the object-crossing row, the
    /// status-sandbox refusal (957–965) has no Ferroan sandbox, the sitting
    /// avatars' `sitSOGmoved` (986–989) has no sitter on a group that stops
    /// being an attachment, and `TriggerParcelPrimCountTainted` (998) is the
    /// parcel row's "not fired" stance (Q649). `rootPart.SetParentLocalId(0)`
    /// (873) is the parent reset among the four — a worn root carries the
    /// wearer's local id there from 1144's write, and the reset returns the
    /// world root's word to 0 — and `rootPart.RemFlag(PrimFlags.TemporaryOnRez)`
    /// (880) is the bit clear below — the pin's `m_flags &= ~flag`
    /// (SceneObjectPart.cs 3206–3209), which schedules no update of its own.
    ///
    /// The mark the pin's `so.ApplyPhysics()` (882) leaves is the dirty set
    /// the frame's physics sync reads (`take_physics_dirty`), and it is the one
    /// mark that carries [`PhysicsDirty::ApplyPhysics`]: 882 is the pin's only
    /// live `applyDynamics` true route, so a root whose wear removed its actor
    /// gets the stored pair back on the body this mark places (Q464). The
    /// `Rezzed` stamp at 884 is [`Self::stamp_rezzed`], which the caller raises
    /// beside it. `false` is a hidden or unknown root. (Q571d)
    pub(crate) fn detach_to_ground(&self, root: u32, point: u8, pos: [f32; 3]) -> bool {
        if self.hidden(root) {
            return false;
        }
        let Some((_links, mut back)) = self.gather_edit(root) else {
            return false;
        };
        // "Don't zap trees" (480–484) skips the every-part clear alone: 478's
        // `AttachmentPoint = 0` runs above it, so a tree's root loses its byte
        // while its children keep theirs, and the four writes the ground
        // detach makes land either way.
        let tree = back.root_part_mut().is_some_and(|part| {
            part.shape.pcode == crate::rez::PCODE_TREE
                || part.shape.pcode == crate::rez::PCODE_NEW_TREE
        });
        match &mut back {
            EditBack::Runtime { part, .. } => {
                ground_root_writes(part, point, pos);
                // 478's leg over the one part a runtime solo holds, which is
                // also 489's every-part clear: one byte, one write, and the
                // tree skip below spares neither.
                part.shape.state = 0;
            }
            EditBack::Stored { parts, .. } | EditBack::Linkset { parts, .. } => {
                if let Some(part) = parts.first_mut() {
                    ground_root_writes(part, point, pos);
                    // 478: `AttachmentPoint = 0` writes `m_rootPart.Shape.State`
                    // (450–457), and it is above the skip at 480–484, so the
                    // root's byte goes for a tree as it does for any other
                    // group. (Q571d)
                    part.shape.state = 0;
                }
                // `foreach (SceneObjectPart part in Parts) part.Shape.State = 0`
                // (488–489): every part, the root included, and this is the leg
                // the tree skip returns at. A child of a group that was never an
                // attachment in Ferroan carries none.
                if !tree {
                    for part in parts.iter_mut() {
                        part.shape.state = 0;
                    }
                }
            }
        }
        self.store_edit(back);
        // 880's `RemFlag(PrimFlags.TemporaryOnRez)` clears the root's bit, and
        // the deadline table follows the bit rather than the pin's field: the pin
        // leaves `m_expires` where it is (`SceneObjectPart.cs` 3207-3210) and
        // nothing reads it while the bit is off (`Scene.cs` 6022), while an entry
        // outliving its bit would let a later link under a temporary root re-arm
        // the deadline of the period this detach ended (`commit_link`,
        // `note_temporary_expiry`). The write lands whether or not the group is a
        // tree, so the retire does too (Q849).
        self.retire_temp_expiry(root);
        // 882's `so.ApplyPhysics()`, and the reason the sync's re-push reads:
        // this is the pin's one live `applyDynamics` true route, so a root the
        // wear took its actor away from is given the stored pair back here.
        mark_physics_dirty(
            &mut self.runtime().physics_dirty,
            root,
            PhysicsDirty::ApplyPhysics,
        );
        true
    }

    /// `AttachToAgent`'s writes on the root, in one pass
    /// (`AttachmentsModule.cs` 1144–1150 and 1180 at Pin10 `7dbaf74dd6`)
    /// (Q571c): the parent the wearer's local id takes (1144), the group
    /// position the offset lands in (1148), `AttachedPos` (1147, and again at
    /// 711 before the lock) and the `TemporaryOnRez` clear (1180, the bit
    /// `ground_root_writes` clears for the detach). The pin spreads these over
    /// 711, 1144, 1147, 1148 and 1180 with reads between two of them; this
    /// makes them one pass, as [`Self::detach_to_ground`] does for the detach's
    /// six, because all of them land with no read of the root between and the
    /// point byte the chain resolved is already past 671's test.
    ///
    /// 1145's `so.AttachedAvatar = sp.UUID` and 1150's
    /// `so.AttachedExperienceID = experience` have no field to write: the group
    /// side carries no wearer (`docs/found/Q571a.md`) and the experience id is
    /// the zero the only caller passes (`Client_OnObjectAttach` 1489 hands
    /// `UUID.Zero`), so neither write would change a byte. The physics removal
    /// 1138–1142 asks for is [`Self::physics_prims`]'s attachment refusal, not
    /// a mark here: a worn group has no `PhysActor` at the pin, so the sync's
    /// next pass finds it with no prims and removes the bodies it had.
    /// `false` is a hidden or unknown root. (Q571c)
    pub(crate) fn attach_to_agent(&self, root: u32, pos: [f32; 3], parent: u32) -> bool {
        if self.hidden(root) {
            return false;
        }
        let Some((_links, mut back)) = self.gather_edit(root) else {
            return false;
        };
        match &mut back {
            EditBack::Runtime { part, .. } => {
                attach_root_writes(part, pos, parent);
            }
            EditBack::Stored { parts, .. } | EditBack::Linkset { parts, .. } => {
                if let Some(part) = parts.first_mut() {
                    attach_root_writes(part, pos, parent);
                }
            }
        }
        self.store_edit(back);
        // 1180's `TemporaryOnRez` clear, and the deadline table follows the bit
        // for the reason [`Self::detach_to_ground`] gives: an entry outliving its
        // bit re-arms through a later link, and the pin's own `RemFlag` leaves no
        // observable value behind (Q849).
        self.retire_temp_expiry(root);
        // The wear asks for no `AddToPhysics` at all — 1138–1142 only removes —
        // so this mark carries [`PhysicsDirty::Flags`] and the sync finds the
        // root with no prims and takes its bodies away.
        mark_physics_dirty(&mut self.runtime().physics_dirty, root, PhysicsDirty::Flags);
        true
    }

    /// `so.FromItemID = UUID.Zero` (`AttachmentsModule.cs` 866): the group's
    /// inventory item id leaves and its rez parameter stays, the pin clearing
    /// the one field and not the pair. A runtime group carries the pair in its
    /// link metadata, which is where the write lands ([`Self::group_meta`]
    /// reads the same entry). An admitted group's metadata is its immutable
    /// startup row and `EditBack::Stored` carries parts and updates with no
    /// group-level field, so the write lands as the `from_item_zeroed` overlay
    /// instead — the shape [`Self::set_sale`] gives a write onto an admitted
    /// root — and [`Self::group_meta`] and [`Self::snapshot_group`] both read
    /// it ahead of the row. That is what makes the clear visible to the frame's
    /// own read at `AttachmentsModule.cs` 842, to the two viewer replies and
    /// to every later store of the group, so a backup, a crossing, a take or a
    /// copy cannot put back the item id whose inventory row the 891 delete
    /// already took. An earlier account of this door ended "and no attachment
    /// is admitted at this part (Q571a)", which the detach fixture falsifies: a
    /// wear puts an attachment on an admitted group, and that is the scene
    /// `fixtures/attachments/detach.txt` records, so its three ground cases all
    /// reached the admitted arm and the pin's 866 write had no counterpart
    /// there. `false` is a root the scene does not know. (Q571d)
    pub(crate) fn clear_from_item(&self, root: u32) -> bool {
        let mut runtime = self.runtime();
        if let Some((_, rez)) = runtime.link_meta.get(&root) {
            let rez = rez.clone();
            runtime.link_meta.insert(root, (Uuid::nil(), rez));
            return true;
        }
        // An admitted group has no link metadata slot of its own: its row is
        // immutable, so the clear is the overlay both admitted readers consult.
        if !self.by_local_id.contains_key(&root) {
            return false;
        }
        runtime.from_item_zeroed.insert(root);
        // The two overlays are mutually exclusive, so the clear retires the set
        // the attach's inventory copy raised at 1205 on this root.
        runtime.from_item_named.remove(&root);
        true
    }

    /// `so.FromItemID = item.ID` (`InventoryAccessModule.cs` 1306–1308): the
    /// group takes the inventory item it was rezzed from, and only an attachment
    /// does. [`Self::clear_from_item`] in the other direction. What reads it back
    /// is the seat's inventory add: `UpdateUserInventoryWithAttachment`
    /// (751–753) takes the id when the group has one and otherwise copies the
    /// group into the wearer's inventory as a new attachment item, so a rez that
    /// left the field nil would store a duplicate and write the row against the
    /// copy. (Q571e)
    ///
    /// Where the write lands depends on the kind of group, and the second caller
    /// changed the answer. A rezzed group is a runtime group by construction,
    /// since the plan admits a part and not a startup row, so the rez's pair goes
    /// into the link metadata [`Self::group_meta`] reads. The attach's inventory
    /// copy writes the same field on a group that may well be an admitted one —
    /// a wear puts an attachment on an admitted group, which is the scene
    /// `fixtures/attachments/detach.txt` records and the reason
    /// [`Self::clear_from_item`] carries an overlay at all — and that row is
    /// immutable, so the pin's 1205 lands as [`Self::from_item_named`] there.
    /// A write the pair reaches nowhere is dropped: a root the scene does not
    /// know carries no item. (Q512)
    pub(crate) fn set_from_item(&self, root: u32, item: Uuid) {
        let mut runtime = self.runtime();
        if runtime.parts.contains_key(&root) || runtime.link_meta.contains_key(&root) {
            let (_, parameter) = runtime
                .link_meta
                .get(&root)
                .cloned()
                .unwrap_or((Uuid::nil(), None));
            runtime.link_meta.insert(root, (item, parameter));
            // The runtime layer carries the pair in its metadata, so no overlay
            // stands behind it (Q71).
            runtime.from_item_named.remove(&root);
            runtime.from_item_zeroed.remove(&root);
            return;
        }
        if self.by_local_id.contains_key(&root) {
            // The two overlays are mutually exclusive, so the set retires the
            // clear the ground detach raised at 866 on this root.
            runtime.from_item_zeroed.remove(&root);
            runtime.from_item_named.insert(root, item);
        }
    }

    /// `SceneObjectGroup.RemoveScriptsPermissions` (SceneObjectGroup.Inventory.cs
    /// 111–116) over every part's `SceneObjectPartInventory
    /// .RemoveScriptsPermissions` (879–924): the bits the caller names leave
    /// every script item's `PermsMask` (`curmask &= permissions` over the `permissions = ~permissions` at 892 and 905)
    /// and an item whose mask reaches zero loses its granter (907–908). The
    /// ground detach names `4 | 2048`, take and camera control
    /// (`AttachmentsModule.cs` 898). The answer is how many items changed and
    /// no pin caller reads it; the two legs the pin hangs off the write have
    /// no Ferroan counterpart — `UnRegisterControlEventsToScript` (912–920)
    /// is the taken-controls state Q475 owns, and the detach registers no
    /// control event for a group it is lifting, and
    /// `TriggerScriptPermissionsRemoved` (923) is an event with no subscriber
    /// at this part (docs/found/Q571d.md). The write follows
    /// [`Self::set_item_grant`]'s shape: the item's two words are not part of
    /// the part's update block, so the block is not revised and the viewers
    /// are offered nothing, and the group takes the persistence stamp the
    /// pin's `HasGroupChanged` at 901 raises beside it. `0` is a hidden,
    /// unknown or scriptless group. (Q571d)
    pub(crate) fn remove_scripts_permissions(&self, root: u32, permissions: i32) -> usize {
        let Some(ids) = self.group_local_ids(root) else {
            return 0;
        };
        let mut changed = 0;
        for id in &ids {
            changed += self.clear_script_perms(*id, permissions).unwrap_or(0);
        }
        changed
    }

    /// One part's share of [`Self::remove_scripts_permissions`]: the mask
    /// clear over its script items and the persist stamp, in
    /// [`Self::set_item_grant`]'s shape. `None` is a hidden or unknown part,
    /// which the pin's `m_scripts.Count == 0` early return (882–886) skips
    /// without writing.
    fn clear_script_perms(&self, local_id: u32, permissions: i32) -> Option<usize> {
        if local_id == 0 || self.hidden(local_id) {
            return None;
        }
        let &root = self.group_local_ids(local_id)?.first()?;
        let view = self.view(local_id)?;
        let mut owned = (*self.with_edits(Arc::clone(&view.part))).clone();
        let mut changed = 0;
        for item in owned.items.iter_mut() {
            if item.inv_type != crate::region_start::INV_TYPE_LSL {
                continue;
            }
            let old = item.perms_mask;
            let mask = old & !permissions;
            if mask == old {
                continue;
            }
            item.perms_mask = mask;
            if mask == 0 {
                item.perms_granter = Uuid::nil();
            }
            changed += 1;
        }
        if changed == 0 {
            return Some(0);
        }
        // The runtime guard drops before `stamp_changed` re-locks: the mutex
        // is not reentrant (`Self::set_item_grant` scopes its guard the same
        // way).
        {
            let mut runtime = self.runtime();
            if let Some(prim) = runtime.parts.get_mut(&local_id) {
                prim.part = owned;
            } else if self.by_local_id.contains_key(&local_id) {
                runtime.posed.insert(
                    local_id,
                    PosedPart {
                        part: Arc::new(owned),
                        update: Arc::clone(&view.update),
                    },
                );
            }
        }
        let window = self.persist_sample();
        self.stamp_changed(&mut self.runtime(), root, window);
        Some(changed)
    }

    /// Rebuild every part of `root`'s group cached update block with the live
    /// attachment fact, the way [`Self::rewrite_attach_state`] does after the
    /// backup's state rewrite: a runtime part is revised in place, an admitted
    /// part takes a posed entry carrying the revised block, exactly as
    /// `store_edit`'s stored branch does, and a part without a view — hidden
    /// or removed — is left alone because no update can leave for it. The
    /// fact is re-read from the registry at this point, not carried from the
    /// caller, as every other revise site reads it. The root's block is
    /// revised from a clone carrying the registry's seated point — 0 on the
    /// lift — because an admitted root's stored byte is immutable and the pin
    /// reads `Shape.State`, which its setter wrote on a mutable part
    /// (`SceneObjectGroup.cs` 453–457); the clone is what the posed entry
    /// stores (Q571a).
    fn revise_attachment_blocks(&self, root: u32) {
        let Some(ids) = self.group_local_ids(root) else {
            return;
        };
        // `view` takes the runtime lock, which is not reentrant, so every
        // part is collected before any write-back takes it.
        let mut views: Vec<(u32, PartView)> = Vec::with_capacity(ids.len());
        for id in &ids {
            if let Some(view) = self.view(*id) {
                views.push((*id, view));
            }
        }
        // The group's root leads the list; when it has no view the group is
        // hidden or gone, and there is no root to fold the linkset around.
        let Some(&(root_local, _)) = views.first() else {
            return;
        };
        if root_local != ids[0] {
            return;
        }
        let parts: Vec<ObjectPart> = views.iter().map(|(_, view)| (*view.part).clone()).collect();
        let Some((root_part, children)) = parts.split_first() else {
            return;
        };
        let linkset = LinksetUpdateFlags::from_parts(root_part, children);
        let attachment = self.attachment(root_local);
        // The root's block carries the seated point, not the stored byte. At
        // the pin both halves read `Shape.State`, which the setter wrote on a
        // mutable part (`SceneObjectGroup.cs` 453–457); an admitted root's
        // stored byte is immutable here, so the registry — written before this
        // call on a seat and lifted before it on a clear — is the mutable
        // half, and the root's block is revised from a clone carrying it: the
        // seated point while the registry holds the root, 0 on the lift, where
        // the pin's setter wrote 0. A runtime root's live byte already holds
        // the same value, so the clone changes nothing there. The clone is
        // what the posed entry stores, as `rewrite_attach_state` stores its
        // modified part, and the compressed payload is rebuilt from the same
        // part (`StoredPrimUpdate::revise_steps`).
        let seated = {
            let runtime = self.runtime();
            runtime.attachments.get(&root_local).copied().unwrap_or(0)
        };
        for (id, view) in views {
            let block_part = if id == root_local {
                let mut part = (*view.part).clone();
                part.shape.state = seated;
                Arc::new(part)
            } else {
                Arc::clone(&view.part)
            };
            let revised = match view.update.as_ref() {
                Ok(block) => block.revise(&block_part, &linkset, root_local, attachment),
                Err(err) => Err(copy_update_error(err)),
            };
            let revised = Arc::new(revised);
            let mut runtime = self.runtime();
            if let Some(prim) = runtime.parts.get_mut(&id) {
                prim.update = revised;
            } else if self.by_local_id.contains_key(&id) {
                runtime.posed.insert(
                    id,
                    PosedPart {
                        part: block_part,
                        update: revised,
                    },
                );
            }
        }
    }

    /// Posed roots for the parcel tally: position, owner and group an admitted
    /// root carries in the runtime set, used instead of the startup snapshot.
    /// `SceneObjectGroup.SetOwner` writes no taint, so the owner a buy leaves
    /// here is the one the tally must count (Q656). A part the runtime set
    /// holds has left the admitted structure, so its posed entry is stale and
    /// stays out (Q71).
    pub(crate) fn posed_roots(&self) -> HashMap<u32, crate::parcels::PosedRoot> {
        let runtime = self.runtime();
        runtime
            .posed
            .iter()
            .filter(|(id, _)| !runtime.parts.contains_key(id))
            .filter(|(_, posed)| posed.part.parent_id == 0)
            .map(|(id, posed)| {
                (
                    *id,
                    crate::parcels::PosedRoot {
                        position: posed.part.group_position,
                        owner: posed.part.owner_id,
                        group: posed.part.group_id,
                    },
                )
            })
            .collect()
    }

    /// The walk both of this block's readers share: the addressed part, its root
    /// and the linkset's members, every one of them **borrowed**, with `build`
    /// run while they are still valid.
    ///
    /// A runtime member's live part is owned by `runtime.parts`, so the guard is
    /// the only thing that can hand out a reference to it without copying it, and
    /// [`LinksetPermissions::from_part_refs`] is a pure fold over the parts it is
    /// handed that re-enters nothing. `build` is therefore pure in the same sense
    /// [`Self::with_task_inventory_source`]'s is: it must take nothing that
    /// re-acquires the store's lock, or it deadlocks against the guard it runs
    /// inside. Both bodies handed to it here fold a slice of four scalars and
    /// neither calls the store.
    ///
    /// The two targets go out as [`PartAt`]s and not as bare references, so that a
    /// reader which needs an owned part can take the one the store already holds
    /// instead of allocating a second copy of it: an admitted part's snapshot is
    /// an [`Arc`] the store owns, and a runtime prim's live part is a value behind
    /// the guard with no `Arc` to share (Q856's review of 28 December 2026).
    ///
    /// The mask fold is the same for every reader: the root and every member of
    /// the linkset contribute their inventory items' three permission columns and
    /// nothing else in any of them is a permission field. No member is ever copied
    /// to be counted. The method this replaced handed each stored member to that
    /// fold as a deep copy — `children.push((*self.with_edits(…)).clone())`, which
    /// ran `with_edits` and then dereferenced and cloned the `Arc` it had just been
    /// given — so one viewer opening the contents of a two-part object allocated
    /// the whole of its child's inventory on the frame thread to answer a gate the
    /// child never contributes a word to (Q856's review of 27 December 2026).
    fn with_linkset_parts<T>(
        &self,
        local_id: u32,
        build: impl FnOnce(PartAt<'_>, PartAt<'_>, &[&ObjectPart]) -> T,
    ) -> Option<T> {
        if self.hidden(local_id) {
            return None;
        }
        {
            let runtime = self.runtime();
            if let Some(prim) = runtime.parts.get(&local_id) {
                let Some(&root_id) = runtime.link_of.get(&local_id) else {
                    return Some(build(
                        PartAt::Live(&prim.part),
                        PartAt::Live(&prim.part),
                        &[],
                    ));
                };
                let root = runtime.parts.get(&root_id)?;
                let order = runtime.link_order.get(&root_id)?;
                let members: Vec<&ObjectPart> = order
                    .iter()
                    .filter(|id| **id != root_id)
                    .filter_map(|id| runtime.parts.get(id))
                    .map(|prim| &prim.part)
                    .collect();
                return Some(build(
                    PartAt::Live(&prim.part),
                    PartAt::Live(&root.part),
                    &members,
                ));
            }
        }
        if let Some(&index) = self.by_local_id.get(&local_id) {
            let group = self.parts[index].group;
            let root_local = self.groups[group].parts[0].local_id;
            let &root_index = self.by_local_id.get(&root_local)?;
            let members: Vec<&ObjectPart> = self
                .parts
                .iter()
                .filter(|prepared| prepared.group == group && prepared.part != 0)
                .filter(|prepared| !self.hidden(prepared.snapshot.local_id))
                .map(|prepared| &*prepared.snapshot)
                .collect();
            return Some(build(
                PartAt::Stored(&self.parts[index].snapshot),
                PartAt::Stored(&self.parts[root_index].snapshot),
                &members,
            ));
        }
        None
    }

    /// The masks a root and the members beside it fold to, read by reference.
    fn fold_linkset_masks(root: &ObjectPart, members: &[&ObjectPart]) -> LinksetPermissions {
        LinksetPermissions::from_part_refs(root, members.iter().copied())
    }

    /// One object gate's target: the addressed part and its root, owned, and the
    /// group's effective permission masks.
    ///
    /// [`crate::Scene::with_target_attachment`] does not read this; it reads
    /// [`Self::with_linkset_gate_target`], which copies nothing. The media write does,
    /// because it reads `animations` off the addressed part and hands the part to
    /// [`Self::root_mesh_flags`], and both of those runs happen outside the store's
    /// lock, so the part has to be one it can hold.
    ///
    /// **"Owned" costs nothing on the admitted path.** [`PartAt::owned`] shares the
    /// store's own [`Arc`] over an admitted snapshot, so a viewer's media write on
    /// a stored part allocates no part at all and the two slots name one buffer
    /// when the addressed part is the root — the state the review of 28 December
    /// 2026 measured as three live buffers with identical contents over one 64 KiB
    /// item name, and the state [`Self::with_edits`]'s early return had left in
    /// place before this block. A runtime prim is the exception: `runtime.parts`
    /// holds its part as a value, so its own answer is the one copy
    /// [`Self::view`], [`Self::parts_of`] and [`Self::group_parts`] have always
    /// made for the same reason, and
    /// `the_gate_target_shares_the_snapshot_a_viewer_opened` records that limit
    /// beside the sharing it witnesses.
    ///
    /// [`Self::with_edits`] is not run over the two, and the note this replaces
    /// claimed the overlay reaches a field a gate reads. It does not: the overlay
    /// is the five runtime text and sale fields — name, description, sale type and
    /// price, and the three sound fields — and neither this reader's masks nor the
    /// media write's two reads touch any of them, so dropping it moves no answer
    /// and the posed overlay stays out of the masks exactly as it stayed out
    /// before. It also ran twice over the same snapshot when the addressed part
    /// **is** the root, each run dereferencing and cloning an `Arc` it had just
    /// been given (Q856's review of 28 December 2026).
    pub(crate) fn linkset_target(
        &self,
        local_id: u32,
    ) -> Option<(Arc<ObjectPart>, Arc<ObjectPart>, LinksetPermissions)> {
        self.with_linkset_parts(local_id, |part, root, members| {
            let masks = Self::fold_linkset_masks(root.part(), members);
            let owned_part = part.owned();
            // A solo prim names the same part in both slots on either arm, and one
            // allocation answers for both.
            let owned_root = if part.is_same_as(&root) {
                Arc::clone(&owned_part)
            } else {
                root.owned()
            };
            (owned_part, owned_root, masks)
        })
    }

    /// The same target as the four scalars a gate reads off each of the two parts,
    /// with nothing of either copied, and the two parts handed to the caller's
    /// `build` rather than answered out of the store.
    ///
    /// **The borrows are the first witness this crate had, and not the last.**
    /// A reader that answers the four words and the masks cannot be held to a
    /// no-copy property by anything it *returns*: a deep copy taken inside this
    /// method leaves every value it answers identical, because the words are the
    /// part's words wherever the part stands. That is not a hypothetical — the
    /// review of 28 December 2026 changed only this method's projection to clone
    /// both complete parts before reading their permission fields, and both gate
    /// cases and all seventeen Contents replay cases passed with the regression in
    /// place. A counting `#[global_allocator]` is not available to read instead
    /// (`unsafe_code = "forbid"` refuses the impl), and a timing bound is barred
    /// by Q867. What is left is the part's **address**, and an address reaches the
    /// code that reads the words only if that code is handed the part: `build`
    /// runs here, on the store's own borrow of each, and
    /// `the_gate_target_shares_the_snapshot_a_viewer_opened` reads the two
    /// addresses out of it on both arms. A copy inserted anywhere between
    /// [`Self::with_linkset_parts`] and `build` answers a fresh allocation, which
    /// cannot share an address with a part the store still holds, so the case
    /// reddens.
    ///
    /// **It stops at the door.** `build` is the *caller's* body, so a copy taken
    /// inside it is handed the store's borrows either way, and reading the
    /// addresses delivered to a callback says nothing about what that callback does
    /// next. That is not a hypothetical either: the review of `bc471ffb88` changed
    /// the two field projections in `Scene::with_target_attachment` — the caller's
    /// `build`, and the one the viewer's request actually reaches through
    /// `can_edit_object_inventory` in `scene_task_inventory_file.rs` — to read off
    /// `&root.clone()` and `&part.clone()`, and both gate cases and all seventeen
    /// Contents replay cases passed with it in place, because every one of those
    /// nineteen supplies a callback of its own. The review of 28 December 2026
    /// then read each projection off a complete copy taken *inside* the naming —
    /// `TargetPart::from(&named_root(root).clone())`, and the same for the part —
    /// and the same nineteen passed again, because the naming records the
    /// allocation a projection is **handed** and the copy is made one expression
    /// after it. What holds that copy is the row and not the address: a clone of a
    /// part carries its `items` with it, `crate::objects::item_copies` counts
    /// every copy of one under `cfg(test)`, and
    /// `a_refused_contents_request_copies_no_inventory_row` in
    /// `frame/tests/task_inventory_replay.rs` posts a Contents request the gate
    /// refuses across a root and an addressed child that each carry a row, and
    /// holds the count where it was.
    ///
    /// [`crate::object_permissions::ActionTarget`] carries
    /// [`crate::client_flags::TargetPart`]s and not
    /// parts, because the contents door resolves its gate **before** the file's
    /// byte bound runs: a target that held the part allocated the whole of the
    /// addressed part's inventory text — up to the 16 MiB that bound allows, and
    /// more on the request that reaches it a byte over — on every viewer's open,
    /// admitted or refused (Q856). The runtime arm answered
    /// `Arc::new(prim.part.clone())` for the part and `Arc::new(root.part.clone())`
    /// for a linked root, and the stored arm ran [`Self::with_edits`] over both.
    /// Neither is run here — not [`PartAt::owned`], which would share the store's
    /// `Arc` on the admitted path and copy on the runtime one, and not
    /// [`Self::linkset_target`], which answers the two owned — and no gate reads a
    /// field either of them would have supplied:
    /// [`LinksetPermissions::from_part_refs`] folds three permission
    /// columns off the inventory items,
    /// [`crate::client_flags::PartPermissions`] reads `owner_id`, `group_id` and
    /// `owner_mask` off the addressed part,
    /// [`crate::object_owner::can_deed_object`] reads `group_id` and `owner_id` off
    /// the root, and the frame's own doors read `uuid`, `owner_id` and `group_id`.
    /// `the_gate_target_shares_the_snapshot_a_viewer_opened` holds this against
    /// the owned reader on both storage paths.
    ///
    /// As [`Self::with_task_inventory_source`] is, `build` runs under the runtime
    /// guard on the runtime arm and has to be **pure**: it may call nothing that
    /// takes the store's lock again, or it deadlocks against the guard it is
    /// running inside. The one body this crate hands it reads four fields off each
    /// part and builds an owned pair, so the permission body behind
    /// [`crate::Scene::with_target_attachment`] still runs after the store has let
    /// go of both, and `is_attachment` never meets the guard.
    pub(crate) fn with_linkset_gate_target<T>(
        &self,
        local_id: u32,
        build: impl FnOnce(&ObjectPart, &ObjectPart, LinksetPermissions) -> T,
    ) -> Option<T> {
        self.with_linkset_parts(local_id, |part, root, members| {
            let root_part = root.part();
            let masks = Self::fold_linkset_masks(root_part, members);
            build(part.part(), root_part, masks)
        })
    }
    /// The three fields the contents file's handler reads off the addressed part,
    /// answered without copying it.
    ///
    /// They are `Scene.RequestTaskInventory`'s `part.UUID` (`SceneObjectPart.cs`
    /// 1884's `GetSceneObjectPart`, the task id 1678 stamps), the inventory serial
    /// 1543 compares against the cached one, and the items 1569 folds into the
    /// file. A stored part's snapshot and its posed overlay are already `Arc`s the
    /// store owns, so the handler borrows them; a runtime prim's live part is
    /// owned by `runtime.parts` behind the store's lock, and that guard is the
    /// only thing that can hand out a reference to it, so `body` runs under it.
    ///
    /// That makes `body` required to be **pure**: it must call nothing that takes
    /// the store's lock again, or it deadlocks against the guard it is running
    /// inside. The rule is not academic — `is_attachment`, which the attachment
    /// gate runs, takes the same mutex. The two bodies handed to it are
    /// `request_inventory_file`, a fold over the slice it is given, and
    /// [`Self::part_uuid`]'s, which takes one word and returns it.
    ///
    /// This replaces the handler's `self.objects.view(local_id)`, which answered
    /// the same three fields behind `Arc::new(prim.part.clone())` at
    /// [`Self::view`]'s runtime arm: a deep copy of the whole part, every
    /// inventory name and description in it, made before the file budget had been
    /// charged and before anything knew whether a file would come of the request
    /// at all. The resolution order is `view`'s exactly — a hidden part answers
    /// nothing, a runtime prim wins over the admitted entry it shadows, and a
    /// posed stored part answers its overlay — so no handler's answer moves.
    pub(crate) fn with_task_inventory_source<T>(
        &self,
        local_id: u32,
        body: impl FnOnce(Uuid, Option<u32>, &[InventoryItem]) -> T,
    ) -> Option<T> {
        if self.hidden(local_id) {
            return None;
        }
        {
            let runtime = self.runtime();
            if let Some(prim) = runtime.parts.get(&local_id) {
                return Some(body(
                    prim.part.uuid,
                    prim.part.inventory_serial,
                    &prim.part.items,
                ));
            }
        }
        if let Some(&index) = self.by_local_id.get(&local_id) {
            if let Some(posed) = self.runtime().posed.get(&local_id) {
                return Some(body(
                    posed.part.uuid,
                    posed.part.inventory_serial,
                    &posed.part.items,
                ));
            }
            let entry = self.parts.get(index)?;
            return Some(body(
                entry.snapshot.uuid,
                entry.snapshot.inventory_serial,
                &entry.snapshot.items,
            ));
        }
        None
    }

    /// Selected stored parts, one record per rezzed prim and per runtime
    /// linkset, the admitted group roots the runtime set has shadowed, and the
    /// roots the attachment registry carries, for `PrimCountModule` (Q71,
    /// Q656). A runtime linkset counts once, at its root and with its member
    /// count, as an admitted group counts; a member has no record of its own.
    /// The `attached` set is keyed by root local id, as the sitting set the
    /// frame layer builds is (Q656).
    pub(crate) fn count_inputs(
        &self,
    ) -> (HashSet<u32>, Vec<LiveCount>, HashSet<u32>, HashSet<u32>) {
        let runtime = self.runtime();
        let selected = runtime.selected.clone();
        let mut live = Vec::new();
        for (id, prim) in &runtime.parts {
            if runtime.link_of.get(id).is_some_and(|root| *root != *id) {
                continue;
            }
            let (parts, selected_flag) = match runtime.link_order.get(id) {
                Some(order) => {
                    let members = order
                        .iter()
                        .filter_map(|member| runtime.parts.get(member))
                        .collect::<Vec<_>>();
                    let any_selected = members.iter().any(|member| member.selected);
                    (members.len() as i32, any_selected)
                }
                None => (1, prim.selected),
            };
            live.push(LiveCount {
                root: *id,
                local_id: prim.part.local_id,
                position: prim.part.group_position,
                owner: prim.part.owner_id,
                group: prim.part.group_id,
                parts,
                temporary: prim.part.flags & TEMPORARY_ON_REZ != 0,
                selected: selected_flag,
            });
        }
        let shadowed = self
            .groups
            .iter()
            .filter(|group| {
                group
                    .parts
                    .first()
                    .is_some_and(|root| runtime.parts.contains_key(&root.local_id))
            })
            .filter_map(|group| group.parts.first())
            .map(|root| root.local_id)
            .collect();
        let attached = runtime.attachments.keys().copied().collect();
        (selected, live, shadowed, attached)
    }

    /// The roots the return selection reads (Q657): the `SceneObjectGroup`
    /// fields `ReturnLandObjects` (`LandObject.cs` 1913-1980) and
    /// `CanReturnObjects` (`PermissionsModule.cs` 1684-1787) read, for the
    /// stored groups and the runtime roots alike. The enumeration mirrors
    /// [`Self::count_inputs`]: a shadowed stored root counts through its live
    /// record, a link member stays with its root, and a hidden root is gone.
    /// A position reads the posed override the way the parcel tally reads it.
    ///
    /// The pin answers the same set from `LandObject.primsOverMe`, the list
    /// its land module maintains from the scene's own events; Ferroan holds no
    /// table and reads the steady state here, as
    /// [docs/found/Q657.md](../../../docs/found/Q657.md) records. Unlike the
    /// prim tally, a temporary-on-rez root stays in: the pin's rebuild
    /// (`LandManagementModule.cs` 1195-1207) drops only the deleted and the
    /// attached, and `PrimCountModule`'s temporary skip has no counterpart in
    /// `primsOverMe`.
    pub(crate) fn return_candidates(&self) -> Vec<crate::parcels::returning::ReturnCandidate> {
        use crate::parcels::returning::ReturnCandidate;
        let runtime = self.runtime();
        let mut candidates = Vec::new();
        for group in self.groups.iter() {
            let Some(root) = group.parts.first() else {
                continue;
            };
            if runtime.parts.contains_key(&root.local_id) {
                // Shadowed: the live record carries this group.
                continue;
            }
            if self.hidden(root.local_id) {
                continue;
            }
            let position = runtime
                .posed
                .get(&root.local_id)
                .map(|posed| posed.part.group_position)
                .unwrap_or(root.group_position);
            candidates.push(ReturnCandidate {
                root: root.local_id,
                owner: root.owner_id,
                group: root.group_id,
                position,
                attachment: runtime.attachments.contains_key(&root.local_id),
            });
        }
        let mut ids: Vec<u32> = runtime
            .parts
            .keys()
            .copied()
            .filter(|id| !runtime.link_of.get(id).is_some_and(|root| *root != *id))
            .collect();
        ids.sort_unstable();
        for id in ids {
            if self.hidden(id) {
                continue;
            }
            let Some(prim) = runtime.parts.get(&id) else {
                continue;
            };
            candidates.push(ReturnCandidate {
                root: id,
                owner: prim.part.owner_id,
                group: prim.part.group_id,
                position: prim.part.group_position,
                attachment: runtime.attachments.contains_key(&id),
            });
        }
        candidates
    }

    /// One root by its uuid, for the `LocalID == -1` branch's task ids
    /// (Q657): `Scene.GetSceneObjectGroup` (`Scene.cs` 5823) reads the
    /// graph's entity map, which holds groups and presences and no parts —
    /// `SceneGraph.GetSceneObjectGroup` (`SceneGraph.cs` 1228-1233) answers
    /// the uuid's entity only when that entity *is* the `SceneObjectGroup`,
    /// and a group enters the map under its root's uuid (501-508) — so a
    /// link child's uuid answers `None` exactly as an unknown uuid does,
    /// and the handler logs an unknown object and skips the id
    /// (`LandManagementModule.cs` 2019-2035, the log at 2033). A hidden
    /// part answers `None` the same way. The facts are the root's, as
    /// [`Self::return_candidates`] reads them.
    pub(crate) fn return_candidate_of_uuid(
        &self,
        full_id: Uuid,
    ) -> Option<crate::parcels::returning::ReturnCandidate> {
        // The addressed part's own id, as `local_of_uuid` resolves it across
        // both layers: the pin's lookup is a test on the entity the uuid
        // names, and a child part is not the group its root would answer —
        // the task ids are packet input, so the assumption that only group
        // uuids ever arrive is not one the pin makes either.
        let local_id = self.local_of_uuid(full_id)?;
        let facts = self.describe(local_id)?;
        if !facts.is_root {
            return None;
        }
        let view = self.view(local_id)?;
        Some(crate::parcels::returning::ReturnCandidate {
            root: local_id,
            owner: view.part.owner_id,
            group: view.part.group_id,
            position: view.part.group_position,
            attachment: facts.attachment,
        })
    }

    /// `SceneObjectGroup.inTransit` for the group that holds `local_id`.
    pub(crate) fn in_transit(&self, local_id: u32) -> bool {
        self.transit
            .lock()
            .unwrap_or_else(|poison| poison.into_inner())
            .contains(&local_id)
    }

    fn transit(&self) -> std::sync::MutexGuard<'_, HashSet<u32>> {
        self.transit
            .lock()
            .unwrap_or_else(|poison| poison.into_inner())
    }

    /// The `AbsolutePosition` setter's `inTransit = true`, then the snapshot
    /// `CreateObject` serializes (`SimulationServiceConnector.cs` 499–519 at
    /// Pin10): the group as it is now, the extra field, and `HasGroupChanged`.
    /// `None` is a missing or hidden root, a child id, or a group already in
    /// transit: the setter ignores a second crossing (943–945).
    pub(crate) fn begin_crossing(&self, root: u32) -> Option<CrossStart> {
        if root == 0 || self.hidden(root) || self.root_local(root) != Some(root) {
            return None;
        }
        let ids = self.group_local_ids(root)?;
        let group = self.snapshot_group(root)?;
        let root_part = group.parts.first()?;
        let start = CrossStart {
            root_id: root_part.uuid,
            die_at_edge: root_part.die_at_edge,
            modified: self.runtime().dirty.contains(&root),
            group,
            ids: ids.clone(),
        };
        let mut transit = self.transit();
        if transit.contains(&root) {
            return None;
        }
        transit.extend(ids);
        Some(start)
    }

    /// The `CopyAttachments` counterpart's read (Q571i): the worn group as
    /// the sender serializes it, with the `HasGroupChanged` mark `Pack` 585
    /// reads (`ChildAgentDataUpdate.cs`). `begin_crossing`'s guards without
    /// its in-transit marking — a worn attachment is not walking a border,
    /// and the transit set belongs to the group's own crossing. `None` is a
    /// missing or hidden root or a child id, as `begin_crossing`'s is.
    pub(crate) fn crossing_snapshot(&self, root: u32) -> Option<(crate::ObjectGroup, bool)> {
        if root == 0 || self.hidden(root) || self.root_local(root) != Some(root) {
            return None;
        }
        let group = self.snapshot_group(root)?;
        Some((group, self.runtime().dirty.contains(&root)))
    }

    /// `CrossAsyncCompleted` for a group that stays (`SceneObjectGroup.cs`
    /// 1840–1880 at Pin10): the root is put back 0.5 m inside the border and
    /// stopped, `inTransit` is cleared, and the group is attached to backup
    /// again. The frame then offers every part a full update. Returns the
    /// part ids, root first, or nothing when the group has gone.
    pub(crate) fn end_crossing_kept(&self, root: u32, ids: &[u32]) -> Vec<u32> {
        {
            let mut transit = self.transit();
            for id in ids {
                transit.remove(id);
            }
        }
        if self.hidden(root) {
            return Vec::new();
        }
        let Some((mut links, mut back)) = self.gather_edit(root) else {
            return Vec::new();
        };
        let Some(first) = links.first_mut() else {
            return Vec::new();
        };
        let before = first.position;
        first.position[0] = clamp_inside(first.position[0], REGION_EDGE[0]);
        first.position[1] = clamp_inside(first.position[1], REGION_EDGE[1]);
        let moved = first.position != before;
        back.paint(&links);
        let stopped = back.root_part_mut().is_some_and(|part| {
            let moving = part.velocity != [0.0; 3]
                || part.angular_velocity != [0.0; 3]
                || part.acceleration != [0.0; 3];
            part.velocity = [0.0; 3];
            part.angular_velocity = [0.0; 3];
            part.acceleration = [0.0; 3];
            moving
        });
        if moved || stopped {
            self.store_edit(back);
        }
        self.group_local_ids(root).unwrap_or_default()
    }

    /// `DeleteSceneObject` after a successful `CreateObject`
    /// (`EntityTransferModule.cs` 2988 at Pin9): the group leaves the scene
    /// and `RemoveObject` deletes its row. The crossing passes `silent`, so no
    /// viewer is sent a kill. `inTransit` stays set until the frame has
    /// dropped every queued update for the group ([`Self::clear_transit`]).
    pub(crate) fn end_crossing_left(&self, root: u32, root_id: Uuid) -> bool {
        if !self.remove_group(root) {
            return false;
        }
        self.queue_storage_delete(root_id);
        true
    }

    /// Forget the transit mark of a group that left once no viewer queue
    /// holds an update for it.
    pub(crate) fn clear_transit(&self, ids: &[u32]) {
        let mut transit = self.transit();
        for id in ids {
            transit.remove(id);
        }
    }

    /// `DIE_AT_EDGE` (`SceneObjectGroup.cs` 1192–1204 at Pin10): the group
    /// is deleted where it is, with a kill, instead of crossing.
    pub(crate) fn delete_at_edge(&self, root: u32, root_id: Uuid, ids: &[u32]) -> bool {
        self.clear_transit(ids);
        if !self.remove_group(root) {
            return false;
        }
        self.queue_storage_delete(root_id);
        true
    }

    fn hidden(&self, local_id: u32) -> bool {
        self.removed
            .lock()
            .unwrap_or_else(|poison| poison.into_inner())
            .contains(&local_id)
    }

    /// `SceneObjectGroup.IsDeleted` (`Scene.cs` 3009, which `UnlinkSceneObject`
    /// sets when the scene graph takes the group out) for the group that holds
    /// `local_id`: a group a delete or a return left the region with.
    /// [`Self::remove_group`] is the only writer, and it marks every part id
    /// the group held, so a root answers beside its members.
    ///
    /// The mark outlives the admitted snapshot. `Scene.groups`
    /// (`frame/scene_state.rs`) keeps a group after it leaves — a take-over
    /// included, whose runtime parts [`Self::remove_group`] drops — so a walk
    /// over that snapshot has to read this rather than the snapshot alone. The
    /// pin's recount walks `m_scene.Entities` (`LandManagementModule.cs`
    /// 1202-1208), where a deleted group is absent twice over: gone from the
    /// graph and marked. [`Self::return_candidates`] reads the same fact for
    /// Q657's enumeration (Q655).
    pub(crate) fn is_removed(&self, local_id: u32) -> bool {
        self.hidden(local_id)
    }

    pub(crate) fn set_empty_region(&self, empty: bool) {
        self.empty_region.store(empty, Ordering::Relaxed);
    }

    pub(crate) fn set_persist_window(&self, min_ticks: i64, max_ticks: i64) {
        self.backup_min.store(min_ticks, Ordering::Relaxed);
        self.backup_max.store(max_ticks, Ordering::Relaxed);
    }

    /// Ordinary flag path only. A valid extra-physics block does not queue or
    /// cancel a delete. Returning to permanent drops a delete that has not
    /// been written, so a later save is not erased.
    ///
    /// Every edit that reaches the pin's `SceneObjectGroup.UpdateFlags` runs the
    /// dance, whichever part it addressed: the viewer's flag packet, Q531's
    /// root volume-detect write, and Q504's three status writes
    /// (`PRIM_PHYSICS`, `PRIM_PHANTOM`, `PRIM_TEMP_ON_REZ` and `llSetStatus`'s
    /// three bits), all of which resolve `part.ParentGroup` first
    /// (`LSLSystemAPI.cs` 8026-8029, `SceneObjectGroup.cs` 3601-3614). Only a
    /// child's volume-detect write runs the part's own `UpdatePrimFlags` and so
    /// notes nothing.
    fn note_temporary_storage(&self, parts: &[ObjectPart], edit: &crate::prim_flags::PrimFlagEdit) {
        // The temporary state the storage dance reads: the flag packet's own
        // bit, or — Q531's root path — the root part's current bit, the value
        // `UpdatePartFlags` receives from `UpdateFlags(UsesPhysics,
        // IsTemporary, ...)` (`SceneObjectGroup.cs` 3621-3625 at the pin).
        // The dance is the pin's own on that path: `UpdatePartFlags`
        // detaches from the backup and deletes from storage while
        // `SetTemporary` stands, and attaches a part not backed up again
        // otherwise (5394-5405), so the root's volume-detect write
        // re-asserts its temporary state here as the flag packet's does. A
        // child's volume-detect write runs the part's own `UpdatePrimFlags`
        // and never reaches the group's dance (`SceneObjectPart.cs`
        // 5972-5978), so it notes nothing.
        let temporary = match *edit {
            crate::prim_flags::PrimFlagEdit::Flags {
                temporary, extra, ..
            } => {
                let ordinary = match extra {
                    Some(extra) => extra.shape_type == crate::prim_flags::PHYS_INVALID,
                    None => true,
                };
                if !ordinary {
                    return;
                }
                temporary
            }
            crate::prim_flags::PrimFlagEdit::ScriptVolumeDetect { local_id, .. }
                if parts.first().is_some_and(|root| root.local_id == local_id) =>
            {
                parts[0].flags & crate::prim_flags::TEMPORARY_ON_REZ != 0
            }
            // Q504's third script write: `ScriptSetTemporaryStatus` passes the
            // new bit itself (`SceneObjectGroup.cs` 3611-3614), so the dance
            // reads the value the rule stored.
            crate::prim_flags::PrimFlagEdit::ScriptTemporaryStatus { temporary, .. } => temporary,
            // The other two status writes pass the group's own current
            // `IsTemporary` through untouched (3601-3609), and none of the
            // three touches the bit, so the post-edit root reads as the
            // pre-edit one did.
            crate::prim_flags::PrimFlagEdit::ScriptStatusFlags { .. } => parts
                .first()
                .is_some_and(|root| root.flags & crate::prim_flags::TEMPORARY_ON_REZ != 0),
            _ => return,
        };
        let Some(uuid) = parts.first().map(|part| part.uuid) else {
            return;
        };
        if temporary {
            self.queue_storage_delete(uuid);
        } else {
            self.cancel_storage_delete(uuid);
        }
    }

    /// `SceneObjectPart.AddFlag`'s deadline stamp for a flag edit (Q849): the
    /// pin's `UpdatePrimFlags` (`SceneObjectPart.cs` 4930-4965) runs
    /// `AddFlag(PrimFlags.TemporaryOnRez)` while `SetTemporary` stands and
    /// `RemFlag` when it does not, `AddFlag` writes `ResetExpire` only while the
    /// bit is clear (2158-2170), and `RemFlag` leaves the stale value behind
    /// (3207-3210). So the minute starts on the 0→1 transition of the bit and on
    /// nothing else: a repeated edit that finds it set does not extend it, and a
    /// clear-and-set starts a fresh one — the shape the crossing path relies on
    /// (`Scene.cs` 3266 adding it and 3295 removing it again).
    ///
    /// Every part of the linkset is read and stamped, not the root alone, because
    /// that is what the pin does: `SceneObjectGroup.UpdatePartFlags` fans
    /// `UpdatePrimFlags` out to every part (`SceneObjectGroup.cs` 5443-5455) and
    /// each part's `AddFlag` stamps its own `m_expires`. The sweep then reads the
    /// root's and only the root's (`Scene.cs` 6022-6025), so the child entries
    /// decide nothing until a delink turns one into a root — and then they carry
    /// the deadline the pin's reused part object carries (`SceneObjectGroup.cs`
    /// 4632), which is the figure [`Self::commit_solo`] leaves alone. Stamping
    /// the root only would give a delinked child a fresh minute instead of the
    /// one its linkset was given.
    ///
    /// A 1→0 transition drops the entry (Q849). `RemFlag` leaves the pin's
    /// `m_expires` where it is (3207-3210) and that is unobservable: the sweep's
    /// only reader is behind the root's flag gate (`Scene.cs` 6022-6025), and
    /// when the bit comes back on `AddFlag`'s clear-bit guard re-stamps a fresh
    /// minute (2158-2170). Ferroan's table holds an entry and not a field, so the
    /// two agree only while the entry goes with the bit — an entry outliving its
    /// bit is a deadline the pin would have re-stamped, and the two commit sites
    /// read it with `entry` and not `insert` precisely so a part that arrives
    /// with the bit on and no entry of its own takes a fresh minute
    /// (`commit_link`, `commit_solo`). Keeping the stale one let a link under a
    /// temporary root re-arm the deadline of the period that ended before it,
    /// and a later delink handed that early deadline to the part as its own.
    fn note_temporary_expiry(&self, before: &[ObjectPart], parts: &[ObjectPart]) {
        for (previous, part) in before.iter().zip(parts) {
            if previous.local_id != part.local_id {
                continue;
            }
            let was = previous.flags & TEMPORARY_ON_REZ != 0;
            if !was && part.flags & TEMPORARY_ON_REZ != 0 {
                self.stamp_temp_expiry(part.local_id);
            } else if was && part.flags & TEMPORARY_ON_REZ == 0 {
                self.retire_temp_expiry(part.local_id);
            }
        }
    }

    /// `DeleteFromStorage` for a group that `UpdatePartFlags` marked temporary,
    /// or that a Delete without trash removed (`Scene.Inventory.cs` 3027–3030,
    /// whose `RemoveObject` this queues for the backup batch).
    pub(crate) fn queue_storage_delete(&self, uuid: Uuid) {
        if uuid.is_nil() {
            return;
        }
        let mut runtime = self.runtime();
        if runtime.pending_delete.contains(&uuid) {
            return;
        }
        if runtime.pending_delete.len() as u64 >= MAX_REGION_OBJECTS {
            refuse(
                REGION_OBJECTS,
                Kind::Hard,
                MAX_REGION_OBJECTS,
                (runtime.pending_delete.len() as u64).saturating_add(1),
                "backup",
            );
            return;
        }
        runtime.pending_delete.push(uuid);
    }

    fn cancel_storage_delete(&self, uuid: Uuid) {
        self.runtime()
            .pending_delete
            .retain(|queued| *queued != uuid);
    }

    pub(crate) fn take_pending_deletes(&self) -> Vec<Uuid> {
        std::mem::take(&mut self.runtime().pending_delete)
    }

    /// Groups due for `ProcessBackup`, plus any temporary-group deletes.
    /// A state rewrite is applied to the live part and to the saved copy.
    /// Dirty bits stay set until [`Self::commit_backup`].
    pub(crate) fn collect_backup(
        &self,
        now: i64,
        policy: &crate::persist::BackupPolicy,
        forced: bool,
        shutting_down: bool,
        clock: &mut impl FnMut() -> i64,
    ) -> crate::persist::PreparedBackup {
        let (roots, deletes) = {
            let mut runtime = self.runtime();
            let deletes = std::mem::take(&mut runtime.pending_delete);
            let mut roots: Vec<u32> = runtime.dirty.iter().copied().collect();
            roots.sort_unstable();
            (roots, deletes)
        };
        let mut prepared = crate::persist::PreparedBackup {
            batch: crate::persist::BackupBatch {
                save: Vec::new(),
                delete: deletes,
            },
            full: Vec::new(),
            roots: Vec::new(),
        };
        if !policy.use_backup {
            return prepared;
        }
        for root in roots {
            if self.hidden(root) {
                self.drop_dirty(root);
                continue;
            }
            let Some(mut group) = self.snapshot_group(root) else {
                self.drop_dirty(root);
                continue;
            };
            let Some(root_part) = group.parts.first() else {
                continue;
            };
            let (first, min_ticks, max_ticks, last) = {
                let runtime = self.runtime();
                let window = runtime.windows.get(&root).copied().unwrap_or((0, 0, 0));
                let last = runtime.changed.get(&root).copied().unwrap_or(0);
                (window.0, window.1, window.2, last)
            };
            // The pin's `Backup` flag and `IsAttachment`, both read from the
            // registry. The seat takes the group out of backup: the only path
            // to `AttachToAgent` is `AttachObjectInternal`, which first calls
            // `group.DetachFromBackup()` (`AttachmentsModule.cs` 709 — a rez
            // from inventory arrives through 1359 into the same method), and
            // that unsubscribes `ProcessBackup` and sets `Backup = false`
            // (`SceneObjectGroup.cs` 4786–4795), so `ProcessBackup` returns at
            // 3224–3229 on `!Backup` before its `isTimeToPersist() ||
            // forcedBackup` test (3294): the pin never stores a worn group,
            // forced or not. Ferroan carries no per-group flag, so the
            // registry — the group-side `IsAttachment` — answers for it here;
            // the drop-to-ground path's `AttachToBackup`
            // (`AttachmentsModule.cs` 885) is the lift, which for Ferroan is
            // `clear_attachment`. No runtime guard is held here, which
            // `is_attachment`'s own lock needs (Q571a).
            let attached = self.is_attachment(root);
            let facts = crate::persist::BackupFacts {
                backup: !attached,
                deleted: false,
                in_transit: self.in_transit(root),
                uuid_zero: root_part.uuid.is_nil(),
                temporary: root_part.flags & TEMPORARY_ON_REZ != 0,
                selected: self.group_selected(root),
                // `isTimeToPersist` returns false for `IsAttachment`
                // (`SceneObjectGroup.cs` 293–296), and the attach already took
                // the group out of the store (`DeleteFromStorage`,
                // `AttachmentsModule.cs` 1130), so a seated group's later
                // edits do not reach the region store. The forced save does
                // not either: the seat's `DetachFromBackup` (709) is what the
                // `backup` fact above reads, and `ProcessBackup` returns on
                // `!Backup` (3224–3229) before the forced test (3294).
                attachment: attached,
                dirty: true,
                use_backup: policy.use_backup,
                forced,
                shutting_down,
                min_ticks,
                max_ticks,
                now,
                last_changed: last,
                first_changed: first,
            };
            if !crate::persist::persists(&facts) {
                continue;
            }
            let rewritten = self.rewrite_attach_state(root, &mut group);
            crate::persist::stamp_backup_copy(&mut group, &mut *clock);
            self.stamp_linkset_column(root, &mut group);
            self.stamp_media_columns(&mut group);
            prepared.full.extend(rewritten);
            prepared.batch.save.push(group);
            prepared.roots.push(root);
        }
        prepared.batch.delete.retain(|uuid| {
            !prepared
                .batch
                .save
                .iter()
                .any(|group| group.parts.first().is_some_and(|part| part.uuid == *uuid))
        });
        prepared
    }

    /// The `prims.linksetdata` cell this backup carries (Q668, the write half
    /// of the column bridge): the root's live store, serialised, or nothing.
    ///
    /// Both C# stores bind the part's live field and nothing else. MySQL
    /// (`MySQLSimulationData.cs` 1765–1771) tests `prim.LinksetData is not
    /// null` and then adds `SerializeLinksetData`, or adds a null parameter;
    /// PostgreSQL (`PGSQLSimulationData.cs` 1982–1985) does the same through
    /// `CreateParameter`, which turns a null argument into empty text
    /// (`PGSQLManager.cs` 269). `SerializeLinksetData` (`LinksetData.cs`
    /// 60–67) answers null for a null `Data` and for an empty store, so a null
    /// store and an empty store both reach the cell as NULL on MySQL and as
    /// empty text on PostgreSQL, and the two backends' binds keep that
    /// difference (`persist.rs` 760, `persist_mysql.rs` 378,
    /// `persist_pgsql.rs` 398).
    ///
    /// The overlay at [`RuntimeObjects::linkset`] is that field: [`Self::admit`]
    /// reads a stored cell into it and [`Self::linkset_write`] creates it the
    /// way `??= new LinksetData()` does, so an entry here is a non-null store
    /// and no entry is the pin's null. [`LinksetStore::to_column`] is therefore
    /// the whole figure, and the stored text the load passed through is not
    /// carried alongside it — the pin re-serialises what it loaded rather than
    /// echoing the cell, and a cell this bridge did not read into a store
    /// (NULL, whitespace, or one `DeserializeLinksetData` answers no store for)
    /// is a cell the pin writes as NULL too. A cell past
    /// [`LinksetStore::column_past_bound`] is the one exception the match below
    /// makes: the pin bounds nothing, so it would load that cell and
    /// re-serialise it, Ferroan cannot, and the text the load read stays rather
    /// than being deleted by a bound on a read (Q668).
    ///
    /// Only the root is stamped. The overlay is keyed by the root's local id,
    /// as the pin's `SceneObjectGroup.LinksetData` re-reads off the root part,
    /// and a child's own cell is not addressable by any `llLinksetData*` call;
    /// it keeps the text the load read, which is byte-exact against the cell
    /// the store holds.
    fn stamp_linkset_column(&self, root: u32, group: &mut crate::ObjectGroup) {
        let column = {
            let Some(root_part) = group.parts.first() else {
                return;
            };
            let loaded = root_part.raw.linkset_data.as_deref();
            match self.runtime().linkset.get(&root) {
                Some(store) => store.to_column(),
                // No entry, so the cell is the pin's null store and nothing is
                // written for it — unless the load refused the cell on the bound
                // rather than on the document. A NULL cell, a whitespace cell and
                // a document `DeserializeLinksetData` 69–115 catches are all
                // null at the pin, which writes nothing for them and so does
                // this. A cell past [`LinksetStore::column_past_bound`] is the
                // one figure where the two cannot be equal (the other is a
                // document the pin parses where `from_column` refuses, recorded
                // in docs/found/Q668.md), because the pin bounds
                // nothing and would load it and re-serialise it; Ferroan cannot
                // load it, and deleting it would turn a bound on a read into a
                // loss of the cell, so the text the load read stays (Q668).
                None if loaded.is_some_and(LinksetStore::column_past_bound) => return,
                None => None,
            }
        };
        if let Some(part) = group.parts.first_mut() {
            part.raw.linkset_data = column;
        }
    }

    /// The `shapes.media` cell every part of this group writes from its live
    /// face list, as [`Self::stamp_linkset_column`] does for the root's
    /// `prims.linksetdata`.
    ///
    /// The pin serialises the live shape field for every prim it writes
    /// (`SQLiteSimulationData.cs` 2666–2667 at Pin10 `7dbaf74dd6`) and reads that
    /// cell back into the shape at 2613–2614, so a group that arrives by asset
    /// and is written without ever being re-loaded would lose a populated face
    /// list: the asset's `<Media>` element is parsed into
    /// `shape.media_entries` (`crates/ferroan-scene/src/xml_read.rs` 616, from
    /// `SceneObjectSerializer.ProcessShpMedia` 1577–1589, which assigns the live
    /// `shp.Media`), while `ObjectRaw.media` — the text the row writer binds at
    /// `crates/ferroan-scene/src/persist.rs` 1339, and `persist_pgsql.rs` 451
    /// for the other backend — is only ever filled by a load. Every part is
    /// stamped and not only the root, because media is a per-part field and the
    /// shape row is built per part.
    ///
    /// A part with no live list keeps the text its load read. That is the pin's
    /// figure and not only a keep: `MediaList.FromXml` 1631–1638 answers null for
    /// an empty list, so the pin's `s.Media` is null and its row keeps DBNull
    /// exactly where Ferroan's `media_entries` is `None` and `raw.media` stays
    /// what the load read — including a document the parse refused, which a
    /// deletion would turn into a loss (Q668).
    fn stamp_media_columns(&self, group: &mut crate::ObjectGroup) {
        for part in group.parts.iter_mut() {
            if let Some(text) = crate::xml::media_column(part.shape.media_entries.as_deref()) {
                part.raw.media = Some(text);
            }
        }
    }

    pub(crate) fn commit_backup(&self, roots: &[u32]) {
        let mut runtime = self.runtime();
        for root in roots {
            runtime.dirty.remove(root);
            runtime.windows.remove(root);
        }
    }

    pub(crate) fn restore_deletes(&self, deletes: &[Uuid]) {
        for uuid in deletes {
            self.queue_storage_delete(*uuid);
        }
    }

    fn drop_dirty(&self, root: u32) {
        let mut runtime = self.runtime();
        runtime.dirty.remove(&root);
        runtime.windows.remove(&root);
    }

    /// The group the backup would save for `root`: a runtime linkset merged
    /// in link order with the metadata its commit carried, a runtime solo, or
    /// the admitted group with the text overlay applied (Q71). A child id and
    /// a hidden part have none. A `SetInertiaData` override rides on its
    /// part through `view` in the admitted branch and through the live parts
    /// in the runtime one, so every serialized row carries it as the pin's
    /// per-part serializer does (`SceneObjectSerializer.cs` 1766). The
    /// admin XML save (Q734) reads the same snapshot the backup does, so the
    /// document the remote admin writes cannot drift from the rows the store
    /// keeps.
    pub(crate) fn snapshot_group(&self, root: u32) -> Option<crate::ObjectGroup> {
        {
            let runtime = self.runtime();
            if let Some(prim) = runtime.parts.get(&root) {
                // A member of a runtime linkset has no snapshot of its own:
                // the backup and the take save the group its root carries,
                // mirroring the admitted branch's child refusal below (Q71).
                if runtime
                    .link_of
                    .get(&root)
                    .is_some_and(|group_root| *group_root != root)
                {
                    return None;
                }
                let parts: Vec<ObjectPart> = match runtime.link_order.get(&root) {
                    Some(order) => order
                        .iter()
                        .filter_map(|id| runtime.parts.get(id))
                        .map(|member| member.part.clone())
                        .collect(),
                    None => vec![prim.part.clone()],
                };
                let (from_item_id, rez_parameter) = runtime
                    .link_meta
                    .get(&root)
                    .cloned()
                    .unwrap_or((Uuid::nil(), None));
                return Some(crate::ObjectGroup {
                    from_item_id,
                    rez_parameter,
                    parts,
                });
            }
        }
        if let Some(&index) = self.by_local_id.get(&root) {
            if self.parts[index].part != 0 {
                return None;
            }
            let group_index = self.parts[index].group;
            let stored = &self.groups[group_index];
            // The row is immutable, so a `FromItemID` the ground detach zeroed
            // (866) or an attach's inventory copy set (1205) is read out of the
            // overlays ahead of it: the backup, the crossing, the take and the
            // buy copy all serialize this snapshot, and none of them may put
            // back the item id whose inventory row the detach's 891 delete
            // already took, nor drop the one whose row the attach's copy made
            // and whose inventory row the two ground doors then read (Q571d,
            // Q512). The two overlays are mutually exclusive. The guard is scoped
            // to the read: the part loop below reaches `hidden`, `view` and
            // `with_edits`, each of which takes the same lock.
            let from_item_id = {
                let runtime = self.runtime();
                if let Some(&named) = runtime.from_item_named.get(&root) {
                    named
                } else if runtime.from_item_zeroed.contains(&root) {
                    Uuid::nil()
                } else {
                    stored.from_item_id
                }
            };
            let mut parts = Vec::with_capacity(stored.parts.len());
            for part in stored.parts.iter() {
                if self.hidden(part.local_id) {
                    return None;
                }
                let view = self.view(part.local_id)?;
                parts.push((*self.with_edits(Arc::clone(&view.part))).clone());
            }
            return Some(crate::ObjectGroup {
                from_item_id,
                rez_parameter: stored.rez_parameter.clone(),
                parts,
            });
        }
        None
    }

    /// `ProcessBackup`: a primitive root with a nonzero state is saved with
    /// `LastAttachPoint = State` and `State = 0`, and every part is scheduled.
    fn rewrite_attach_state(&self, root: u32, group: &mut crate::ObjectGroup) -> Vec<u32> {
        let Some(part) = group.parts.first_mut() else {
            return Vec::new();
        };
        if part.shape.pcode != 9 || part.shape.state == 0 {
            return Vec::new();
        }
        let state = part.shape.state;
        part.shape.last_attach_point = state;
        part.shape.state = 0;
        let Some((root_part, children)) = group.parts.split_first() else {
            return Vec::new();
        };
        let linkset = LinksetUpdateFlags::from_parts(root_part, children);
        let mut full = Vec::new();
        for part in &group.parts {
            let Some(view) = self.view(part.local_id) else {
                continue;
            };
            let revised = match view.update.as_ref() {
                Ok(block) => block.revise(part, &linkset, root, self.attachment(root)),
                Err(err) => Err(copy_update_error(err)),
            };
            let revised = Arc::new(revised);
            let mut runtime = self.runtime();
            if let Some(prim) = runtime.parts.get_mut(&part.local_id) {
                prim.part = part.clone();
                prim.update = revised;
            } else if self.by_local_id.contains_key(&part.local_id) {
                runtime.posed.insert(
                    part.local_id,
                    PosedPart {
                        part: Arc::new(part.clone()),
                        update: revised,
                    },
                );
            }
            full.push(part.local_id);
        }
        full
    }

    fn runtime(&self) -> MutexGuard<'_, RuntimeObjects> {
        self.runtime
            .lock()
            .unwrap_or_else(|poison| poison.into_inner())
    }

    /// The part with the admitted-part overlays applied: the name, the
    /// description and the sale, and a `SoundRadius` a trigger wrote back. A
    /// link commit bakes the overlays into the live part and drops the entries
    /// (Q71, Q710), and a `Sound` script edit consumes the flags and radius
    /// entries it rewrites, so neither store shadows the other (Q613).
    pub(crate) fn with_edits(&self, part: Arc<ObjectPart>) -> Arc<ObjectPart> {
        let runtime = self.runtime();
        let text = runtime.text.get(&part.local_id);
        let sale = runtime.sale.get(&part.local_id);
        let radius = runtime.sound_radius.get(&part.local_id).copied();
        let flags = runtime.sound_flags.get(&part.local_id).copied();
        let queueing = runtime.sound_queueing.get(&part.local_id).copied();
        if text.is_none()
            && sale.is_none()
            && radius.is_none()
            && flags.is_none()
            && queueing.is_none()
        {
            return part;
        }
        let mut owned = (*part).clone();
        if let Some((name, description)) = text {
            if let Some(name) = name {
                owned.name.clone_from(name);
            }
            if let Some(description) = description {
                owned.description.clone_from(description);
            }
        }
        if let Some((sale_type, sale_price)) = sale {
            owned.sale_type = *sale_type;
            owned.sale_price = *sale_price;
        }
        if let Some(radius) = radius {
            owned.sound_radius = radius;
        }
        if let Some(flags) = flags {
            owned.sound_flags = flags;
        }
        if let Some(queueing) = queueing {
            owned.sound_queueing = queueing;
        }
        Arc::new(owned)
    }
}

fn cut_description(text: &str) -> String {
    if text.len() <= DESCRIPTION_LIMIT {
        return text.to_owned();
    }
    text[..text.floor_char_boundary(DESCRIPTION_LIMIT)].to_owned()
}

#[cfg(test)]
mod media_read_tests {
    use std::sync::Arc;

    use ferroan_diag::OBJECT_MEDIA_LLSD;
    use uuid::Uuid;

    use super::{MEDIA_MIN_FACE_BYTES, MEDIA_REPLY_CAP, StoredScene};
    use crate::PhysicsScaleLimits;
    use crate::payloads::MediaFace;

    /// One stored face, the shape `parse_media` gives a default entry.
    fn face() -> MediaFace {
        MediaFace {
            alt_image_enable: false,
            auto_loop: false,
            auto_play: false,
            auto_scale: false,
            auto_zoom: false,
            controls: 0,
            current_url: Some("https://one.example/a".to_owned()),
            first_click_interact: false,
            height_pixels: 0,
            home_url: None,
            perms_control: 0,
            perms_interact: 0,
            whitelist: None,
            whitelist_enable: false,
            width_pixels: 0,
        }
    }

    /// The `refuse` counter `ferroan_diag` keeps for one limit id, read from
    /// the same metrics text the region's status serves. No other test in this
    /// crate raises `region.object-media-llsd` — the capability's own tests are
    /// in another crate's binary — so a delta over it is sound here.
    fn refuse_count(snapshot: &str, limit: &str) -> u64 {
        let prefix = format!("ferroan_limit_hits_total{{limit=\"{limit}\",action=\"refuse\"}} ");
        snapshot
            .lines()
            .find_map(|line| line.strip_prefix(&prefix)?.parse().ok())
            .unwrap_or(0)
    }

    /// The read refuses a stored list too long to answer before it copies the
    /// part, and reads one that just fits. The two parts straddle the cap at
    /// the smallest face the reply writes: one entry more is refused with
    /// `region.object-media-llsd` reported, one entry fewer is read with its
    /// list intact. This is the observable that separates the pre-filter from
    /// the capability's floor — through `ObjectMedia::handle` both answer the
    /// same bad request, and only the read returning `None` here says the copy
    /// was spared. Without the pre-filter the long part would be copied and
    /// answered and this test would be red.
    #[test]
    fn a_stored_list_too_long_to_answer_is_refused_before_the_read_copies_it() {
        let under = MEDIA_REPLY_CAP / MEDIA_MIN_FACE_BYTES;
        let over = under + 1;
        assert!(under.saturating_mul(MEDIA_MIN_FACE_BYTES) <= MEDIA_REPLY_CAP);
        assert!(over.saturating_mul(MEDIA_MIN_FACE_BYTES) > MEDIA_REPLY_CAP);

        let mut long = crate::xml::blank_part();
        long.uuid = Uuid::from_u128(0x6081);
        long.owner_id = Uuid::from_u128(0x210);
        long.shape.media_entries = Some(vec![Some(face()); over]);
        let mut short = crate::xml::blank_part();
        short.uuid = Uuid::from_u128(0x6082);
        short.owner_id = Uuid::from_u128(0x210);
        short.shape.media_entries = Some(vec![Some(face()); under]);

        let mut next = 10u32;
        let scene = StoredScene::admit(
            Arc::new(vec![crate::ObjectGroup {
                from_item_id: Uuid::nil(),
                rez_parameter: None,
                parts: vec![long, short],
            }]),
            None,
            PhysicsScaleLimits::default(),
            true,
            false,
            || {
                let id = next;
                next += 1;
                id
            },
        );

        let before = ferroan_diag::metrics();
        assert!(
            scene.media_facts(Uuid::from_u128(0x6081)).is_none(),
            "a list whose count cannot fit the cap must be refused before the copy"
        );
        let after = ferroan_diag::metrics();
        assert_eq!(
            refuse_count(&after, OBJECT_MEDIA_LLSD),
            refuse_count(&before, OBJECT_MEDIA_LLSD) + 1,
            "the refusal must report region.object-media-llsd"
        );

        let facts = scene
            .media_facts(Uuid::from_u128(0x6082))
            .expect("a list that just fits the cap is read");
        assert_eq!(facts.entries.as_ref().map(Vec::len), Some(under));
    }
}

#[cfg(test)]
mod appearance_tests {
    use std::sync::Arc;

    use super::StoredScene;
    use crate::PhysicsScaleLimits;
    use crate::prim_appearance::{AppearanceEdit, shape_fields};

    fn linkset() -> (StoredScene, u32, u32) {
        let mut root = crate::xml::blank_part();
        root.uuid = uuid::Uuid::from_u128(1);
        let mut child = crate::xml::blank_part();
        child.uuid = uuid::Uuid::from_u128(2);
        let mut next = 10u32;
        let scene = StoredScene::admit(
            Arc::new(vec![crate::ObjectGroup {
                from_item_id: uuid::Uuid::nil(),
                rez_parameter: None,
                parts: vec![root, child],
            }]),
            None,
            PhysicsScaleLimits::default(),
            true,
            false,
            || {
                let id = next;
                next += 1;
                id
            },
        );
        let root_id = scene.groups[0].parts[0].local_id;
        let child_id = scene.groups[0].parts[1].local_id;
        (scene, root_id, child_id)
    }

    /// A group admitted from storage with the given `LinkNum`s, in storage
    /// order, and the local ids in that same order.
    fn numbered_linkset(link_nums: &[i32]) -> (StoredScene, Vec<u32>) {
        let mut parts: Vec<crate::ObjectPart> = Vec::new();
        for (index, link_num) in link_nums.iter().enumerate() {
            let mut part = crate::xml::blank_part();
            part.uuid = uuid::Uuid::from_u128(100 + u128::try_from(index).unwrap_or(0));
            part.link_num = *link_num;
            parts.push(part);
        }
        let mut next = 10u32;
        let scene = StoredScene::admit(
            Arc::new(vec![crate::ObjectGroup {
                from_item_id: uuid::Uuid::nil(),
                rez_parameter: None,
                parts,
            }]),
            None,
            PhysicsScaleLimits::default(),
            true,
            false,
            || {
                let id = next;
                next += 1;
                id
            },
        );
        let ids: Vec<u32> = scene.groups[0]
            .parts
            .iter()
            .map(|part| part.local_id)
            .collect();
        (scene, ids)
    }

    /// `GetLinkParts`' `default` branch guards its `GetLinkNumPart` call with
    /// `linknumber > 1 && linknumber <= group.PrimCount` (`LSLSystemAPI.cs`
    /// 7072-7077 at Pin10), so a number past the group's part count selects
    /// nothing even when a part carries that stored number — the fallback scan
    /// inside `GetLinkNumPart` (`SceneObjectGroup.cs` 4209-4213) is never
    /// reached for it. Without the guard in [`StoredScene::link_parts`] the
    /// scan answers that part, and a script writes to a prim the pin does not
    /// address.
    #[test]
    fn a_link_number_past_the_part_count_selects_nothing() {
        // Two parts, the child's stored link number past the count.
        let (scene, ids) = numbered_linkset(&[1, 5]);
        assert_eq!(
            scene.link_parts(ids[0], 5),
            Vec::<u32>::new(),
            "5 is past a two-part group, however that part is numbered"
        );
        assert_eq!(
            scene.link_parts(ids[0], 2),
            Vec::<u32>::new(),
            "no part carries link number 2"
        );

        // The guard does not close the path: three parts numbered 1, 2 and 3,
        // and 3 is the part at that index.
        let (scene, ids) = numbered_linkset(&[1, 2, 3]);
        assert_eq!(scene.link_parts(ids[0], 3), vec![ids[2]]);

        // A number inside the count whose index does not carry it still reaches
        // the pin's fallback scan, which finds the part by its link number.
        let (scene, ids) = numbered_linkset(&[1, 1, 2]);
        assert_eq!(
            scene.link_parts(ids[0], 2),
            vec![ids[2]],
            "the index test fails and the scan answers"
        );

        // 0 and LINK_ROOT are the root, and a negative number that is not one
        // of the four selectors is nothing.
        let (scene, ids) = numbered_linkset(&[1, 2]);
        assert_eq!(scene.link_parts(ids[0], 0), vec![ids[0]]);
        assert_eq!(scene.link_parts(ids[0], 1), vec![ids[0]]);
        assert_eq!(scene.link_parts(ids[0], -5), Vec::<u32>::new());
    }

    /// `GetLinkNumPart` reads `m_parts.GetArray()` twice — the position check
    /// at `parts[linknum - 1]` and the scan under it (`SceneObjectGroup.cs`
    /// 4201-4213) — and that array is the group's storage order
    /// (`MapAndArray.cs` 168-179 copies `m_dict.Values`), never the
    /// `OrderBy(p => p.LinkNum)` order the set-shaped selectors walk
    /// (`LSLSystemAPI.cs` 7057-7064). Admission keeps the two apart the same
    /// way: `PartsInLinkOrder` sorts only the runtime list and "the
    /// store-facing group retains its original array" (Q71). Where two stored
    /// parts share a link number the two orders name different parts, and the
    /// default branch must read the storage one, because `llSetLinkColor` and
    /// `llSetLinkAlpha` paint whatever it answers. The last assert of each
    /// case holds the set-shaped selectors to the sorted order, so a change
    /// that sorted everything, or stopped sorting, fails here too.
    #[test]
    fn a_repeated_link_number_resolves_in_storage_order() {
        // The fixture's own premise, read before the answer it is asked for:
        // the stored numbers are the ones given, in the order given, and the
        // ids come back in that same storage order.
        let premise = |scene: &StoredScene, ids: &[u32], want: &[i32]| {
            let got: Vec<Option<i32>> = ids.iter().map(|&id| scene.part_link_num(id)).collect();
            assert_eq!(got, want.iter().copied().map(Some).collect::<Vec<_>>());
        };

        // `[2, 2, 1]` in storage order: the pin's index is 1 and `parts[1]`
        // carries 2, so link 2 is the *second* of the two 2s. Sorting first
        // moves the trailing 1 in front and puts the first 2 at index 1, where
        // its own position check then succeeds.
        let (scene, ids) = numbered_linkset(&[2, 2, 1]);
        premise(&scene, &ids, &[2, 2, 1]);
        assert_eq!(
            scene.link_parts(ids[0], 2),
            vec![ids[1]],
            "the pin indexes m_parts in storage order, so parts[1] is the second 2"
        );
        assert_eq!(
            scene.link_parts(ids[0], 3),
            Vec::<u32>::new(),
            "no part carries 3, past the position check and the scan alike"
        );
        assert_eq!(
            scene.link_parts(ids[0], StoredScene::LINK_SET),
            vec![ids[2], ids[0], ids[1]],
            "LINK_SET still orders by LinkNum, stable within one number"
        );

        // `[2, 3, 2]` in storage order: the position check reads `parts[1]`,
        // which carries 3, so the pin falls to its scan and answers the first
        // 2 in storage order. The sorted vector puts the later 2 at index 1,
        // where its own position check then succeeds on the wrong part.
        let (scene, ids) = numbered_linkset(&[2, 3, 2]);
        premise(&scene, &ids, &[2, 3, 2]);
        assert_eq!(
            scene.link_parts(ids[0], 2),
            vec![ids[0]],
            "the pin's scan reaches the first 2 in storage order"
        );
        assert_eq!(
            scene.link_parts(ids[0], 3),
            vec![ids[1]],
            "link 3 is the part at the pin's index, and its number matches"
        );

        // `[3, 2, 2]`: the position check hits in storage order and names the
        // second slot, while the sorted vector's index 1 holds the other 2.
        // LINK_ALL_CHILDREN keeps the sorted order and drops the root, which
        // is the part at storage index 0 however it is numbered.
        let (scene, ids) = numbered_linkset(&[3, 2, 2]);
        premise(&scene, &ids, &[3, 2, 2]);
        assert_eq!(
            scene.link_parts(ids[0], 2),
            vec![ids[1]],
            "the pin's parts[1] carries 2 and answers there"
        );
        assert_eq!(
            scene.link_parts(ids[0], StoredScene::LINK_ALL_CHILDREN),
            vec![ids[1], ids[2]],
            "LINK_ALL_CHILDREN still orders by LinkNum and drops the root"
        );
    }

    #[test]
    fn a_child_shape_edit_restarts_the_root_rez_clock() {
        let (scene, root_id, child_id) = linkset();
        let before = scene.view(child_id).expect("child").part.shape.clone();
        let mut fields = shape_fields(&before);
        fields.path_begin = 1000;
        let effect = scene.apply_appearance(
            child_id,
            &AppearanceEdit::Shape {
                local_id: child_id,
                fields,
            },
        );
        assert!(effect.stored && effect.full && effect.child_shape);
        assert!(scene.rezzed_for_test(root_id) > 0);
        assert_eq!(
            scene
                .view(child_id)
                .expect("posed child")
                .part
                .shape
                .path_begin,
            1000
        );

        let (scene, root_id, _) = linkset();
        let mut fields = shape_fields(&scene.view(root_id).expect("root").part.shape);
        fields.path_begin = 500;
        let effect = scene.apply_appearance(
            root_id,
            &AppearanceEdit::Shape {
                local_id: root_id,
                fields,
            },
        );
        assert!(effect.stored && effect.child_shape);
        assert_eq!(scene.rezzed_for_test(root_id), 0);
    }

    fn light_edit(local_id: u32) -> AppearanceEdit {
        AppearanceEdit::Extra {
            local_id,
            kind: 0x20,
            in_use: true,
            data: vec![0; 16],
            floats: None,
        }
    }

    #[test]
    fn an_extra_edit_carries_animations_only_for_an_animesh_root() {
        let mesh = vec![1, 0x70, 0, 4, 0, 0, 0, 1, 0, 0, 0];
        let (scene, root_id, _) = linkset();
        let effect = scene.apply_appearance(root_id, &light_edit(root_id));
        assert!(effect.full && !effect.anim);

        let mut root = crate::xml::blank_part();
        root.uuid = uuid::Uuid::from_u128(1);
        root.animations = Some(Vec::new());
        root.shape.extra_params = mesh.clone();
        let mut child = crate::xml::blank_part();
        child.uuid = uuid::Uuid::from_u128(2);
        child.animations = Some(Vec::new());
        let mut next = 10u32;
        let scene = StoredScene::admit(
            Arc::new(vec![crate::ObjectGroup {
                from_item_id: uuid::Uuid::nil(),
                rez_parameter: None,
                parts: vec![root, child],
            }]),
            None,
            PhysicsScaleLimits::default(),
            true,
            false,
            || {
                let id = next;
                next += 1;
                id
            },
        );
        let root_id = scene.groups[0].parts[0].local_id;
        let child_id = scene.groups[0].parts[1].local_id;
        let root_effect = scene.apply_appearance(root_id, &light_edit(root_id));
        assert!(root_effect.full && root_effect.anim);
        let child_effect = scene.apply_appearance(child_id, &light_edit(child_id));
        assert!(child_effect.full && child_effect.anim);

        let mut plain = crate::xml::blank_part();
        plain.uuid = uuid::Uuid::from_u128(3);
        plain.animations = Some(Vec::new());
        let mut next = 20u32;
        let scene = StoredScene::admit(
            Arc::new(vec![crate::ObjectGroup {
                from_item_id: uuid::Uuid::nil(),
                rez_parameter: None,
                parts: vec![plain],
            }]),
            None,
            PhysicsScaleLimits::default(),
            true,
            false,
            || {
                let id = next;
                next += 1;
                id
            },
        );
        let id = scene.groups[0].parts[0].local_id;
        let effect = scene.apply_appearance(id, &light_edit(id));
        assert!(effect.full && !effect.anim);
    }
}

#[cfg(test)]
mod flag_tests {
    use std::sync::Arc;

    use ferroan_types::{
        PERM_ALL_AND_EXPORT, PERM_COPY, PERM_EXPORT, PERM_MODIFY, PERM_MOVE, PERM_TRANSFER,
    };

    use super::StoredScene;
    use crate::PhysicsScaleLimits;
    use crate::entity_queue::FULL_UPDATE;
    use crate::prim_flags::PrimFlagEdit;
    use crate::prim_update::{LinksetUpdateFlags, StoredPrimUpdate};

    fn owned_linkset() -> (StoredScene, u32, u32) {
        let owner = uuid::Uuid::from_u128(0x210);
        let mut root = crate::xml::blank_part();
        root.uuid = uuid::Uuid::from_u128(1);
        root.owner_id = owner;
        root.base_mask = PERM_ALL_AND_EXPORT;
        root.owner_mask = PERM_ALL_AND_EXPORT;
        root.next_owner_mask = PERM_MOVE | PERM_TRANSFER;
        let mut child = root.clone();
        child.uuid = uuid::Uuid::from_u128(2);
        let mut next = 10u32;
        let scene = StoredScene::admit(
            Arc::new(vec![crate::ObjectGroup {
                from_item_id: uuid::Uuid::nil(),
                rez_parameter: None,
                parts: vec![root, child],
            }]),
            None,
            PhysicsScaleLimits::default(),
            true,
            false,
            || {
                let id = next;
                next += 1;
                id
            },
        );
        let root_id = scene.groups[0].parts[0].local_id;
        let child_id = scene.groups[0].parts[1].local_id;
        (scene, root_id, child_id)
    }

    /// A cache-on region keeps the compressed payload through an edit. The
    /// child's texture animation is past the full block's u8 prefix, so it
    /// can only leave compressed once the edit window closes.
    #[test]
    fn an_edited_cached_part_keeps_its_compressed_payload() {
        let mut root = crate::xml::blank_part();
        root.uuid = uuid::Uuid::from_u128(1);
        root.owner_id = uuid::Uuid::from_u128(0x210);
        root.base_mask = PERM_ALL_AND_EXPORT;
        root.owner_mask = PERM_ALL_AND_EXPORT;
        let mut child = root.clone();
        child.uuid = uuid::Uuid::from_u128(2);
        child.texture_animation = vec![3; 300];
        let mut next = 10u32;
        let scene = StoredScene::admit(
            Arc::new(vec![crate::ObjectGroup {
                from_item_id: uuid::Uuid::nil(),
                rez_parameter: None,
                parts: vec![root, child],
            }]),
            None,
            PhysicsScaleLimits::default(),
            true,
            true,
            || {
                let id = next;
                next += 1;
                id
            },
        );
        let root_id = scene.groups[0].parts[0].local_id;
        let child_id = scene.groups[0].parts[1].local_id;
        let before = wire_crc(&scene, child_id);
        let effect = scene.apply_flag_edit(&PrimFlagEdit::Flags {
            local_id: root_id,
            use_physics: false,
            temporary: false,
            phantom: true,
            extra: None,
        });
        assert!(effect.stored);
        let view = scene.view(child_id).expect("child");
        let update = view.update.as_ref().as_ref().expect("update");
        assert!(!update.sends_full());
        let crc = update.wire_crc();
        assert_ne!(crc, before);
        let (_, data) = update
            .compressed_for(uuid::Uuid::nil())
            .expect("compressed payload");
        assert_eq!(
            data,
            crate::compressed_update::payload(&view.part, child_id, root_id, crc)
        );
        assert!(!scene.viewer_cachable(root_id, 0));
        assert!(scene.viewer_cachable(root_id, i64::MAX));
    }

    /// `IsAttachment` read through every group-side reader, with the mark
    /// injected by the writer the attach path drives (Q571a). The shape half of
    /// `IsAttachmentCheckFull` is false throughout — `blank_part` carries no
    /// primitive state — so each assertion below can only pass on the registry,
    /// and each fails on an implementation that keeps reading the shape alone.
    #[test]
    fn an_injected_attachment_is_read_by_every_group_side_reader() {
        let (scene, root_id, child_id) = owned_linkset();
        let later = i64::MAX;
        // Before the mark: not an attachment, and on the cachable side.
        assert!(!scene.is_attachment(root_id));
        assert!(
            !scene.is_attachment(child_id),
            "a member resolves to its root"
        );
        assert!(!scene.attachment_check_full(root_id));
        assert!(scene.viewer_cachable(root_id, later));
        assert!(!scene.describe(root_id).expect("facts").attachment);

        scene.set_attachment(root_id, 4);

        assert!(scene.is_attachment(root_id));
        assert!(
            scene.is_attachment(child_id),
            "a member resolves to its root"
        );
        assert!(scene.attachment_check_full(root_id));
        // `IsViewerCachable` (`SceneObjectGroup.cs` 199–210) reads
        // `!IsAttachmentCheckFull()`, so a worn group is never cached.
        assert!(!scene.viewer_cachable(root_id, later));
        // `PartFacts.attachment` is the one field the delete-all skip
        // (`Scene.DeleteAllSceneObjects`, `Scene.cs` 2895), the two delete
        // refusals (`PermissionsModule.CanDeleteObject` 1266 and
        // `CanDeleteObjectByIDs` 1305) and the archive and backup skips
        // (`ArchiveWriteRequest.cs` 238 and `SceneObjectGroup.isTimeToPersist`,
        // `SceneObjectGroup.cs` 293–296) all read.
        assert!(scene.describe(root_id).expect("facts").attachment);
        assert!(
            scene.describe(child_id).expect("child facts").attachment,
            "a member reports its root's flag"
        );

        scene.clear_attachment(root_id);
        assert!(!scene.is_attachment(root_id));
        assert!(scene.viewer_cachable(root_id, later));
        assert!(!scene.describe(root_id).expect("facts").attachment);
    }

    /// The registry answers the seated point and the stored byte answers the
    /// unseated root (Q571a, the review's third finding). The pin's
    /// `AttachmentPoint` getter reads `m_rootPart.Shape.State`
    /// (`SceneObjectGroup.cs` 448–451) and its setter writes that byte on a
    /// mutable part (453–457), so at the pin the flag and the byte are always
    /// written together and the getter never disagrees with the seat. An
    /// admitted root here is immutable, so `set_attachment` writes the
    /// registry only: seated at 4 over a zero stored byte, the point the
    /// terse block's byte 4 is built from must answer 4, and before the
    /// registry read this leg answered the stored 0 — "worn, at point 0" —
    /// while `is_attachment` said worn. The control legs pin both sources:
    /// an unseated root reads its stored byte, as the pin's getter does for
    /// every group, and the lift restores that read.
    #[test]
    fn an_admitted_root_seated_at_a_point_reads_its_point_back() {
        let (scene, root_id, child_id) = owned_linkset();
        // An unseated root reads its stored byte.
        assert_eq!(scene.attachment_point(root_id), 0);
        assert_eq!(scene.attachment_point(child_id), 0);

        scene.set_attachment(root_id, 4);
        assert!(scene.is_attachment(root_id));
        assert_eq!(
            scene.attachment_point(root_id),
            4,
            "the seated point answers from the registry, not the stored byte"
        );
        assert_eq!(
            scene.attachment_point(child_id),
            4,
            "a member reads its root's entry"
        );

        scene.clear_attachment(root_id);
        assert!(!scene.is_attachment(root_id));
        assert_eq!(
            scene.attachment_point(root_id),
            0,
            "the lift restores the byte read"
        );

        // The byte source keeps answering an unseated root with a nonzero
        // stored byte, the half of `IsAttachmentCheckFull` the admission-time
        // span test reads.
        let mut root = crate::xml::blank_part();
        root.uuid = uuid::Uuid::from_u128(51);
        root.shape.pcode = 9;
        root.shape.state = 7;
        let mut next = 10u32;
        let stored = StoredScene::admit(
            Arc::new(vec![crate::ObjectGroup {
                from_item_id: uuid::Uuid::nil(),
                rez_parameter: None,
                parts: vec![root],
            }]),
            None,
            PhysicsScaleLimits::default(),
            true,
            false,
            || {
                let id = next;
                next += 1;
                id
            },
        );
        let stored_id = stored.groups[0].parts[0].local_id;
        assert!(!stored.is_attachment(stored_id));
        assert_eq!(
            stored.attachment_point(stored_id),
            7,
            "an unseated root still reads its stored byte"
        );
    }

    /// Reader 8's word must be the seated word in the block the writer sends,
    /// not only in the builder (Q571a, the review's second finding: the flip
    /// was tested at `client_flags.rs`'s builder, never through the writer).
    /// At the pin `GetObjectPermissions` returns 0 for a worn group that is
    /// not the viewer's, before any friend, group or everyone path
    /// (`PermissionsModule.cs` 961 and 1014), while an unseated friend gets
    /// the owner's word (969–970). The expected words are the pin's, not this
    /// crate's: the committed permissions oracle records the friend's word for
    /// this group unseated (`friend-with-modify-rights`) and seated
    /// (`attachment-friend`), and the scene below carries the same inputs that
    /// case carries — the same masks, the case's flags, the owner-and-friend
    /// relationship — so the cached block's word must equal the recorded word
    /// at every step. The word bits `client_flags.rs` holds privately are the
    /// code under test and are not copied here. A seat that revises nothing
    /// leaves the friend's word in both cached blocks and the seated legs go
    /// red.
    #[test]
    fn seating_rebuilds_the_permission_word_the_full_update_sends() {
        use crate::client_flags::{PermissionMode, ViewerPermissions};

        // The two recorded words for the friend case, seated and unseated.
        #[derive(serde::Deserialize)]
        struct Permissions {
            cases: Vec<Case>,
        }
        #[derive(serde::Deserialize)]
        struct Case {
            input: CaseInput,
            expected: CaseExpected,
        }
        #[derive(serde::Deserialize)]
        struct CaseInput {
            name: String,
        }
        #[derive(serde::Deserialize)]
        #[serde(rename_all = "camelCase")]
        struct CaseExpected {
            generate_client_flags: u32,
        }
        let fixture: Permissions =
            serde_json::from_str(include_str!("../../../fixtures/permissions/objects.json"))
                .unwrap();
        let recorded = |name: &str| {
            fixture
                .cases
                .iter()
                .find(|case| case.input.name == name)
                .map(|case| case.expected.generate_client_flags)
                .unwrap_or_else(|| panic!("the fixture carries {name}"))
        };
        let unseated_word = recorded("friend-with-modify-rights");
        let seated_word = recorded("attachment-friend");

        // The oracle case's inputs: the owner's word with the friend grant,
        // the case's flags, and a member to rebuild with.
        let owner = uuid::Uuid::from_u128(0x210);
        let mut root = crate::xml::blank_part();
        root.uuid = uuid::Uuid::from_u128(1);
        root.owner_id = owner;
        root.base_mask = PERM_ALL_AND_EXPORT;
        root.owner_mask = PERM_ALL_AND_EXPORT;
        root.next_owner_mask = PERM_MOVE | PERM_TRANSFER;
        root.flags = 1024;
        root.group_id = uuid::Uuid::from_u128(3);
        let mut child = root.clone();
        child.uuid = uuid::Uuid::from_u128(2);
        let mut next = 10u32;
        let scene = StoredScene::admit(
            Arc::new(vec![crate::ObjectGroup {
                from_item_id: uuid::Uuid::nil(),
                rez_parameter: None,
                parts: vec![root, child],
            }]),
            None,
            PhysicsScaleLimits::default(),
            true,
            false,
            || {
                let id = next;
                next += 1;
                id
            },
        );
        let root_id = scene.groups[0].parts[0].local_id;
        let child_id = scene.groups[0].parts[1].local_id;
        let friend = ViewerPermissions {
            agent: uuid::Uuid::from_u128(0x999),
            is_god: false,
            mode: PermissionMode::Enforce,
            friend_grant_from: Some(owner),
            membership: None,
        };
        let word = |id: u32| {
            let view = scene.view(id).expect("view");
            view.update
                .as_ref()
                .as_ref()
                .expect("update")
                .viewer_update_flags(friend)
        };

        // Control: the unseated friend gets the owner's word, root and member.
        assert_eq!(
            word(root_id),
            unseated_word,
            "the friend path returns the owner's word while unseated"
        );
        assert_eq!(word(child_id), unseated_word);

        scene.set_attachment(root_id, 4);
        assert_eq!(
            word(root_id),
            seated_word,
            "a worn group is not the viewer's to edit (PermissionsModule.cs 961)"
        );
        assert_eq!(
            word(child_id),
            seated_word,
            "the member's block is rebuilt with the group's fact"
        );

        scene.clear_attachment(root_id);
        assert_eq!(word(root_id), unseated_word, "the lift restores the word");
        assert_eq!(word(child_id), unseated_word, "the member's word is back");
    }

    /// A group that leaves the region leaves no mark behind. `remove_group` is
    /// the one root-removal path — `delete_at_edge` (3680) and the transit
    /// delete both reach it — and it retires every other per-root runtime map
    /// there, so the attachment registry is retired with them. This is the
    /// admitted branch: the root is in `by_local_id` and not in `runtime.parts`,
    /// which is the shape `set_attachment` takes for an admitted root, the one
    /// whose fact a presence query cannot answer. The local ids come from one
    /// region-wide allocator (`frame.rs` `LocalIds`), so an entry left behind
    /// would mark whatever group is later handed that id as an attachment
    /// (Q571a).
    #[test]
    fn a_removed_admitted_group_leaves_no_attachment_mark() {
        let (scene, root_id, child_id) = owned_linkset();
        scene.set_attachment(root_id, 4);
        assert!(scene.is_attachment(root_id));
        assert!(scene.is_attachment(child_id), "a member reads its root");

        assert!(scene.remove_group(root_id));

        assert!(
            !scene.is_attachment(root_id),
            "the mark is retired with the group, not left for the next id"
        );
        assert!(
            !scene.is_attachment(child_id),
            "a member resolves to its root, and the root holds nothing"
        );
        assert!(
            !scene.attachment_check_full(root_id),
            "neither half of the check survives the group"
        );
    }

    /// The change path reads the registry: `apply_change` takes `IsAttachment`
    /// from it, and `object_change`'s `schedule` then sends a worn group's terse
    /// update as a full one (`doChangeObject` and `ScheduleTerseUpdate`). The
    /// same edit on the same group schedules differently once it is seated, so a
    /// wrong implementation that keeps reading the admitted shape alone — which
    /// is false for this group — schedules terse both times (Q571a).
    #[test]
    fn a_seated_group_schedules_its_edit_as_a_full_update() {
        use crate::object_change::{Change, EditDecision, Offer};

        let (scene, root_id, _child_id) = owned_linkset();
        let decision = EditDecision {
            can_edit: true,
            can_move: true,
            can_entry: true,
        };
        let move_to = |x: f32| Change {
            kind: 0x01,
            position: [x, 0.0, 0.0],
            rotation: [0.0, 0.0, 0.0, 1.0],
            scale: [1.0, 1.0, 1.0],
        };
        let plain = scene.apply_change(root_id, move_to(4.0), decision);
        assert!(plain.changed);
        assert!(
            plain.offers.contains(&Offer::Terse(root_id)),
            "an unseated group's edit schedules terse: {:?}",
            plain.offers
        );

        scene.set_attachment(root_id, 4);
        let worn = scene.apply_change(root_id, move_to(8.0), decision);
        assert!(worn.changed);
        assert!(
            !worn.offers.contains(&Offer::Terse(root_id)),
            "a worn group's terse offer is sent as full: {:?}",
            worn.offers
        );
        assert!(
            worn.offers.contains(&Offer::Full(root_id)),
            "the full offer is there: {:?}",
            worn.offers
        );
        // An attachment never crosses (`IsAttachmentCheckFull`).
        assert_eq!(worn.cross, None);
    }

    #[test]
    fn physics_and_temporary_flags_change_viewer_cache_eligibility() {
        let (scene, root_id, child_id) = owned_linkset();
        let later = i64::MAX;
        assert!(scene.viewer_cachable(root_id, later));
        let effect = scene.apply_flag_edit(&PrimFlagEdit::Flags {
            local_id: root_id,
            use_physics: true,
            temporary: false,
            phantom: false,
            extra: None,
        });
        assert!(effect.stored && effect.full);
        assert!(effect.updated.contains(&root_id) && effect.updated.contains(&child_id));
        assert!(!effect.physics && !effect.root_always);
        assert_ne!(scene.view(root_id).expect("root").part.flags & 1, 0);
        assert_ne!(scene.view(child_id).expect("child").part.flags & 1, 0);
        assert!(!scene.viewer_cachable(root_id, later));

        let effect = scene.apply_flag_edit(&PrimFlagEdit::Flags {
            local_id: child_id,
            use_physics: false,
            temporary: true,
            phantom: false,
            extra: None,
        });
        assert!(effect.stored);
        assert!(!scene.viewer_cachable(root_id, later));
        scene.apply_flag_edit(&PrimFlagEdit::Flags {
            local_id: root_id,
            use_physics: false,
            temporary: false,
            phantom: true,
            extra: None,
        });
        assert!(scene.viewer_cachable(root_id, later));
        assert_ne!(scene.view(root_id).expect("root").part.flags & 0x400, 0);
    }

    /// `SceneObjectPart.AddFlag`'s deadline stamp (Q849): a `TemporaryOnRez` edit
    /// writes `ResetExpire` — `new TimeSpan(600000000)`, a minute ahead of the
    /// wall clock (`SceneObjectPart.cs` 2153-2156, the figure
    /// `persist.rs`'s `TICKS_PER_MINUTE` carries) — on **every** part of the
    /// linkset, because `SceneObjectGroup.UpdatePartFlags` fans `UpdatePrimFlags`
    /// out to all of them (`SceneObjectGroup.cs` 5443-5455) and each part's
    /// `AddFlag` stamps its own `m_expires` while the bit was clear
    /// (`SceneObjectPart.cs` 2158-2170). The child's entry decides nothing while
    /// the part is a child — `Scene.CleanTempObjects` reads the root's only
    /// (`Scene.cs` 6022-6025) — and it is kept for the delink, which hands the
    /// part object and its deadline on untouched (`SceneObjectGroup.cs` 4632).
    ///
    /// A second edit that finds the bit already on extends nothing:
    /// `UpdatePrimFlags` returns before `AddFlag` when nothing changed
    /// (4930-4965), and the transition test here reproduces `AddFlag`'s clear-bit
    /// guard. A sweep that drops the bit and a viewer that re-asserts it — the
    /// physics-refusal re-assert `StoredScene::clear_physics_refusal` makes —
    /// must not buy a minute.
    #[test]
    fn a_temporary_flag_edit_stamps_a_minute_on_every_part() {
        let (scene, root_id, child_id) = owned_linkset();
        assert_eq!(scene.temp_expiry_ticks(root_id), None);
        assert_eq!(scene.temp_expiry_ticks(child_id), None);

        let before = crate::viewer_cache::utc_ticks();
        let effect = scene.apply_flag_edit(&PrimFlagEdit::Flags {
            local_id: root_id,
            use_physics: false,
            temporary: true,
            phantom: false,
            extra: None,
        });
        assert!(effect.stored);
        let after = crate::viewer_cache::utc_ticks();
        for id in [root_id, child_id] {
            let expires = scene.temp_expiry_ticks(id).expect("the stamp");
            assert!(
                expires >= before + crate::persist::TICKS_PER_MINUTE
                    && expires <= after + crate::persist::TICKS_PER_MINUTE,
                "part {id} holds a minute from the clock the edit ran on: {expires}"
            );
        }

        let first = scene.temp_expiry_ticks(root_id).expect("the stamp");
        let child_first = scene.temp_expiry_ticks(child_id).expect("the stamp");
        scene.apply_flag_edit(&PrimFlagEdit::Flags {
            local_id: root_id,
            use_physics: false,
            temporary: true,
            phantom: false,
            extra: None,
        });
        assert_eq!(
            scene.temp_expiry_ticks(root_id),
            Some(first),
            "an edit that finds the bit on does not extend the deadline"
        );
        assert_eq!(
            scene.temp_expiry_ticks(child_id),
            Some(child_first),
            "nor does one for a member the fan-out already stamped"
        );
        // The two figures are a few ticks apart and not equal: `ResetExpire`
        // reads `DateTime.UtcNow` on every part it stamps
        // (`SceneObjectPart.cs` 2153-2156), so the pin's own linkset carries a
        // spread of a microsecond or two and not one deadline.
        assert!(
            (first - child_first).abs() < 10_000_000,
            "the two stamps are a minute apart from one clock read each, not a minute apart from each other: {first} and {child_first}"
        );

        // The candidate list answers the root alone, and this group is the dress
        // that needs the question asked: admitted through the store, so neither
        // part is in `link_of` and the runtime link map alone would read the
        // child as a root of its own group. `temp_expiry_roots` resolves both
        // layers (`is_expiry_root` over `root_local`), which is what the pin gets
        // for free from `GetEntities()` answering groups.
        assert_eq!(
            scene.temp_expiry_roots(),
            vec![root_id],
            "the stamped child is not a candidate while it is a child, although \
             the group was admitted and never linked at runtime"
        );
    }

    /// A delinked temporary part is the sweep's candidate of its own (Q849).
    /// `DelinkFromGroup` builds the new group around the part object it already
    /// holds and copies `Rezzed` onto it and nothing else (`SceneObjectGroup.cs`
    /// 4630-4632, the same line `note_temporary_expiry` cites), so the part
    /// carries the `m_expires` it had as a member into the group of one it
    /// becomes; and the pin's sweep then offers it, because `CleanTempObjects`
    /// walks `GetEntities()` and the delinked part is a `SceneObjectGroup` root
    /// now (6015-6025).
    ///
    /// The candidate list here is the deadline table and not an entity list, so
    /// "is a root now" is resolved after the delink and not read off the
    /// structure the group was admitted with. A startup-loaded group's parts are
    /// in `link_of` only once the frame links them, so a child delinked without
    /// ever being linked still answers the admitted structure as a member of the
    /// old root's group — the reading [`Self::root_local`] avoids by testing the
    /// runtime solos before the store, the order `root_mesh_flags` and
    /// `root_of_uuid` take. The runtime dress has the same cause: `dissolve`
    /// takes the member's `link_of` entry with it and `commit_solo` puts the part
    /// in `runtime.parts`, so the live answer is the solo's own id either way.
    #[test]
    fn a_delinked_temporary_part_is_a_candidate_of_its_own() {
        let (scene, root_id, child_id) = owned_linkset();
        let effect = scene.apply_flag_edit(&PrimFlagEdit::Flags {
            local_id: root_id,
            use_physics: false,
            temporary: true,
            phantom: false,
            extra: None,
        });
        assert!(effect.stored);
        // The fan-out stamped a minute on every part and set the bit on every
        // part, which is what makes the delink below hand a deadline on rather
        // than retire one (`note_temporary_expiry`, 11757-11769).
        for id in [root_id, child_id] {
            assert_ne!(
                scene.view(id).expect("the part views").part.flags & super::TEMPORARY_ON_REZ,
                0,
                "the temporary edit set the bit on part {id}"
            );
            assert!(
                scene.temp_expiry_ticks(id).is_some(),
                "the fan-out stamped part {id}"
            );
            // Aged to the wall clock, the way a minute running out would, so a
            // pass reading this list offers both parts.
            scene.set_temp_expiry_for_test(id, crate::viewer_cache::utc_ticks());
        }
        assert_eq!(
            scene.temp_expiry_roots(),
            vec![root_id],
            "the child is not a candidate while it is a member of the group it \
             was admitted with"
        );

        // The delink: `DelinkFromGroup`'s new group around the child, built from
        // the part and the update the frame's commit path holds.
        let view = scene.view(child_id).expect("the admitted child views");
        let member = super::LinkMember {
            part: (*view.part).clone(),
            update: Arc::clone(&view.update),
            flags: super::FULL_UPDATE,
        };
        assert!(scene.commit_solo(member, (uuid::Uuid::nil(), None)));
        assert_eq!(
            scene.root_local(child_id),
            Some(child_id),
            "the runtime solo is read before the admitted structure"
        );
        assert!(
            scene.temp_expiry_ticks(child_id).is_some(),
            "the delink hands the deadline on and stamps no fresh minute"
        );

        let mut both = [root_id, child_id];
        both.sort_unstable();
        assert_eq!(
            scene.temp_expiry_roots(),
            both,
            "a delinked temporary part is a candidate of its own, as the pin's is \
             once it is a group root"
        );
    }

    /// The two wear doors retire the deadline with the bit they take off (Q849).
    /// `AttachmentsModule.cs` 880's `RemFlag(PrimFlags.TemporaryOnRez)` is the
    /// ground detach's and 1180's is the wear's; the pin leaves `m_expires` where
    /// it is in both (`SceneObjectPart.cs` 3207-3210) and only the flag gate at
    /// `Scene.cs` 6022 — the bit read before the clock — makes that harmless,
    /// while Ferroan's candidate list *is* the table, so an entry outliving its bit
    /// would be re-tested for the life of the region and would re-arm through a
    /// later link. Both doors are named among the entry file's seven production
    /// retirement sites, and before this case no test drove either one and read the
    /// table, so deleting either `retire_temp_expiry` call left the suite green.
    #[test]
    fn a_wear_door_retires_the_deadline_with_the_bit_it_takes_off() {
        let (scene, root_id, _child_id) = owned_linkset();
        let temporary = PrimFlagEdit::Flags {
            local_id: root_id,
            use_physics: false,
            temporary: true,
            phantom: false,
            extra: None,
        };
        assert!(scene.apply_flag_edit(&temporary).stored);
        assert!(
            scene.temp_expiry_roots().contains(&root_id),
            "a marked root of the admitted group is a candidate"
        );

        // The ground detach: 880's clear, and the four root writes beside it.
        assert!(scene.detach_to_ground(root_id, 2, [64.0, 64.0, 25.0]));
        assert_eq!(
            scene.view(root_id).expect("the root").part.flags & super::TEMPORARY_ON_REZ,
            0,
            "the detach took the bit off"
        );
        assert_eq!(
            scene.temp_expiry_ticks(root_id),
            None,
            "and the deadline went with it rather than standing for a later link \
             under a temporary root to inherit"
        );
        assert!(
            !scene.temp_expiry_roots().contains(&root_id),
            "and the part is off the candidate list"
        );

        // The mirror, the wear's own clear at 1180.
        assert!(scene.apply_flag_edit(&temporary).stored);
        assert!(
            scene.temp_expiry_ticks(root_id).is_some(),
            "the bit back on stamps a fresh minute"
        );
        assert!(scene.attach_to_agent(root_id, [64.0, 64.0, 25.0], 7));
        assert_eq!(
            scene.temp_expiry_ticks(root_id),
            None,
            "the wear's clear retires the entry for the reason `detach_to_ground` \
             gives"
        );
        assert!(
            !scene.temp_expiry_roots().contains(&root_id),
            "and takes it off the candidate list too"
        );
    }

    /// A bit that comes **off** and on again starts a fresh minute, even with no
    /// sweep between the two. `RemFlag` writes nothing but the mask
    /// (`SceneObjectPart.cs` 3207-3210), so the pin still holds the stale deadline
    /// when the next pass reads it — harmless there only because the flag gate
    /// (6022) reads first — and Ferroan does not carry it: the edit that takes the
    /// bit off drops the entry (`StoredScene::note_temporary_expiry`), so the group
    /// is no candidate whether or not the gate runs, and on the way back in
    /// `AddFlag` sees a clear bit and re-stamps (2158-2170). The crossing path is
    /// what relies on the pair — `Scene.cs` 3266 adds the bit for a group it is
    /// about to attach and 3295 removes it again when the attach is refused — and
    /// so is a viewer clearing and re-setting the bit through
    /// `prim_flags.rs::update_prim_flags`.
    #[test]
    fn a_temporary_bit_cleared_and_set_again_starts_a_fresh_minute() {
        let (scene, root_id, _child_id) = owned_linkset();
        let edit = |temporary: bool| PrimFlagEdit::Flags {
            local_id: root_id,
            use_physics: false,
            temporary,
            phantom: false,
            extra: None,
        };
        scene.apply_flag_edit(&edit(true));
        let first = scene.temp_expiry_ticks(root_id).expect("the stamp");

        // The deadline moved into the past, the way a minute running out would,
        // so this is the stale figure a pass would delete the group on.
        let stale = first - 2 * crate::persist::TICKS_PER_MINUTE;
        scene.set_temp_expiry_for_test(root_id, stale);

        scene.apply_flag_edit(&edit(false));
        assert_eq!(
            scene.view(root_id).expect("root").part.flags & super::TEMPORARY_ON_REZ,
            0,
            "the bit is off"
        );
        assert_eq!(
            scene.temp_expiry_ticks(root_id),
            None,
            "the edit that took the bit off retired the entry, so the stale \
             figure is gone and not waiting on a sweep to drop it"
        );

        let before = crate::viewer_cache::utc_ticks();
        scene.apply_flag_edit(&edit(true));
        let after = crate::viewer_cache::utc_ticks();
        let fresh = scene.temp_expiry_ticks(root_id).expect("the stamp");
        assert!(
            fresh >= before + crate::persist::TICKS_PER_MINUTE
                && fresh <= after + crate::persist::TICKS_PER_MINUTE,
            "the bit came back on a fresh minute and not on the stale expired figure: {fresh}"
        );
    }

    /// The rez path stamps its own minute. A part arriving at
    /// [`StoredScene::insert_runtime`] with the bit on takes a minute from the one
    /// clock read the rest of its runtime row is written on, and a permanent part
    /// on the same path takes no entry at all, so the sweep never offers it
    /// (Q849). The pin leaves no deadline to inherit either way: `AddFlag` stamps
    /// when the bit turns on (`SceneObjectPart.cs` 2158-2170) and `FromXml`
    /// re-stamps a temporary part on load (2588-2590), so a part this session
    /// writes arrives with a fresh minute and not with the deadline of whatever it
    /// came from. The table is the sweep's whole candidate set, so a rez that
    /// stamped nothing would leave a temporary object alive for the life of the
    /// region with the sweep reading an empty list.
    #[test]
    fn a_rezzed_temporary_part_takes_its_minute_and_a_permanent_one_takes_none() {
        let mut next = 30u32;
        let scene = StoredScene::admit(
            Arc::new(Vec::new()),
            None,
            PhysicsScaleLimits::default(),
            true,
            false,
            || {
                let id = next;
                next += 1;
                id
            },
        );
        let mut temporary = crate::xml::blank_part();
        temporary.uuid = uuid::Uuid::from_u128(0x849_0001);
        temporary.local_id = 0x849_0001;
        temporary.flags = super::TEMPORARY_ON_REZ;
        let linkset = LinksetUpdateFlags::from_parts(&temporary, &[]);
        let update = StoredPrimUpdate::from_rez(&temporary, &linkset, temporary.local_id, false);
        let before = crate::viewer_cache::utc_ticks();
        scene.insert_runtime(temporary.clone(), update, FULL_UPDATE, false);
        let after = crate::viewer_cache::utc_ticks();

        let expires = scene
            .temp_expiry_ticks(0x849_0001)
            .expect("the rez stamped a minute");
        assert!(
            expires >= before + crate::persist::TICKS_PER_MINUTE
                && expires <= after + crate::persist::TICKS_PER_MINUTE,
            "the part holds a minute from the clock the rez ran on: {expires}"
        );
        // One clock read for the whole row, so the deadline is a minute after the
        // part's own `Rezzed` and not after a second read of the wall clock the
        // two could drift apart.
        assert_eq!(
            scene.rezzed_ticks(0x849_0001),
            Some(expires - crate::persist::TICKS_PER_MINUTE),
            "the deadline is the part's own age source plus the minute"
        );

        let mut permanent = crate::xml::blank_part();
        permanent.uuid = uuid::Uuid::from_u128(0x849_0002);
        permanent.local_id = 0x849_0002;
        let linkset = LinksetUpdateFlags::from_parts(&permanent, &[]);
        let update = StoredPrimUpdate::from_rez(&permanent, &linkset, permanent.local_id, false);
        scene.insert_runtime(permanent, update, FULL_UPDATE, false);
        assert_eq!(
            scene.temp_expiry_ticks(0x849_0002),
            None,
            "a permanent part is not a candidate and takes no entry"
        );
    }

    /// `GetActiveObjectsCount` counts each part a physical root gives an
    /// actor, apart from the part count, and follows a flag edit and a
    /// removal. A child whose shape type is none gets no actor.
    #[test]
    fn the_physical_part_count_follows_the_root_flag() {
        let (scene, root_id, child_id) = owned_linkset();
        let physics = |use_physics| PrimFlagEdit::Flags {
            local_id: root_id,
            use_physics,
            temporary: false,
            phantom: false,
            extra: None,
        };
        assert_eq!(scene.physical_part_count(), 0);
        scene.apply_flag_edit(&physics(true));
        assert_eq!(scene.physical_part_count(), 2);
        assert_eq!(scene.live_prim_count(), 2);
        scene.apply_flag_edit(&PrimFlagEdit::Flags {
            local_id: child_id,
            use_physics: true,
            temporary: false,
            phantom: false,
            extra: Some(crate::prim_flags::ExtraPhysics {
                shape_type: super::PHYS_SHAPE_NONE,
                density: 1000.0,
                friction: 0.6,
                restitution: 0.5,
                gravity_multiplier: 1.0,
            }),
        });
        assert_eq!(scene.physical_part_count(), 1);
        scene.apply_flag_edit(&physics(false));
        assert_eq!(scene.physical_part_count(), 0);
        scene.apply_flag_edit(&physics(true));
        assert_eq!(scene.physical_part_count(), 1);
        assert!(scene.remove_group(root_id));
        assert_eq!(scene.physical_part_count(), 0);
    }

    /// `[Startup] physical_prim = false`: a flag edit stores the physics flag
    /// on a restored nonphysical linkset, but `DoPhysicsPropertyUpdate`
    /// returns before `AddPhysicalPrim` (`SceneObjectPart.cs` 2499–2500), so
    /// the count stays 0. Clearing the flag and setting it again changes
    /// nothing. With the setting on, the same edit counts both parts.
    #[test]
    fn a_flag_edit_with_physical_prims_off_leaves_the_count_alone() {
        let (scene, root_id, _child_id) = owned_linkset();
        let physics = |use_physics| PrimFlagEdit::Flags {
            local_id: root_id,
            use_physics,
            temporary: false,
            phantom: false,
            extra: None,
        };
        scene.set_physical_prims(false);
        assert_eq!(scene.physical_part_count(), 0);
        scene.apply_flag_edit(&physics(true));
        let root = scene.view(root_id).expect("root").part.clone();
        assert_ne!(root.flags & super::PHYSICS, 0, "the flag is stored");
        assert_eq!(scene.physical_part_count(), 0);
        scene.apply_flag_edit(&physics(false));
        assert_eq!(scene.physical_part_count(), 0);
        scene.apply_flag_edit(&physics(true));
        assert_eq!(scene.physical_part_count(), 0);
        scene.apply_flag_edit(&physics(false));
        scene.set_physical_prims(true);
        scene.apply_flag_edit(&physics(true));
        assert_eq!(scene.physical_part_count(), 2);
    }

    /// A linkset whose actors are already physical stands in for a restored
    /// physical one, which `ApplyPhysics` makes physical whatever
    /// `physical_prim` says (`AddToPhysics`, `SceneObjectPart.cs` 5115–5119).
    /// With the setting off, clearing physics still removes them
    /// (`RemovePhysicalPrim`, 2511–2515), and setting it again does not bring
    /// them back.
    #[test]
    fn a_physical_actor_with_physical_prims_off_can_only_stop() {
        let (scene, root_id, _child_id) = owned_linkset();
        let physics = |use_physics| PrimFlagEdit::Flags {
            local_id: root_id,
            use_physics,
            temporary: false,
            phantom: false,
            extra: None,
        };
        scene.apply_flag_edit(&physics(true));
        assert_eq!(scene.physical_part_count(), 2);
        scene.set_physical_prims(false);
        assert_eq!(scene.physical_part_count(), 2);
        scene.apply_flag_edit(&physics(false));
        assert_eq!(scene.physical_part_count(), 0);
        scene.apply_flag_edit(&physics(true));
        assert_eq!(scene.physical_part_count(), 0);
        assert!(scene.remove_group(root_id));
        assert_eq!(scene.actor_overrides().uncounted().count(), 0);
    }

    /// One restored box with `flags`, the single part of its group.
    fn restored_box(flags: u32) -> (StoredScene, u32) {
        let mut part = crate::xml::blank_part();
        part.uuid = uuid::Uuid::from_u128(1);
        part.owner_id = uuid::Uuid::from_u128(0x210);
        part.base_mask = PERM_ALL_AND_EXPORT;
        part.owner_mask = PERM_ALL_AND_EXPORT;
        part.flags = flags;
        let scene = StoredScene::admit(
            Arc::new(vec![crate::ObjectGroup {
                from_item_id: uuid::Uuid::nil(),
                rez_parameter: None,
                parts: vec![part],
            }]),
            None,
            PhysicsScaleLimits::default(),
            true,
            false,
            || 10,
        );
        let id = scene.groups[0].parts[0].local_id;
        (scene, id)
    }

    fn flags_edit(local_id: u32, use_physics: bool, phantom: bool) -> PrimFlagEdit {
        PrimFlagEdit::Flags {
            local_id,
            use_physics,
            temporary: false,
            phantom,
            extra: None,
        }
    }

    /// `root_uses_physics` reads the posed overlay, as `llSetScale`'s physical
    /// no-op needs. The pin gates on `ParentGroup.UsesPhysics`, the live
    /// `RootPart.Flags` bit (`SceneObjectGroup.cs` 510-514,
    /// `LSLSystemAPI.cs` 2042). A viewer's physics toggle on a restored group
    /// lands in the posed overlay (`apply_flag_edit`), not the admitted group,
    /// so the admitted root's bit is stale: it must not decide the answer.
    /// Both directions, on a linkset and a single restored part.
    #[test]
    fn root_uses_physics_follows_the_posed_overlay() {
        // A restored linkset admitted non-physical: toggling physics on the
        // root must read back as physical through the overlay, and a child
        // resolves to that same posed root.
        let (scene, root_id, child_id) = owned_linkset();
        assert!(!scene.root_uses_physics(root_id).expect("root"));
        assert!(
            !scene
                .root_uses_physics(child_id)
                .expect("child resolves to root")
        );
        scene.apply_flag_edit(&flags_edit(root_id, true, false));
        assert!(
            scene.root_uses_physics(root_id).expect("root"),
            "physical after the toggle, not the admitted bit"
        );
        assert!(
            scene.root_uses_physics(child_id).expect("child"),
            "the child follows the posed root"
        );
        // ... and back off again.
        scene.apply_flag_edit(&flags_edit(root_id, false, false));
        assert!(!scene.root_uses_physics(root_id).expect("root"));

        // A restored single part admitted physical: toggling physics off must
        // read back as non-physical, the other stale direction.
        let (scene, id) = restored_box(super::PHYSICS);
        assert!(scene.root_uses_physics(id).expect("root"));
        scene.apply_flag_edit(&flags_edit(id, false, false));
        assert!(
            !scene.root_uses_physics(id).expect("root"),
            "non-physical after the toggle, not the admitted bit"
        );
    }

    /// `physical_prim = false`, a restored physical phantom box. Clearing
    /// both flags runs `DoPhysicsPropertyUpdate(false)` on a physical actor
    /// whose phantom state is set, which removes it (`SceneObjectPart.cs`
    /// 2513–2523). Asking for physics alone then finds no actor and
    /// `AddToPhysics(true)` makes a physical one (4988–4998, 5115–5119), so
    /// the count reads 1 → 0 → 1, as the reviewed Pin9 run did. Clearing
    /// physics on that solid actor keeps it, nonphysical, and asking again is
    /// refused.
    #[test]
    fn a_removed_phantom_actor_comes_back_physical_with_physical_prims_off() {
        let (scene, id) = restored_box(super::PHYSICS | super::PHANTOM);
        scene.set_physical_prims(false);
        assert_eq!(scene.physical_part_count(), 1);
        scene.apply_flag_edit(&flags_edit(id, false, false));
        assert_eq!(scene.physical_part_count(), 0);
        scene.apply_flag_edit(&flags_edit(id, true, false));
        assert_eq!(scene.physical_part_count(), 1);
        scene.apply_flag_edit(&flags_edit(id, false, false));
        assert_eq!(scene.physical_part_count(), 0);
        scene.apply_flag_edit(&flags_edit(id, true, false));
        assert_eq!(scene.physical_part_count(), 0);
        assert!(scene.remove_group(id));
        assert_eq!(scene.actor_overrides().uncounted().count(), 0);
    }

    /// `physical_prim = false`, a restored physical solid box. Making it
    /// phantom keeps physics, so `DoPhysicsPropertyUpdate(true)` returns
    /// before the actor's phantom state follows the flag (2499–2500,
    /// 2564–2566). Clearing both flags then finds a solid physical actor,
    /// which stops but stays, and asking for physics again is refused.
    #[test]
    fn a_phantom_edit_refused_with_physical_prims_off_keeps_the_actor_solid() {
        let (scene, id) = restored_box(super::PHYSICS);
        scene.set_physical_prims(false);
        assert_eq!(scene.physical_part_count(), 1);
        scene.apply_flag_edit(&flags_edit(id, true, true));
        assert_eq!(scene.physical_part_count(), 1);
        scene.apply_flag_edit(&flags_edit(id, false, false));
        assert_eq!(scene.physical_part_count(), 0);
        scene.apply_flag_edit(&flags_edit(id, true, false));
        assert_eq!(scene.physical_part_count(), 0);
    }

    /// `physical_prim = false`, a restored physical volume detector whose
    /// Phantom flag is clear. `ApplyPhysics` made its actor phantom
    /// (`SceneObjectPart.cs` 2350–2360), so clearing physics and volume
    /// detection removes it (2513–2523) and asking for physics alone makes a
    /// physical one (4988–4998, 5115–5119): 1 → 0 → 1, as the reviewed Pin9
    /// run did.
    #[test]
    fn a_removed_volume_detector_actor_comes_back_physical_with_physical_prims_off() {
        let (scene, id) = restored_box(super::PHYSICS | super::VOLUME_DETECT);
        scene.set_physical_prims(false);
        assert_eq!(scene.physical_part_count(), 1);
        scene.apply_flag_edit(&flags_edit(id, false, false));
        assert_eq!(scene.physical_part_count(), 0);
        scene.apply_flag_edit(&flags_edit(id, true, false));
        assert_eq!(scene.physical_part_count(), 1);
        assert!(scene.remove_group(id));
        assert_eq!(scene.actor_overrides().uncounted().count(), 0);
    }

    /// `physical_prim` on: a removed phantom actor comes back the same way,
    /// and the count follows the flags throughout.
    #[test]
    fn a_removed_phantom_actor_comes_back_physical_with_physical_prims_on() {
        let (scene, id) = restored_box(super::PHYSICS | super::PHANTOM);
        assert_eq!(scene.physical_part_count(), 1);
        scene.apply_flag_edit(&flags_edit(id, false, false));
        assert_eq!(scene.physical_part_count(), 0);
        scene.apply_flag_edit(&flags_edit(id, true, false));
        assert_eq!(scene.physical_part_count(), 1);
        scene.apply_flag_edit(&flags_edit(id, false, false));
        scene.apply_flag_edit(&flags_edit(id, true, false));
        assert_eq!(scene.physical_part_count(), 1);
    }

    #[test]
    fn a_denied_permission_edit_leaves_the_masks_and_a_next_owner_edit_sticks() {
        let (scene, root_id, child_id) = owned_linkset();
        let before = scene.view(root_id).expect("root").part.clone();
        let root_crc = wire_crc(&scene, root_id);
        let child_crc = wire_crc(&scene, child_id);
        assert_eq!(scene.changed_ticks_for_test(root_id), 0);
        let denied = scene.apply_flag_edit(&PrimFlagEdit::Permissions {
            local_id: root_id,
            field: 2,
            set: 0,
            mask: PERM_COPY,
            god: false,
            can_change: false,
        });
        assert!(!denied.stored);
        assert!(denied.root_always && denied.properties && denied.updated.is_empty());
        assert_eq!(wire_crc(&scene, root_id), root_crc.wrapping_add(1));
        assert_eq!(wire_crc(&scene, child_id), child_crc);
        assert_ne!(scene.changed_ticks_for_test(root_id), 0);
        assert_eq!(
            scene.view(root_id).expect("root").part.owner_mask,
            before.owner_mask
        );
        assert_eq!(
            scene.view(root_id).expect("root").part.next_owner_mask,
            before.next_owner_mask
        );

        let edited = scene.apply_flag_edit(&PrimFlagEdit::Permissions {
            local_id: root_id,
            field: 16,
            set: 1,
            mask: PERM_MODIFY,
            god: false,
            can_change: true,
        });
        assert!(edited.stored && edited.full);
        assert!(edited.updated.contains(&root_id));
        assert_eq!(
            edited
                .crc_delta
                .iter()
                .find(|(id, _)| *id == root_id)
                .map(|(_, steps)| *steps),
            Some(2)
        );
        // Denial schedules the root once. An allowed edit sends a full update
        // and then schedules the root again, so the two edits advance it by three.
        assert_eq!(wire_crc(&scene, root_id), root_crc.wrapping_add(3));
        let next = scene.view(root_id).expect("root").part.next_owner_mask;
        assert_ne!(next & PERM_MODIFY, 0);
        assert_eq!(next & PERM_COPY, 0);
        assert_ne!(next & PERM_TRANSFER, 0);
        assert_ne!(next & PERM_MOVE, 0);
    }

    #[test]
    fn a_shape_change_keeps_the_wire_crc_and_two_scalars_advance_it_by_two() {
        use crate::prim_flags::ExtraPhysics;

        let (scene, root_id, child_id) = owned_linkset();
        let root_crc = wire_crc(&scene, root_id);
        let child_crc = wire_crc(&scene, child_id);
        let same = scene.view(root_id).expect("root").part.clone();
        let shape = scene.apply_flag_edit(&PrimFlagEdit::Flags {
            local_id: root_id,
            use_physics: false,
            temporary: false,
            phantom: false,
            extra: Some(ExtraPhysics {
                shape_type: 2,
                density: same.density,
                friction: same.friction,
                restitution: same.restitution,
                gravity_multiplier: same.gravity_modifier,
            }),
        });
        assert!(shape.stored && shape.physics && !shape.full);
        assert_eq!(wire_crc(&scene, root_id), root_crc);
        assert_eq!(wire_crc(&scene, child_id), child_crc);
        assert_eq!(
            scene.view(root_id).expect("root").part.physics_shape_type,
            2
        );

        let scalars = scene.apply_flag_edit(&PrimFlagEdit::Flags {
            local_id: root_id,
            use_physics: false,
            temporary: false,
            phantom: false,
            extra: Some(ExtraPhysics {
                shape_type: 2,
                density: 2.0,
                friction: 0.5,
                restitution: same.restitution,
                gravity_multiplier: same.gravity_modifier,
            }),
        });
        assert!(scalars.stored && scalars.physics && scalars.full);
        assert_eq!(
            scalars
                .crc_delta
                .iter()
                .find(|(id, _)| *id == root_id)
                .map(|(_, steps)| *steps),
            Some(2)
        );
        assert_eq!(wire_crc(&scene, root_id), root_crc.wrapping_add(2));
        assert_eq!(wire_crc(&scene, child_id), child_crc);
    }

    /// A god base-mask edit on a cache-on linkset revises the root twice and
    /// leaves the child's CRC alone (`SceneObjectGroup.cs` 5452–5462,
    /// `SceneObjectPart.cs` 4883–4899). The child still keeps its compressed
    /// payload: its texture animation is past the full block's u8 prefix, so
    /// it can only leave compressed once the edit window closes
    /// (`LLClientView.cs` 5206–5207).
    #[test]
    fn a_permission_edit_keeps_a_cached_childs_compressed_payload() {
        let mut root = crate::xml::blank_part();
        root.uuid = uuid::Uuid::from_u128(1);
        root.owner_id = uuid::Uuid::from_u128(0x211);
        root.base_mask = PERM_ALL_AND_EXPORT;
        // No export bit on the owner mask, so the base edit changes none of
        // the four masks that schedule the child.
        root.owner_mask = PERM_ALL_AND_EXPORT & !PERM_EXPORT;
        let mut child = root.clone();
        child.uuid = uuid::Uuid::from_u128(2);
        child.texture_animation = vec![3; 300];
        let mut next = 10u32;
        let scene = StoredScene::admit(
            Arc::new(vec![crate::ObjectGroup {
                from_item_id: uuid::Uuid::nil(),
                rez_parameter: None,
                parts: vec![root, child],
            }]),
            None,
            PhysicsScaleLimits::default(),
            true,
            true,
            || {
                let id = next;
                next += 1;
                id
            },
        );
        let root_id = scene.groups[0].parts[0].local_id;
        let child_id = scene.groups[0].parts[1].local_id;
        let root_crc = wire_crc(&scene, root_id);
        let child_crc = wire_crc(&scene, child_id);
        let effect = scene.apply_flag_edit(&PrimFlagEdit::Permissions {
            local_id: root_id,
            field: 1,
            set: 0,
            mask: PERM_EXPORT,
            god: true,
            can_change: true,
        });
        assert!(effect.stored);
        assert_eq!(wire_crc(&scene, root_id), root_crc.wrapping_add(2));
        assert_eq!(wire_crc(&scene, child_id), child_crc);
        let view = scene.view(child_id).expect("child");
        assert_eq!(view.part.base_mask, 581_632);
        let update = view.update.as_ref().as_ref().expect("revised child");
        assert!(!update.sends_full());
        let (_, data) = update
            .compressed_for(uuid::Uuid::nil())
            .expect("compressed payload");
        assert_eq!(
            data,
            crate::compressed_update::payload(&view.part, child_id, root_id, child_crc)
        );
        assert!(!scene.viewer_cachable(root_id, crate::viewer_cache::utc_ticks()));
        assert!(scene.viewer_cachable(root_id, i64::MAX));
    }

    fn wire_crc(scene: &StoredScene, local_id: u32) -> u32 {
        scene
            .view(local_id)
            .expect("part")
            .update
            .as_ref()
            .as_ref()
            .expect("update")
            .wire_crc()
    }

    /// The empty-group guard of `take_copy_prepare`: a stored part whose group
    /// holds no parts has no root to narrow, and the prepare returns `None`
    /// instead of indexing past the end of the list the split below it guards.
    /// `admit` prepares no part for an empty group and a removal only hides,
    /// so the test empties the admitted group behind the part's back.
    #[test]
    fn take_copy_prepare_refuses_a_group_whose_parts_vanished() {
        let (mut scene, root_id, _child_id) = owned_linkset();
        let mut groups = (*scene.groups).clone();
        groups[0].parts.clear();
        scene.groups = Arc::new(groups);
        assert!(scene.take_copy_prepare(root_id).is_none());
        assert_eq!(
            scene
                .take_prepared
                .load(std::sync::atomic::Ordering::Acquire),
            1,
            "the call ran and was refused, not skipped before it"
        );
    }

    /// A two-part group whose two parts start at flag words the caller sets,
    /// which `owned_linkset`'s blank pair does not: a viewer's per-part flag
    /// packet leaves a group out of line and the guard has to see it.
    fn mixed_linkset(root: crate::ObjectPart, child: crate::ObjectPart) -> (StoredScene, u32, u32) {
        let mut next = 10u32;
        let scene = StoredScene::admit(
            Arc::new(vec![crate::ObjectGroup {
                from_item_id: uuid::Uuid::nil(),
                rez_parameter: None,
                parts: vec![root, child],
            }]),
            None,
            PhysicsScaleLimits::default(),
            true,
            false,
            || {
                let id = next;
                next += 1;
                id
            },
        );
        let root_id = scene.groups[0].parts[0].local_id;
        let child_id = scene.groups[0].parts[1].local_id;
        (scene, root_id, child_id)
    }

    fn part_at(uuid: u128, flags: u32) -> crate::ObjectPart {
        let mut part = crate::xml::blank_part();
        part.uuid = uuid::Uuid::from_u128(uuid);
        part.flags = flags;
        part
    }

    /// Q504's FIX 4: a group that already stands at the four bits a group
    /// status write would give every part is skipped before the write copies
    /// it, and the skip answers exactly what the copy would have answered.
    #[test]
    fn a_group_that_stands_at_the_status_write_is_a_noop() {
        let (scene, root_id, child_id) = owned_linkset();
        let edit = PrimFlagEdit::ScriptStatusFlags {
            local_id: child_id,
            use_physics: false,
            phantom: false,
        };
        assert!(
            scene.group_flag_write_is_a_noop(&edit),
            "a blank group stands at the write's four bits"
        );
        let effect = scene.apply_flag_edit(&edit);
        assert!(!effect.stored);
        assert!(effect.crc_delta.iter().all(|(_, steps)| *steps == 0));

        // Turning physics on is not what the group stands at, and the write
        // lands on every part of it.
        let on = PrimFlagEdit::ScriptStatusFlags {
            local_id: child_id,
            use_physics: true,
            phantom: false,
        };
        assert!(!scene.group_flag_write_is_a_noop(&on));
        let effect = scene.apply_flag_edit(&on);
        assert!(effect.stored);
        for id in [root_id, child_id] {
            assert_ne!(scene.view(id).expect("part").part.flags & super::PHYSICS, 0);
        }
        // And the group now stands at the same write, so the second one is the
        // no-op the guard promises.
        assert!(scene.group_flag_write_is_a_noop(&on));
    }

    /// The guard reads **every** part of the group, not the addressed one and
    /// not the root alone: a part a viewer's flag packet left out of line is
    /// what the write exists to bring back, and a guard that compared one part
    /// would skip it.
    #[test]
    fn a_part_out_of_line_with_its_root_is_not_a_noop() {
        for local_id_name in ["root", "child"] {
            let (scene, root_id, child_id) =
                mixed_linkset(part_at(41, 0), part_at(42, super::PHYSICS | super::PHANTOM));
            let local_id = if local_id_name == "root" {
                root_id
            } else {
                child_id
            };
            let edit = PrimFlagEdit::ScriptStatusFlags {
                local_id,
                use_physics: false,
                phantom: false,
            };
            assert!(
                !scene.group_flag_write_is_a_noop(&edit),
                "the child's two bits are not the root's, addressed from the {local_id_name}"
            );
            assert!(scene.apply_flag_edit(&edit).stored);
            for id in [root_id, child_id] {
                assert_eq!(scene.view(id).expect("part").part.flags, 0);
            }
            assert!(
                scene.group_flag_write_is_a_noop(&edit),
                "the group stands at the write once it has run"
            );
        }
    }

    /// The guard is conservative where `update_prim_flags` forces a bit: volume
    /// detect on forces phantom on (`SceneObjectPart.cs` 4943-4949), so a write
    /// that names phantom off is never a no-op on a volume-detect group, even
    /// though the forced bit lands where the part already stands.
    #[test]
    fn a_volume_detect_group_is_never_a_noop_for_a_phantom_write() {
        let standing = super::PHANTOM | super::VOLUME_DETECT;
        let (scene, root_id, _child_id) =
            mixed_linkset(part_at(43, standing), part_at(44, standing));

        let edit = PrimFlagEdit::ScriptStatusFlags {
            local_id: root_id,
            use_physics: false,
            phantom: false,
        };
        assert!(!scene.group_flag_write_is_a_noop(&edit));
        assert!(scene.apply_flag_edit(&edit).stored);
        let flags = scene.view(root_id).expect("root").part.flags;
        assert_ne!(flags & super::VOLUME_DETECT, 0);
        assert_ne!(flags & super::PHANTOM, 0, "volume detect forces phantom on");
        assert_eq!(flags & super::PHYSICS, 0);
    }

    /// Only the two group status writes are guarded. The viewer's flag packet,
    /// the permission edits and a valid extra-physics block all carry work the
    /// guard's four bits do not describe, so each answers `false` and the write
    /// runs.
    #[test]
    fn the_guard_covers_only_the_two_group_status_writes() {
        let (scene, root_id, _child_id) = owned_linkset();
        assert!(!scene.group_flag_write_is_a_noop(&PrimFlagEdit::Flags {
            local_id: root_id,
            use_physics: false,
            temporary: false,
            phantom: false,
            extra: None,
        }));
        assert!(
            !scene.group_flag_write_is_a_noop(&PrimFlagEdit::Permissions {
                local_id: root_id,
                field: 0,
                set: 0,
                mask: 0,
                god: false,
                can_change: true,
            })
        );
        assert!(
            !scene.group_flag_write_is_a_noop(&PrimFlagEdit::ScriptVolumeDetect {
                local_id: root_id,
                set_volume: false,
            })
        );
        assert!(!scene.group_flag_write_is_a_noop(&PrimFlagEdit::Adjust { local_id: root_id }));
        assert!(!scene.group_flag_write_is_a_noop(&PrimFlagEdit::Transfer { local_id: root_id }));
    }

    /// A part the region no longer holds, an id no part carries and the null id
    /// all answer `false`, which sends them to the write that answers the empty
    /// effect for them — the pin's null group at 8026.
    #[test]
    fn a_missing_part_is_never_a_noop() {
        let (scene, root_id, _child_id) = owned_linkset();
        let edit = PrimFlagEdit::ScriptStatusFlags {
            local_id: root_id,
            use_physics: false,
            phantom: false,
        };
        assert!(
            !scene.group_flag_write_is_a_noop(&PrimFlagEdit::ScriptStatusFlags {
                local_id: 0,
                use_physics: false,
                phantom: false,
            })
        );
        assert!(
            !scene.group_flag_write_is_a_noop(&PrimFlagEdit::ScriptStatusFlags {
                local_id: 9_999,
                use_physics: false,
                phantom: false,
            })
        );
        assert!(scene.remove_group(root_id));
        assert!(!scene.group_flag_write_is_a_noop(&edit));
    }

    /// Q504's FIX 4 on its second variant, and the one its doc argues rather
    /// than shows. `ScriptStatusFlags` names two of the four bits and leaves the
    /// temporary bit to the group, so a skip there stores nothing and offers
    /// nothing and [`a_group_that_stands_at_the_status_write_is_a_noop`] says
    /// so. `PRIM_TEMP_ON_REZ` names the bit the storage dance reads, and the
    /// dance is the one thing a skip leaves behind: it queues a delete for a
    /// temporary group and cancels one for a permanent. The skip is unobservable
    /// only while the queue already agrees with the bit, which is what this pins
    /// on both sides — the bit standing with its delete queued, and the group
    /// standing permanent with nothing queued — by answering the guard and then
    /// running the write anyway and comparing the queue. Against a
    /// `queue_storage_delete` that pushed without refusing a duplicate the run
    /// reddens with two entries where one stands, which is what makes it a test
    /// of the skip and not of the queue.
    ///
    /// One state the guard's doc argues and this test does not reach is a queue
    /// drained by [`Self::take_pending_deletes`] while the bit still stands: the
    /// batch has taken the delete with it, `persist::persists` keeps a temporary
    /// group out of the save batch whatever the queue holds, and queueing a uuid
    /// whose delete has already run would put it in a second batch.
    #[test]
    fn a_temporary_status_skip_leaves_the_queue_where_the_write_would() {
        // The bit standing: the rule's own write put it there and ran the dance,
        // so the root's uuid is queued and the guard now answers a skip.
        let (scene, root_id, child_id) = owned_linkset();
        let queued = uuid::Uuid::from_u128(1);
        assert!(
            scene
                .apply_flag_edit(&PrimFlagEdit::ScriptTemporaryStatus {
                    local_id: root_id,
                    temporary: true,
                })
                .stored
        );
        // Read and put back. `take_pending_deletes` drains, and a test that left
        // the queue empty here would pass whatever `queue_storage_delete` did:
        // the second write below would then be queueing into an empty queue, and
        // the one thing this test exists to pin — that running the dance again on
        // a group whose delete is already queued cannot queue it twice — would go
        // unwatched. The round trip is the backup tests' own.
        let seen = scene.take_pending_deletes();
        scene.restore_deletes(&seen);
        assert_eq!(seen, vec![queued]);

        let again = PrimFlagEdit::ScriptTemporaryStatus {
            local_id: child_id,
            temporary: true,
        };
        assert!(
            scene.group_flag_write_is_a_noop(&again),
            "the group stands at the bit a temporary write gives every part"
        );
        let effect = scene.apply_flag_edit(&again);
        assert!(!effect.stored);
        assert!(effect.crc_delta.iter().all(|(_, steps)| *steps == 0));
        assert_eq!(
            scene.take_pending_deletes(),
            vec![queued],
            "the write the guard skipped would have queued a delete already queued"
        );

        // The bit not standing: a permanent group, nothing queued, and the same
        // skip answering the same nothing.
        let (scene, root_id, _child_id) = owned_linkset();
        let permanent = PrimFlagEdit::ScriptTemporaryStatus {
            local_id: root_id,
            temporary: false,
        };
        assert!(
            scene.group_flag_write_is_a_noop(&permanent),
            "a permanent group stands at a permanent write"
        );
        assert!(scene.take_pending_deletes().is_empty());
        let effect = scene.apply_flag_edit(&permanent);
        assert!(!effect.stored);
        assert!(effect.crc_delta.iter().all(|(_, steps)| *steps == 0));
        assert!(
            scene.take_pending_deletes().is_empty(),
            "the write the guard skipped would have cancelled a delete never queued"
        );
    }
}

#[cfg(test)]
mod backup_tests {
    use std::sync::Arc;

    use super::{PhysicsDirty, StoredScene};
    use crate::PhysicsScaleLimits;
    use crate::persist::BackupPolicy;
    use crate::prim_flags::PrimFlagEdit;

    fn policy() -> BackupPolicy {
        BackupPolicy {
            use_backup: true,
            periodic: true,
            every_n_frames: 200,
            min_ticks: 1,
            max_ticks: 1,
        }
    }

    fn admit(parts: Vec<crate::ObjectPart>) -> StoredScene {
        let mut next = 10u32;
        StoredScene::admit(
            Arc::new(vec![crate::ObjectGroup {
                from_item_id: uuid::Uuid::nil(),
                rez_parameter: None,
                parts,
            }]),
            None,
            PhysicsScaleLimits::default(),
            true,
            false,
            || {
                let id = next;
                next += 1;
                id
            },
        )
    }

    fn box_part(id: u128, scale: [f32; 3]) -> crate::ObjectPart {
        let mut part = crate::xml::blank_part();
        part.uuid = uuid::Uuid::from_u128(id);
        part.shape.scale = scale;
        part.shape.profile_curve = 1;
        part.shape.path_curve = 16;
        part.shape.path_scale_x = 100;
        part.shape.path_scale_y = 100;
        part
    }

    /// `ApplyPhysics` and `CookPrimShape` for each part: a box child at its
    /// world pose, a volume-detect part on the sensor layer, a hollow part
    /// for the mesher, a sculpt part as its bounding box, no body for a
    /// static phantom, and a physical group's parts marked physical.
    #[test]
    fn restored_parts_make_the_bodies_apply_physics_would() {
        use ferroan_physics::ScenePrimShape;
        let quarter_z = [
            0.0,
            0.0,
            std::f32::consts::FRAC_1_SQRT_2,
            std::f32::consts::FRAC_1_SQRT_2,
        ];
        let mut root = box_part(1, [1.0, 2.0, 3.0]);
        root.group_position = [10.0, 20.0, 30.0];
        root.rotation = quarter_z;
        let mut child = box_part(2, [1.0, 1.0, 1.0]);
        child.offset = [2.0, 0.0, 0.0];
        let linked_child = child.clone();
        let mut detector = box_part(3, [1.0, 1.0, 1.0]);
        detector.volume_detect = true;
        let mut hollow = box_part(4, [1.0, 1.0, 1.0]);
        hollow.shape.profile_hollow = 5000;
        hollow.physics_shape_type = super::PHYS_SHAPE_CONVEX;
        let mut sculpt = box_part(5, [1.0, 2.0, 4.0]);
        // One extra parameter: sculpt (0x30), 17 bytes, a texture and type 1.
        sculpt.shape.extra_params = [&[1u8, 0x30, 0, 17, 0, 0, 0][..], &[0; 16], &[1]].concat();
        let scene = admit(vec![root.clone(), child, detector, hollow, sculpt]);
        let root_id = scene.groups[0].parts[0].local_id;
        let prims = scene.physics_prims(root_id);
        let locals: Vec<u32> = prims.iter().map(|prim| prim.local).collect();
        let ids: Vec<u32> = scene.groups[0]
            .parts
            .iter()
            .map(|part| part.local_id)
            .collect();
        assert_eq!(locals, ids);
        assert_eq!(
            prims[0].shape,
            ScenePrimShape::Analytic(ferroan_physics::AnalyticShape::Box {
                half: [0.5, 1.0, 1.5]
            })
        );
        assert_eq!(prims[0].position, [10.0, 20.0, 30.0]);
        assert_eq!(prims[0].rotation, quarter_z);
        assert!(!prims[0].sensor);
        // The root's quarter turn carries the child's offset onto +Y.
        let [x, y, z] = prims[1].position;
        assert!((x - 10.0).abs() < 1e-5 && (y - 22.0).abs() < 1e-5 && z == 30.0);
        assert!(prims[2].sensor);
        let ScenePrimShape::Profile(profile) = prims[3].shape else {
            panic!("the hollow box goes to the mesher: {:?}", prims[3].shape);
        };
        assert_eq!(profile.profile_hollow, 5000);
        assert_eq!(profile.size, [1.0; 3]);
        assert!(prims[3].convex && !prims[0].convex);
        assert_eq!(
            prims[4].shape,
            ScenePrimShape::Bounds {
                half: [0.5, 1.0, 2.0]
            }
        );
        assert!(prims.iter().all(|prim| !prim.physical && !prim.phantom));
        assert!(prims.iter().all(|prim| prim.dynamics.is_none()));
        assert_eq!(scene.physics_roots(), vec![root_id]);

        let mut phantom = root.clone();
        phantom.flags = super::PHANTOM;
        let scene = admit(vec![phantom]);
        assert!(
            scene
                .physics_prims(scene.groups[0].parts[0].local_id)
                .is_empty()
        );
        let mut physical = root.clone();
        physical.flags = super::PHYSICS;
        let scene = admit(vec![physical]);
        let prims = scene.physics_prims(scene.groups[0].parts[0].local_id);
        assert_eq!(prims.len(), 1);
        assert!(prims[0].physical && !prims[0].phantom);
        // A lone physical part is a dynamic body with its part's density
        // and gravity modifier; its buoyancy starts at 0.
        assert_eq!(
            prims[0].dynamics,
            Some(ferroan_physics::PrimDynamics {
                density: root.density,
                gravity_modifier: root.gravity_modifier,
                buoyancy: 0.0,
            })
        );
        assert_eq!(prims[0].link_root, prims[0].local);
        // A physical linkset's parts are all dynamic and name their root,
        // so the region scene welds them into one body. Each hands over its
        // own friction and restitution (`SceneObjectPart.cs` 5074–5075).
        let mut linked = root.clone();
        linked.flags = super::PHYSICS;
        let mut linked_child = linked_child;
        linked_child.friction = 0.25;
        linked_child.restitution = 0.9;
        let scene = admit(vec![linked, linked_child]);
        let root_id = scene.groups[0].parts[0].local_id;
        let prims = scene.physics_prims(root_id);
        assert_eq!(prims.len(), 2);
        assert!(
            prims
                .iter()
                .all(|prim| prim.physical && prim.dynamics.is_some() && prim.link_root == root_id)
        );
        assert_eq!(
            (prims[0].friction, prims[0].restitution),
            (root.friction, root.restitution)
        );
        assert_eq!((prims[1].friction, prims[1].restitution), (0.25, 0.9));
        let mut floating = root;
        floating.flags = super::PHYSICS | super::PHANTOM;
        let scene = admit(vec![floating]);
        let prims = scene.physics_prims(scene.groups[0].parts[0].local_id);
        assert!(prims[0].physical && prims[0].phantom);
    }

    /// P3.61 (Q181): the stored part's shape type becomes the two flags the
    /// worker's complexity count reads: `PRIM_PHYSICS_SHAPE_NONE` is
    /// `shape_none` — the part counts nothing toward the object's complexity
    /// (`JoltPrim.ComplexityCount`, `JoltPrim.cs` 269–277; the recorded
    /// NONE part keeps its flags and its group stays physical) — and
    /// `PhysShapeType.convex` is `convex`, with neither for a plain part.
    /// This is the one production path from storage to a `ScenePrim`; the
    /// worker's own cases build the prim by hand and would not see an
    /// inverted comparison or a wrong constant here. A NONE part stored as
    /// the root keeps a body under the default shape; a NONE child gets no
    /// body at all, which is P3.51's and not asserted here.
    #[test]
    fn the_stored_parts_shape_type_becomes_the_workers_convex_and_shape_none_flags() {
        let mut plain = box_part(1, [1.0; 3]);
        plain.flags = super::PHYSICS;
        let mut convex = box_part(2, [1.0; 3]);
        convex.physics_shape_type = super::PHYS_SHAPE_CONVEX;
        let scene = admit(vec![plain, convex]);
        let root_id = scene.groups[0].parts[0].local_id;
        let prims = scene.physics_prims(root_id);
        assert_eq!(prims.len(), 2);
        assert!(prims.iter().all(|prim| prim.physical));
        assert!(!prims[0].convex && !prims[0].shape_none);
        assert!(prims[1].convex && !prims[1].shape_none);
        let mut none = box_part(3, [1.0; 3]);
        none.flags = super::PHYSICS;
        none.physics_shape_type = super::PHYS_SHAPE_NONE;
        let scene = admit(vec![none]);
        let prims = scene.physics_prims(scene.groups[0].parts[0].local_id);
        assert_eq!(prims.len(), 1);
        assert!(prims[0].physical && prims[0].shape_none && !prims[0].convex);
    }

    /// The buoyancy overlay reaches the placement (Q466a): `physics_prims`
    /// reads the root's stored `m_buoyancy` for every member's dynamics, as
    /// the pin's actor creation reads the root's `Buoyancy` getter for each
    /// part (`SceneObjectPart.cs` 5076), on the admitted branch and the
    /// runtime branch alike. A root no `llSetBuoyancy` touched reads 0, the
    /// default the pin's restored part starts at, and a value that is not a
    /// number reaches the dynamics unchanged, which is the arm that keeps the
    /// finiteness fold in the worker rather than in this map.
    #[test]
    fn the_buoyancy_overlay_reaches_the_placement() {
        let mut physical = box_part(1, [1.0; 3]);
        physical.flags = super::PHYSICS;
        let scene = admit(vec![physical]);
        let root_id = scene.groups[0].parts[0].local_id;
        assert_eq!(scene.buoyancy(root_id), 0.0);
        let untouched = scene.physics_prims(root_id);
        scene.set_buoyancy(root_id, 0.42);
        assert_eq!(scene.buoyancy(root_id), 0.42);
        let prims = scene.physics_prims(root_id);
        assert_eq!(prims.len(), 1);
        assert_eq!(prims[0].dynamics.map(|d| d.buoyancy), Some(0.42));
        assert_ne!(prims, untouched, "the overlay rides the placement");

        // A value that is not a number rides the overlay too, and this is the
        // arm that says so on purpose: the store is the pin's unconditional
        // `m_buoyancy` write (`SceneObjectPart.cs` 1756, witnessed by
        // `the_overlays_store_what_the_handlers_forward`) and the placement
        // reads it, so the finiteness fold belongs to the worker —
        // `PrimDynamics::gravity_factor` and `place_prim`'s report under
        // `physics.prim-finite` — and not to this map. Filtering it here would
        // diverge from the pin's store to fix a divergence the pin does not
        // have, which is the remedy `docs/found/Q466a.md` records as rejected,
        // so a later "guard the overlay" edit reddens here rather than
        // silently changing the store's meaning.
        scene.set_buoyancy(root_id, f32::NAN);
        let prims = scene.physics_prims(root_id);
        assert_eq!(prims.len(), 1);
        assert!(
            prims[0]
                .dynamics
                .is_some_and(|dynamics| dynamics.buoyancy.is_nan()),
            "the overlay filtered a buoyancy the pin's store keeps: {:?}",
            prims[0].dynamics
        );

        // The runtime branch reads the same overlay: a solo installed by a
        // commit, then given a value.
        let view = scene.view(root_id).expect("the admitted part views");
        let member = super::LinkMember {
            part: (*view.part).clone(),
            update: Arc::clone(&view.update),
            flags: super::FULL_UPDATE,
        };
        assert!(scene.commit_solo(member, (uuid::Uuid::nil(), None)));
        assert_eq!(scene.buoyancy(root_id), 0.0, "the solo retires the overlay");
        scene.set_buoyancy(root_id, 0.75);
        let prims = scene.physics_prims(root_id);
        assert_eq!(prims.len(), 1);
        assert_eq!(prims[0].dynamics.map(|d| d.buoyancy), Some(0.75));
    }

    /// The stored-scene half of the handlers' rules (Q466a), each the pin's
    /// field write the handler forwards: the move remember and the stop's
    /// active-only clear (`SceneObjectGroup.cs` 3683-3685, 3709), the hover
    /// remember with its zero-height branch and C#'s `!=` reading of a NaN
    /// (3885-3892), and the buoyancy store's unconditional write
    /// (`SceneObjectPart.cs` 1756). The tau gate, the clamp, the water flag
    /// and the actor guards belong to the frame's handlers, not to these
    /// maps; a root that never asked keeps no move or hover entry, and the
    /// clear of such a root runs nothing.
    #[test]
    fn the_overlays_store_what_the_handlers_forward() {
        let mut physical = box_part(1, [1.0; 3]);
        physical.flags = super::PHYSICS;
        let scene = admit(vec![physical]);

        scene.set_move_state(
            7,
            super::MoveState {
                active: true,
                target: [1.0, 2.0, 3.0],
                tau: 1.5,
            },
        );
        assert_eq!(
            scene.move_state(7),
            Some(super::MoveState {
                active: true,
                target: [1.0, 2.0, 3.0],
                tau: 1.5,
            })
        );
        scene.clear_move_active(7);
        assert_eq!(
            scene.move_state(7),
            Some(super::MoveState {
                active: false,
                target: [1.0, 2.0, 3.0],
                tau: 1.5,
            }),
            "the stop clears only the active flag"
        );
        scene.clear_move_active(8);
        assert_eq!(scene.move_state(8), None);

        scene.set_hover_state(7, 4.0, 1, 2.0, true);
        assert_eq!(
            scene.hover_state(7),
            Some(super::HoverState {
                active: true,
                height: 4.0,
                hover_type: 1,
                tau: 2.0,
                repel: true,
            })
        );
        // The zero height clears the active flag only: the remembered
        // height, type, tau and repel stay, as a zero-height set and
        // `llStopHover` leave them at the pin.
        scene.set_hover_state(7, 0.0, 0, 0.0, false);
        assert_eq!(
            scene.hover_state(7),
            Some(super::HoverState {
                active: false,
                height: 4.0,
                hover_type: 1,
                tau: 2.0,
                repel: true,
            })
        );
        // `m_scriptHoverActive = height != 0f`: NaN is not zero, so a NaN
        // height remembers as active, exactly as C#'s `!=` reads it.
        scene.set_hover_state(7, f32::NAN, 0, 0.0, false);
        let state = scene.hover_state(7).expect("the NaN height remembers");
        assert!(state.active && state.height.is_nan());

        // The buoyancy store is unconditional and stores what it is given:
        // the finiteness refusal is the worker's, not the field's.
        scene.set_buoyancy(7, 0.5);
        assert_eq!(scene.buoyancy(7), 0.5);
        scene.set_buoyancy(7, f32::NAN);
        assert!(scene.buoyancy(7).is_nan());
        assert_eq!(scene.buoyancy(9), 0.0, "a root no set touched reads 0");
    }

    /// The three overlays retire with the root's runtime state (Q466a), at
    /// each site that drops one and beside `targets`: an admitted removal, a
    /// solo commit and the runtime removal a solo commit leaves. Local ids
    /// come from one region-wide allocator, so an entry outliving its root
    /// could only mark the next group handed that id.
    #[test]
    fn the_overlays_retire_with_the_root() {
        let mut physical = box_part(1, [1.0; 3]);
        physical.flags = super::PHYSICS;
        let scene = admit(vec![physical]);
        let root_id = scene.groups[0].parts[0].local_id;

        let view = scene.view(root_id).expect("the admitted part views");
        let member = super::LinkMember {
            part: (*view.part).clone(),
            update: Arc::clone(&view.update),
            flags: super::FULL_UPDATE,
        };
        assert!(scene.commit_solo(member, (uuid::Uuid::nil(), None)));
        scene.set_move_state(
            root_id,
            super::MoveState {
                active: true,
                target: [1.0; 3],
                tau: 1.0,
            },
        );
        scene.set_hover_state(root_id, 2.0, 0, 1.0, false);
        scene.set_buoyancy(root_id, 0.25);
        assert!(scene.move_state(root_id).is_some());
        assert!(scene.hover_state(root_id).is_some());

        // The runtime root the commit leaves retires them at the removal.
        assert!(scene.remove_group(root_id));
        assert_eq!(scene.move_state(root_id), None);
        assert_eq!(scene.hover_state(root_id), None);
        assert_eq!(scene.buoyancy(root_id), 0.0);

        // An admitted removal retires them the same way.
        let mut physical = box_part(2, [1.0; 3]);
        physical.flags = super::PHYSICS;
        let scene = admit(vec![physical]);
        let root_id = scene.groups[0].parts[0].local_id;
        scene.set_move_state(
            root_id,
            super::MoveState {
                active: true,
                target: [1.0; 3],
                tau: 1.0,
            },
        );
        scene.set_hover_state(root_id, 2.0, 0, 1.0, false);
        scene.set_buoyancy(root_id, 0.25);
        assert!(scene.remove_group(root_id));
        assert_eq!(scene.move_state(root_id), None);
        assert_eq!(scene.hover_state(root_id), None);
        assert_eq!(scene.buoyancy(root_id), 0.0);
    }

    /// The terse ride (Q466a): `llStopMoveToTarget`'s stop information —
    /// `ScheduleTerseUpdate` with no content change (`SceneObjectPart.cs`
    /// 3442-3469) — runs the change path the pin's CRC bump and
    /// `HasGroupChanged` ride: the block revise and the root stamp, with the
    /// root joining the physics-dirty set. The part's fields and the
    /// placement read from them come out unchanged, and an unknown root runs
    /// nothing, as the pin's null-parent, deleted and null-scene guards do.
    #[test]
    fn the_terse_ride_stamps_without_changing_content() {
        let mut physical = box_part(1, [1.0; 3]);
        physical.flags = super::PHYSICS;
        let scene = admit(vec![physical]);
        let root_id = scene.groups[0].parts[0].local_id;
        let before = scene.physics_prims(root_id);
        scene.take_physics_dirty();
        scene.schedule_terse_update(root_id);
        assert_eq!(
            scene.take_physics_dirty(),
            vec![(root_id, PhysicsDirty::Flags)]
        );
        let after = scene.physics_prims(root_id);
        assert_eq!(before, after, "the ride writes no content");
        scene.schedule_terse_update(4242);
        assert_eq!(
            scene.take_physics_dirty(),
            Vec::<(u32, PhysicsDirty)>::new()
        );
    }

    /// Q125 (P3.44): the stored `RotationAxisLocks` byte reaches physics on
    /// the root alone. `AddToPhysics` hands the locks to the root only
    /// (`SceneObjectPart.cs` 5078–5082), and `SetAxisRotation` writes the
    /// byte to `RootPart` and nowhere else (`SceneObjectGroup.cs`
    /// 6147–6183), so a child never holds one in the pin: its physics entry
    /// stays at zero whatever the stored part says, and the worker's
    /// forwarding has no child byte to find.
    #[test]
    fn stored_locks_reach_the_root_prim_only() {
        let mut root = box_part(1, [1.0; 3]);
        root.flags = super::PHYSICS;
        root.rotation_axis_locks = 0x0E;
        let mut child = box_part(2, [1.0; 3]);
        child.offset = [2.0, 0.0, 0.0];
        child.rotation_axis_locks = 0x04;
        let scene = admit(vec![root, child]);
        let root_id = scene.groups[0].parts[0].local_id;
        let child_id = scene.groups[0].parts[1].local_id;
        let prims = scene.physics_prims(root_id);
        assert_eq!(prims.len(), 2);
        let root_prim = prims
            .iter()
            .find(|prim| prim.local == root_id)
            .expect("the root's prim");
        let child_prim = prims
            .iter()
            .find(|prim| prim.local == child_id)
            .expect("the child's prim");
        assert_eq!(
            root_prim.rotation_axis_locks, 0x0E,
            "the root did not carry its stored byte"
        );
        assert_eq!(
            child_prim.rotation_axis_locks, 0,
            "a child carried a byte to physics"
        );
    }

    /// A deleted group is marked for the frame's next physics sync, and then
    /// makes no bodies.
    #[test]
    fn a_removed_group_is_dirty_and_has_no_bodies() {
        let scene = admit(vec![box_part(1, [1.0; 3])]);
        let root_id = scene.groups[0].parts[0].local_id;
        assert!(scene.take_physics_dirty().is_empty());
        assert_eq!(scene.physics_prims(root_id).len(), 1);
        assert!(scene.remove_group(root_id));
        assert_eq!(
            scene.take_physics_dirty(),
            vec![(root_id, PhysicsDirty::Flags)]
        );
        assert!(scene.take_physics_dirty().is_empty());
        assert!(scene.physics_prims(root_id).is_empty());
        assert!(scene.physics_roots().is_empty());
    }

    #[test]
    fn a_forced_backup_includes_a_name_edit() {
        let mut root = crate::xml::blank_part();
        root.uuid = uuid::Uuid::from_u128(1);
        root.name = "before".to_owned();
        let scene = admit(vec![root]);
        let id = scene.groups[0].parts[0].local_id;
        assert!(scene.set_text(id, Some("after".to_owned()), None));
        let prepared = scene.collect_backup(i64::MAX, &policy(), true, true, &mut || 0);
        assert_eq!(prepared.batch.save.len(), 1);
        assert_eq!(prepared.batch.save[0].parts[0].name, "after");
        assert_eq!(prepared.roots, vec![id]);
        scene.commit_backup(&prepared.roots);
        let again = scene.collect_backup(i64::MAX, &policy(), true, true, &mut || 0);
        assert!(again.batch.save.is_empty());
    }

    /// A seated group is out of the region store, periodic and forced alike.
    /// The seat takes it out three times over: `DeleteFromStorage` at the
    /// attach (`AttachmentsModule.cs` 1130), `isTimeToPersist`'s attachment
    /// term (`SceneObjectGroup.cs` 293–296), and the only path to
    /// `AttachToAgent` first calling `group.DetachFromBackup()`
    /// (`AttachmentsModule.cs` 709 — a rez from inventory arrives through
    /// 1359 into the same method), which unsubscribes `ProcessBackup` and
    /// sets `Backup = false` (`SceneObjectGroup.cs` 4786–4795), so
    /// `ProcessBackup` returns at 3224–3229 on `!Backup` before its
    /// `isTimeToPersist() || forcedBackup` test (3294). The control leg is
    /// the same call on the same group before it is seated, so the skip can
    /// only be the registry read; a builder that keeps hardcoding
    /// `attachment: false` or `backup: true` saves the seated group and this
    /// test goes red (Q571a).
    #[test]
    fn a_seated_group_is_skipped_by_the_periodic_backup() {
        let mut root = crate::xml::blank_part();
        root.uuid = uuid::Uuid::from_u128(41);
        let scene = admit(vec![root]);
        let id = scene.groups[0].parts[0].local_id;
        assert!(scene.set_text(id, Some("due".to_owned()), None));

        // Control: dirty and due, the unseated group is saved.
        let control = scene.collect_backup(i64::MAX, &policy(), false, false, &mut || 0);
        assert_eq!(
            control.batch.save.len(),
            1,
            "the dirty group is due without the mark"
        );
        scene.commit_backup(&control.roots);

        // Seated, then dirty again: the periodic backup skips it and leaves
        // the mark, and the forced save does not store it either — the seat
        // took the group out of backup (709), and `ProcessBackup` returns on
        // `!Backup` (3224–3229) before the forced test (3294).
        scene.set_attachment(id, 4);
        assert!(scene.set_text(id, Some("worn".to_owned()), None));
        let skipped = scene.collect_backup(i64::MAX, &policy(), false, false, &mut || 0);
        assert!(
            skipped.batch.save.is_empty(),
            "isTimeToPersist is false for an attachment"
        );
        assert!(skipped.roots.is_empty());
        assert!(
            scene.runtime().dirty.contains(&id),
            "the skip leaves the mark"
        );
        let forced = scene.collect_backup(i64::MAX, &policy(), true, false, &mut || 0);
        assert!(
            forced.batch.save.is_empty(),
            "the pin never stores a worn group, forced or not (709, 3224)"
        );
        assert!(forced.roots.is_empty());
        // The state rewrite never runs for a skipped group either: it lives
        // inside the branch the `!Backup` return skips, so a worn group's
        // live `State` is not moved into `LastAttachPoint` while the registry
        // still says worn.
        assert!(
            forced.full.is_empty(),
            "the rewrite does not run for a group out of backup"
        );
        assert!(
            scene.runtime().dirty.contains(&id),
            "the forced skip leaves the mark too"
        );

        // Lifted and dirty again: the periodic path is back.
        scene.clear_attachment(id);
        assert!(scene.set_text(id, Some("lifted".to_owned()), None));
        let lifted = scene.collect_backup(i64::MAX, &policy(), false, false, &mut || 0);
        assert_eq!(
            lifted.batch.save.len(),
            1,
            "the lift restores the periodic path"
        );
        assert_eq!(lifted.batch.save[0].parts[0].name, "lifted");
    }

    /// A removed root stays out of the backup even with a dirty mark on it.
    /// The state is constructed, not one the derez path leaves behind:
    /// `remove_group` clears the mark itself (2189–2190), so the region's
    /// shutdown-backup test never reaches this skip. What the skip guarantees
    /// is that a root the scene has unlinked is not saved whatever its marks
    /// say, and that skipping it also clears the mark.
    #[test]
    fn a_removed_root_is_not_saved_while_it_still_carries_a_dirty_mark() {
        let mut root = crate::xml::blank_part();
        root.uuid = uuid::Uuid::from_u128(31);
        root.name = "gone".to_owned();
        let scene = admit(vec![root]);
        let id = scene.groups[0].parts[0].local_id;
        assert!(scene.remove_group(id));
        scene.runtime().dirty.insert(id);

        let prepared = scene.collect_backup(i64::MAX, &policy(), true, true, &mut || 0);
        assert!(
            prepared.batch.save.is_empty(),
            "the removed root is not saved, dirty or not"
        );
        assert!(prepared.roots.is_empty());
        assert!(
            !scene.runtime().dirty.contains(&id),
            "the skip drops the mark, as `drop_dirty` does"
        );
        let again = scene.collect_backup(i64::MAX, &policy(), true, true, &mut || 0);
        assert!(again.batch.save.is_empty());
    }

    #[test]
    fn a_backup_copy_reads_the_clock_once_per_part_and_leaves_the_live_revision() {
        let mut root = crate::xml::blank_part();
        root.uuid = uuid::Uuid::from_u128(21);
        root.pseudo_crc = Some(7401);
        let mut child = root.clone();
        child.uuid = uuid::Uuid::from_u128(22);
        child.pseudo_crc = Some(7402);
        let scene = admit(vec![root, child]);
        let root_id = scene.groups[0].parts[0].local_id;
        let child_id = scene.groups[0].parts[1].local_id;
        assert!(scene.set_text(root_id, Some("edited root".to_owned()), None));
        let first = 6_380_000_000_000_740_200_i64;
        let mut step = 0i64;
        let prepared = scene.collect_backup(i64::MAX, &policy(), true, true, &mut || {
            let tick = first + step;
            step += 1;
            tick
        });
        assert_eq!(step, 2);
        let saved = &prepared.batch.save[0].parts;
        assert_eq!(
            saved[0].pseudo_crc,
            Some(crate::persist::backup_copy_crc(first))
        );
        assert_eq!(
            saved[1].pseudo_crc,
            Some(crate::persist::backup_copy_crc(first + 1))
        );
        assert_ne!(saved[0].pseudo_crc, saved[1].pseudo_crc);
        assert_eq!(
            scene.view(root_id).expect("root").part.pseudo_crc,
            Some(7401)
        );
        assert_eq!(
            scene.view(child_id).expect("child").part.pseudo_crc,
            Some(7402)
        );
    }

    #[test]
    fn a_primitive_root_state_becomes_the_last_attach_point() {
        let mut root = crate::xml::blank_part();
        root.uuid = uuid::Uuid::from_u128(4);
        root.shape.pcode = 9;
        root.shape.state = 4;
        let mut child = root.clone();
        child.uuid = uuid::Uuid::from_u128(5);
        child.shape.state = 0;
        let scene = admit(vec![root, child]);
        let root_id = scene.groups[0].parts[0].local_id;
        let child_id = scene.groups[0].parts[1].local_id;
        assert!(scene.set_text(root_id, Some("worn".to_owned()), None));
        let prepared = scene.collect_backup(i64::MAX, &policy(), true, true, &mut || 0);
        assert_eq!(prepared.full, vec![root_id, child_id]);
        let live = scene.view(root_id).expect("root");
        assert_eq!(live.part.shape.state, 0);
        assert_eq!(live.part.shape.last_attach_point, 4);
        assert_eq!(prepared.batch.save[0].parts[0].shape.state, 0);
        assert_eq!(prepared.batch.save[0].parts[0].shape.last_attach_point, 4);
        assert_eq!(prepared.batch.save[0].parts[0].name, "worn");
    }

    #[test]
    fn a_temporary_group_is_queued_for_deletion_and_not_saved() {
        let mut root = crate::xml::blank_part();
        root.uuid = uuid::Uuid::from_u128(8);
        let scene = admit(vec![root]);
        let id = scene.groups[0].parts[0].local_id;
        assert!(scene.set_text(id, Some("temp".to_owned()), None));
        let effect = scene.apply_flag_edit(&PrimFlagEdit::Flags {
            local_id: id,
            use_physics: false,
            temporary: true,
            phantom: false,
            extra: None,
        });
        assert!(effect.stored);
        assert_eq!(scene.take_pending_deletes(), vec![uuid::Uuid::from_u128(8)]);
        let prepared = scene.collect_backup(i64::MAX, &policy(), true, true, &mut || 0);
        assert!(prepared.batch.save.is_empty());
        assert!(prepared.batch.delete.is_empty());

        scene.apply_flag_edit(&PrimFlagEdit::Flags {
            local_id: id,
            use_physics: false,
            temporary: true,
            phantom: false,
            extra: None,
        });
        assert_eq!(scene.take_pending_deletes(), vec![uuid::Uuid::from_u128(8)]);
    }

    #[test]
    fn an_unchanged_extra_physics_block_does_not_queue_a_delete() {
        let mut root = crate::xml::blank_part();
        root.uuid = uuid::Uuid::from_u128(11);
        let scene = admit(vec![root]);
        let id = scene.groups[0].parts[0].local_id;
        let effect = scene.apply_flag_edit(&PrimFlagEdit::Flags {
            local_id: id,
            use_physics: false,
            temporary: true,
            phantom: false,
            extra: Some(crate::prim_flags::ExtraPhysics {
                shape_type: 0,
                density: 1000.0,
                friction: 0.6,
                restitution: 0.5,
                gravity_multiplier: 1.0,
            }),
        });
        assert!(!effect.stored);
        assert!(scene.take_pending_deletes().is_empty());
        let flags = scene.view(id).expect("root").part.flags;
        assert_eq!(flags & 0x2000_0000, 0);
    }

    #[test]
    fn a_return_to_permanent_drops_a_delete_that_has_not_been_written() {
        let mut root = crate::xml::blank_part();
        root.uuid = uuid::Uuid::from_u128(12);
        let scene = admit(vec![root]);
        let id = scene.groups[0].parts[0].local_id;
        scene.apply_flag_edit(&PrimFlagEdit::Flags {
            local_id: id,
            use_physics: false,
            temporary: true,
            phantom: false,
            extra: None,
        });
        let queued = scene.take_pending_deletes();
        scene.restore_deletes(&queued);
        scene.apply_flag_edit(&PrimFlagEdit::Flags {
            local_id: id,
            use_physics: false,
            temporary: false,
            phantom: false,
            extra: None,
        });
        assert!(scene.take_pending_deletes().is_empty());
        scene.restore_deletes(&queued);
        assert!(scene.set_text(id, Some("permanent".to_owned()), None));
        let prepared = scene.collect_backup(i64::MAX, &policy(), true, true, &mut || 0);
        assert!(prepared.batch.delete.is_empty());
        assert_eq!(prepared.batch.save.len(), 1);
        assert_eq!(prepared.batch.save[0].parts[0].name, "permanent");
        assert_eq!(prepared.batch.save[0].parts[0].flags & 0x2000_0000, 0);
    }

    /// Q504's FIX 1: `PRIM_TEMP_ON_REZ` and `llSetStatus`'s
    /// `STATUS_PHYSICS`/`STATUS_PHANTOM` bits reach the pin's group dance
    /// through `ScriptSetTemporaryStatus` and the two sibling status writes,
    /// and the dance is the same `DeleteFromStorage` / `AttachToBackup` pair the
    /// flag packet runs (`SceneObjectGroup.cs` 5394-5405). Before this, a
    /// script's temporary write set the bit and stopped: the saved copy stayed
    /// on disk and the object came back on a restart.
    #[test]
    fn a_script_temporary_status_write_removes_a_saved_group() {
        let mut root = crate::xml::blank_part();
        root.uuid = uuid::Uuid::from_u128(31);
        let scene = admit(vec![root]);
        let id = scene.groups[0].parts[0].local_id;
        assert!(scene.set_text(id, Some("saved".to_owned()), None));
        let saved = scene.collect_backup(i64::MAX, &policy(), true, true, &mut || 0);
        assert_eq!(saved.batch.save.len(), 1);
        assert!(saved.batch.delete.is_empty());

        let effect = scene.apply_flag_edit(&PrimFlagEdit::ScriptTemporaryStatus {
            local_id: id,
            temporary: true,
        });
        assert!(effect.stored);
        let prepared = scene.collect_backup(i64::MAX, &policy(), true, true, &mut || 0);
        assert!(prepared.batch.save.is_empty());
        assert_eq!(prepared.batch.delete, vec![uuid::Uuid::from_u128(31)]);
    }

    #[test]
    fn a_script_return_to_permanent_saves_a_temporary_group_again() {
        let mut root = crate::xml::blank_part();
        root.uuid = uuid::Uuid::from_u128(32);
        let scene = admit(vec![root]);
        let id = scene.groups[0].parts[0].local_id;
        assert!(scene.set_text(id, Some("temporary".to_owned()), None));
        scene.apply_flag_edit(&PrimFlagEdit::ScriptTemporaryStatus {
            local_id: id,
            temporary: true,
        });
        let queued = scene.take_pending_deletes();
        scene.restore_deletes(&queued);

        scene.apply_flag_edit(&PrimFlagEdit::ScriptTemporaryStatus {
            local_id: id,
            temporary: false,
        });
        assert!(scene.take_pending_deletes().is_empty());
        assert!(scene.set_text(id, Some("permanent".to_owned()), None));
        let prepared = scene.collect_backup(i64::MAX, &policy(), true, true, &mut || 0);
        assert!(prepared.batch.delete.is_empty());
        assert_eq!(prepared.batch.save.len(), 1);
        assert_eq!(prepared.batch.save[0].parts[0].name, "permanent");
        assert_eq!(prepared.batch.save[0].parts[0].flags & 0x2000_0000, 0);
    }

    /// The other two status writes pass the group's own `IsTemporary` through
    /// (`SceneObjectGroup.cs` 3601-3609), so a group that stands temporary
    /// re-asserts its delete on either of them even though neither names the
    /// bit — the `!Backup` branch of the dance being what makes the write
    /// observable the second time.
    #[test]
    fn a_phantom_status_write_re_asserts_a_temporary_groups_delete() {
        let mut root = crate::xml::blank_part();
        root.uuid = uuid::Uuid::from_u128(33);
        let scene = admit(vec![root]);
        let id = scene.groups[0].parts[0].local_id;
        scene.apply_flag_edit(&PrimFlagEdit::Flags {
            local_id: id,
            use_physics: false,
            temporary: true,
            phantom: false,
            extra: None,
        });
        assert_eq!(
            scene.take_pending_deletes(),
            vec![uuid::Uuid::from_u128(33)]
        );

        scene.apply_flag_edit(&PrimFlagEdit::ScriptStatusFlags {
            local_id: id,
            use_physics: false,
            phantom: true,
        });
        assert_eq!(
            scene.take_pending_deletes(),
            vec![uuid::Uuid::from_u128(33)]
        );

        let mut root = crate::xml::blank_part();
        root.uuid = uuid::Uuid::from_u128(34);
        let scene = admit(vec![root]);
        let id = scene.groups[0].parts[0].local_id;
        scene.apply_flag_edit(&PrimFlagEdit::ScriptStatusFlags {
            local_id: id,
            use_physics: true,
            phantom: false,
        });
        assert!(scene.take_pending_deletes().is_empty());
    }

    /// The three status writes resolve `part.ParentGroup` (`LSLSystemAPI.cs`
    /// 8026-8029), so a rule landing on a child runs the group's dance over the
    /// group's own uuid — unlike Q531's volume-detect write, whose child path
    /// runs the part's own `UpdatePrimFlags` and notes nothing.
    #[test]
    fn a_child_addressed_status_write_runs_the_groups_dance() {
        let mut root = crate::xml::blank_part();
        root.uuid = uuid::Uuid::from_u128(35);
        let mut child = root.clone();
        child.uuid = uuid::Uuid::from_u128(36);
        let scene = admit(vec![root, child]);
        let child_id = scene.groups[0].parts[1].local_id;

        scene.apply_flag_edit(&PrimFlagEdit::ScriptTemporaryStatus {
            local_id: child_id,
            temporary: true,
        });
        assert_eq!(
            scene.take_pending_deletes(),
            vec![uuid::Uuid::from_u128(35)]
        );
    }

    #[test]
    fn a_later_edit_refreshes_the_persistence_window() {
        let mut root = crate::xml::blank_part();
        root.uuid = uuid::Uuid::from_u128(13);
        let scene = admit(vec![root]);
        let id = scene.groups[0].parts[0].local_id;
        scene.set_persist_window(100, 1_000_000);
        scene.set_empty_region(true);
        assert!(scene.set_text(id, Some("one".to_owned()), None));
        let first = scene.changed_ticks_for_test(id);
        let withheld = scene.collect_backup(first + 150, &policy(), false, false, &mut || 0);
        assert!(withheld.batch.save.is_empty());
        scene.set_empty_region(false);
        assert!(scene.set_text(id, Some("two".to_owned()), None));
        let last = scene.changed_ticks_for_test(id);
        let saved = scene.collect_backup(last + 150, &policy(), false, false, &mut || 0);
        assert_eq!(saved.batch.save.len(), 1);
        assert_eq!(saved.batch.save[0].parts[0].name, "two");
    }

    /// The pin's `UpdatePartFlags` runs its storage dance on every group
    /// write — `SetTemporary` detaches from the backup and deletes from
    /// storage, otherwise a part not backed up attaches again
    /// (`SceneObjectGroup.cs` 5394-5405 at the pin) — and Q531's root
    /// volume-detect write goes through that dance (`SceneObjectPart.cs`
    /// 5972-5978: the root's `UpdatePrimFlags`, then `UpdateFlags` back
    /// into the group). The arm re-asserts the root's temporary bit: a
    /// temporary root whose delete has already been taken queues it again,
    /// a non-temporary root queues nothing, and a child's write — the part's
    /// own `UpdatePrimFlags`, never the group's dance — notes nothing.
    #[test]
    fn a_volume_detect_write_re_asserts_the_root_storage_state() {
        // The temporary root: the flag packet queues its delete, a backup
        // pass takes it, and the volume-detect write puts it back — the
        // pin's DeleteFromStorage re-asserted on the group path.
        let mut root = crate::xml::blank_part();
        root.uuid = uuid::Uuid::from_u128(32);
        let scene = admit(vec![root]);
        let id = scene.groups[0].parts[0].local_id;
        scene.apply_flag_edit(&PrimFlagEdit::Flags {
            local_id: id,
            use_physics: false,
            temporary: true,
            phantom: false,
            extra: None,
        });
        assert_eq!(
            scene.take_pending_deletes(),
            vec![uuid::Uuid::from_u128(32)]
        );
        scene.apply_flag_edit(&PrimFlagEdit::ScriptVolumeDetect {
            local_id: id,
            set_volume: true,
        });
        assert_eq!(
            scene.take_pending_deletes(),
            vec![uuid::Uuid::from_u128(32)],
            "the root's volume-detect write re-asserts its temporary delete"
        );

        // The non-temporary root: the write notes nothing to queue.
        let mut plain = crate::xml::blank_part();
        plain.uuid = uuid::Uuid::from_u128(33);
        let scene = admit(vec![plain]);
        let id = scene.groups[0].parts[0].local_id;
        scene.apply_flag_edit(&PrimFlagEdit::ScriptVolumeDetect {
            local_id: id,
            set_volume: true,
        });
        assert!(scene.take_pending_deletes().is_empty());

        // The child's write in a temporary linkset: the part's own
        // `UpdatePrimFlags`, never the group's dance, so the root's delete
        // state stands untouched — even with its queue drained.
        let mut root = crate::xml::blank_part();
        root.uuid = uuid::Uuid::from_u128(34);
        let mut child = crate::xml::blank_part();
        child.uuid = uuid::Uuid::from_u128(35);
        let scene = admit(vec![root, child]);
        let root_id = scene.groups[0].parts[0].local_id;
        let child_id = scene.groups[0].parts[1].local_id;
        scene.apply_flag_edit(&PrimFlagEdit::Flags {
            local_id: root_id,
            use_physics: false,
            temporary: true,
            phantom: false,
            extra: None,
        });
        assert_eq!(
            scene.take_pending_deletes(),
            vec![uuid::Uuid::from_u128(34)]
        );
        scene.apply_flag_edit(&PrimFlagEdit::ScriptVolumeDetect {
            local_id: child_id,
            set_volume: true,
        });
        assert!(
            scene.take_pending_deletes().is_empty(),
            "a child's volume-detect write never reaches the group's storage dance"
        );
    }
}

#[cfg(test)]
mod physics_cost_tests {
    use super::*;
    use ferroan_physics::{BodyEdit, FlagBody, Physics, PlacedBody};
    #[test]
    fn part_cost_uses_its_shape_type_and_the_live_actor_count() {
        let trace = include_str!("../../../fixtures/jolt-record/resize.txt");
        let expected = |name: &str| {
            let prefix = format!("cost {name} ");
            let value = trace
                .lines()
                .find_map(|line| line.strip_prefix(&prefix))
                .unwrap();
            u32::from_str_radix(value, 16).unwrap()
        };
        let worker = Physics::for_frame(1.0 / 11.0).unwrap();
        worker
            .create_placed(PlacedBody {
                position: [0., 0., 30.],
                half: [0.5; 3],
                flags: FlagBody {
                    physical: true,
                    selected: false,
                    phantom: false,
                    volume_detect: false,
                    kinematic: false,
                },
            })
            .unwrap();
        let mut part = crate::xml::blank_part();
        part.physics_shape_type = 0;
        let actor = Some((&worker, 0));
        assert_eq!(
            part.physics_cost(actor).unwrap().to_bits(),
            expected("prim")
        );
        worker.edit_body(0, BodyEdit::Sphere).unwrap();
        worker.edit_body(0, BodyEdit::Size([2., 1., 1.])).unwrap();
        assert_eq!(
            part.physics_cost(actor).unwrap().to_bits(),
            expected("ellipsoid")
        );
        part.physics_shape_type = PHYS_SHAPE_NONE;
        assert_eq!(
            part.physics_cost(actor).unwrap().to_bits(),
            expected("none")
        );
    }
}

/// Q573: `SceneObjectGroup.SetInertiaData` / `GetInertiaData` at the stored
/// scene. The recorded reference is `fixtures/regionstore/inertia.json`: the
/// pin's probe set the seven cases, read the cell text and the stored value
/// back, and read `GetInertiaData` for the ten non-physical cases. Float
/// fields are little-endian hex, as the fixture's `conventions` states.
#[cfg(test)]
mod inertia_tests {
    use super::*;
    use ferroan_physics::ScenePrimState;

    fn fixture() -> serde_json::Value {
        let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../fixtures/regionstore/inertia.json");
        serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap()
    }

    /// The fixture's little-endian float hex, exactly as recorded.
    fn le(hex: &str) -> f32 {
        let bytes: Vec<u8> = (0..hex.len() / 2)
            .map(|i| u8::from_str_radix(&hex[2 * i..2 * i + 2], 16).unwrap())
            .collect();
        f32::from_bits(u32::from_le_bytes(bytes.try_into().unwrap()))
    }

    fn le3(values: &serde_json::Value) -> [f32; 3] {
        let array = values.as_array().unwrap();
        [
            le(array[0].as_str().unwrap()),
            le(array[1].as_str().unwrap()),
            le(array[2].as_str().unwrap()),
        ]
    }

    fn le4(values: &serde_json::Value) -> [f32; 4] {
        let array = values.as_array().unwrap();
        [
            le(array[0].as_str().unwrap()),
            le(array[1].as_str().unwrap()),
            le(array[2].as_str().unwrap()),
            le(array[3].as_str().unwrap()),
        ]
    }

    fn bits(v: f32) -> u32 {
        v.to_bits()
    }

    /// The fixture spells small integers as decimal strings.
    fn json_u32(value: &serde_json::Value) -> u32 {
        match value {
            serde_json::Value::String(text) => text.parse().unwrap(),
            other => other.as_u64().unwrap() as u32,
        }
    }

    /// A stored group of one root (and any children), admitted with the same
    /// shape the appearance tests use.
    fn admit(parts: Vec<ObjectPart>) -> (StoredScene, u32) {
        let mut next = 10u32;
        let scene = StoredScene::admit(
            Arc::new(vec![crate::ObjectGroup {
                from_item_id: Uuid::nil(),
                rez_parameter: None,
                parts,
            }]),
            None,
            crate::PhysicsScaleLimits::default(),
            true,
            false,
            || {
                let id = next;
                next += 1;
                id
            },
        );
        let root = scene.groups[0].parts[0].local_id;
        (scene, root)
    }

    fn case_part(position: [f32; 3], rotation: [f32; 4], flags: u32) -> ObjectPart {
        let mut part = crate::xml::blank_part();
        part.group_position = position;
        part.rotation = rotation;
        part.flags = flags;
        part
    }

    /// The ten recorded `GetInertiaData` reads — five hand-picked and five
    /// seeded-random: every part without an actor,
    /// so the computed branch. The centre bits are the ones the pin's
    /// `Ptot -= group position`, weighted by `1/totmass` when it is not zero,
    /// turned by the conjugate of the root rotation — the exact matrix-form
    /// multiply the recorded values pin.
    #[test]
    fn the_computed_branch_matches_the_recorded_gets() {
        let fixture = fixture();
        let cases = fixture["gets"].as_array().unwrap();
        assert_eq!(cases.len(), 10, "the probe recorded ten gets");
        for case in cases {
            let name = case["name"].as_str().unwrap();
            let root_facts = &case["root"];
            let position = le3(&root_facts["position"]);
            let rotation = le4(&root_facts["rotation"]);
            let flags = json_u32(&root_facts["flags"]);
            let children = case["children"].as_array().unwrap();
            let mut parts = vec![case_part(position, rotation, flags)];
            for (index, child) in children.iter().enumerate() {
                let mut part = crate::xml::blank_part();
                part.offset = le3(&child["offset"]);
                part.parent_id = json_u32(&child["parent_id"]);
                part.link_num = index as i32 + 1;
                parts.push(part);
            }
            let (scene, root) = admit(parts);
            let states = HashMap::new();
            let got = scene
                .inertia_data(root, &states)
                .unwrap_or_else(|| panic!("{name}: the stored group must answer"));
            let result = &case["result"];
            assert_eq!(
                bits(got.mass),
                bits(le(result["mass"].as_str().unwrap())),
                "{name}: mass"
            );
            assert_eq!(
                got.center.map(bits),
                le3(&result["center"]).map(bits),
                "{name}: centre"
            );
            assert_eq!(
                got.inertia.map(bits),
                le3(&result["inertia"]).map(bits),
                "{name}: inertia"
            );
            assert_eq!(
                got.rotation.map(bits),
                le4(&result["aux"]).map(bits),
                "{name}: aux"
            );
        }
    }

    /// The physical branch: the root carries the `Physics` flag and the worker
    /// reports its actor, so the answer is the actor's base data —
    /// `PhysicsActor.GetInertiaData` (`PhysicsActor.cs` 631–641): the mass,
    /// the centre of mass minus the position, and zero inertia and aux. The
    /// stored override plays no part; the masses the pin recorded for a real
    /// body are `fixtures/jolt-record/inertia.txt`'s `created_mass`.
    #[test]
    fn the_physical_branch_forwards_the_actors_base_data() {
        let mut part = case_part([40.0, 40.0, 30.5], [0.0, 0.0, 0.0, 1.0], PHYSICS);
        part.phys_inertia = Some(PhysicsInertia {
            mass: 500.0,
            center: [0.25, 0.5, 0.75],
            inertia: [2.0, 3.0, 4.0],
            rotation: [0.1, 0.2, 0.3, 0.9],
        });
        let (scene, root) = admit(vec![part]);
        let mut states = HashMap::new();
        states.insert(
            root,
            ScenePrimState {
                body: true,
                welded: false,
                position: [40.0, 40.0, 30.5],
                rotation: [0.0, 0.0, 0.0, 1.0],
                velocity: [0.0; 3],
                angular: [0.0; 3],
                mass: 10.0,
                body_mass: 10.0,
                center_of_mass: [40.5, 39.75, 30.25],
            },
        );
        let got = scene.inertia_data(root, &states).expect("physical root");
        // 10.0 kg is the recorded created mass of the pin's 1 m box at
        // density 1000; the answer is the actor's mass, not the override's.
        let created = include_str!("../../../fixtures/jolt-record/inertia.txt")
            .lines()
            .find_map(|line| line.strip_prefix("created_mass "))
            .expect("the recorded created mass");
        assert_eq!(bits(got.mass), u32::from_str_radix(created, 16).unwrap());
        assert_eq!(
            got.center,
            [0.5, -0.25, -0.25],
            "centre of mass minus position"
        );
        assert_eq!(got.inertia, [0.0; 3]);
        assert_eq!(got.rotation, [0.0; 4]);
    }

    /// The weighted computed branch with a non-zero total mass. The ten
    /// recorded gets all run with every part actor-less, so there the
    /// weighting and the division answer as an unweighted sum does and no
    /// recorded case exercises them; this case follows the pin's lines
    /// directly — `Ptot += GetPartCenterOfMass() * m`, `totmass += m`, the
    /// `1 / totmass` division with its zero guard, `TotalMass = GetMass()`,
    /// minus `AbsolutePosition` and the conjugate turn (`SceneObjectGroup.cs`
    /// 6526–6544 and 6565–6568 at Pin10). An actor-less root at (10, 20, 30)
    /// under the identity stored rotation, two children whose worker states
    /// carry mass 3.0 at (14, 20, 30) and 1.0 at (18, 20, 30) — each state
    /// centre deliberately different from that child's absolute position, so
    /// reading the fallback instead of the actor's centre moves the answer
    /// too. The masses sum to exactly 4.0 and 1/4 is exact in f32: Ptot
    /// (60, 80, 120) quarters to (15, 20, 30), the group position comes off
    /// and the identity conjugate turns nothing, so every expected value is
    /// exact and no bit noise can mask a weighting error.
    #[test]
    fn a_nonzero_mass_group_weights_the_centers_and_totals_the_mass() {
        let mut root_part = case_part([10.0, 20.0, 30.0], [0.0, 0.0, 0.0, 1.0], 0);
        root_part.uuid = Uuid::from_u128(0x5730_0004);
        let mut child_a = crate::xml::blank_part();
        child_a.uuid = Uuid::from_u128(0x5730_0005);
        child_a.parent_id = 1;
        let mut child_b = crate::xml::blank_part();
        child_b.uuid = Uuid::from_u128(0x5730_0006);
        child_b.parent_id = 1;
        child_b.offset = [0.0, 8.0, 0.0];
        let (scene, root) = admit(vec![root_part, child_a, child_b]);
        let child_a_id = scene.groups[0].parts[1].local_id;
        let child_b_id = scene.groups[0].parts[2].local_id;
        let mut states = HashMap::new();
        states.insert(
            child_a_id,
            ScenePrimState {
                body: true,
                welded: false,
                position: [14.0, 20.0, 30.0],
                rotation: [0.0, 0.0, 0.0, 1.0],
                velocity: [0.0; 3],
                angular: [0.0; 3],
                mass: 3.0,
                body_mass: 3.0,
                center_of_mass: [14.0, 20.0, 30.0],
            },
        );
        states.insert(
            child_b_id,
            ScenePrimState {
                body: true,
                welded: false,
                position: [10.0, 28.0, 30.0],
                rotation: [0.0, 0.0, 0.0, 1.0],
                velocity: [0.0; 3],
                angular: [0.0; 3],
                mass: 1.0,
                body_mass: 1.0,
                center_of_mass: [18.0, 20.0, 30.0],
            },
        );
        let got = scene.inertia_data(root, &states).expect("computed root");
        assert_eq!(bits(got.mass), bits(4.0), "TotalMass is the summed mass");
        assert_eq!(
            got.center.map(bits),
            [5.0f32, 0.0, 0.0].map(bits),
            "the weighted sum over the actor centres, minus the group position"
        );
        assert_eq!(got.inertia, [0.0; 3]);
        assert_eq!(got.rotation, [0.0; 4]);
    }

    /// A root whose `Physics` flag is off takes the computed branch even when
    /// the worker reports an actor — and its rotation then comes from the
    /// actor, because the C# getter returns `actor.Orientation` for a root
    /// with one (`SceneObjectPart.cs` 997–1010) whatever the branch. The
    /// stored z90 rotation must not touch the answer: with a massless group
    /// the centre is exactly the negated group position under the identity
    /// conjugate.
    #[test]
    fn a_nonphysical_root_with_an_actor_reads_the_live_rotation() {
        let z90 = [0.0f32, 0.0, 0.70710677, 0.70710677];
        let (scene, root) = admit(vec![case_part([1.0, 2.0, 3.0], z90, 0)]);
        let mut states = HashMap::new();
        states.insert(
            root,
            ScenePrimState {
                body: true,
                welded: false,
                position: [1.0, 2.0, 3.0],
                rotation: [0.0, 0.0, 0.0, 1.0],
                velocity: [0.0; 3],
                angular: [0.0; 3],
                mass: 0.0,
                body_mass: 0.0,
                center_of_mass: [1.0, 2.0, 3.0],
            },
        );
        let got = scene.inertia_data(root, &states).expect("computed root");
        assert_eq!(bits(got.mass), bits(0.0));
        assert_eq!(
            got.center.map(bits),
            [-1.0f32, -2.0, -3.0].map(bits),
            "the live (identity) rotation, not the stored z90"
        );
    }

    /// The `RotationOffset` getter's one exception: a prim shape carrying a
    /// state (`Shape.PCode == 9 && Shape.State != 0`, the attachment-point
    /// check) keeps its stored rotation even with an actor, so the live
    /// orientation rule applies to every other root (`SceneObjectPart.cs`
    /// 997–1010). The recorded `z90-root` get answers for exactly this stored
    /// geometry without an actor, so the same group under a massless
    /// identity-rotation actor must still answer the recorded centre bits —
    /// the conjugate of the stored z90, not of the actor's identity. Clearing
    /// the state on the same shape lets the actor win, and the centre becomes
    /// the exactly negated group position, the mirror of the recorded
    /// identity get.
    #[test]
    fn a_prim_shape_with_a_state_keeps_the_stored_rotation_despite_the_actor() {
        let fixture = fixture();
        let case = fixture["gets"]
            .as_array()
            .unwrap()
            .iter()
            .find(|case| case["name"] == "z90-root")
            .expect("the recorded z90-root get");
        let position = le3(&case["root"]["position"]);
        let rotation = le4(&case["root"]["rotation"]);
        let recorded = le3(&case["result"]["center"]);

        let mut part = case_part(position, rotation, 0);
        part.shape.pcode = 9;
        part.shape.state = 1;
        let (scene, root) = admit(vec![part]);
        let mut states = HashMap::new();
        states.insert(
            root,
            ScenePrimState {
                body: true,
                welded: false,
                position,
                rotation: [0.0, 0.0, 0.0, 1.0],
                velocity: [0.0; 3],
                angular: [0.0; 3],
                mass: 0.0,
                body_mass: 0.0,
                center_of_mass: position,
            },
        );
        let got = scene.inertia_data(root, &states).expect("computed root");
        assert_eq!(bits(got.mass), bits(0.0));
        assert_eq!(
            got.center.map(bits),
            recorded.map(bits),
            "the stored z90 under the exception, the recorded bits"
        );

        // The mirror arm: the same shape with the state cleared takes the
        // actor's identity rotation.
        let mut part = case_part(position, rotation, 0);
        part.shape.pcode = 9;
        part.shape.state = 0;
        let (scene, root) = admit(vec![part]);
        let mut states = HashMap::new();
        states.insert(
            root,
            ScenePrimState {
                body: true,
                welded: false,
                position,
                rotation: [0.0, 0.0, 0.0, 1.0],
                velocity: [0.0; 3],
                angular: [0.0; 3],
                mass: 0.0,
                body_mass: 0.0,
                center_of_mass: position,
            },
        );
        let got = scene.inertia_data(root, &states).expect("computed root");
        assert_eq!(
            got.center.map(bits),
            [-position[0], -position[1], -position[2]].map(bits),
            "the actor's identity rotation once the state is cleared"
        );
    }

    /// `SetInertiaData` from any part of the group lands on the root; the
    /// group stays clean (`HasGroupChanged` false, as the probe recorded for
    /// every case), the physics-dirty set stays empty, and no viewer view
    /// carries the value — the wire has no inertia in it.
    #[test]
    fn a_set_stores_on_the_root_and_leaves_the_group_clean_and_the_wire_empty() {
        let mut root_part = case_part([128.0, 128.0, 25.0], [0.0, 0.0, 0.0, 1.0], 0);
        root_part.uuid = Uuid::from_u128(0x5730_0001);
        let mut child = crate::xml::blank_part();
        child.uuid = Uuid::from_u128(0x5730_0002);
        child.parent_id = 1;
        let (scene, root) = admit(vec![root_part, child]);
        let child_id = scene.groups[0].parts[1].local_id;
        let data = PhysicsInertia {
            mass: 500.0,
            center: [0.25, 0.5, 0.75],
            inertia: [2.0, 3.0, 4.0],
            rotation: [0.1, 0.2, 0.3, 0.9],
        };
        // The admitted wire block first: the set must leave it untouched.
        let before_update = scene.view(root).expect("root view").update;
        // A child's address still lands on the root, as the group-level C#
        // method does.
        assert_eq!(scene.set_inertia_data(child_id, &data), Some(root));
        assert_eq!(
            scene.changed_ticks_for_test(root),
            0,
            "the set does not dirty"
        );
        assert!(
            scene.take_physics_dirty().is_empty(),
            "nor mark physics dirty"
        );
        let view = scene.view(root).expect("root view").part;
        // The override sits on the root's part, as the pin's plain
        // `RootPart.PhysicsInertia` field does: parsed, and as the pin's
        // recorded `ToXml2` cell text for these very values (the fixture's
        // `row-values` input is these literals). The take, the backup and
        // the link all carry it from the part.
        assert_eq!(view.phys_inertia, Some(data.clone()));
        let fixture = fixture();
        let row = fixture["sets"]
            .as_array()
            .unwrap()
            .iter()
            .find(|set| set["name"] == "row-values")
            .expect("the fixture records the row-values set");
        assert_eq!(
            view.raw.phys_inertia.as_deref(),
            Some(row["store_cell"].as_str().unwrap()),
            "the cell text is the recorded ToXml2"
        );
        // The wire stays empty: the posed entry keeps the admitted update
        // block's exact allocation, and the wire carries no inertia in it.
        assert!(
            Arc::ptr_eq(&before_update, &scene.view(root).expect("root view").update),
            "the wire block is untouched"
        );
        // An unknown part is refused, and so is a clear's own return: the
        // cleared root is still answered with its local id.
        assert_eq!(scene.set_inertia_data(9999, &data), None);
        let cleared = PhysicsInertia {
            mass: -1.0,
            ..data.clone()
        };
        assert_eq!(scene.set_inertia_data(root, &cleared), Some(root));
        // The clear nulls the part's field: parsed and cell text both gone.
        let cleared_view = scene.view(root).expect("root view").part;
        assert!(cleared_view.phys_inertia.is_none(), "the cleared override");
        assert!(cleared_view.raw.phys_inertia.is_none());
    }

    /// The store/clear boundary is the pin's strict `TotalMass < 0`
    /// (`SceneObjectGroup.SetInertiaData`, `SceneObjectGroup.cs` 6583–6586):
    /// a zero mass stores, and only a negative mass nulls. The other set
    /// tests use 500.0 and −1.0, on which `<` and `<=` answer identically, so
    /// the boundary at exactly zero needs its own case. This test replays the
    /// probe's `zero-mass` and `negative-half` sets from the fixture at
    /// runtime: the stored value is read from each case's recorded `stored`
    /// (the zero value, and null) and the cell text from the recorded
    /// `store_cell` (the zero mass's full cell, and the empty string).
    #[test]
    fn a_zero_mass_set_stores_and_a_negative_half_set_clears() {
        let mut root_part = case_part([40.0, 40.0, 30.5], [0.0, 0.0, 0.0, 1.0], 0);
        root_part.uuid = Uuid::from_u128(0x5730_0009);
        let (scene, root) = admit(vec![root_part]);
        let fixture = fixture();
        let sets = fixture["sets"].as_array().unwrap();
        let zero = sets
            .iter()
            .find(|set| set["name"] == "zero-mass")
            .expect("the probe recorded a zero-mass set");
        let half = sets
            .iter()
            .find(|set| set["name"] == "negative-half")
            .expect("the probe recorded a negative-half set");
        let from_input = |case: &serde_json::Value| PhysicsInertia {
            mass: le(case["input"]["mass"].as_str().unwrap()),
            center: le3(&case["input"]["center"]),
            inertia: le3(&case["input"]["inertia"]),
            rotation: le4(&case["input"]["aux"]),
        };
        // A zero mass stores: the pin nulled only below zero, and the probe
        // recorded the value and the full cell for it.
        let zero_data = from_input(zero);
        assert_eq!(scene.set_inertia_data(root, &zero_data), Some(root));
        assert_eq!(
            scene.changed_ticks_for_test(root),
            0,
            "neither set dirties the group, as the recorded flag says"
        );
        let view = scene.view(root).expect("root view").part;
        let stored = &zero["stored"];
        assert_eq!(
            view.phys_inertia,
            Some(PhysicsInertia {
                mass: le(stored["mass"].as_str().unwrap()),
                center: le3(&stored["center"]),
                inertia: le3(&stored["inertia"]),
                rotation: le4(&stored["aux"]),
            }),
            "the zero-mass set stores the recorded value — the boundary is `< 0`, not `<= 0`"
        );
        assert_eq!(
            view.raw.phys_inertia.as_deref(),
            Some(zero["store_cell"].as_str().unwrap()),
            "the stored cell is the pin's recorded ToXml2 for the zero mass"
        );
        // A negative mass clears: the recorded `negative-half` (mass −0.5)
        // stored null and the empty cell.
        let half_data = from_input(half);
        assert!(
            half_data.mass < 0.0,
            "the fixture's negative-half input is the clearing mass"
        );
        assert_eq!(scene.set_inertia_data(root, &half_data), Some(root));
        let cleared = scene.view(root).expect("root view").part;
        assert!(
            cleared.phys_inertia.is_none(),
            "the negative-half set clears"
        );
        assert!(cleared.raw.phys_inertia.is_none());
        assert!(half["stored"].is_null(), "the fixture recorded the clear");
        assert_eq!(half["store_cell"].as_str().unwrap(), "");
        assert_eq!(scene.changed_ticks_for_test(root), 0);
    }

    /// The take and copy paths serialize the group the pin serializes:
    /// `SceneObjectSerializer.cs` 1766 writes `sop.PhysicsInertia?.ToXml2(writer)`
    /// for every part of the take, copy and OAR, and `SceneObjectPart.Copy`'s
    /// MemberwiseClone carries the field to duplicates. The override lives on
    /// the root's part, so a take whose next-owner mask narrows the root —
    /// the branch that replaces the snapshot's root with the view-built part,
    /// where the old root-keyed overlay was lost — carries it, and the
    /// narrowed live root the take commits carries it too.
    #[test]
    fn a_take_snapshot_keeps_the_stored_override() {
        let mut root_part = case_part([128.0, 128.0, 27.0], [0.0, 0.0, 0.0, 1.0], 0);
        root_part.uuid = Uuid::from_u128(0x5730_0004);
        // Mask 0 makes the take narrow the root: PERM_MOVE lands, the part
        // changes, and the replace branch runs.
        root_part.next_owner_mask = 0;
        let (scene, root) = admit(vec![root_part]);
        let fixture = fixture();
        let row = fixture["sets"]
            .as_array()
            .unwrap()
            .iter()
            .find(|set| set["name"] == "row-values")
            .expect("the fixture records the row-values set");
        let data = PhysicsInertia {
            mass: le(row["input"]["mass"].as_str().unwrap()),
            center: le3(&row["input"]["center"]),
            inertia: le3(&row["input"]["inertia"]),
            rotation: le4(&row["input"]["aux"]),
        };
        assert_eq!(scene.set_inertia_data(root, &data), Some(root));
        let prepared = scene.take_copy_prepare(root).expect("the take prepares");
        assert_eq!(prepared.group.parts.len(), 1);
        let part = &prepared.group.parts[0];
        assert_eq!(part.local_id, root);
        assert_eq!(
            part.phys_inertia,
            Some(data.clone()),
            "the take snapshot keeps the override"
        );
        assert_eq!(
            part.raw.phys_inertia.as_deref(),
            Some(row["store_cell"].as_str().unwrap()),
            "as the pin's recorded cell text"
        );
        let commit = prepared
            .commit
            .as_ref()
            .expect("the narrowed mask takes the replace branch");
        assert_eq!(commit.root, root);
        assert_eq!(
            commit.part.phys_inertia,
            Some(data),
            "the committed live root keeps it"
        );
    }

    /// The pin's `GetInertiaData` is a group method (`SceneObjectGroup.cs`
    /// 6547–6571): an address inside a runtime linkset resolves to the group
    /// and the computed branch walks every member. Q71's `ObjectLink` made
    /// that state reachable, and the third-pass self-review found the read
    /// helpers still answering the addressed member alone — the set path
    /// resolved the member to the group root in the same round while this
    /// one did not. The link is committed the way Q71's `link_runtime_tests`
    /// commits one: members built from the live views, as the frame's commit
    /// path builds them from a plan. Both members carry an actor mass, so
    /// the whole-group answer differs from any single-part read: the
    /// member-alone answer would be the 1.0 mass and the 8.0 metre offset
    /// centre, and the root-alone one the 3.0 mass and the 4.0 metre
    /// centre, against the group's 4.0 and 5.0.
    #[test]
    fn a_get_on_a_linkset_member_answers_the_whole_group() {
        let mut first = case_part([10.0, 20.0, 30.0], [0.0, 0.0, 0.0, 1.0], 0);
        first.uuid = Uuid::from_u128(0x5730_0007);
        let mut second = case_part([10.0, 20.0, 30.0], [0.0, 0.0, 0.0, 1.0], 0);
        second.uuid = Uuid::from_u128(0x5730_0008);
        let mut next = 10u32;
        let scene = StoredScene::admit(
            Arc::new(vec![
                ObjectGroup {
                    from_item_id: Uuid::nil(),
                    rez_parameter: None,
                    parts: vec![first],
                },
                ObjectGroup {
                    from_item_id: Uuid::nil(),
                    rez_parameter: None,
                    parts: vec![second],
                },
            ]),
            None,
            crate::PhysicsScaleLimits::default(),
            true,
            false,
            || {
                let id = next;
                next += 1;
                id
            },
        );
        let root_id = scene.groups[0].parts[0].local_id;
        let member_id = scene.groups[1].parts[0].local_id;
        let member = |id: u32| {
            let view = scene.view(id).expect("live view");
            LinkMember {
                part: (*view.part).clone(),
                update: Arc::clone(&view.update),
                flags: FULL_UPDATE,
            }
        };
        assert!(scene.commit_link(
            vec![member(root_id), member(member_id)],
            (Uuid::nil(), None)
        ));
        assert_eq!(
            scene.group_locals(member_id).as_deref(),
            Some([root_id, member_id].as_slice()),
            "the worker-read list is the link order, root first"
        );
        let mut states = HashMap::new();
        states.insert(
            root_id,
            ScenePrimState {
                body: true,
                welded: false,
                position: [10.0, 20.0, 30.0],
                rotation: [0.0, 0.0, 0.0, 1.0],
                velocity: [0.0; 3],
                angular: [0.0; 3],
                mass: 3.0,
                body_mass: 3.0,
                center_of_mass: [14.0, 20.0, 30.0],
            },
        );
        states.insert(
            member_id,
            ScenePrimState {
                body: true,
                welded: false,
                position: [10.0, 20.0, 30.0],
                rotation: [0.0, 0.0, 0.0, 1.0],
                velocity: [0.0; 3],
                angular: [0.0; 3],
                mass: 1.0,
                body_mass: 1.0,
                center_of_mass: [18.0, 20.0, 30.0],
            },
        );
        // The member address resolves the group: the whole-group weighted
        // answer, and the same answer the root address gives.
        let got = scene
            .inertia_data(member_id, &states)
            .expect("the member resolves its group");
        let at_root = scene.inertia_data(root_id, &states).expect("the root");
        assert_eq!(got, at_root, "one group, one answer");
        assert_eq!(
            bits(got.mass),
            bits(4.0),
            "the summed mass over both members"
        );
        assert_eq!(
            got.center.map(bits),
            [5.0f32, 0.0, 0.0].map(bits),
            "the weighted sum over both actor centres, minus the group position"
        );
        assert_eq!(got.inertia, [0.0; 3]);
        assert_eq!(got.rotation, [0.0; 4]);
    }

    /// A rezzed part has no stored copy: the edit lands on the part itself,
    /// parsed and as the exact `ToXml2` cell text the backup writer persists.
    #[test]
    fn a_rezzed_part_takes_the_edit_directly() {
        let mut part = case_part([128.0, 128.0, 26.0], [0.0, 0.0, 0.0, 1.0], 0);
        part.uuid = Uuid::from_u128(0x5730_0003);
        part.local_id = 0x5730_0003;
        let linkset = LinksetUpdateFlags::from_parts(&part, &[]);
        let update = StoredPrimUpdate::from_rez(&part, &linkset, part.local_id, false);
        let mut next = 20u32;
        let scene = StoredScene::admit(
            Arc::new(Vec::new()),
            None,
            crate::PhysicsScaleLimits::default(),
            true,
            false,
            || {
                let id = next;
                next += 1;
                id
            },
        );
        scene.insert_runtime(part, update, FULL_UPDATE, false);
        let data = PhysicsInertia {
            mass: 2.5,
            center: [1.0, 2.0, 3.0],
            inertia: [0.0; 3],
            rotation: [0.0; 4],
        };
        assert_eq!(
            scene.set_inertia_data(0x5730_0003, &data),
            Some(0x5730_0003)
        );
        let view = scene.view(0x5730_0003).expect("rezzed part").part;
        assert_eq!(view.phys_inertia, Some(data));
        // The recorded showcase cell, byte for byte.
        let fixture = fixture();
        let showcase = fixture["xml"]
            .as_array()
            .unwrap()
            .iter()
            .find(|entry| entry["name"] == "showcase")
            .unwrap();
        assert_eq!(
            view.raw.phys_inertia.as_deref(),
            showcase["text"].as_str(),
            "the cell text is the recorded ToXml2"
        );
    }

    /// `live_item` (Q450b), the frame's start re-read: a part rezzed in this
    /// session reads from the runtime set, with the live root carried beside
    /// it — the part itself for a root, worn or not, the layer's part for a
    /// child — and `None` as its root for a child whose root no layer holds. A
    /// part no layer holds, and an item the held part no longer carries, answer
    /// `None`, as the pin's `TryGetValue` finds nothing
    /// (`SceneObjectPartInventory.cs` 500-513).
    #[test]
    fn the_live_item_reads_the_rezzed_part_and_its_root() {
        let mut root = case_part([128.0, 128.0, 26.0], [0.0, 0.0, 0.0, 1.0], 0);
        root.uuid = Uuid::from_u128(0x5730_0101);
        root.local_id = 0x5730_0101;
        let mut item = crate::xml::blank_item(1);
        item.item_id = Uuid::from_u128(0x5730_0102);
        item.inv_type = crate::region_start::INV_TYPE_LSL;
        root.items.push(item);
        let linkset = LinksetUpdateFlags::from_parts(&root, &[]);
        let update = StoredPrimUpdate::from_rez(&root, &linkset, root.local_id, false);
        let mut next = 20u32;
        let scene = StoredScene::admit(
            Arc::new(Vec::new()),
            None,
            crate::PhysicsScaleLimits::default(),
            true,
            false,
            || {
                let id = next;
                next += 1;
                id
            },
        );
        scene.insert_runtime(root, update, FULL_UPDATE, false);

        // The root itself: the root is the part.
        let (part, live_root, found) = scene
            .live_item(Uuid::from_u128(0x5730_0101), Uuid::from_u128(0x5730_0102))
            .expect("the rezzed part and its item are live");
        assert_eq!(part.uuid, Uuid::from_u128(0x5730_0101));
        assert_eq!(found.item_id, Uuid::from_u128(0x5730_0102));
        assert_eq!(live_root.map(|root| root.uuid), Some(part.uuid));

        // A child part resolves its root through the live layers.
        let mut child = case_part([130.0, 128.0, 26.0], [0.0, 0.0, 0.0, 1.0], 0);
        child.uuid = Uuid::from_u128(0x5730_0103);
        child.local_id = 0x5730_0103;
        child.parent_id = 0x5730_0101;
        let mut child_item = crate::xml::blank_item(1);
        child_item.item_id = Uuid::from_u128(0x5730_0104);
        child_item.inv_type = crate::region_start::INV_TYPE_LSL;
        child.items.push(child_item);
        let child_linkset = LinksetUpdateFlags::from_parts(&child, &[]);
        let child_update =
            StoredPrimUpdate::from_rez(&child, &child_linkset, child.local_id, false);
        scene.insert_runtime(child, child_update, FULL_UPDATE, false);
        let (part, live_root, found) = scene
            .live_item(Uuid::from_u128(0x5730_0103), Uuid::from_u128(0x5730_0104))
            .expect("the rezzed child and its item are live");
        assert_eq!(part.uuid, Uuid::from_u128(0x5730_0103));
        assert_eq!(found.item_id, Uuid::from_u128(0x5730_0104));
        assert_eq!(
            live_root.map(|root| root.uuid),
            Some(Uuid::from_u128(0x5730_0101)),
            "the child's root comes from the live layer"
        );

        // A child whose root no layer holds: the part and the item still
        // answer, the root answers `None` — the gate then drives the session
        // with the nil host, as the pin's rootless group refuses.
        let mut rootless = case_part([132.0, 128.0, 26.0], [0.0, 0.0, 0.0, 1.0], 0);
        rootless.uuid = Uuid::from_u128(0x5730_0105);
        rootless.local_id = 0x5730_0105;
        rootless.parent_id = 0x5730_01FF;
        let mut rootless_item = crate::xml::blank_item(1);
        rootless_item.item_id = Uuid::from_u128(0x5730_0106);
        rootless.items.push(rootless_item);
        let rootless_linkset = LinksetUpdateFlags::from_parts(&rootless, &[]);
        let rootless_update =
            StoredPrimUpdate::from_rez(&rootless, &rootless_linkset, rootless.local_id, false);
        scene.insert_runtime(rootless, rootless_update, FULL_UPDATE, false);
        let (_, live_root, _) = scene
            .live_item(Uuid::from_u128(0x5730_0105), Uuid::from_u128(0x5730_0106))
            .expect("the rootless child answers its own part");
        assert_eq!(live_root, None, "no layer holds the root");

        // A part no layer holds, and an item the held part no longer carries.
        assert!(
            scene
                .live_item(Uuid::from_u128(0x5730_01FF), Uuid::from_u128(0x5730_0102))
                .is_none()
        );
        assert!(
            scene
                .live_item(Uuid::from_u128(0x5730_0101), Uuid::from_u128(0x5730_010F))
                .is_none()
        );

        // The same root worn. 1144 gives it the wearer's local id as its parent,
        // and no layer holds that id, so a reader that took `parent_id` for
        // rootness answered this part with no root: the start's gate facts then
        // drove the session with the nil host for a group the scene calls an
        // attachment (`SceneObjectPart.cs` 144–148, `IsRoot`).
        scene.set_attachment(0x5730_0101, 1);
        assert!(
            scene.attach_to_agent(0x5730_0101, [128.0, 128.0, 27.0], 0x5730_00FF),
            "the wear landed"
        );
        assert_eq!(
            scene.live_part(0x5730_0101).map(|part| part.parent_id),
            Some(0x5730_00FF),
            "the parent word the leg turns on is the wearer's"
        );
        let (part, live_root, found) = scene
            .live_item(Uuid::from_u128(0x5730_0101), Uuid::from_u128(0x5730_0102))
            .expect("the worn part and its item are still live");
        assert_eq!(part.uuid, Uuid::from_u128(0x5730_0101));
        assert_eq!(found.item_id, Uuid::from_u128(0x5730_0102));
        assert_eq!(
            live_root.map(|root| root.uuid),
            Some(part.uuid),
            "a worn root is still its own root"
        );
    }
}

#[cfg(test)]
mod gate_target_tests {
    use super::*;
    use crate::client_flags::TargetPart;
    use ferroan_types::PERM_ALL_EFFECTIVE;

    /// A stored group of one root, admitted with the shape the other stored-scene
    /// tests use.
    fn admit_stored(parts: Vec<ObjectPart>) -> (StoredScene, u32) {
        let mut next = 10u32;
        let scene = StoredScene::admit(
            Arc::new(vec![ObjectGroup {
                from_item_id: Uuid::nil(),
                rez_parameter: None,
                parts,
            }]),
            None,
            crate::PhysicsScaleLimits::default(),
            true,
            false,
            || {
                let id = next;
                next += 1;
                id
            },
        );
        let root = scene.groups[0].parts[0].local_id;
        (scene, root)
    }

    /// An empty-scene store, for the runtime arm.
    fn empty_scene() -> StoredScene {
        let mut next = 20u32;
        StoredScene::admit(
            Arc::new(Vec::new()),
            None,
            crate::PhysicsScaleLimits::default(),
            true,
            false,
            || {
                let id = next;
                next += 1;
                id
            },
        )
    }

    /// One inventory item whose three permission columns are zero. The fold ANDs
    /// them into the root's masks, so the answer differs from the root's own words
    /// and a target that never read the store's items would answer differently.
    fn narrowing_item() -> InventoryItem {
        let mut item = crate::xml::blank_item(0);
        item.item_id = Uuid::from_u128(0x856_0010);
        item.inv_type = 7;
        item.current_permissions = 0;
        item.group_permissions = 0;
        item.everyone_permissions = 0;
        item
    }

    /// One root with an owner, a group, full masks and a modern creation date,
    /// carrying [`narrowing_item`].
    fn gate_root() -> ObjectPart {
        let mut root = crate::xml::blank_part();
        root.uuid = Uuid::from_u128(0x856_0001);
        root.owner_id = Uuid::from_u128(0x856_0002);
        root.group_id = Uuid::from_u128(0x856_0003);
        root.owner_mask = PERM_ALL_EFFECTIVE;
        root.group_mask = PERM_ALL_EFFECTIVE;
        root.everyone_mask = PERM_ALL_EFFECTIVE;
        root.base_mask = PERM_ALL_EFFECTIVE;
        root.creation_date = 0;
        root.items.push(narrowing_item());
        root
    }

    /// The six words a mask fold answers. `LinksetPermissions` derives no
    /// `PartialEq`, and adding one to a type every gate holds is not this row's to
    /// make, so the comparison is spelled out here.
    fn mask_words(masks: &LinksetPermissions) -> (Uuid, bool, u32, u32, u32, u32) {
        (
            masks.root,
            masks.unlocked,
            masks.effective_owner,
            masks.group,
            masks.group_or_everyone,
            masks.everyone,
        )
    }

    /// Both of the review's paths, and the posed overlay reaches nothing.
    ///
    /// Q856's review named two places the contents door's gate copied the part it
    /// was reading: the runtime arm's `Arc::new(prim.part.clone())` and
    /// `Arc::new(root.part.clone())` for a linked root, and the stored arm's
    /// `with_edits` run over the snapshot twice when the addressed part **is** the
    /// root — once for the part and once for the root, the same snapshot both
    /// times. This walks both arms and recomputes the answer from the store's own
    /// part, so dropping the copies moves nothing: the four scalars are that part's
    /// words, the masks are the fold over its items, and the sale and text edits —
    /// the only fields `with_edits` overlays, and the review's own case for the
    /// stored root — reach neither.
    #[test]
    fn the_gate_target_answers_both_arms_and_the_overlay_reaches_nothing() {
        let stored = gate_root();
        let expected_part = TargetPart::from(&stored);
        // The stored arm folds the root as one of the group's members, as the
        // admitted entries read; ANDing an item twice is ANDing it once, so this is
        // the same answer the runtime arm gives over an empty member list.
        let expected_masks = mask_words(&LinksetPermissions::from_part_refs(&stored, [&stored]));
        let (scene, root_id) = admit_stored(vec![stored.clone()]);
        let (part, root, masks) = scene
            .with_linkset_gate_target(root_id, |part, root, masks| {
                (TargetPart::from(part), TargetPart::from(root), masks)
            })
            .expect("the stored root answers");
        assert_eq!(part, expected_part, "the stored arm's addressed part");
        assert_eq!(root, expected_part, "the addressed part is the root");
        assert_eq!(mask_words(&masks), expected_masks, "the stored arm's masks");

        // The review's case: a stored root with a sale edit, over which the old
        // stored arm ran `with_edits` twice.
        assert!(scene.set_sale(root_id, 1, 250), "the sale edit lands");
        assert!(
            scene.set_text(root_id, Some("renamed".to_owned()), None),
            "the text edit lands"
        );
        let (part, root, masks) = scene
            .with_linkset_gate_target(root_id, |part, root, masks| {
                (TargetPart::from(part), TargetPart::from(root), masks)
            })
            .expect("the stored root answers");
        assert_eq!(part, expected_part, "the sale edit reaches no gate word");
        assert_eq!(root, expected_part, "the sale edit reaches the root");
        assert_eq!(
            mask_words(&masks),
            expected_masks,
            "the overlay reaches no mask either"
        );

        // The runtime arm: the path that answered `Arc::new(prim.part.clone())`.
        let mut live = gate_root();
        live.uuid = Uuid::from_u128(0x856_0004);
        live.local_id = 0x856_0004;
        let live_part = TargetPart::from(&live);
        let live_masks = mask_words(&LinksetPermissions::from_part_refs(&live, []));
        let linkset = LinksetUpdateFlags::from_parts(&live, &[]);
        let update = StoredPrimUpdate::from_rez(&live, &linkset, live.local_id, false);
        let scene = empty_scene();
        scene.insert_runtime(live.clone(), update, FULL_UPDATE, false);
        let (part, root, masks) = scene
            .with_linkset_gate_target(live.local_id, |part, root, masks| {
                (TargetPart::from(part), TargetPart::from(root), masks)
            })
            .expect("the runtime root answers");
        assert_eq!(part, live_part, "the runtime arm's addressed part");
        assert_eq!(root, live_part, "the runtime root is its own root");
        assert_eq!(mask_words(&masks), live_masks, "the runtime arm's masks");
        // A runtime edit lands on the live part and not on an overlay, so the four
        // scalars and the masks are the live part's and not a copy of them.
        assert!(scene.set_sale(live.local_id, 1, 250));
        let (part, _, masks) = scene
            .with_linkset_gate_target(live.local_id, |part, root, masks| {
                (TargetPart::from(part), TargetPart::from(root), masks)
            })
            .expect("the runtime root answers");
        assert_eq!(part, live_part, "the runtime sale edit reaches nothing");
        assert_eq!(mask_words(&masks), live_masks, "the runtime masks hold");
    }

    /// A part whose one inventory item carries a long name, so that a copy of it
    /// is a copy of text and not of four scalars. The name stays inside the bound
    /// an admitted item's name is held to; the point is its size beside the rest
    /// of the part, which is what made the review's measurement three buffers.
    fn inventory_heavy_root() -> ObjectPart {
        let mut root = gate_root();
        let name = "q856".repeat(4096);
        root.items[0].name = name.clone();
        root.items[0].description = name;
        root
    }

    /// The check the review of 28 December 2026 asked for twice: a case that fails
    /// when the contents door's permission lookup answers from a copy of the part
    /// instead of from the store's own.
    ///
    /// A copy leaves no trace in anything the lookup **returns** — the four scalars
    /// and the masks are the same words either way, which is why [`TargetPart`]'s
    /// size bound and both storage cases above survived the review's own mutation
    /// of the gate — so the witness has to be the part's **address**, and an
    /// address reaches the code that reads the words only if that code is handed
    /// the part. This reads it out of both readers, on both arms:
    ///
    /// * the admitted arm's [`PartAt`] must be the store's own [`Arc`] over the
    ///   snapshot, so [`Arc::ptr_eq`] against that `Arc` holds and a deep copy
    ///   reddens it. [`StoredScene::linkset_target`], the owned reader the media
    ///   write uses, is held to the same `Arc` for both of its slots: one buffer
    ///   for the part and the root when the addressed part **is** the root, which
    ///   is the three-live-buffers measurement the review made and the state
    ///   [`StoredScene::with_edits`]'s early return had left in place before this
    ///   block.
    /// * the runtime arm's [`PartAt`] must be the live part `runtime.parts` owns,
    ///   at its own address, so a walk that copied it reddens that — and
    ///   [`StoredScene::linkset_target`] must answer that part with **one**
    ///   allocation and not two.
    /// * the gate itself, [`StoredScene::with_linkset_gate_target`], must hand
    ///   `build` those same two addresses. This is the bullet the review's
    ///   acceptance check asked for and the one the case did not have: its
    ///   mutation cloned both complete parts inside the gate's own projection,
    ///   where the gate answered the four words and the masks and owned nothing at
    ///   all, and the addresses a copy answers are a fresh allocation's — which
    ///   cannot be the store's while the store still holds the part.
    ///
    /// **What it still cannot witness, named here rather than left to be
    /// discovered.** [`PartAt::owned`] on the runtime arm still copies:
    /// `RuntimePrim` holds its part as a value and there is no `Arc` to share,
    /// which is why [`StoredScene::view`], [`StoredScene::parts_of`] and
    /// [`StoredScene::group_parts`] copy the same part for the same reason. Making
    /// that arm share means making the field an `Arc`, and every in-place write to
    /// a live part would then have to go through `Arc::make_mut` while every
    /// `prim.part.clone()` read would silently start sharing — a change of its own
    /// row's. And the address witness reaches the walk and the gate, not the copy
    /// [`PartAt::owned`] makes inside an *owned* answer: that copy is the answer's
    /// own, and nothing reading an address can tell it from a share. What this case
    /// holds is therefore the addresses the walk and the gate name and the `Arc`s
    /// the owned reader answers; `docs/found/Q856.md` records both limits beside
    /// it.
    #[test]
    fn the_gate_target_shares_the_snapshot_a_viewer_opened() {
        // ---- the admitted arm -------------------------------------------------
        let stored = inventory_heavy_root();
        let (scene, root_id) = admit_stored(vec![stored.clone()]);
        let index = *scene
            .by_local_id
            .get(&root_id)
            .expect("the admitted root has an entry");
        let snapshot = Arc::clone(&scene.parts[index].snapshot);
        assert_eq!(
            snapshot.items[0].name.len(),
            4 * 4096,
            "the part this case measures carries inventory text"
        );

        // The walk names the store's own `Arc`, on the part and on the root.
        let (walked_part, walked_root) = scene
            .with_linkset_parts(root_id, |part, root, _| {
                (
                    Arc::ptr_eq(&part.owned(), &snapshot),
                    Arc::ptr_eq(&root.owned(), &snapshot),
                )
            })
            .expect("the stored root answers");
        assert!(
            walked_part,
            "the admitted arm's addressed part is the store's snapshot, not a copy"
        );
        assert!(
            walked_root,
            "the admitted arm's root is the store's snapshot, not a copy"
        );

        // The owned reader answers that same `Arc` in both slots, so a viewer's
        // media write on a stored root allocates no part at all.
        let (owned_part, owned_root, owned_masks) = scene
            .linkset_target(root_id)
            .expect("the stored root answers");
        assert!(
            Arc::ptr_eq(&owned_part, &snapshot),
            "linkset_target's addressed part is the store's snapshot"
        );
        assert!(
            Arc::ptr_eq(&owned_root, &snapshot),
            "linkset_target's root is the store's snapshot, and the same one: \
             the addressed part is the root, so one buffer answers for both"
        );
        assert!(
            Arc::ptr_eq(&owned_part, &owned_root),
            "the two slots name one allocation"
        );
        assert_eq!(
            mask_words(&owned_masks),
            mask_words(&LinksetPermissions::from_part_refs(&stored, [&stored])),
            "the masks are the fold over the store's own items"
        );

        // The gate reads those same four words off that same part, and the part it
        // reads them off is the store's own. The address is the witness a value
        // cannot be, since a copy answers the same words; it is read off the `Arc`
        // this case cloned at the top, which names the allocation the store holds.
        let snapshot_address = &*snapshot as *const ObjectPart as usize;
        let (gate_part, gate_root, gate_masks, gate_address, gate_root_address) = scene
            .with_linkset_gate_target(root_id, |part, root, masks| {
                (
                    TargetPart::from(part),
                    TargetPart::from(root),
                    masks,
                    part as *const ObjectPart as usize,
                    root as *const ObjectPart as usize,
                )
            })
            .expect("the stored root answers");
        assert_eq!(gate_part, TargetPart::from(&*snapshot));
        assert_eq!(gate_root, TargetPart::from(&*snapshot));
        assert_eq!(
            mask_words(&gate_masks),
            mask_words(&owned_masks),
            "the gate and the owned reader fold the same items"
        );
        assert_eq!(
            gate_address, snapshot_address,
            "the gate reads the store's snapshot and not a copy of it, and a copy \
             would answer the same four words at a fresh address"
        );
        assert_eq!(
            gate_root_address, snapshot_address,
            "the addressed part is the root, so both slots name one allocation"
        );

        // ---- the runtime arm --------------------------------------------------
        let mut live = inventory_heavy_root();
        live.uuid = Uuid::from_u128(0x856_0020);
        live.local_id = 0x856_0020;
        let live_part = TargetPart::from(&live);
        let linkset = LinksetUpdateFlags::from_parts(&live, &[]);
        let update = StoredPrimUpdate::from_rez(&live, &linkset, live.local_id, false);
        let scene = empty_scene();
        scene.insert_runtime(live.clone(), update, FULL_UPDATE, false);

        // The address of the live part `runtime.parts` owns, read under the guard
        // and kept past it so the guard is dropped before the walk takes the part
        // again. It is held as a `usize` and not as the raw pointer it comes from:
        // comparing two raw pointers with `==` is the one thing clippy::ptr_eq
        // refuses here, its own suggestion `std::ptr::eq` taking references rather
        // than pointers, and turning a pointer back into a reference needs the
        // unsafe this workspace forbids. An address is an address either way, and
        // two live parts are at two addresses.
        let live_address = {
            let runtime = scene.runtime();
            runtime
                .parts
                .get(&live.local_id)
                .map(|prim| &prim.part as *const ObjectPart as usize)
                .expect("the runtime prim is there")
        };
        let (walked_live, walked_live_root) = scene
            .with_linkset_parts(live.local_id, |part, root, _| {
                (
                    part.part() as *const ObjectPart as usize == live_address,
                    root.part() as *const ObjectPart as usize == live_address,
                )
            })
            .expect("the runtime root answers");
        assert!(
            walked_live,
            "the runtime arm's addressed part is the live part, not a copy"
        );
        assert!(
            walked_live_root,
            "the runtime arm's root is the same live part"
        );

        // The owned reader answers that part with one allocation and not two: a
        // solo prim names the same part in both slots.
        let (owned_live, owned_live_root, owned_live_masks) = scene
            .linkset_target(live.local_id)
            .expect("the runtime root answers");
        assert!(
            Arc::ptr_eq(&owned_live, &owned_live_root),
            "the runtime arm's two slots name one allocation, not two"
        );
        assert_eq!(TargetPart::from(&*owned_live), live_part);
        assert_eq!(
            mask_words(&owned_live_masks),
            mask_words(&LinksetPermissions::from_part_refs(&live, [])),
            "the runtime masks are the fold over the live part's items"
        );
        // The gate hands `build` that same live part at that same address. The
        // review's mutation cloned it here and every value the gate answers stayed
        // identical, so the address is the whole of this witness.
        let (gate_live, _, gate_live_masks, gate_live_address, gate_live_root_address) = scene
            .with_linkset_gate_target(live.local_id, |part, root, masks| {
                (
                    TargetPart::from(part),
                    TargetPart::from(root),
                    masks,
                    part as *const ObjectPart as usize,
                    root as *const ObjectPart as usize,
                )
            })
            .expect("the runtime root answers");
        assert_eq!(gate_live, live_part, "the gate reads the live part");
        assert_eq!(
            mask_words(&gate_live_masks),
            mask_words(&owned_live_masks),
            "the gate and the owned reader fold the same items"
        );
        assert_eq!(
            gate_live_address, live_address,
            "the gate reads the live part `runtime.parts` owns and not a copy of \
             it, which answers the same four words at a fresh address"
        );
        assert_eq!(
            gate_live_root_address, live_address,
            "a solo prim is its own root, so both slots name one part"
        );
    }
}

#[cfg(test)]
mod link_runtime_tests {
    use super::*;

    /// A two-part group and a solo, admitted with sequential local ids from
    /// 10: the group owns 10 and 11, the solo owns 12.
    fn scene_with_linkset_and_solo() -> (StoredScene, u32, u32, u32) {
        let mut root = crate::xml::blank_part();
        root.uuid = Uuid::from_u128(1);
        let mut child = crate::xml::blank_part();
        child.uuid = Uuid::from_u128(2);
        let mut solo = crate::xml::blank_part();
        solo.uuid = Uuid::from_u128(3);
        let mut next = 10u32;
        let scene = StoredScene::admit(
            Arc::new(vec![
                ObjectGroup {
                    from_item_id: Uuid::nil(),
                    rez_parameter: None,
                    parts: vec![root, child],
                },
                ObjectGroup {
                    from_item_id: Uuid::from_u128(0xF1),
                    rez_parameter: Some("rez param".to_owned()),
                    parts: vec![solo],
                },
            ]),
            None,
            PhysicsScaleLimits::default(),
            true,
            false,
            || {
                let id = next;
                next += 1;
                id
            },
        );
        let root_id = scene.groups[0].parts[0].local_id;
        let child_id = scene.groups[0].parts[1].local_id;
        let solo_id = scene.groups[1].parts[0].local_id;
        (scene, root_id, child_id, solo_id)
    }

    /// A commit member from the live view: the part with its block and word,
    /// as the frame's commit path builds it from a plan.
    fn member(scene: &StoredScene, local_id: u32) -> LinkMember {
        let view = scene.view(local_id).expect("live view");
        LinkMember {
            part: (*view.part).clone(),
            update: Arc::clone(&view.update),
            flags: FULL_UPDATE,
        }
    }

    /// A commit member carrying live edits to the admitted part: what a frame
    /// commit holds once an update has landed on the part (Q71).
    fn live_member(
        scene: &StoredScene,
        local_id: u32,
        edit: impl FnOnce(&mut ObjectPart),
    ) -> LinkMember {
        let mut live = member(scene, local_id);
        edit(&mut live.part);
        live
    }

    /// The cap-scale figure Q506's review pass asked for: `link_parts`
    /// resolving a stored-only linkset at the `region.linkset-prims` cap —
    /// the steady state every persisted group is in, the runtime starting
    /// empty at region startup and only the rez and link commits filling it.
    /// Both `llLinkParticleSystem(LINK_SET, …)` and `llGetLinkSitFlags(LINK_SET)`
    /// delegate their selection to this one call; the positive row exercises
    /// the position check `GetLinkNumPart` tries first. Run it under the
    /// release profile, where the figure is honest:
    ///
    /// ```sh
    /// cargo test -p ferroan-scene --release the_cap_scale -- --ignored --nocapture
    /// ```
    ///
    /// It prints the elapsed times and asserts only the answers.
    #[test]
    #[ignore]
    fn the_cap_scale_stored_link_set_lookup_times() {
        const CAP: usize = 10_000;
        let parts: Vec<ObjectPart> = (0..CAP)
            .map(|index| {
                let mut part = crate::xml::blank_part();
                part.link_num = index as i32 + 1;
                part
            })
            .collect();
        let mut next = 10u32;
        let scene = StoredScene::admit(
            Arc::new(vec![ObjectGroup {
                from_item_id: Uuid::nil(),
                rez_parameter: None,
                parts,
            }]),
            None,
            PhysicsScaleLimits::default(),
            true,
            false,
            || {
                let id = next;
                next += 1;
                id
            },
        );
        let root = scene.groups[0].parts[0].local_id;
        let start = std::time::Instant::now();
        let selected = scene.link_parts(root, StoredScene::LINK_SET);
        let link_set = start.elapsed();
        assert_eq!(selected.len(), CAP, "the link set is every prim");
        assert_eq!(selected[0], root, "the link order runs root first");
        let start = std::time::Instant::now();
        let one = scene.link_parts(root, 5_000);
        let positive = start.elapsed();
        assert_eq!(one.len(), 1, "the positive number selects one prim");
        println!("link_parts(LINK_SET) over {CAP} stored-only prims: {link_set:?}");
        println!("link_parts(5000)    over {CAP} stored-only prims: {positive:?}");
    }

    #[test]
    fn a_committed_linkset_shadows_its_admitted_groups() {
        let (scene, root_id, child_id, _) = scene_with_linkset_and_solo();
        assert_eq!(scene.live_prim_count(), 3);
        let meta = (Uuid::from_u128(0xB0), Some("rez param".to_owned()));
        let members = vec![member(&scene, root_id), member(&scene, child_id)];
        assert!(scene.commit_link(members, (meta.0, meta.1.clone())));

        // Every reader resolves through the runtime layer.
        let facts = scene.describe(child_id).expect("child facts");
        assert_eq!(facts.root_local_id, root_id);
        assert!(!facts.is_root);
        assert!(scene.describe(root_id).expect("root facts").is_root);
        assert_eq!(
            scene.group_local_ids(child_id).expect("child ids"),
            vec![root_id, child_id]
        );
        let live = scene.live_linkset(root_id).expect("live linkset");
        assert_eq!(live.root.local_id, root_id);
        assert_eq!(live.children.len(), 1);
        assert_eq!(live.children[0].local_id, child_id);

        // The snapshot merges the runtime order with the commit metadata, and
        // the metadata reads back for the root.
        let snapshot = scene.snapshot_group(root_id).expect("snapshot");
        assert_eq!(snapshot.parts.len(), 2);
        assert_eq!(snapshot.parts[0].local_id, root_id);
        assert_eq!(snapshot.parts[1].local_id, child_id);
        assert_eq!(snapshot.from_item_id, meta.0);
        assert_eq!(snapshot.rez_parameter.as_deref(), meta.1.as_deref());
        assert_eq!(scene.group_meta(root_id), meta);

        // The counts read the runtime set once: the shadowed admitted entries
        // do not double.
        assert_eq!(scene.live_prim_count(), 3);

        // A runtime linkset is not culled, as a rezzed group is not; the
        // untouched admitted group still culls.
        assert!(scene.cull_group_at(0).is_none());
        assert!(scene.cull_group_at(1).is_some());
    }

    #[test]
    fn a_committed_solo_leaves_its_linkset() {
        let (scene, root_id, child_id, _) = scene_with_linkset_and_solo();
        let members = vec![member(&scene, root_id), member(&scene, child_id)];
        assert!(scene.commit_link(members, (Uuid::nil(), None)));

        // Then take the child out: the delink commit makes it a solo carrying
        // the nil metadata a fresh C# group starts with.
        assert!(scene.commit_solo(member(&scene, child_id), (Uuid::nil(), None)));
        let facts = scene.describe(child_id).expect("child facts");
        assert!(facts.is_root);
        assert_eq!(facts.root_local_id, child_id);
        assert_eq!(
            scene.group_local_ids(child_id).expect("ids"),
            vec![child_id]
        );
        assert_eq!(scene.group_meta(child_id), (Uuid::nil(), None));

        // The old linkset keeps only its root, and the counts stay at three.
        let live = scene.live_linkset(root_id).expect("root live");
        assert!(live.children.is_empty());
        assert_eq!(scene.live_prim_count(), 3);
    }

    /// A link commit stamps the member that arrives with the bit and no deadline
    /// of its own, leaves the deadline of the member that arrives holding one
    /// alone, and a delink hands on what the member carries (Q849).
    /// `SceneObjectGroup.UpdatePartFlags` fans `UpdatePrimFlags` out to every
    /// part of the pin's group (`SceneObjectGroup.cs` 5443-5455) and each part's
    /// `AddFlag` stamps its own `m_expires` while the bit was clear
    /// (`SceneObjectPart.cs` 2158-2170), so a member entering a runtime linkset
    /// with the bit on is stamped by the commit writing its row — and only then,
    /// because the guard is on the bit being clear. And `DelinkFromGroup` reuses
    /// the part object, copying `Rezzed` onto it and nothing else of the kind
    /// (4632), so the deadline a member holds crosses the split untouched instead
    /// of buying a fresh minute on the way out — which is why both commits write
    /// an `entry` and not an `insert`.
    #[test]
    fn a_link_stamps_its_member_and_a_delink_carries_its_deadline_on() {
        let (scene, root_id, child_id, solo_id) = scene_with_linkset_and_solo();
        // The child arrives holding a deadline of its own, the way a part that
        // was temporary before it was linked does; the solo arrives with the bit
        // and no deadline, which is the case the stamp is for.
        let arrived = crate::viewer_cache::utc_ticks() - 2 * crate::persist::TICKS_PER_MINUTE;
        scene.set_temp_expiry_for_test(child_id, arrived);
        let before = crate::viewer_cache::utc_ticks();
        assert!(scene.commit_link(
            vec![
                live_member(&scene, root_id, |_| {}),
                live_member(&scene, child_id, |part| {
                    part.flags |= super::TEMPORARY_ON_REZ;
                }),
                live_member(&scene, solo_id, |part| {
                    part.flags |= super::TEMPORARY_ON_REZ;
                }),
            ],
            (Uuid::nil(), None)
        ));
        let after = crate::viewer_cache::utc_ticks();
        assert_eq!(
            scene.temp_expiry_ticks(child_id),
            Some(arrived),
            "the member that arrived holding a deadline keeps it, as AddFlag's clear-bit guard leaves the pin's m_expires"
        );
        let expires = scene
            .temp_expiry_ticks(solo_id)
            .expect("the commit stamped the member");
        assert!(
            expires >= before + crate::persist::TICKS_PER_MINUTE
                && expires <= after + crate::persist::TICKS_PER_MINUTE,
            "the member with the bit and no entry holds a minute from the commit's clock: {expires}"
        );
        assert_eq!(
            scene.temp_expiry_ticks(root_id),
            None,
            "the root carries no bit and takes no entry"
        );

        // The member is taken back out of the linkset. The bit travels with the
        // part, so the solo commit's own branch runs and what it keeps is the
        // figure the member arrived with, `arrived` being the past the way a
        // minute running out would be.
        assert!(scene.commit_solo(member(&scene, child_id), (Uuid::nil(), None)));
        assert_ne!(
            scene.view(child_id).expect("live view").part.flags & super::TEMPORARY_ON_REZ,
            0,
            "the member still carries the bit, so the delink's branch is the one under test"
        );
        assert_eq!(
            scene.temp_expiry_ticks(child_id),
            Some(arrived),
            "the delink hands the deadline on and does not buy a fresh minute"
        );
    }

    /// The solo commit is the other door a temporary part arrives through, and
    /// the one the sweep's candidate list depends on most: a crossing attachment
    /// sets the bit on a group of one (`frame/scene_attachments.rs`) and
    /// `commit_new_group` routes a single member here, so the part arrives with
    /// the bit and no deadline of its own and takes its minute from this commit's
    /// clock (Q849). The same door on a part that arrives holding a deadline keeps
    /// it, which is what a delink does: `DelinkFromGroup` reuses the part object
    /// and copies `Rezzed` onto it at `SceneObjectGroup.cs` 4632 and nothing else
    /// of the kind.
    #[test]
    fn a_solo_commit_stamps_the_bit_and_carries_the_deadline_a_part_arrives_holding() {
        let (scene, _root_id, child_id, solo_id) = scene_with_linkset_and_solo();
        let before = crate::viewer_cache::utc_ticks();
        assert!(scene.commit_solo(
            live_member(&scene, solo_id, |part| {
                part.flags |= super::TEMPORARY_ON_REZ;
            }),
            (Uuid::nil(), None)
        ));
        let after = crate::viewer_cache::utc_ticks();
        let expires = scene
            .temp_expiry_ticks(solo_id)
            .expect("the commit stamped the part");
        assert!(
            expires >= before + crate::persist::TICKS_PER_MINUTE
                && expires <= after + crate::persist::TICKS_PER_MINUTE,
            "the part holds a minute from the commit's clock: {expires}"
        );

        // The same door on a part that arrives holding a deadline, moved into the
        // past the way a minute running out would be, and on a scene whose other
        // part already holds a minute of its own: neither is bought again.
        let arrived = crate::viewer_cache::utc_ticks() - 2 * crate::persist::TICKS_PER_MINUTE;
        scene.set_temp_expiry_for_test(child_id, arrived);
        assert!(scene.commit_solo(
            live_member(&scene, child_id, |part| {
                part.flags |= super::TEMPORARY_ON_REZ;
            }),
            (Uuid::nil(), None)
        ));
        assert_eq!(
            scene.temp_expiry_ticks(child_id),
            Some(arrived),
            "the part keeps the deadline it arrived with"
        );
        assert_eq!(
            scene.temp_expiry_ticks(solo_id),
            Some(expires),
            "the second commit touches no other part's deadline"
        );
    }

    /// The backup's snapshot belongs to a group's own root: a committed
    /// runtime linkset member has none, as an admitted member has none, so a
    /// member id can never write its part out as a standalone prim (Q71).
    #[test]
    fn a_runtime_linkset_member_has_no_snapshot_of_its_own() {
        let (scene, root_id, child_id, solo_id) = scene_with_linkset_and_solo();
        assert!(scene.commit_link(
            vec![member(&scene, root_id), member(&scene, child_id)],
            (Uuid::nil(), None)
        ));

        let snapshot = scene.snapshot_group(root_id).expect("the root's snapshot");
        assert_eq!(snapshot.parts.len(), 2);
        // The member addresses the root's group, never a solo of its own.
        assert!(scene.snapshot_group(child_id).is_none());
        // The untouched solo still snapshots, as its admitted branch reads.
        let solo = scene.snapshot_group(solo_id).expect("the solo's snapshot");
        assert_eq!(solo.parts.len(), 1);
    }

    /// A rezzed part admitted nowhere: the runtime layer's own prim, carrying
    /// the uuid and local id a rez gives it, as [`Self::insert_runtime`] leaves
    /// it while no store row exists for it.
    fn rezzed_part(uuid: u128, local_id: u32) -> ObjectPart {
        let mut part = crate::xml::blank_part();
        part.uuid = Uuid::from_u128(uuid);
        part.local_id = local_id;
        part.group_position = [128.0, 128.0, 25.0];
        part.shape.pcode = 9;
        part.shape.scale = [0.5, 0.5, 0.5];
        part
    }

    /// The link commit member a rez and a link leave behind for a rezzed part:
    /// the part with the update its own rez wrote.
    fn rezzed_member(part: &ObjectPart) -> LinkMember {
        let linkset = LinksetUpdateFlags::from_parts(part, &[]);
        LinkMember {
            update: Arc::new(StoredPrimUpdate::from_rez(
                part,
                &linkset,
                part.local_id,
                false,
            )),
            part: part.clone(),
            flags: FULL_UPDATE,
        }
    }

    /// A rezzed part lives only in the runtime layer, so [`Self::root_of_uuid`]
    /// answers it there: a link child gives its group's root, as the stored map
    /// gives it through [`Self::describe`], a solo gives its own id, and a child
    /// delinked out of the set gives its own id again (Q707).
    ///
    /// This is the helper's own witness for the runtime branch, the level the
    /// fix was made at, and the branch six production readers share: the
    /// autoreturn sitter set, the three removal stand-up walks, the properties
    /// family's root and the pay-price lookup. Two of those readers are carried
    /// end to end at the frame — the sitter set by
    /// `a_sitter_on_a_session_linkset_child_keeps_the_group` and the stand-up by
    /// `a_removal_under_a_session_linkset_child_stands_its_sitter_up`.
    #[test]
    fn a_runtime_link_child_answers_its_group_root() {
        let mut next = 20u32;
        let scene = StoredScene::admit(
            Arc::new(Vec::new()),
            None,
            PhysicsScaleLimits::default(),
            true,
            false,
            || {
                let id = next;
                next += 1;
                id
            },
        );
        let (root, child, solo) = (
            rezzed_part(0x7070_0001, 20),
            rezzed_part(0x7070_0002, 21),
            rezzed_part(0x7070_0003, 22),
        );
        assert!(scene.commit_link(
            vec![rezzed_member(&root), rezzed_member(&child)],
            (Uuid::nil(), None)
        ));
        scene.insert_runtime(
            solo.clone(),
            StoredPrimUpdate::from_rez(
                &solo,
                &LinksetUpdateFlags::from_parts(&solo, &[]),
                solo.local_id,
                false,
            ),
            FULL_UPDATE,
            false,
        );

        // The premise of the runtime branch: not one of the three uuids is in
        // the store's map, whose only insert is the load.
        for part in [&root, &child, &solo] {
            assert!(
                !scene.by_uuid.contains_key(&part.uuid),
                "the rezzed part {} is runtime-only",
                part.local_id
            );
        }

        assert_eq!(scene.root_of_uuid(root.uuid), Some(20));
        assert_eq!(
            scene.root_of_uuid(child.uuid),
            Some(20),
            "a rezzed link child answers its group's root"
        );
        assert_eq!(
            scene.describe(21).map(|facts| facts.root_local_id),
            Some(20),
            "and the runtime layer's own describe walks link_of the same way"
        );
        assert_eq!(
            scene.root_of_uuid(solo.uuid),
            Some(22),
            "a runtime solo with no link_of entry answers its own id"
        );
        assert_eq!(scene.root_of_uuid(Uuid::from_u128(9)), None);

        // The delink takes the child out of the set, and it answers its own id
        // again — the reading [`Self::return_candidates`] takes for a runtime
        // part with no `link_of` entry.
        assert!(scene.commit_solo(rezzed_member(&child), (Uuid::nil(), None)));
        assert_eq!(scene.root_of_uuid(child.uuid), Some(21));
        assert_eq!(scene.root_of_uuid(root.uuid), Some(20));
        assert_eq!(scene.group_local_ids(20), Some(vec![20]));
    }

    #[test]
    fn a_link_commit_splits_a_linkset_it_no_longer_holds() {
        let (scene, root_id, child_id, solo_id) = scene_with_linkset_and_solo();
        let members = vec![
            member(&scene, root_id),
            member(&scene, child_id),
            member(&scene, solo_id),
        ];
        assert!(scene.commit_link(members, (Uuid::nil(), None)));
        assert_eq!(scene.live_prim_count(), 3);

        // The delink re-link commits the remainder whose old root is not in
        // the list: the commit dissolves the old structure and the root stays
        // behind as a solo (Q71).
        assert!(scene.commit_link(
            vec![member(&scene, child_id), member(&scene, solo_id)],
            (Uuid::nil(), None)
        ));
        let live = scene.live_linkset(child_id).expect("remainder live");
        assert_eq!(live.root.local_id, child_id);
        assert_eq!(live.children.len(), 1);
        assert_eq!(live.children[0].local_id, solo_id);
        let facts = scene.describe(root_id).expect("left-behind root");
        assert!(facts.is_root);
        assert_eq!(scene.live_prim_count(), 3);

        // The affected-group commit then takes the left-behind root as a solo
        // carrying the group's metadata.
        let meta = (Uuid::from_u128(0xC0), None);
        assert!(scene.commit_solo(member(&scene, root_id), (meta.0, meta.1.clone())));
        assert_eq!(scene.group_meta(root_id), meta);
        assert_eq!(scene.live_prim_count(), 3);
    }

    /// The look-at arm is transient runtime state keyed by the root's local
    /// id, and local ids come from one region-wide allocator, so an arm must
    /// not outlive the root that holds it: the next root the allocator hands
    /// that id would inherit the previous one's active flag, target, strength
    /// and damping, and the map would grow by one entry per armed-then-removed
    /// root with no bound of its own. Every path that drops a root's runtime
    /// state retires the entry beside `anims` and `sound_radius`, and this
    /// drives three of them — the removal, the solo commit and the linkset
    /// commit — reading the arm back through the reader the replay uses.
    #[test]
    fn a_leaving_root_retires_its_look_at_arm() {
        // The removal: an armed root leaves and answers the defaults.
        let (scene, root_id, child_id, _solo_id) = scene_with_linkset_and_solo();
        scene.arm_look_at(root_id, [1.0, 0.0, 0.0, 0.0], 1.5, 0.25);
        assert!(scene.look_at_arm(root_id).active, "the arm did not take");
        assert!(scene.remove_group(root_id));
        let arm = scene.look_at_arm(root_id);
        assert!(!arm.active, "the removed root's arm is still active");
        // The four fields the pin's own initializers carry: the identity
        // target, zero strength and damping, the inactive flag.
        assert_eq!(
            arm,
            LookAtArm::default(),
            "the removed root left its arm fields behind"
        );
        // A child never carries one: only the root is armed (3339-3343).
        assert!(!scene.look_at_arm(child_id).active);

        // The solo commit retires it beside the other runtime state.
        let (scene, root_id, _child_id, _solo_id) = scene_with_linkset_and_solo();
        scene.arm_look_at(root_id, [0.0, 1.0, 0.0, 0.0], 2.0, 0.5);
        assert!(
            scene.commit_solo(member(&scene, root_id), (Uuid::nil(), None)),
            "the solo commit refused"
        );
        assert!(
            !scene.look_at_arm(root_id).active,
            "the solo commit left the arm behind"
        );

        // The linkset commit does too, for every member id it re-admits.
        let (scene, root_id, child_id, _solo_id) = scene_with_linkset_and_solo();
        scene.arm_look_at(root_id, [0.0, 0.0, 1.0, 0.0], 3.0, 0.75);
        assert!(
            scene.commit_link(
                vec![member(&scene, root_id), member(&scene, child_id)],
                (Uuid::nil(), None)
            ),
            "the linkset commit refused"
        );
        assert!(
            !scene.look_at_arm(root_id).active,
            "the linkset commit left the arm behind"
        );

        // The runtime root that commit leaves retires it again at the removal,
        // through the path a live root takes: the arm the commit's own root
        // keeps is the one the removal drops.
        scene.arm_look_at(root_id, [1.0, 0.0, 0.0, 0.0], 4.0, 1.0);
        assert!(scene.look_at_arm(root_id).active, "the re-arm did not take");
        assert!(scene.remove_group(root_id));
        assert_eq!(
            scene.look_at_arm(root_id),
            LookAtArm::default(),
            "the runtime root's removal left the arm behind"
        );
    }

    /// A scene of two solo roots: each part admitted as its own one-part
    /// group, so each is its own root before a link and each can hold its own
    /// store — the shape two rezzed prims carry before the region links them.
    fn two_solos() -> (StoredScene, u32, u32) {
        let mut first = crate::xml::blank_part();
        first.uuid = Uuid::from_u128(1);
        let mut second = crate::xml::blank_part();
        second.uuid = Uuid::from_u128(2);
        let mut next = 30u32;
        let scene = StoredScene::admit(
            Arc::new(vec![
                ObjectGroup {
                    from_item_id: Uuid::nil(),
                    rez_parameter: None,
                    parts: vec![first],
                },
                ObjectGroup {
                    from_item_id: Uuid::nil(),
                    rez_parameter: None,
                    parts: vec![second],
                },
            ]),
            None,
            PhysicsScaleLimits::default(),
            true,
            false,
            || {
                let id = next;
                next += 1;
                id
            },
        );
        let first_id = scene.groups[0].parts[0].local_id;
        let second_id = scene.groups[1].parts[0].local_id;
        (scene, first_id, second_id)
    }

    /// Q440's link merge on the overlay: `LinkPartsToGroup` 4335-4350 moves
    /// the absorbed part's store to the root when the root holds none,
    /// merges it when it does — the receiving store's own key winning, the
    /// pin's "If its already present skip it" (`LinksetData.cs` 335-337) —
    /// and retires the absorbed part's entry as the pin's `incoming.Clear()`
    /// does. The delink half is what the retirement witnesses: the absorbed
    /// part comes back as its own root and reads no store, because the pin's
    /// delink path touches no store and the part's own field was cleared at
    /// the link — an orphan entry left behind would resurrect the pre-link
    /// store under the part's new root.
    #[test]
    fn a_link_merges_the_absorbed_store_with_the_root_key_winning() {
        let (scene, first_id, second_id) = two_solos();

        // Each solo holds its own store; the second also holds the first's
        // key at a different value.
        assert_eq!(
            scene.linkset_write(Some(first_id), "alpha", "one").code,
            LINKSETDATA_OK
        );
        assert_eq!(
            scene.linkset_write(Some(second_id), "beta", "two").code,
            LINKSETDATA_OK
        );
        assert_eq!(
            scene.linkset_write(Some(second_id), "alpha", "second").code,
            LINKSETDATA_OK
        );
        // The second's own account: beta=two (4 + 3) and alpha=second
        // (5 + 6), 18 used and the rest free.
        assert_eq!(
            scene.linkset_account_for_test(second_id),
            Some((2, 18, linkset_store::LINKSETDATA_MAX - 18))
        );

        // The link: the absorbed store merges into the root's, and the
        // root's own alpha wins — the absorbed part's value for the shared
        // key is skipped, and its cost goes with the entry.
        assert!(scene.commit_link(
            vec![member(&scene, first_id), member(&scene, second_id)],
            (Uuid::nil(), None)
        ));
        assert_eq!(scene.linkset_read(Some(second_id), "alpha"), "one");
        assert_eq!(scene.linkset_read(Some(first_id), "beta"), "two");
        // The merged account: alpha=one (5 + 3) and beta=two (4 + 3), 15 used.
        assert_eq!(
            scene.linkset_account_for_test(first_id),
            Some((2, 15, linkset_store::LINKSETDATA_MAX - 15))
        );

        // The delink: the absorbed part takes its own root back and reads no
        // store — the retired entry does not come back — and the root keeps
        // the merged store, the delink having touched no store.
        assert!(scene.commit_solo(member(&scene, second_id), (Uuid::nil(), None)));
        assert_eq!(scene.linkset_account_for_test(second_id), None);
        assert_eq!(
            scene.linkset_account_for_test(first_id),
            Some((2, 15, linkset_store::LINKSETDATA_MAX - 15))
        );
    }

    /// The move half: the root holds no store, so the absorbed part's store
    /// moves to it whole — the pin's clone at 4337-4339 — and every read of
    /// the linkset follows it to the root.
    #[test]
    fn a_link_moves_the_store_when_the_root_holds_none() {
        let (scene, first_id, second_id) = two_solos();
        assert_eq!(
            scene.linkset_write(Some(second_id), "gamma", "v").code,
            LINKSETDATA_OK
        );
        assert!(scene.commit_link(
            vec![member(&scene, first_id), member(&scene, second_id)],
            (Uuid::nil(), None)
        ));
        // gamma=v: 5 + 1 used, the rest free, one key — read through either
        // part of the linkset.
        assert_eq!(
            scene.linkset_account_for_test(first_id),
            Some((1, 6, linkset_store::LINKSETDATA_MAX - 6))
        );
        assert_eq!(scene.linkset_read(Some(first_id), "gamma"), "v");
        assert_eq!(scene.linkset_count_keys(Some(second_id)), 1);
    }

    /// The pin's guard on the incoming store: not null and `Count() > 0`
    /// (4335). An absorbed part whose store gave its last key back leaves no
    /// entry behind — the emptied store and the null store answer the same
    /// through every call, and the root keeps its own absence.
    #[test]
    fn a_link_retires_an_emptied_store_without_merging() {
        let (scene, first_id, second_id) = two_solos();
        assert_eq!(
            scene.linkset_write(Some(second_id), "beta", "two").code,
            LINKSETDATA_OK
        );
        // The empty value's write is the delete: the store stands emptied,
        // nothing used and the full account free.
        assert_eq!(
            scene.linkset_write(Some(second_id), "beta", "").code,
            LINKSETDATA_OK
        );
        assert_eq!(
            scene.linkset_account_for_test(second_id),
            Some((0, 0, linkset_store::LINKSETDATA_MAX))
        );
        assert!(scene.commit_link(
            vec![member(&scene, first_id), member(&scene, second_id)],
            (Uuid::nil(), None)
        ));
        // The root holds no entry: the null store's figures through either
        // part of the linkset.
        assert_eq!(scene.linkset_account_for_test(first_id), None);
        assert_eq!(scene.linkset_count_keys(Some(first_id)), 0);
        assert_eq!(
            scene.linkset_available(Some(second_id)),
            linkset_store::LINKSETDATA_MAX
        );
        assert_eq!(scene.linkset_read(Some(first_id), "beta"), "");
    }

    /// The retention half: `commit_solo` keeps the store. The pin's delink
    /// path touches no store — `LinkPartsToGroup` 4335-4350 is its only site
    /// in `SceneObjectGroup.cs` — so a part carries its own `LinksetData`
    /// field across a delink untouched, and a solo root keeps the store its
    /// scripts wrote.
    #[test]
    fn a_solo_commit_keeps_the_part_s_own_store() {
        let (scene, first_id, _second_id) = two_solos();
        assert_eq!(
            scene.linkset_write(Some(first_id), "alpha", "one").code,
            LINKSETDATA_OK
        );
        assert!(scene.commit_solo(member(&scene, first_id), (Uuid::nil(), None)));
        assert_eq!(
            scene.linkset_account_for_test(first_id),
            Some((1, 8, linkset_store::LINKSETDATA_MAX - 8))
        );
        assert_eq!(scene.linkset_read(Some(first_id), "alpha"), "one");
    }

    /// The seeding half: `commit_solo` takes the store a part's asset carried.
    /// The pin assigns `LinksetData` when it reads the asset
    /// (`SceneObjectSerializer.ProcessLinksetData` 923–936 →
    /// `SceneObjectPart.DeserializeLinksetData` 6209–6215 at Pin10
    /// `7dbaf74dd6`) and not when it reads the region store's cell, so a group
    /// of one part that arrives by asset — an archive's, or a delink remainder —
    /// holds its key the moment it is installed, and a script read resolves to
    /// it because a solo is its own root.
    ///
    /// The test above is the other half and cannot witness this one: a store the
    /// scripts wrote is never rolled back to the asset's text, so that seed is a
    /// no-op there. The frame drives the same seed on the rez's one-part arm at
    /// `a_rezzed_single_part_keeps_the_key_its_asset_carried`; this is the call
    /// site's own guard, and the two are separate mutations.
    #[test]
    fn a_solo_commit_seeds_the_store_its_asset_carried() {
        let (scene, first_id, _second_id) = two_solos();
        let mut part = member(&scene, first_id).part;
        part.linkset = Some(crate::LinksetData {
            entries: Some(vec![crate::LinksetEntry {
                key: "alpha".to_owned(),
                value: Some("one".to_owned()),
                password: None,
            }]),
            bytes_used: 8,
            bytes_free: linkset_store::LINKSETDATA_MAX - 8,
        });
        assert_eq!(
            scene.linkset_read(Some(first_id), "alpha"),
            "",
            "the premise: no store yet for the id the asset's part will take"
        );

        assert!(scene.commit_solo(rezzed_member(&part), (Uuid::nil(), None)));
        assert_eq!(
            scene.linkset_read(Some(first_id), "alpha"),
            "one",
            "the solo commit left the store its asset carried behind"
        );
    }

    /// Q851's unlink probe, the seed guard's own witness: a reset outlives the
    /// link change that follows it. The two-part group arrives carrying its
    /// asset's `LinksetData` element, the link seeds the root from it, a script
    /// resets the live store and the read goes empty, and then the owner unlinks
    /// the child — which leaves one part, so the frame plans the remainder as a
    /// one-part group and commits it through [`Self::commit_solo`] (`frame.rs`
    /// 34964–34967). The seed's guard answers "already live" there and leaves
    /// the store null, so the root still reads the empty text:
    /// `llLinksetDataReset` nulls the reference at `LSLSystemAPI.cs`
    /// 17244–17248, and neither `LinkPartsToGroup` 4335–4350 nor
    /// `DelinkFromGroup` 4554–4679 reads a payload back. Without the guard the
    /// asset's key returns, which is the divergence the probe found.
    #[test]
    fn a_reset_survives_the_link_change_that_follows_it() {
        let (scene, first_id, second_id) = two_solos();
        let root = live_member(&scene, first_id, |part| {
            part.linkset = Some(crate::LinksetData {
                entries: Some(vec![crate::LinksetEntry {
                    key: "alpha".to_owned(),
                    value: Some("blue".to_owned()),
                    password: None,
                }]),
                bytes_used: 10,
                bytes_free: linkset_store::LINKSETDATA_MAX - 10,
            });
        });

        // The link installs the group and seeds the root from the element its
        // asset carried. The part the delink below reads back off the view is
        // this one, so the element travels with it.
        assert!(scene.commit_link(vec![root, member(&scene, second_id)], (Uuid::nil(), None)));
        assert_eq!(
            scene.linkset_read(Some(first_id), "alpha"),
            "blue",
            "the premise: the link left the store its asset carried behind"
        );

        // The reset. The store held a key, so it posts and stamps, and the read
        // goes empty — the Phlox engine's null reference, which is the figure
        // the P4.G4.1 recording holds at its `store root null` line.
        assert!(
            scene.linkset_reset(Some(first_id)).is_some(),
            "a reset of a store holding a key posts (17244-17255)"
        );
        assert_eq!(scene.linkset_count_keys(Some(first_id)), 0);
        assert_eq!(
            scene.linkset_read(Some(first_id), "alpha"),
            "",
            "the reset emptied the store"
        );
        assert!(
            !scene.runtime().linkset.contains_key(&first_id),
            "the reset left an entry the pin nulls"
        );

        // The owner unlinks the child: one part is left, so the frame commits
        // it as a solo, and the solo's member is the live root the view holds —
        // carrying the asset's element, as the delink path's member does.
        let delinked = member(&scene, first_id);
        assert!(
            delinked.part.linkset.is_some(),
            "the delink member carries the element the asset held"
        );
        assert!(scene.commit_solo(delinked, (Uuid::nil(), None)));

        assert_eq!(
            scene.linkset_read(Some(first_id), "alpha"),
            "",
            "the delink re-seeded the root from the element its script had reset"
        );
        assert!(
            !scene.runtime().linkset.contains_key(&first_id),
            "the delink left the null store seeded again"
        );
    }

    /// The removal retires the store beside the rest of a leaving group's
    /// runtime state: local ids come from one region-wide allocator, so an
    /// entry left behind would greet whatever root is later handed the id
    /// with the previous root's keys. The stored-group branch is the admitted
    /// root's removal; the runtime branch is the committed linkset's removal,
    /// the one a live root takes. The orphan branch — an id in neither map —
    /// shares the same retirement line.
    #[test]
    fn a_removed_group_retires_its_store() {
        // The stored-group branch: a stored solo root with a store leaves.
        let (scene, first_id, _second_id) = two_solos();
        assert_eq!(
            scene.linkset_write(Some(first_id), "alpha", "one").code,
            LINKSETDATA_OK
        );
        assert!(scene.remove_group(first_id));
        assert!(
            !scene.runtime().linkset.contains_key(&first_id),
            "the removed root left its store behind"
        );

        // The runtime branch: a committed linkset leaves at its root, and the
        // root's entry — the one the merge left keyed by the root — goes with
        // it through the member loop.
        let (scene, first_id, second_id) = two_solos();
        assert_eq!(
            scene.linkset_write(Some(second_id), "beta", "two").code,
            LINKSETDATA_OK
        );
        assert!(scene.commit_link(
            vec![member(&scene, first_id), member(&scene, second_id)],
            (Uuid::nil(), None)
        ));
        assert!(scene.remove_group(first_id));
        assert!(
            !scene.runtime().linkset.contains_key(&first_id),
            "the runtime root's removal left its store behind"
        );
    }

    /// The Q464 pair survives a link and a delink and retires only where the part
    /// leaves the region. The pin keeps `m_force` and `m_torque` on the part
    /// (`SceneObjectPart.cs` 404-405) and `SceneObjectGroup.cs` never assigns
    /// them: after a link the surviving root's vector is still there, and after a
    /// delink the part's own vector is still there, the absorbed member's entry
    /// orphaned under its own id until the day it delinks and surfaces again.
    /// `llGetForce` reads `RootPart.Force` (`LSLSystemAPI.cs` 2292), so a read
    /// taken through a member answers the root's vector, never the member's. Each
    /// drive below writes the pair first and asserts it is held, so what follows
    /// witnesses the keeping or the retirement and not an entry that was never
    /// written; re-adding either `script_forces.remove` the link and solo commits
    /// used to carry turns a `contains_key` red, and deleting the stored path's or
    /// the member loop's removal in `remove_group` turns an `is_empty` red.
    ///
    /// `remove_group`'s neither-map branch cannot be witnessed this way and is
    /// not claimed. It answers an id the region never held, and
    /// [`StoredScene::write_script_forces`] refuses exactly that id — `root_local`
    /// has no entry for it, so the write returns `false` — which means no pair can
    /// exist under it for a removal to retire. The line stands for symmetry with
    /// the sites above it and its own absence is unobservable.
    ///
    /// The observation is the map and not [`StoredScene::root_script_force`]:
    /// `remove_group` marks the ids it drops hidden, and the read answers zero for
    /// a hidden id whatever the map holds, so a read-back after a removal would
    /// pass with the retirement deleted.
    #[test]
    fn a_link_or_a_solo_commit_keeps_the_script_force_pair_and_a_removal_retires_it() {
        // commit_link: the link absorbs the members. The surviving root keeps its
        // own vector and the absorbed member's entry stays orphaned under its own
        // id, the read resolving to the root's.
        let (scene, first_id, second_id) = two_solos();
        assert!(scene.set_root_script_force(first_id, [1.0, 2.0, 3.0]));
        assert!(scene.set_root_script_torque(first_id, [4.0, 5.0, 6.0]));
        assert!(scene.set_root_script_force(second_id, [7.0, 8.0, 9.0]));
        assert_eq!(
            scene.root_script_force(second_id),
            [7.0, 8.0, 9.0],
            "the solo member holds its own vector before the link"
        );
        assert!(scene.commit_link(
            vec![member(&scene, first_id), member(&scene, second_id)],
            (Uuid::nil(), None)
        ));
        assert!(
            scene.runtime().script_forces.contains_key(&first_id),
            "commit_link retired the surviving root's pair"
        );
        assert!(
            scene.runtime().script_forces.contains_key(&second_id),
            "commit_link retired the absorbed member's pair"
        );
        assert_eq!(
            scene.root_script_force(second_id),
            [1.0, 2.0, 3.0],
            "after the link the read resolves to the root's vector"
        );
        assert_eq!(
            scene.root_script_torque(first_id),
            [4.0, 5.0, 6.0],
            "the link retired the root's torque"
        );

        // commit_solo on an absorbed member: the delink surfaces the orphaned
        // entry, its own vector coming back while the root keeps its own.
        assert!(scene.commit_solo(member(&scene, second_id), (Uuid::nil(), None)));
        assert_eq!(
            scene.root_script_force(second_id),
            [7.0, 8.0, 9.0],
            "the delinked part did not surface its own vector"
        );
        assert_eq!(
            scene.root_script_force(first_id),
            [1.0, 2.0, 3.0],
            "the delink retired the surviving root's vector"
        );

        // commit_solo on a solo: the part keeps the entry its own scripts wrote.
        let (scene, first_id, _second_id) = two_solos();
        assert!(scene.set_root_script_force(first_id, [7.0, 8.0, 9.0]));
        assert!(
            scene.runtime().script_forces.contains_key(&first_id),
            "the pair is held before the solo commit"
        );
        assert!(scene.commit_solo(member(&scene, first_id), (Uuid::nil(), None)));
        assert!(
            scene.runtime().script_forces.contains_key(&first_id),
            "commit_solo retired the solo part's pair"
        );

        // remove_group's stored path: an admitted root with no runtime part leaves.
        let (scene, first_id, _second_id) = two_solos();
        assert!(scene.set_root_script_force(first_id, [1.0, 2.0, 3.0]));
        assert!(
            scene.runtime().script_forces.contains_key(&first_id),
            "the pair is held before the removal"
        );
        assert!(scene.remove_group(first_id));
        assert!(
            scene.runtime().script_forces.is_empty(),
            "the stored root's removal left a pair behind"
        );

        // remove_group's runtime path: a committed linkset leaves at its root, through
        // the member loop. The pair is written after the link so that this removal, and
        // not commit_link, is what retires it.
        let (scene, first_id, _second_id) = two_solos();
        assert!(scene.commit_link(
            vec![member(&scene, first_id), member(&scene, _second_id)],
            (Uuid::nil(), None)
        ));
        assert!(scene.set_root_script_force(first_id, [2.0, 3.0, 4.0]));
        assert!(
            scene.runtime().script_forces.contains_key(&first_id),
            "the pair is held after the link, under the root the link made"
        );
        assert!(scene.remove_group(first_id));
        assert!(
            scene.runtime().script_forces.is_empty(),
            "the committed linkset's removal left a pair behind"
        );
    }

    /// The pin's null host figures on the three shapes
    /// [`StoredScene::linkset_root`] answers [`None`] for: no owner at all, an
    /// owner the frame holds no part for, and a root the hidden set marks
    /// removed — the pin's `m_host?.ParentGroup?.LinksetData == null`, whose
    /// figures the five bodies answer at Pin10: the limit on the available
    /// call (`llLinksetDataAvailable` 17112-17117), 0 on the count
    /// (17119-17124), the empty text on the read (17126-17131), EMEMORY for a
    /// non-empty write against the null group (17174) and NOTFOUND for an
    /// empty one (17163-17165), and the silent reset (17244-17255). The empty
    /// name's ENOKEY (17158-17159) runs before any host figure, so it holds on
    /// the null host too. The hidden root is the deleted part's figure, driven
    /// the way Q477's object-animation test drives it, and the live figures
    /// bookending the mark prove the hidden filter — not the resolution —
    /// answered the nulls: the mark lifted, the child reads its store back,
    /// and the reset attempts behind the mark touched nothing.
    #[test]
    fn a_gone_or_hidden_root_answers_the_pins_null_figures() {
        let (scene, root_id, child_id, solo_id) = scene_with_linkset_and_solo();
        // Live figures first, so the nulls cannot pass for them: the child
        // writes and the root's entry holds it, the solo its own.
        assert_eq!(
            scene.linkset_write(Some(child_id), "alpha", "one").code,
            LINKSETDATA_OK
        );
        assert_eq!(scene.linkset_count_keys(Some(child_id)), 1);
        assert_eq!(scene.linkset_read(Some(child_id), "alpha"), "one");
        assert!(scene.linkset_available(Some(child_id)) < linkset_store::LINKSETDATA_MAX);
        assert_eq!(
            scene.linkset_write(Some(solo_id), "beta", "two").code,
            LINKSETDATA_OK
        );

        // No owner, and an id the frame holds no part for: the same null
        // figures through all five calls, and nothing posted or changed.
        for calling in [None, Some(9999)] {
            assert_eq!(
                scene.linkset_available(calling),
                linkset_store::LINKSETDATA_MAX,
                "available on a null host (17112-17117)"
            );
            assert_eq!(
                scene.linkset_count_keys(calling),
                0,
                "count_keys on a null host (17119-17124)"
            );
            assert_eq!(
                scene.linkset_read(calling, "alpha"),
                "",
                "read on a null host (17126-17131)"
            );
            assert_eq!(
                scene.linkset_write(calling, "alpha", "one"),
                LinksetWriteAnswer {
                    code: LINKSETDATA_EMEMORY,
                    posted: None,
                },
                "a non-empty write against a null group (17174)"
            );
            assert_eq!(
                scene.linkset_write(calling, "alpha", ""),
                LinksetWriteAnswer {
                    code: LINKSETDATA_NOTFOUND,
                    posted: None,
                },
                "an empty write against a null store (17163-17165)"
            );
            assert_eq!(
                scene.linkset_write(calling, "", "one").code,
                LINKSETDATA_ENOKEY,
                "the empty name answers before any host figure (17158-17159)"
            );
            assert_eq!(
                scene.linkset_reset(calling),
                None,
                "the null store's reset posts nothing (17244-17255)"
            );
        }

        // The hidden root: the deleted part's figure. Both the root and its
        // child resolve to the marked root, and both answer the nulls while
        // the mark stands.
        scene
            .removed
            .lock()
            .unwrap_or_else(|poison| poison.into_inner())
            .insert(root_id);
        for calling in [Some(root_id), Some(child_id)] {
            assert_eq!(
                scene.linkset_available(calling),
                linkset_store::LINKSETDATA_MAX,
                "available on a hidden root"
            );
            assert_eq!(
                scene.linkset_count_keys(calling),
                0,
                "count_keys on a hidden root"
            );
            assert_eq!(
                scene.linkset_read(calling, "alpha"),
                "",
                "read on a hidden root"
            );
            assert_eq!(
                scene.linkset_write(calling, "alpha", "one"),
                LinksetWriteAnswer {
                    code: LINKSETDATA_EMEMORY,
                    posted: None,
                },
                "a non-empty write against a hidden root"
            );
            assert_eq!(
                scene.linkset_write(calling, "alpha", ""),
                LinksetWriteAnswer {
                    code: LINKSETDATA_NOTFOUND,
                    posted: None,
                },
                "an empty write against a hidden root"
            );
            assert_eq!(
                scene.linkset_reset(calling),
                None,
                "the hidden root's reset posts nothing"
            );
        }
        // The solo's own group is untouched by the root's mark.
        assert_eq!(scene.linkset_count_keys(Some(solo_id)), 1);
        assert_eq!(scene.linkset_read(Some(solo_id), "beta"), "two");

        // The mark lifted, the child reads its store back: the filter, not
        // the resolution, was what answered the nulls.
        scene
            .removed
            .lock()
            .unwrap_or_else(|poison| poison.into_inner())
            .remove(&root_id);
        assert_eq!(scene.linkset_count_keys(Some(child_id)), 1);
        assert_eq!(scene.linkset_read(Some(child_id), "alpha"), "one");
        assert!(scene.linkset_available(Some(child_id)) < linkset_store::LINKSETDATA_MAX);
    }

    /// The Q440 fan-out walk's read source: [`StoredScene::script_item_ids`]
    /// answers the ids of the part's `AssetType.LSLText` rows in the
    /// inventory's own order — the pin's `DrainPrimLane` filter
    /// (`PhloxEngine.cs` 2036-2044 at Pin10, the clone-and-walk the row's
    /// limit line cites) — and `None` for the two shapes `script_part` does
    /// not resolve either, the hidden mark and the unknown id, so the walk
    /// skips them exactly as the clone it replaced skipped them. The mixed
    /// inventory is the point of the read: a non-script row is invisible to
    /// the fan-out, and the walk's per-event figure is the ids the rows cost,
    /// not the inventory a clone would carry.
    #[test]
    fn the_fanout_read_takes_the_script_ids_and_nothing_else() {
        let script = |id: u128| {
            let mut row = crate::xml::blank_item(1);
            row.item_id = Uuid::from_u128(id);
            row.inv_type = crate::region_start::INV_TYPE_LSL;
            row.asset_type = ASSET_TYPE_LSL_TEXT;
            row.running = true;
            row
        };
        let filler = |id: u128| {
            let mut row = crate::xml::blank_item(1);
            row.item_id = Uuid::from_u128(id);
            // The blank row's asset type stays 0: not a script row, whatever
            // the inventory-type column beside it holds.
            row
        };
        let mut mixed = crate::xml::blank_part();
        mixed.uuid = Uuid::from_u128(0x4400_00A0);
        mixed.items.push(filler(0x4400_00A1));
        mixed.items.push(script(0x4400_00A2));
        mixed.items.push(filler(0x4400_00A3));
        mixed.items.push(script(0x4400_00A4));
        let mut bare = crate::xml::blank_part();
        bare.uuid = Uuid::from_u128(0x4400_00A5);
        bare.items.push(filler(0x4400_00A6));
        let mut next = 40u32;
        let scene = StoredScene::admit(
            Arc::new(vec![ObjectGroup {
                from_item_id: Uuid::nil(),
                rez_parameter: None,
                parts: vec![mixed, bare],
            }]),
            None,
            PhysicsScaleLimits::default(),
            true,
            false,
            || {
                let id = next;
                next += 1;
                id
            },
        );
        let mixed_id = scene.groups[0].parts[0].local_id;
        let bare_id = scene.groups[0].parts[1].local_id;

        // The filter and the order: the two script rows' ids in the
        // inventory's own order, the non-script rows invisible.
        assert_eq!(
            scene.script_item_ids(mixed_id),
            Some(vec![
                Uuid::from_u128(0x4400_00A2),
                Uuid::from_u128(0x4400_00A4)
            ]),
            "the read is not the part's LSLText rows in inventory order"
        );
        // A part that holds no script row answers `Some` and empty, so the
        // walk visits it and offers nothing from it rather than reading it
        // as a part the store does not resolve.
        assert_eq!(
            scene.script_item_ids(bare_id),
            Some(Vec::new()),
            "a script-less part is not the absent part"
        );
        // The hidden mark: the `None` `script_part` answers for the part, so
        // the walk skips it and posts nothing for its rows.
        scene
            .removed
            .lock()
            .unwrap_or_else(|poison| poison.into_inner())
            .insert(mixed_id);
        assert_eq!(
            scene.script_item_ids(mixed_id),
            None,
            "the hidden part still read its ids"
        );
        // An id the store holds no part for: the same `None`.
        assert_eq!(scene.script_item_ids(9999), None, "an unknown id resolved");
    }

    /// The point byte a seated runtime root carries, and the lift that clears
    /// it. `AttachmentPoint`'s setter writes `IsAttachment` and `Shape.State`
    /// together (`SceneObjectGroup.cs` 453–457), and `attachment_point` reads
    /// that byte back as `ParentGroup.AttachmentPoint` — the terse block's byte
    /// 4 — for a member as well as for its root. The attach's other field writes
    /// are P2.13c's (`AttachToAgent` 1144–1150) and `LastAttachPoint` is the
    /// detach's save (863), so this test asserts those two do not move either.
    #[test]
    fn seating_a_runtime_root_writes_the_point_byte_and_lifting_it_clears_it() {
        let (scene, root_id, child_id, _solo_id) = scene_with_linkset_and_solo();
        assert_eq!(scene.attachment_point(root_id), 0);
        assert!(scene.commit_link(
            vec![member(&scene, root_id), member(&scene, child_id)],
            (Uuid::nil(), None)
        ));

        scene.set_attachment(root_id, 4);
        let root = scene.view(root_id).expect("root").part;
        assert_eq!(root.shape.state, 4, "the setter's one-byte write");
        assert_eq!(scene.attachment_point(root_id), 4);
        assert_eq!(
            scene.attachment_point(child_id),
            4,
            "a member reads its root's byte"
        );
        assert_eq!(
            root.shape.last_attach_point, 0,
            "the detach saves it (863), the attach does not"
        );
        assert_eq!(
            root.attached_pos,
            [0.0, 0.0, 0.0],
            "AttachToAgent writes it (1147), which is P2.13c's"
        );

        scene.clear_attachment(root_id);
        assert!(!scene.is_attachment(root_id));
        assert!(!scene.is_attachment(child_id));
        assert_eq!(scene.attachment_point(root_id), 0);
        assert_eq!(scene.attachment_point(child_id), 0);
        assert_eq!(
            scene.view(root_id).expect("root").part.shape.state,
            0,
            "the lift undoes the byte the setter wrote"
        );
    }

    /// The writer's full update carries the cached block, so the seat and the
    /// lift must rebuild it with the live fact (Q571a, the review's second
    /// finding). The pin schedules a group update right after the seat
    /// (`AttachmentsModule.cs` 1175) and its full update reads the live part
    /// whose `Shape.State` 1146 just wrote; Ferroan's full update reads the
    /// cache, so `set_attachment` and `clear_attachment` revise it. Driven
    /// through the real dequeue — the block `ViewerUpdate::Full` carries —
    /// because a seat that revises nothing leaves the pre-seat state byte in
    /// the block the next full update sends, and the seated leg here reads 0
    /// instead of the seated point.
    ///
    /// The seated byte is `0x40`, the nibble swap `CreatePrimUpdateBlock`
    /// writes for an attachment (`LLClientView.cs` 7690–7691) and not the point
    /// 4 the setter stored: `AttachmentPoint`'s getter returns `Shape.State`
    /// raw (`SceneObjectGroup.cs` 445–451) and the block swaps it on the way
    /// out (Q571c).
    #[test]
    fn seating_rebuilds_the_block_the_full_update_sends() {
        use crate::client_flags::{PermissionMode, ViewerPermissions};
        use crate::terse::{AvatarBoard, ViewerFeed, ViewerUpdate};

        let (scene, root_id, child_id, _solo_id) = scene_with_linkset_and_solo();
        assert!(scene.commit_link(
            vec![member(&scene, root_id), member(&scene, child_id)],
            (Uuid::nil(), None)
        ));
        let scene = Arc::new(scene);
        let feed = ViewerFeed::with_objects(AvatarBoard::default(), Arc::clone(&scene));
        feed.set_viewer(Uuid::from_u128(7));
        feed.publish_pose([0.0, 0.0, 0.0], 16.0);
        let viewer = ViewerPermissions {
            agent: Uuid::from_u128(0x999),
            is_god: false,
            mode: PermissionMode::Enforce,
            friend_grant_from: None,
            membership: None,
        };

        // Control: the block the commit left carries the admitted state byte.
        feed.begin_update_pass();
        feed.offer_full(4, root_id);
        let Some(ViewerUpdate::Full { update, .. }) = feed.take_update() else {
            panic!("the root's full update is missing");
        };
        assert_eq!(
            update
                .as_ref()
                .as_ref()
                .expect("update")
                .block_for(viewer)
                .state,
            0,
            "the unseated block carries the world prim's byte"
        );

        // Seated: the byte the writer sends is the seated point, swapped.
        scene.set_attachment(root_id, 4);
        feed.begin_update_pass();
        feed.offer_full(4, root_id);
        let Some(ViewerUpdate::Full { update, .. }) = feed.take_update() else {
            panic!("the root's full update is missing");
        };
        assert_eq!(
            update
                .as_ref()
                .as_ref()
                .expect("update")
                .block_for(viewer)
                .state,
            0x40,
            "the writer's block follows the seat"
        );

        // Lifted: the world prim's byte is back.
        scene.clear_attachment(root_id);
        feed.begin_update_pass();
        feed.offer_full(4, root_id);
        let Some(ViewerUpdate::Full { update, .. }) = feed.take_update() else {
            panic!("the root's full update is missing");
        };
        assert_eq!(
            update
                .as_ref()
                .as_ref()
                .expect("update")
                .block_for(viewer)
                .state,
            0,
            "the lift restores the world prim's byte"
        );
    }

    /// The same rebuild on an admitted root, whose stored byte is immutable:
    /// the block must carry the registry's seated point, not the stored zero,
    /// because at the pin both halves read `Shape.State`, which the setter
    /// wrote on a mutable part (`SceneObjectGroup.cs` 453–457). The runtime
    /// writer test above cannot see this — a runtime root's byte is rewritten
    /// in place by `set_attachment` — while an admitted root's block is
    /// revised from the stored snapshot, so without the registry read the
    /// seated leg here sends the stored 0 while the terse block already sends
    /// the registry's point, swapped (Q571a, the review's second finding; the
    /// swap is `LLClientView.cs` 7690–7691, Q571c).
    #[test]
    fn seating_an_admitted_root_rebuilds_the_block_with_the_seated_point() {
        use crate::client_flags::{PermissionMode, ViewerPermissions};
        use crate::terse::{AvatarBoard, ViewerFeed, ViewerUpdate};

        let mut root = crate::xml::blank_part();
        root.uuid = Uuid::from_u128(57);
        root.shape.pcode = 9;
        root.shape.state = 0;
        let mut next = 10u32;
        let scene = Arc::new(StoredScene::admit(
            Arc::new(vec![ObjectGroup {
                from_item_id: Uuid::nil(),
                rez_parameter: None,
                parts: vec![root],
            }]),
            None,
            PhysicsScaleLimits::default(),
            true,
            false,
            || {
                let id = next;
                next += 1;
                id
            },
        ));
        let root_id = scene.groups[0].parts[0].local_id;
        let feed = ViewerFeed::with_objects(AvatarBoard::default(), Arc::clone(&scene));
        feed.set_viewer(Uuid::from_u128(7));
        feed.publish_pose([0.0, 0.0, 0.0], 16.0);
        let viewer = ViewerPermissions {
            agent: Uuid::from_u128(0x999),
            is_god: false,
            mode: PermissionMode::Enforce,
            friend_grant_from: None,
            membership: None,
        };

        // Control: the admitted block carries the stored zero byte.
        feed.begin_update_pass();
        feed.offer_full(4, root_id);
        let Some(ViewerUpdate::Full { update, .. }) = feed.take_update() else {
            panic!("the root's full update is missing");
        };
        assert_eq!(
            update
                .as_ref()
                .as_ref()
                .expect("update")
                .block_for(viewer)
                .state,
            0,
            "the unseated block carries the stored byte"
        );

        // Seated: the byte the writer sends is the registry's seated point,
        // swapped, over the stored zero the admitted half can never write.
        scene.set_attachment(root_id, 4);
        feed.begin_update_pass();
        feed.offer_full(4, root_id);
        let Some(ViewerUpdate::Full { update, .. }) = feed.take_update() else {
            panic!("the root's full update is missing");
        };
        assert_eq!(
            update
                .as_ref()
                .as_ref()
                .expect("update")
                .block_for(viewer)
                .state,
            0x40,
            "the writer's block follows the seat on an admitted root"
        );

        // Lifted: the stored byte is back.
        scene.clear_attachment(root_id);
        feed.begin_update_pass();
        feed.offer_full(4, root_id);
        let Some(ViewerUpdate::Full { update, .. }) = feed.take_update() else {
            panic!("the root's full update is missing");
        };
        assert_eq!(
            update
                .as_ref()
                .as_ref()
                .expect("update")
                .block_for(viewer)
                .state,
            0,
            "the lift restores the stored byte"
        );
    }

    /// The runtime branch of `describe` reads the same registry the admitted
    /// branch does (Q571a). A group seated once it is a runtime prim reports
    /// `IsAttachment` through the facts the deletor refusal and the backup
    /// suppression read, and a member reports its root's.
    #[test]
    fn the_runtime_branch_of_describe_reports_an_injected_attachment() {
        let (scene, root_id, child_id, _solo_id) = scene_with_linkset_and_solo();
        assert!(!scene.describe(root_id).expect("admitted facts").attachment);
        assert!(scene.commit_link(
            vec![member(&scene, root_id), member(&scene, child_id)],
            (Uuid::nil(), None)
        ));
        assert!(!scene.describe(root_id).expect("runtime facts").attachment);
        scene.set_attachment(root_id, 4);
        assert!(scene.is_attachment(root_id));
        assert!(
            scene.is_attachment(child_id),
            "a member resolves to its root"
        );
        assert!(scene.describe(root_id).expect("runtime facts").attachment);
        assert!(
            scene.describe(child_id).expect("member facts").attachment,
            "a member reports its root's flag"
        );
        scene.clear_attachment(root_id);
        assert!(!scene.describe(root_id).expect("runtime facts").attachment);
    }

    #[test]
    fn removing_a_runtime_linkset_drops_every_member() {
        let (scene, root_id, child_id, solo_id) = scene_with_linkset_and_solo();
        let members = vec![member(&scene, root_id), member(&scene, child_id)];
        assert!(scene.commit_link(members, (Uuid::nil(), None)));

        // A member id alone is not a root: the removal refuses.
        assert!(!scene.remove_group(child_id));
        // The root leaves the whole runtime linkset, and its admitted-origin
        // members hide with it so the startup entries do not resurface.
        assert!(scene.remove_group(root_id));
        assert!(scene.view(root_id).is_none());
        assert!(scene.view(child_id).is_none());
        // The untouched admitted solo stays.
        assert!(scene.view(solo_id).is_some());
        assert_eq!(scene.live_prim_count(), 1);
    }

    /// The runtime branch retires the mark too, and with it the point byte the
    /// setter wrote into the root's `Shape.State` (Q571a). A seated runtime root
    /// that leaves the region must not leave an `IsAttachment` entry behind for
    /// the next group handed that local id: the ids come from one region-wide
    /// allocator (`frame.rs` `LocalIds`), and the readers — `is_attachment`,
    /// `attachment_check_full`, `describe` and the terse block's byte 4 — all
    /// read that one map.
    #[test]
    fn removing_a_seated_runtime_root_leaves_no_attachment_mark() {
        let (scene, root_id, child_id, solo_id) = scene_with_linkset_and_solo();
        assert!(scene.commit_link(
            vec![member(&scene, root_id), member(&scene, child_id)],
            (Uuid::nil(), None)
        ));
        scene.set_attachment(root_id, 4);
        assert!(scene.is_attachment(root_id));
        assert!(scene.is_attachment(child_id), "a member reads its root");

        assert!(scene.remove_group(root_id));

        assert!(
            !scene.is_attachment(root_id),
            "the runtime branch retires the mark with the part"
        );
        assert!(
            !scene.is_attachment(child_id),
            "a member resolves to its root, and the root holds nothing"
        );
        assert!(
            !scene.is_attachment(solo_id),
            "the untouched solo never held a mark"
        );
    }

    #[test]
    fn a_malformed_link_commit_changes_nothing() {
        let (scene, root_id, child_id, solo_id) = scene_with_linkset_and_solo();

        // A single member is not a linkset.
        assert!(!scene.commit_link(vec![member(&scene, root_id)], (Uuid::nil(), None)));
        // A hidden member refuses the whole commit: the removed solo is hidden.
        let blocked = vec![member(&scene, root_id), member(&scene, solo_id)];
        assert!(scene.remove_group(solo_id));
        assert!(!scene.commit_link(blocked, (Uuid::nil(), None)));
        // The refused commits left the admitted groups alone.
        let live = scene.live_linkset(root_id).expect("root live");
        assert_eq!(live.children.len(), 1);
        assert_eq!(live.children[0].local_id, child_id);
        assert_eq!(scene.live_prim_count(), 2);
    }

    /// A committed runtime member or solo answers the speaker lookup with its
    /// live state — the root-turned position against the live root, the live
    /// name and the live owner — not the stale admitted part (Q71).
    #[test]
    fn a_speaker_reads_the_committed_runtime_state() {
        let (scene, root_id, child_id, solo_id) = scene_with_linkset_and_solo();

        // Live values differ from the admitted blanks at every field the
        // tuple reads. The member's own group position is a value its answer
        // must never use: the member resolves against the linkset root.
        let live_root = live_member(&scene, root_id, |part| {
            part.group_position = [70.0, 70.0, 42.0];
            // 180° about z turns the member's [1, 0, 0] offset to [-1, 0, 0]
            // exactly in f32.
            part.rotation = [0.0, 0.0, 1.0, 0.0];
            part.name = "live root".to_owned();
            part.owner_id = Uuid::from_u128(77);
        });
        let live_child = live_member(&scene, child_id, |part| {
            part.group_position = [900.0, 900.0, 900.0];
            part.offset = [1.0, 0.0, 0.0];
            part.name = "live child".to_owned();
            part.owner_id = Uuid::from_u128(88);
        });
        let live_solo = live_member(&scene, solo_id, |part| {
            part.group_position = [80.0, 80.0, 43.0];
            part.name = "live solo".to_owned();
            part.owner_id = Uuid::from_u128(99);
        });
        assert!(scene.commit_link(vec![live_root, live_child], (Uuid::nil(), None)));
        assert!(scene.commit_solo(live_solo, (Uuid::nil(), None)));

        // The member: the live root's group position plus the root-turned
        // offset — never its own [900, 900, 900], never the unturned
        // [71, 70, 42], and the live name and owner.
        let (position, name, owner) = scene.speaker(Uuid::from_u128(2)).expect("child speaker");
        assert_eq!(position, [69.0, 70.0, 42.0]);
        assert_eq!(name, "live child");
        assert_eq!(owner, Uuid::from_u128(88));
        // The root: its own live group position, name and owner.
        let (position, name, owner) = scene.speaker(Uuid::from_u128(1)).expect("root speaker");
        assert_eq!(position, [70.0, 70.0, 42.0]);
        assert_eq!(name, "live root");
        assert_eq!(owner, Uuid::from_u128(77));
        // The solo: its own live values, where the admitted part is blank.
        let (position, name, owner) = scene.speaker(Uuid::from_u128(3)).expect("solo speaker");
        assert_eq!(position, [80.0, 80.0, 43.0]);
        assert_eq!(name, "live solo");
        assert_eq!(owner, Uuid::from_u128(99));
    }

    /// A part only the runtime layer holds — one rezzed in this session, with
    /// a fresh `ResetIDs` uuid the stored map never saw and `insert_runtime`
    /// never registers — answers the speaker lookup with its live state
    /// (Q450b). The rez worker's first rezzed script says ride
    /// `object_say` → this lookup, and the stored map alone answered `None`
    /// for such a part, so no say of a fresh rez ever built a packet.
    #[test]
    fn a_speaker_reads_a_part_only_the_runtime_layer_holds() {
        let mut rezzed = crate::xml::blank_part();
        rezzed.uuid = Uuid::from_u128(0x5730_0201);
        rezzed.local_id = 0x5730_0201;
        rezzed.group_position = [128.0, 128.0, 26.0];
        rezzed.name = "fresh rez".to_owned();
        rezzed.owner_id = Uuid::from_u128(77);
        let mut next = 30u32;
        let scene = StoredScene::admit(
            Arc::new(Vec::new()),
            None,
            PhysicsScaleLimits::default(),
            true,
            false,
            || {
                let id = next;
                next += 1;
                id
            },
        );
        let linkset = LinksetUpdateFlags::from_parts(&rezzed, &[]);
        let update = StoredPrimUpdate::from_rez(&rezzed, &linkset, rezzed.local_id, false);
        scene.insert_runtime(rezzed, update, FULL_UPDATE, false);

        // The runtime-only part answers with its live group position, name
        // and owner — the values the say packet carries.
        let (position, name, owner) = scene
            .speaker(Uuid::from_u128(0x5730_0201))
            .expect("the rezzed part speaks");
        assert_eq!(position, [128.0, 128.0, 26.0]);
        assert_eq!(name, "fresh rez");
        assert_eq!(owner, Uuid::from_u128(77));

        // A uuid no layer holds still answers `None`.
        assert!(scene.speaker(Uuid::from_u128(0x5730_02FF)).is_none());
    }

    /// A hidden stored part's say reaches nobody even after the resolution
    /// widened (Q450b): the stored layer of [`Self::local_of_uuid`] carries
    /// the same `hidden` check the speaker lookup carried before it, so a
    /// removed part answers `None` exactly as it did — the widening to the
    /// runtime set changed nothing about it, and a removed group's runtime
    /// members leave `runtime.parts` with the removal, so no layer resolves
    /// a removed part after it either.
    #[test]
    fn a_hidden_stored_part_speaks_to_nobody() {
        let (scene, _root_id, _child_id, solo_id) = scene_with_linkset_and_solo();

        // The solo speaks before its removal: the admitted part is what the
        // stored layer holds, and the region start's says rode it.
        assert!(
            scene.speaker(Uuid::from_u128(3)).is_some(),
            "the admitted solo speaks before its removal"
        );
        assert!(scene.remove_group(solo_id), "the solo's group is removed");

        // The hidden part answers `None`: its uuid still resolves through
        // the stored map, and the hidden check refuses it — the same answer
        // the pre-Q450b lookup gave for it.
        assert!(
            scene.speaker(Uuid::from_u128(3)).is_none(),
            "the hidden solo speaks to nobody"
        );

        // The rest of the scene is untouched by the removal.
        assert!(
            scene.speaker(Uuid::from_u128(1)).is_some(),
            "the root speaks"
        );
        assert!(
            scene.speaker(Uuid::from_u128(2)).is_some(),
            "the child speaks"
        );
    }
}

#[cfg(test)]
mod animation_tests {
    use super::*;
    use crate::PhysicsScaleLimits;

    fn anim(id: u128, name: &str) -> ObjectAnimation {
        ObjectAnimation {
            id: Uuid::from_u128(id),
            name: name.to_owned(),
            sequence: 0,
        }
    }

    /// One admitted part carrying the given stored animation list, as the
    /// load leaves it (`DeSerializeAnimations` inserts in blob order).
    fn scene_with_animations(animations: Option<Vec<ObjectAnimation>>) -> (StoredScene, u32) {
        let mut part = crate::xml::blank_part();
        part.uuid = Uuid::from_u128(1);
        part.animations = animations;
        let mut next = 10u32;
        let scene = StoredScene::admit(
            Arc::new(vec![ObjectGroup {
                from_item_id: Uuid::nil(),
                rez_parameter: None,
                parts: vec![part],
            }]),
            None,
            PhysicsScaleLimits::default(),
            true,
            false,
            || {
                let id = next;
                next += 1;
                id
            },
        );
        let root_id = scene.groups[0].parts[0].local_id;
        (scene, root_id)
    }

    fn names(scene: &StoredScene, local_id: u32) -> Option<Vec<String>> {
        scene.object_animation_names(local_id)
    }

    fn id_names(entries: Option<&Vec<ObjectAnimation>>) -> Vec<(u128, String)> {
        entries
            .map(|entries| {
                entries
                    .iter()
                    .map(|entry| (entry.id.as_u128(), entry.name.clone()))
                    .collect()
            })
            .unwrap_or_default()
    }

    // ── The set itself: the .NET Dictionary's enumeration order ────────────

    #[test]
    fn entries_keep_insertion_order() {
        let mut set = AnimationSet::from_entries(&[anim(1, "a"), anim(2, "b"), anim(3, "c")]);
        assert!(set.add(anim(4, "d")));
        let live: Vec<&str> = set.entries().map(|entry| entry.name.as_str()).collect();
        assert_eq!(live, ["a", "b", "c", "d"]);
    }

    #[test]
    fn a_deleted_slot_is_reused_most_recently_freed_first() {
        let mut set = AnimationSet::from_entries(&[anim(1, "a"), anim(2, "b"), anim(3, "c")]);
        // The probe in docs/found/Q477.md: a deleted slot is skipped by the
        // enumeration and reused by the next insert, most recently freed
        // first — a plain Vec would append where the pin reuses.
        assert!(set.remove(Uuid::from_u128(2)));
        assert!(set.add(anim(4, "d")));
        let live: Vec<&str> = set.entries().map(|entry| entry.name.as_str()).collect();
        assert_eq!(live, ["a", "d", "c"]);
        assert!(set.remove(Uuid::from_u128(1)));
        assert!(set.add(anim(5, "e")));
        let live: Vec<&str> = set.entries().map(|entry| entry.name.as_str()).collect();
        assert_eq!(live, ["e", "d", "c"]);
    }

    #[test]
    fn an_emptied_set_reuses_its_slots_in_reverse_of_insertion_order() {
        let mut set = AnimationSet::from_entries(&[anim(1, "a"), anim(2, "b"), anim(3, "c")]);
        // The pin's `Dictionary` keeps its freed slots across an emptying and
        // the next inserts take them most recently freed first, so two starts
        // after a full stop enumerate in reverse of the order they were
        // started. The committed probe measures both histories this case
        // rests on: `tools/object-animation-oracle`'s "dictionary slot model:
        // emptied and restarted" section runs this shape — insert three,
        // remove all three, start two — and the two-entry variant — insert
        // two, remove both, restart both — printing Count and Capacity
        // beside the emptying; docs/found/Q477.md quotes the measured
        // transcript, which answers [e,d] and [y,x] where a fresh dictionary
        // with no history answers [x,y]. A `remove` that cleared `slots` and
        // `free` once the last live slot went would answer the insertion pair
        // here and leave every other test, both recordings and the committed
        // probe histories passing, because nothing else in the tree starts
        // after an emptying.
        assert!(set.remove(Uuid::from_u128(1)));
        assert!(set.remove(Uuid::from_u128(2)));
        assert!(set.remove(Uuid::from_u128(3)));
        assert!(set.plays_nothing());
        assert!(set.add(anim(4, "d")));
        assert!(set.add(anim(5, "e")));
        // The free list is [0, 1, 2] with its head at 2, so d takes slot 2 and
        // e slot 1, and the enumeration walks the slots in array order.
        let live: Vec<&str> = set.entries().map(|entry| entry.name.as_str()).collect();
        assert_eq!(live, ["e", "d"]);
    }

    #[test]
    fn a_duplicate_id_is_refused_and_changes_nothing() {
        let mut set = AnimationSet::from_entries(&[anim(1, "a")]);
        assert!(!set.add(anim(1, "renamed")));
        let live: Vec<&str> = set.entries().map(|entry| entry.name.as_str()).collect();
        assert_eq!(live, ["a"]);
        assert!(set.contains(Uuid::from_u128(1)));
    }

    #[test]
    fn find_name_takes_the_first_live_match_case_insensitively() {
        let mut set = AnimationSet::from_entries(&[anim(1, "Sit"), anim(2, "sit")]);
        assert_eq!(set.find_name("SIT"), Some(Uuid::from_u128(1)));
        assert!(set.remove(Uuid::from_u128(1)));
        // The deleted slot is skipped by the scan, as a deleted dictionary
        // entry is.
        assert_eq!(set.find_name("sIt"), Some(Uuid::from_u128(2)));
        assert_eq!(set.find_name("stand"), None);
    }

    // ── The stop key: the probed UUID.TryParse grammar ─────────────────────

    #[test]
    fn stop_key_follows_the_probed_try_parse_grammar() {
        let dashed = "3c59f7fe-9dc8-47f9-8aaf-a9dd1fbc3bef";
        let simple = "3c59f7fe9dc847f98aafa9dd1fbc3bef";
        let want = Uuid::parse_str(dashed).expect("the fixture uuid");
        assert_eq!(parse_stop_key(dashed), Some(want));
        assert_eq!(parse_stop_key(simple), Some(want));
        assert_eq!(parse_stop_key(&dashed.to_uppercase()), Some(want));
        // Spaces trim, and only spaces: a tab, a newline and a non-breaking
        // space are not spaces to this parser (docs/found/Q477.md).
        assert_eq!(parse_stop_key(&format!("  {dashed}  ")), Some(want));
        assert_eq!(parse_stop_key(&format!("\t{dashed}")), None);
        assert_eq!(parse_stop_key(&format!("{dashed}\n")), None);
        assert_eq!(parse_stop_key(&format!("{dashed}\u{a0}")), None);
        // The styled forms the pin refuses.
        assert_eq!(parse_stop_key(&format!("{{{dashed}}}")), None);
        assert_eq!(parse_stop_key(&format!("urn:uuid:{dashed}")), None);
        // Lengths, an inner space, a misplaced dash and a non-hex digit.
        assert_eq!(parse_stop_key("3c59f7fe9dc847f98aafa9dd1fbc3be"), None);
        assert_eq!(parse_stop_key("3c59f7fe9dc847f98aafa9dd1fbc3befx"), None);
        assert_eq!(parse_stop_key("3c59f7fe 9dc8-47f9-8aaf-a9dd1fbc3bef"), None);
        assert_eq!(parse_stop_key("3c59f7fe-9dc8-47f98aaf-a9dd1fbc3bef"), None);
        assert_eq!(parse_stop_key("3c59f7fe-9dc8-47f9-8aaf-a9dd1fbc3beg"), None);
        assert_eq!(parse_stop_key(""), None);
        assert_eq!(parse_stop_key("   "), None);
        // The nil id parses: `AddAnimation` refuses it, and the stop path
        // must tell a parse that succeeded from one that failed.
        assert_eq!(parse_stop_key(&"0".repeat(32)), Some(Uuid::nil()));
    }

    // ── The mutators: AddAnimation and RemoveAnimation(string) ─────────────

    #[test]
    fn start_materializes_the_order_onto_the_part() {
        let (scene, root_id) = scene_with_animations(None);
        // The null collection reads as the empty list, as the pin's
        // `m_host?.AnimationsNames` does.
        assert_eq!(names(&scene, root_id), Some(Vec::new()));
        assert!(scene.add_object_animation(root_id, Uuid::from_u128(0xA1), "walk"));
        assert!(scene.add_object_animation(root_id, Uuid::from_u128(0xA2), "sit"));
        assert_eq!(
            names(&scene, root_id),
            Some(vec!["walk".to_owned(), "sit".to_owned()])
        );
        // The part's own list carries the enumeration order, which is what
        // the packet and the backup read.
        let view = scene.view(root_id).expect("view");
        let live = id_names(view.part.animations.as_ref());
        assert_eq!(
            live,
            vec![(0xA1, "walk".to_owned()), (0xA2, "sit".to_owned())]
        );
        // The sequence numbers rise across the adds, as the pin's static
        // counter does (the counter is region-wide, so only the rise is
        // asserted, never the values).
        let sequences: Vec<i32> = view
            .part
            .animations
            .as_ref()
            .expect("materialized")
            .iter()
            .map(|entry| entry.sequence)
            .collect();
        assert!(sequences[0] < sequences[1], "{sequences:?}");
    }

    #[test]
    fn start_refuses_a_duplicate_id_and_leaves_the_list_alone() {
        let (scene, root_id) = scene_with_animations(Some(vec![anim(1, "walk")]));
        assert!(!scene.add_object_animation(root_id, Uuid::from_u128(1), "walk2"));
        assert_eq!(names(&scene, root_id), Some(vec!["walk".to_owned()]));
        // The refusal changed nothing: the admitted snapshot still holds the
        // seed, and no posed overlay was written.
        let &index = scene.by_local_id.get(&root_id).expect("index");
        assert_eq!(
            scene.parts[index].snapshot.animations,
            Some(vec![anim(1, "walk")])
        );
        assert!(!scene.runtime().posed.contains_key(&root_id));
    }

    #[test]
    fn start_refuses_a_nil_id_an_empty_name_a_gone_part() {
        let (scene, root_id) = scene_with_animations(None);
        assert!(!scene.add_object_animation(root_id, Uuid::nil(), "walk"));
        assert!(!scene.add_object_animation(root_id, Uuid::from_u128(1), ""));
        assert!(!scene.add_object_animation(root_id + 999, Uuid::from_u128(1), "walk"));
        assert_eq!(names(&scene, root_id), Some(Vec::new()));
        assert!(scene.object_animation_names(root_id + 999).is_none());
    }

    #[test]
    fn stop_by_name_folds_case_and_frees_the_slot() {
        let (scene, root_id) = scene_with_animations(Some(vec![anim(1, "Walk"), anim(2, "run")]));
        assert!(scene.remove_object_animation(root_id, "wALK"));
        assert_eq!(names(&scene, root_id), Some(vec!["run".to_owned()]));
        // The freed slot is reused: the next start lands where "Walk" was and
        // the order shows it — the case a plain Vec append fails.
        assert!(scene.add_object_animation(root_id, Uuid::from_u128(3), "sit"));
        assert_eq!(
            names(&scene, root_id),
            Some(vec!["sit".to_owned(), "run".to_owned()])
        );
    }

    #[test]
    fn stop_by_uuid_never_scans_names() {
        let (scene, root_id) = scene_with_animations(Some(vec![anim(1, "walk")]));
        // A key the part does not play answers false without the name scan:
        // the pin's `TryParse` success path skips the scan (6052-6064).
        assert!(!scene.remove_object_animation(root_id, "3c59f7fe-9dc8-47f9-8aaf-a9dd1fbc3bef"));
        // The nil key never plays, and a parse that succeeded answers on its
        // own even though "walk" is playing.
        assert!(!scene.remove_object_animation(root_id, &"0".repeat(32)));
        // The played id stops by key, in either spelling.
        assert!(scene.remove_object_animation(root_id, &Uuid::from_u128(1).simple().to_string()));
        assert_eq!(names(&scene, root_id), Some(Vec::new()));
    }

    #[test]
    fn stop_of_a_part_that_plays_nothing_is_false() {
        let (scene, root_id) = scene_with_animations(None);
        assert!(!scene.remove_object_animation(root_id, "walk"));
        let (scene, root_id) = scene_with_animations(Some(vec![anim(1, "walk")]));
        // A null or whitespace argument, as `IsNullOrWhiteSpace` refuses.
        assert!(!scene.remove_object_animation(root_id, "  \t "));
        assert!(scene.remove_object_animation(root_id, "walk"));
        // Emptied: still false — the pin's `Animations.Count == 0` check —
        // and the emptied list materializes, as the pin's non-null empty
        // dictionary does (it still schedules, and still sends its
        // zero-count packet).
        assert!(!scene.remove_object_animation(root_id, "walk"));
        let view = scene.view(root_id).expect("view");
        assert_eq!(view.part.animations.as_deref(), Some(&[][..]));
    }

    #[test]
    fn a_removed_part_is_gone_and_an_in_transit_group_refuses() {
        let (scene, root_id) = scene_with_animations(Some(vec![anim(1, "walk")]));
        // `ParentGroup.inTransit` refuses both writes (6004, 6045).
        scene.transit().insert(root_id);
        assert!(!scene.add_object_animation(root_id, Uuid::from_u128(2), "sit"));
        assert!(!scene.remove_object_animation(root_id, "walk"));
        {
            scene.transit().remove(&root_id);
        }
        // The removed (hidden) part is the pin's deleted group: the read
        // answers the null host's none, the writes run nothing.
        scene
            .removed
            .lock()
            .unwrap_or_else(|poison| poison.into_inner())
            .insert(root_id);
        assert!(scene.object_animation_names(root_id).is_none());
        assert!(!scene.add_object_animation(root_id, Uuid::from_u128(2), "sit"));
        assert!(!scene.remove_object_animation(root_id, "walk"));
    }

    #[test]
    fn the_seed_is_the_stored_blob_and_a_stored_write_rides_the_overlay() {
        let seed = vec![anim(1, "walk"), anim(2, "run")];
        let (scene, root_id) = scene_with_animations(Some(seed.clone()));
        assert_eq!(
            names(&scene, root_id),
            Some(vec!["walk".to_owned(), "run".to_owned()])
        );
        assert!(scene.add_object_animation(root_id, Uuid::from_u128(3), "sit"));
        assert_eq!(
            names(&scene, root_id),
            Some(vec!["walk".to_owned(), "run".to_owned(), "sit".to_owned()])
        );
        // The posed overlay carries the write, as every stored edit's does.
        let view = scene.view(root_id).expect("view");
        assert_eq!(
            id_names(view.part.animations.as_ref()),
            vec![
                (1, "walk".to_owned()),
                (2, "run".to_owned()),
                (3, "sit".to_owned())
            ]
        );
        // The admitted snapshot stays the seed until the backup takes it.
        let &index = scene.by_local_id.get(&root_id).expect("index");
        assert_eq!(scene.parts[index].snapshot.animations, Some(seed));
    }

    #[test]
    fn a_runtime_write_lands_on_the_live_part() {
        let (scene, root_id) = scene_with_animations(None);
        // The rezzed part: the runtime layer holds it, as a frame rez does
        // (Q71), and the write materializes onto the live part.
        let view = scene.view(root_id).expect("view");
        let mut part = (*view.part).clone();
        part.animations = None;
        let update = Arc::clone(&view.update);
        scene.runtime().parts.insert(
            root_id,
            RuntimePrim {
                part,
                update,
                flags: FULL_UPDATE,
                selected: false,
            },
        );
        assert!(scene.add_object_animation(root_id, Uuid::from_u128(7), "hover"));
        // The guard is scoped: the read below goes through the scene's own
        // lock, and a second lock of the runtime mutex on this thread would
        // deadlock — the mutex is not reentrant.
        let live = {
            let runtime = scene.runtime();
            let live = runtime.parts.get(&root_id).expect("live");
            live.part
                .animations
                .as_deref()
                .map_or_else(Vec::new, |entries| {
                    entries
                        .iter()
                        .map(|entry| (entry.id.as_u128(), entry.name.clone()))
                        .collect()
                })
        };
        assert_eq!(live, vec![(7, "hover".to_owned())]);
        assert_eq!(names(&scene, root_id), Some(vec!["hover".to_owned()]));
        assert!(scene.remove_object_animation(root_id, "hover"));
        assert_eq!(names(&scene, root_id), Some(Vec::new()));
        // The overlay is retired with the part, as the text and sale maps
        // are: a group removal drops the entry beside the rest of the
        // runtime state (local ids come from one region-wide allocator).
        assert!(scene.remove_group(root_id));
        assert!(!scene.runtime().anims.contains_key(&root_id));
    }

    // ── The write/read invariant across stored edits ───────────────────────

    /// A second stored edit landing between a script's animation write and
    /// the next read parts nothing: the write materializes the enumeration
    /// order onto the resolved part and sets the overlay together under one
    /// lock (`commit_animations` is the only writer of the animations
    /// field), and every other writer of the resolved part clones it
    /// view-first — `view` is posed-first and `with_edits` layers only the
    /// text and sale overlays — so the materialized list rides through the
    /// edit and the readers still see it: the names read and the resolved
    /// part's own list, which is what the offered word takes. This landing
    /// between a write and a read is the invariant's demonstration; the
    /// overlay assertion beside it is the write's other half — a commit that
    /// set only the part and dropped the overlay fails here, where the
    /// list-level tests cannot see it.
    #[test]
    fn the_names_and_the_overlay_survive_a_second_stored_edit() {
        let (scene, root_id) = scene_with_animations(None);
        assert!(scene.add_object_animation(root_id, Uuid::from_u128(0xB1), "walk"));
        assert_eq!(names(&scene, root_id), Some(vec!["walk".to_owned()]));
        // The write's two halves: the overlay holds the set…
        assert!(scene.runtime().anims.contains_key(&root_id));
        // …and the resolved part carries the materialized order, which is
        // what the names read and the offered word both take.
        let view = scene.view(root_id).expect("view");
        assert_eq!(
            id_names(view.part.animations.as_ref()),
            vec![(0xB1, "walk".to_owned())]
        );

        // The second stored edit: an Extra appearance edit on the same part —
        // the write class that clones the resolved part and installs it as
        // posed, the class the invariant must survive.
        let edit = crate::prim_appearance::AppearanceEdit::Extra {
            local_id: root_id,
            kind: 0x20,
            in_use: true,
            data: vec![0; 16],
            floats: None,
        };
        let effect = scene.apply_appearance(root_id, &edit);
        assert!(effect.stored, "the edit did not land: {effect:?}");

        // The write survived the edit: the names read still answers it, the
        // resolved part still carries it, and the overlay is still in place.
        assert_eq!(names(&scene, root_id), Some(vec!["walk".to_owned()]));
        let view = scene.view(root_id).expect("view");
        assert_eq!(
            id_names(view.part.animations.as_ref()),
            vec![(0xB1, "walk".to_owned())]
        );
        assert!(scene.runtime().anims.contains_key(&root_id));

        // The mutators still resolve the same set after the edit: a second
        // entry joins it and the first leaves it, names tracking both.
        assert!(scene.add_object_animation(root_id, Uuid::from_u128(0xB2), "sit"));
        assert_eq!(
            names(&scene, root_id),
            Some(vec!["walk".to_owned(), "sit".to_owned()])
        );
        assert!(scene.remove_object_animation(root_id, "walk"));
        assert_eq!(names(&scene, root_id), Some(vec!["sit".to_owned()]));
        let view = scene.view(root_id).expect("view");
        assert_eq!(
            id_names(view.part.animations.as_ref()),
            vec![(0xB2, "sit".to_owned())]
        );
    }
}
#[cfg(test)]
mod sound_tests {
    use super::*;

    /// A two-part group and a solo, admitted with local ids from 10: the group
    /// owns 10 and 11, the solo owns 12. The child sits four metres east of its
    /// root, so the two absolute positions differ and the root's uuid is the
    /// only `parentID` either answer can carry.
    fn admitted() -> (StoredScene, u32, u32, u32) {
        let mut root = crate::xml::blank_part();
        root.uuid = Uuid::from_u128(1);
        root.owner_id = Uuid::from_u128(0xA1);
        root.group_position = [128.0, 128.0, 30.0];
        let mut child = crate::xml::blank_part();
        child.uuid = Uuid::from_u128(2);
        child.offset = [4.0, 0.0, 0.0];
        child.link_num = 2;
        let mut solo = crate::xml::blank_part();
        solo.uuid = Uuid::from_u128(3);
        solo.owner_id = Uuid::from_u128(0xB2);
        solo.group_position = [10.0, 20.0, 30.0];
        let mut next = 10u32;
        let scene = StoredScene::admit(
            Arc::new(vec![
                ObjectGroup {
                    from_item_id: Uuid::nil(),
                    rez_parameter: None,
                    parts: vec![root, child],
                },
                ObjectGroup {
                    from_item_id: Uuid::from_u128(0xF1),
                    rez_parameter: Some("rez param".to_owned()),
                    parts: vec![solo],
                },
            ]),
            None,
            PhysicsScaleLimits::default(),
            true,
            false,
            || {
                let id = next;
                next += 1;
                id
            },
        );
        let root_id = scene.groups[0].parts[0].local_id;
        let child_id = scene.groups[0].parts[1].local_id;
        let solo_id = scene.groups[1].parts[0].local_id;
        (scene, root_id, child_id, solo_id)
    }

    /// `Scene.TryGetSceneObjectPart`'s seven sound reads, for a root, a child
    /// and a solo. The child's position is its root's turned offset and its
    /// `parentID` is the root's uuid, not its own; an unknown uuid answers
    /// nothing, which is the branch `TriggerSound` takes for an agent.
    #[test]
    fn sound_target_reads_the_part_and_its_root() {
        let (scene, root_id, child_id, solo_id) = admitted();
        let root = scene.sound_target(Uuid::from_u128(1)).expect("the root");
        assert_eq!(root.local_id, root_id);
        assert_eq!(root.uuid, Uuid::from_u128(1));
        assert_eq!(root.owner_id, Uuid::from_u128(0xA1));
        assert_eq!(
            root.parent_id,
            Uuid::from_u128(1),
            "a root is its own group"
        );
        assert_eq!(root.position, [128.0, 128.0, 30.0]);
        assert_eq!(root.sound_radius, 0.0, "every loader leaves it 0");
        assert!(!root.attachment);

        let child = scene.sound_target(Uuid::from_u128(2)).expect("the child");
        assert_eq!(child.local_id, child_id);
        assert_eq!(child.parent_id, Uuid::from_u128(1), "the root's uuid");
        assert_eq!(
            child.owner_id,
            Uuid::nil(),
            "a blank child part has no owner of its own"
        );
        assert_eq!(child.position, [132.0, 128.0, 30.0], "the turned offset");

        let solo = scene.sound_target(Uuid::from_u128(3)).expect("the solo");
        assert_eq!(solo.local_id, solo_id);
        assert_eq!(solo.owner_id, Uuid::from_u128(0xB2));
        assert_eq!(solo.parent_id, Uuid::from_u128(3));
        assert_eq!(solo.position, [10.0, 20.0, 30.0]);

        assert!(scene.sound_target(Uuid::from_u128(99)).is_none());
        assert!(scene.sound_target(Uuid::nil()).is_none());
    }

    /// `part.SoundRadius = value` on an admitted part, whose group is
    /// immutable: the radius lands in the overlay [`StoredScene::with_edits`]
    /// applies, and every sound read sees it. An unknown id and a removed group
    /// both refuse, as `TryGetSceneObjectPart` would not have found them.
    #[test]
    fn the_radius_overlay_is_applied_and_a_removed_group_refuses() {
        let (scene, root_id, child_id, _solo_id) = admitted();
        assert!(scene.set_sound_radius(root_id, 12.5));
        assert!(scene.set_sound_radius(child_id, 3.25));
        assert_eq!(
            scene
                .sound_target(Uuid::from_u128(1))
                .expect("the root")
                .sound_radius,
            12.5
        );
        assert_eq!(
            scene
                .sound_target(Uuid::from_u128(2))
                .expect("the child")
                .sound_radius,
            3.25,
            "the overlay is per part, not per group"
        );
        // The admitted snapshot itself is unchanged: the overlay is the only
        // writer, so a restore reads 0 again and no column carries it.
        assert_eq!(scene.groups[0].parts[0].sound_radius, 0.0);
        assert_eq!(scene.groups[0].parts[1].sound_radius, 0.0);
        // Overwriting the same part replaces the overlay rather than adding.
        assert!(scene.set_sound_radius(root_id, 40.0));
        assert_eq!(
            scene
                .sound_target(Uuid::from_u128(1))
                .expect("the root")
                .sound_radius,
            40.0
        );
        assert!(!scene.set_sound_radius(999, 1.0), "an unknown id");
        assert!(scene.remove_group(root_id));
        assert!(!scene.set_sound_radius(root_id, 1.0), "a removed group");
        assert!(scene.sound_target(Uuid::from_u128(1)).is_none());
        // The removal took the child's overlay with it, as it takes the name.
        assert!(scene.sound_target(Uuid::from_u128(2)).is_none());
    }

    /// A runtime part takes the radius in place, because its `ObjectPart` is
    /// mutable and there is no immutable group behind it. The admitted snapshot
    /// it shadows keeps its own 0.
    #[test]
    fn a_runtime_part_takes_the_radius_in_place() {
        let (scene, root_id, _child_id, _solo_id) = admitted();
        let part = scene.view(root_id).expect("the admitted root").part;
        let mut live = (*part).clone();
        live.group_position = [200.0, 100.0, 40.0];
        let update = StoredPrimUpdate::from_store(
            &live,
            &LinksetUpdateFlags::from_parts(&live, &[]),
            root_id,
            root_id,
            false,
            None,
        );
        scene.insert_runtime(live, update, FULL_UPDATE, false);
        assert!(scene.set_sound_radius(root_id, 7.5));
        let target = scene
            .sound_target(Uuid::from_u128(1))
            .expect("the runtime root");
        assert_eq!(target.sound_radius, 7.5);
        assert_eq!(target.position, [200.0, 100.0, 40.0]);
        assert_eq!(target.local_id, root_id);
        // The shadowed admitted entry is untouched, and so is the overlay,
        // which a runtime part never reads.
        assert_eq!(scene.groups[0].parts[0].sound_radius, 0.0);
    }
}

#[cfg(test)]
mod scale_factor_tests {
    use super::*;

    /// Bit equality of two floats, every NaN equal to every NaN: the folds
    /// answer the pin's exact bits, and the assertion names them.
    fn same(left: f32, right: f32) -> bool {
        (left.is_nan() && right.is_nan()) || left.to_bits() == right.to_bits()
    }

    fn part(scale: [f32; 3], offset: [f32; 3]) -> ObjectPart {
        let mut part = crate::xml::blank_part();
        part.shape.scale = scale;
        part.offset = offset;
        part
    }

    #[test]
    fn net_min_is_the_pins_math_min_not_ieee_min_num() {
        // The probe of 14 December 2026 on .NET 10.0.14 — the runtime the
        // script oracle builds against — with Q345's zero-sign rule
        // (docs/found/Q345.md) agreeing: a NaN operand passes through with
        // its payload and sign, the first NaN argument answering when both
        // are NaN. IEEE `minNum` answers the non-NaN operand instead.
        assert!(same(net_min(f32::NAN, 5.0), f32::NAN));
        assert!(same(net_min(5.0, f32::NAN), f32::NAN));
        let payload = f32::from_bits(0x7FC00001);
        assert_eq!(net_min(payload, 5.0).to_bits(), 0x7FC00001);
        assert_eq!(net_min(5.0, payload).to_bits(), 0x7FC00001);
        assert_eq!(net_min(payload, f32::NAN).to_bits(), 0x7FC00001);
        assert_eq!(net_min(f32::NAN, payload).to_bits(), f32::NAN.to_bits());
        // The two zeros: `-0` when either argument carries the negative
        // sign, `+0` only when both are `+0`.
        assert_eq!(net_min(0.0, -0.0).to_bits(), (-0.0f32).to_bits());
        assert_eq!(net_min(-0.0, 0.0).to_bits(), (-0.0f32).to_bits());
        assert_eq!(net_min(-0.0, -0.0).to_bits(), (-0.0f32).to_bits());
        assert_eq!(net_min(0.0, 0.0).to_bits(), 0.0f32.to_bits());
        // And the ordering the folds rely on.
        assert_eq!(net_min(1.0, 2.0), 1.0);
        assert_eq!(net_min(2.0, 1.0), 1.0);
        assert_eq!(net_min(-1.0, -2.0), -2.0);
        assert!(same(net_min(f32::MAX, f32::INFINITY), f32::MAX));
    }

    #[test]
    fn round5_rounds_to_five_places_and_passes_nan_and_infinity() {
        // The pin's `(float)Math.Round(value, 5)`: five decimal places,
        // ties to even, NaN and the infinities through.
        assert!(same(round5(85.333336), 85.33334));
        assert!(same(round5(33.68421), 33.68421));
        assert!(same(round5(0.02), 0.02));
        // The ties the recording cannot carry: 0.015625 is exact in f32
        // (2^-6), so its scaled product is exactly 1562.5 and ties-to-even
        // answers the even neighbour 1562 — 0.01562, where away-from-zero
        // rounding would answer 0.01563. The negative mirror kills
        // ties-toward-minus-infinity, which the positive case alone would
        // not. Both answers are the probe's (tools/scale-fold-oracle
        // section 5, docs/found/Q498.md), which also confirms the pin's
        // own Math.Round(value, 5) agrees with the scaled transcription
        // bit for bit on both.
        assert!(same(round5(0.015625), 0.01562));
        assert!(same(round5(-0.015625), -0.01562));
        assert!(same(round5(f32::NAN), f32::NAN));
        assert!(same(round5(f32::INFINITY), f32::INFINITY));
    }

    #[test]
    fn the_max_fold_takes_the_smallest_quotient_over_every_part() {
        // The pin's fold (2077-2091): `64 / axis` per part, the smallest
        // wins, five places. <64,1,2> bounds the factor at 64/64 = 1;
        // <2,0.5,1.25> at 64/2 = 32; the two parts together at 1.
        let one = part([64.0, 1.0, 2.0], [0.0; 3]);
        assert!(same(max_scale_factor(std::slice::from_ref(&one)), 1.0));
        let phys = part([2.0, 0.5, 1.25], [0.0; 3]);
        assert!(same(max_scale_factor(std::slice::from_ref(&phys)), 32.0));
        assert!(same(max_scale_factor(&[phys.clone(), one.clone()]), 1.0));
        // The rounding is the pin's, to the bit: 64/0.75f is 85.33333587...,
        // and the pin answers the five-place 85.33334, not the quotient.
        let awkward = part([0.75; 3], [0.0; 3]);
        assert!(same(
            max_scale_factor(std::slice::from_ref(&awkward)),
            85.33334
        ));
        assert!(!same(85.333336, max_scale_factor(&[awkward])));
    }

    #[test]
    fn the_max_fold_answers_its_sentinel_and_a_nan_axis_folds_to_nan() {
        // Every axis zero divides to infinity, which the fold never takes
        // below float.MaxValue, and the untouched maximum answers 1 (2090).
        let zero = part([0.0; 3], [0.0; 3]);
        assert!(same(max_scale_factor(&[zero]), 1.0));
        // One zero axis divides to infinity and leaves the finite axes to
        // bound the fold: 64/1 = 64.
        let one_zero = part([0.0, 1.0, 1.0], [0.0; 3]);
        assert!(same(max_scale_factor(&[one_zero]), 64.0));
        // A NaN axis divides to NaN, and .NET 10's Math.Min passes the NaN
        // through, so the fold — and the answer — is NaN in either axis
        // position, exactly as the probe of the pin's own fold expression
        // answers (2085-2090); the sentinel test is false against NaN, so
        // the sentinel does not survive it.
        let nan = part([f32::NAN, 1.0, 1.0], [0.0; 3]);
        assert!(same(max_scale_factor(&[nan]), f32::NAN));
        let nan_second = part([1.0, f32::NAN, 1.0], [0.0; 3]);
        assert!(same(max_scale_factor(&[nan_second]), f32::NAN));
        // A negative axis folds negatively, and the guard only answers 1 for
        // the untouched maximum: the pin answers the rounded negative.
        let neg = part([-1.0, 1.0, 1.0], [0.0; 3]);
        assert!(same(max_scale_factor(&[neg]), -64.0));
    }

    #[test]
    fn the_min_fold_takes_the_reciprocal_of_the_smallest_quotient() {
        // The pin's fold (2092-2109): `axis / 0.01` per part, the smallest
        // wins, the reciprocal answers, five places. <64,1,2> binds at
        // 1/0.01 = 100 and answers 0.01; <2,0.5,1.25> at 0.5/0.01 = 50 and
        // answers 0.02; the two parts together at the smaller, 0.02.
        let one = part([64.0, 1.0, 2.0], [0.0; 3]);
        assert!(same(min_scale_factor(std::slice::from_ref(&one)), 0.01));
        let phys = part([2.0, 0.5, 1.25], [0.0; 3]);
        assert!(same(min_scale_factor(std::slice::from_ref(&phys)), 0.02));
        assert!(same(min_scale_factor(&[phys, one]), 0.02));
        // The rounding is the pin's, to the bit: 1.9f/0.01f is 190 exactly,
        // its reciprocal 0.00526315..., and the pin answers 0.00526.
        let awkward = part([1.9; 3], [0.0; 3]);
        assert!(same(
            min_scale_factor(std::slice::from_ref(&awkward)),
            0.00526
        ));
        assert!(!same(0.005263158, min_scale_factor(&[awkward])));
    }

    #[test]
    fn the_min_fold_answers_its_guard_for_zero_and_negative_folds() {
        // The guard (2107): the untouched maximum, and any fold at or below
        // zero, answer 1. A zero axis folds to 0; a negative axis folds
        // negative; both land in the guard.
        let zero = part([0.0; 3], [0.0; 3]);
        assert!(same(min_scale_factor(&[zero]), 1.0));
        let one_zero = part([0.0, 1.0, 1.0], [0.0; 3]);
        assert!(same(min_scale_factor(&[one_zero]), 1.0));
        let neg = part([-1.0, 1.0, 1.0], [0.0; 3]);
        assert!(same(min_scale_factor(&[neg]), 1.0));
        // A NaN axis folds to NaN through net_min, the guard's two tests
        // are both false against it, and the fold answers the rounded
        // reciprocal's NaN, exactly as the probe of the pin's own fold
        // expression answers.
        let nan = part([f32::NAN, 1.0, 1.0], [0.0; 3]);
        assert!(same(min_scale_factor(&[nan]), f32::NAN));
    }

    #[test]
    fn apply_scale_by_factor_scales_the_group_or_leaves_it() {
        // A two-part group admitted with the scales the recording carries:
        // the root <2, 0.5, 1.25> at the origin, the child <1.9, 1.9, 1.9>
        // one metre east and two north of it. The root carries an
        // OffsetPosition of its own — the state the pin's guard keeps
        // (2070-2071 scales the non-root parts' offsets only), and the one
        // this test's last read witnesses.
        let mut root = part([2.0, 0.5, 1.25], [4.0, -2.0, 0.5]);
        root.uuid = Uuid::from_u128(1);
        let mut child = part([1.9, 1.9, 1.9], [1.0, 2.0, 0.5]);
        child.uuid = Uuid::from_u128(2);
        let mut next = 10u32;
        let scene = StoredScene::admit(
            Arc::new(vec![ObjectGroup {
                from_item_id: Uuid::nil(),
                rez_parameter: None,
                parts: vec![root, child],
            }]),
            None,
            PhysicsScaleLimits::default(),
            true,
            false,
            || {
                let id = next;
                next += 1;
                id
            },
        );
        let root_id = scene.groups[0].parts[0].local_id;
        let child_id = scene.groups[0].parts[1].local_id;

        // The refused factor: the root's 2 * 33 = 66 crosses 64, so nothing
        // is written anywhere and the call answers the pin's 0.
        assert!(scene.apply_scale_by_factor(child_id, 33.0).is_none());
        assert!(same(scene.part_scale(root_id).unwrap()[0], 2.0));
        assert!(same(scene.part_scale(child_id).unwrap()[0], 1.9));
        assert!(same(scene.part_offset(child_id).unwrap()[0], 1.0));

        // The accepted one: every part scales, the child's offset scales
        // with it, and the reads come back through the posed overlay.
        let applied = scene
            .apply_scale_by_factor(child_id, 0.5)
            .expect("the group scales");
        assert!(applied.changed);
        assert_eq!(
            applied.offers,
            vec![
                crate::object_change::Offer::Full(root_id),
                crate::object_change::Offer::Full(child_id),
            ]
        );
        assert!(same(scene.part_scale(root_id).unwrap()[0], 1.0));
        assert!(same(scene.part_scale(child_id).unwrap()[1], 0.95));
        assert!(same(scene.part_offset(child_id).unwrap()[0], 0.5));
        assert!(same(scene.part_offset(child_id).unwrap()[2], 0.25));
        // The root's own OffsetPosition is not its position and stays: 4.0
        // where a scaled root offset would answer 2.0.
        assert!(same(scene.part_offset(root_id).unwrap()[0], 4.0));
    }
}

/// The ground detach's three scene doors (Q571d): [`StoredScene::detach_to_ground`],
/// [`StoredScene::clear_from_item`] and [`StoredScene::remove_scripts_permissions`],
/// and beside them [`StoredScene::set_from_item`], the attach's inventory copy of
/// the same field in the other direction (Q512).
/// The frame's own tests in `frame/tests/detach.rs` drive the pin's sequence
/// through them; these cover the writes themselves, including the runtime arms
/// an admitted fixture cannot reach.
#[cfg(test)]
mod detach_tests {
    use super::*;

    /// The worn item's id, which the fixture group carries as its
    /// `FromItemID` and which [`StoredScene::clear_from_item`] nils.
    fn worn_item() -> Uuid {
        Uuid::from_u128(0x571d_0000_0000_4000_8000_0000_0000_0002)
    }

    /// The id an attach's inventory copy made (`AttachmentsModule.cs` 1204),
    /// which 1205 writes into the group's `FromItemID` (Q512).
    fn attach_copy() -> Uuid {
        Uuid::from_u128(0x5120_0000_0000_4000_8000_0000_0000_0005)
    }

    /// The script item's id and its granter, the two words the 898 clear writes.
    fn script_item() -> Uuid {
        Uuid::from_u128(0x571d_0000_0000_4000_8000_0000_0000_0003)
    }

    fn granter() -> Uuid {
        Uuid::from_u128(0x571d_0000_0000_4000_8000_0000_0000_0001)
    }

    /// The two inventory permission bits the ground detach names, "take
    /// controls and camera control" (`AttachmentsModule.cs` 898). These are the
    /// inventory namespace's bits and not `ferroan_types::PERM_TRANSFER`, which
    /// is an object next-owner mask at `1 << 13`.
    const TAKE_AND_CAMERA_CONTROL: i32 = 4 | 2048;

    /// One LSL task item carrying `mask`, granted by [`granter`].
    fn lsl_item(item_id: Uuid, mask: i32) -> InventoryItem {
        let mut item = crate::xml::blank_item(0);
        item.item_id = item_id;
        item.inv_type = crate::region_start::INV_TYPE_LSL;
        item.perms_mask = mask;
        item.perms_granter = granter();
        item.running = true;
        item
    }

    /// A two-prim attachment admitted with local ids from 10, at `pcode`: the
    /// root wears point 4 with the temporary-on-rez flag, the worn item's id
    /// and one running script item; the child carries the same flag and no
    /// item. Both parts' `Shape.State` is 4, so the 868 clear has something to
    /// take from each.
    fn worn_group(pcode: u8) -> (StoredScene, u32, u32) {
        let mut root = crate::xml::blank_part();
        root.uuid = Uuid::from_u128(1);
        root.shape.pcode = pcode;
        root.shape.state = 4;
        root.flags = crate::prim_flags::TEMPORARY_ON_REZ;
        root.items
            .push(lsl_item(script_item(), TAKE_AND_CAMERA_CONTROL));
        let mut child = crate::xml::blank_part();
        child.uuid = Uuid::from_u128(2);
        child.shape.pcode = pcode;
        child.shape.state = 4;
        child.flags = crate::prim_flags::TEMPORARY_ON_REZ;
        let mut next = 10u32;
        let scene = StoredScene::admit(
            Arc::new(vec![ObjectGroup {
                from_item_id: worn_item(),
                rez_parameter: None,
                parts: vec![root, child],
            }]),
            None,
            PhysicsScaleLimits::default(),
            true,
            false,
            || {
                let id = next;
                next += 1;
                id
            },
        );
        let root_id = scene.groups[0].parts[0].local_id;
        let child_id = scene.groups[0].parts[1].local_id;
        (scene, root_id, child_id)
    }

    /// The live part the writes land on, as every read below takes it.
    fn part(scene: &StoredScene, local_id: u32) -> Arc<ObjectPart> {
        scene.view(local_id).expect("the live view").part
    }

    /// 863, 869, 873, 874 and 880 on an admitted group, plus 882's mark: the
    /// four root writes, every part's state byte and the physics dirty set.
    #[test]
    fn the_ground_detach_writes_the_root_and_zeroes_every_part_state() {
        let (scene, root_id, child_id) = worn_group(9);
        assert!(scene.detach_to_ground(root_id, 4, [66.5, 64.0, 25.0]));
        let root = part(&scene, root_id);
        assert_eq!(root.shape.last_attach_point, 4, "863");
        assert_eq!(root.group_position, [66.5, 64.0, 25.0], "874");
        assert_eq!(root.flags & crate::prim_flags::TEMPORARY_ON_REZ, 0, "880");
        assert_eq!(root.shape.state, 0, "869, the root");
        assert_eq!(part(&scene, child_id).shape.state, 0, "869, the child");
        // 882's `ApplyPhysics` leaves the mark the frame's physics sync reads,
        // and it is the one mark that says the pin's route passes
        // `applyDynamics` true (Q464): the wear took this root's actor away at
        // `AttachmentsModule.cs` 1138–1142, so the sync places a body it has
        // no record of and still has to give the stored pair back.
        assert_eq!(
            scene.take_physics_dirty(),
            vec![(root_id, PhysicsDirty::ApplyPhysics)]
        );
        // 884's `Rezzed` stamp is deliberately not one of this door's writes:
        // `detach_to_ground`'s doc names `stamp_rezzed` as the caller's, and
        // `Scene::detach_single_attachment_to_ground_at` does. The witness is
        // therefore on the frame's side, where the caller is: the fixture
        // replay reads the stamp through `rezzed_for_test` and compares the
        // oracle's `stamped`/`not-stamped` split on all nine group cases.
    }

    /// 873's reset end to end (Q571c's review fix): [`StoredScene::attach_to_agent`]
    /// gives the root the wearer's local id — 1144's write — and the ground
    /// detach returns the word to 0, so the root's block on the next full
    /// update carries the world root's word and not the stale wearer's:
    /// `from_store` reads the stored word for a root (7731). The admitted
    /// fixture alone cannot show this — its roots are admitted with the word
    /// already 0 — so the wear goes through the door that writes it.
    #[test]
    fn the_ground_detach_resets_a_worn_roots_parent_word() {
        let (scene, root_id, child_id) = worn_group(9);
        let wearer = 900;
        assert!(scene.attach_to_agent(root_id, [1.0, 2.0, 3.0], wearer));
        assert_eq!(
            part(&scene, root_id).parent_id,
            wearer,
            "1144's write lands"
        );
        assert!(scene.detach_to_ground(root_id, 4, [66.5, 64.0, 25.0]));
        let root = part(&scene, root_id);
        assert_eq!(root.parent_id, 0, "873's reset");
        // The wire word: the detached group is no attachment, so the block
        // reads the stored word for the root (7731) — 0, not the wearer's.
        let child = part(&scene, child_id);
        let flags = LinksetUpdateFlags::from_parts(&root, std::slice::from_ref(&*child));
        let block = StoredPrimUpdate::from_store(&root, &flags, root_id, root_id, false, None)
            .unwrap()
            .block_for(root.owner_id);
        assert_eq!(block.parent_id, 0, "the root's wire word");
    }

    /// "Don't zap trees" (480–484) skips the every-part clear alone. 478's
    /// `AttachmentPoint = 0` writes `m_rootPart.Shape.State` (450–457) above
    /// it, so a tree's root loses its byte while the children keep the ones
    /// that name their species, and the four root writes land anyway.
    #[test]
    fn the_ground_detach_zaps_a_tree_root_and_keeps_its_children() {
        let (scene, root_id, child_id) = worn_group(crate::rez::PCODE_TREE);
        assert!(scene.detach_to_ground(root_id, 4, [1.0, 2.0, 3.0]));
        assert_eq!(
            part(&scene, root_id).shape.state,
            0,
            "478 zeroes the root above the skip"
        );
        assert_eq!(part(&scene, child_id).shape.state, 4, "the child keeps it");
        assert_eq!(part(&scene, root_id).group_position, [1.0, 2.0, 3.0]);
        assert_eq!(part(&scene, root_id).shape.last_attach_point, 4);
    }

    /// The runtime arm: a rezzed solo the runtime layer holds takes the same
    /// four writes and its own state clear, which the admitted fixture cannot
    /// reach.
    #[test]
    fn the_ground_detach_writes_a_runtime_solo() {
        let (scene, root_id, _child_id) = worn_group(9);
        let view = scene.view(root_id).expect("the live view");
        let mut live = (*view.part).clone();
        live.shape.state = 4;
        let update = Arc::clone(&view.update);
        scene.runtime().parts.insert(
            root_id,
            RuntimePrim {
                part: live,
                update,
                flags: FULL_UPDATE,
                selected: false,
            },
        );
        assert!(scene.detach_to_ground(root_id, 2, [9.0, 8.0, 7.0]));
        let root = part(&scene, root_id);
        assert_eq!(root.group_position, [9.0, 8.0, 7.0]);
        assert_eq!(root.shape.last_attach_point, 2);
        assert_eq!(root.flags & crate::prim_flags::TEMPORARY_ON_REZ, 0);
        assert_eq!(root.shape.state, 0);
        // The stored row stays the admitted seed: the runtime layer holds the
        // write, as every other runtime edit does.
        assert!(
            scene
                .take_physics_dirty()
                .contains(&(root_id, PhysicsDirty::ApplyPhysics))
        );
    }

    /// The runtime arm over a tree. The root is the group's only part there, so
    /// 478's leg and 489's every-part clear are one byte and the skip at
    /// 480–484 spares neither; without this the arm's tree case has no witness,
    /// because the tree test above takes the stored arm.
    #[test]
    fn the_ground_detach_zaps_a_runtime_tree_root_too() {
        let (scene, root_id, _child_id) = worn_group(crate::rez::PCODE_TREE);
        let view = scene.view(root_id).expect("the live view");
        let mut live = (*view.part).clone();
        live.shape.state = 4;
        let update = Arc::clone(&view.update);
        scene.runtime().parts.insert(
            root_id,
            RuntimePrim {
                part: live,
                update,
                flags: FULL_UPDATE,
                selected: false,
            },
        );
        assert!(scene.detach_to_ground(root_id, 4, [3.0, 2.0, 1.0]));
        let root = part(&scene, root_id);
        assert_eq!(root.shape.state, 0, "478 zeroes the root above the skip");
        assert_eq!(root.group_position, [3.0, 2.0, 1.0]);
        assert_eq!(root.shape.last_attach_point, 4);
    }

    /// A hidden root refuses and writes nothing, and so does an unknown one.
    #[test]
    fn the_ground_detach_refuses_a_hidden_and_an_unknown_root() {
        let (scene, root_id, child_id) = worn_group(9);
        scene
            .removed
            .lock()
            .unwrap_or_else(|poison| poison.into_inner())
            .insert(root_id);
        assert!(!scene.detach_to_ground(root_id, 4, [1.0, 2.0, 3.0]));
        assert!(!scene.detach_to_ground(999, 4, [1.0, 2.0, 3.0]));
        assert_eq!(part(&scene, child_id).shape.state, 4, "nothing was written");
        assert!(scene.take_physics_dirty().is_empty());
    }

    /// 866's `so.FromItemID = UUID.Zero` over both arms the group can be in — a
    /// runtime group's link metadata and an admitted group's immutable row,
    /// which the overlay answers instead — with the rez parameter left alone:
    /// the pin clears the one field and not the pair.
    #[test]
    fn clear_from_item_nil_the_runtime_metadata_and_keeps_the_parameter() {
        let (scene, root_id, _child_id) = worn_group(9);
        let view = scene.view(root_id).expect("the live view");
        let live = (*view.part).clone();
        let update = Arc::clone(&view.update);
        scene.runtime().parts.insert(
            root_id,
            RuntimePrim {
                part: live,
                update,
                flags: FULL_UPDATE,
                selected: false,
            },
        );
        scene
            .runtime()
            .link_meta
            .insert(root_id, (worn_item(), Some("rez param".to_owned())));
        // The runtime read answers what the metadata carries, not the row's.
        assert_eq!(scene.group_meta(root_id).0, worn_item());
        assert!(scene.clear_from_item(root_id));
        assert_eq!(
            scene.group_meta(root_id),
            (Uuid::nil(), Some("rez param".to_owned()))
        );

        // An admitted group has no runtime metadata slot either, and its row is
        // immutable: the clear lands on the `from_item_zeroed` overlay, which
        // the admitted readers take ahead of the row. This is the arm the
        // fixture's scene reaches — a wear puts an attachment on a group the
        // region admitted — so the pin's 866 write has to show here as it does
        // over a runtime group (Q571d).
        let (scene, root_id, _child_id) = worn_group(9);
        assert_eq!(scene.group_meta(root_id).0, worn_item());
        assert!(scene.clear_from_item(root_id));
        assert_eq!(
            scene.group_meta(root_id),
            (Uuid::nil(), None),
            "866 clears the item id and leaves the rez parameter the row carried"
        );
        // The snapshot every store of the group takes carries the cleared id,
        // so a backup, a crossing, a take or a copy cannot put back the item id
        // whose inventory row the detach's 891 delete already took.
        let snapshot = scene.snapshot_group(root_id).expect("the root's snapshot");
        assert_eq!(snapshot.from_item_id, Uuid::nil());
        // A root the scene does not know still answers false and writes nothing.
        assert!(!scene.clear_from_item(999));
    }

    /// The attach's own copy (Q512): `AttachmentsModule.cs` 1205 writes
    /// `so.FromItemID = items[0].ID` over whichever arm the group is in — the
    /// same two arms 866's clear writes over — so an admitted group's immutable
    /// row takes the id as an overlay in the other direction. The two overlays
    /// are mutually exclusive, which the pin's order decides and not the
    /// reader's: a set after a clear reads the set, and a clear after a set
    /// reads the clear. That matters because a scripted attach reaches 1205
    /// without ever passing 866, and the group it names has to read its own item
    /// back on the next call, which is what the 844-846 guard tests before it
    /// will lift one.
    #[test]
    fn set_from_item_names_the_admitted_row_and_replaces_the_clear() {
        // The admitted arm: the row keeps `worn_item()` and the overlay answers
        // with the attach's copy instead.
        let (scene, root_id, _child_id) = worn_group(9);
        scene.set_from_item(root_id, attach_copy());
        assert_eq!(
            scene.group_meta(root_id),
            (attach_copy(), None),
            "1205 names the group's item where the row cannot take it"
        );
        // The snapshot every store, crossing and copy of the group takes carries
        // the named id, so the row's stale one cannot come back.
        assert_eq!(
            scene
                .snapshot_group(root_id)
                .expect("the root's snapshot")
                .from_item_id,
            attach_copy()
        );
        // The clear that follows reads the clear, as 866 does when it runs after
        // 1205 on the same group.
        assert!(scene.clear_from_item(root_id));
        assert_eq!(scene.group_meta(root_id).0, Uuid::nil());

        // The other order: the set replaces the clear the detach raised.
        let (scene, root_id, _child_id) = worn_group(9);
        assert!(scene.clear_from_item(root_id));
        scene.set_from_item(root_id, attach_copy());
        assert_eq!(
            scene.group_meta(root_id).0,
            attach_copy(),
            "a set after a clear reads the set"
        );

        // The runtime arm: the pair lands in the link metadata, where the pin's
        // field sits, and the rez parameter is left alone as 1205 leaves it.
        let (scene, root_id, _child_id) = worn_group(9);
        let view = scene.view(root_id).expect("the live view");
        scene.runtime().parts.insert(
            root_id,
            RuntimePrim {
                part: (*view.part).clone(),
                update: Arc::clone(&view.update),
                flags: FULL_UPDATE,
                selected: false,
            },
        );
        scene
            .runtime()
            .link_meta
            .insert(root_id, (Uuid::nil(), Some("rez param".to_owned())));
        scene.set_from_item(root_id, attach_copy());
        assert_eq!(
            scene.group_meta(root_id),
            (attach_copy(), Some("rez param".to_owned())),
            "1205 writes the id and not the pair"
        );
        // A set on a runtime group retires both overlays, which stand behind
        // nothing there (Q71).
        {
            let mut runtime = scene.runtime();
            runtime.from_item_named.insert(root_id, worn_item());
            runtime.from_item_zeroed.insert(root_id);
        }
        scene.set_from_item(root_id, attach_copy());
        let runtime = scene.runtime();
        assert!(
            !runtime.from_item_named.contains_key(&root_id)
                && !runtime.from_item_zeroed.contains(&root_id),
            "the runtime layer carries the pair in its metadata"
        );

        // A root the scene does not know writes nothing.
        let (scene, _root_id, _child_id) = worn_group(9);
        scene.set_from_item(999, attach_copy());
        assert_eq!(scene.group_meta(999), (Uuid::nil(), None));
    }

    /// Both `FromItemID` overlays retire with the group at the two arms
    /// `remove_group` has, so an entry cannot outlive its root: local ids come
    /// from one region-wide allocator and are never reused, and a lingering
    /// entry could only mark the next group the allocator hands that id with an
    /// item id (Q571d, Q512).
    #[test]
    fn the_cleared_item_id_retires_with_the_group() {
        // The admitted arm: the root leaves while it is still admitted.
        let (scene, root_id, _child_id) = worn_group(9);
        assert!(scene.clear_from_item(root_id));
        assert!(scene.remove_group(root_id));
        assert_eq!(
            scene.group_meta(root_id).0,
            worn_item(),
            "the row answers again once the overlay left with the group"
        );

        // The runtime arm: the root is cleared while admitted, committed into
        // the runtime layer, which takes the pair over, and removed from it.
        // Both retirements have to land or the row's id never comes back.
        let (scene, root_id, _child_id) = worn_group(9);
        assert!(scene.clear_from_item(root_id));
        let view = scene.view(root_id).expect("the live view");
        {
            let mut runtime = scene.runtime();
            runtime.link_meta.insert(root_id, (worn_item(), None));
            runtime.parts.insert(
                root_id,
                RuntimePrim {
                    part: (*view.part).clone(),
                    update: Arc::clone(&view.update),
                    flags: FULL_UPDATE,
                    selected: false,
                },
            );
        }
        assert_eq!(scene.group_meta(root_id).0, worn_item());
        assert!(scene.remove_group(root_id));
        assert_eq!(
            scene.group_meta(root_id).0,
            worn_item(),
            "the runtime arm retires the admitted overlay beside the metadata"
        );

        // The attach's copy retires the same way (Q512): a group that leaves
        // while an inventory row names it must not leave that id on the next
        // group the allocator hands the local id.
        let (scene, root_id, _child_id) = worn_group(9);
        scene.set_from_item(root_id, attach_copy());
        assert_eq!(scene.group_meta(root_id).0, attach_copy());
        assert!(scene.remove_group(root_id));
        assert_eq!(
            scene.group_meta(root_id).0,
            worn_item(),
            "the row answers again once the named overlay left with the group"
        );
    }

    /// 898's `RemoveScriptsPermissions(4 | 2048)`: the two bits leave the
    /// script item's mask, an item whose mask reaches zero loses its granter,
    /// an item that carried neither bit is left alone and counted as nothing,
    /// and a non-LSL item is never read.
    #[test]
    fn remove_scripts_permissions_clears_the_two_bits_and_the_granter() {
        let (scene, root_id, child_id) = worn_group(9);
        // Two more items on the child: an LSL one carrying a bit the detach
        // does not name, and a notecard carrying both named bits, which the
        // `INV_TYPE_LSL` filter (903) never reads.
        let mut child = (*part(&scene, child_id)).clone();
        child.items.push(lsl_item(
            Uuid::from_u128(0x571d_0000_0000_4000_8000_0000_0000_0004),
            8,
        ));
        child.items.push({
            let mut item = lsl_item(
                Uuid::from_u128(0x571d_0000_0000_4000_8000_0000_0000_0005),
                TAKE_AND_CAMERA_CONTROL,
            );
            item.inv_type = crate::notecard::INV_TYPE_NOTECARD;
            item
        });
        let child_update = Arc::clone(&scene.view(child_id).expect("the view").update);
        scene.runtime().posed.insert(
            child_id,
            PosedPart {
                part: Arc::new(child),
                update: child_update,
            },
        );
        assert_eq!(
            scene.remove_scripts_permissions(root_id, TAKE_AND_CAMERA_CONTROL),
            1,
            "only the root's item carried either bit"
        );
        let root = part(&scene, root_id);
        let item = root
            .items
            .iter()
            .find(|item| item.item_id == script_item())
            .expect("the script item");
        assert_eq!(item.perms_mask & TAKE_AND_CAMERA_CONTROL, 0);
        assert_eq!(item.perms_granter, Uuid::nil(), "the mask reached zero");
        // The child's two items are untouched: one carried no named bit and
        // the other is not an LSL task.
        let child = part(&scene, child_id);
        let untouched = child
            .items
            .iter()
            .find(|item| item.item_id == Uuid::from_u128(0x571d_0000_0000_4000_8000_0000_0000_0005))
            .expect("the notecard");
        assert_eq!(untouched.perms_mask, TAKE_AND_CAMERA_CONTROL);
        assert_eq!(untouched.perms_granter, granter());
        // A second clear of the same group changes nothing more.
        assert_eq!(
            scene.remove_scripts_permissions(root_id, TAKE_AND_CAMERA_CONTROL),
            0
        );
    }

    /// A hidden or unknown group answers zero and writes nothing. A hidden
    /// part has no view at all, so the read that proves the write did not land
    /// restores the part first: the proof is the mask surviving the refused
    /// call, not the view being gone.
    #[test]
    fn remove_scripts_permissions_refuses_a_hidden_group() {
        let (scene, root_id, _child_id) = worn_group(9);
        let before = part(&scene, root_id);
        let worn = before
            .items
            .iter()
            .find(|item| item.item_id == script_item())
            .expect("the script item");
        let (mask, granter) = (worn.perms_mask, worn.perms_granter);
        assert_eq!(mask, TAKE_AND_CAMERA_CONTROL);
        scene
            .removed
            .lock()
            .unwrap_or_else(|poison| poison.into_inner())
            .insert(root_id);
        assert_eq!(
            scene.remove_scripts_permissions(root_id, TAKE_AND_CAMERA_CONTROL),
            0
        );
        assert_eq!(
            scene.remove_scripts_permissions(999, TAKE_AND_CAMERA_CONTROL),
            0
        );
        scene
            .removed
            .lock()
            .unwrap_or_else(|poison| poison.into_inner())
            .remove(&root_id);
        let root = part(&scene, root_id);
        let item = root
            .items
            .iter()
            .find(|item| item.item_id == script_item())
            .expect("the script item");
        assert_eq!(item.perms_mask, mask);
        assert_eq!(item.perms_granter, granter);
    }
}

#[cfg(test)]
mod local_prim_cap_tests {
    use super::*;

    /// One prim in its own group, the shape `admit` takes and the culling
    /// crate's tests build: a group of one part, its UUID the test's own.
    fn prim(uuid: u128) -> ObjectGroup {
        let mut part = crate::xml::blank_part();
        part.uuid = Uuid::from_u128(uuid);
        part.group_position = [128.0, 128.0, 25.0];
        part.shape.pcode = 9;
        part.shape.scale = [1.0, 1.0, 1.0];
        part.shape.state = 0;
        ObjectGroup {
            from_item_id: Uuid::nil(),
            rez_parameter: None,
            parts: vec![part],
        }
    }

    /// A scene of `count` single-prim groups, admitted the way the frame admits
    /// one.
    fn admitted(count: usize) -> StoredScene {
        let mut next = 1u32;
        StoredScene::admit(
            Arc::new((1..=count).map(|n| prim(n as u128)).collect()),
            None,
            PhysicsScaleLimits::default(),
            true,
            false,
            || {
                let id = next;
                next += 1;
                id
            },
        )
    }

    /// The local-prim set is the one scene fact the pin leaves unbounded —
    /// `EmailModule.IsLocal` walks the whole scene and caps nothing
    /// (`EmailModule.cs` 316-327 at Pin10 `7dbaf74dd6`) — so Q370's part-facts
    /// ask carries its own cap, at the region's own object ceiling, and reports
    /// the population past it on `email.local-prims`. Three prims under a cap of
    /// two is the boundary the frame's own call cannot reach, `LOCAL_PRIM_CAP`
    /// being `MAX_REGION_OBJECTS`; the function takes the cap as a parameter so
    /// the bound is testable at all.
    #[test]
    fn local_prims_stops_at_the_cap_and_reports_the_population_past_it() {
        let scene = admitted(3);
        let (two, past) = scene.local_prims(2);
        assert_eq!(two.len(), 2, "the cap did not stop the walk");
        assert_eq!(past, Some(3), "a population past the cap is not reported");
        let (three, at) = scene.local_prims(3);
        assert_eq!(three.len(), 3, "a cap at the population takes all three");
        assert_eq!(at, None, "a population at the cap is not past it");
        let (none, past) = scene.local_prims(0);
        assert!(none.is_empty(), "a cap of zero answers with nothing");
        assert_eq!(past, Some(3), "and still reports the population");
        // What it answers with is the scene's own prims and no others, so a walk
        // that reached past `by_uuid` or repeated an entry cannot pass.
        let owned: Vec<Uuid> = (1..=3u128).map(Uuid::from_u128).collect();
        for uuid in &three {
            assert!(owned.contains(uuid), "{uuid} is not one of the three");
        }
        let mut sorted = three.clone();
        sorted.sort();
        sorted.dedup();
        assert_eq!(sorted.len(), 3, "the walk answered a prim twice");
    }

    /// A hidden part counts toward the population and not toward the set, which
    /// is the divergence the function's own comment states and
    /// `docs/limits/email.local-prims.md` records: the cap bounds what crosses
    /// the frame's request channel and the walk answers for every part a scene
    /// holds, hidden or not. Nothing in the case above has one, so a walk that
    /// pushed hidden parts into the set, or one that left them out of the
    /// population, passed all of it — and the two answers then disagree about
    /// what the set means with nothing to show for it.
    ///
    /// The readout firing while nothing was truncated is the shape this pins and
    /// not a defect to repair: the frame's call site reports and answers the set
    /// either way (`frame.rs`, the `ferroan_diag::refuse` beside
    /// `local_prims`), and at the real cap the branch cannot fire at all, since
    /// `LOCAL_PRIM_CAP` is `MAX_REGION_OBJECTS`, a store whose prim count passes
    /// `region.objects` is refused at load (D42) and every creation path checks
    /// the count. What is reachable is the seam, and this holds it.
    #[test]
    fn a_hidden_part_counts_in_the_population_and_not_in_the_set() {
        let scene = admitted(3);
        // The store's map is keyed by UUID and answers the part's local id, and
        // it is the local id the hidden set holds.
        let hidden_uuid = Uuid::from_u128(3);
        let hidden = *scene
            .by_uuid
            .get(&hidden_uuid)
            .expect("the third admitted prim is in the store's map");
        scene
            .removed
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .insert(hidden);

        // A cap of two under a population of three: the report fires, and the
        // set is the two visible parts with nothing cut from it — the walk ran
        // to the end and found two.
        let (collected, past) = scene.local_prims(2);
        assert_eq!(
            collected.len(),
            2,
            "the two visible parts are the whole set under a cap of two"
        );
        assert!(
            !collected.contains(&hidden_uuid),
            "the hidden part crossed the channel: {collected:?}"
        );
        assert_eq!(
            past,
            Some(3),
            "the population is the store's map, and counts the hidden part"
        );

        // A cap at the population: nothing past it, hidden part or not, and the
        // set is still the two visible parts.
        let (all, at) = scene.local_prims(3);
        assert_eq!(all.len(), 2, "the walk skips the hidden part under any cap");
        assert_eq!(
            at, None,
            "a population at the cap is not past it, hidden part or not"
        );
    }

    /// The cap and the region's own object ceiling are one number written twice,
    /// in two crates: `LOCAL_PRIM_CAP` in `ferroan-scripting`, where the ask the
    /// lane bodies make is declared, and `MAX_REGION_OBJECTS` here, where the
    /// region enforces it on every creation path. `docs/limits/email.local-prims.md`
    /// rests its claim that the divergence the cap allows is unreachable on their
    /// being equal, and nothing else does: a change to either alone would make
    /// that claim false, shrink the copied set or open it, and fail no build and
    /// no test above. Held here, where both names are in scope, because the frame
    /// is the one place that passes one to the other.
    #[test]
    fn the_local_prim_cap_is_the_region_object_ceiling() {
        assert_eq!(
            ferroan_scripting::LOCAL_PRIM_CAP as u64,
            crate::objects::MAX_REGION_OBJECTS,
            "the two numbers docs/limits/email.local-prims.md rests on are one"
        );
    }
}

#[cfg(test)]
mod contact_subscription_tests {
    use super::*;

    /// One part in its own group, the shape the culling crate's tests build,
    /// with the three fields [`scene_prim`] reads for the subscription: the
    /// `CollisionSoundType` column, the part's own `m_flags` and the volume
    /// detect column. `update_prim_flags` writes the group's flags on every
    /// part, so a real part and its root carry the same PHYSICS bit and this
    /// passes the part as its own root.
    fn part(collision_sound_type: i8, flags: u32, volume_detect: bool) -> ObjectPart {
        let mut part = crate::xml::blank_part();
        part.uuid = Uuid::from_u128(1);
        part.local_id = 1;
        part.group_position = [128.0, 128.0, 25.0];
        part.shape.pcode = 9;
        part.shape.scale = [1.0, 1.0, 1.0];
        part.shape.state = 0;
        part.collision_sound_type = collision_sound_type;
        part.flags = flags;
        part.volume_detect = volume_detect;
        part
    }

    /// The subscription the placed part's actor carries.
    fn wants(collision_sound_type: i8, flags: u32, volume_detect: bool) -> bool {
        let part = part(collision_sound_type, flags, volume_detect);
        scene_prim(&part, &part, true, 0.0)
            .expect("a collidable part with a shape gets an actor")
            .wants_contact_events
    }

    /// `hassound`, the half of `UpdatePhysicsSubscribedEvents`' subscribe rule
    /// Ferroan carries (`SceneObjectPart.cs` 5423 at Pin10
    /// `7dbaf74dd6d4c520d31875b7e37a31fade29323a`): a part wants contact events
    /// when `!VolumeDetectActive && CollisionSoundType >= 0 && (m_flags &
    /// PrimFlags.Physics) != 0`. Every expected value below is read off that
    /// rule and not off the expression it tests, and each case moves one field
    /// from the first, because this derivation is the only production source of
    /// the flag the physics bodies carry and a region of physical parts
    /// subscribes all of them by it. A dropped conjunct, an inverted one, a
    /// volume detect read from the column alone when the `JointLP2P` bit is the
    /// one stored, or the physics bit read off the root instead of the part
    /// answers differently here than it does in a region, and nothing above the
    /// crate sees the difference: the physics tests set the flag by hand.
    #[test]
    fn a_part_wants_contact_events_when_the_pins_hassound_rule_says_so() {
        // A physical part with a collision sound and no detector: the rule's
        // three conjuncts all hold.
        assert!(wants(0, PHYSICS, false));
        // `CollisionSoundType < 0` is what clearing the sound leaves behind
        // (`LSL_Api.cs` 5756-5769 at Pin10), and the rule's first conjunct is
        // the sound type, so the part wants nothing.
        assert!(!wants(-1, PHYSICS, false));
        // The physics bit clear: the rule reads `m_flags`, so a part that is
        // not physical wants nothing even with a sound type.
        assert!(!wants(0, 0, false));
        // Volume detect by the column: `VolumeDetectActive` is true and the
        // rule's first conjunct refuses it.
        assert!(!wants(0, PHYSICS, true));
        // Volume detect by the `JointLP2P` bit alone. The column and the bit
        // are the same flag after a load and [`crate::prim_flags::volume_on`]
        // reads both, so a part stored with only the bit is a detector too.
        assert!(!wants(0, PHYSICS | VOLUME_DETECT, false));
    }
}

#[cfg(test)]
mod q504_omega_and_collision_sound_tests {
    use super::*;

    use crate::collision_sounds::{INVALID_COLLISION_SOUND, collision_sound_type};

    /// Two parts in one group, admitted root first, and the two local ids: the
    /// shape `aggregateScriptEvents`'s branch turns on, the first part being its
    /// own group's root and the second its child.
    fn pair() -> (StoredScene, u32, u32) {
        let mut root = crate::xml::blank_part();
        root.uuid = Uuid::from_u128(1);
        let mut child = crate::xml::blank_part();
        child.uuid = Uuid::from_u128(2);
        let mut next = 10u32;
        let scene = StoredScene::admit(
            Arc::new(vec![ObjectGroup {
                from_item_id: Uuid::nil(),
                rez_parameter: None,
                parts: vec![root, child],
            }]),
            None,
            PhysicsScaleLimits::default(),
            true,
            false,
            || {
                let id = next;
                next += 1;
                id
            },
        );
        let root_id = scene.groups[0].parts[0].local_id;
        let child_id = scene.groups[0].parts[1].local_id;
        (scene, root_id, child_id)
    }

    /// One part in its own group, admitted with the local id 10 — the shape
    /// [`StoredScene::note_omega`] and [`StoredScene::prim_omega`] read, and the
    /// one Q504's `PRIM_OMEGA` and `PRIM_COLLISION_SOUND` rules write.
    fn solo() -> (StoredScene, u32) {
        let mut part = crate::xml::blank_part();
        part.uuid = Uuid::from_u128(1);
        let scene = StoredScene::admit(
            Arc::new(vec![ObjectGroup {
                from_item_id: Uuid::nil(),
                rez_parameter: None,
                parts: vec![part],
            }]),
            None,
            PhysicsScaleLimits::default(),
            true,
            false,
            || 10,
        );
        let id = scene.groups[0].parts[0].local_id;
        (scene, id)
    }

    /// The entry `PrimTargetOmega` 11225 records for a write: the axis and the
    /// two rates as the rule named them, and `part.AngularVelocity` as
    /// `UpdateAngularVelocity` left it — which is the omega past the setter's
    /// NaN and infinity guard, or the zero vector where the write's gain was
    /// zero and `target_omega` answered nothing to store.
    fn set(axis: [f32; 3], spinrate: f32, gain: f32, omega: [f32; 3]) -> OmegaSet {
        OmegaSet {
            axis,
            spinrate,
            gain,
            omega,
        }
    }

    // ── `Vector3.operator/` ────────────────────────────────────────────────

    /// The two divisions `PrimOmega` runs (11250 and 11256 at Pin10
    /// 7dbaf74dd6): a length above zero divides component-wise, and a zero or
    /// negative one answers the zero vector rather than three NaNs. The
    /// reciprocal is not taken first — the pin divides, and `1.0 / length`
    /// then a multiply is a different rounding.
    #[test]
    fn divide_axis_answers_the_zero_vector_for_a_length_that_is_not_positive() {
        assert_eq!(divide_axis([3.0, 0.0, 0.0], 3.0), [1.0, 0.0, 0.0]);
        assert_eq!(divide_axis([0.0, 0.0, 2.0], 2.0), [0.0, 0.0, 1.0]);
        // The division itself, not a reciprocal times a multiply: `1.0 / 3.0`
        // is the figure the pin stores and a reciprocal would drift from it.
        assert_eq!(divide_axis([1.0, 0.0, 0.0], 3.0)[0], 1.0 / 3.0);
        assert_eq!(divide_axis([0.0, 1.0, 0.0], 0.0), [0.0, 0.0, 0.0]);
        assert_eq!(divide_axis([1.0, 2.0, 3.0], -1.0), [0.0, 0.0, 0.0]);
        // A NaN length is not above zero, so it takes the guard too rather
        // than answering three NaNs.
        assert_eq!(divide_axis([1.0, 2.0, 3.0], f32::NAN), [0.0, 0.0, 0.0]);
    }

    // ── `s_primOmegas` and `PrimOmega` ─────────────────────────────────────

    /// `PrimOmega` (11244-11259) on a part no script has spun: the pin's
    /// `TryGetValue` gate is false, so the read answers the scene's angular
    /// velocity alone — its own direction, its own rate, and a gain of 0 for no
    /// spin. A fresh part holds the zero vector, which is the case the
    /// recording's `read-32` carries.
    #[test]
    fn prim_omega_answers_the_scene_alone_where_the_table_holds_no_entry() {
        let (scene, id) = solo();
        assert_eq!(scene.omega_set(id), None);
        assert_eq!(scene.prim_omega(id), Some(([0.0, 0.0, 0.0], 0.0, 0.0)));
        // A part the region does not hold is absent, as every live-state read
        // is: the pin's null host runs no rule at all.
        assert_eq!(scene.omega_set(9999), None);
        assert_eq!(scene.prim_omega(9999), None);
    }

    /// The pin's table branch: where the entry still describes the spin the
    /// part carries, `PrimOmega` answers the axis and the two rates **the write
    /// named** and not the omega the part holds — which is the difference the
    /// recording's `om-long-axis` carries, a gain of 1 read off the scene's
    /// angular velocity alone answering the rate and nothing of the gain.
    #[test]
    fn prim_omega_answers_the_write_while_the_entry_describes_the_spin() {
        let (scene, id) = solo();
        // A unit axis at a spin rate of 2 and a gain of 3, the recording's
        // `om-unit`.
        assert!(
            scene.script_angular_velocity(id, [0.0, 0.0, 2.0]),
            "the part takes an angular velocity"
        );
        scene.note_omega(id, set([0.0, 0.0, 1.0], 2.0, 3.0, [0.0, 0.0, 2.0]));
        assert_eq!(scene.prim_omega(id), Some(([0.0, 0.0, 1.0], 2.0, 3.0)));

        // An axis of length 3 at a spin rate of 2 and a gain of a half, the
        // recording's `om-long-axis`: the axis normalises, the rate is the spin
        // rate times that length, and the gain is the write's own.
        assert!(
            scene.script_angular_velocity(id, [6.0, 0.0, 0.0]),
            "the part takes an angular velocity"
        );
        scene.note_omega(id, set([3.0, 0.0, 0.0], 2.0, 0.5, [6.0, 0.0, 0.0]));
        assert_eq!(scene.prim_omega(id), Some(([1.0, 0.0, 0.0], 6.0, 0.5)));

        // A gain of 0 stops the spin, the recording's `om-stop`: `target_omega`
        // answers the zero vector, the part holds it, and the entry still names
        // the axis and the rate the write asked for — so the read answers the
        // axis standing and the gain 0, and not the zero vector a read of the
        // scene alone would give.
        assert!(
            scene.script_angular_velocity(id, [0.0, 0.0, 0.0]),
            "the part takes an angular velocity"
        );
        scene.note_omega(id, set([1.0, 0.0, 0.0], 5.0, 0.0, [0.0, 0.0, 0.0]));
        assert_eq!(scene.prim_omega(id), Some(([1.0, 0.0, 0.0], 5.0, 0.0)));

        // A zero-length axis: the entry describes the zero spin the part holds,
        // the guard at both divisions answers the zero vector, and the rate is
        // the stored spin rate times that zero.
        scene.note_omega(id, set([0.0, 0.0, 0.0], 5.0, 1.0, [0.0, 0.0, 0.0]));
        assert_eq!(scene.prim_omega(id), Some(([0.0, 0.0, 0.0], 0.0, 1.0)));
    }

    /// The table's gate is a comparison and not a presence test: where the part
    /// has since stopped spinning from the write — physics, a drag, a region
    /// restart — the entry no longer describes it and the read falls back to
    /// the scene alone. `Vector3` equality compares component-wise, so a NaN
    /// never matches itself and the fallback is what a NaN entry takes too.
    #[test]
    fn prim_omega_falls_back_where_the_entry_no_longer_describes_the_spin() {
        let (scene, id) = solo();
        assert!(
            scene.script_angular_velocity(id, [0.0, 0.0, 2.0]),
            "the part takes an angular velocity"
        );
        scene.note_omega(id, set([0.0, 0.0, 1.0], 2.0, 3.0, [0.0, 0.0, 2.0]));
        assert_eq!(scene.prim_omega(id), Some(([0.0, 0.0, 1.0], 2.0, 3.0)));

        // The physics engine turns the part: the entry's omega is no longer the
        // part's, and the read answers the live vector's own direction, its own
        // rate and a gain of 1 for the spin.
        assert!(
            scene.script_angular_velocity(id, [0.0, 0.0, 5.0]),
            "the part takes an angular velocity"
        );
        assert_eq!(scene.prim_omega(id), Some(([0.0, 0.0, 1.0], 5.0, 1.0)));

        // And a NaN on the entry's side never matches the part's, because
        // `Vector3` equality compares component-wise, so the fallback answers
        // the live spin rather than the entry's axis.
        scene.note_omega(id, set([0.0, 0.0, 1.0], 2.0, 3.0, [f32::NAN, 0.0, 0.0]));
        assert_eq!(scene.prim_omega(id), Some(([0.0, 0.0, 1.0], 5.0, 1.0)));
    }

    /// `s_primOmegas` is a `ConditionalWeakTable` the pin never saves (11235),
    /// and Ferroan's counterpart is retired at the four sites a part leaves the
    /// runtime: `commit_link`, `commit_solo` and `remove_group`'s two arms. A
    /// hidden part takes no entry and answers none, which is the pin's null
    /// host and its gone part both running no rule.
    #[test]
    fn the_omega_entry_retires_with_the_part_and_a_hidden_part_takes_none() {
        let (scene, id) = solo();
        assert!(
            scene.script_angular_velocity(id, [0.0, 0.0, 2.0]),
            "the part takes an angular velocity"
        );
        scene.note_omega(id, set([0.0, 0.0, 1.0], 2.0, 3.0, [0.0, 0.0, 2.0]));
        assert!(scene.omega_set(id).is_some());

        // The removal retires it, and with it the read that fell back to the
        // scene: a part the region no longer holds answers nothing.
        assert!(scene.remove_group(id));
        assert_eq!(scene.omega_set(id), None);
        assert_eq!(scene.prim_omega(id), None);
    }

    /// A hidden part takes no entry and answers none, and the two guards are
    /// not one: the hide makes a lookup pretend the part is gone, so an entry
    /// noted before it stands under the hide and answers again when the hide
    /// lifts, while a note made during it is refused. An id the region does not
    /// hold is refused by the same guard's second half.
    #[test]
    fn a_hidden_or_unknown_part_takes_no_omega_entry() {
        let (scene, id) = solo();
        assert!(
            scene.script_angular_velocity(id, [0.0, 0.0, 2.0]),
            "the part takes an angular velocity"
        );
        scene.note_omega(id, set([0.0, 0.0, 1.0], 2.0, 3.0, [0.0, 0.0, 2.0]));
        assert!(scene.omega_set(id).is_some());

        scene
            .removed
            .lock()
            .unwrap_or_else(|poison| poison.into_inner())
            .insert(id);
        assert_eq!(scene.omega_set(id), None);
        assert_eq!(scene.prim_omega(id), None);
        // A note made under the hide is refused, and the entry above is not
        // overwritten by it.
        scene.note_omega(id, set([1.0, 0.0, 0.0], 9.0, 9.0, [1.0, 0.0, 0.0]));
        scene
            .removed
            .lock()
            .unwrap_or_else(|poison| poison.into_inner())
            .remove(&id);
        assert_eq!(
            scene.omega_set(id),
            Some(set([0.0, 0.0, 1.0], 2.0, 3.0, [0.0, 0.0, 2.0]))
        );

        // An id the region does not hold takes no entry at all.
        scene.note_omega(9999, set([0.0, 0.0, 1.0], 2.0, 3.0, [0.0, 0.0, 2.0]));
        assert_eq!(scene.omega_set(9999), None);
    }

    // ── `ScriptFieldEdit::CollisionSound` ──────────────────────────────────

    /// The arm over the pin's two setters (`SceneObjectPart.cs` 1693-1728 at
    /// Pin10 7dbaf74dd6): `CollisionSound` derives `CollisionSoundType` from
    /// the key alone — the all-ones key -1, the zero key 0, anything else 1 —
    /// and `CollisionSoundVolume` stores `0.0f` for any volume that fails
    /// `value >= 0` — a finite negative the rule's clamp refuses, and the NaN
    /// the clamp lets through. Neither schedules an update and each marks the
    /// group on a real change, so the arm pushes no properties; the one CRC step
    /// it can answer is `aggregateScriptEvents`'s child branch, and this part —
    /// a group of one, so its own root — does not take it.
    #[test]
    fn the_collision_sound_write_derives_the_type_and_guards_the_volume() {
        let (scene, id) = solo();
        let key = Uuid::parse_str("9b1d5f3e-2a47-4c81-9d0e-6f2a7c4b1e35").unwrap();
        // A fresh part holds the zero key, the type 0 and a volume of 0.0.
        let fresh = scene.script_part(id).expect("the part");
        assert_eq!(fresh.collision_sound, Uuid::nil());
        assert_eq!(fresh.collision_sound_type, 0);

        // A script's own key: the derived type is 1 and the volume is the
        // rule's own, already held to SL's 0.0-1.0 by the setter's clamp.
        let effect = scene.apply_script_field(
            id,
            &ScriptFieldEdit::CollisionSound {
                sound: key,
                volume: 0.25,
            },
        );
        let part = scene.script_part(id).expect("the part");
        assert_eq!(part.collision_sound, key);
        assert_eq!(part.collision_sound_type, 1);
        assert_eq!(part.collision_sound_volume, 0.25);
        assert_eq!(effect.crc_delta, vec![(id, 0)]);
        assert!(effect.properties.is_empty());

        // SL's "suppress", the empty string's resolution: the all-ones key,
        // the derived type -1, and a negative volume the setter reads as zero.
        scene.apply_script_field(
            id,
            &ScriptFieldEdit::CollisionSound {
                sound: INVALID_COLLISION_SOUND,
                volume: -1.0,
            },
        );
        let part = scene.script_part(id).expect("the part");
        assert_eq!(part.collision_sound, INVALID_COLLISION_SOUND);
        assert_eq!(part.collision_sound_type, -1);
        assert_eq!(part.collision_sound_volume, 0.0);

        // A volume that is not a number, which is the one the clamp above the arm
        // does not refuse: `Math.Clamp` compares with the operators, so the NaN
        // `llSqrt(-1.0)` produces passes it as it passes `PrimSetDamage`'s, and
        // then `value >= 0` is false for it in C# and in Rust alike and both
        // store zero. No recorded case writes one into a volume, so this is the
        // only witness the branch has.
        scene.apply_script_field(
            id,
            &ScriptFieldEdit::CollisionSound {
                sound: key,
                volume: f32::NAN,
            },
        );
        let part = scene.script_part(id).expect("the part");
        assert_eq!(part.collision_sound_volume, 0.0);
        assert_eq!(
            part.collision_sound_type, 1,
            "the derived type is the key's and not the volume's"
        );

        // The zero key a script spells out: the derived type 0, and a volume of
        // 1.0 held there rather than clamped further, the setter's own guard
        // being `value >= 0`.
        scene.apply_script_field(
            id,
            &ScriptFieldEdit::CollisionSound {
                sound: Uuid::nil(),
                volume: 1.0,
            },
        );
        let part = scene.script_part(id).expect("the part");
        assert_eq!(part.collision_sound, Uuid::nil());
        assert_eq!(part.collision_sound_type, 0);
        assert_eq!(part.collision_sound_volume, 1.0);

        // The derivation is the key's and not the volume's: three keys, one
        // volume, three types.
        for (sound, want) in [
            (INVALID_COLLISION_SOUND, -1i8),
            (Uuid::nil(), 0),
            (key, 1),
            (Uuid::from_u128(7), 1),
        ] {
            assert_eq!(collision_sound_type(sound), want, "{sound}");
            scene.apply_script_field(id, &ScriptFieldEdit::CollisionSound { sound, volume: 0.5 });
            assert_eq!(
                scene
                    .script_part(id)
                    .expect("the part")
                    .collision_sound_type,
                want,
                "{sound}"
            );
        }
    }

    /// `aggregateScriptEvents` (`LSLSystemAPI.cs` 9903) runs on every write that
    /// resolved and branches on the addressed part, so the child's write carries
    /// one CRC step and the root's carries none — and the child's step does not
    /// follow the setters' change marks, because `ScheduleFullUpdate`'s
    /// `++PseudoCRC` (`SceneObjectPart.cs` 3404) is unconditional past the
    /// null-group guard at 3401-3402. Q504's review found the child's viewer update dropped.
    /// The root's branch is the group copy TB458 records and stays out, and the
    /// event mask the child's first call rebuilds has no Ferroan counterpart.
    #[test]
    fn a_collision_sound_write_schedules_the_child_and_not_the_root() {
        let (scene, root_id, child_id) = pair();
        let edit = ScriptFieldEdit::CollisionSound {
            sound: Uuid::parse_str("9b1d5f3e-2a47-4c81-9d0e-6f2a7c4b1e35").unwrap(),
            volume: 0.25,
        };
        let child = scene.apply_script_field(child_id, &edit);
        assert_eq!(child.crc_delta, vec![(child_id, 1)]);
        assert!(child.properties.is_empty());

        let root = scene.apply_script_field(root_id, &edit);
        assert_eq!(root.crc_delta, vec![(root_id, 0)]);
        assert!(root.properties.is_empty());

        // The child a second time, which now changes nothing at all: the pin's
        // call is not behind the setters' marks, so the step is still one.
        let again = scene.apply_script_field(child_id, &edit);
        assert_eq!(again.crc_delta, vec![(child_id, 1)]);
    }
}
