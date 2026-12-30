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
//     (FindNextAvailableSitTarget 3438-3481, SendSitResponse 3483-3565
//      including the engine seat height 3500-3501 and 3516, StandUp's stand
//      pose 3358-3414, the zero-height default of AddToPhysicalScene
//      5540-5542, HandleAgentSit's explicit-target seat pose 3817-3919, the
//      seated AbsolutePosition getter 786-822, SIT_TARGET_ADJUSTMENT 181 and
//      ScriptedSitOnlyRefusesManualSit 3636-3647)
//   Source/OpenSim.Framework/AvatarAppearance.cs
//     (SetSize 488-514 with AVBOXAJUST 44 and AVBOXMINZ 48: the avatar box
//      the physics actor carries as its Size)
//   OpenSim-NGC/OpenSim-Tranquillity @ 7dbaf74dd6d4c520d31875b7e37a31fade29323a
// Ferroan changes: Copyright (c) 2026 Ferroan contributors,
// SPDX-License-Identifier: MIT

//! The seat maths of the viewer-facing sit pipeline (Q198a).
//!
//! The frame owns the seat state and the packets; this module is the pure
//! part of `ScenePresence`'s sit path that does not touch a client or a
//! physics scene:
//!
//! - [`scripted_sit_only_refuses_manual_sit`] is
//!   `ScriptedSitOnlyRefusesManualSit` (3636-3647): the linkset half of the
//!   `PRIM_SCRIPTED_SIT_ONLY` refusal, which a sit target on an unflagged
//!   part cancels for the whole linkset.
//! - [`find_next_available_sit_target`] is `FindNextAvailableSitTarget`
//!   (3438-3481): the clicked part when its own sit target is free, else the
//!   lowest-link-number part of the linkset with a free target, else the
//!   clicked part.
//! - [`sit_response_values`] is the composition `SendSitResponse` (3483-3565)
//!   writes into the `AvatarSitResponse`: the explicit-target branch takes the
//!   part's sit target, the engine branch keeps the viewer's offset, and a
//!   child composes through its own rotation and offset before the root's.
//! - [`seat_pose`] is `HandleAgentSit`'s explicit-target pose (3817-3910):
//!   the legacy and non-legacy sit offsets, the `SIT_TARGET_ADJUSTMENT` and
//!   the root/child composition. The engine branch's
//!   `m_pos -= part.GroupPosition` (3919) is the frame's.
//! - [`seated_world_position`] is the seated `AbsolutePosition` getter
//!   (786-822): the root's position plus the seat offset rotated by the
//!   root's rotation.
//! - [`sit_seat_height`] is the engine branch's `m_sitAvatarHeight`
//!   (3500-3501): half the Z of the avatar box the factory gives the physics
//!   actor, computed here from the stored appearance height because the
//!   stand-in avatar carries no physics actor.
//! - [`stand_pose`] is `StandUp`'s pose (3358-3414): the position and rotation
//!   a stand leaves the presence with, off the seat's group-relative position
//!   or the sit target's world position. Q199b moved it out of the frame's
//!   NPC stand route so all three of Ferroan's stand routes run this one
//!   computation, and the stand a viewer asks for now has a pose at all.
//!
//! The engine branch's Jolt `SitAvatar` dispatch has no Ferroan host: it is
//! reserved for P3.78 and P3.79 (Q173 reserved it in `sit_ray.rs` 76-81), so
//! the frame answers `PhysicsSit` with the base `PhysicsScene.SitAvatar`'s 0
//! (`PhysicsScene.cs` 380-383) and the position fallback runs — as it does in
//! the pin's BasicPhysics run, which BasicPhysics also leaves unspecialised.

use uuid::Uuid;

use crate::obb::{quat_mul, rotate_vec};
use crate::objects::ObjectPart;

/// `ScenePresence.SIT_TARGET_ADJUSTMENT` (181): the seat pose sits this far
/// above the sit target along the target's up axis.
pub const SIT_TARGET_ADJUSTMENT: [f32; 3] = [0.0, 0.0, 0.4];

/// One avatar's seat on an object: `ScenePresence.ParentPart`, `ParentID` and
/// the seat offset `HandleAgentSit` writes into `m_pos`.
///
/// The seated rotation is not kept here: the frame writes it into the
/// presence's pose so every reader (the avatar block, the camera, the logout
/// report) sees it, and the avatar block's zeroing rule keeps the full
/// rotation while the avatar sits on an object.
///
/// What the pose carries is the pin's `m_bodyRot` (3775), not the seat part's
/// own world rotation. `ScenePresence.GetWorldRotation` (1062-1073) composes
/// the seat's `GetWorldRotation` with `Rotation` for a seated presence, and
/// Q468's push reads that product and not the pose alone — so a seat composed
/// here twice into the pose would be composed twice more there. On a child
/// seat the pin's `RotationOffset` does enter twice, once through
/// `GetWorldRotation` and once through the 3757 composition `m_bodyRot`
/// carries, and the product the push forms is the same one the pin forms.
#[derive(Clone, Debug, PartialEq)]
pub struct ObjectSeat {
    /// The seated part's full UUID (`ParentPart.UUID`), which the
    /// "already sitting here" check (`HandleAgentRequestSit` 3587) compares
    /// the clicked target against.
    pub part: Uuid,
    /// The root's local id, which `CreateAvatarUpdateBlock` writes as the
    /// block's parent (`parentPart.ParentGroup.LocalId`, 7537-7541).
    pub root_local: u32,
    /// `OffsetPosition` (`m_pos`): the group-relative seat offset an explicit
    /// target writes (`HandleAgentSit` 3910), the world-minus-group position
    /// the engine fallback writes (3919). The avatar block sends this; the
    /// pose keeps the world position [`seated_world_position`] derives from it.
    pub offset: [f32; 3],
}

/// One part as `FindNextAvailableSitTarget` reads it: the part and whether
/// its sit target is already held by another avatar
/// (`SceneObjectPart.SitTargetAvatar` nonzero).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SitPart<'a> {
    pub part: &'a ObjectPart,
    pub claimed: bool,
}

impl SitPart<'_> {
    /// `IsSitTargetSet && SitTargetAvatar.IsZero() && SitActiveRange >= 0`
    /// (3445 and 3463): a sit target this avatar could take.
    fn available(&self) -> bool {
        self.part.sit_target_active && !self.claimed && self.part.sit_active_range >= 0.0
    }
}

/// `ScenePresence.ScriptedSitOnlyRefusesManualSit` (3636-3647): the
/// linkset half of the `PRIM_SCRIPTED_SIT_ONLY` refusal.
///
/// SL: "If any prim in a linkset has PRIM_SCRIPTED_SIT_ONLY set and no other
/// prim in the linkset has a sit target then an avatar cannot manually sit on
/// the object." The walk is the pin's: a flagged part sets the answer and is
/// not exempted by its own sit target, while the first *unflagged* part that
/// has one ends the walk with `false`, so a sit target anywhere on an
/// unflagged part returns the whole linkset.
///
/// `parts` is the group's parts, root first, as `SceneObjectGroup.Parts`
/// reads it. `sit_target_active` stands in for `IsSitTargetSet`
/// (`SceneObjectPart.cs` 159-171), as [`SitPart::available`] reads it.
pub fn scripted_sit_only_refuses_manual_sit(parts: &[ObjectPart]) -> bool {
    let mut any_scripted_sit_only = false;
    for part in parts {
        if part.scripted_sit_only {
            any_scripted_sit_only = true;
        } else if part.sit_target_active {
            return false;
        }
    }
    any_scripted_sit_only
}

/// `ScenePresence.FindNextAvailableSitTarget` (3438-3481).
///
/// `parts` is the clicked part's linkset, root first, as
/// `SceneObjectGroup.Parts` reads it; `target` is the clicked part's index in
/// it. `manual` is true for a viewer's `AgentRequestSit` and false for a
/// script's `llSitOnLink`: a manual sit skips parts flagged
/// `PRIM_SCRIPTED_SIT_ONLY` (3459-3461).
///
/// The clicked part wins when its own target is free. Otherwise the scan
/// returns the first available part whose `LinkNum` is below 2 at once, else
/// the available part with the lowest `LinkNum`, else the clicked part.
pub fn find_next_available_sit_target<'a>(
    parts: &'a [SitPart<'a>],
    target: usize,
    manual: bool,
) -> Option<&'a SitPart<'a>> {
    let clicked = parts.get(target)?;
    if clicked.available() {
        return Some(clicked);
    }
    if parts.len() < 2 {
        return Some(clicked);
    }
    let mut lowest: Option<&SitPart<'a>> = None;
    for part in parts {
        if manual && part.part.scripted_sit_only {
            continue;
        }
        if !part.available() {
            continue;
        }
        match lowest {
            None => {
                if part.part.link_num < 2 {
                    return Some(part);
                }
                lowest = Some(part);
            }
            Some(current) => {
                if current.part.link_num > part.part.link_num {
                    lowest = Some(part);
                }
            }
        }
    }
    Some(lowest.unwrap_or(clicked))
}

/// The values `SendSitResponse` (3483-3565) writes into the viewer's
/// `AvatarSitResponse` for one seat.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SitResponseValues {
    /// `SitTransform.SitPosition`: the seat offset the viewer composes with
    /// the object. The explicit branch writes the part's sit target; the
    /// engine branch keeps the offset the viewer asked for.
    pub position: [f32; 3],
    /// `SitTransform.SitRotation`: the seat rotation, composed through the
    /// part and then the root.
    pub rotation: [f32; 4],
    /// `SitTransform.CameraAtOffset`.
    pub camera_at: [f32; 3],
    /// `SitTransform.CameraEyeOffset`.
    pub camera_eye: [f32; 3],
    /// `SitTransform.ForceMouselook`.
    pub force_mouselook: bool,
}

/// The seat composition of `SendSitResponse` (3530-3555).
///
/// `explicit` selects the branch: true takes the part's sit target as the
/// offset and orientation (3503-3506), false keeps the offset and orientation
/// the caller passed (the engine branch, whose position fallback the frame
/// applies). `root` is the part's linkset root, whose rotation is applied to
/// the orientation last (3555) and whose camera offsets stand in for a child
/// whose own are both zero (3541-3546).
pub fn sit_response_values(
    part: &ObjectPart,
    root: &ObjectPart,
    explicit: bool,
    offset: [f32; 3],
    orientation: [f32; 4],
) -> SitResponseValues {
    let mut offset = offset;
    let mut orientation = orientation;
    let mut camera_at = part.camera_at;
    let mut camera_eye = part.camera_eye;
    if explicit {
        offset = part.sit_target_position;
        orientation = part.sit_target_rotation;
    }
    if part.parent_id != 0 {
        orientation = quat_mul(part.rotation, orientation);
        offset = rotate_vec(offset, part.rotation);
        for axis in 0..3 {
            offset[axis] += part.offset[axis];
        }
        if camera_at == [0.0; 3] && camera_eye == [0.0; 3] {
            camera_at = root.camera_at;
            camera_eye = root.camera_eye;
        } else {
            camera_at = rotate_vec(camera_at, part.rotation);
            for axis in 0..3 {
                camera_at[axis] += part.offset[axis];
            }
            camera_eye = rotate_vec(camera_eye, part.rotation);
            for axis in 0..3 {
                camera_eye[axis] += part.offset[axis];
            }
        }
    }
    orientation = quat_mul(root.rotation, orientation);
    SitResponseValues {
        position: offset,
        rotation: orientation,
        camera_at,
        camera_eye,
        force_mouselook: part.force_mouselook,
    }
}

/// `HandleAgentSit`'s explicit-target seat pose (3817-3910): the seat offset
/// (`m_pos`) and rotation the avatar takes on a part whose sit target it
/// claimed.
///
/// `legacy` is `ScenePresence.LegacySitOffsets` (182, read from the scene at
/// 1205): the legacy branch lifts the seat by a fixed 0.05 along the target's
/// up axis (3835-3867), the other by the avatar's height times 0.02638 after
/// normalising the target (3868-3897). `avatar_height` is
/// `Appearance.AvatarHeight` for the non-legacy branch.
///
/// A root keeps the target's rotation as it is; a child composes its own
/// rotation into the position and the rotation (3899-3908), and both add the
/// part's offset (3910).
pub fn seat_pose(part: &ObjectPart, legacy: bool, avatar_height: f32) -> ([f32; 3], [f32; 4]) {
    let target = part.sit_target_rotation;
    let mut new_pos;
    let new_rot;
    if legacy {
        let (tx, ty, tz, tw) = (target[0], target[1], target[2], target[3]);
        let m1 = tx * tx + ty * ty;
        let m2 = tz * tz + tw * tw;
        let x = 2.0 * (tx * tz + ty * tw);
        let y = 2.0 * (-tx * tw + ty * tz);
        let z = m2 - m1;
        let m = m1 + m2;
        // 3852-3861: the empirical 0.05, divided by the squared norm unless
        // the norm rounded off to zero.
        let mut lift = 0.05f32;
        if m > 0.000001f32 {
            lift /= m;
        }
        new_pos = [
            part.sit_target_position[0] - x * lift + SIT_TARGET_ADJUSTMENT[0],
            part.sit_target_position[1] - y * lift + SIT_TARGET_ADJUSTMENT[1],
            part.sit_target_position[2] - z * lift + SIT_TARGET_ADJUSTMENT[2],
        ];
    } else {
        let mut r = target;
        let m = r[0] * r[0] + r[1] * r[1] + r[2] * r[2] + r[3] * r[3];
        if (1.0f32 - m).abs() > 0.000001f32 {
            if m != 0.0f32 {
                let scale = 1.0f32 / m.sqrt();
                r[0] *= scale;
                r[1] *= scale;
                r[2] *= scale;
                r[3] *= scale;
            } else {
                r = [0.0, 0.0, 0.0, 1.0];
            }
        }
        let x = 2.0 * (r[0] * r[2] + r[1] * r[3]);
        let y = 2.0 * (-r[0] * r[3] + r[1] * r[2]);
        let z = -r[0] * r[0] - r[1] * r[1] + r[2] * r[2] + r[3] * r[3];
        // 3895: `up * Appearance.AvatarHeight * 0.02638f`, whose C# association
        // is left to right — per component `(up * height) * 0.02638` — so the
        // height is not hoisted into one lift factor: `x * (height * 0.02638)`
        // rounds differently on the inexact up axes, one ulp on the 40-degree
        // tilt at the default height, which is the case
        // `fixtures/sit-pose/poses.txt` records (Q198). The height itself is
        // read through the same guard the engine seat uses (D210): a
        // non-finite height would otherwise put a NaN into `new_pos`, and this
        // offset is what the seated getter and the camera derive from.
        let height = seated_avatar_height(avatar_height);
        new_pos = [
            part.sit_target_position[0] + x * height * 0.02638f32 + SIT_TARGET_ADJUSTMENT[0],
            part.sit_target_position[1] + y * height * 0.02638f32 + SIT_TARGET_ADJUSTMENT[1],
            part.sit_target_position[2] + z * height * 0.02638f32 + SIT_TARGET_ADJUSTMENT[2],
        ];
    }
    if part.parent_id != 0 {
        new_pos = rotate_vec(new_pos, part.rotation);
        new_rot = quat_mul(part.rotation, target);
    } else {
        new_rot = target;
    }
    for axis in 0..3 {
        new_pos[axis] += part.offset[axis];
    }
    (new_pos, new_rot)
}

/// The seated `AbsolutePosition` getter (786-822): the root's position plus
/// the seat offset rotated by the root's rotation. A root's
/// `GetWorldRotation` is its own `RotationOffset`, which Ferroan stores as
/// `rotation`.
pub fn seated_world_position(root: &ObjectPart, offset: [f32; 3]) -> [f32; 3] {
    seated_world_position_terms(root.group_position, root.rotation, offset)
}

/// The same getter on the root's own two figures, for a caller that holds them
/// from the store rather than from an [`ObjectPart`]: the group's region
/// position (`ParentGroup.AbsolutePosition`, `SceneObjectGroup.cs` 931-934) and
/// the root's `RotationOffset` (812-819), which
/// [`crate::stored_scene::SitFacts`] carries as `group_absolute` and
/// `root_rotation`. Q479's `llUnSit` reads the getter this way, on the seat the
/// land lookup names, so a moved or turned seat moves the point with it.
pub fn seated_world_position_terms(
    group_position: [f32; 3],
    root_rotation: [f32; 4],
    offset: [f32; 3],
) -> [f32; 3] {
    let turned = rotate_vec(offset, root_rotation);
    [
        group_position[0] + turned[0],
        group_position[1] + turned[1],
        group_position[2] + turned[2],
    ]
}

/// `AvatarAppearance`'s default height: `ScenePresence.AddToPhysicalScene`
/// (5540-5542) sets a zero stored height to 1.9 before the actor is made, and
/// `AvatarWire::standing` keeps the same default.
const DEFAULT_AVATAR_HEIGHT: f32 = 1.9;
/// `AvatarAppearance.AVBOXAJUST` (44): the box is the height plus 0.2 (506).
const AVATAR_BOX_ADJUST: f32 = 0.2;
/// `AvatarAppearance.AVBOXMINZ` (48): the box Z floors at 1.2 (511-512).
const AVATAR_BOX_MIN_Z: f32 = 1.2;

/// `ScenePresence.AddToPhysicalScene`'s zero default (5540-5542), applied once:
/// a stored `Appearance.AvatarHeight` of exactly zero becomes 1.9 before the
/// actor is made, and Ferroan's stand-in avatar carries no actor to take it for
/// it. The pin's test is `== 0` and not `<= 0`, so a negative height is not
/// substituted and reaches 3408's `> 0` as itself; a non-finite one is not
/// substituted either, and D210 records the pin carrying it through.
///
/// Every consumer of the inbound height reads it through here, or through
/// [`seated_avatar_height`] which adds D210's non-finite divergence on top: the
/// engine seat (3500-3501), the explicit target's lift (3895) and, since Q199b,
/// the stand's appearance-height arm (3408-3409). D210's own words are that the
/// guard covers the consumers of that height and not one of them; a consumer
/// left off reads one avatar's height two ways, and Q199b's self-review found
/// exactly that at the stand.
pub(crate) fn arrival_avatar_height(avatar_height: f32) -> f32 {
    if avatar_height == 0.0 {
        DEFAULT_AVATAR_HEIGHT
    } else {
        avatar_height
    }
}

/// The inbound appearance height both seat consumers read, with the pin's own
/// default and D210's divergence applied once, so the engine seat and the
/// explicit target's lift cannot disagree about a malformed float.
///
/// A zero height takes the 1.9 default because the pin takes it, through
/// [`arrival_avatar_height`]: `ScenePresence.AddToPhysicalScene` sets a zero
/// stored `Appearance.AvatarHeight` to 1.9 (5540-5542) before the actor is made,
/// and Ferroan's stand-in avatar carries no actor to take it for it. A height
/// that is not finite also takes it, where the pin would carry a NaN into the
/// position because both clamp comparisons at 499-503 are false for NaN (D210).
/// That second half is this pair's own and not the pin's, so the stand's 3408
/// does not take it: `> 0` is false for a non-finite height there as well, and
/// 3411's 0.9 is the pin's own answer for it.
///
/// The same value reaches both seats: the engine branch through
/// `PhysicsActor.Size.Z * 0.5` (3500-3501) and the explicit target's through
/// `up * Appearance.AvatarHeight * 0.02638f` (3895). Guarding one and not the
/// other left a non-finite height seating an explicit-target sit at a NaN
/// position, which is the propagation D210 records the guard as preventing.
fn seated_avatar_height(avatar_height: f32) -> f32 {
    if !avatar_height.is_finite() {
        return DEFAULT_AVATAR_HEIGHT;
    }
    arrival_avatar_height(avatar_height)
}

/// The engine branch's seat height, `ScenePresence.SendSitResponse`'s
/// `m_sitAvatarHeight = PhysicsActor.Size.Z * 0.5` (3500-3501), the Z the
/// fallback adds to the sit point (3516).
///
/// The actor's `Size` is the avatar box `AddToPhysicalScene` passes to
/// `scene.AddAvatar` (5550-5552): `Appearance.AvatarBoxSize`. BasicPhysics
/// keeps that box as the actor's `Size` verbatim (`BasicPhysicsActor.cs`
/// 34-39, 111). `AvatarAppearance.SetSize` (488-514) builds the box from the
/// stored height: it clamps the height to 0.1..32 (499-503), adds `AVBOXAJUST`
/// 0.2 (506) and floors the box at `AVBOXMINZ` 1.2 (511-512), so the default
/// 1.9 avatar's box is 2.1 and its engine seat sits 1.05 above the fallback
/// point — not the 2.0 field default (370), which the pin only keeps while no
/// actor exists.
///
/// The stand-in avatar carries no physics actor, so Ferroan computes the box
/// the actor would carry from the stored appearance height
/// (`AvatarLook.height` is `AvatarAppearance.AvatarHeight`). A height of zero
/// takes the 1.9 default the pin takes (5540-5542); a height that is not
/// finite also takes it, where the pin would carry a NaN into the position
/// because both clamp comparisons at 499-503 are false for NaN (D210).
pub fn sit_seat_height(avatar_height: f32) -> f32 {
    let height = seated_avatar_height(avatar_height);
    // 499-503: SetSize clamps the height to 0.1..32.
    let height = height.clamp(0.1, 32.0);
    // 506, 511-512: the box adds AVBOXAJUST and floors at AVBOXMINZ.
    let box_z = (height + AVATAR_BOX_ADJUST).max(AVATAR_BOX_MIN_Z);
    // 3500-3501: m_sitAvatarHeight = PhysicsActor.Size.Z * 0.5.
    box_z * 0.5
}

/// The avatar box `AddToPhysicalScene` passes to `AddAvatar`
/// (`ScenePresence.cs` 5550-5552): `Appearance.AvatarBoxSize`, built by
/// `AvatarAppearance.SetSize` (488-514) from the stored height. The width and
/// depth are the appearance's 0.45 and 0.6; the box Z clamps the height to
/// 0.1..32 (499-503), adds `AVBOXAJUST` 0.2 (506) and floors at `AVBOXMINZ`
/// 1.2 (511-512). `JoltCharacter`'s constructor (108) computes
/// `_mass = MassFor(size)` over that box, so the actor's mass varies with the
/// wearer's stored height.
///
/// A zero height takes the 1.9 default the pin takes (5540-5542); a non-finite
/// height also takes it (D210). The default 1.9 produces the box
/// `[0.45, 0.6, 2.1]` which is [`ferroan_physics::DEFAULT_AVATAR_SIZE`].
pub(crate) fn avatar_box_for_height(stored_height: f32) -> [f32; 3] {
    let height = seated_avatar_height(stored_height);
    // 499-503: SetSize clamps the height to 0.1..32.
    let height = height.clamp(0.1, 32.0);
    // 506, 511-512: the box adds AVBOXAJUST and floors at AVBOXMINZ.
    let box_z = (height + AVATAR_BOX_ADJUST).max(AVATAR_BOX_MIN_Z);
    // Width and depth are the appearance's defaults; AvatarLook stores only Z.
    [0.45, 0.6, box_z]
}

/// The 0.65 m a stand steps along the yaw of the new body rotation, and the
/// 0.1 it adds to half the sit height (`ScenePresence.cs` 3386).
const STAND_STEP_FORWARD: f32 = 0.65;
const STAND_LIFT: f32 = 0.1;
/// The 0.9 the sit-target stand path lifts by when the appearance carries no
/// height (`ScenePresence.cs` 3411).
const STAND_NO_HEIGHT_LIFT: f32 = 0.9;

/// `StandUp`'s yaw-only rotation with its Z and W normalised
/// (`ScenePresence.cs` 3373-3385 and 3393-3405, the same dance on both paths):
/// the (0, 0, Z, W) pair scaled by `1 / sqrt(W² + Z²)` while that is above zero,
/// and (0, 0, 0, 1) when it is not — which a NaN pair answers too, `t > 0` being
/// false for it.
fn stand_yaw(rotation: [f32; 4]) -> [f32; 4] {
    let (z, w) = (rotation[2], rotation[3]);
    let t = w * w + z * z;
    if t > 0.0 {
        let scale = 1.0 / t.sqrt();
        [0.0, 0.0, z * scale, w * scale]
    } else {
        [0.0, 0.0, 0.0, 1.0]
    }
}

/// What [`stand_pose`] reads off the seat: the four figures `StandUp` takes from
/// the seat part and its group (`ScenePresence.cs` 3361-3362, 3368, 3390 and
/// 3392) and the presence's own two inputs, the body rotation 3364 turns by the
/// stand rotation and the sit height 3386 reads back.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct StandPoseFacts {
    /// `part.ParentGroup.RootPart.RotationOffset` (3361): the seat group's root
    /// rotation, which both branches' stand rotation starts from.
    pub root_rotation: [f32; 4],
    /// `part.ParentGroup.AbsolutePosition` (3362): the seat group's absolute
    /// position, which the zero-`StandOffset` branch stands from.
    pub group_absolute: [f32; 3],
    /// `m_pos` (3362): the seat offset, group-relative — the viewer's
    /// `ObjectSeat::offset` or the NPC's `SitSeat::offset`, both writes of the
    /// pin's one field.
    pub seat_offset: [f32; 3],
    /// The presence's `m_bodyRot`: the second factor of 3364's
    /// `standRotation *= m_bodyRot`.
    pub body_rotation: [f32; 4],
    /// `part.StandOffset` (3368): zero takes the group-relative branch, and
    /// anything else the part's own world position and rotation.
    pub stand_offset: [f32; 3],
    /// `part.GetWorldPosition()` (3390): the sit-target branch's stand position,
    /// which replaces 3362's group-relative one.
    pub part_position: [f32; 3],
    /// `part.GetWorldRotation()` (3392): the sit-target branch's stand
    /// rotation, which turns the stand offset and nothing else — 3364-3365's
    /// write has already happened and the part's rotation never reaches `m_pos`.
    pub part_rotation: [f32; 4],
    /// `m_sitAvatarHeight` (370, sampled at 3500-3501 and read at 3386): the
    /// actor-box height the sit kept, or the field's 2.0 default where no actor
    /// was there to sample.
    pub sit_avatar_height: f32,
    /// `Appearance.AvatarHeight` (3408) as the presence carries it after
    /// arrival's substitution, [`arrival_avatar_height`], or `None` for the
    /// pin's null `Appearance`. A height 3408's `> 0` refuses — a negative, or a
    /// non-finite one, D210 — and `None` alike take 3411's 0.9. A zero does not
    /// reach here: the pin made it 1.9 at 5540-5542.
    pub appearance_height: Option<f32>,
}

/// The pose a stand leaves the presence with: `m_pos` (3414) and `m_bodyRot`
/// (3365).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct StandPose {
    /// The standing position.
    pub position: [f32; 3],
    /// The standing body rotation, `RootPart.RotationOffset * m_bodyRot`
    /// (3361-3365), which both branches carry: 3392 reassigns the local
    /// `standRotation`, not the field the pin wrote at 3365.
    pub rotation: [f32; 4],
}

/// `StandUp`'s pose: the one computation all three of Ferroan's stand routes
/// run (`ScenePresence.cs` 3358-3414 at Pin10).
///
/// Q199b moved this out of the frame's NPC stand route, which was the only
/// place it existed, so that the viewer's two — `clear_seat`, which the re-sit
/// and the teleport's `StandUp(false)` run, and `release_object_seat_after_stand`,
/// which the `CONTROL_STAND_UP` control's reconcile runs once `Body::apply` has
/// stood the presence up on its own — write a pose too. Two copies of these
/// eight terms were one away from disagreeing; the pin has one because every
/// stand it answers calls this method.
///
/// Two terms are easy to get wrong and the pin's shape says why:
///
/// - **3365's write is unconditional on both branches.** The sit-target branch
///   reassigns the local `standRotation` at 3392 and never re-writes `m_bodyRot`,
///   so a stand off a rotated sit target keeps the group root's rotation turned
///   by the body's, not the part's world rotation. [`StandPose::rotation`]
///   returns the 3365 value on both branches for that reason, and the part's
///   world rotation appears only in 3393's yaw normalisation.
/// - **The two branches read different heights.** 3386 lifts by half
///   `m_sitAvatarHeight` — the actor-box height the sit kept at 3500-3501 —
///   while 3409-3411 lifts by half `Appearance.AvatarHeight` or by 0.9. A stand
///   off a sit target with no sit height sampled therefore lifts by 1.0 of the
///   wrong quantity, which is why the viewer's sit route now samples it too
///   (`frame.rs`, `send_sit_response`, before the engine seat) rather than
///   leaving the field at its 2.0 default.
///
/// A ground sit reaches none of this: 3338's `satOnObject` is false, the pin
/// recomputes nothing and 3417-3418 re-adds the actor. Ferroan's routes read
/// that as `None` from the seat lookup and call the body's `stand_up` alone.
pub fn stand_pose(facts: &StandPoseFacts) -> StandPose {
    // 3361-3362: the seat group's absolute position plus the seat offset turned
    // by the root's rotation, while `standRotation` is still the root's.
    let turned = rotate_vec(facts.seat_offset, facts.root_rotation);
    let sit_world = [
        facts.group_absolute[0] + turned[0],
        facts.group_absolute[1] + turned[1],
        facts.group_absolute[2] + turned[2],
    ];
    // 3364-3365: the stand rotation turns the body rotation, and the field is
    // written here — before the branch, so both carry it.
    let stand_rotation = quat_mul(facts.root_rotation, facts.body_rotation);
    if facts.stand_offset == [0.0, 0.0, 0.0] {
        // 3373-3386: the yaw of the new body rotation, normalised, turning a
        // step forward and a lift of half the kept sit height plus 0.1.
        let adjustment = rotate_vec(
            [
                STAND_STEP_FORWARD,
                0.0,
                facts.sit_avatar_height * 0.5 + STAND_LIFT,
            ],
            stand_yaw(stand_rotation),
        );
        StandPose {
            position: add_vec(sit_world, adjustment),
            rotation: stand_rotation,
        }
    } else {
        // 3390-3392: the part's own world position and rotation replace both,
        // and the part's rotation turns the stand offset.
        let mut adjustment = rotate_vec(facts.stand_offset, stand_yaw(facts.part_rotation));
        // 3408-3411: half the appearance height plus 0.1, or 0.9 with no
        // appearance. A height that is not greater than zero — including NaN,
        // for which the comparison is false — takes the 0.9.
        adjustment[2] += match facts.appearance_height {
            Some(height) if height > 0.0 => 0.5 * height + STAND_LIFT,
            _ => STAND_NO_HEIGHT_LIFT,
        };
        StandPose {
            position: add_vec(facts.part_position, adjustment),
            rotation: stand_rotation,
        }
    }
}

fn add_vec(a: [f32; 3], b: [f32; 3]) -> [f32; 3] {
    [a[0] + b[0], a[1] + b[1], a[2] + b[2]]
}

/// The recorded explicit-target seat poses, `fixtures/sit-pose/poses.txt`,
/// shared by the pose test here and the frame test in `frame.rs`.
#[cfg(test)]
pub(crate) mod pose_fixture {
    /// One recorded row: the geometry and the two branch inputs the oracle
    /// fed the pin, and the pose the pin's presence carried afterwards. Every
    /// figure is a read-back from the pin's own objects — the stored rotations
    /// and the stored root position, not the case's constants — so both sides
    /// consume the same bits.
    pub(crate) struct Row {
        pub name: String,
        /// 1 = the seat is the root part, 2 = the seat is a child part.
        pub kind: i64,
        pub legacy: bool,
        pub height: f32,
        pub root_pos: [f32; 3],
        pub root_rot: [f32; 4],
        pub child_rot: [f32; 4],
        pub child_off: [f32; 3],
        pub tgt_pos: [f32; 3],
        pub tgt_rot: [f32; 4],
        pub seat_pos: [f32; 3],
        pub seat_rot: [f32; 4],
        pub world: [f32; 3],
        /// The presence's rotation before the sit: the pin's `Rotation` setter
        /// (965-992) keeps it when the pose's own rotation is not finite or
        /// squares under 1e-6, so a degenerate target's `seat_rot` is this.
        pub pres_rot: [f32; 4],
        /// Whether the setter let the composed pose rotation land: the
        /// presence's `Rotation` after the sit differs from `pres_rot`. The
        /// oracle reads it back off the pin, so the tests' accepted-or-
        /// retained branch keys on the recording and not on Ferroan's own
        /// pose value filtered by the production rule.
        pub landed: bool,
    }

    fn take<T: std::str::FromStr>(token: &str, name: &str, what: &str) -> T {
        token
            .parse()
            .unwrap_or_else(|_| panic!("the {what} column {token:?} of {name} is not a number"))
    }

    /// The pose rotations the pin's `Rotation` setter (965-992) ignores —
    /// the negation of [`crate::motion::usable_rotation`], the one rule
    /// stated once.
    pub(crate) fn rotation_is_degenerate(rotation: [f32; 4]) -> bool {
        !crate::motion::usable_rotation(rotation)
    }

    /// Exact comparison of recorded figures, with one deliberate relaxation:
    /// a recorded NaN demands a NaN. The pin's lift arithmetic turns a
    /// non-finite sit-target component into a NaN seat offset, and the
    /// seated getter (786-822) derives a NaN world position from it, so
    /// those rows record the NaN the pin produced; `f32::NAN` does not equal
    /// itself, so a plain equality would fail the rows the pin itself wrote.
    /// Every finite figure still compares exactly, and a transcription that
    /// guards the lift finite fails where the pin's arithmetic does not.
    pub(crate) fn assert_figures(actual: &[f32], expected: &[f32], what: &str) {
        assert_eq!(
            actual.len(),
            expected.len(),
            "{what}: the figure widths differ"
        );
        for (got, recorded) in actual.iter().zip(expected) {
            if recorded.is_nan() {
                assert!(
                    got.is_nan(),
                    "{what}: the pin recorded NaN, Ferroan computed {got}"
                );
            } else {
                assert_eq!(
                    *got, *recorded,
                    "{what}: Ferroan computed {got}, the pin recorded {recorded}"
                );
            }
        }
    }

    /// The fixture's rows in file order. The layout is the oracle's
    /// (`tools/sit-pose-oracle/Program.cs`): name, kind, legacy, height, then
    /// the root's stored position and rotation, the seat's stored
    /// group-relative rotation and offset, the sit target, the recorded pose
    /// (`m_pos` as `OffsetPosition` and `Rotation`), the recorded seated world
    /// position, the presence's rotation before the sit and whether the
    /// setter let the composed pose rotation land — 40 columns, floats in the
    /// round-trippable `R` format. The `R` format spells a non-finite figure
    /// `NaN` or `Infinity`, which Rust parses back; [`assert_figures`] reads a
    /// recorded NaN as "the figure is NaN".
    pub(crate) fn rows() -> Vec<Row> {
        let fixture = include_str!("../../../fixtures/sit-pose/poses.txt");
        let mut rows = Vec::new();
        for line in fixture.lines() {
            if line.starts_with('#') || line.trim().is_empty() {
                continue;
            }
            let columns: Vec<&str> = line.split(' ').collect();
            assert_eq!(columns.len(), 40, "the row carries 40 columns: {line:?}");
            let name = columns[0].to_owned();
            let kind = take(columns[1], &name, "kind");
            assert!(kind == 1 || kind == 2, "the {name} row's kind is {kind}");
            let legacy = match take::<i64>(columns[2], &name, "legacy") {
                0 => false,
                1 => true,
                other => panic!("the {name} row's legacy flag is {other}"),
            };
            let f = |i: usize| -> f32 { take(columns[i], &name, "figure") };
            let vec3 = |base: usize| -> [f32; 3] { [f(base), f(base + 1), f(base + 2)] };
            let quat =
                |base: usize| -> [f32; 4] { [f(base), f(base + 1), f(base + 2), f(base + 3)] };
            // Columns 3..40: height, root position and rotation, the seat's
            // stored rotation and offset, the sit target, the pose, the world
            // position, the pre-sit rotation and the landed flag. Computed
            // before `name` moves into the row, so the parser closures can
            // borrow it.
            let height = f(3);
            let root_pos = vec3(4);
            let root_rot = quat(7);
            let child_rot = quat(11);
            let child_off = vec3(15);
            let tgt_pos = vec3(18);
            let tgt_rot = quat(21);
            let seat_pos = vec3(25);
            let seat_rot = quat(28);
            let world = vec3(32);
            let pres_rot = quat(35);
            let landed = match take::<i64>(columns[39], &name, "landed") {
                0 => false,
                1 => true,
                other => panic!("the {name} row's landed flag is {other}"),
            };
            let row = Row {
                name,
                kind,
                legacy,
                height,
                root_pos,
                root_rot,
                child_rot,
                child_off,
                tgt_pos,
                tgt_rot,
                seat_pos,
                seat_rot,
                world,
                pres_rot,
                landed,
            };
            // The recorded decision must agree with the recorded rotations:
            // the seat path writes `Rotation` exactly once (3911), so a landed
            // row's seat rotation is the composed pose — usable by the rule
            // the setter applies — and a rejected row's is the retained
            // previous one. A misread flag fails here, before either test
            // keys a branch on it.
            assert_eq!(
                row.landed,
                row.seat_rot != row.pres_rot,
                "the {} row's landed flag disagrees with its recorded rotations",
                row.name
            );
            if row.landed {
                assert!(
                    crate::motion::usable_rotation(row.seat_rot),
                    "the {} row's landed seat rotation is not usable",
                    row.name
                );
            }
            rows.push(row);
        }
        assert!(
            rows.len() >= 18,
            "the fixture carries {} rows, the grid has eighteen",
            rows.len()
        );
        rows
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A part with the fields the sit logic reads set from `blank_part`'s
    /// defaults: identity rotation, no sit target, zero range and camera.
    fn part(uuid_byte: u8) -> ObjectPart {
        let mut part = crate::xml::blank_part();
        part.uuid = Uuid::from_u128(u128::from(uuid_byte));
        part.local_id = u32::from(uuid_byte);
        part
    }

    /// A 45 degree yaw about Z.
    fn yaw45() -> [f32; 4] {
        [0.0, 0.0, 0.3826834f32, 0.9238795f32]
    }

    /// One part of the `ScriptedSitOnlyRefusesManualSit` walk: the two fields
    /// the walk reads, a flag and whether a sit target is set.
    fn walk_part(byte: u8, flagged: bool, target: bool) -> ObjectPart {
        let mut part = part(byte);
        part.scripted_sit_only = flagged;
        part.sit_target_active = target;
        part
    }

    /// Q198a: `ScriptedSitOnlyRefusesManualSit` (3636-3647) refuses when some
    /// part is flagged and no unflagged part has a sit target. Each case below
    /// removes one reading of the walk:
    ///
    /// - a flagged part's own sit target does not exempt the linkset, so the
    ///   first case refuses;
    /// - an unflagged part's sit target ends the walk with `false` wherever it
    ///   sits, so the next two cases do not refuse and the answer does not
    ///   depend on the order;
    /// - with nothing flagged there is nothing to refuse even when no target is
    ///   set either, so the last two cases do not refuse — an implementation
    ///   that dropped the `anyScriptedSitOnly` accumulator and answered on
    ///   "no unflagged target" would refuse there.
    #[test]
    fn the_sit_walk_refuses_only_a_flagged_linkset_without_an_unflagged_target() {
        // Flagged, and its own target does not exempt it.
        let flagged_with_target = [walk_part(1, true, true)];
        assert!(scripted_sit_only_refuses_manual_sit(&flagged_with_target));
        // Flagged, then an unflagged target: the walk ends at the second part.
        let flagged_then_target = [walk_part(1, true, false), walk_part(2, false, true)];
        assert!(!scripted_sit_only_refuses_manual_sit(&flagged_then_target));
        // An unflagged target first, then a flagged part: the same answer, so
        // the walk's order does not decide it.
        let target_then_flagged = [walk_part(1, false, true), walk_part(2, true, true)];
        assert!(!scripted_sit_only_refuses_manual_sit(&target_then_flagged));
        // Nothing flagged, and a target that proves the walk reached the end.
        let unflagged_with_targets = [walk_part(1, false, true), walk_part(2, false, true)];
        assert!(!scripted_sit_only_refuses_manual_sit(
            &unflagged_with_targets
        ));
        // Nothing flagged and nothing set: still no refusal.
        let unflagged_without_targets = [walk_part(1, false, false), walk_part(2, false, false)];
        assert!(!scripted_sit_only_refuses_manual_sit(
            &unflagged_without_targets
        ));
        // The pin walks an empty group to false as well.
        assert!(!scripted_sit_only_refuses_manual_sit(&[]));
    }

    #[test]
    fn a_clicked_part_with_a_free_target_wins() {
        let root = part(1);
        let mut clicked = part(2);
        clicked.parent_id = 1;
        clicked.sit_target_active = true;
        let parts = [
            SitPart {
                part: &root,
                claimed: false,
            },
            SitPart {
                part: &clicked,
                claimed: false,
            },
        ];
        let found = find_next_available_sit_target(&parts, 1, true).unwrap();
        assert_eq!(found.part.uuid, clicked.uuid);
    }

    #[test]
    fn a_clicked_part_without_a_target_falls_back_to_the_lowest_link() {
        let root = part(1);
        let mut child_a = part(2);
        child_a.parent_id = 1;
        child_a.link_num = 3;
        child_a.sit_target_active = true;
        let mut child_b = part(3);
        child_b.parent_id = 1;
        child_b.link_num = 2;
        child_b.sit_target_active = true;
        let mut clicked = part(4);
        clicked.parent_id = 1;
        let parts = [
            SitPart {
                part: &root,
                claimed: false,
            },
            SitPart {
                part: &child_a,
                claimed: false,
            },
            SitPart {
                part: &child_b,
                claimed: false,
            },
            SitPart {
                part: &clicked,
                claimed: false,
            },
        ];
        // Neither target has a link number below 2, so the scan keeps the
        // lowest: child_b at 2.
        let found = find_next_available_sit_target(&parts, 3, true).unwrap();
        assert_eq!(found.part.uuid, child_b.uuid);
    }

    #[test]
    fn a_manual_sit_skips_a_scripted_sit_only_part() {
        let mut root = part(1);
        root.sit_target_active = true;
        root.scripted_sit_only = true;
        let mut child = part(2);
        child.parent_id = 1;
        child.link_num = 1;
        child.sit_target_active = true;
        let mut clicked = part(3);
        clicked.parent_id = 1;
        let parts = [
            SitPart {
                part: &root,
                claimed: false,
            },
            SitPart {
                part: &child,
                claimed: false,
            },
            SitPart {
                part: &clicked,
                claimed: false,
            },
        ];
        // The root is scripted-sit-only, so a manual sit takes the child at
        // link number 1, which is below 2 and returned at once.
        let found = find_next_available_sit_target(&parts, 2, true).unwrap();
        assert_eq!(found.part.uuid, child.uuid);
        // A scripted sit (llSitOnLink) does not skip it: the root at link
        // number 0 is below 2 and wins.
        let found = find_next_available_sit_target(&parts, 2, false).unwrap();
        assert_eq!(found.part.uuid, root.uuid);
    }

    #[test]
    fn a_claimed_target_falls_back_to_the_clicked_part() {
        let mut root = part(1);
        root.sit_target_active = true;
        let mut held = part(2);
        held.parent_id = 1;
        held.sit_target_active = true;
        // A single part whose target is held by another avatar: the clicked
        // part is still returned (the linkset has one part), and the sit then
        // takes the engine branch on it.
        let parts = [SitPart {
            part: &root,
            claimed: true,
        }];
        let found = find_next_available_sit_target(&parts, 0, true).unwrap();
        assert_eq!(found.part.uuid, root.uuid);
        // With a second part whose target is free, that part wins.
        let parts = [
            SitPart {
                part: &root,
                claimed: true,
            },
            SitPart {
                part: &held,
                claimed: false,
            },
        ];
        let found = find_next_available_sit_target(&parts, 1, true).unwrap();
        assert_eq!(found.part.uuid, held.uuid);
    }

    #[test]
    fn the_response_takes_the_sit_target_on_an_explicit_root_seat() {
        let mut root = part(1);
        root.sit_target_position = [0.5, 1.0, 1.5];
        root.sit_target_rotation = yaw45();
        root.sit_target_active = true;
        let values = sit_response_values(&root, &root, true, [0.0; 3], [0.0, 0.0, 0.0, 1.0]);
        assert_eq!(values.position, [0.5, 1.0, 1.5]);
        assert_eq!(values.rotation, yaw45());
        assert_eq!(values.camera_at, [0.0; 3]);
        assert_eq!(values.camera_eye, [0.0; 3]);
        assert!(!values.force_mouselook);
    }

    #[test]
    fn the_engine_branch_keeps_the_requested_offset() {
        let mut root = part(1);
        root.sit_target_position = [9.0; 3];
        root.sit_target_active = true;
        let values =
            sit_response_values(&root, &root, false, [1.0, 2.0, 3.0], [0.0, 0.0, 0.0, 1.0]);
        assert_eq!(values.position, [1.0, 2.0, 3.0]);
        assert_eq!(values.rotation, [0.0, 0.0, 0.0, 1.0]);
    }

    #[test]
    fn a_child_seat_composes_through_the_part_and_the_root() {
        let mut root = part(1);
        root.rotation = yaw45();
        let mut child = part(2);
        child.parent_id = 1;
        child.rotation = yaw45();
        child.offset = [1.0, 2.0, 0.5];
        child.sit_target_position = [0.0, 0.0, 1.0];
        child.sit_target_rotation = yaw45();
        child.sit_target_active = true;
        child.camera_at = [0.0, 0.4, 0.0];
        let values = sit_response_values(&child, &root, true, [0.0; 3], [0.0, 0.0, 0.0, 1.0]);
        // The sit target (0, 0, 1) is unchanged by a Z yaw, then the child
        // offset (1, 2, 0.5) is added.
        assert!((values.position[0] - 1.0).abs() < 1.0e-6);
        assert!((values.position[1] - 2.0).abs() < 1.0e-6);
        assert!((values.position[2] - 1.5).abs() < 1.0e-6);
        // The child's camera at offset is not zero, so it composes too.
        assert!(values.camera_at[1] > 0.0);
        // The rotation is the child yaw composed with the root yaw: 135.
        assert!((values.rotation[2] - 0.9238795f32).abs() < 1.0e-5);
    }

    #[test]
    fn a_child_with_zero_camera_offsets_takes_the_roots() {
        let mut root = part(1);
        root.camera_at = [0.0, 0.6, 0.0];
        root.camera_eye = [0.0, 0.0, 0.2];
        let mut child = part(2);
        child.parent_id = 1;
        child.offset = [1.0, 0.0, 0.0];
        let values = sit_response_values(&child, &root, false, [0.0; 3], [0.0, 0.0, 0.0, 1.0]);
        assert_eq!(values.camera_at, root.camera_at);
        assert_eq!(values.camera_eye, root.camera_eye);
    }

    #[test]
    fn the_legacy_pose_lifts_by_a_fixed_offset_along_the_target_up() {
        let mut root = part(1);
        root.sit_target_position = [0.0, 0.0, 1.0];
        // Any yaw about Z leaves the target's up axis at Z.
        root.sit_target_rotation = yaw45();
        root.sit_target_active = true;
        let (pos, rot) = seat_pose(&root, true, 1.9);
        // up = (0, 0, 1), so the seat sits 0.05 below the target plus the
        // 0.4 adjustment: 1.0 - 0.05 + 0.4.
        assert!(pos[0].abs() < 1.0e-6);
        assert!(pos[1].abs() < 1.0e-6);
        assert!((pos[2] - 1.35).abs() < 1.0e-5);
        assert_eq!(rot, yaw45());
    }

    #[test]
    fn the_non_legacy_pose_uses_the_avatar_height() {
        let mut root = part(1);
        root.sit_target_position = [0.0, 0.0, 1.0];
        root.sit_target_rotation = [0.0, 0.0, 0.0, 1.0];
        root.sit_target_active = true;
        let (pos, _) = seat_pose(&root, false, 2.0);
        // up = (0, 0, 1), offset = 2.0 * 0.02638 = 0.05276.
        assert!((pos[2] - (1.0 + 0.05276 + 0.4)).abs() < 1.0e-5);
    }

    /// The explicit target's lift reads the height through the same guard the
    /// engine seat uses: 3895's `Appearance.AvatarHeight` against the
    /// `PhysicsActor.Size.Z` chain at 3500-3501, and D210's reason for guarding
    /// it — the offset returned here is what the seated getter and the camera
    /// derive from, so a NaN in the height would be a NaN in both. A non-finite
    /// height therefore seats at the 1.9 default's lift, 1.9 × 0.02638 =
    /// 0.050122, and a zero height takes the same default the pin takes at
    /// 5540-5542, so the two seats cannot disagree about either input.
    #[test]
    fn the_non_legacy_pose_guards_the_height_the_engine_seat_guards() {
        let mut root = part(1);
        root.sit_target_position = [0.0, 0.0, 1.0];
        root.sit_target_rotation = [0.0, 0.0, 0.0, 1.0];
        root.sit_target_active = true;
        for height in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY, 0.0] {
            let (pos, _) = seat_pose(&root, false, height);
            assert!(
                pos.iter().all(|axis| axis.is_finite()),
                "a {height} height seated the avatar at {pos:?}"
            );
            assert!(
                (pos[2] - (1.0 + 1.9 * 0.02638 + 0.4)).abs() < 1.0e-5,
                "a {height} height seated at {}, not the default's 1.450122",
                pos[2]
            );
        }
        // The guard leaves a finite height alone: 2.0 still lifts 0.05276.
        let (pos, _) = seat_pose(&root, false, 2.0);
        assert!((pos[2] - (1.0 + 0.05276 + 0.4)).abs() < 1.0e-5);
    }

    #[test]
    fn a_child_pose_composes_the_position_and_rotation() {
        let mut child = part(2);
        child.parent_id = 1;
        child.rotation = yaw45();
        child.offset = [1.0, 2.0, 0.5];
        child.sit_target_position = [0.0, 0.0, 1.0];
        child.sit_target_rotation = [0.0, 0.0, 0.0, 1.0];
        child.sit_target_active = true;
        let (pos, rot) = seat_pose(&child, true, 1.9);
        // up = (0, 0, 1) is unchanged by the child's yaw; the seat is
        // (0, 0, 1.35), then the child offset (1, 2, 0.5) is added.
        assert!((pos[0] - 1.0).abs() < 1.0e-5);
        assert!((pos[1] - 2.0).abs() < 1.0e-5);
        assert!((pos[2] - 1.85).abs() < 1.0e-5);
        assert_eq!(rot, yaw45());
    }

    #[test]
    fn the_seated_world_position_is_the_root_plus_the_rotated_offset() {
        let mut root = part(1);
        root.group_position = [10.0, 20.0, 30.0];
        // A 90 degree yaw turns X into Y.
        root.rotation = [
            0.0,
            0.0,
            std::f32::consts::FRAC_1_SQRT_2,
            std::f32::consts::FRAC_1_SQRT_2,
        ];
        let world = seated_world_position(&root, [1.0, 0.0, 0.0]);
        assert!((world[0] - 10.0).abs() < 1.0e-4);
        assert!((world[1] - 21.0).abs() < 1.0e-4);
        assert!((world[2] - 30.0).abs() < 1.0e-5);
    }

    /// The engine branch's fallback height (3500-3501, 3516): half the avatar
    /// box Z. The default 1.9 avatar's box is 1.9 + 0.2 = 2.1, so the seat
    /// sits 1.05 up — the value the pin's BasicPhysics run wrote, which the
    /// 2.0 field default (370) never reached because the actor exists.
    #[test]
    fn the_engine_seat_height_is_half_the_default_avatar_box() {
        assert!((sit_seat_height(1.9) - 1.05).abs() < 1.0e-6);
    }

    /// The formula, not a constant: a 2.0 avatar's box is 2.2 and its seat
    /// height 1.1.
    #[test]
    fn the_engine_seat_height_follows_a_custom_avatar_height() {
        assert!((sit_seat_height(2.0) - 1.1).abs() < 1.0e-6);
    }

    /// `SetSize` floors the box at `AVBOXMINZ` 1.2 (511-512): a 0.05 height
    /// clamps to 0.1 (499-503), the box would be 0.3 but floors at 1.2, and
    /// the seat height is 0.6.
    #[test]
    fn the_engine_seat_height_floors_at_the_minimum_box() {
        assert!((sit_seat_height(0.05) - 0.6).abs() < 1.0e-6);
    }

    /// `SetSize` clamps the height to 32 (499-500): a 40 m avatar's box is
    /// 32.2 and its seat height 16.1.
    #[test]
    fn the_engine_seat_height_clamps_a_huge_avatar_height() {
        assert!((sit_seat_height(40.0) - 16.1).abs() < 1.0e-5);
    }

    /// `AddToPhysicalScene` (5540-5542) takes a zero stored height as the
    /// 1.9 default, and Ferroan takes a non-finite height the same way rather
    /// than carrying a NaN into the position (D210).
    #[test]
    fn the_engine_seat_height_takes_the_default_for_zero_and_nan() {
        assert!((sit_seat_height(0.0) - 1.05).abs() < 1.0e-6);
        assert!((sit_seat_height(f32::NAN) - 1.05).abs() < 1.0e-6);
    }

    /// The engine seat height against a pinned run, not against the same
    /// chain the code re-implements: `fixtures/sit-height/heights.txt`
    /// records what the pin's own `AvatarAppearance.SetSize` answers
    /// (`tools/sit-height-oracle`, regenerated with `cargo xtask sit-height
    /// generate` at the REFERENCES.md pin), for ten heights across every
    /// branch of the Z path. Exact equality holds because both sides run the
    /// same exactly rounded f32 steps in the same order, so the 1.7 row's
    /// `1.9000001` is the f32 sum and not a rounding of 1.9 — a transcribed
    /// expectation with a tolerance cannot tell the two apart, and a wrong
    /// clamp, adjust or floor fails here on figures the port never computed.
    #[test]
    fn the_engine_seat_height_matches_a_pinned_run() {
        let fixture = include_str!("../../../fixtures/sit-height/heights.txt");
        let mut rows = 0;
        for line in fixture.lines() {
            if line.starts_with('#') || line.trim().is_empty() {
                continue;
            }
            let mut columns = line.split(' ');
            let height: f32 = columns
                .next()
                .and_then(|v| v.parse().ok())
                .unwrap_or_else(|| panic!("the height column of {line:?}"));
            let box_z: f32 = columns
                .next()
                .and_then(|v| v.parse().ok())
                .unwrap_or_else(|| panic!("the box column of {line:?}"));
            let seat: f32 = columns
                .next()
                .and_then(|v| v.parse().ok())
                .unwrap_or_else(|| panic!("the seat column of {line:?}"));
            assert!(
                columns.next().is_none(),
                "the row carries three columns: {line:?}"
            );
            assert_eq!(
                box_z * 0.5,
                seat,
                "the fixture's seat figure for {height} is not its box times 0.5"
            );
            assert_eq!(
                sit_seat_height(height),
                seat,
                "sit_seat_height({height}) disagrees with the pinned run's {seat}"
            );
            rows += 1;
        }
        assert!(
            rows >= 10,
            "the fixture carries {rows} rows, the grid has ten"
        );
    }

    /// The recorded run's rows, parsed once: the stored height, the box Z and
    /// the seat Z the pin's own `SetSize` answered. Shared by the two tests
    /// below so neither can read a column the other did not.
    fn pinned_height_rows() -> Vec<(f32, f32, f32)> {
        let fixture = include_str!("../../../fixtures/sit-height/heights.txt");
        let mut rows = Vec::new();
        for line in fixture.lines() {
            if line.starts_with('#') || line.trim().is_empty() {
                continue;
            }
            let mut columns = line.split(' ');
            let mut field = |name: &str| -> f32 {
                columns
                    .next()
                    .and_then(|value| value.parse().ok())
                    .unwrap_or_else(|| panic!("the {name} column of {line:?}"))
            };
            let row = (field("height"), field("box"), field("seat"));
            assert!(
                columns.next().is_none(),
                "the row carries three columns: {line:?}"
            );
            rows.push(row);
        }
        assert!(
            rows.len() >= 10,
            "the fixture carries {} rows, the grid has ten",
            rows.len()
        );
        rows
    }

    /// [`avatar_box_for_height`] against the same recorded run as the seat
    /// height above, and against **every column of it** rather than the half of
    /// the box Z the seat is: the width and the depth the appearance carries,
    /// and the Z the pin's `SetSize` (488-514) answered.
    ///
    /// This is the test that makes the clamp band, the `AVBOXMINZ` floor and
    /// the zero default of the box red-able. `sit_seat_height` carries the same
    /// chain in its own body, so a mutation confined to this function — a wider
    /// clamp, a dropped `.max(AVBOXMINZ)`, an arrival that skipped
    /// `seated_avatar_height` — left every test above green while the box
    /// `AddToPhysicalScene` hands `AddAvatar` (`ScenePresence.cs` 5550-5552)
    /// and the one [`Avatar::add_actor`] scales the actor's mass over drifted
    /// from the pin's. The grid reaches each branch: 0.05 and 0.1 at and below
    /// the 0.1 clamp (499-503), 0.5, 0.99 and 1.0 under the 1.2 floor
    /// (511-512), 1.7, 1.9 and 2.5 across the linear span, 32 at the upper
    /// clamp and 40 past it.
    ///
    /// The zero and non-finite arms are witnessed by the fixture's own 1.9 row
    /// and not by a row of their own, which is the pin's code and not a
    /// convenience: `AddToPhysicalScene` takes a zero stored height by calling
    /// `SetSize(new Vector3(0.45f, 0.6f, 1.9f))` (5540-5542), so the box the
    /// pin answers for a zero height *is* that row's box, bit for bit. The
    /// oracle's grid carries no zero row because `SetSize` alone answers 1.2
    /// for one — the substitution belongs to the caller, at `ScenePresence`. A
    /// non-finite height takes the same default here and not at the pin, which
    /// carries its NaN through (D210), and is asserted against the same row.
    #[test]
    fn the_avatar_box_matches_a_pinned_run() {
        let mut default_box: Option<[f32; 3]> = None;
        for (height, box_z, _seat) in pinned_height_rows() {
            assert_eq!(
                avatar_box_for_height(height),
                [0.45, 0.6, box_z],
                "avatar_box_for_height({height}) disagrees with the pinned run's box"
            );
            if height == 1.9 {
                default_box = Some([0.45, 0.6, box_z]);
            }
        }
        // The default row is in the grid, so the two arms below compare
        // against a figure the pin recorded and not against a constant this
        // file wrote.
        let default_box = default_box.expect("the grid carries the pin's 1.9 row");
        assert_eq!(
            default_box,
            ferroan_physics::DEFAULT_AVATAR_SIZE,
            "the pin's default box is not the size Ferroan's mass scales over"
        );
        assert_eq!(
            avatar_box_for_height(0.0),
            default_box,
            "a zero stored height does not take the pin's 1.9 default (5540-5542)"
        );
        assert_eq!(
            avatar_box_for_height(f32::NAN),
            default_box,
            "a non-finite stored height does not take the 1.9 default (D210)"
        );
        // The clamp's lower bound is not separately observable in the box Z,
        // because the floor masks it for every height under 1.0: 0.05 clamps to
        // 0.1, the box would be 0.3 and floors at 1.2, which is what the 0.1,
        // 0.5 and 0.99 rows all answer. Asserted so the masking is a recorded
        // fact and not something a reader has to re-derive from the grid.
        let floored: Vec<[f32; 3]> = [0.05, 0.1, 0.5, 0.99]
            .iter()
            .map(|height| avatar_box_for_height(*height))
            .collect();
        assert!(
            floored.windows(2).all(|pair| pair[0] == pair[1]),
            "the four heights under the floor do not agree: {floored:?}"
        );
        assert_eq!(floored[0], [0.45, 0.6, 1.2], "the floored box is not 1.2");
    }

    /// Q198: the pin's recorded explicit-target seat pose, exact.
    /// `tools/sit-pose-oracle` drove a real TestScene presence onto a real
    /// sit target through the pin's `HandleAgentRequestSit` and recorded the
    /// pose the presence carried (3911-3912) and the seated world position the
    /// getter derives (786-822), over the legacy lift, the non-legacy height
    /// lift, the normalize guards and the root/child composition.
    ///
    /// The exactness is the subject: the fixture's 40-degree tilt row differs
    /// by one ulp between the pin's per-component `(up * height) * 0.02638`
    /// and a hoisted `height * 0.02638` lift, so no tolerance can tell the
    /// two apart and a transcription that reorders the arithmetic fails here.
    /// The child rows pin the quaternion product's term order and the
    /// `rotate_vec` composition against the pin's own bits.
    ///
    /// The setter-guard rows record the retained rotation: the pin's
    /// `Rotation` setter (965-992) ignores a pose rotation that is not finite
    /// or whose squared length is under 1e-6, so their seat rotation is the
    /// presence's pre-sit rotation — the tiny-norm and zero-quaternion roots,
    /// the child whose tiny-norm target composes to a rotation that is not the
    /// raw target, and the infinite- and NaN-component targets whose NaN seat
    /// offsets and world positions the pin's lift arithmetic produced. The
    /// branch a row takes is the recording's, not the code under test's: the
    /// `landed` column reads back whether the setter let the composed pose
    /// rotation land, so a transcription that degenerates a usable composed
    /// rotation moves the row into the rejected branch — where Ferroan's pose
    /// rotation is asserted unusable and, for a root, equal to the raw target
    /// (3901) — and fails against the recorded seat rotation. A child's
    /// composed value the setter discarded is not recorded; any rejected
    /// value seats the same avatar.
    #[test]
    fn the_explicit_seat_pose_matches_a_pinned_run() {
        use crate::sit::pose_fixture;
        for row in pose_fixture::rows() {
            let mut root = crate::xml::blank_part();
            root.group_position = row.root_pos;
            root.rotation = row.root_rot;

            let mut seat = crate::xml::blank_part();
            seat.sit_target_position = row.tgt_pos;
            seat.sit_target_rotation = row.tgt_rot;
            if row.kind == 2 {
                // Non-zero parent: the composition's child branch (3899-3908).
                seat.parent_id = 1;
                seat.rotation = row.child_rot;
                seat.offset = row.child_off;
            } else {
                // The root seat: the pin's root part keeps its position in
                // GroupPosition and a zero group-relative offset, so the seat
                // carries the root's own geometry.
                seat.group_position = row.root_pos;
                seat.rotation = row.root_rot;
            }

            let (offset, rotation) = seat_pose(&seat, row.legacy, row.height);
            pose_fixture::assert_figures(
                &offset,
                &row.seat_pos,
                &format!("the {} seat offset", row.name),
            );
            // The branch is the pin's recorded decision — the `landed` column,
            // whether `Rotation = newRot` (3911) landed — not Ferroan's own
            // pose value filtered by the production rule: a key that follows
            // the code under test moves a mutated row into the other branch
            // and out of the assertion that would catch it.
            if row.landed {
                pose_fixture::assert_figures(
                    &rotation,
                    &row.seat_rot,
                    &format!("the {} seat rotation", row.name),
                );
            } else {
                // The setter rejected the composed pose rotation: Ferroan's
                // must be in the same rejected class, and a root's pose
                // rotation is the raw target itself (3901).
                assert!(
                    pose_fixture::rotation_is_degenerate(rotation),
                    "the {} pose rotation is usable, the pin's setter rejected it",
                    row.name
                );
                if row.kind == 1 {
                    pose_fixture::assert_figures(
                        &rotation,
                        &row.tgt_rot,
                        &format!("the {} pose rotation is not the raw target", row.name),
                    );
                }
            }
            let world = seated_world_position(&root, offset);
            pose_fixture::assert_figures(
                &world,
                &row.world,
                &format!("the {} seated world position", row.name),
            );
        }
    }
}
