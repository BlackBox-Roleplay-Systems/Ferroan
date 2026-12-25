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

// Ported to Rust for Ferroan from
//   Source/OpenSim.Framework/RegionSettings.cs
//     (SpawnPoint 32-98: SetLocation 38-56, GetLocation 58-69; the
//       TelehubObject property 481-484 and l_SpawnPoints 486-517, whose
//       AddSpawnPoint has no cap and whose RemoveSpawnPoint has no bounds
//       check)
//   Source/OpenSim.Region.CoreModules/World/Estate/TelehubManager.cs
//     (Connect 48-54, Disconnect 57-65, AddSpawnPoint 68-81 and
//       RemoveSpawnPoint 84-91)
//   Source/OpenSim.Region.CoreModules/World/Estate/EstateManagementModule.cs
//     (HandleOnEstateManageTelehub 1573-1616 and SendTelehubInfo 2413-2443)
//   Source/OpenSim.Region.Framework/Scenes/SceneObjectGroup.cs
//     (Name 594-599, GroupRotation 634-638, AbsolutePosition 931-934)
//   OpenSim-NGC/OpenSim-Tranquillity
//    7dbaf74dd6d4c520d31875b7e37a31fade29323a
// Ferroan changes: Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

//! The telehub: the five commands the (260) `telehub` method raises, the
//! spawn-point offsets they store, and the two columns a `Save()` persists.
//!
//! `HandleOnEstateManageTelehub` (`EstateManagementModule.cs` 1573-1616) is a
//! `switch` over the command word and then one call at 1614-1615 that answers
//! the viewer whoever ran. Two of its arms `return` instead of `break` — the
//! null part of `connect` (1586) and of `spawnpoint add` (1601) — and those
//! two skip the reply, which is the only way the handler answers nothing.
//! Everything else falls to 1614, including an unknown word (1610-1611) and
//! `delete` on a region with no telehub (`Disconnect`'s nil guard,
//! `TelehubManager.cs` 59-60, returns before its `Save()` but the `break`
//! still runs).
//!
//! The four mutators are `TelehubManager`'s (48-91), and each ends with
//! `RegionSettings.Save()` — the pin's inline `OnSave?.Invoke`
//! (`RegionSettings.cs` 120-123), which the region's write worker runs. Three
//! of the four have a guard before it: `AddSpawnPoint` answers when the stored
//! object is nil (70-71) or when that object is no longer in the scene (74-75),
//! and `RemoveSpawnPoint` answers when it is nil (86-87). `Connect` (48-54)
//! has none: it clears the list, assigns the object and saves.
//!
//! `RegionSettings.RemoveSpawnPoint` (501-504) is `l_SpawnPoints.RemoveAt`
//! with no bounds check, so an index past the end, an index equal to the count
//! and a negative index all throw `ArgumentOutOfRangeException`. The cast that
//! produces the index is `(int)param1` at `EstateManagementModule.cs` 1607, so
//! `param1 = 0xFFFFFFFF` arrives as `int.MinValue`. The throw is caught nowhere
//! on the chain — not by the handler, not by `TelehubManager`, not by the event
//! dispatcher — so it escapes to the packet job queue, which logs it and
//! continues (`JobEngine.cs` 218-252): nothing is stored, no reply goes out and
//! the connection lives. [`TelehubStop::SpawnPointIndex`] is that.
//!
//! The spawn offsets are **not** region coordinates. `SpawnPoint` holds a yaw,
//! a pitch and a distance relative to the telehub object
//! (`RegionSettings.cs` 32-36, and the comment at 491-494), `SetLocation`
//! (38-56) turns an absolute position into the three and `GetLocation` (58-69)
//! turns them back. `SendTelehubInfo` (2424-2427) sends each as
//! `sp.GetLocation(Vector3.Zero, Quaternion.Identity)` — the direction and the
//! distance with nothing turned and nothing added — and the viewer reads them
//! against the same packet's `TelehubPos` and `TelehubRot`.
//!
//! Both conversions are transcribed from OpenMetaverse 1.2.9's operators, the
//! package Pin10 binds (`Directory.Build.props` 30-34), and neither is the
//! closed form. `Vector3 * Quaternion` is the matrix rotation
//! [`crate::obb::rotate_vec`] transcribes bit for bit; `Quaternion.CreateFromEulers`
//! is the half-angle product of the three axis rotations, and
//! `Vector3.Normalize` guards on a length squared above 1e-6 and answers the
//! zero vector rather than a NaN, so an offset of no length stores a yaw of 0,
//! a **negative zero** pitch and a distance of 0. The fixture
//! `fixtures/telehub/observations.json` measures both over literal cases and
//! the replay in [`crate::frame`] compares bit for bit.
//!
//! Two bounds are Ferroan's and not the pin's. `l_SpawnPoints.Add` (495-498)
//! has no cap, so a viewer could fill the region's rows without limit; this
//! module refuses the add at [`crate::settings::MAX_SPAWN_POINTS`] and reports
//! `region.spawn-points`, the id the store load and the settings writer already
//! bound ([docs/limits/region.spawn-points.md](../../../docs/limits/region.spawn-points.md)).
//! And the reply's spawn-point count is one byte on the wire — the pin casts it
//! with `(byte)SpawnPointBlock.Length` — so the 256th row is invisible to the
//! viewer on both sides; that one is reproduced, not added
//! ([docs/found/Q743.md](../../../docs/found/Q743.md)).
//!
//! The swap of `RegionInfo.RegionSettings` for the region's own row store is
//! P2.0e4.w2 and is **not** here: the frame mutates its installed copy and
//! answers with the two columns a `Save()` would persist, and the region's
//! write worker stores them.

use crate::obb::rotate_vec;
use crate::settings::{MAX_SPAWN_POINTS, SpawnPoint};
use uuid::Uuid;

/// `Vector3.UnitX`, the direction `GetLocation` (58-69) turns.
const UNIT_X: [f32; 3] = [1.0, 0.0, 0.0];

/// One (260) `telehub` command, parsed at the circuit's word and run by the
/// frame.
///
/// [`TelehubCommand::InfoUi`] and [`TelehubCommand::Unknown`] run the same
/// nothing — 1579-1580's empty case and 1610-1611's `default` — and differ
/// only in what the packet case converted before it: `info ui` reads no second
/// parameter block (`LLClientView.cs` 11278) and an unknown word does.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum TelehubCommand {
    /// `case "info ui"` (1579-1580): no mutation, and the reply at 1614.
    InfoUi,
    /// `case "connect"` (1582-1590): `TelehubManager.Connect` on the addressed
    /// part's group.
    Connect,
    /// `case "delete"` (1592-1595): `TelehubManager.Disconnect`.
    Delete,
    /// `case "spawnpoint add"` (1597-1603): `TelehubManager.AddSpawnPoint` on
    /// the addressed part's absolute position.
    SpawnPointAdd,
    /// `case "spawnpoint remove"` (1605-1608):
    /// `TelehubManager.RemoveSpawnPoint` on `(int)param1`.
    SpawnPointRemove,
    /// `default` (1610-1611): no mutation, and the reply at 1614.
    Unknown,
}

impl TelehubCommand {
    /// The `switch` (1577-1612), which matches the five words exactly and
    /// sends everything else to its `default`. The word arrives already
    /// decoded — `Utils.BytesToString` drops one trailing NUL and reads the
    /// rest as lossy UTF-8 — so a name that differs by case, by a second NUL
    /// or by any other byte is [`TelehubCommand::Unknown`].
    pub fn parse(word: &str) -> Self {
        match word {
            "info ui" => Self::InfoUi,
            "connect" => Self::Connect,
            "delete" => Self::Delete,
            "spawnpoint add" => Self::SpawnPointAdd,
            "spawnpoint remove" => Self::SpawnPointRemove,
            _ => Self::Unknown,
        }
    }
}

/// One telehub command for the frame to run: who asked, which of the five it
/// is, and the `param1` the packet case converted.
///
/// `param1` is a **local prim id** for [`TelehubCommand::Connect`] and
/// [`TelehubCommand::SpawnPointAdd`] (`Scene.GetSceneObjectPart((uint)param1)`,
/// 1584 and 1599) and a **list index** for [`TelehubCommand::SpawnPointRemove`]
/// (`RemoveSpawnPoint((int)param1)`, 1607). The circuit has already reduced it
/// to `Convert.ToUInt32` or to zero (`LLClientView.cs` 11280-11284), so a word
/// that will not convert is a zero and not a refusal.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TelehubInput {
    /// The authenticated viewer of the circuit the packet arrived on. The pin
    /// hands the handler `messagePacket.AgentData.AgentID` (11288) and answers
    /// `client` (1614), the same viewer; the delegate's `senderID` parameter is
    /// never read.
    pub agent: Uuid,
    /// The command word, parsed.
    pub command: TelehubCommand,
    /// `param1` (11276-11285).
    pub param1: u32,
}

/// The two columns a command leaves on `RegionSettings` and its `Save()`
/// persists (`RegionSettings.cs` 481-484 and 486-517).
///
/// Both always travel together. `Connect` (48-54) clears the list and assigns
/// the object in one call before one `Save()`, `Disconnect` (57-65) nils the
/// object and clears the list the same way, and the two spawn-point mutators
/// (68-91) change the list only, so a save that carried one without the other
/// would store a state the pin never had.
#[derive(Clone, Debug, PartialEq)]
pub struct TelehubSave {
    /// `RegionSettings.TelehubObject` after the command: the connected group's
    /// uuid, or the nil uuid after a `Disconnect` that ran.
    pub telehub_object: Uuid,
    /// `RegionSettings.l_SpawnPoints` after the command, in the order the list
    /// holds them and the order `spawnpoint remove` addresses.
    pub spawn_points: Vec<SpawnPoint>,
}

/// Why a command answered nothing, which is the handler's two `return`s and
/// the pin's one uncaught throw.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TelehubStop {
    /// `return` at 1586 or 1601: `Scene.GetSceneObjectPart((uint)param1)`
    /// answered null, so nothing was stored and no reply went out. Ferroan's
    /// part read answers nothing for the same three reasons the pin's does —
    /// an unknown local id, a part whose group is gone, and a part the scene
    /// no longer holds (`SceneGraph.cs` 1268-1287).
    PartMissing,
    /// `RegionSettings.RemoveAt` (503) threw `ArgumentOutOfRangeException`:
    /// the index is past the end, equal to the count, or negative. Nothing was
    /// stored, no reply went out, and the region logs the refusal instead of
    /// the job queue logging the exception.
    SpawnPointIndex,
}

/// What one telehub command did, for the region's write worker and the
/// replay's assertions.
///
/// The two columns travel with every answer and not only with a saved one,
/// because the pin's `RegionSettings` holds them whether or not a `Save()` ran
/// and the fixture records them for every case. A command a guard refused
/// leaves them as they were, which is how the stale-uuid cases read: the group
/// is gone, the reply says so, and the stored object still names it.
#[derive(Clone, Debug, PartialEq)]
pub struct TelehubOutcome {
    /// Whether the handler reached 1614 and the `TelehubInfo` packet went to
    /// this viewer.
    pub replied: bool,
    /// [`TelehubStop::PartMissing`] or [`TelehubStop::SpawnPointIndex`], and
    /// `None` when the handler answered.
    pub stopped: Option<TelehubStop>,
    /// The two columns the command left on `RegionSettings`
    /// (`RegionSettings.cs` 481-484, 486-517).
    pub state: TelehubSave,
    /// Whether `RegionSettings.Save()` ran. `TelehubManager`'s four mutators
    /// each end with one (48-91), and the guards ahead of them
    /// (`TelehubManager.cs` 59-60, 70-75 and 86-87) return before it; an
    /// [`TelehubCommand::InfoUi`], a [`TelehubCommand::Unknown`] and a
    /// [`TelehubCommand::Delete`] the nil guard answered never reach one.
    pub saved: bool,
}

/// `SpawnPoint.SetLocation` (`RegionSettings.cs` 38-56): an absolute position
/// becomes the yaw, the pitch and the distance the list stores.
///
/// `pos` and `rot` are the **telehub group's** `AbsolutePosition` and
/// `GroupRotation` (`TelehubManager.cs` 78), not the addressed part's, and
/// `point` is the addressed part's `AbsolutePosition` (1602).
///
/// The three steps are the pin's and in its order. The distance is the offset's
/// length taken **before** the normalise (42-43), so it is the true world
/// distance and not 1. The rotation is conjugated by negating `w` (47) — the
/// local frame's direction — and the offset is then normalised (49), which
/// guards on a length squared above 1e-6 and answers the zero vector rather
/// than a NaN ([`normalize_guarded`]). The yaw is `atan2(y, x)` (52) and the
/// pitch is **minus** `atan2(z, sqrt(x² + y²))` (55), so an offset straight up
/// stores a pitch of `-π/2`.
///
/// A zero-length offset stores `yaw = 0`, `pitch = -0` and `distance = 0`:
/// `atan2(0, 0)` is `0` and the negation at 55 makes the pitch a negative zero,
/// which the fixture records and the replay compares.
pub(crate) fn set_location(pos: [f32; 3], rot: [f32; 4], point: [f32; 3]) -> SpawnPoint {
    // 42: `Vector3 offset = point - pos`, component-wise.
    let offset = [point[0] - pos[0], point[1] - pos[1], point[2] - pos[2]];
    let distance = length(offset);
    // 47: `rot.W = -rot.W`, the conjugate of a unit quaternion, which turns the
    // offset into the group's own frame. The caller's `rot` is untouched, as
    // the pin's is — a struct passed by value.
    let conjugate = [rot[0], rot[1], rot[2], -rot[3]];
    let mut offset = rotate_vec(offset, conjugate);
    offset = normalize_guarded(offset);
    SpawnPoint {
        distance,
        // 52: `MathF.Atan2(offset.Y, offset.X)`.
        yaw: offset[1].atan2(offset[0]),
        // 55: `-MathF.Atan2(offset.Z, MathF.Sqrt(offset.X * offset.X + offset.Y * offset.Y))`.
        pitch: -offset[2].atan2((offset[0] * offset[0] + offset[1] * offset[1]).sqrt()),
    }
}

/// `SpawnPoint.GetLocation` (`RegionSettings.cs` 58-69): the stored three
/// become a world position.
///
/// `SendTelehubInfo` (2426) calls it with `Vector3.Zero` and
/// `Quaternion.Identity`, so the answer is the direction and the distance and
/// nothing else — the telehub's own position and rotation are in the same
/// packet as `TelehubPos` and `TelehubRot` and the viewer combines them. The
/// two-argument form is here because `TelehubManager` never calls it and the
/// region's own read-back would otherwise have no transcription to compare.
///
/// 60-63 build the direction as `(UnitX * p) * y` — pitch first, then yaw, the
/// left-associative reading of `Vector3.UnitX * p * y` — with `p` the pitch in
/// `CreateFromEulers`'s second slot and `y` the yaw in its third. 64 scales by
/// the distance and 66 turns by the **un-conjugated** group rotation, the
/// forward direction, against `SetLocation`'s conjugate.
pub(crate) fn get_location(spawn: &SpawnPoint, pos: [f32; 3], rot: [f32; 4]) -> [f32; 3] {
    // 60: `Quaternion.CreateFromEulers(0, 0, Yaw)`, the yaw in the Z slot.
    let y = create_from_eulers(0.0, 0.0, spawn.yaw);
    // 61: `Quaternion.CreateFromEulers(0, Pitch, 0)`, the pitch in the Y slot.
    let p = create_from_eulers(0.0, spawn.pitch, 0.0);
    // 63: `Vector3.UnitX * p * y`, left-associative.
    let dir = rotate_vec(rotate_vec(UNIT_X, p), y);
    // 64: `dir * Distance`, the component-wise scale.
    let offset = [
        dir[0] * spawn.distance,
        dir[1] * spawn.distance,
        dir[2] * spawn.distance,
    ];
    // 66 and 68: `offset *= rot`, then `pos + offset`.
    let offset = rotate_vec(offset, rot);
    [pos[0] + offset[0], pos[1] + offset[1], pos[2] + offset[2]]
}

/// `Quaternion.CreateFromEulers(roll, pitch, yaw)` (OpenMetaverse 1.2.9,
/// `Quaternion.cs` 832-855), the half-angle product the three axis rotations
/// give.
///
/// The argument order is the pin's and is **not** the usual one: the first
/// argument is roll about X, the second pitch about Y and the third yaw about
/// Z (`GetLocation` 60-61 relies on it). The four components are written in the
/// package's own operation order, multiplications left-associative, because a
/// regrouping rounds differently and the fixture compares bits.
///
/// The package throws `ArgumentException` above `Utils.TWO_PI` in any argument
/// and never checks a negative or a larger magnitude; [`SpawnPoint`] holds only
/// what [`set_location`] computed, which is within `±π` and `±π/2`, so the
/// guard has no input to refuse here and is not ported.
pub(crate) fn create_from_eulers(roll: f32, pitch: f32, yaw: f32) -> [f32; 4] {
    let r = roll * 0.5;
    let (at_cos, at_sin) = (r.cos(), r.sin());
    let p = pitch * 0.5;
    let (left_cos, left_sin) = (p.cos(), p.sin());
    let y = yaw * 0.5;
    let (up_cos, up_sin) = (y.cos(), y.sin());
    let at_left_cos = at_cos * left_cos;
    let at_left_sin = at_sin * left_sin;
    [
        at_sin * left_cos * up_cos + at_cos * left_sin * up_sin,
        at_cos * left_sin * up_cos - at_sin * left_cos * up_sin,
        at_left_cos * up_sin + at_left_sin * up_cos,
        at_left_cos * up_cos - at_left_sin * up_sin,
    ]
}

/// `Vector3.Normalize()` (OpenMetaverse 1.2.9, `Vector3.cs` 224-268), in place.
///
/// The guard is on the length **squared** above `1e-6f`, so an offset shorter
/// than a millimetre is zeroed with it and not merely an exact zero, and there
/// is no division by zero and no NaN on either side of it. Above the guard the
/// package's SSE4.1 path divides each component by the square root
/// (`Sse.Divide(ma, Sse.Sqrt(mb))`) while its scalar path multiplies by the
/// reciprocal of the square root (`1f / MathF.Sqrt(factor)`); the two differ in
/// the last bit, and the fixture measures which one this host's CPU takes
/// and the replay compares against it.
pub(crate) fn normalize_guarded(v: [f32; 3]) -> [f32; 3] {
    let factor = v[0] * v[0] + v[1] * v[1] + v[2] * v[2];
    if factor > 1e-6 {
        let root = factor.sqrt();
        [v[0] / root, v[1] / root, v[2] / root]
    } else {
        [0.0, 0.0, 0.0]
    }
}

/// `Vector3.Length()` (OpenMetaverse 1.2.9, `Vector3.cs` 194-205): the plain
/// square root of the sum of the squares, with no guard and no epsilon.
pub(crate) fn length(v: [f32; 3]) -> f32 {
    (v[0] * v[0] + v[1] * v[1] + v[2] * v[2]).sqrt()
}

/// The bound a `spawnpoint add` runs into, as the number of rows the list would
/// hold had the pin appended.
pub(crate) fn spawn_points_overflow(len: usize) -> bool {
    len >= usize::try_from(MAX_SPAWN_POINTS).unwrap_or(usize::MAX)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The zero-length offset of `SetLocation` 42-49: `atan2(0, 0)` is 0 and
    /// the negation at 55 leaves the pitch a negative zero, which the fixture
    /// records as `-0.0` and the replay compares bit for bit.
    #[test]
    fn a_zero_offset_stores_a_zero_yaw_a_negative_zero_pitch_and_a_zero_distance() {
        let spawn = set_location([10.0, 20.0, 30.0], [0.0, 0.0, 0.0, 1.0], [10.0, 20.0, 30.0]);
        assert_eq!(spawn.distance, 0.0);
        assert_eq!(spawn.yaw, 0.0);
        assert!(
            spawn.pitch.is_sign_negative(),
            "the pitch is -0, as 55's negation leaves it"
        );
        assert_eq!(spawn.pitch.to_bits(), (-0.0f32).to_bits());
        // 68: `Vector3.Zero + (0, 0, 0)` is the zero vector, and the fixture
        // measures the same answer from the pin's own `GetLocation`.
        assert_eq!(
            get_location(&spawn, [0.0, 0.0, 0.0], [0.0, 0.0, 0.0, 1.0]),
            [0.0, 0.0, 0.0]
        );
    }

    /// `GetLocation` 58-69 with the identity rotation is the direction and the
    /// distance and nothing else, which is what `SendTelehubInfo` 2426 sends: 63
    /// and 64 make the offset the direction scaled by the distance, 66's
    /// `offset *= rot` is the identity, and 68 adds the position. Every row is
    /// the fixture's own — all six `get-*` rows the recording took with an
    /// identity rotation, each with the position the pin answered — so no
    /// direction is computed here and no row is skipped. The five `get-*` rows
    /// left out carry a rotation, which 66 applies and this row is not about.
    // The lint fires on `3.141_592_7`, which is the recording's own
    // seven-decimal `atan2` answer for `get-minus-x` and `set-minus-x` and not
    // `f32::consts::PI`: the constant is 3.14159274101… and the row's whole
    // claim is the recorded decimal expanded, so the lint's suggestion would
    // substitute a number the pin never produced. The allow is this function's
    // own and the reason is this paragraph, the shape
    // `scene_sun_moon_day.rs`'s light direction takes.
    #[allow(clippy::approx_constant)]
    #[test]
    fn an_identity_rotation_sends_the_direction_and_the_distance_alone() {
        // One recorded `get-*` row: the fixture's name, the position it started
        // from, the stored yaw, pitch and distance, and the position the pin
        // answered.
        struct Row {
            name: &'static str,
            pos: [f32; 3],
            yaw: f32,
            pitch: f32,
            distance: f32,
            answer: [f32; 3],
        }

        let identity = [0.0, 0.0, 0.0, 1.0];
        let rows = [
            Row {
                name: "get-plus-x",
                pos: [64.0, 96.0, 30.0],
                yaw: 0.0,
                pitch: 0.0,
                distance: 10.0,
                answer: [74.0, 96.0, 30.0],
            },
            Row {
                name: "get-plus-y",
                pos: [64.0, 96.0, 30.0],
                yaw: 1.570_796_4,
                pitch: 0.0,
                distance: 10.0,
                answer: [64.0, 106.0, 30.0],
            },
            Row {
                name: "get-minus-x",
                pos: [64.0, 96.0, 30.0],
                yaw: 3.141_592_7,
                pitch: 0.0,
                distance: 10.0,
                answer: [54.0, 96.0, 30.0],
            },
            Row {
                name: "get-up",
                pos: [64.0, 96.0, 30.0],
                yaw: 0.0,
                pitch: -1.570_796_4,
                distance: 10.0,
                answer: [64.0, 96.0, 40.0],
            },
            Row {
                name: "get-down",
                pos: [64.0, 96.0, 30.0],
                yaw: 0.0,
                pitch: 0.785_398_2,
                distance: 10.0,
                answer: [71.071_07, 96.0, 22.928_932],
            },
            Row {
                name: "get-negative-distance",
                pos: [64.0, 96.0, 30.0],
                yaw: 0.0,
                pitch: 0.0,
                distance: -10.0,
                answer: [54.0, 96.0, 30.0],
            },
        ];
        for row in &rows {
            let spawn = SpawnPoint {
                yaw: row.yaw,
                pitch: row.pitch,
                distance: row.distance,
            };
            let got = get_location(&spawn, row.pos, identity);
            // The recording's decimals carry seven significant digits, so the
            // comparison is loose by 1e-4 — four orders below the ten-metre
            // distance these rows carry and one above that rounding.
            for axis in 0..3 {
                assert!(
                    (got[axis] - row.answer[axis]).abs() < 1e-4,
                    "{}: yaw {} pitch {} distance {} gave {got:?}, the recording answers {:?}",
                    row.name,
                    row.yaw,
                    row.pitch,
                    row.distance,
                    row.answer
                );
            }
        }
    }

    /// The round trip (`RegionSettings.cs` 38-56 and 58-69) makes: a point's
    /// offset comes back as the point, to within the float the two conversions
    /// keep.
    ///
    /// **These literals are not the fixture's and this is not a pin answer.**
    /// None of the seven offsets below, and no rotation but this test's own
    /// `create_from_eulers(0.1, 0.2, 0.3)`, occurs in
    /// `fixtures/telehub/observations.json`, whose four rotations are the
    /// identity and three turned ones — none of them a `(0.1, 0.2, 0.3)` euler
    /// composition — and whose `set-*` offsets are the zero, the unit axes,
    /// `(0, 0, ±3)`, the sub-millimetre guard at `0.0001`, the `(2, 2, 2.5)`
    /// diagonal and the thirty-metre arm.
    ///
    /// The fixture records the pin answering each half of the pair separately —
    /// `set_location` against `expected.set`, `get_location` against
    /// `expected.get` — and never the two composed, so the composition has no
    /// recorded answer to be checked against and none is claimed here.
    ///
    /// What this test measures is therefore Ferroan's own pair against its own
    /// input, which proves nothing about the pin on its own. The pin's witness
    /// for both halves is `the_recorded_conversions_are_the_transcriptions_own`
    /// (`frame/tests/telehub_replay.rs` 251); this test's share is the shapes
    /// the recording does not carry — the two-metre axis offsets, the `(2, 2, 2)`
    /// diagonal beside the fixture's `(2, 2, 2.5)`, the negative `(-2, -1, 1)`,
    /// the hundred-metre `(-15, -19.75, 70)`, the half-metre fractions, and each
    /// of them composed with a turned rotation rather than the identity.
    #[test]
    fn a_point_comes_back_where_it_was_put() {
        let rot = create_from_eulers(0.1, 0.2, 0.3);
        let pos = [10.0_f32, 20.0, 30.0];
        for point in [
            [12.0_f32, 20.0, 30.0],
            [10.0, 22.0, 30.0],
            [10.0, 20.0, 32.0],
            [12.0, 22.0, 32.0],
            [8.0, 19.0, 31.0],
            [-5.0, 0.25, 100.0],
            [10.5, 20.5, 30.0],
        ] {
            let spawn = set_location(pos, rot, point);
            let back = get_location(&spawn, pos, rot);
            for axis in 0..3 {
                assert!(
                    (back[axis] - point[axis]).abs() < 1e-3,
                    "{point:?} came back as {back:?} through {spawn:?}"
                );
            }
        }
    }

    /// The bound `spawnpoint add` runs into, at [`MAX_SPAWN_POINTS`] rows and
    /// one row past it.
    #[test]
    fn the_bound_is_the_settings_rows_and_one_row_past() {
        let bound = usize::try_from(MAX_SPAWN_POINTS).expect("256 fits a usize");
        assert!(!spawn_points_overflow(bound - 1));
        assert!(spawn_points_overflow(bound));
        assert!(spawn_points_overflow(bound + 1));
    }
}
