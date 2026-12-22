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
// From HalcyonGrid/phlox (Source/Halcyon.Phlox/VM/PostedEvent.cs and
// Source/Halcyon.Phlox/VM/DetectVariables.cs, commit e805a56).
// Licence: Apache License 2.0, see ThirdPartyLicenses/Phlox.txt and
// licenses/Phlox.txt. Modified 2026 by Legion Builds. This file was changed:
// it keeps the detect array a posted event carries as a Rust record type,
// with the fields the P4.5 row and the recording name and the getters' read
// rule under them. It is not the VM.
//
// Ported to Rust for Ferroan from
//   Source/OpenSim.Region.ScriptEngine.Shared/Helpers.cs
//     (DetectParams: the type flags at 97–101, the constructor defaults at
//      103–116, initializeSurfaceTouch at 156–164, the Populate position copy
//      at 203, and EventParams at 323)
//   Source/Phlox.ScriptEngine/LSLSystemAPI.cs
//     (GetDetect at 5196–5199, InvalidDetect, and the llDetected* getters at
//      5215–5253)
//   Source/Phlox.ScriptEngine/PhloxEngine.cs
//     (PostScriptEvent attaching the DetectVars at 1790, ConvertDetectParams
//      at 2477–2510)
//   Source/InWorldz.Phlox/VM/PostedEvent.cs (the DetectVariables[] at 22)
//   Source/InWorldz.Phlox/VM/DetectVariables.cs (the Pos and TouchPos fields)
//   Source/OpenSim.Region.ScriptEngine.YEngine/XMRInstCtor.cs
//     (the Queue case's <detect> read at 979-1044, the ten fields the reader
//      assigns at 1028-1038 and the key's TryParse at 1025-1026, P4.13b/Q248)
//   OpenSim-NGC/OpenSim-Tranquillity @ 7dbaf74dd6d4c520d31875b7e37a31fade29323a
// The C# sources are not copied; the notices above are kept as
// docs/PORTING.md requires.
// Ferroan changes: Copyright (c) 2026 Ferroan contributors,
// SPDX-License-Identifier: MIT

//! The detect parameters of one posted event (P4.5) and the P4.19a recording
//! they are matched against.
//!
//! `fixtures/script-oracle/detect.txt` is written by `tools/script-oracle`
//! (P4.19): a real Phlox engine at the pin ran P4.5's detect script, a touch
//! came through the scene's own grab path, and the script's own
//! `llMessageLinked` posted a link message. The file carries both layers of
//! that one run: the detect record each posted event holds, and what the
//! script's `llDetected*` getters read of it.
//!
//! [`DetectVars`] is the detect array one posted event carries: the
//! `DetectVariables[]` Phlox stores on the posted event (`PostedEvent.cs` 22,
//! filled by `ConvertDetectParams`, `PhloxEngine.cs` 2477–2510, under the
//! `EventParams` shape at `Helpers.cs` 323). A touch event carries one
//! [`DetectRecord`] and a link message carries the empty array.
//! [`DetectRecord`] holds the fields the row and the recording name, with the
//! `DetectParams` defaults (`Helpers.cs` 95–164): nil keys, link number 0,
//! the detected position and the touch position zero, and the invalid touch
//! surface — face −1 and touch ST and UV (−1, −1, 0). The detected position
//! is the record's `Pos`, which `ConvertDetectParams` stores from
//! `DetectParams.Position` (`PhloxEngine.cs` 2491) — for a touch on a
//! presence, the avatar's absolute position the `Populate` copy takes
//! (`Helpers.cs` 203). The touch position is `TouchPos`, stored from
//! `DetectParams.TouchPos` (`PhloxEngine.cs` 2499, `Helpers.cs` 161): the
//! position the grab's surface data carried, zero when it carried none. The
//! The `DetectParams` fields the other rows exercise — rotation, velocity,
//! grab, normal and binormal (P4.8, P4.20, stage 2) — are here with the
//! record, and the three the damage post carries (`Damage`, `DamageType` and
//! `OriginalDamage`, copied at `PhloxEngine.cs` 2502–2504) are not: Ferroan
//! posts neither `on_damage` nor `final_damage`, so no record it builds
//! carries one and [`DetectRecord`] holds no damage field. Q493's
//! `llDetectedDamage` reads that gap and answers the pin's empty list, which
//! is what the pin answers inside every event Ferroan can post. The five
//! `Type` flag constants are here with the `Type` field and the getter that
//! reads it, both of which Q493's `llDetectedType` binds.
//!
//! The getters follow `GetDetect` (`LSLSystemAPI.cs` 5196–5211): an index
//! outside `0 <= n < len` answers the invalid record — touch face −1 and
//! touch ST and UV (−1, −1, 0), nil keys, link number 0 — which is what the
//! script read of the link message's empty array in the recording. The
//! script-visible `llDetected*` functions read through these: Q494's ten pose
//! and touch-surface reads and Q493's eight identity reads, the last of them
//! (`llDetectedGroup`, `llDetectedRezzer` and `llDetectedDamage`) reaching
//! past the record into the scene and the running event's own kind, which the
//! frame's handlers carry and this file does not. The index comes from a
//! script, so it is checked before it is used, and no read panics.
//!
//! The tests match the recording, and in both the expected values are the
//! recording, not the cited lines:
//! `the_detect_recording_matches_the_p4_19a_row` (P4.19a, Q257) checks what
//! Phlox posted and what the script read of it, and
//! `the_ferroan_detect_parameters_match_the_p4_19a_recording` (P4.5, Q239)
//! posts the two events through the script's event queue — the array rides
//! the queued event, as `PostedEvent.DetectVars` does in Phlox — and runs
//! Ferroan's own records and getters over the popped arrays against the same
//! file.
//!
//! The recording-side test matches the file now: this set's own digest
//! (`detect.sha256`, Q432's per-set convention) covers it, the recorded
//! revision is the project's Pin10, the script hash ties it to `detect.lsl`,
//! one touch carries one detect record and the link message the empty array —
//! told apart from a post that carried none at all, as `link.txt` records it —
//! the record's face, ST and UV are the surface data the run injected, its key
//! and owner the toucher's agent id, its link number the one-part group's and
//! its group the harness client's active group, the script's touch reads are
//! the record's keys and link numbers exactly, and the out-of-range reads of
//! the empty array are the pin's own: face −1, touch ST and UV (−1, −1, 0),
//! `NULL_KEY` for both keys and 0 for the link number. None of those is read
//! back out of the recording: the revision and the surface data are inputs
//! `Sets/Detect.cs` writes, the toucher is the id that file declares at 31 and
//! this test holds as `TOUCHER_ID`, the recording's own `toucher` line being
//! only the cross-check that the two are one run's, the record's link number
//! and group follow from the one-part group the run builds and the mock client
//! it touches with, and the four out-of-range reads are constants the pin's
//! compiler table and `InvalidDetect()` hold. A run that stopped injecting the
//! first, or recorded anything else for the rest, fails here rather than
//! regenerating a consistent file — which the digest cannot catch, because
//! `generate` rewrites `detect.txt` and `detect.sha256` together. The record
//! line carries the record's `pos` and the grab's `touchpos` as well (P4.5):
//! the recording-side test compares the record's position with the `toucher`
//! line under the section 4 float rule and against the prim's position, which
//! the two stand apart from in this recording, and the parameters test
//! compares the whole record field for field.

use uuid::Uuid;

/// `UUID.Zero.ToString()`: the nil key. An out-of-range `llDetectedKey` and
/// `llDetectedOwner` answer it — `GetDetect`'s invalid record has null keys,
/// and the getters fall back to `UUID.Zero.ToString()`
/// (`LSLSystemAPI.cs` 5207–5216).
pub const NIL_KEY: &str = "00000000-0000-0000-0000-000000000000";

/// `TOUCH_INVALID_FACE` (−1): the touch face of an out-of-range read, and the
/// `DetectParams` default (`Helpers.cs` 163).
pub const TOUCH_INVALID_FACE: i32 = -1;

/// `TOUCH_INVALID_TEXCOORD`: the touch ST and UV of an out-of-range read, and
/// the `DetectParams` default (`Helpers.cs` 158, 162).
pub const TOUCH_INVALID_TEXCOORD: [f32; 3] = [-1.0, -1.0, 0.0];

/// The rotation an out-of-range `llDetectedRot` answers: the all-zero
/// quaternion, **not** identity.
///
/// `InvalidDetect` (`LSLSystemAPI.cs` 5207-5214) is a `new DetectVariables`
/// with three fields named — `TouchFace`, `TouchST` and `TouchUV` — and no
/// rotation, so `DetectVariables.Rot` keeps its own default. That field is an
/// `OpenMetaverse.Quaternion` (`DetectVariables.cs` 292, under the file's
/// `using OpenMetaverse;` at 11), its terms carry no initializer, and the
/// default is therefore `default(Quaternion)` = (0, 0, 0, 0).
/// `llDetectedRot` (`LSLSystemAPI.cs` 5221) answers that field as it stands:
/// the bare `Quaternion` in its signature is the same type the record holds,
/// because `LSL_Types.Quaternion` is a type nested in `LSL_Types` and not
/// imported into that file, so no conversion sits between the two and nothing
/// normalises the answer on the way out.
///
/// The asymmetry is the pin's and it is observable, and it sits on the way **in**
/// rather than the way out: `DetectParams.Rotation` is an `LSL_Types.Quaternion`
/// (`Helpers.cs` 125, and `Populate` takes the presence's rotation into one at
/// 204) while `DetectVariables.Rot` is an `OpenMetaverse.Quaternion`, so
/// `ConvertDetectParams`'s `Rot = parms[i].Rotation` (`PhloxEngine.cs` 2492)
/// crosses `LSL_Types.Quaternion`'s `implicit operator OMV_Quaternion`
/// (`LSL_Types.cs` 722-731), which maps an all-zero rotation to
/// `OMV_Quaternion.Identity` (0, 0, 0, 1) and normalises every other one — the
/// conversion's own comment, "LSL quaternions can normalize to 0, normal
/// Quaternions can't". A zero rotation therefore reads back as identity while an
/// absent one reads back as zero.
///
/// The row's recording measures the absent half and only that: the
/// `far rot` line of `fixtures/script-oracle/detected-pose.txt` is
/// `<0.00000, 0.00000, 0.00000, 0.00000>`, while the in-range `rot` line is
/// the presence's own rotation, normalised and not all zeros, so it never
/// reaches the identity branch. Identity is therefore named in prose here and
/// not carried as a constant: no Ferroan code converts a rotation on this path
/// yet, because the record is posted and not populated. A path that fills the
/// `rot` field of a `DetectRecord` from a presence applies both rules and needs
/// the identity value then.
pub const DETECT_ZERO_ROTATION: [f32; 4] = [0.0, 0.0, 0.0, 0.0];

/// `DetectParams.Type` flags (`Helpers.cs` 97–101). `llDetectedType` reads
/// them through [`DetectVars::kind`], which Q493 binds; the flags themselves
/// are named here because the recording's type line is one of their sums and
/// not because any Ferroan code tests a single one.
pub const DETECT_TYPE_AGENT: i32 = 1;
/// `DetectParams.Type`, the prim is active.
pub const DETECT_TYPE_ACTIVE: i32 = 2;
/// `DetectParams.Type`, the prim is passive.
pub const DETECT_TYPE_PASSIVE: i32 = 4;
/// `DetectParams.Type`, the prim is scripted.
pub const DETECT_TYPE_SCRIPTED: i32 = 8;
/// `DetectParams.Type`, an OpenSimulator NPC.
pub const DETECT_TYPE_OS_NPC: i32 = 0x0100_0000;

/// One detect record: the fields the P4.5 row and the P4.19a recording name,
/// plus the three the P4.19m recording's `record` lines name for the touch and
/// collision posts (Q272, P4.20), from the Phlox `DetectVariables` that
/// `ConvertDetectParams` fills (`PhloxEngine.cs` 2477–2510). The keys are the
/// canonical UUID text Phlox stores (`Key.ToString()` and its two neighbours
/// at 2486–2494), and the positions are the `float` triples the grab carried.
#[derive(Clone, Debug, PartialEq)]
pub struct DetectRecord {
    /// The detected object's or agent's key.
    pub key: String,
    /// The owner of the detected object, or the touching agent's own key.
    pub owner: String,
    /// The group captured with the event.
    pub group: String,
    /// The detected object's or agent's name: the record's `Name`, stored
    /// from `DetectParams.Name` (`PhloxEngine.cs` 2489; the constructor's
    /// empty string, `Helpers.cs` 109). A touch carries the grabbing
    /// avatar's name as the scene's presence reports it
    /// (`BuildTouchDetectParams`, `PhloxEngine.cs` 1168–1187); a collision
    /// that left the region keeps the name physics saw
    /// (`FromDetectedObject`, 1280). Empty in the default record.
    pub name: String,
    /// The detected object's or agent's type flags: the record's `Type`,
    /// stored from `DetectParams.Type` (`PhloxEngine.cs` 2493), the
    /// [`DETECT_TYPE_AGENT`] and friends (`Helpers.cs` 97–101). A touch
    /// comes from an avatar and types [`DETECT_TYPE_AGENT`]
    /// (`PhloxEngine.cs` 1181); a collision keeps the collider's own type,
    /// which physics stored (`FromDetectedObject`, 1287). Zero in the
    /// default record.
    pub kind: i32,
    /// The detected object's or agent's world position: the record's `Pos`,
    /// stored from `DetectParams.Position` (`PhloxEngine.cs` 2491). For a
    /// touch on a presence this is the avatar's absolute position, which the
    /// `Populate` copy takes (`Helpers.cs` 203). Zero in the default record.
    pub pos: [f32; 3],
    /// The detected object's or agent's world rotation: the record's `Rot`,
    /// stored from `DetectParams.Rotation` (`PhloxEngine.cs` 2492). For a
    /// touch on a presence this is the avatar's rotation, which `Populate`
    /// takes (`Helpers.cs` 204); a detected part's is its world rotation
    /// (`Helpers.cs` 250). The `default` quaternion is
    /// [`DETECT_ZERO_ROTATION`], the all-zero quaternion `InvalidDetect`
    /// leaves in `DetectVariables.Rot` and not identity.
    ///
    /// The value an in-range read answers has crossed the pin's normalising
    /// conversion on its way here (`LSL_Types.cs` 722-731): a rotation that
    /// was all zeros is stored as the identity quaternion (0, 0, 0, 1), and any
    /// other is stored normalised and as floats. The row's recording holds the
    /// second case: the toucher's rotation is stored `0, 0, 0.021197397,
    /// 0.9997753`, a unit quaternion, and the run's `rot` say is that same
    /// rotation at five decimals. A path that fills this field applies the same
    /// two rules, because the getter answers what the pin stores and not what
    /// the presence wore.
    pub rot: [f32; 4],
    /// The grab offset the record's `Grab` carries, stored from
    /// `DetectParams.OffsetPos` (`PhloxEngine.cs` 2495). A touch posts the
    /// offset the region's grab path named — zero for `touch_start` and
    /// `touch_end` (`PhloxEngine.cs` 1123, 1153) and the moved offset for a
    /// grab update (1141) — and a collision keeps what physics saw
    /// (`FromDetectedObject` leaves it zero, 1278–1290). Zero in the default
    /// record.
    pub grab: [f32; 3],
    /// The detected object's or agent's world velocity: the record's `Vel`,
    /// stored from `DetectParams.Velocity` (`PhloxEngine.cs` 2494). For a
    /// touch on a presence this is the avatar's velocity, which `Populate`
    /// takes (`Helpers.cs` 205); a detected part's is the part's
    /// (`Helpers.cs` 252). Zero in the default record, which is also what an
    /// out-of-range read answers — `InvalidDetect` names no velocity and
    /// `DetectVariables.Vel` is a field with no initializer
    /// (`DetectVariables.cs` 293).
    pub vel: [f32; 3],
    /// The link number of the detected prim within its linkset.
    pub link_number: i32,
    /// The touched face, or [`TOUCH_INVALID_FACE`].
    pub touch_face: i32,
    /// The touch ST on that face, or [`TOUCH_INVALID_TEXCOORD`].
    pub touch_st: [f32; 3],
    /// The touch UV on that face, or [`TOUCH_INVALID_TEXCOORD`].
    pub touch_uv: [f32; 3],
    /// The touch position the grab's surface data carried, stored from
    /// `DetectParams.TouchPos` (`PhloxEngine.cs` 2499, `Helpers.cs` 161):
    /// zero when the surface data carried none. Zero in the default record.
    pub touch_pos: [f32; 3],
    /// The touch surface's normal, stored from `DetectParams.TouchNormal`
    /// (`PhloxEngine.cs` 2498): the `SurfaceTouchEventArgs.Normal` the
    /// write-only setter copies (`Helpers.cs` 183), or zero when the event
    /// carried no surface data — `initializeSurfaceTouch` leaves it a zero
    /// vector (`Helpers.cs` 159), unlike the ST and UV, which it leaves
    /// `TOUCH_INVALID_TEXCOORD`. Zero in the default record, and the
    /// out-of-range read answers zero for the same reason `InvalidDetect`
    /// names no normal (`DetectVariables.cs` 295).
    pub touch_normal: [f32; 3],
    /// The touch surface's binormal, stored from `DetectParams.TouchBinormal`
    /// (`PhloxEngine.cs` 2496), the setter's copy of
    /// `SurfaceTouchEventArgs.Binormal` (`Helpers.cs` 184), zero with no
    /// surface data (`Helpers.cs` 160) and zero out of range
    /// (`DetectVariables.cs` 294).
    pub touch_binormal: [f32; 3],
}

impl Default for DetectRecord {
    /// The `DetectParams` constructor (`Helpers.cs` 103–116) with
    /// `initializeSurfaceTouch` (156–164): nil keys, the empty name (109),
    /// the zero type (113), link number 0, the position, the grab offset and
    /// the touch position zero (`Position`, 111; `OffsetPos`, 106;
    /// `touchPos`, 161), the rotation and the velocity zero (`Rotation`,
    /// 112; `Velocity`, 114), the touch normal and binormal zero (159, 160),
    /// touch face −1 and touch ST and UV (−1, −1, 0). The
    /// same values an out-of-range read answers, `InvalidDetect`
    /// (`LSLSystemAPI.cs` 5207–5214) and the getters' nil-key fallback
    /// together — with the one exception the record has to carry on its own,
    /// the rotation: `InvalidDetect` names no rotation, so an out-of-range
    /// `llDetectedRot` answers `DetectVariables.Rot`'s own default, the
    /// all-zero quaternion [`DETECT_ZERO_ROTATION`] and not the
    /// `DetectParams` constructor's, and not identity either
    /// (`DetectVariables.cs` 292).
    fn default() -> Self {
        Self {
            key: NIL_KEY.to_owned(),
            owner: NIL_KEY.to_owned(),
            group: NIL_KEY.to_owned(),
            name: String::new(),
            kind: 0,
            pos: [0.0; 3],
            rot: DETECT_ZERO_ROTATION,
            grab: [0.0; 3],
            vel: [0.0; 3],
            link_number: 0,
            touch_face: TOUCH_INVALID_FACE,
            touch_st: TOUCH_INVALID_TEXCOORD,
            touch_uv: TOUCH_INVALID_TEXCOORD,
            touch_pos: [0.0; 3],
            touch_normal: [0.0; 3],
            touch_binormal: [0.0; 3],
        }
    }
}

/// The detect records one posted event carries, the `DetectVariables[]` on
/// Phlox's `PostedEvent` (`PostedEvent.cs` 22). A touch event carries one
/// record and a link message the empty array (P4.5). The rows that post the
/// other kinds (P4.8 sensors, P4.20 touch and collision) build what they
/// carry from this type.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct DetectVars(Vec<DetectRecord>);

impl DetectVars {
    /// The empty array: what a link message posts.
    pub fn empty() -> Self {
        Self(Vec::new())
    }

    /// The one-record array: what a touch posts.
    pub fn one(record: DetectRecord) -> Self {
        Self(vec![record])
    }

    /// The array a post carries, in the order the post built it: the
    /// collision kinds' one record per filtered collider (`FilteredColliders`
    /// builds the array with no cap of its own, `PhloxEngine.cs` 1257-1276),
    /// which is where the post seam's record-count bound comes from (Q272).
    pub fn many(records: Vec<DetectRecord>) -> Self {
        Self(records)
    }

    /// How many records the event carries.
    pub fn len(&self) -> usize {
        self.0.len()
    }

    /// The event carries no record, as a link message's array is empty.
    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    /// The record at `n`, or `None` when `n` is outside the array. This is
    /// `GetDetect`'s range (`LSLSystemAPI.cs` 5199): `0 <= n < len`. The
    /// index comes from a script, so it is checked here and never used raw.
    pub fn get(&self, n: i32) -> Option<&DetectRecord> {
        usize::try_from(n).ok().and_then(|index| self.0.get(index))
    }

    /// The records in order, for the bounds that walk a post's array (Q272):
    /// the walk visits exactly the records the array carries, with no index
    /// for a caller to bound and nothing to unwrap.
    pub fn records(&self) -> &[DetectRecord] {
        &self.0
    }

    /// `llDetectedKey` (`LSLSystemAPI.cs` 5215): the record's key, or
    /// [`NIL_KEY`] out of range.
    pub fn key(&self, n: i32) -> &str {
        self.get(n).map_or(NIL_KEY, |record| record.key.as_str())
    }

    /// `llDetectedOwner` (`LSLSystemAPI.cs` 5216): the record's owner, or
    /// [`NIL_KEY`] out of range.
    pub fn owner(&self, n: i32) -> &str {
        self.get(n).map_or(NIL_KEY, |record| record.owner.as_str())
    }

    /// `llDetectedName` (`LSLSystemAPI.cs` 5214): the record's name, or the
    /// empty string out of range. The pin's body is
    /// `GetDetect(n).Name ?? string.Empty`, and an out-of-range read answers
    /// `InvalidDetect()`, which names no name and leaves
    /// `DetectVariables.Name` (`DetectVariables.cs` 56) the null a `string`
    /// field with no initializer holds — so the empty string is the pin's
    /// answer there and not a refusal.
    pub fn name(&self, n: i32) -> &str {
        self.get(n).map_or("", |record| record.name.as_str())
    }

    /// `llDetectedType` (`LSLSystemAPI.cs` 5217): the record's type flags, or
    /// 0 out of range. The pin's body is the bare `GetDetect(n).Type`, with no
    /// fallback of its own, so the out-of-range answer is
    /// `DetectVariables.Type`'s own default (`DetectVariables.cs` 104, an
    /// `int` field with no initializer) and not one of the five
    /// [`DETECT_TYPE_AGENT`] and friends.
    pub fn kind(&self, n: i32) -> i32 {
        self.get(n).map_or(0, |record| record.kind)
    }

    /// `llDetectedLinkNumber` (`LSLSystemAPI.cs` 5247): the record's link
    /// number, or 0 out of range.
    pub fn link_number(&self, n: i32) -> i32 {
        self.get(n).map_or(0, |record| record.link_number)
    }

    /// `llDetectedTouchFace` (`LSLSystemAPI.cs` 5249): the record's face, or
    /// [`TOUCH_INVALID_FACE`] out of range.
    pub fn touch_face(&self, n: i32) -> i32 {
        self.get(n)
            .map_or(TOUCH_INVALID_FACE, |record| record.touch_face)
    }

    /// `llDetectedTouchST` (`LSLSystemAPI.cs` 5252): the record's ST, or
    /// [`TOUCH_INVALID_TEXCOORD`] out of range.
    pub fn touch_st(&self, n: i32) -> [f32; 3] {
        self.get(n)
            .map_or(TOUCH_INVALID_TEXCOORD, |record| record.touch_st)
    }

    /// `llDetectedTouchUV` (`LSLSystemAPI.cs` 5253): the record's UV, or
    /// [`TOUCH_INVALID_TEXCOORD`] out of range.
    pub fn touch_uv(&self, n: i32) -> [f32; 3] {
        self.get(n)
            .map_or(TOUCH_INVALID_TEXCOORD, |record| record.touch_uv)
    }

    /// `llDetectedPos` (`LSLSystemAPI.cs` 5218): the record's position, or
    /// zero out of range — `InvalidDetect` names no position and
    /// `DetectVariables.Pos` is a field with no initializer
    /// (`DetectVariables.cs` 291).
    pub fn pos(&self, n: i32) -> [f32; 3] {
        self.get(n).map_or([0.0; 3], |record| record.pos)
    }

    /// `llDetectedVel` (`LSLSystemAPI.cs` 5219): the record's velocity, or
    /// zero out of range (`DetectVariables.cs` 293).
    pub fn vel(&self, n: i32) -> [f32; 3] {
        self.get(n).map_or([0.0; 3], |record| record.vel)
    }

    /// `llDetectedGrab` (`LSLSystemAPI.cs` 5220): the record's grab offset,
    /// or zero out of range (`DetectVariables.cs` 290).
    pub fn grab(&self, n: i32) -> [f32; 3] {
        self.get(n).map_or([0.0; 3], |record| record.grab)
    }

    /// `llDetectedRot` (`LSLSystemAPI.cs` 5221): the record's rotation, or
    /// [`DETECT_ZERO_ROTATION`] out of range — the all-zero quaternion
    /// `DetectVariables.Rot` defaults to (`DetectVariables.cs` 292), not
    /// identity. See that constant for why an in-range rotation that was all
    /// zeros reads back as the identity quaternion instead, and for what the
    /// row's recording does and does not measure of the two.
    pub fn rot(&self, n: i32) -> [f32; 4] {
        self.get(n)
            .map_or(DETECT_ZERO_ROTATION, |record| record.rot)
    }

    /// `llDetectedTouchPos` (`LSLSystemAPI.cs` 5251): the record's touch
    /// position, or zero out of range.
    pub fn touch_pos(&self, n: i32) -> [f32; 3] {
        self.get(n).map_or([0.0; 3], |record| record.touch_pos)
    }

    /// `llDetectedTouchNormal` (`LSLSystemAPI.cs` 5250): the record's touch
    /// normal, or zero out of range.
    pub fn touch_normal(&self, n: i32) -> [f32; 3] {
        self.get(n).map_or([0.0; 3], |record| record.touch_normal)
    }

    /// `llDetectedTouchBinormal` (`LSLSystemAPI.cs` 5248): the record's touch
    /// binormal, or zero out of range.
    pub fn touch_binormal(&self, n: i32) -> [f32; 3] {
        self.get(n).map_or([0.0; 3], |record| record.touch_binormal)
    }
}

/// One `<detect>` element of a restored `<Queue>` event, as the pin's reader
/// reads it (P4.13b, Q248): the `DetectParams` the document's record leaves
/// the reader holding (`XMRInstCtor.cs` 979-1044 at Pin10
/// 7dbaf74dd6d4c520d31875b7e37a31fade29323a), with the fields the pin's own
/// reader assigns and the six surface-touch fields the `DetectParams`
/// constructor initialises and the reader never touches.
///
/// The ten assigned fields hold the parsed values the pin's queue holds — the
/// `LSL_Types` doubles and the `UUID`s — not the `float` triples a
/// [`DetectRecord`] carries: the pin's restored queue is YEngine's, and the
/// `float` conversion belongs to the Phlox posting path
/// (`ConvertDetectParams`, `PhloxEngine.cs` 2477-2510) a follow-up engine
/// row applies when it delivers these records, under the plan's float rule.
/// The keys hold the parsed `UUID` whose canonical `ToString()` the recording's
/// `qdetect` lines carry; the document's text is the far side of that parse.
///
/// The two records are not the same shape and the difference is the pin's:
/// [`DetectRecord`] is what a posted event carries on the Phlox side (the
/// `DetectVariables` the getters answer), and this record is what the
/// external `<Queue>` reader leaves on the YEngine side. A delivery row
/// converts one to the other; nothing here does yet.
#[derive(Clone, Debug, PartialEq)]
pub struct RestoredDetectRecord {
    /// The element's text, `UUID.TryParse`'d (`XMRInstCtor.cs` 1025-1026):
    /// a failed parse answers the zero key, `new UUID()` and the out
    /// parameter agreeing on it.
    pub key: Uuid,
    /// The `pos` attribute (982-983) — the record's `OffsetPos`, the grab a
    /// [`DetectRecord`] carries as `grab`. The one attribute the reader does
    /// not protect: absent or a trailing-separator throw fails the whole
    /// document (TB295/TB318), and any other malformed text answers the zero
    /// vector (`LSL_Types.cs` 95-165).
    pub offset_pos: [f64; 3],
    /// The `linkNum` attribute (998-999): `int.TryParse`, a refused text
    /// answering the out parameter's 0.
    pub link_num: i32,
    /// The `group` attribute (1001-1002): `UUID.TryParse`, a failed parse
    /// answering the zero key.
    pub group: Uuid,
    /// The `name` attribute (1004), verbatim — the plain read throws for no
    /// text. Empty where the guarded block abandoned the attribute.
    pub name: String,
    /// The `owner` attribute (1006-1007): `UUID.TryParse`, a failed parse
    /// answering the zero key.
    pub owner: Uuid,
    /// The `position` attribute (1009-1010): the `Vector3` span constructor,
    /// a malformed text answering the zero vector and the trailing separator
    /// throwing into the empty catch.
    pub position: [f64; 3],
    /// The `rotation` attribute (1012-1013): the `Quaternion` span
    /// constructor. A malformed text answers the **identity** quaternion —
    /// not the declared default, which is the zero quaternion the
    /// [`Default`] impl holds (`LSL_Types.cs` 490-587 and the fields' lack
    /// of initializers), the asymmetry `DETECT_ZERO_ROTATION`'s comment names
    /// on the way out. The trailing separator throws into the empty catch.
    pub rotation: [f64; 4],
    /// The `type` attribute (1015-1016): `int.TryParse`, a refused text
    /// answering 0. The [`DETECT_TYPE_*`] flags.
    pub kind: i32,
    /// The `velocity` attribute (1018-1019): the `Vector3` span constructor,
    /// as `position`.
    pub velocity: [f64; 3],
    /// The touched face — [`TOUCH_INVALID_FACE`], the constructor's
    /// (`Helpers.cs` 163). A document cannot carry it.
    pub touch_face: i32,
    /// The touch ST — [`TOUCH_INVALID_TEXCOORD`] (`Helpers.cs` 158).
    pub touch_st: [f32; 3],
    /// The touch UV — [`TOUCH_INVALID_TEXCOORD`] (`Helpers.cs` 162).
    pub touch_uv: [f32; 3],
    /// The touch position — zero (`Helpers.cs` 161).
    pub touch_pos: [f32; 3],
    /// The touch normal — zero (`Helpers.cs` 159).
    pub touch_normal: [f32; 3],
    /// The touch binormal — zero (`Helpers.cs` 160).
    pub touch_binormal: [f32; 3],
}

impl Default for RestoredDetectRecord {
    /// The state the pin's locals are in before the guarded block reads the
    /// eight attributes (`XMRInstCtor.cs` 985-992): the zero link number and
    /// type, the zero key, the empty name, the zero position and velocity,
    /// and the zero quaternion `new LSL_Rotation()` declares — with the six
    /// surface-touch fields the `DetectParams` constructor
    /// (`Helpers.cs` 103-116, `initializeSurfaceTouch` 156-164) initialises,
    /// which the reader never assigns and which the recording's `qtouch` line
    /// carries: face −1, touch ST and UV (−1, −1, 0), the touch position,
    /// normal and binormal zero. The same values [`DetectRecord::default`]
    /// holds for those six, and the reason a record whose guarded read was
    /// abandoned entirely answers the pin's `llDetectedTouch*` rather than
    /// zeroes.
    fn default() -> Self {
        let surface = DetectRecord::default();
        Self {
            key: Uuid::nil(),
            offset_pos: [0.0; 3],
            link_num: 0,
            group: Uuid::nil(),
            name: String::new(),
            owner: Uuid::nil(),
            position: [0.0; 3],
            rotation: [0.0; 4],
            kind: 0,
            velocity: [0.0; 3],
            touch_face: surface.touch_face,
            touch_st: surface.touch_st,
            touch_uv: surface.touch_uv,
            touch_pos: surface.touch_pos,
            touch_normal: surface.touch_normal,
            touch_binormal: surface.touch_binormal,
        }
    }
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeMap;

    use super::{DetectRecord, DetectVars, NIL_KEY, TOUCH_INVALID_FACE, TOUCH_INVALID_TEXCOORD};
    use crate::events::{EventQueue, Posted, PostedEvent};

    fn sha256(bytes: &[u8]) -> String {
        use sha2::{Digest, Sha256};
        Sha256::digest(bytes)
            .iter()
            .map(|byte| format!("{byte:02x}"))
            .collect()
    }

    /// The all-zeros key, which two different places in this recording hold for
    /// two different reasons, and which the pin writes the same way both times.
    ///
    /// On the link message's side it is `NULL_KEY`: `InvalidDetect()`
    /// (`LSLSystemAPI.cs` 5207–5212) sets the touch surface and nothing else,
    /// so `DetectVariables`' `Key` and `Owner` stay null (`DetectVariables.cs`
    /// 50 and 59, `string` fields with no initializer) and `llDetectedKey` and
    /// `llDetectedOwner` fall back to `UUID.Zero.ToString()` (5215 and 5216),
    /// which the compiler's own constant table renders as `NULL_KEY`
    /// (`Source/InWorldz.Phlox/Compiler/DefaultConstants.cs` 22).
    ///
    /// On the touch record's side it is the toucher's active group:
    /// `DetectParams.Populate` assigns `Group = presence.ControllingClient
    /// .ActiveGroupId` (`Helpers.cs` 221), and the harness's mock client
    /// answers `UUID.Zero` unconditionally, its setter being empty
    /// (`Tests/OpenSim.Tests.Common/Mock/TestClient.cs` 409–413).
    const ZERO_KEY: &str = "00000000-0000-0000-0000-000000000000";

    /// The presence the run touches with, held here rather than read back out of
    /// the recording.
    ///
    /// `tools/script-oracle/Sets/Detect.cs` declares it as the run's toucher —
    /// `private static readonly UUID ToucherId` at 31, hands it to
    /// `SceneHelpers.AddScenePresence` at 87 and writes it into the
    /// recording's own `toucher` line at 137. The record's key and owner are that
    /// agent id, because the scene knows the toucher as a presence and
    /// `BuildTouchDetectParams` takes them from it and not from the object
    /// touched (`Helpers.cs` `Populate`).
    ///
    /// Comparing the record against the parsed `toucher` line pins nothing: both
    /// are written by the one run into the one file, so a run that touched with a
    /// different presence would regenerate a consistent file and pass. The line
    /// is still checked, as the cross-check that the recording and this constant
    /// are the same run's.
    const TOUCHER_ID: &str = "00000000-0000-0000-0000-000000005555";

    /// A canonical UUID string: the shape a key has in the recording.
    fn looks_like_key(text: &str) -> bool {
        let bytes = text.as_bytes();
        bytes.len() == 36
            && bytes.iter().enumerate().all(|(i, b)| match i {
                8 | 13 | 18 | 23 => *b == b'-',
                _ => b.is_ascii_hexdigit(),
            })
    }

    /// One detect record of the recording: the fields the row names. The
    /// touch position is not one of them — the row does not name it, and
    /// `the_ferroan_detect_parameters_match_the_p4_19a_recording` compares
    /// the record that carries it, field for field, with the recording.
    struct Record {
        key: String,
        owner: String,
        group: String,
        linknum: i64,
        face: i64,
        st: [f32; 3],
        uv: [f32; 3],
        pos: [f32; 3],
    }

    /// A comma-separated triple, from the dump (`0.25,0.75,0`) or from the
    /// script's string cast (`<0.25000, 0.75000, 0.00000>`).
    fn triple(text: &str) -> [f32; 3] {
        let text = text.trim().trim_start_matches('<').trim_end_matches('>');
        let mut parts = text.split(',');
        let value = |part: Option<&str>| {
            part.map(str::trim)
                .and_then(|p| p.parse::<f32>().ok())
                .unwrap_or_else(|| panic!("not a float: {text:?}"))
        };
        [
            value(parts.next()),
            value(parts.next()),
            value(parts.next()),
        ]
    }

    /// Three space-separated floats, from a `prim` or `toucher` line's `at`.
    fn floats(x: &str, y: &str, z: &str) -> [f32; 3] {
        [
            x.parse().unwrap_or_else(|_| panic!("not a float: {x}")),
            y.parse().unwrap_or_else(|_| panic!("not a float: {y}")),
            z.parse().unwrap_or_else(|_| panic!("not a float: {z}")),
        ]
    }

    /// The message bytes of a `said` line.
    fn unhex(hex: &str) -> String {
        let bytes: Vec<u8> = hex
            .as_bytes()
            .chunks(2)
            .map(|pair| {
                let digit = |c: u8| match c {
                    b'0'..=b'9' => c - b'0',
                    b'a'..=b'f' => c - b'a' + 10,
                    _ => panic!("not hex: {}", String::from_utf8_lossy(pair)),
                };
                (digit(pair[0]) << 4) | digit(pair[1])
            })
            .collect();
        String::from_utf8(bytes).unwrap()
    }

    /// The distance in representable f32 steps between two floats, across the
    /// sign boundary: the section 4 ulp compare.
    fn ulps_between(got: f32, want: f32) -> u32 {
        fn ordered(bits: u32) -> i64 {
            // A negative float counts the other way, so flip its bits to keep
            // the order monotonic, and place the positives above all of them.
            if bits & 0x8000_0000 != 0 {
                i64::from(!bits)
            } else {
                i64::from(bits) + (1_i64 << 31)
            }
        }
        let difference = ordered(got.to_bits()) - ordered(want.to_bits());
        difference.unsigned_abs() as u32
    }

    /// Section 4's float rule as this row applies it: a position float is
    /// compared as a named ulp count, never as a residual measured from
    /// Ferroan. The recording's ST, UV and position floats are the harness's
    /// own `float` literals dumped with "R", which round-trips an f32
    /// exactly, and they are parsed back here from the same text, so the
    /// named count is zero and the compare is equality: the bits must be
    /// equal.
    const POSITION_ULPS: u32 = 0;

    fn position_matches(got: [f32; 3], want: [f32; 3]) -> bool {
        got.iter()
            .copied()
            .zip(want)
            .all(|(g, w)| ulps_between(g, w) == POSITION_ULPS)
    }

    /// P4.19a's detect recording against the row: what Phlox posted, what the
    /// script read of it, the record's position against the toucher line, and
    /// the numbers the row names. The expected numbers are the recording; the
    /// row itself gives the out-of-range face, ST and UV.
    #[test]
    fn the_detect_recording_matches_the_p4_19a_row() {
        let text = include_str!("../../../fixtures/script-oracle/detect.txt");
        let digest = include_str!("../../../fixtures/script-oracle/detect.sha256");
        let script = include_str!("../../../fixtures/script-oracle/detect.lsl");

        // The digest is this set's own (`detect.sha256`, written by the oracle
        // beside the recording, Q432's per-set convention), and the run is of
        // this script.
        assert_eq!(sha256(text.as_bytes()), digest.trim());

        let mut engine = None;
        let mut pin = None;
        // Typed as `link_message.rs` types its own: the slice pattern hands
        // `&&str`, and the annotation is what makes it a `&str` here.
        let mut prim: Option<(&str, &str)> = None;
        let mut toucher: Option<&str> = None;
        let mut script_hash = None;
        let mut events: Vec<String> = Vec::new();
        let mut counts: BTreeMap<&str, usize> = BTreeMap::new();
        let mut records: BTreeMap<(&str, usize), Record> = BTreeMap::new();
        let mut said: Vec<(i64, String)> = Vec::new();
        let mut queue = None;
        let mut prim_pos = None;
        let mut toucher_pos = None;
        for line in text.lines() {
            let words: Vec<&str> = line.split(' ').collect();
            match words.as_slice() {
                ["pin", revision] => pin = Some(*revision),
                ["prim", _, id, "owner", owner, "at", x, y, z] => {
                    prim = Some((id, owner));
                    prim_pos = Some(floats(x, y, z))
                }
                ["toucher", id, "at", x, y, z] => {
                    toucher = Some(id);
                    toucher_pos = Some(floats(x, y, z))
                }
                ["engine", name] => engine = Some(*name),
                ["script", hash] => script_hash = Some(*hash),
                ["event", name, outcome] => events.push(format!("{name} {outcome}")),
                ["detect", event, count] => {
                    // The count is the length the harness recorded from a real detect
                    // array, or its `null` for a post that carried none at all: the row
                    // names the empty detect array, and the match tells it from none.
                    let length: usize = count.parse().unwrap_or_else(|_| {
                        panic!("the detect count {count:?} is not a recorded array length")
                    });
                    let previous = counts.insert(*event, length);
                    assert_eq!(previous, None, "the recording counts {event} twice");
                }
                [
                    "detect",
                    event,
                    index,
                    "key",
                    key,
                    "owner",
                    owner,
                    "group",
                    group,
                    "linknum",
                    linknum,
                    "face",
                    face,
                    "st",
                    st,
                    "uv",
                    uv,
                    "pos",
                    pos,
                    "touchpos",
                    _,
                ] => {
                    let record = Record {
                        key: (*key).to_owned(),
                        owner: (*owner).to_owned(),
                        group: (*group).to_owned(),
                        linknum: linknum.parse().unwrap(),
                        face: face.parse().unwrap(),
                        st: triple(st),
                        uv: triple(uv),
                        pos: triple(pos),
                    };
                    let index: usize = index.parse().unwrap();
                    assert_eq!(
                        counts.get(*event),
                        Some(&(index + 1)),
                        "the record count of {event} does not hold its records"
                    );
                    let placed = records.insert((*event, index), record);
                    assert!(
                        placed.is_none(),
                        "the recording holds {event} {index} twice"
                    );
                }
                ["said", channel, hex] => {
                    let bytes: Vec<u8> = hex
                        .as_bytes()
                        .chunks(2)
                        .map(|pair| {
                            let digit = |c: u8| match c {
                                b'0'..=b'9' => c - b'0',
                                b'a'..=b'f' => c - b'a' + 10,
                                _ => panic!("not hex: {}", String::from_utf8_lossy(pair)),
                            };
                            (digit(pair[0]) << 4) | digit(pair[1])
                        })
                        .collect();
                    said.push((channel.parse().unwrap(), String::from_utf8(bytes).unwrap()));
                }
                ["queue", left] => queue = Some(*left),
                _ => panic!("unknown line in detect.txt: {line}"),
            }
        }

        // The run is the pin's Phlox on P4.5's script: the recorded revision is
        // the project's Pin10 (docs/REFERENCES.md), the checkout the oracle runs,
        // so the recording is tied to the reference record and not only to its
        // own shape. The script has no state_entry handler, so Phlox dropped that
        // event; the two events the row names ran.
        assert_eq!(
            pin.expect("the recording names no pin"),
            "7dbaf74dd6d4c520d31875b7e37a31fade29323a"
        );
        assert_eq!(engine, Some("InWorldz.Phlox"));
        assert_eq!(script_hash, Some(sha256(script.as_bytes()).as_str()));
        assert_eq!(
            events,
            ["STATE_ENTRY dropped", "TOUCH_START ran", "LINK_MESSAGE ran"]
        );
        assert_eq!(queue, Some("0"), "the script's queue is not empty");

        // One touch, and the link message's empty array: a recorded length of zero,
        // which is what a real array of none is. A post that carried no detect array
        // at all would be recorded `null` and fail the parse above, so the match
        // tells the empty array from none.
        assert_eq!(
            counts.get("TOUCH_START"),
            Some(&1),
            "the touch does not carry one record"
        );
        assert_eq!(
            counts.get("LINK_MESSAGE"),
            Some(&0),
            "the link message does not carry the empty array the row names"
        );
        assert_eq!(
            counts.len(),
            2,
            "the recording holds more events than the row names"
        );
        let touch = records
            .get(&("TOUCH_START", 0))
            .expect("the touch record is missing");
        assert!(!records.contains_key(&("LINK_MESSAGE", 0)));
        assert!(looks_like_key(&touch.key));
        assert!(looks_like_key(&touch.owner));
        assert!(looks_like_key(&touch.group));

        // The surface data the run itself gave the scene's grab path: face 2, ST
        // (0.25, 0.75, 0), UV (0.5, 0.25, 0), written in `Sets/Detect.cs` and
        // copied into the record by DetectParams' write-only setter. These are
        // inputs, not values read back out of the recording. The checks further
        // down compare the script's reads with the record's fields, and both sides
        // of those come from this one file: a run that stopped passing the surface
        // args would record the TOUCH_INVALID defaults (face −1, ST and UV
        // (−1, −1, 0)) and regenerate a consistent file, and that cross-check
        // would still pass. Pinning the inputs is what tells the copy path from
        // the out-of-range path apart, and what P4.5 implements against.
        assert_eq!(
            touch.face, 2,
            "the touch record does not carry the grab's face"
        );
        assert_eq!(
            touch.st,
            [0.25, 0.75, 0.0],
            "the record's ST is not the grab's"
        );
        assert_eq!(
            touch.uv,
            [0.5, 0.25, 0.0],
            "the record's UV is not the grab's"
        );

        // The record holds the detected avatar's absolute position: the
        // `Populate` copy (`Helpers.cs` 203) that `ConvertDetectParams`
        // stores as the record's `Pos` (`PhloxEngine.cs` 2491). The toucher
        // and the prim stand at different places in this recording, so a
        // match against the toucher line is a match against the avatar's
        // position and not the prim's, under the section 4 float rule.
        let toucher_at = toucher_pos.expect("the recording holds no toucher line");
        assert!(
            position_matches(touch.pos, toucher_at),
            "the record's position is not the toucher's absolute position"
        );
        let prim_at = prim_pos.expect("the recording holds no prim line");
        assert!(
            !position_matches(touch.pos, prim_at),
            "the record's position is the prim's, not the avatar's"
        );

        // The record's link number and its group are what the run's own
        // construction gives, for the same reason the three above are: each has
        // a source outside this file, and the digest pins neither.
        //
        // The link number is the touched prim's. `BuildTouchDetectParams`
        // copies it across (`dp.LinkNum = touched.LinkNum`,
        // `PhloxEngine.cs` 1182, under a summary at 1165 that says
        // `llDetectedLinkNumber` is the touched prim's), and the run builds a
        // one-part group: `new SceneObjectGroup(part)` calls `SetRootPart`
        // (`SceneObjectGroup.cs` 2251–2254), which sets `part.LinkNum = 0`
        // (2898). That zero is the pin's rule and not an accident of the
        // construction: "If there is only one SOP in a SOG, the LinkNum is
        // zero. I.e., not a linkset." (4394), and the root is renumbered to 1
        // only once a second part joins (2912–2915 and 4397–4398).
        // `RezScriptInto` scripts the part already there and adds none. A
        // harness that rez'd a fresh prim, or linkset the group, would
        // regenerate a consistent file and fail here.
        //
        // The group is the presence's active group
        // (`Group = presence.ControllingClient.ActiveGroupId`, `Helpers.cs`
        // 221), and the harness's mock client answers `UUID.Zero`
        // unconditionally with an empty setter
        // (`Tests/OpenSim.Tests.Common/Mock/TestClient.cs` 409–413). A run
        // that gave the presence a group would regenerate a consistent file
        // and fail here. The object path's mutation is not one this
        // recording tells apart: `Populate` answers a detected object with
        // the object's own `GroupID` (230), and the harness never gives its
        // part one. `_groupID` sits at its `UUID.Zero` default
        // (`SceneObjectPart.cs` 548), and nothing on the construction path
        // assigns it: the group's constructor only calls `SetRootPart`
        // (`SceneObjectGroup.cs` 2251–2254), which sets `LinkNum` (2898),
        // the scene's `AddNewSceneObject` (`Scene.cs` 2821) does not either,
        // and the run's `RezScriptInto` (pin `SchedulerHarness.cs` 311) adds
        // the script and calls `OnRezScript`. A run that read the object's
        // `GroupID` would therefore regenerate this same zero and pass. The
        // group is not among the behaviours the row names (TASKS.md P4.19a:
        // one touch, the empty array, the out-of-range face and ST/UV, keys
        // and link numbers), so the assertion below pins the recording's
        // value: the pin's answer for a presence with no active group.
        assert_eq!(
            touch.linknum, 0,
            "the touch record's link number is not the one-part group's"
        );
        assert_eq!(
            touch.group, ZERO_KEY,
            "the touch record's group is not the harness client's active group"
        );

        // The record's key and owner are the toucher's agent id: the scene knows
        // the toucher as a presence, so BuildTouchDetectParams takes them from it
        // and not from the object touched (Helpers.cs Populate). The id is
        // TOUCHER_ID, the constant Sets/Detect.cs declares, and not the recording's
        // own `toucher` line, which the run wrote and which would therefore match
        // anything. The prim line names that object and its own owner, and neither
        // is the toucher, so a record built from the prim or from a null presence
        // does not match.
        let (prim_id, prim_owner) = prim.expect("the recording names no prim");
        let touched = toucher.expect("the recording names no toucher");
        assert!(
            looks_like_key(prim_id),
            "the prim id is not a key: {prim_id}"
        );
        assert!(
            looks_like_key(prim_owner),
            "the prim's owner is not a key: {prim_owner}"
        );
        assert!(
            looks_like_key(touched),
            "the toucher id is not a key: {touched}"
        );
        assert_ne!(prim_id, touched, "the toucher is the prim, not a presence");
        assert_ne!(
            prim_owner, touched,
            "the toucher is the prim's owner, not a presence"
        );
        // The recording's own `toucher` line is the run's, and this constant is
        // the id the harness declares; they must be the same run before either
        // can say anything about the record.
        assert_eq!(
            touched, TOUCHER_ID,
            "the recording's toucher is not the presence Sets/Detect.cs touches with"
        );
        assert_eq!(
            touch.key.as_str(),
            TOUCHER_ID,
            "the record's key is not the toucher's agent id"
        );
        assert_eq!(
            touch.owner.as_str(),
            TOUCHER_ID,
            "the record's owner is not the toucher's agent id"
        );

        // The script's touch reads are the record's fields: keys and link
        // numbers exactly, and the face, ST and UV it holds.
        for (channel, _) in &said {
            assert_eq!(*channel, 0, "a say left channel 0");
        }
        assert_eq!(
            said.len(),
            12,
            "the script said more than the two handlers' reads"
        );
        let read = |prefix: &str| -> String {
            let found = said
                .iter()
                .find(|(_, message)| message.starts_with(prefix))
                .unwrap_or_else(|| panic!("the script never said {prefix:?}"));
            found
                .1
                .strip_prefix(prefix)
                .unwrap()
                .trim_start()
                .to_owned()
        };
        assert_eq!(read("touch key"), touch.key);
        assert_eq!(read("touch owner"), touch.owner);
        assert_eq!(read("touch linknum"), touch.linknum.to_string());
        assert_eq!(read("touch face"), touch.face.to_string());
        assert_eq!(triple(&read("touch st")), touch.st);
        assert_eq!(triple(&read("touch uv")), touch.uv);

        // The link message reads index 0 of an empty array, so `GetDetect`
        // (5196–5200) answers `InvalidDetect()` (5207–5212), and all six of
        // its reads are the pin's own constants rather than the recording's:
        // face −1 and ST/UV (−1, −1, 0); the two keys `NULL_KEY`, because
        // `DetectVariables`' `Key` and `Owner` are null and `llDetectedKey`
        // and `llDetectedOwner` fall back to `UUID.Zero.ToString()` (5215,
        // 5216); and the link number 0, which `LinkNumber`'s absent
        // initializer leaves it (`DetectVariables.cs` 53, answered at 5247).
        // The digest does not pin these three: `generate` rewrites
        // `detect.txt` and `detect.sha256` together, so a run that recorded
        // the prim's ids for the keys, or a link number other than the root
        // part's, would rewrite both and still match.
        assert_eq!(read("link face").parse::<i64>().unwrap(), -1);
        assert_eq!(triple(&read("link st")), [-1.0, -1.0, 0.0]);
        assert_eq!(triple(&read("link uv")), [-1.0, -1.0, 0.0]);
        assert_eq!(
            read("link key"),
            ZERO_KEY,
            "the link message's key is not the pin's NULL_KEY"
        );
        assert_eq!(
            read("link owner"),
            ZERO_KEY,
            "the link message's owner is not the pin's NULL_KEY"
        );
        assert_eq!(
            read("link linknum"),
            "0",
            "the link message's link number is not the pin's default"
        );
    }

    /// P4.5 (Q239): Ferroan's own detect parameters against the P4.19a
    /// recording. The recording is a capture: the pin's Phlox ran P4.5's
    /// script, the touch came through the scene's own grab path, and the
    /// script said what its `llDetected*` getters read. This test builds the
    /// two events the row names — a touch with the one record the grab
    /// carried, and a link message with the empty array — posts them through
    /// the event queue the record rides on, as Phlox posts them with their
    /// `DetectVars` attached, and runs Ferroan's getters over the popped
    /// events' arrays, comparing those with the recording. The expected
    /// values are the recording's, not copied out of the cited lines; the row
    /// itself states the out-of-range face, ST and UV the recording's link
    /// reads carry.
    #[test]
    fn the_ferroan_detect_parameters_match_the_p4_19a_recording() {
        let text = include_str!("../../../fixtures/script-oracle/detect.txt");
        // The digest is this set's own (`detect.sha256`, written by the oracle
        // beside the recording, Q432's per-set convention), and the run is of
        // this script.
        let digest = include_str!("../../../fixtures/script-oracle/detect.sha256");
        let script = include_str!("../../../fixtures/script-oracle/detect.lsl");
        assert_eq!(sha256(text.as_bytes()), digest.trim());

        let mut pin = None;
        let mut engine = None;
        let mut script_hash = None;
        let mut counts: BTreeMap<&str, usize> = BTreeMap::new();
        let mut recorded: Option<DetectRecord> = None;
        let mut said: Vec<(i64, String)> = Vec::new();
        let mut toucher_pos = None;
        for line in text.lines() {
            let words: Vec<&str> = line.split(' ').collect();
            match words.as_slice() {
                ["pin", value] => pin = Some(*value),
                ["engine", value] => engine = Some(*value),
                ["script", hash] => script_hash = Some(*hash),
                ["detect", event, count] => {
                    let previous = counts.insert(*event, count.parse().unwrap());
                    assert_eq!(previous, None, "the recording counts {event} twice");
                }
                [
                    "detect",
                    event,
                    index,
                    "key",
                    key,
                    "owner",
                    owner,
                    "group",
                    group,
                    "linknum",
                    linknum,
                    "face",
                    face,
                    "st",
                    st,
                    "uv",
                    uv,
                    "pos",
                    pos,
                    "touchpos",
                    touchpos,
                ] => {
                    // The one record of the run is the touch's; the link
                    // message holds none. The recording predates the record's
                    // name, type and grab fields (Q272 added them for the
                    // touchcollision lines), so those three keep the pin's
                    // constructor defaults here.
                    assert_eq!((*event, *index), ("TOUCH_START", "0"));
                    assert!(recorded.is_none(), "the recording holds two records");
                    recorded = Some(DetectRecord {
                        key: (*key).to_owned(),
                        owner: (*owner).to_owned(),
                        group: (*group).to_owned(),
                        pos: triple(pos),
                        link_number: linknum.parse().unwrap(),
                        touch_face: face.parse().unwrap(),
                        touch_st: triple(st),
                        touch_uv: triple(uv),
                        touch_pos: triple(touchpos),
                        ..DetectRecord::default()
                    });
                }
                ["said", channel, hex] => said.push((channel.parse().unwrap(), unhex(hex))),
                ["toucher", _id, "at", x, y, z] => toucher_pos = Some(floats(x, y, z)),
                ["prim" | "event" | "queue", ..] => {}
                _ => panic!("unknown line in detect.txt: {line}"),
            }
        }

        // The run is the pin's Phlox on P4.5's script: Pin10 (D157).
        assert_eq!(pin, Some("7dbaf74dd6d4c520d31875b7e37a31fade29323a"));
        assert_eq!(engine, Some("InWorldz.Phlox"));
        assert_eq!(script_hash, Some(sha256(script.as_bytes()).as_str()));

        // A touch event carries one detect record; a link message the empty array.
        assert_eq!(
            counts.get("TOUCH_START"),
            Some(&1),
            "the touch does not carry one record"
        );
        assert_eq!(
            counts.get("LINK_MESSAGE"),
            Some(&0),
            "the link message is not empty"
        );
        // Phlox attaches the detect records when it posts the event
        // (`PhloxEngine.cs` 1790) and the getters read them from the running
        // event (`LSLSystemAPI.cs` 5198), so the two events the row names go
        // through the queue the record rides on: the touch is posted with the
        // one record the grab carried and the link message with the empty
        // array, and the popped events are what is compared with the
        // recording. A record that cannot survive the push and the pop fails
        // here.
        let fixture = recorded.expect("the recording's touch record");
        let mut queue = EventQueue::new();
        assert!(queue.push(PostedEvent::with_detect(
            Posted::Ordinary,
            DetectVars::one(fixture.clone()),
        )));
        assert!(queue.push(PostedEvent::with_detect(
            Posted::Ordinary,
            DetectVars::empty(),
        )));
        let touch_evt = queue.pop().expect("the touch event is queued");
        let link_evt = queue.pop().expect("the link message event is queued");
        assert!(queue.pop().is_none(), "the queue holds more events");
        let touch = touch_evt.detect();
        let link = link_evt.detect();
        assert_eq!(touch.len(), 1);
        assert!(link.is_empty());

        // The popped touch record is the recording's record, field for field,
        // and its position is the toucher's absolute position: the `Populate`
        // copy (`Helpers.cs` 203) that `ConvertDetectParams` stores as the
        // record's `Pos` (`PhloxEngine.cs` 2491), under the section 4 float
        // rule. The toucher and the prim stand at different places in the
        // recording, so the match is against the avatar's position and not
        // the prim's.
        let record = touch.get(0).expect("the popped touch carries its record");
        assert_eq!(record, &fixture);
        let toucher = toucher_pos.expect("the recording holds no toucher line");
        assert!(
            position_matches(record.pos, toucher),
            "the touch record's position is not the toucher's absolute position"
        );

        let read = |prefix: &str| -> String {
            let found = said
                .iter()
                .find(|(_, message)| message.starts_with(prefix))
                .unwrap_or_else(|| panic!("the script never said {prefix:?}"));
            found
                .1
                .strip_prefix(prefix)
                .unwrap()
                .trim_start()
                .to_owned()
        };
        for (channel, _) in &said {
            assert_eq!(*channel, 0, "a say left channel 0");
        }

        // The touch reads: Ferroan's getters answer what the script read of
        // Phlox's record — the keys and the link number exactly, the face
        // exactly, and the ST and UV under the section 4 float rule.
        assert_eq!(touch.key(0), read("touch key"));
        assert_eq!(touch.owner(0), read("touch owner"));
        assert_eq!(
            touch.link_number(0),
            read("touch linknum").parse::<i32>().unwrap()
        );
        assert_eq!(
            touch.touch_face(0),
            read("touch face").parse::<i32>().unwrap()
        );
        assert!(
            position_matches(touch.touch_st(0), triple(&read("touch st"))),
            "the touch ST is not the recording's"
        );
        assert!(
            position_matches(touch.touch_uv(0), triple(&read("touch uv"))),
            "the touch UV is not the recording's"
        );
        assert!(looks_like_key(touch.key(0)));
        assert!(looks_like_key(touch.owner(0)));

        // The link message reads index 0 of the empty array: out of range, the
        // face is −1 and the touch ST and UV are (−1, −1, 0), as the row names
        // and the recording's link reads carry, and the keys and link number
        // are the invalid record's nil key and 0.
        assert_eq!(link.touch_face(0), TOUCH_INVALID_FACE);
        assert_eq!(
            link.touch_face(0),
            read("link face").parse::<i32>().unwrap()
        );
        assert!(position_matches(link.touch_st(0), triple(&read("link st"))));
        assert!(position_matches(link.touch_uv(0), triple(&read("link uv"))));
        assert_eq!(link.key(0), NIL_KEY);
        assert_eq!(link.key(0), read("link key"));
        assert_eq!(link.owner(0), NIL_KEY);
        assert_eq!(link.owner(0), read("link owner"));
        assert_eq!(link.link_number(0), 0);
        assert_eq!(
            link.link_number(0),
            read("link linknum").parse::<i32>().unwrap()
        );

        // Out of range on the one-record set too: a negative index and the
        // index past the end answer the same invalid defaults, the row's own
        // statement of the out-of-range read.
        for outside in [-1, 1] {
            assert_eq!(touch.get(outside), None);
            assert_eq!(touch.touch_face(outside), TOUCH_INVALID_FACE);
            assert_eq!(touch.touch_st(outside), TOUCH_INVALID_TEXCOORD);
            assert_eq!(touch.touch_uv(outside), TOUCH_INVALID_TEXCOORD);
            assert_eq!(touch.key(outside), NIL_KEY);
            assert_eq!(touch.owner(outside), NIL_KEY);
            assert_eq!(touch.link_number(outside), 0);
        }
    }

    /// The default record is the invalid read: the `DetectParams` constructor
    /// defaults and `GetDetect`'s out-of-range answer are the same numbers,
    /// nil keys, 0, the position and the touch position zero, face −1 and ST
    /// and UV (−1, −1, 0).
    #[test]
    fn the_default_record_is_the_invalid_read() {
        let defaults = DetectRecord::default();
        assert_eq!(defaults.key, NIL_KEY);
        assert_eq!(defaults.owner, NIL_KEY);
        assert_eq!(defaults.group, NIL_KEY);
        assert_eq!(defaults.pos, [0.0; 3]);
        assert_eq!(defaults.link_number, 0);
        assert_eq!(defaults.touch_face, TOUCH_INVALID_FACE);
        assert_eq!(defaults.touch_st, TOUCH_INVALID_TEXCOORD);
        assert_eq!(defaults.touch_uv, TOUCH_INVALID_TEXCOORD);
        assert_eq!(defaults.touch_pos, [0.0; 3]);

        let empty = DetectVars::empty();
        assert_eq!(empty.get(0), None);
        assert_eq!(empty.key(0), NIL_KEY);
        assert_eq!(empty.owner(0), NIL_KEY);
        assert_eq!(empty.link_number(0), 0);
        assert_eq!(empty.touch_face(0), TOUCH_INVALID_FACE);
        assert_eq!(empty.touch_st(0), TOUCH_INVALID_TEXCOORD);
        assert_eq!(empty.touch_uv(0), TOUCH_INVALID_TEXCOORD);
        // A negative index is out of range too, and the i32 range's ends are
        // checked, never used raw.
        assert_eq!(empty.get(i32::MIN), None);
        assert_eq!(empty.get(i32::MAX), None);
    }
}
