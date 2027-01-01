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
//     (UpdatePrimFlags, UpdateExtraPhysics, UpdatePermissions, ApplyMask,
//      ApplyNextOwnerPermissions, AggregateInnerPerms, the PhysicsShapeType,
//      Density, GravityModifier, Friction and Restitution setters,
//      VolumeDetectActive)
//   Source/OpenSim.Region.Framework/Scenes/SceneObjectGroup.cs
//     (UpdateFlags, UpdatePartFlags, UpdatePermissions, AdjustChildPrimPermissions)
//   Source/OpenSim.Region.Framework/Scenes/SceneObjectGroup.Inventory.cs
//     (ApplyNextOwnerPermissions)
//   Source/OpenSim.Region.Framework/Scenes/SceneGraph.cs (UpdatePrimFlags)
//   Source/OpenSim.Region.Framework/Scenes/SceneObjectPartInventory.cs
//     (AggregateInnerPerms, ApplyGodPermissions)
//   Source/OpenSim.Region.Framework/Scenes/Scene.cs (HandleObjectPermissionsUpdate)
//   Source/OpenSim.Region.ClientStack.LindenUDP/LLClientView.cs
//     (HandleObjectFlagUpdate, HandleObjectPermissions)
//   Source/OpenSim.Framework/ExtraPhysicsData.cs (PhysShapeType)
//   Source/OpenSim.Framework/Util.cs (PermissionMask)
//   OpenSim-NGC/OpenSim-Tranquillity @ 41f18f983bb2bfc82e033fed410d361ba57d5aa4
// Ferroan changes: Copyright (c) 2026 Ferroan contributors,
// SPDX-License-Identifier: MIT

//! Physical, temporary, phantom and volume-detect flags, extra physics columns,
//! and permission-mask edits.
//!
//! The physical flag is stored and changes viewer-cache eligibility. Adding or
//! removing a physics actor and the complexity alert stay on the physics row
//! (D147). The live cache toggle is Q387. A permission edit that the part
//! refuses still runs the group's child-mask adjust, and the root full update
//! is still scheduled. Production passes god as the installed administrator
//! rule, which is false unless that rule says otherwise.

use ferroan_types::{PERM_ALL, PERM_COPY, PERM_EXPORT, PERM_FOLDED_MASK, PERM_MOVE, PERM_TRANSFER};

use crate::objects::ObjectPart;

pub(crate) const PHYSICS: u32 = 1;
pub(crate) const PHANTOM: u32 = 0x400;
/// `PrimFlags.JointLP2P`, the bit `VolumeDetectActive` reads and writes
/// (`SceneObjectPart.cs` 310-312), as stored_scene's own copy.
pub(crate) const VOLUME_DETECT: u32 = 0x4000;
/// `PrimFlags.TemporaryOnRez`. `oar::save_bodies` reads the root part's bit
/// the same way `SceneObjectGroup.IsTemporary` does.
pub(crate) const TEMPORARY_ON_REZ: u32 = 0x2000_0000;
/// `PrimFlags.CastShadows`, the bit `llSetStatus`'s `STATUS_CAST_SHADOWS` adds
/// and removes on the host part (`LSLSystemAPI.cs` 2471-2475) and the bit the
/// object XML spells `CastShadows` (`xml.rs` `PRIM_FLAG_NAMES`, 1126).
pub(crate) const CAST_SHADOWS: u32 = 0x0080_0000;
/// `PhysShapeType.prim`, `.none` and `.convex`.
const PHYS_PRIM: u8 = 0;
/// `PhysShapeType.none`, which `OpenMetaverse.PhysicsShapeType` mirrors as
/// `None = 1` (`ExtraPhysicsData.cs` 30–36) and which `PhysicsSit`'s no-actor
/// branch compares a part's shape against (`ScenePresence.cs` 3683–3685, Q629).
pub(crate) const PHYS_NONE: u8 = 1;
const PHYS_CONVEX: u8 = 2;
/// `PhysShapeType.invalid`. An empty extra-physics block uses this and takes the flag branch.
pub(crate) const PHYS_INVALID: u8 = 255;
/// `OpenMetaverse.SculptType.Mesh`.
const SCULPT_MESH: u8 = 5;
/// God base mask in `UpdatePermissions` (`0x7ffffff0`).
const GOD_BASE: u32 = 0x7fff_fff0;

/// The first `ExtraPhysics` block. Absent means `PhysShapeType.invalid`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ExtraPhysics {
    pub shape_type: u8,
    pub density: f32,
    pub friction: f32,
    pub restitution: f32,
    pub gravity_multiplier: f32,
}

/// One flag packet or one permission block, after the edit check.
#[derive(Clone, Debug)]
pub enum PrimFlagEdit {
    Flags {
        local_id: u32,
        use_physics: bool,
        temporary: bool,
        phantom: bool,
        extra: Option<ExtraPhysics>,
    },
    Permissions {
        local_id: u32,
        field: u8,
        set: u8,
        mask: u32,
        /// `Scene.Permissions.IsGod`. The frame passes the administrator rule.
        god: bool,
        /// God, the owner, or `CanEditObjectPermissions`.
        can_change: bool,
    },
    /// `ApplyNextOwnerPermissions` on an owner change. Not a viewer packet.
    Transfer { local_id: u32 },
    /// `DeRezObjects` runs `AdjustChildPrimPermissions(false)` on every
    /// admitted candidate before the Take and TakeCopy checks
    /// (`Scene.Inventory.cs` 2924). The root always schedules its full update
    /// and advances its wire CRC once; a child schedules when one of the four
    /// broadcast masks changes (`ClonePermissions`). Not a viewer packet.
    Adjust { local_id: u32 },
    /// `SceneObjectPart.ScriptSetVolumeDetect` (`SceneObjectPart.cs`
    /// 5957-5978 at the pin), the write `osVolumeDetect` runs (Q531,
    /// P4.G18.2): the root's call goes to the group's `UpdateFlags`
    /// (`SceneObjectGroup.cs` 3621, 5376) and every part takes the group's
    /// current physics, temporary and phantom flags plus the new
    /// volume-detect state; a child's runs its own `UpdatePrimFlags` under
    /// those flags (5972-5978), which the group's volume-detect state refuses
    /// when it is already on (5969-5970). Not a viewer packet: the viewer's
    /// flag packet carries no volume-detect bit
    /// (`LLClientView.cs` `HandleObjectFlagUpdate`, 9817), which is why
    /// `Flags` derives it from phantom and this variant states it. The
    /// capacity and size re-check `UpdatePartFlags` runs on a physics group
    /// and the actor work `UpdatePrimFlags` hangs off the flag writes stay on
    /// the physics row (D147), as every flag path here does.
    ScriptVolumeDetect {
        local_id: u32,
        /// `detect != 0` (`LSLSystemAPI.cs` 12696-12701).
        set_volume: bool,
    },
    /// `SceneObjectGroup.ScriptSetPhysicsStatus` and
    /// `ScriptSetPhantomStatus` (`SceneObjectGroup.cs` 3601-3618 at the pin),
    /// the two group writes `llSetStatus`'s `STATUS_PHYSICS` and
    /// `STATUS_PHANTOM` bits run (Q469): `UpdateFlags(usePhysics,
    /// IsTemporary, IsPhantom, IsVolumeDetect)` with the group's own current
    /// temporary and volume-detect state, so every part takes the same four
    /// flags (`UpdatePartFlags` 5389) and neither call disturbs the other two.
    /// This is the `Flags` edit's shape with the volume-detect bit stated
    /// rather than derived: `Flags` derives it from phantom, because the
    /// viewer's flag packet carries no volume-detect bit, while the pin's two
    /// status writes pass the group's current bit — which is what keeps volume
    /// detect standing under a phantom write and phantom standing under a
    /// volume-detect group (`UpdatePrimFlags` 4943-4949 forces one with the
    /// other, and clears it when volume detect goes off). The addressed part
    /// selects the group only, the group call being the object's; the keyframe
    /// stop and clear `ScriptSetPhysicsStatus` runs when it turns physics on
    /// (`SceneObjectGroup.cs` 3603-3607) is not carried here, and
    /// [D-Q469-a-physics-on-does-not-stop-the-keyframe-motion](../../../docs/decisions/D-Q469-a-physics-on-does-not-stop-the-keyframe-motion.md)
    /// records the divergence and what landing it would cost. Not a viewer
    /// packet: the viewer's flag packet carries no physics or phantom bit of
    /// its own here.
    ScriptStatusFlags {
        local_id: u32,
        use_physics: bool,
        phantom: bool,
    },
    /// `SceneObjectGroup.ScriptSetTemporaryStatus`
    /// (`SceneObjectGroup.cs` 3611-3614 at Pin10 7dbaf74dd6), the third group
    /// status write and the one `PRIM_TEMP_ON_REZ` runs (Q504):
    /// `UpdateFlags(UsesPhysics, makeTemporary, IsPhantom, IsVolumeDetect)` —
    /// the same shape as [`PrimFlagEdit::ScriptStatusFlags`] with the temporary
    /// bit the variable and the physics and phantom bits read off the group, so
    /// neither of the other two status writes is disturbed by it.
    ///
    /// The keyframe stop `ScriptSetPhysicsStatus` runs is not this write's, and
    /// the capacity and size re-check and the actor work `UpdatePrimFlags` hangs
    /// off the flag writes stay on the physics row as they are for the two above
    /// (D147). Not a viewer packet: the viewer's flag packet carries no
    /// temporary bit of its own here.
    ScriptTemporaryStatus {
        local_id: u32,
        /// `flag != 0` (`LSLSystemAPI.cs` 8024, 8030).
        temporary: bool,
    },
}

impl PrimFlagEdit {
    pub(crate) fn local_id(&self) -> u32 {
        match *self {
            Self::Flags { local_id, .. }
            | Self::Permissions { local_id, .. }
            | Self::Transfer { local_id }
            | Self::Adjust { local_id }
            | Self::ScriptVolumeDetect { local_id, .. }
            | Self::ScriptStatusFlags { local_id, .. }
            | Self::ScriptTemporaryStatus { local_id, .. } => local_id,
        }
    }
}

/// What a flag, permission or transfer edit asks the frame to send.
///
/// `stored` is `HasGroupChanged`. `full` is a broadcast: some part's
/// `crc_delta` is non-zero. A shape-type change is stored and does not
/// schedule a full update. Each changed scalar schedules one and advances
/// the wire CRC once. A permission edit also sets `root_always` and
/// `properties`, because `AdjustChildPrimPermissions` always schedules the
/// root and `UpdatePermissions` always sends properties to the requester.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FlagEffect {
    pub stored: bool,
    /// A full update is offered. This follows `crc_delta`, not `stored`.
    pub full: bool,
    /// Parts whose stored bytes changed.
    pub updated: Vec<u32>,
    /// `(local id, ScheduleFullUpdate or SendFullUpdate increments)`.
    /// The frame offers a full update only where the count is non-zero.
    pub crc_delta: Vec<(u32, u32)>,
    /// Root local id of the group this edit addressed. Zero when there is no group.
    pub root: u32,
    /// Offer the root full update even when its bytes did not change.
    pub root_always: bool,
    /// Valid extra physics: queue physics properties for the requester.
    pub physics: bool,
    /// Queue the root's object properties for the requester.
    pub properties: bool,
    /// Local ids whose 4937 four-way compare differed: the parts
    /// `UpdatePrimFlags` ran past its 4940 early return for, whatever the stored
    /// flag word now reads. `StoredScene::track_actor_edits` reads this for its
    /// stop decision, because 4947 forces phantom back on with volume detection
    /// and a request that differed at 4937 can leave every stored bit unchanged.
    pub requested_change: Vec<u32>,
}

impl FlagEffect {
    pub(crate) fn none() -> Self {
        Self {
            stored: false,
            full: false,
            updated: Vec::new(),
            crc_delta: Vec::new(),
            root: 0,
            root_always: false,
            physics: false,
            properties: false,
            requested_change: Vec::new(),
        }
    }
}

/// `parts[0]` is the root. Permission edits always start there. The local id
/// on a flag edit selects the part whose extra-physics columns change.
pub(crate) fn apply_group(parts: &mut [ObjectPart], edit: &PrimFlagEdit) -> FlagEffect {
    if parts.is_empty() {
        return FlagEffect::none();
    }
    let root = parts[0].local_id;
    let before = parts.to_vec();
    let (root_always, physics, properties, requested_change) = match *edit {
        PrimFlagEdit::Flags {
            local_id,
            use_physics,
            temporary,
            phantom,
            extra,
        } => {
            let requested_change =
                apply_flags(parts, local_id, use_physics, temporary, phantom, extra);
            let physics = extra.is_some_and(|extra| {
                extra.shape_type != PHYS_INVALID
                    && parts.iter().any(|part| part.local_id == local_id)
            });
            (false, physics, false, requested_change)
        }
        PrimFlagEdit::ScriptVolumeDetect {
            local_id,
            set_volume,
        } => {
            // `ScriptSetVolumeDetect` (`SceneObjectPart.cs` 5957-5978): the
            // group's flags the pin reads are the root part's — `UsesPhysics`,
            // `IsTemporary` and `IsPhantom` read `RootPart.Flags`
            // (`SceneObjectGroup.cs` 498-527) — and the addressed part is the
            // root's when its local id is (`_parentID == 0`, 5962), which runs
            // the group's `UpdateFlags` over every part (`UpdateFlags` 5376
            // into `UpdatePartFlags` 5389: the root and every child take the
            // same four flags). A child's call runs its own `UpdatePrimFlags`
            // under those flags and only when the group's volume-detect state
            // is off (`IsVolumeDetect`, the root's bit, 529 and 5969-5970).
            let (use_physics, temporary, phantom) = (
                parts[0].flags & PHYSICS != 0,
                parts[0].flags & TEMPORARY_ON_REZ != 0,
                parts[0].flags & PHANTOM != 0,
            );
            let mut requested_change = Vec::new();
            if local_id == parts[0].local_id {
                for part in parts.iter_mut() {
                    if update_prim_flags(part, use_physics, temporary, phantom, set_volume) {
                        requested_change.push(part.local_id);
                    }
                }
            } else if !volume_on(&parts[0])
                && let Some(part) = parts.iter_mut().find(|part| part.local_id == local_id)
                && update_prim_flags(part, use_physics, temporary, phantom, set_volume)
            {
                requested_change.push(part.local_id);
            }
            (false, false, false, requested_change)
        }
        PrimFlagEdit::ScriptStatusFlags {
            use_physics,
            phantom,
            ..
        } => {
            // `UpdateFlags` under the group's own temporary and volume-detect
            // state: the group's four properties read the root part's flags
            // (`SceneObjectGroup.cs` 498-527), and `UpdatePartFlags` gives
            // every part the same four (5389). `UpdatePrimFlags` then forces
            // phantom on with volume detect and off when volume detect goes
            // off (`SceneObjectPart.cs` 4943-4949), which is the pair the two
            // status writes and `llVolumeDetect` read back through each other.
            let temporary = parts[0].flags & TEMPORARY_ON_REZ != 0;
            let volume = volume_on(&parts[0]);
            let mut requested_change = Vec::new();
            for part in parts.iter_mut() {
                if update_prim_flags(part, use_physics, temporary, phantom, volume) {
                    requested_change.push(part.local_id);
                }
            }
            (false, false, false, requested_change)
        }
        PrimFlagEdit::ScriptTemporaryStatus { temporary, .. } => {
            // `ScriptSetTemporaryStatus` (Q504): the same `UpdateFlags` under
            // the group's own physics, phantom and volume-detect state, with the
            // temporary bit the one the rule names. The group's three properties
            // read the root part's flags (`SceneObjectGroup.cs` 498-527) and
            // `UpdatePartFlags` gives every part the same four (5389).
            let use_physics = parts[0].flags & PHYSICS != 0;
            let phantom = parts[0].flags & PHANTOM != 0;
            let volume = volume_on(&parts[0]);
            let mut requested_change = Vec::new();
            for part in parts.iter_mut() {
                if update_prim_flags(part, use_physics, temporary, phantom, volume) {
                    requested_change.push(part.local_id);
                }
            }
            (false, false, false, requested_change)
        }
        PrimFlagEdit::Permissions {
            field,
            set,
            mask,
            god,
            can_change,
            ..
        } => {
            apply_permissions(parts, field, set, mask, god, can_change);
            // A permission edit runs no `UpdatePrimFlags`, so 4937 never compares
            // a flag request and no part reports a requested flag change.
            (true, false, true, Vec::new())
        }
        PrimFlagEdit::Transfer { .. } => {
            apply_next_owner(parts);
            (false, false, false, Vec::new())
        }
        PrimFlagEdit::Adjust { .. } => {
            adjust_children(parts);
            (false, false, false, Vec::new())
        }
    };
    let updated: Vec<u32> = parts
        .iter()
        .zip(before.iter())
        .filter(|(part, previous)| part != previous)
        .map(|(part, _)| part.local_id)
        .collect();
    let stored = !updated.is_empty();
    let crc_delta = crc_steps(parts, &before, edit);
    let full = crc_delta.iter().any(|(_, steps)| *steps > 0);
    FlagEffect {
        stored,
        full,
        updated,
        crc_delta,
        root,
        root_always,
        physics,
        properties,
        requested_change,
    }
}

/// Pin9 increments `PseudoCRC` inside `ScheduleFullUpdate` and
/// `SendFullUpdateToAllClients`. A shape-type write does neither.
/// `ClonePermissions` schedules a child only when the owner, group, everyone
/// or next-owner mask changes. The base mask is stored and is not that test.
fn crc_steps(parts: &[ObjectPart], before: &[ObjectPart], edit: &PrimFlagEdit) -> Vec<(u32, u32)> {
    match *edit {
        PrimFlagEdit::Permissions { can_change, .. } => parts
            .iter()
            .enumerate()
            .map(|(index, part)| {
                let steps = if index == 0 {
                    if can_change { 2 } else { 1 }
                } else if broadcast_masks_changed(&before[index], part) {
                    1
                } else {
                    0
                };
                (part.local_id, steps)
            })
            .collect(),
        PrimFlagEdit::Flags {
            local_id, extra, ..
        } => {
            let valid = extra.is_some_and(|extra| extra.shape_type != PHYS_INVALID);
            parts
                .iter()
                .enumerate()
                .map(|(index, part)| {
                    let steps = if !valid {
                        u32::from(part != &before[index])
                    } else if part.local_id == local_id {
                        scalar_schedules(&before[index], part)
                    } else {
                        0
                    };
                    (part.local_id, steps)
                })
                .collect()
        }
        PrimFlagEdit::Transfer { .. } => parts
            .iter()
            .enumerate()
            .map(|(index, part)| (part.local_id, u32::from(part != &before[index])))
            .collect(),
        // `UpdatePrimFlags` ends with the group's `HasGroupChanged` and the
        // part's `ScheduleFullUpdate` (`SceneObjectPart.cs` 5022-5026), and a
        // part whose four flags all stand early-returns before either
        // (4937-4941): every part whose flags changed schedules one and
        // advances the wire CRC once, as the flag packet's do.
        PrimFlagEdit::ScriptVolumeDetect { .. }
        | PrimFlagEdit::ScriptStatusFlags { .. }
        | PrimFlagEdit::ScriptTemporaryStatus { .. } => parts
            .iter()
            .enumerate()
            .map(|(index, part)| (part.local_id, u32::from(part != &before[index])))
            .collect(),
        // `ScheduleFullUpdate` runs on the root whatever changed, and
        // `ClonePermissions` schedules a child only on a mask change.
        PrimFlagEdit::Adjust { .. } => parts
            .iter()
            .enumerate()
            .map(|(index, part)| {
                let steps = if index == 0 || broadcast_masks_changed(&before[index], part) {
                    1
                } else {
                    0
                };
                (part.local_id, steps)
            })
            .collect(),
    }
}

/// `ClonePermissions` (`SceneObjectPart.cs` 4883–4900). The base mask is copied
/// for a god base edit and is not one of the four masks that schedule the child.
fn broadcast_masks_changed(before: &ObjectPart, after: &ObjectPart) -> bool {
    before.owner_mask != after.owner_mask
        || before.group_mask != after.group_mask
        || before.everyone_mask != after.everyone_mask
        || before.next_owner_mask != after.next_owner_mask
}

/// Density, gravity, friction and restitution each call `ScheduleFullUpdate`
/// when the stored value changes. The shape-type setter does not.
fn scalar_schedules(before: &ObjectPart, after: &ObjectPart) -> u32 {
    u32::from(before.density != after.density)
        + u32::from(before.gravity_modifier != after.gravity_modifier)
        + u32::from(before.friction != after.friction)
        + u32::from(before.restitution != after.restitution)
}

fn apply_flags(
    parts: &mut [ObjectPart],
    local_id: u32,
    use_physics: bool,
    temporary: bool,
    phantom: bool,
    extra: Option<ExtraPhysics>,
) -> Vec<u32> {
    let invalid = extra.is_none_or(|extra| extra.shape_type == PHYS_INVALID);
    if invalid {
        let root_volume = volume_on(&parts[0]);
        let volume = if phantom { root_volume } else { false };
        let mut requested_change = Vec::new();
        for part in parts {
            if update_prim_flags(part, use_physics, temporary, phantom, volume) {
                requested_change.push(part.local_id);
            }
        }
        return requested_change;
    }
    let Some(extra) = extra else {
        return Vec::new();
    };
    let root_id = parts[0].local_id;
    let Some(part) = parts.iter_mut().find(|part| part.local_id == local_id) else {
        return Vec::new();
    };
    update_extra_physics(part, extra, part.local_id == root_id);
    // The valid-extra path writes extra-physics columns and the shape type, not
    // the four flag states 4937 compares, so it reports no requested flag
    // change; `track_actor_edits` reads the stop decision from that compare.
    Vec::new()
}

/// `UpdatePrimFlags` (`SceneObjectPart.cs` 4930-4985). The answer is 4937's
/// four-way compare: `false` when the four requested states equal the part's
/// current ones and 4940 returns ahead of 4974's `Stop()` test, `true` when the
/// request differs and execution continues to it.
///
/// 4947 forces phantom back on with volume detection *after* that compare, so a
/// call whose request differs at 4937 can still leave the stored flag word
/// identical to what it was (`llSetPrimitiveParams` PRIM_PHANTOM false on a
/// flexible volume detector: 4937 sees phantom requested off against phantom
/// stored on, then 4947 puts it back on). [`StoredScene::track_actor_edits`]
/// reads this answer and not the stored flags for its stop decision, the way
/// 4974 reads 4937's result and not the flag word: the flexible part's `Stop()`
/// at 4977 and the zero at 5951 run on the request that differed, even though
/// no stored bit moved.
pub(crate) fn update_prim_flags(
    part: &mut ObjectPart,
    use_physics: bool,
    set_temporary: bool,
    mut set_phantom: bool,
    set_volume: bool,
) -> bool {
    let was_physics = part.flags & PHYSICS != 0;
    let was_temporary = part.flags & TEMPORARY_ON_REZ != 0;
    let was_phantom = part.flags & PHANTOM != 0;
    let was_volume = volume_on(part);
    if use_physics == was_physics
        && was_temporary == set_temporary
        && was_phantom == set_phantom
        && set_volume == was_volume
    {
        // 4940: the four terms are equal, so the run returns before 4943's
        // `VolumeDetectActive = SetVD`, before 4974's test and before 4977's
        // `Stop()`. No flag moves and no spin is taken.
        return false;
    }
    set_volume_detect(part, set_volume);
    if set_volume {
        set_phantom = true;
    } else if was_volume {
        set_phantom = false;
    }
    set_flag(part, PHYSICS, use_physics);
    set_flag(part, PHANTOM, set_phantom);
    set_flag(part, TEMPORARY_ON_REZ, set_temporary);
    // 4937 differed: execution continues past 4943 to 4974's `Stop()` test,
    // whatever the flag word now reads.
    true
}

pub(crate) fn volume_on(part: &ObjectPart) -> bool {
    part.volume_detect || part.flags & VOLUME_DETECT != 0
}

fn set_volume_detect(part: &mut ObjectPart, on: bool) {
    part.volume_detect = on;
    if on {
        part.flags |= VOLUME_DETECT;
    } else {
        part.flags &= !VOLUME_DETECT;
    }
}

fn set_flag(part: &mut ObjectPart, bit: u32, on: bool) {
    if on {
        part.flags |= bit;
    } else {
        part.flags &= !bit;
    }
}

fn update_extra_physics(part: &mut ObjectPart, extra: ExtraPhysics, is_root: bool) {
    if extra.shape_type == PHYS_INVALID {
        return;
    }
    set_physics_shape(part, extra.shape_type, is_root);
    set_density(part, extra.density);
    set_gravity(part, extra.gravity_multiplier);
    set_friction(part, extra.friction);
    set_restitution(part, extra.restitution);
}

fn default_physics_shape(part: &ObjectPart) -> u8 {
    if crate::xml::extra_sculpt(&part.shape.extra_params) == Some(SCULPT_MESH) {
        PHYS_CONVEX
    } else {
        PHYS_PRIM
    }
}

fn set_physics_shape(part: &mut ObjectPart, value: u8, is_root: bool) {
    let next = if value <= PHYS_CONVEX {
        if value == PHYS_NONE && is_root {
            default_physics_shape(part)
        } else {
            value
        }
    } else {
        default_physics_shape(part)
    };
    if next != part.physics_shape_type {
        part.physics_shape_type = next;
    }
}

pub(crate) fn set_density(part: &mut ObjectPart, value: f32) {
    if (1.0..=22587.0).contains(&value) && value != part.density {
        part.density = value;
    }
}

pub(crate) fn set_gravity(part: &mut ObjectPart, value: f32) {
    if (-1.0..=28.0).contains(&value) && value != part.gravity_modifier {
        part.gravity_modifier = value;
    }
}

pub(crate) fn set_friction(part: &mut ObjectPart, value: f32) {
    if (0.0..=255.0).contains(&value) && value != part.friction {
        part.friction = value;
    }
}

pub(crate) fn set_restitution(part: &mut ObjectPart, value: f32) {
    if (0.0..=1.0).contains(&value) && value != part.restitution {
        part.restitution = value;
    }
}

fn apply_permissions(
    parts: &mut [ObjectPart],
    field: u8,
    set: u8,
    mask: u32,
    god: bool,
    can_change: bool,
) {
    update_part_permissions(&mut parts[0], field, set, mask, god, can_change);
    if field == 1 && god {
        let base = parts[0].base_mask;
        for part in parts.iter_mut() {
            part.base_mask = base;
        }
    }
    adjust_children(parts);
    if field == 1 && god {
        let base = parts[0].base_mask;
        for part in parts.iter_mut() {
            apply_god_inventory(part, base);
        }
    }
}

fn update_part_permissions(
    part: &mut ObjectPart,
    field: u8,
    set_byte: u8,
    mask: u32,
    god: bool,
    can_change: bool,
) {
    if !can_change {
        return;
    }
    let set = set_byte == 1;
    let base_mask = if god { GOD_BASE } else { part.base_mask };
    match field {
        1 => {
            if god {
                part.base_mask = apply_mask(part.base_mask, set, mask);
                apply_god_inventory(part, part.base_mask);
            }
        }
        2 => part.owner_mask = apply_mask(part.owner_mask, set, mask) & base_mask,
        4 => part.group_mask = apply_mask(part.group_mask, set, mask) & base_mask,
        8 => {
            let mut mask = mask;
            if set
                && mask & PERM_EXPORT != 0
                && (part.owner_mask & PERM_EXPORT == 0
                    || part.base_mask & PERM_EXPORT == 0
                    || part.next_owner_mask & PERM_ALL != PERM_ALL)
            {
                mask &= !PERM_EXPORT;
            }
            part.everyone_mask = apply_mask(part.everyone_mask, set, mask) & base_mask;
        }
        16 => {
            if part.everyone_mask & PERM_EXPORT != 0 {
                part.next_owner_mask = PERM_ALL;
            } else {
                part.next_owner_mask = apply_mask(part.next_owner_mask, set, mask) & base_mask;
                if part.next_owner_mask & PERM_COPY == 0 {
                    part.next_owner_mask |= PERM_TRANSFER;
                }
                part.next_owner_mask |= PERM_MOVE;
            }
        }
        _ => {}
    }
}

fn apply_mask(value: u32, set: bool, mask: u32) -> u32 {
    if set { value | mask } else { value & !mask }
}

fn apply_god_inventory(part: &mut ObjectPart, perms: u32) {
    for item in &mut part.items {
        item.current_permissions = perms;
        item.base_permissions = perms;
    }
}

/// `SceneObjectPart.ApplyNextOwnerPermissions` and the inventory fold.
/// `AggregateInnerPerms` does not change these masks.
pub(crate) fn apply_next_owner(parts: &mut [ObjectPart]) {
    for part in parts {
        part.base_mask &= part.next_owner_mask | PERM_EXPORT;
        part.owner_mask &= part.next_owner_mask;
        part.everyone_mask &= part.next_owner_mask | PERM_EXPORT;
        part.group_mask = 0;
        for item in &mut part.items {
            item.current_permissions &= item.next_permissions;
            item.base_permissions &= item.next_permissions;
            item.everyone_permissions &= item.next_permissions;
        }
    }
}

fn adjust_children(parts: &mut [ObjectPart]) {
    let mut new_owner = (PERM_ALL | PERM_EXPORT) & 0xffff_fff0;
    for part in parts.iter() {
        new_owner &= part.base_mask;
    }
    let folded = parts[0].owner_mask & PERM_FOLDED_MASK;
    let root_owner = parts[0].owner_mask;
    let root_group = parts[0].group_mask;
    let root_everyone = parts[0].everyone_mask;
    let root_next = parts[0].next_owner_mask;
    for part in parts.iter_mut().skip(1) {
        part.owner_mask = root_owner & part.base_mask;
        part.group_mask = root_group & part.base_mask;
        part.everyone_mask = root_everyone & part.base_mask;
        part.next_owner_mask = root_next & part.base_mask;
    }
    let lock_mask = !PERM_MOVE;
    let lock_bit = parts[0].owner_mask & PERM_MOVE;
    parts[0].owner_mask = (parts[0].owner_mask & lock_bit) | ((new_owner | folded) & lock_mask);
}

/// Visible update flags for one recipient. Inventory landmarks are skipped.
#[cfg_attr(not(test), allow(dead_code))]
pub(crate) fn visible_flags(root: &ObjectPart, children: &[ObjectPart], agent: uuid::Uuid) -> u32 {
    use crate::client_flags::{
        LinksetPermissions, PartPermissions, PermissionMode, ViewerPermissions,
    };
    let object_flags = effective_object_flags(root);
    let linkset = LinksetPermissions::from_parts(root, children);
    PartPermissions::new(root.into(), linkset, false).viewer_flags(
        object_flags,
        ViewerPermissions {
            agent,
            is_god: false,
            mode: PermissionMode::Enforce,
            membership: None,
            friend_grant_from: None,
        },
    )
}

/// `SceneObjectPart.GetEffectiveObjectFlags` (`SceneObjectPart.cs` 2645-2651):
/// the part's stored word beside the empty-inventory bit, which is what
/// `llGetStatus`'s three flag arms read - the word at `LSLSystemAPI.cs` 2521 and
/// the three arms at 2525, 2527 and 2529, Q469. The pin ORs `m_localFlags` in
/// beside `m_flags` at 2647; the field is declared at 561 and filled by
/// `aggregateScriptEvents` at 5483 with exactly three bits - `Touch` at 5470,
/// `Money` at 5475 and `AllowInventoryDrop` at 5480 - and none of the three is
/// one of the bits the getter's arms read, so no recorded answer moves. The
/// stored word stands alone here and
/// [D-Q469-the-effective-flags-word-omits-m-local-flags](../../../docs/decisions/D-Q469-the-effective-flags-word-omits-m-local-flags.md)
/// records the omission and the readers of the word that would feel it.
pub(crate) fn effective_object_flags(part: &ObjectPart) -> u32 {
    let mut flags = part.flags;
    if part.items.is_empty() {
        // PrimFlags.InventoryEmpty
        flags |= 0x800;
    }
    flags
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_god_base_copy_does_not_schedule_a_child_whose_four_masks_stay() {
        // The administrator base case, extended to a child that already holds
        // the four masks `ClonePermissions` will write. Only the child's base
        // mask changes. Pin9 steps the root by two and the child by zero.
        let mut root = crate::xml::blank_part();
        root.local_id = 10;
        root.base_mask = 647_168;
        root.owner_mask = 647_168;
        root.next_owner_mask = 532_480;
        let mut child = root.clone();
        child.local_id = 11;
        child.uuid = uuid::Uuid::from_u128(11);
        child.owner_mask = 581_632;
        let mut parts = vec![root, child];
        let child_before = parts[1].clone();
        let effect = apply_group(
            &mut parts,
            &PrimFlagEdit::Permissions {
                local_id: 10,
                field: 1,
                set: 0,
                mask: 65_536,
                god: true,
                can_change: true,
            },
        );
        assert_eq!(parts[0].base_mask, 581_632);
        assert_eq!(parts[1].base_mask, parts[0].base_mask);
        assert_ne!(parts[1].base_mask, child_before.base_mask);
        assert_eq!(parts[1].owner_mask, child_before.owner_mask);
        assert_eq!(parts[1].group_mask, child_before.group_mask);
        assert_eq!(parts[1].everyone_mask, child_before.everyone_mask);
        assert_eq!(parts[1].next_owner_mask, child_before.next_owner_mask);
        let steps: Vec<u32> = effect.crc_delta.iter().map(|(_, steps)| *steps).collect();
        assert_eq!(steps, vec![2, 0]);
        assert!(effect.full && effect.stored);
    }

    #[test]
    fn volume_detect_forces_phantom_and_leaving_it_clears_phantom() {
        let mut part = crate::xml::blank_part();
        part.local_id = 1;
        update_prim_flags(&mut part, false, false, false, true);
        assert_ne!(part.flags & PHANTOM, 0);
        assert!(part.volume_detect);
        // The pin's getter reads only the JointLP2P bit (SceneObjectPart.cs
        // 310-317), so the set side answers the bit beside the field.
        assert_ne!(part.flags & VOLUME_DETECT, 0);
        update_prim_flags(&mut part, false, false, true, false);
        assert_eq!(part.flags & (PHANTOM | VOLUME_DETECT), 0);
        assert!(!part.volume_detect);
    }

    #[test]
    fn the_volume_detect_write_steps_the_crc_only_for_the_parts_that_change() {
        // Q531's self-review finding: the `ScriptVolumeDetect` arm of
        // `crc_steps` had no test of its own — the frame replay compares
        // the recording's say lines and stored flag bits, and the fixture
        // runner cannot express this edit. The pin's `UpdatePrimFlags`
        // early-returns a part whose four flags all stand
        // (SceneObjectPart.cs 4937-4941), and the group's write ends with
        // the changed parts' `ScheduleFullUpdate` and CRC step (5022-5026):
        // a root's call steps the root and leaves an already-standing child
        // at zero, and a second, no-op write steps nothing. A mutant that
        // steps every part, or only the addressed one, reads differently
        // here.
        let mut root = crate::xml::blank_part();
        root.local_id = 1;
        root.flags = PHYSICS | PHANTOM;
        let mut child = crate::xml::blank_part();
        child.local_id = 2;
        child.uuid = uuid::Uuid::from_u128(2);
        child.flags = PHYSICS | PHANTOM | VOLUME_DETECT;
        child.volume_detect = true;
        let mut parts = vec![root, child];
        let edit = || PrimFlagEdit::ScriptVolumeDetect {
            local_id: 1,
            set_volume: true,
        };
        // The root's call: the group's write reaches every part under the
        // root's three flags. The root turns volume detect on — its phantom
        // already stands — and the child's four all match, so it
        // early-returns and steps nothing.
        let effect = apply_group(&mut parts, &edit());
        let steps: Vec<u32> = effect.crc_delta.iter().map(|(_, steps)| *steps).collect();
        assert_eq!(steps, vec![1, 0]);
        assert_eq!(effect.updated, vec![1]);
        assert_eq!(effect.root, 1);
        assert!(effect.full && effect.stored);
        // The pin reads the JointLP2P bit and nothing else
        // (SceneObjectPart.cs 310-317), so the write's observable is the bit
        // beside the field: a write that set one and not the other would
        // leave the viewer's and the OAR's read wrong while the loose
        // `volume_on` predicate still agreed — the self-review's finding,
        // fixed here and in the frame's test readback.
        assert!(parts[0].volume_detect && parts[0].flags & PHANTOM != 0);
        assert_ne!(parts[0].flags & VOLUME_DETECT, 0);

        // The all-four-flags-standing write: nothing changes, nothing is
        // scheduled, the CRC does not advance.
        let effect = apply_group(&mut parts, &edit());
        let steps: Vec<u32> = effect.crc_delta.iter().map(|(_, steps)| *steps).collect();
        assert_eq!(steps, vec![0, 0]);
        assert!(effect.updated.is_empty());
        assert!(!effect.full && !effect.stored);
        // The no-op re-assert leaves the bit standing, and the field with it.
        assert!(parts[0].volume_detect && parts[0].flags & VOLUME_DETECT != 0);
    }

    #[test]
    fn an_unchanged_extra_physics_block_still_requests_properties() {
        let mut part = crate::xml::blank_part();
        part.local_id = 4;
        part.physics_shape_type = PHYS_PRIM;
        let extra = ExtraPhysics {
            shape_type: PHYS_PRIM,
            density: part.density,
            friction: part.friction,
            restitution: part.restitution,
            gravity_multiplier: part.gravity_modifier,
        };
        let mut parts = [part];
        let effect = apply_group(
            &mut parts,
            &PrimFlagEdit::Flags {
                local_id: 4,
                use_physics: false,
                temporary: false,
                phantom: false,
                extra: Some(extra),
            },
        );
        assert!(!effect.stored);
        assert!(effect.physics);
        assert!(effect.updated.is_empty());
        assert_eq!(effect.root, 4);
    }

    #[test]
    fn an_unchanged_flag_set_is_left_alone() {
        let mut part = crate::xml::blank_part();
        let before = part.clone();
        update_prim_flags(&mut part, false, false, false, false);
        assert_eq!(part, before);
    }

    #[test]
    fn the_prim_flags_fixture_matches_pin9() {
        let path = concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../fixtures/prim-flags/cases.json"
        );
        let text = std::fs::read_to_string(path).expect("prim-flags fixture");
        let digest = sha256_hex(text.as_bytes());
        let recorded = std::fs::read_to_string(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../fixtures/prim-flags/digest.txt"
        ))
        .expect("digest")
        .trim()
        .to_owned();
        assert_eq!(digest, recorded);
        let revision = std::fs::read_to_string(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../fixtures/prim-flags/revision.txt"
        ))
        .expect("revision");
        assert_eq!(revision.trim(), "7dbaf74dd6d4c520d31875b7e37a31fade29323a");
        let cases: Vec<serde_json::Value> = serde_json::from_str(&text).expect("json");
        assert!(cases.len() < 40, "fixture grew past the small-case budget");
        for case in &cases {
            check_case(case);
        }
    }

    fn check_case(case: &serde_json::Value) {
        let name = case["name"].as_str().unwrap_or("?");
        let mut parts = case["before"]
            .as_array()
            .expect(name)
            .iter()
            .map(part_from)
            .collect::<Vec<_>>();
        let edit = edit_from(&case["edit"]);
        let effect = apply_group(&mut parts, &edit);
        let after = case["after"].as_array().expect(name);
        assert_eq!(parts.len(), after.len(), "{name}");
        for (part, expected) in parts.iter().zip(after) {
            assert_part(name, part, expected);
        }
        assert_eq!(
            effect.stored,
            case["stored"].as_bool().unwrap_or(false),
            "{name}"
        );
        if let Some(broadcast) = case.get("broadcast").and_then(|value| value.as_bool()) {
            assert_eq!(effect.full, broadcast, "{name}");
        } else if case["edit"]
            .get("extra")
            .is_some_and(|extra| !extra.is_null() && json_u8(&extra["shape_type"]) != PHYS_INVALID)
        {
            let before = case["before"].as_array().expect(name);
            let scalars = parts.iter().zip(before).any(|(part, previous)| {
                part.density.to_bits() != json_u32(&previous["density_bits"])
                    || part.gravity_modifier.to_bits() != json_u32(&previous["gravity_bits"])
                    || part.friction.to_bits() != json_u32(&previous["friction_bits"])
                    || part.restitution.to_bits() != json_u32(&previous["restitution_bits"])
            });
            assert_eq!(effect.full, scalars, "{name}");
        } else {
            assert_eq!(effect.full, effect.stored, "{name}");
        }
        if let Some(delta) = case.get("crc_delta").and_then(|value| value.as_array()) {
            let got: Vec<u64> = effect
                .crc_delta
                .iter()
                .map(|(_, steps)| u64::from(*steps))
                .collect();
            let expect: Vec<u64> = delta
                .iter()
                .map(|value| value.as_u64().unwrap_or(u64::MAX))
                .collect();
            assert_eq!(got, expect, "{name}");
        }
        match case["edit"]["kind"].as_str() {
            Some("permissions") => {
                assert!(effect.root_always && effect.properties, "{name}");
                assert!(!effect.physics, "{name}");
            }
            Some("flags") => {
                let valid = case["edit"].get("extra").is_some_and(|extra| {
                    !extra.is_null() && json_u8(&extra["shape_type"]) != PHYS_INVALID
                });
                assert_eq!(effect.physics, valid, "{name}");
                assert!(!effect.root_always && !effect.properties, "{name}");
            }
            // `AdjustChildPrimPermissions` schedules through `crc_delta`
            // alone: no root-always offer flag, no physics, no properties.
            Some("transfer") | Some("adjust") => {
                assert!(
                    !effect.root_always && !effect.physics && !effect.properties,
                    "{name}"
                );
            }
            other => panic!("{name} kind {other:?}"),
        }
        if let Some(cachable) = case.get("viewer_cachable").and_then(|v| v.as_bool()) {
            let root = &parts[0];
            let view = crate::viewer_cache::CacheView {
                backup: true,
                temporary: root.flags & TEMPORARY_ON_REZ != 0,
                in_transit: false,
                physical: root.flags & PHYSICS != 0,
                selected: false,
                attachment: false,
                mesh: false,
                keyframe: false,
                changed: 0,
            };
            let now = crate::viewer_cache::CACHE_CLEAR_TICKS.saturating_add(1);
            assert_eq!(view.cachable_at(now), cachable, "{name} cache");
        }
        if case.get("owner_flags").is_some() {
            let owner = parts[0].owner_id;
            let stranger = uuid::Uuid::from_u128(0x211);
            let (root, children) = parts.split_first().expect(name);
            assert_eq!(
                visible_flags(root, children, owner),
                json_u32(&case["owner_flags"]),
                "{name} owner flags"
            );
            assert_eq!(
                visible_flags(root, children, stranger),
                json_u32(&case["stranger_flags"]),
                "{name} stranger flags"
            );
        }
    }

    fn assert_part(name: &str, part: &ObjectPart, expected: &serde_json::Value) {
        assert_eq!(part.flags, json_u32(&expected["flags"]), "{name} flags");
        assert_eq!(
            part.volume_detect,
            expected["volume_detect"].as_bool().unwrap_or(false),
            "{name} volume"
        );
        assert_eq!(
            part.physics_shape_type,
            json_u8(&expected["physics_shape_type"]),
            "{name} shape"
        );
        assert_eq!(
            part.density.to_bits(),
            json_u32(&expected["density_bits"]),
            "{name} density"
        );
        assert_eq!(
            part.friction.to_bits(),
            json_u32(&expected["friction_bits"]),
            "{name} friction"
        );
        assert_eq!(
            part.restitution.to_bits(),
            json_u32(&expected["restitution_bits"]),
            "{name} restitution"
        );
        assert_eq!(
            part.gravity_modifier.to_bits(),
            json_u32(&expected["gravity_bits"]),
            "{name} gravity"
        );
        assert_eq!(
            part.base_mask,
            json_u32(&expected["base_mask"]),
            "{name} base"
        );
        assert_eq!(
            part.owner_mask,
            json_u32(&expected["owner_mask"]),
            "{name} owner"
        );
        assert_eq!(
            part.group_mask,
            json_u32(&expected["group_mask"]),
            "{name} group"
        );
        assert_eq!(
            part.everyone_mask,
            json_u32(&expected["everyone_mask"]),
            "{name} everyone"
        );
        assert_eq!(
            part.next_owner_mask,
            json_u32(&expected["next_owner_mask"]),
            "{name} next"
        );
        let items = expected["items"]
            .as_array()
            .map(Vec::as_slice)
            .unwrap_or(&[]);
        assert_eq!(part.items.len(), items.len(), "{name} items");
        for (item, expected) in part.items.iter().zip(items) {
            assert_eq!(item.inv_type, json_i32(&expected["inv_type"]), "{name} inv");
            assert_eq!(
                item.current_permissions,
                json_u32(&expected["current"]),
                "{name} current"
            );
            assert_eq!(
                item.base_permissions,
                json_u32(&expected["base"]),
                "{name} base item"
            );
            assert_eq!(
                item.next_permissions,
                json_u32(&expected["next"]),
                "{name} next item"
            );
            assert_eq!(
                item.everyone_permissions,
                json_u32(&expected["everyone"]),
                "{name} everyone item"
            );
            assert_eq!(
                item.group_permissions,
                json_u32(&expected["group"]),
                "{name} group item"
            );
        }
    }

    fn part_from(value: &serde_json::Value) -> ObjectPart {
        let mut part = crate::xml::blank_part();
        part.local_id = json_u32(&value["local_id"]);
        part.uuid = uuid::Uuid::from_u128(u128::from(part.local_id.max(1)));
        part.owner_id = uuid::Uuid::from_u128(0x210);
        part.flags = json_u32(&value["flags"]);
        part.volume_detect = value["volume_detect"].as_bool().unwrap_or(false);
        part.physics_shape_type = json_u8(&value["physics_shape_type"]);
        part.density = f32::from_bits(json_u32(&value["density_bits"]));
        part.friction = f32::from_bits(json_u32(&value["friction_bits"]));
        part.restitution = f32::from_bits(json_u32(&value["restitution_bits"]));
        part.gravity_modifier = f32::from_bits(json_u32(&value["gravity_bits"]));
        part.base_mask = json_u32(&value["base_mask"]);
        part.owner_mask = json_u32(&value["owner_mask"]);
        part.group_mask = json_u32(&value["group_mask"]);
        part.everyone_mask = json_u32(&value["everyone_mask"]);
        part.next_owner_mask = json_u32(&value["next_owner_mask"]);
        part.creation_date = json_i32(&value["creation_date"]);
        part.inventory_serial = value
            .get("inventory_serial")
            .and_then(|v| if v.is_null() { None } else { Some(json_u32(v)) });
        let sculpt = json_u8(&value["sculpt_type"]);
        if sculpt != 0 {
            part.shape.extra_params = sculpt_blob(sculpt);
        }
        if let Some(items) = value["items"].as_array() {
            part.items = items.iter().map(item_from).collect();
        }
        part
    }

    fn item_from(value: &serde_json::Value) -> crate::objects::InventoryItem {
        crate::objects::InventoryItem {
            item_id: uuid::Uuid::from_u128(9),
            parent_part_id: uuid::Uuid::nil(),
            asset_id: uuid::Uuid::nil(),
            parent_id: uuid::Uuid::nil(),
            inv_type: json_i32(&value["inv_type"]),
            asset_type: 7,
            name: "item".to_owned(),
            description: String::new(),
            creation_date: 0,
            creator_id: String::new(),
            xml_creator_data: None,
            owner_id: uuid::Uuid::from_u128(0x210),
            last_owner_id: uuid::Uuid::nil(),
            group_id: uuid::Uuid::nil(),
            next_permissions: json_u32(&value["next"]),
            current_permissions: json_u32(&value["current"]),
            base_permissions: json_u32(&value["base"]),
            everyone_permissions: json_u32(&value["everyone"]),
            group_permissions: json_u32(&value["group"]),
            flags: 0,
            experience_id: uuid::Uuid::nil(),
            running: true,
            perms_granter: uuid::Uuid::nil(),
            perms_mask: 0,
            owner_changed: false,
        }
    }

    fn sculpt_blob(sculpt_type: u8) -> Vec<u8> {
        let mut data = vec![1, 0x30, 0, 17, 0, 0, 0];
        data.extend_from_slice(&[0; 16]);
        data.push(sculpt_type);
        data
    }

    fn edit_from(value: &serde_json::Value) -> PrimFlagEdit {
        let local_id = json_u32(&value["local_id"]);
        if value["kind"].as_str() == Some("transfer") {
            return PrimFlagEdit::Transfer { local_id };
        }
        if value["kind"].as_str() == Some("adjust") {
            return PrimFlagEdit::Adjust { local_id };
        }
        if value["kind"].as_str() == Some("permissions") {
            return PrimFlagEdit::Permissions {
                local_id,
                field: json_u8(&value["field"]),
                set: json_u8(&value["set"]),
                mask: json_u32(&value["mask"]),
                god: value["god"].as_bool().unwrap_or(false),
                can_change: value["can_change"].as_bool().unwrap_or(false),
            };
        }
        PrimFlagEdit::Flags {
            local_id,
            use_physics: value["physics"].as_bool().unwrap_or(false),
            temporary: value["temporary"].as_bool().unwrap_or(false),
            phantom: value["phantom"].as_bool().unwrap_or(false),
            extra: value.get("extra").and_then(|extra| {
                if extra.is_null() {
                    None
                } else {
                    Some(ExtraPhysics {
                        shape_type: json_u8(&extra["shape_type"]),
                        density: f32::from_bits(json_u32(&extra["density_bits"])),
                        friction: f32::from_bits(json_u32(&extra["friction_bits"])),
                        restitution: f32::from_bits(json_u32(&extra["restitution_bits"])),
                        gravity_multiplier: f32::from_bits(json_u32(&extra["gravity_bits"])),
                    })
                }
            }),
        }
    }

    fn json_u32(value: &serde_json::Value) -> u32 {
        value.as_u64().unwrap_or(0) as u32
    }

    fn json_i32(value: &serde_json::Value) -> i32 {
        value.as_i64().unwrap_or(0) as i32
    }

    fn json_u8(value: &serde_json::Value) -> u8 {
        json_u32(value) as u8
    }

    fn sha256_hex(bytes: &[u8]) -> String {
        use sha2::{Digest, Sha256};
        Sha256::digest(bytes)
            .iter()
            .map(|byte| format!("{byte:02x}"))
            .collect()
    }
}
