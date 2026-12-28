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
//   Source/OpenSim.Region.Framework/Scenes/CollisionSounds.cs
//     (CollisionForSoundInfo 36-41, MaxMaterials 47, the two tables 50-113,
//      PartCollisionSound 115-252, AvatarCollisionSound 254-338)
//   Source/OpenSim.Region.Framework/Scenes/SceneObjectPart.cs
//     (the sound fields 424-428, the constructor stamp 465,
//      invalidCollisionSoundUUID 1666, the property setters 1671-1729,
//      VolumeDetectActive 310-318, SendCollisionSound 3132-3157)
//   Source/OpenSim.Region.Framework/Scenes/SceneObjectGroup.cs
//     (CollisionSoundThrottled 6948-6973)
//   Source/OpenSim.Framework/Util.cs
//     (EnvironmentTickCount 3620-3623, the mask 3625,
//      EnvironmentTickCountSubtract 3635-3639, GetTimeStampMS 3685-3688)
//   OpenSim-NGC/OpenSim-Tranquillity @ 7dbaf74dd6d4c520d31875b7e37a31fade29323a
// Ferroan changes: Copyright (c) 2026 Ferroan contributors,
// SPDX-License-Identifier: MIT

//! The collision-sound selection: `CollisionSounds.PartCollisionSound` (Q611,
//! P5.72a) and `CollisionSounds.AvatarCollisionSound` (Q842b3, P4.20d2c), and
//! the arithmetic those two rows name — the material pair's sound id, the two
//! speed curves, the 200 ms part window, the clamp, and the group throttle
//! windows.
//!
//! The chain the pin runs is `PhysicsCollision`'s sound block (the
//! `soundinfolist` build, SceneObjectPart.cs 3021-3072) into
//! `PartCollisionSound` (115-252) into `SendCollisionSound` (3132-3157) into
//! `SoundModule.TriggerCollisionSound` (211-258). This file holds the two
//! middle steps' arithmetic and the tables; [`crate::frame`] holds the state
//! machine around them: the part state (`m_lastColliders`, `m_lastLandCollide`)
//! the [`crate::frame::Scene::collision_sound`] replays, the per-send tick
//! window and stamp `send_collision_sound` runs, and the module half
//! `trigger_collision_sound` mirrors.
//!
//! The avatar's dispatcher gate is not this file's: the child module
//! `frame/scene_avatar_collision.rs` ports `RaiseCollisionScriptEvents`'s sound
//! half — the parcel gate ahead of its try, the sound-list build and the state
//! commit — and carries that region's own header and pin, so this port header
//! names no line of `ScenePresence.cs`, though the doc comments below still
//! cite its two 0.2 compares to say where a number comes from.
//!
//! The recordings are two `case` blocks of one
//! `fixtures/jolt-file/collision/replay.txt` (`cargo xtask jolt file`).
//! `case collision-sound` runs the pinned `PhysicsCollision` through the
//! pinned `PartCollisionSound` and `SendCollisionSound` with a recording
//! `ISoundModule`; `case avatar-collision-sound` (Q842b3, P4.20d2c) runs the
//! pinned `ScenePresence.PhysicsCollisionUpdate` through
//! `RaiseCollisionScriptEvents`'s sound list, `AvatarCollisionSound` and the
//! same `SendCollisionSound`. Both keep every argument the pin hands
//! `TriggerCollisionSound`. The probes build the Pin9 tree the `jolt file`
//! task pins; every region they run — `CollisionSounds.cs` whole, the
//! `soundinfolist` block, `SendCollisionSound`, `CollisionSoundThrottled` and
//! the time helpers — is byte-identical at Pin10, which
//! [docs/found/Q611.md](../../../docs/found/Q611.md) records with the diffs.
//! `AvatarCollisionSound` and the dispatcher that calls it are byte-identical
//! too: `ScenePresence.cs` differs at two places far above this region, by a
//! constant ten lines through it, so
//! [docs/found/Q842b3.md](../../../docs/found/Q842b3.md) records both line sets
//! rather than one.
//!
//! Three pin behaviours are recorded and carried, not corrected:
//!
//! * `volume` is loop-carried. The other part's branch resets it only for the
//!   other part's types 1 and 2 (210-224); an other of type 0 keeps the
//!   struck part's volume and scales it again, so a terrain hit followed by an
//!   object hit sends the product of the two scales (the `doneown-terrain-first`
//!   and `carry-two-objects` probes). [docs/TRANQUILLITY_BUGS.md](../../../docs/TRANQUILLITY_BUGS.md)
//!   records it.
//! * The dispatcher's speed gate runs before the group throttle, so a contact
//!   under 0.2 stamps nothing (`speed-below`).
//! * On the avatar door a type-1 part at volume 0 plays a material sound
//!   instead of going silent: 292's `CollisionSoundVolume > 0f` guard fails and
//!   the `else` at 294 runs the material path at `volmod` 1.0. The prim door
//!   answers the same part with silence (153's `volume == 0.0f` return), so the
//!   two doors disagree, and `llCollisionSound(name, 0.0)` reaches it through
//!   `SetPartCollisionSound` (LSL_Api.cs 5746-5773). The probe
//!   `type-one-volume-zero-falls-through` records it and
//!   [docs/tranquillity-bugs/avatar-collision-sound-type-one-zero-volume.md](../../../docs/tranquillity-bugs/avatar-collision-sound-type-one-zero-volume.md)
//!   files it.
//!
//! The avatar door's two speed numbers are its own, not the prim door's: the
//! gate is 3.2 m/s against 0.2, the scale 0.0125 against 0.0625 and the cap 0.2
//! against 1.0, and the cap runs *before* `volmod` (313-314 against 319), so a
//! script volume above 1 carries the send past the cap and
//! [`clamped_volume`] at send time is what stops it. It also reads no group
//! state at all — no `CollisionSoundThrottled`, no `inTransit`, no
//! `VolumeDetectActive` — so the windows the prim door answers are absent here
//! and `no-group-throttle` records that absence.

use uuid::Uuid;

/// `SceneObjectPart.invalidCollisionSoundUUID` (1666). A type-1 part holding
/// it answers the 140 return instead of playing.
pub(crate) const INVALID_COLLISION_SOUND: Uuid =
    Uuid::from_u128(0xffff_ffff_ffff_ffff_ffff_ffff_ffff_ffff);

/// The type `SceneObjectPart.CollisionSound`'s setter derives from the key it
/// stores (`SceneObjectPart.cs` 1702-1707 at Pin10 7dbaf74dd6): `-1` for the
/// all-ones key, which suppresses the sound, `0` for the zero key, the pin's
/// "default collision sounds", and `1` for any other. The field's own comment
/// at 1668-1669 spells the three out, and marks it `XmlIgnore` — "runtime thing..
/// do not persist" — so it is a part field here and no column carries it, the
/// same as Ferroan's `collision_sound_type`.
///
/// Q504's `PRIM_COLLISION_SOUND` write is its production caller: the rule names
/// a key or a sound's inventory name and `PrimSetCollisionSound` (9875-9904)
/// stores the resolved key through this setter.
pub(crate) fn collision_sound_type(sound: Uuid) -> i8 {
    if sound == INVALID_COLLISION_SOUND {
        -1
    } else if sound.is_nil() {
        0
    } else {
        1
    }
}

/// `SceneObjectPart.CollisionSound`'s setter (1693-1712): the type a saved
/// collision-sound uuid carries. The pin's four restore paths assign the saved
/// uuid through that property and so derive the type from it, and no store
/// column carries a type — `SceneObjectSerializer.cs` 1128 for XML and OAR,
/// `SQLiteSimulationData.cs` 1870, `MySQLSimulationData.cs` 1198 and
/// `PGSQLSimulationData.cs` 1422 for the three databases. The disabled uuid
/// answers -1, the zero uuid 0 and any other 1; the field's own initialiser, 0
/// (424), is what a part carries before any of those runs.
pub(crate) fn saved_collision_sound_type(sound: Uuid) -> i8 {
    if sound == INVALID_COLLISION_SOUND {
        -1
    } else if sound == Uuid::nil() {
        0
    } else {
        1
    }
}

/// `CollisionSounds.m_PartPart` (105-113), the pin's flat 49-entry array
/// spelled row-major as seven rows: the pin indexes it
/// `thisMatScaled + otherMaterial` (161, 238), which reads row `this`,
/// column `other`. The literals are the pin's own, symmetric by construction —
/// each cell reuses one of the twenty-eight `snd_*` uuids.
pub(crate) const PART_PART: [[Uuid; 7]; 7] = [
    // Stone against Stone, Metal, Glass, Wood, Flesh, Plastic, Rubber
    [
        Uuid::from_u128(0xbe72_95c0_a158_11e1_b3dd_0800_200c_9a66),
        Uuid::from_u128(0xbe72_95c0_a158_11e1_b3dd_0800_201c_9a66),
        Uuid::from_u128(0xbe72_95c0_a158_11e1_b3dd_0800_202c_9a66),
        Uuid::from_u128(0xbe72_95c0_a158_11e1_b3dd_0800_203c_9a66),
        Uuid::from_u128(0xbe72_95c0_a158_11e1_b3dd_0800_204c_9a66),
        Uuid::from_u128(0xbe72_95c0_a158_11e1_b3dd_0800_205c_9a66),
        Uuid::from_u128(0xbe72_95c0_a158_11e1_b3dd_0800_206c_9a66),
    ],
    // Metal against Stone, Metal, Glass, Wood, Flesh, Plastic, Rubber
    [
        Uuid::from_u128(0xbe72_95c0_a158_11e1_b3dd_0800_201c_9a66),
        Uuid::from_u128(0xbe72_95c0_a158_11e1_b3dd_0801_201c_9a66),
        Uuid::from_u128(0xbe72_95c0_a158_11e1_b3dd_0801_202c_9a66),
        Uuid::from_u128(0xbe72_95c0_a158_11e1_b3dd_0801_203c_9a66),
        Uuid::from_u128(0xbe72_95c0_a158_11e1_b3dd_0801_204c_9a66),
        Uuid::from_u128(0xbe72_95c0_a158_11e1_b3dd_0801_205c_9a66),
        Uuid::from_u128(0xbe72_95c0_a158_11e1_b3dd_0801_206c_9a66),
    ],
    // Glass against Stone, Metal, Glass, Wood, Flesh, Plastic, Rubber
    [
        Uuid::from_u128(0xbe72_95c0_a158_11e1_b3dd_0800_202c_9a66),
        Uuid::from_u128(0xbe72_95c0_a158_11e1_b3dd_0801_202c_9a66),
        Uuid::from_u128(0xbe72_95c0_a158_11e1_b3dd_0802_202c_9a66),
        Uuid::from_u128(0xbe72_95c0_a158_11e1_b3dd_0802_203c_9a66),
        Uuid::from_u128(0xbe72_95c0_a158_11e1_b3dd_0802_204c_9a66),
        Uuid::from_u128(0xbe72_95c0_a158_11e1_b3dd_0802_205c_9a66),
        Uuid::from_u128(0xbe72_95c0_a158_11e1_b3dd_0802_206c_9a66),
    ],
    // Wood against Stone, Metal, Glass, Wood, Flesh, Plastic, Rubber
    [
        Uuid::from_u128(0xbe72_95c0_a158_11e1_b3dd_0800_203c_9a66),
        Uuid::from_u128(0xbe72_95c0_a158_11e1_b3dd_0801_203c_9a66),
        Uuid::from_u128(0xbe72_95c0_a158_11e1_b3dd_0802_203c_9a66),
        Uuid::from_u128(0xbe72_95c0_a158_11e1_b3dd_0803_203c_9a66),
        Uuid::from_u128(0xbe72_95c0_a158_11e1_b3dd_0803_204c_9a66),
        Uuid::from_u128(0xbe72_95c0_a158_11e1_b3dd_0803_205c_9a66),
        Uuid::from_u128(0xbe72_95c0_a158_11e1_b3dd_0803_206c_9a66),
    ],
    // Flesh against Stone, Metal, Glass, Wood, Flesh, Plastic, Rubber
    [
        Uuid::from_u128(0xbe72_95c0_a158_11e1_b3dd_0800_204c_9a66),
        Uuid::from_u128(0xbe72_95c0_a158_11e1_b3dd_0801_204c_9a66),
        Uuid::from_u128(0xbe72_95c0_a158_11e1_b3dd_0802_204c_9a66),
        Uuid::from_u128(0xbe72_95c0_a158_11e1_b3dd_0803_204c_9a66),
        Uuid::from_u128(0xbe72_95c0_a158_11e1_b3dd_0804_204c_9a66),
        Uuid::from_u128(0xbe72_95c0_a158_11e1_b3dd_0804_205c_9a66),
        Uuid::from_u128(0xbe72_95c0_a158_11e1_b3dd_0804_206c_9a66),
    ],
    // Plastic against Stone, Metal, Glass, Wood, Flesh, Plastic, Rubber
    [
        Uuid::from_u128(0xbe72_95c0_a158_11e1_b3dd_0800_205c_9a66),
        Uuid::from_u128(0xbe72_95c0_a158_11e1_b3dd_0801_205c_9a66),
        Uuid::from_u128(0xbe72_95c0_a158_11e1_b3dd_0802_205c_9a66),
        Uuid::from_u128(0xbe72_95c0_a158_11e1_b3dd_0803_205c_9a66),
        Uuid::from_u128(0xbe72_95c0_a158_11e1_b3dd_0804_205c_9a66),
        Uuid::from_u128(0xbe72_95c0_a158_11e1_b3dd_0805_205c_9a66),
        Uuid::from_u128(0xbe72_95c0_a158_11e1_b3dd_0805_206c_9a66),
    ],
    // Rubber against Stone, Metal, Glass, Wood, Flesh, Plastic, Rubber
    [
        Uuid::from_u128(0xbe72_95c0_a158_11e1_b3dd_0800_206c_9a66),
        Uuid::from_u128(0xbe72_95c0_a158_11e1_b3dd_0801_206c_9a66),
        Uuid::from_u128(0xbe72_95c0_a158_11e1_b3dd_0802_206c_9a66),
        Uuid::from_u128(0xbe72_95c0_a158_11e1_b3dd_0803_206c_9a66),
        Uuid::from_u128(0xbe72_95c0_a158_11e1_b3dd_0804_206c_9a66),
        Uuid::from_u128(0xbe72_95c0_a158_11e1_b3dd_0805_206c_9a66),
        Uuid::from_u128(0xbe72_95c0_a158_11e1_b3dd_0806_206c_9a66),
    ],
];

/// `CollisionSounds.m_TerrainPart` (94-102): the one terrain id
/// `be7295c0-a158-11e1-b3dd-0807200c9a66` seven times, so every material
/// reads the same entry.
pub(crate) const TERRAIN_PART: [Uuid; 7] = [
    Uuid::from_u128(0xbe72_95c0_a158_11e1_b3dd_0807_200c_9a66),
    Uuid::from_u128(0xbe72_95c0_a158_11e1_b3dd_0807_200c_9a66),
    Uuid::from_u128(0xbe72_95c0_a158_11e1_b3dd_0807_200c_9a66),
    Uuid::from_u128(0xbe72_95c0_a158_11e1_b3dd_0807_200c_9a66),
    Uuid::from_u128(0xbe72_95c0_a158_11e1_b3dd_0807_200c_9a66),
    Uuid::from_u128(0xbe72_95c0_a158_11e1_b3dd_0807_200c_9a66),
    Uuid::from_u128(0xbe72_95c0_a158_11e1_b3dd_0807_200c_9a66),
];

/// `MaxMaterials` (47).
const MAX_MATERIALS: u8 = 7;

/// The two material normalisations (158-160 and 234-236): `int thisMaterial =
/// (int)part.Material; if (thisMaterial >= MaxMaterials) thisMaterial = 3;`.
/// The property accepts 0 through 7, but a stored or corrupted material reads
/// through the field, and anything from `Light` (7) up lands on wood.
pub(crate) fn material_index(material: u8) -> usize {
    if material >= MAX_MATERIALS {
        3
    } else {
        usize::from(material)
    }
}

/// The play gate and the speed scaling, one expression in both branches that
/// use it (177-183 and 226-232):
///
/// ```csharp
/// float vol = Math.Abs(colInfo.relativeVel);
/// if (vol < 0.2f)
///     continue;
/// vol *= vol * .0625f; // 4m/s == full volume
/// if (vol > 1.0f)
///     vol = 1.0f;
/// ```
///
/// `None` is the `continue`. The multiplication keeps the pin's order —
/// `vol * (vol * 0.0625f)`, not `(vol * vol) * 0.0625f` — and the per-step
/// `f32` rounding is what the recording pins: the odd speeds' gain bits are
/// the `f64` widening of the `f32` result (`speed-odd-13` records
/// `3FBB0A3D40000000`), where scaling in `f64` lands on different bits. The
/// gate's float compare sits behind the dispatcher's double compare (3036,
/// 3056: `Math.Abs(...) > 0.2`), which every float above 0.2 already passed,
/// so in this chain the gate never refuses what the dispatcher let through;
/// it is ported because the pin holds it inside `PartCollisionSound`.
pub(crate) fn speed_scale(relative_vel: f32) -> Option<f32> {
    let mut vol = relative_vel.abs();
    if vol < 0.2 {
        return None;
    }
    // The pin writes `vol *= vol * .0625f;` — the squaring is the scale,
    // 4 m/s being full volume. Spelled out, the product keeps the pin's
    // order visible and the compound assignment does not read as a
    // refactoring mistake.
    vol = vol * (vol * 0.0625);
    if vol > 1.0 {
        vol = 1.0;
    }
    Some(vol)
}

/// `SceneObjectGroup.CollisionSoundThrottled` (6948-6973): the group's window
/// by the struck part's or the other part's sound type — 300 ms for the
/// default (0) and script (2) volumes, 200 ms for the selected sound (1), no
/// window for any other type — answered against the group's last stamp.
///
/// A passing check stamps: the pin writes `now` at 6969 before answering
/// false, and the caller here writes it through the same callback that asked,
/// so the stamp lands where the pin's does. A throttled check does not stamp
/// (`group-298` records the untouched field).
///
/// `None` is never stamped, and never stamped passes: the answer is
/// [`f64::INFINITY`]. The pin's field starts at `0.0` (2172), but its
/// constructors overwrite that — the no-arg `SceneObjectGroup` stamps
/// `GetTimeStampMS() + 1000.0` (2240-2243) and the part constructor chains to
/// it (2251), so a freshly built group carries a second of grace and a
/// collision inside it reads a negative age, which throttles here too. The
/// constructor stamp has no single Ferroan chokepoint to ride: groups enter
/// through the store load, the rez, the link merge, the delink and the
/// crossing, and the clock the grace would stamp on is the frame's, which the
/// stored scene does not hold. A group Ferroan has not stamped therefore
/// passes where a freshly built pin group stays silent for its first second
/// and a half; [docs/found/Q611.md](../../../docs/found/Q611.md) records the
/// divergence and its citations.
pub(crate) fn collision_sound_throttled(sound_type: i8, stamp: Option<f64>, now_ms: f64) -> bool {
    let time = match stamp {
        None => f64::INFINITY,
        Some(stamp) => now_ms - stamp,
    };
    match sound_type {
        0 | 2 => time < 300.0,
        1 => time < 200.0,
        _ => false,
    }
}

/// `Util.EnvironmentTickCount` (3620-3623): `Environment.TickCount &
/// 0x3fffffff`, the low thirty bits of a millisecond clock. Ferroan's clock
/// ([`crate::motion::clock_ms`]) feeds the same mask.
pub(crate) fn tick_mask(now_ms: i64) -> i32 {
    (now_ms & 0x3fff_ffff) as i32
}

/// `Util.EnvironmentTickCountSubtract` (3635-3639): the distance between two
/// masked ticks, folded through the modulus when the borrow runs past the
/// wrap. The C# `int` subtraction wraps unchecked; the values are masked
/// ticks below 2^30, so the difference never leaves the range the fold
/// covers, and the plain addition cannot overflow.
pub(crate) fn tick_subtract(now: i32, prev: i32) -> i32 {
    let diff = now.wrapping_sub(prev);
    if diff >= 0 { diff } else { diff + 0x4000_0000 }
}

/// `SendCollisionSound`'s clamp (3145-3148), on the pin's widened `double`:
/// above 1.0 becomes 1.0, below 0.0 becomes 0.0, and a volume already at 0.0
/// stays — the negative-volume probe (`clamp-negative`) is called with gain 0,
/// which a `volume <= 0` return earlier in the chain would never reach. The
/// pin writes the two strict compares as statements; `clamp` folds the same
/// way over the whole `f64` domain, NaN passing both the pin's compares and
/// the clamp.
pub(crate) fn clamped_volume(volume: f64) -> f64 {
    volume.clamp(0.0, 1.0)
}

/// One entry of the `CollisionForSoundInfo` list (36-41) that
/// `PhysicsCollision`'s sound block builds: a collider the dispatcher let
/// past its gate, with the contact's position and relative speed.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct SoundInfo {
    /// `colliderID`: 0 is terrain, any other id names another part.
    pub collider_id: u32,
    /// `position`: the contact point the send carries.
    pub position: [f32; 3],
    /// `relativeVel`: the scaling input.
    pub relative_vel: f32,
}

/// The struck part's columns `PartCollisionSound` reads: the sound fields
/// (424-428 and their properties 1671-1729), the two flag reads
/// (`VolumeDetectActive` 310-318 and `(part.Flags & PrimFlags.Physics) == 0`
/// at 123) and the group's identity and transit mark. A group that is gone or
/// deleted never reaches this struct: the resolution in
/// [`crate::frame::Scene::collision_sound`] answers nothing for it, which is
/// the pin's `sog == null || sog.IsDeleted` guard (126-128) folded into the
/// lookup.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct PartSoundFacts {
    /// `part.LocalId`, the send receiver and the state key.
    pub local_id: u32,
    /// The group root's local id: the throttle key and the transit read.
    pub root_local_id: u32,
    /// `part.Material`.
    pub material: u8,
    /// `part.CollisionSoundType`: 0 default, 1 selected sound, 2 script
    /// volume, -1 disabled, any other value the default arm.
    pub sound_type: i8,
    /// `part.CollisionSound`.
    pub sound: Uuid,
    /// `part.CollisionSoundVolume`.
    pub volume: f32,
    /// `(part.Flags & PrimFlags.Physics) != 0` (123).
    pub physics: bool,
    /// `part.VolumeDetectActive` (312-318), the JointLP2P bit of the flags.
    pub volume_detect: bool,
    /// `sog.inTransit` (127).
    pub group_in_transit: bool,
}

/// The other part's columns (194-250): the same reads except the physics
/// flag, which the pin does not take of the other part, and the group's
/// transit mark. A null resolution skips the collider (195's
/// `if (otherPart != null)`), as the deleted-group `continue` (197-199) does.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct OtherSoundFacts {
    /// `otherPart.LocalId`, the send receiver when `doneownsound` is set.
    pub local_id: u32,
    /// The other group root's local id: that group's throttle key (207).
    pub root_local_id: u32,
    /// `otherPart.Material`.
    pub material: u8,
    /// `otherPart.CollisionSoundType`.
    pub sound_type: i8,
    /// `otherPart.CollisionSound`: the type-1 branch's sound (212).
    pub sound: Uuid,
    /// `otherPart.CollisionSoundVolume`: the type-1 and type-2 branches'
    /// volume (213, 221).
    pub volume: f32,
    /// `otherPart.VolumeDetectActive`, read at 202.
    pub volume_detect: bool,
    /// `othersog.inTransit`, read at 198.
    pub group_in_transit: bool,
}

/// One `SendCollisionSound` call the pin makes (3132-3157's entry): the
/// receiver part, the sound id and volume the selection produced, and the
/// contact position. The receiver's owner and root uuids are resolved at send
/// time, as the pin reads them off the part it is calling.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct CollisionSend {
    /// The struck part or the other part, by local id.
    pub receiver: u32,
    /// `soundID` at the call: the selection's answer.
    pub sound_id: Uuid,
    /// `volume` at the call, widened from the pin's `float` and before the
    /// clamp, which [`clamped_volume`] runs at send time.
    pub volume: f64,
    /// `colInfo.position`.
    pub position: [f32; 3],
}

/// `CollisionSounds.PartCollisionSound` (115-252) on the struck part and the
/// dispatcher's sound list, answering the sends the pin would make, in order.
///
/// `resolve_other` is `sog.Scene.GetSceneObjectPart(id)` (194): `None` skips
/// the collider, as a null part and a deleted or in-transit other group do.
/// `group_throttled` is `sog.CollisionSoundThrottled` (130, 207) against the
/// group its first argument names, checked and stamped in one call the way
/// the pin's is; the callback answers `true` for throttled.
pub(crate) fn part_collision_sound(
    struck: &PartSoundFacts,
    sound_infos: &[SoundInfo],
    resolve_other: &dyn Fn(u32) -> Option<OtherSoundFacts>,
    group_throttled: &mut dyn FnMut(u32, i8) -> bool,
) -> Vec<CollisionSend> {
    let mut sends = Vec::new();

    // 117-131, in the pin's order.
    if struck.sound_type < 0 {
        return sends;
    }
    if sound_infos.is_empty() {
        return sends;
    }
    if struck.volume_detect || !struck.physics {
        return sends;
    }
    if struck.group_in_transit {
        return sends;
    }
    if group_throttled(struck.root_local_id, struck.sound_type) {
        return sends;
    }

    // 133-154: the volume and sound the type starts from.
    let mut volume = struck.volume;
    let mut sound_id = struck.sound;
    let mut have_sound = false;
    match struck.sound_type {
        0 => {
            // The default sounds ignore the script's volume entirely.
            volume = 1.0;
        }
        1 => {
            if sound_id == INVALID_COLLISION_SOUND {
                return sends;
            }
            have_sound = true;
        }
        // 2 and the default arm both keep the script volume.
        _ => {}
    }
    if volume == 0.0 {
        return sends;
    }

    let mut done_own_sound = false;
    let this_material = material_index(struck.material);

    for info in sound_infos {
        let id = info.collider_id;
        if id == 0 {
            // Terrain (170-192). After the own sound has gone out, a terrain
            // collider does nothing: the `continue` at 191 skips the branch.
            if !done_own_sound {
                if !have_sound {
                    let Some(vol) = speed_scale(info.relative_vel) else {
                        continue;
                    };
                    sound_id = TERRAIN_PART[this_material];
                    volume *= vol;
                }
                sends.push(CollisionSend {
                    receiver: struck.local_id,
                    sound_id,
                    volume: f64::from(volume),
                    position: info.position,
                });
                done_own_sound = true;
            }
            continue;
        }

        let Some(other) = resolve_other(id) else {
            continue;
        };
        if other.group_in_transit {
            continue;
        }
        let other_type = other.sound_type;
        if other_type < 0 || other.volume_detect {
            continue;
        }

        // 205-232. With a selected sound of its own the struck part skips
        // the other group's throttle, the other part's type and the scaling
        // alike, and sends what it already holds.
        if !have_sound {
            if group_throttled(other.root_local_id, other_type) {
                continue;
            }
            if other_type == 1 {
                sound_id = other.sound;
                volume = other.volume;
                if volume == 0.0 {
                    continue;
                }
            } else {
                if other_type == 2 {
                    volume = other.volume;
                    if volume == 0.0 {
                        continue;
                    }
                }
                let Some(vol) = speed_scale(info.relative_vel) else {
                    continue;
                };
                let other_material = material_index(other.material);
                sound_id = PART_PART[this_material][other_material];
                volume *= vol;
            }
        }

        // 243-250: the first send is the struck part's, every send after it
        // the other part's — and the flag flips even when the send itself is
        // dropped at the receiver's 200 ms window, which runs at send time.
        if done_own_sound {
            sends.push(CollisionSend {
                receiver: other.local_id,
                sound_id,
                volume: f64::from(volume),
                position: info.position,
            });
        } else {
            sends.push(CollisionSend {
                receiver: struck.local_id,
                sound_id,
                volume: f64::from(volume),
                position: info.position,
            });
            done_own_sound = true;
        }
    }

    sends
}

/// `AvatarCollisionSound`'s `thisMaterial` (262): the literal 4, Flesh. An
/// avatar has no `Material` to read — `ScenePresence` is not a part — so the
/// pin fixes the row instead of deriving it, and every avatar sound reads
/// row 4 of [`PART_PART`] whatever the struck part is made of. The scaled
/// index the pin computes (`thisMatScaled = 4 * MaxMaterials`, 264) is the
/// flat array's row, which [`PART_PART`] spells as seven rows, so the row is
/// used directly. The literal is already inside the range
/// [`material_index`] normalises into, so no normalisation runs on it.
pub(crate) const AVATAR_MATERIAL: u8 = 4;

/// `AvatarCollisionSound`'s speed gate and curve (303-314), the avatar door's
/// own copy of [`speed_scale`]'s:
///
/// ```csharp
/// volume = Math.Abs(colInfo.relativeVel);
/// // Most noral collisions (running into walls, stairs)
/// // should never be heard.
/// if (volume < 3.2f)
///     continue;
/// // Cap to 0.2 times volume because climbing stairs should not be noisy
/// // Also changed scaling
/// volume *= volume * .0125f; // 4m/s == volume 0.2
/// if (volume > 0.2f)
///     volume = 0.2f;
/// ```
///
/// Every number differs from the prim door's: the gate is 3.2 m/s against
/// 0.2, the scale 0.0125 against 0.0625 and the cap 0.2 against 1.0. A port
/// that reused [`speed_scale`] here would play every contact over 0.2 m/s and
/// send a gain five times the pin's at 4 m/s.
///
/// `None` is the `continue`. The multiplication keeps the pin's order —
/// `volume * (volume * 0.0125f)` — for the same reason [`speed_scale`] does:
/// the per-step `f32` rounding is what the recording pins. At 4 m/s the pin's
/// own comment is exact and so is `f32`: `0.0125f`, `0.05f` and `0.2f` share
/// one mantissa, both multiplications are exponent shifts, and the product is
/// `0x3e4ccccd`, which is not above the cap, so 4 m/s *reaches* 0.2 rather than
/// being clamped to it. The cap first bites above 4 — 5 m/s gives 0.3125 and 8
/// m/s 0.8, both recorded as 0.2 — so a probe at 4 alone cannot tell the curve
/// from the cap, and the pair 3.9 / 4 / 8 does. The gate's float compare sits behind the
/// dispatcher's double compare (`Math.Abs(...) > 0.2`, ScenePresence.cs 7277
/// and 7296), so unlike the prim door's 0.2 gate this one does refuse what
/// the dispatcher let through — that gap between 0.2 and 3.2 is the walking
/// and stair-running range the comment says should never be heard.
pub(crate) fn avatar_speed_scale(relative_vel: f32) -> Option<f32> {
    let mut volume = relative_vel.abs();
    if volume < 3.2 {
        return None;
    }
    // The pin writes `volume *= volume * .0125f;`, which is
    // `volume * (volume * 0.0125f)`. Spelled out, the product keeps the
    // pin's order visible.
    volume = volume * (volume * 0.0125);
    if volume > 0.2 {
        volume = 0.2;
    }
    Some(volume)
}

/// The other part's columns `AvatarCollisionSound` reads (287-321): five of
/// them, and none of the group state the prim door reads. This branch takes no
/// `VolumeDetectActive` of the other part (the prim's is 202), no `inTransit`
/// of its group (197-199) and no `CollisionSoundThrottled` of it (207), so
/// those columns are absent here rather than filled with values nothing reads.
/// A part the resolution cannot answer is the pin's null `otherPart` (287),
/// which skips the collider exactly as [`OtherSoundFacts`]'s absent one does.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct AvatarOtherFacts {
    /// `otherPart.LocalId`. Every send this door makes names the *other* part:
    /// the pin calls `otherPart.SendCollisionSound` (293, 321) and never the
    /// avatar's, and `ScenePresence` has no such method — the commented-out
    /// avatar-vs-avatar branch at 325-336 calls one that does not exist.
    pub local_id: u32,
    /// `otherPart.Material` (315), the column of the flesh row.
    pub material: u8,
    /// `otherPart.CollisionSoundType`, read at 290, 292 and 297.
    pub sound_type: i8,
    /// `otherPart.CollisionSound`: the type-1 branch's sound (293).
    pub sound: Uuid,
    /// `otherPart.CollisionSoundVolume`: the type-1 gain (293) and the type-2
    /// `volmod` (299).
    pub volume: f32,
}

/// `CollisionSounds.AvatarCollisionSound` (254-338) on the dispatcher's sound
/// list, answering the sends the pin would make, in order.
///
/// The pin's first argument `av` is read for two things and only two: the null
/// check at 256 and `av.Scene.GetSceneObjectPart(id)` at 287. The caller here
/// *is* the avatar's frame and holds the scene, so `resolve_other` carries the
/// lookup and `av` has no column to contribute.
///
/// `resolve_other` is `av.Scene.GetSceneObjectPart(id)` (287): `None` skips
/// the collider, as a null part does. Unlike the prim door there is no group
/// guard behind it and no throttle to check, so nothing else can refuse.
pub(crate) fn avatar_collision_sound(
    sound_infos: &[SoundInfo],
    resolve_other: &dyn Fn(u32) -> Option<AvatarOtherFacts>,
) -> Vec<CollisionSend> {
    let mut sends = Vec::new();

    // 256-257: `collidersinfolist.Count == 0` returns. The `av == null` half
    // of the same test has no Ferroan case; the frame calling this is the
    // avatar.
    if sound_infos.is_empty() {
        return sends;
    }

    let this_material = usize::from(AVATAR_MATERIAL);

    for info in sound_infos {
        let id = info.collider_id;
        if id == 0 {
            // 278-285: terrain, "no terrain collision sounds for now". The
            // branch's whole body is the `continue`; the velocity block under
            // it is commented out. The dispatcher still builds a sound info
            // for a ground hit it let past its 0.2 gate (7273-7287), and this
            // door drops it, so the ground is the one collider the avatar's
            // list can name that never plays.
            continue;
        }

        let Some(other) = resolve_other(id) else {
            continue;
        };
        if other.sound_type < 0 {
            // 290-291: a part whose sounds a script disabled is not a surface
            // to bump into.
            continue;
        }

        if other.sound_type == 1 && other.volume > 0.0 {
            // 292-293: the selected sound at the part's own volume, verbatim —
            // no speed gate, no scaling, no material row, and no group
            // throttle. The gain is unclamped here; `SendCollisionSound`'s
            // own [0, 1] clamp runs at send time.
            sends.push(CollisionSend {
                receiver: other.local_id,
                sound_id: other.sound,
                volume: f64::from(other.volume),
                position: info.position,
            });
            continue;
        }

        // 294-302: `volmod` starts at 1.0 and a type-2 part replaces it with
        // its script's volume, refusing a zero. A type-1 part at volume 0 does
        // not reach this arm's guard — 292's `> 0f` already failed — and so
        // runs the material path below at 1.0, which is the pin's own order
        // and not a gap this port fills.
        let mut volmod = 1.0f32;
        if other.sound_type == 2 {
            volmod = other.volume;
            if volmod == 0.0 {
                continue;
            }
        }

        // 303-307: the avatar's own gate and curve, `None` being the
        // `continue`.
        let Some(volume) = avatar_speed_scale(info.relative_vel) else {
            continue;
        };
        let volume = volume * volmod;
        let other_material = material_index(other.material);
        // 313-321: the flesh row against the struck part's material (320), the
        // cap already applied at 313-314, `volmod` not yet folded in at 319.
        sends.push(CollisionSend {
            receiver: other.local_id,
            sound_id: PART_PART[this_material][other_material],
            volume: f64::from(volume),
            position: info.position,
        });
    }

    sends
}

/// The part's collision-sound runtime state, the three fields the pin keeps
/// on `SceneObjectPart` and no column carries: `m_lastColliders` (363) and
/// `m_lastLandCollide` (364), the dispatcher's started and land-start reads,
/// and `LastColSoundSentTime` (428), the 200 ms window.
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct PartSoundState {
    /// `LastColSoundSentTime` (428), a masked tick. `None` is never stamped
    /// and the window passes; the pin's constructors stamp every part at
    /// birth (465), so a collision inside 200 ms of the part's birth or a
    /// region restore is dropped there and plays here — the recorded probes
    /// age the stamp and never observe the difference, and
    /// [docs/found/Q611.md](../../../docs/found/Q611.md) records it.
    pub last_col_sound_sent_time: Option<i32>,
    /// `m_lastColliders`: the object collider ids the last delivered update
    /// named, in delivery order. A collider in the list did not start.
    pub last_colliders: Vec<u32>,
    /// `m_lastLandCollide`: the last update named terrain.
    pub last_land_collide: bool,
}
#[cfg(test)]
mod tests {
    use super::*;

    /// `Material >= MaxMaterials` lands on wood (158-160, 234-236); the
    /// property admits 0 through Light (7), but a stored or corrupted material
    /// reads through the field.
    #[test]
    fn material_index_sends_light_and_beyond_to_wood() {
        for material in 0..7u8 {
            assert_eq!(material_index(material), usize::from(material));
        }
        assert_eq!(material_index(7), 3, "Light reads as wood");
        assert_eq!(material_index(200), 3, "a stored material reads as wood");
        assert_eq!(material_index(u8::MAX), 3);
    }

    /// The three the `CollisionSound` setter derives (1702-1707), and the two
    /// keys Q504's rule can name: the all-ones one through the empty string SL
    /// reads as "suppress", and the zero one a script spells out or a fresh part
    /// already holds. Any other key is the script-defined 1.
    #[test]
    fn collision_sound_type_is_derived_from_the_key_alone() {
        assert_eq!(collision_sound_type(INVALID_COLLISION_SOUND), -1);
        assert_eq!(collision_sound_type(Uuid::nil()), 0);
        assert_eq!(
            collision_sound_type(Uuid::parse_str("9b1d5f3e-2a47-4c81-9d0e-6f2a7c4b1e35").unwrap()),
            1
        );
        // The all-ones key is not the zero key, so the setter's two tests do not
        // overlap and the order they are written in cannot matter.
        assert_ne!(INVALID_COLLISION_SOUND, Uuid::nil());
        assert_eq!(collision_sound_type(Uuid::max()), -1);
    }

    /// `SceneObjectPart.CollisionSound`'s setter (1693-1712), the rule the four
    /// restore paths run when they assign the saved uuid: the disabled uuid
    /// answers -1, the zero uuid 0 and any other 1. The recording witnesses the
    /// same derivation from the other side — `type-minus-one-skipped` and
    /// `type-one-selected` in `case avatar-collision-sound` carry the type read
    /// back off the pin after its rig set the property — and
    /// `fixtures/regionstore/objects-xml.json`'s first group carries the third
    /// case's uuid, `00000000-0000-0000-0000-0000000000bb`.
    #[test]
    fn the_saved_sound_uuid_derives_the_type_the_setter_writes() {
        assert_eq!(saved_collision_sound_type(INVALID_COLLISION_SOUND), -1);
        assert_eq!(saved_collision_sound_type(Uuid::nil()), 0);
        assert_eq!(saved_collision_sound_type(Uuid::from_u128(0xbb)), 1);
        assert_eq!(
            saved_collision_sound_type(Uuid::from_u128(0x6203)),
            1,
            "any other uuid selects the sound"
        );
    }

    /// The gate, the order and the cap, at the recording's own bits: every
    /// gain below is the `f64` widening of the `f32` result the pin recorded.
    #[test]
    fn speed_scale_keeps_the_pins_f32_rounding() {
        assert_eq!(speed_scale(0.0f32), None);
        assert_eq!(speed_scale(0.19f32), None);
        assert_eq!(speed_scale(-0.19f32), None, "the absolute value gates");
        assert_eq!(
            speed_scale(f32::from_bits(0x3E4C_CCCC)),
            None,
            "the float below 0.2 the dispatcher already refused"
        );
        // The recorded boundary, one bit above: the gain bits are the pin's.
        assert_eq!(
            f64::from(speed_scale(f32::from_bits(0x3E4C_CCCD)).expect("0.2 passes")).to_bits(),
            0x3F64_7AE1_6000_0000
        );
        assert_eq!(
            f64::from(speed_scale(1.3f32).expect("1.3")).to_bits(),
            0x3FBB_0A3D_4000_0000,
            "speed-odd-13"
        );
        assert_eq!(
            f64::from(speed_scale(2.7f32).expect("2.7")).to_bits(),
            0x3FDD_28F5_E000_0000,
            "speed-odd-27"
        );
        assert_eq!(speed_scale(1.0f32), Some(0.0625));
        assert_eq!(speed_scale(2.0f32), Some(0.25));
        assert_eq!(speed_scale(4.0f32), Some(1.0));
        assert_eq!(speed_scale(-4.0f32), Some(1.0), "the speed-negative-four");
        assert_eq!(speed_scale(8.0f32), Some(1.0), "the cap");
        assert_eq!(speed_scale(16.0f32), Some(1.0));
        assert_eq!(
            speed_scale(f32::MAX),
            Some(1.0),
            "an overflowing product caps, as the pin's infinity does"
        );
    }

    /// `EnvironmentTickCount` masks the low thirty bits;
    /// `EnvironmentTickCountSubtract` folds a negative difference through the
    /// modulus.
    #[test]
    fn the_tick_helpers_mask_and_fold_like_the_pins() {
        assert_eq!(tick_mask(0), 0);
        assert_eq!(tick_mask(1_000_000), 1_000_000);
        assert_eq!(tick_mask(0x3FFF_FFFF), 0x3FFF_FFFF);
        assert_eq!(tick_mask(0x4000_0000), 0, "the mask drops bit 30");
        assert_eq!(tick_mask(-1), 0x3FFF_FFFF);
        assert_eq!(tick_subtract(1000, 900), 100);
        assert_eq!(tick_subtract(500, 500), 0);
        assert_eq!(
            tick_subtract(900, 1000),
            -100 + 0x4000_0000,
            "a negative difference folds"
        );
        assert_eq!(tick_subtract(1, 0x3FFF_FFFF), 2, "across the modulus");
        assert_eq!(tick_subtract(0x3FFF_FFFF, 0), 0x3FFF_FFFF);
    }

    /// The clamp (3145-3148), on the pin's widened `double`.
    #[test]
    fn clamped_volume_folds_to_the_unit_interval() {
        assert_eq!(clamped_volume(2.5), 1.0);
        assert_eq!(clamped_volume(-0.5), 0.0);
        assert_eq!(clamped_volume(0.5), 0.5);
        assert_eq!(clamped_volume(0.0), 0.0);
        assert_eq!(clamped_volume(1.0), 1.0);
        assert_eq!(clamped_volume(f64::INFINITY), 1.0);
        assert_eq!(clamped_volume(f64::NEG_INFINITY), 0.0);
        // The pin's two strict compares both answer false for NaN, and so
        // does `clamp`: the value passes through both.
        assert!(clamped_volume(f64::NAN).is_nan());
    }

    /// The windows and their edges (6948-6971): 300 ms for the default and
    /// script volumes, 200 ms for the selected sound, none for any other type,
    /// and a never-stamped group passes. A future stamp — the pin's constructor
    /// grace, 2240-2243 — reads a negative age and throttles.
    #[test]
    fn the_throttle_windows_hold_their_edges() {
        let now = 1_000_000.0f64;
        for sound_type in [-1i8, 0, 1, 2, 5] {
            assert!(
                !collision_sound_throttled(sound_type, None, now),
                "type {sound_type}: never stamped passes"
            );
        }
        assert!(collision_sound_throttled(0, Some(now - 299.0), now));
        assert!(!collision_sound_throttled(0, Some(now - 300.0), now));
        assert!(collision_sound_throttled(2, Some(now - 299.0), now));
        assert!(!collision_sound_throttled(2, Some(now - 300.0), now));
        assert!(collision_sound_throttled(1, Some(now - 199.0), now));
        assert!(!collision_sound_throttled(1, Some(now - 200.0), now));
        for sound_type in [-1i8, 5, i8::MAX] {
            assert!(
                !collision_sound_throttled(sound_type, Some(now - 1.0), now),
                "type {sound_type}: no window at all"
            );
        }
        assert!(collision_sound_throttled(0, Some(now + 1000.0), now));
        assert!(collision_sound_throttled(1, Some(now + 1000.0), now));
    }

    fn struck_facts() -> PartSoundFacts {
        PartSoundFacts {
            local_id: 1,
            root_local_id: 1,
            material: 0,
            sound_type: 0,
            sound: Uuid::nil(),
            volume: 0.0,
            physics: true,
            volume_detect: false,
            group_in_transit: false,
        }
    }

    fn other_facts() -> OtherSoundFacts {
        OtherSoundFacts {
            local_id: 5,
            root_local_id: 5,
            material: 1,
            sound_type: 0,
            sound: Uuid::nil(),
            volume: 0.0,
            volume_detect: false,
            group_in_transit: false,
        }
    }

    fn terrain_info(speed: f32) -> SoundInfo {
        SoundInfo {
            collider_id: 0,
            position: [1.0, 2.0, 3.0],
            relative_vel: speed,
        }
    }

    /// The guards answer in the pin's order (117-131): a disabled part and an
    /// empty list answer before the window is checked, and a window that holds
    /// answers before the loop.
    #[test]
    fn the_guards_answer_in_the_pins_order() {
        let infos = [terrain_info(4.0)];
        // A `Cell`: the named closure borrows the counter while the test
        // reads it between calls.
        let checked = std::cell::Cell::new(0usize);
        let mut throttling = |_: u32, _: i8| {
            checked.set(checked.get() + 1);
            false
        };
        let mut disabled = struck_facts();
        disabled.sound_type = -1;
        assert!(part_collision_sound(&disabled, &infos, &|_| None, &mut throttling).is_empty());
        assert_eq!(checked.get(), 0, "117 answers before the window at 130");

        assert!(part_collision_sound(&struck_facts(), &[], &|_| None, &mut throttling).is_empty());
        assert_eq!(checked.get(), 0, "120 answers before the window");

        let mut detector = struck_facts();
        detector.volume_detect = true;
        assert!(part_collision_sound(&detector, &infos, &|_| None, &mut throttling).is_empty());
        assert_eq!(checked.get(), 0, "123 answers before the window");

        let mut still = struck_facts();
        still.physics = false;
        assert!(part_collision_sound(&still, &infos, &|_| None, &mut throttling).is_empty());
        assert_eq!(checked.get(), 0, "123 answers before the window");

        let mut crossing = struck_facts();
        crossing.group_in_transit = true;
        assert!(part_collision_sound(&crossing, &infos, &|_| None, &mut throttling).is_empty());
        assert_eq!(checked.get(), 0, "127 answers before the window");

        let mut held = |_: u32, _: i8| {
            checked.set(checked.get() + 1);
            true
        };
        assert!(part_collision_sound(&struck_facts(), &infos, &|_| None, &mut held).is_empty());
        assert_eq!(checked.get(), 1, "130 checks the window");
    }

    /// 153: a script volume of zero answers before any collider, after the
    /// window has already been checked and stamped.
    #[test]
    fn a_script_volume_of_zero_answers_after_the_window() {
        let mut checked = 0;
        let mut script = struck_facts();
        script.sound_type = 2;
        script.volume = 0.0;
        let sends = part_collision_sound(
            &script,
            &[terrain_info(4.0)],
            &|_| None,
            &mut |_: u32, _: i8| {
                checked += 1;
                false
            },
        );
        assert!(sends.is_empty());
        assert_eq!(checked, 1, "the window runs before the volume return");
    }

    /// The 140 return: a type-1 part holding the invalid uuid answers nothing.
    /// The property setters cannot produce it (an invalid sound sets the type
    /// to -1), so only a corrupted field pair reaches it — the pin answers the
    /// same, after the window.
    #[test]
    fn an_invalid_selected_sound_returns_before_the_loop() {
        let mut checked = 0;
        let mut selected = struck_facts();
        selected.sound_type = 1;
        selected.sound = INVALID_COLLISION_SOUND;
        selected.volume = 0.7;
        let sends = part_collision_sound(
            &selected,
            &[terrain_info(4.0)],
            &|_| None,
            &mut |_: u32, _: i8| {
                checked += 1;
                false
            },
        );
        assert!(sends.is_empty());
        assert_eq!(checked, 1, "130 precedes the 140 return");
    }

    /// The loop-carried volume (TRANQUILLITY_BUGS.md): terrain at 1 m/s then
    /// an other of type 0 at 2 m/s sends the product of the two scales,
    /// 0.0625 then 0.015625 — the pin never resets `volume` for an other of
    /// type 0 (194-241, recorded by `doneown-terrain-first` and
    /// `carry-two-objects`).
    #[test]
    fn the_loop_carries_the_volume_across_another_part() {
        let infos = [
            SoundInfo {
                collider_id: 0,
                position: [1.0, 2.0, 3.0],
                relative_vel: 1.0,
            },
            SoundInfo {
                collider_id: 5,
                position: [4.0, 5.0, 6.0],
                relative_vel: 2.0,
            },
        ];
        let sends = part_collision_sound(
            &struck_facts(),
            &infos,
            &|_| Some(other_facts()),
            &mut |_: u32, _: i8| false,
        );
        assert_eq!(sends.len(), 2);
        assert_eq!(sends[0].receiver, 1, "the first send is the struck part's");
        assert_eq!(sends[0].sound_id, TERRAIN_PART[0]);
        assert_eq!(sends[0].volume, 0.0625);
        assert_eq!(sends[1].receiver, 5, "the rest are the other part's");
        assert_eq!(sends[1].sound_id, PART_PART[0][1]);
        assert_eq!(sends[1].volume, 0.015625, "0.0625 carried into 0.25");
    }

    /// 205-232 with a selected sound of its own: the other group's window
    /// (207) and the other's type never gate the send, and the struck part
    /// sends what it holds. Without the selected sound the same throttled
    /// other group skips the collider and nothing plays.
    #[test]
    fn a_selected_sound_skips_the_others_type_and_window() {
        let selected = Uuid::from_u128(0x6111_1111_1111_1111_1111_1111_1111_1114);
        let mut have_sound = struck_facts();
        have_sound.sound_type = 1;
        have_sound.sound = selected;
        have_sound.volume = 0.7;
        let mut other = other_facts();
        other.sound_type = 2;
        other.volume = 0.9;
        let infos = [SoundInfo {
            collider_id: 5,
            position: [4.0, 5.0, 6.0],
            relative_vel: 4.0,
        }];
        // The window holds on the other group (5) only: the struck group's own
        // check (130) passes, as the recording's probe ages it past.
        let sends = part_collision_sound(
            &have_sound,
            &infos,
            &|_| Some(other),
            &mut |group: u32, _: i8| group == 5,
        );
        assert_eq!(
            sends.len(),
            1,
            "the throttled window cannot reach a held sound"
        );
        assert_eq!(sends[0].receiver, 1);
        assert_eq!(sends[0].sound_id, selected);
        assert_eq!(
            sends[0].volume,
            f64::from(0.7f32),
            "the send carries the volume widened from the pin's float"
        );

        let sends = part_collision_sound(
            &struck_facts(),
            &infos,
            &|_| Some(other),
            &mut |group: u32, _: i8| group == 5,
        );
        assert!(sends.is_empty(), "207 skips the collider");
    }

    /// 202: an other part that is disabled or a volume detector skips.
    #[test]
    fn a_disabled_or_detector_other_part_skips() {
        let infos = [SoundInfo {
            collider_id: 5,
            position: [4.0, 5.0, 6.0],
            relative_vel: 4.0,
        }];
        let mut disabled = other_facts();
        disabled.sound_type = -1;
        assert!(
            part_collision_sound(
                &struck_facts(),
                &infos,
                &|_| Some(disabled),
                &mut |_: u32, _: i8| false
            )
            .is_empty()
        );
        let mut detector = other_facts();
        detector.volume_detect = true;
        assert!(
            part_collision_sound(
                &struck_facts(),
                &infos,
                &|_| Some(detector),
                &mut |_: u32, _: i8| false
            )
            .is_empty()
        );
        let mut crossing = other_facts();
        crossing.group_in_transit = true;
        assert!(
            part_collision_sound(
                &struck_facts(),
                &infos,
                &|_| Some(crossing),
                &mut |_: u32, _: i8| false
            )
            .is_empty()
        );
        assert!(
            part_collision_sound(&struck_facts(), &infos, &|_| None, &mut |_: u32, _: i8| {
                false
            })
            .is_empty(),
            "195: a null other skips"
        );
    }

    // --- Q842b3 (P4.20d2c): the avatar door -------------------------------

    /// The other part [`avatar_collision_sound`] reads (287-321): five columns,
    /// and none of the group state the prim door's [`OtherSoundFacts`] carries.
    fn avatar_other(material: u8) -> AvatarOtherFacts {
        AvatarOtherFacts {
            local_id: 5,
            material,
            sound_type: 0,
            sound: Uuid::nil(),
            volume: 0.0,
        }
    }

    fn avatar_info(collider_id: u32, speed: f32) -> SoundInfo {
        SoundInfo {
            collider_id,
            position: [4.0, 5.0, 6.0],
            relative_vel: speed,
        }
    }

    /// 303-307: the avatar door's gate is 3.2 m/s against the prim door's 0.2,
    /// so the walking and stair-running range the pin's comment says should
    /// never be heard is refused here and played there. This is the one speed
    /// gate of the two that can refuse what the dispatcher let through: its
    /// float compare sits behind the dispatcher's double compare (7277, 7296),
    /// and every float above 0.2 already passed that, whereas the prim door's
    /// never does (3036, 3056).
    #[test]
    fn avatar_speed_scale_refuses_what_the_dispatcher_let_through() {
        for speed in [0.2f32, 0.5, 1.0, 3.19] {
            assert_eq!(
                avatar_speed_scale(speed),
                None,
                "{speed} m/s is under the 3.2 gate"
            );
            assert!(
                speed_scale(speed).is_some(),
                "the prim door plays {speed} m/s, which is the gap between them"
            );
        }
        assert_eq!(avatar_speed_scale(0.0), None);
        assert_eq!(
            avatar_speed_scale(-3.19),
            None,
            "303 reads Math.Abs, and this is under it either way"
        );
        assert_eq!(avatar_speed_scale(3.2).map(f32::to_bits), Some(0x3E03126F));
        assert_eq!(
            avatar_speed_scale(-3.2).map(f32::to_bits),
            avatar_speed_scale(3.2).map(f32::to_bits),
            "a negative contact lands on its positive twin's bits, so a port \
             that gated on the signed speed plays nothing here"
        );
    }

    /// The curve and the cap are two facts, and three speeds tell them apart.
    /// At 4 m/s the pin's own comment is exact: `0.0125f`, `0.05f` and `0.2f`
    /// share one mantissa, both multiplications are exponent shifts, and the
    /// product is `0x3E4CCCCD`, which is 0.2 and is *not* above the cap at 313
    /// — so 4 reaches the cap value without the cap firing, and a probe at 4
    /// alone cannot tell the curve from the cap. At 3.9 the product is below it
    /// and the answer is the product's, not a step. At 5 the product would be
    /// 0.3125 and the cap is what answers 0.2.
    #[test]
    fn the_curve_reaches_the_cap_at_four_and_the_cap_bites_above_it() {
        assert_eq!(
            avatar_speed_scale(3.9).map(f32::to_bits),
            Some(0x3E42B022),
            "3.9 is the curve's own product"
        );
        assert_ne!(
            avatar_speed_scale(3.9),
            Some(0.2),
            "and not a step to the cap"
        );
        assert_eq!(
            avatar_speed_scale(4.0),
            Some(0.2),
            "the product is exactly 0.2, so the cap does not fire"
        );
        assert_eq!(
            avatar_speed_scale(5.0),
            Some(0.2),
            "the cap, over a product of 0.3125"
        );
        assert_eq!(
            avatar_speed_scale(8.0),
            Some(0.2),
            "the cap, over a product of 0.8"
        );
    }

    /// The multiplication order is a fact the recording pins and no round speed
    /// witnesses. The pin writes `volume *= volume * .0125f`, which evaluates as
    /// `volume * (volume * 0.0125f)`; a port that squares first stores
    /// `(volume * volume) * 0.0125f`. The two agree at the gate's own boundary
    /// and the float above it, and first part company one ulp further on: at
    /// `0x404CCCCF` the pin's order stores `0x3E031271` and the reordered one
    /// `0x3E031272`. The disagreements are scattered one ulp each as far as
    /// 3.2000449, so the recording's `speed-order-ulp` probe is the only one
    /// that catches it, and this is the same witness one level down.
    #[test]
    fn avatar_speed_scale_keeps_the_pins_multiplication_order() {
        for boundary in [0x404CCCCDu32, 0x404CCCCE] {
            let speed = f32::from_bits(boundary);
            assert_eq!(
                avatar_speed_scale(speed).map(f32::to_bits),
                Some(if boundary == 0x404CCCCDu32 {
                    0x3E03126F
                } else {
                    0x3E031270
                }),
                "both orders agree at {boundary:#X}"
            );
        }
        let ulp = f32::from_bits(0x404CCCCF);
        assert_eq!(
            avatar_speed_scale(ulp).map(f32::to_bits),
            Some(0x3E031271),
            "the pin's order one ulp past the boundary, where the two part company"
        );
    }

    /// 256-257, 278-285 and 287: an empty list answers before the loop and
    /// without consulting the resolution at all; the ground is the one collider
    /// the avatar's list can name that never plays, so it never reaches the
    /// lookup either; and a part the resolution cannot answer is the pin's null
    /// `otherPart`, which skips.
    #[test]
    fn the_avatar_door_drops_the_ground_and_an_unresolved_part() {
        let looked = std::cell::Cell::new(0usize);
        let count = |_: u32| {
            looked.set(looked.get() + 1);
            Some(avatar_other(0))
        };
        assert!(avatar_collision_sound(&[], &count).is_empty());
        assert_eq!(looked.get(), 0, "256 answers before the loop");
        assert!(
            avatar_collision_sound(&[avatar_info(0, 10.0)], &count).is_empty(),
            "278-285: no terrain collision sounds for now"
        );
        assert_eq!(looked.get(), 0, "the ground never reaches 287");
        assert!(
            avatar_collision_sound(&[avatar_info(9, 10.0)], &|_| None).is_empty(),
            "287: a null other skips"
        );
        assert_eq!(looked.get(), 0);
    }

    /// 290-291: a part whose sounds a script disabled is not a surface to bump
    /// into, and the check precedes the type-1 arm, so a disabled part holding a
    /// selected sound plays nothing — while the same part one type above it
    /// does.
    #[test]
    fn a_disabled_other_part_skips_before_the_type_arms() {
        let selected = Uuid::from_u128(7);
        let mut disabled = avatar_other(0);
        disabled.sound_type = -1;
        disabled.volume = 0.7;
        disabled.sound = selected;
        assert!(
            avatar_collision_sound(&[avatar_info(5, 10.0)], &|_| Some(disabled)).is_empty(),
            "290 answers before 292"
        );
        let mut enabled = disabled;
        enabled.sound_type = 1;
        let sends = avatar_collision_sound(&[avatar_info(5, 10.0)], &|_| Some(enabled));
        assert_eq!(sends.len(), 1, "the only field that moved is the type");
        assert_eq!(sends[0].sound_id, selected);
    }

    /// 292-293: the selected sound plays at the part's own volume, verbatim — no
    /// speed gate, no scaling, no material row — and the gain is unclamped here
    /// because `SendCollisionSound`'s [0, 1] clamp runs at send time. A type-1
    /// part at zero fails 292's `> 0f` and so runs the material path below at
    /// `volmod` 1.0: the pin's own order, and the bug recorded at
    /// `docs/tranquillity-bugs/avatar-collision-sound-type-one-zero-volume.md`.
    #[test]
    fn a_selected_sound_plays_at_any_speed_and_a_zero_one_falls_through() {
        let selected = Uuid::from_u128(0x6111_1111_1111_1111_1111_1111_1111_1114);
        let mut type_one = avatar_other(0);
        type_one.sound_type = 1;
        type_one.sound = selected;
        type_one.volume = 0.7;
        let sends = avatar_collision_sound(&[avatar_info(5, 0.5)], &|_| Some(type_one));
        assert_eq!(sends.len(), 1, "0.5 m/s is under the gate and still plays");
        assert_eq!(sends[0].sound_id, selected);
        assert_eq!(sends[0].receiver, 5, "293 calls the other part's send");
        assert_eq!(sends[0].position, [4.0, 5.0, 6.0]);
        assert_eq!(
            sends[0].volume,
            f64::from(0.7f32),
            "the part's own volume, unclamped and unscaled"
        );

        let mut quiet = type_one;
        quiet.volume = 0.0;
        let sends = avatar_collision_sound(&[avatar_info(5, 10.0)], &|_| Some(quiet));
        assert_eq!(
            sends.len(),
            1,
            "292's guard failed, so the material path ran"
        );
        assert_eq!(
            sends[0].sound_id,
            PART_PART[usize::from(AVATAR_MATERIAL)][0],
            "the flesh row, not the selected sound"
        );
        assert_eq!(
            sends[0].volume,
            f64::from(0.2f32),
            "the curve at 10 m/s, capped, at volmod 1.0"
        );
    }

    /// 296-302 and 319: `volmod` starts at 1.0, a type-2 part replaces it with
    /// its script's volume and refuses a zero, and every other type keeps 1.0.
    /// The cap is applied at 313 *before* `volmod` multiplies, so a type-2 part
    /// at volume 2 answers 0.4 and not 0.2 — and a part that clamped after the
    /// product would answer 1.0 at send time instead.
    #[test]
    fn volmod_multipplies_after_the_cap_and_a_zero_type_two_skips() {
        let mut script = avatar_other(0);
        script.sound_type = 2;
        script.volume = 2.0;
        let sends = avatar_collision_sound(&[avatar_info(5, 8.0)], &|_| Some(script));
        assert_eq!(sends.len(), 1);
        assert_eq!(
            sends[0].volume,
            f64::from(0.4f32),
            "0.2 capped at 313, then volmod 2.0 at 319"
        );

        let mut zero = script;
        zero.volume = 0.0;
        assert!(
            avatar_collision_sound(&[avatar_info(5, 8.0)], &|_| Some(zero)).is_empty(),
            "300: a script volume of zero skips"
        );

        let mut other_type = avatar_other(0);
        other_type.sound_type = 5;
        other_type.volume = 2.0;
        let sends = avatar_collision_sound(&[avatar_info(5, 8.0)], &|_| Some(other_type));
        assert_eq!(
            sends[0].volume,
            f64::from(0.2f32),
            "297: only type 2 reads the volume"
        );
    }

    /// 315-317 and 320: the flesh row against the struck part's material. The
    /// avatar has no material of its own — `ScenePresence` is not a part — so
    /// the row is fixed at 4 whatever the other part is made of, and a port that
    /// read the struck part's row as the prim door does sends a different uuid
    /// for every material but Flesh.
    #[test]
    fn the_avatar_door_reads_the_flesh_row_whatever_the_other_part_is() {
        for material in [0u8, 1, 3, 6, 7, 200] {
            let sends =
                avatar_collision_sound(&[avatar_info(5, 4.0)], &|_| Some(avatar_other(material)));
            assert_eq!(sends.len(), 1, "material {material}");
            assert_eq!(
                sends[0].sound_id,
                PART_PART[usize::from(AVATAR_MATERIAL)][material_index(material)],
                "material {material} reads the flesh row, normalised as 234-236 does"
            );
        }
        assert_ne!(
            PART_PART[usize::from(AVATAR_MATERIAL)][0],
            PART_PART[0][0],
            "row 4 differs from row 0, so this tells the two doors apart"
        );
    }

    /// Every send names the *other* part and keeps the delivery's order: 293 and
    /// 321 call `otherPart.SendCollisionSound` and never the avatar's, and the
    /// commented-out avatar-vs-avatar branch at 325-336 calls a method
    /// `ScenePresence` does not have.
    #[test]
    fn the_sends_keep_the_delivery_order_and_name_the_other_part() {
        let mut second = avatar_other(6);
        second.local_id = 7;
        let mut far = avatar_info(7, 4.0);
        far.position = [7.0, 8.0, 9.0];
        let sends = avatar_collision_sound(&[avatar_info(5, 8.0), far], &|id| match id {
            5 => Some(avatar_other(0)),
            7 => Some(second),
            _ => None,
        });
        assert_eq!(
            sends.iter().map(|send| send.receiver).collect::<Vec<_>>(),
            vec![5, 7]
        );
        assert_eq!(
            sends
                .iter()
                .map(|send| send.position)
                .collect::<Vec<[f32; 3]>>(),
            vec![[4.0, 5.0, 6.0], [7.0, 8.0, 9.0]]
        );
    }
}
