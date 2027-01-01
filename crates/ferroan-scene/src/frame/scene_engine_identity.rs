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
// Also cited, under its own notice (BSD-3-Clause (Halcyon)):
//   Source/Phlox.ScriptEngine/LSLSystemAPI.cs.
//
// Ported to Rust for Ferroan from
//   Source/Phlox.ScriptEngine/LSLSystemAPI.cs
//   Source/OpenSim.Region.Framework/Scenes/SceneObjectPart.cs
//   Source/Phlox.ScriptEngine/OsslGate.cs
//   OpenSim-NGC/OpenSim-Tranquillity @ 7dbaf74dd6d4c520d31875b7e37a31fade29323a
// Ferroan changes: Copyright (c) 2026 Ferroan contributors,
// SPDX-License-Identifier: MIT

//! Q531's engine-identity bindings: the physics engine's type and
//! name, the ODE check and the volume detect.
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
    // ── The Q531 engine-identity and volume-detect bindings ───────────────
    //
    // The pin's bodies are `LSLSystemAPI.cs` 11829-11843, 12317-12321 and
    // 12696-12701 at Pin10 7dbaf74dd6 (the same bodies at Pin9), and the
    // flag write is `SceneObjectPart.ScriptSetVolumeDetect`
    // (`SceneObjectPart.cs` 5957-5978). The engine strings are the pin's
    // Jolt module's own, carried by `ferroan_physics::{ENGINE_TYPE,
    // ENGINE_NAME}`. The gate runs here, on the frame's answer, where the
    // pin's bodies run it: the three bare `OsslCheck()` calls stop the
    // script with the gate's text through the bridge's refusal, and
    // `osGetPhysicsEngineType`'s two refusals answer as empty text.

    /// `osGetPhysicsEngineType` (Q531, P4.G18.2): the pin's body at
    /// `LSLSystemAPI.cs` 11829-11835. Both refusals answer as empty text
    /// rather than stopping the script — the master switch off, and the
    /// `High` threat test refused, which the shipped `VeryLow` ceiling
    /// refuses by default, so a shipped region answers `""` here — and the
    /// pin's last line reads `World.PhysicsScene?.EngineType ?? "unknown"`.
    /// The frame's physics scene always starts as Jolt, so the null-scene
    /// branch has no counterpart and the answer is [`ENGINE_TYPE`].
    ///
    /// The gate test carries the calling part's owner, as the pin's `Test`
    /// reads `m_host.OwnerID` through an `OWNERUUID` grant line. The
    /// position is `[0.0; 3]`: this row's [`NoWorld`] answers no land, so
    /// the parcel tokens fail closed whatever the position holds, and a
    /// later scene-backed world line supplies the part's `AbsolutePosition`
    /// with the scene's own facts (Q418's stance, as the gate row in
    /// `ossl_gate.rs` records). The script's item rides the call as the
    /// pin's `OsslItem` reads it (Q533's review round):
    /// [`Self::scene_item_facts`] resolves it off the calling part's live
    /// inventory, so a `Creators_` grant reads the row's creator where the
    /// pin's `Test` reads `item.CreatorID`, and the item-less drives read
    /// the pin's null item.
    pub(super) fn scene_get_physics_engine_type(&self, call: &SceneCall) -> SceneAnswer {
        if !self.ossl.enabled() {
            return SceneAnswer::Value(SceneValue::Text(Vec::new()));
        }
        let host_owner = self
            .scene_owner_local(&call.owner)
            .and_then(|local_id| self.with_target(local_id, |target| target.part.owner_id))
            .unwrap_or_else(Uuid::nil);
        let item = self.scene_item_facts(call);
        let caller = CallContext {
            host_owner,
            host_position: [0.0; 3],
            item: item.as_ref(),
        };
        if self
            .ossl
            .test(
                ThreatLevel::High,
                "osGetPhysicsEngineType",
                &caller,
                &NoWorld,
            )
            .is_err()
        {
            return SceneAnswer::Value(SceneValue::Text(Vec::new()));
        }
        SceneAnswer::Value(SceneValue::Text(ENGINE_TYPE.as_bytes().to_vec()))
    }

    /// `osGetPhysicsEngineName` (Q531): the pin's body at
    /// `LSLSystemAPI.cs` 11838-11843 — the bare `OsslCheck()` (the gate's
    /// master switch only, `OsslGate.cs` 115-119), whose denial stops the
    /// script with the gate's text — then `World.PhysicsScene == null →
    /// "NoEngine"`, else `EngineName ?? "UnknownEngine"`. The frame's
    /// physics scene always starts as Jolt, so the null-scene branch has no
    /// counterpart and the answer is [`ENGINE_NAME`] (`"Jolt 5.x"`, the
    /// pin's Jolt backend's own name and version joined).
    pub(super) fn scene_get_physics_engine_name(&self) -> SceneAnswer {
        if let Err(error) = self.ossl.check() {
            return SceneAnswer::Failed(error.to_string().into());
        }
        SceneAnswer::Value(SceneValue::Text(ENGINE_NAME.as_bytes().to_vec()))
    }

    /// `osCheckODE` (Q531): the pin's body at `LSLSystemAPI.cs`
    /// 12317-12321 — the bare `OsslCheck()`, then
    /// `World?.PhysicsScene?.EngineType == "OpenDynamicsEngine" ? 1 : 0`.
    /// The frame's engine is Jolt ([`ENGINE_TYPE`]), so the pin's own test
    /// answers 0; Ferroan links no ODE module, and the row keeps the test
    /// so a later engine identity reads through it.
    pub(super) fn scene_check_ode(&self) -> SceneAnswer {
        if let Err(error) = self.ossl.check() {
            return SceneAnswer::Failed(error.to_string().into());
        }
        SceneAnswer::Value(SceneValue::Int(i32::from(
            ENGINE_TYPE == "OpenDynamicsEngine",
        )))
    }

    /// `osVolumeDetect` (Q531): the pin's body at `LSLSystemAPI.cs`
    /// 12696-12701 — the bare `OsslCheck()`, whose denial stops the script
    /// with the gate's text; then the null host, deleted group and attachment
    /// group all return with nothing run; then
    /// `m_host.ScriptSetVolumeDetect(detect != 0)`.
    ///
    /// The flag write runs through the stored scene's own
    /// [`crate::PrimFlagEdit::ScriptVolumeDetect`] path, which cites the
    /// pin's root and child rules; the change reaches the viewers with the
    /// frame's next offer, in frame order (D39). The pin checks no
    /// permission here, so no edit decision gates the write, as `llSetScale`
    /// does not. Unlike `llVolumeDetect` the flag is not recorded in the
    /// script's state, and the capacity and actor work `UpdatePrimFlags`
    /// hangs off the write stay on the physics row (D147).
    pub(super) fn scene_volume_detect(&self, call: &SceneCall) -> SceneAnswer {
        if let Err(error) = self.ossl.check() {
            return SceneAnswer::Failed(error.to_string().into());
        }
        // The pin's null host, deleted group and attachment group all
        // return: a gone part and a hidden one are the null host here, as
        // every scene read and write answers it (Q432c).
        let gone = SceneAnswer::Value(SceneValue::Void);
        let Some(local_id) = self.scene_owner_local(&call.owner) else {
            return gone;
        };
        let Some(facts) = self.objects.describe(local_id) else {
            return gone;
        };
        if facts.attachment {
            return gone;
        }
        let Some(&detect) = call.args.ints.first() else {
            // The generated arm checked the marker's counts before the
            // bridge ran; a call without its integer is the shape that
            // check cannot produce.
            return SceneAnswer::Failed("osVolumeDetect arrived without its integer".into());
        };
        let effect = self
            .objects
            .apply_flag_edit(&crate::PrimFlagEdit::ScriptVolumeDetect {
                local_id,
                set_volume: detect != 0,
            });
        self.offer_flag_effect(&effect);
        self.flush_storage_deletes();
        SceneAnswer::Value(SceneValue::Void)
    }
}
