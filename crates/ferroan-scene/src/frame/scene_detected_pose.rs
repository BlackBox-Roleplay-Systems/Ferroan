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
// Ported to Rust for Ferroan from
//   Source/Phlox.ScriptEngine/LSLSystemAPI.cs
//   OpenSim-NGC/OpenSim-Tranquillity @ 7dbaf74dd6d4c520d31875b7e37a31fade29323a
// Ferroan changes: Copyright (c) 2026 Ferroan contributors,
// SPDX-License-Identifier: MIT

//! Q494's detected-pose bindings: the running detect, the pose the
//! engine detects, and the touch geometry it reports.
//!
//! Q795c moved this group out of `crate::frame`'s `impl Scene` and edited no
//! body, so a feature that edits one of these methods lands here and not in
//! `frame.rs`, and a merge that changes one lands here too. The banner and the
//! comment under it came with the group. The split command runs only against
//! an unsplit `frame.rs`: once the move has landed, main's `frame.rs` declares
//! this module and the command refuses it, so a later round resolves in the
//! child modules, or restores the `frame.rs` from before the declarations
//! landed and re-runs `banners all`. A method the move took out is
//! `pub(super)`, which is the visibility a private method of `crate::frame`
//! had before the move: the frame module and its descendants, and no one else.
//! The measurement behind the split and the rest of the map are in
//! [docs/found/Q795.md](../../../../docs/found/Q795.md).

use super::*;

impl Scene {
    // ── The Q494 detected pose and touch-geometry bindings ────────────────
    //
    // The pin's ten bodies are `LSLSystemAPI.cs` 5218-5221 and 5248-5253 at
    // Pin10 7dbaf74dd6, every one of them `GetDetect(n).<field>`, where
    // `GetDetect` (5196-5199) reads the running event's detect array —
    // `m_thisScript?.ScriptState?.RunningEvent?.DetectVars` — and answers
    // `InvalidDetect()` (5207-5214) for an index outside `0 <= n < len`.
    //
    // This is the tree's second scene row whose answers are not the scene's,
    // after Q510's Time row: the array belongs to the script's own running
    // event and lives on the script thread with the posted queue, so the
    // thread publishes it through `SharedRuntime` where a drive hands an
    // object event's head to its handler and the frame answers from it here,
    // while that thread is blocked inside the call (D181). Nothing here reads
    // a part, a group or the stored scene.
    //
    // One rule differs from Q510's and it is the pin's: a session that has
    // published no array answers the **invalid record**, not
    // `NO_RUNTIME_MARK`. The pin's `RunningEvent == null` makes
    // `GetDetect` answer `InvalidDetect()`, which is a value the script
    // reads and not an error, so a refusal here would kill a script the pin
    // lets run. `DetectVars`' out-of-range defaults are that record, so the
    // empty array answers exactly what an index past a published one does.
    //
    // The read rule itself — which field, which out-of-range answer, and the
    // rotation's zero-versus-identity asymmetry — is `DetectVars`' in
    // `crates/ferroan-scripting/src/detect.rs`, which cites the getters and
    // the record's fields. These handlers only take the array and the index
    // and answer the kind each binding's marker names.

    /// The calling session's running detect array, or the empty one, and the
    /// index the script asked for (Q494).
    ///
    /// The empty array is the pin's `InvalidDetect()` read through
    /// [`DetectVars`]' out-of-range defaults. The index is the marker's one
    /// integer argument, which the generated arm's count check already
    /// bounded to exactly one before the call reached here; `first` keeps a
    /// call that arrived without it answering the invalid record rather than
    /// panicking, and `DetectVars::get` bounds it against the array's own
    /// length, so no read of a script-supplied index can run off the end.
    pub(super) fn running_detect(&self, call: &SceneCall) -> (Arc<DetectVars>, i32) {
        let detect = self
            .script_runtime
            .as_ref()
            .and_then(|runtime| runtime.detect(call.session))
            .unwrap_or_default();
        let index = call.args.ints.first().copied().unwrap_or(0);
        (detect, index)
    }

    /// `llDetectedPos` (Q494): `GetDetect(n).Pos` (`LSLSystemAPI.cs` 5218),
    /// the detected agent's or object's world position.
    pub(super) fn scene_detected_pos(&self, call: &SceneCall) -> SceneAnswer {
        let (detect, n) = self.running_detect(call);
        SceneAnswer::Value(SceneValue::Vector(detect.pos(n)))
    }

    /// `llDetectedVel` (Q494): `GetDetect(n).Vel` (5219), the detected
    /// agent's or object's world velocity.
    pub(super) fn scene_detected_vel(&self, call: &SceneCall) -> SceneAnswer {
        let (detect, n) = self.running_detect(call);
        SceneAnswer::Value(SceneValue::Vector(detect.vel(n)))
    }

    /// `llDetectedGrab` (Q494): `GetDetect(n).Grab` (5220), the offset the
    /// region's grab path named — zero for `touch_start` and `touch_end`, the
    /// moved offset for a grab update.
    pub(super) fn scene_detected_grab(&self, call: &SceneCall) -> SceneAnswer {
        let (detect, n) = self.running_detect(call);
        SceneAnswer::Value(SceneValue::Vector(detect.grab(n)))
    }

    /// `llDetectedRot` (Q494): `GetDetect(n).Rot` (5221), the detected
    /// agent's or object's world rotation. An out-of-range read answers the
    /// all-zero quaternion and not identity, which is the pin's own
    /// asymmetry; see `DETECT_ZERO_ROTATION` in the scripting crate's
    /// `src/detect.rs`. (Plain text, not an intra-doc link: the frame crate
    /// imports `DetectVars` and not that constant, so the link could not
    /// resolve.)
    pub(super) fn scene_detected_rot(&self, call: &SceneCall) -> SceneAnswer {
        let (detect, n) = self.running_detect(call);
        SceneAnswer::Value(SceneValue::Rotation(detect.rot(n)))
    }

    /// `llDetectedTouchUV` (Q494): `GetDetect(n).TouchUV` (5253), the touch's
    /// UV coordinates, `TOUCH_INVALID_TEXCOORD` with no surface data.
    pub(super) fn scene_detected_touch_uv(&self, call: &SceneCall) -> SceneAnswer {
        let (detect, n) = self.running_detect(call);
        SceneAnswer::Value(SceneValue::Vector(detect.touch_uv(n)))
    }

    /// `llDetectedTouchFace` (Q494): `GetDetect(n).TouchFace` (5249), the
    /// touched face, `TOUCH_INVALID_FACE` with no surface data. The row's one
    /// integer answer.
    pub(super) fn scene_detected_touch_face(&self, call: &SceneCall) -> SceneAnswer {
        let (detect, n) = self.running_detect(call);
        SceneAnswer::Value(SceneValue::Int(detect.touch_face(n)))
    }

    /// `llDetectedTouchPos` (Q494): `GetDetect(n).TouchPos` (5251), the
    /// position on the surface the touch landed, zero with no surface data —
    /// and never the detected agent's own position, which is `llDetectedPos`.
    pub(super) fn scene_detected_touch_pos(&self, call: &SceneCall) -> SceneAnswer {
        let (detect, n) = self.running_detect(call);
        SceneAnswer::Value(SceneValue::Vector(detect.touch_pos(n)))
    }

    /// `llDetectedTouchNormal` (Q494): `GetDetect(n).TouchNormal` (5250), the
    /// surface normal, zero with no surface data — not an invalid texcoord,
    /// which only the ST and UV take.
    pub(super) fn scene_detected_touch_normal(&self, call: &SceneCall) -> SceneAnswer {
        let (detect, n) = self.running_detect(call);
        SceneAnswer::Value(SceneValue::Vector(detect.touch_normal(n)))
    }

    /// `llDetectedTouchBinormal` (Q494): `GetDetect(n).TouchBinormal` (5248),
    /// the surface binormal, zero with no surface data.
    pub(super) fn scene_detected_touch_binormal(&self, call: &SceneCall) -> SceneAnswer {
        let (detect, n) = self.running_detect(call);
        SceneAnswer::Value(SceneValue::Vector(detect.touch_binormal(n)))
    }

    /// `llDetectedTouchST` (Q494): `GetDetect(n).TouchST` (5252), the touch's
    /// ST coordinates, `TOUCH_INVALID_TEXCOORD` with no surface data.
    pub(super) fn scene_detected_touch_st(&self, call: &SceneCall) -> SceneAnswer {
        let (detect, n) = self.running_detect(call);
        SceneAnswer::Value(SceneValue::Vector(detect.touch_st(n)))
    }
}
