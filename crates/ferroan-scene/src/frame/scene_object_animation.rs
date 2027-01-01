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
//   Source/OpenSim.Region.Framework/Scenes/Scripting/ScriptUtils.cs
//   Source/OpenSim.Region.Framework/Scenes/SceneObjectPartInventory.cs
//   Source/OpenSim.Region.ClientStack.LindenUDP/LLClientView.cs
//   OpenSim-NGC/OpenSim-Tranquillity @ 7dbaf74dd6d4c520d31875b7e37a31fade29323a
// Ferroan changes: Copyright (c) 2026 Ferroan contributors,
// SPDX-License-Identifier: MIT

//! Q477's object-animation bindings: the animation names an object's
//! inventory holds and the one that plays them.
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
    // ── The Q477 object-animation bindings ─────────────────────────────────
    //
    // The pin's bodies are `LSLSystemAPI.cs` 16985-17014 at Pin10
    // 7dbaf74dd6 (`llGetObjectAnimationNames`, `llStartObjectAnimation`,
    // `llStopObjectAnimation`), over `SceneObjectPart`'s animation pair
    // (`SceneObjectPart.cs` 5981-6076: the sequence counter, `AddAnimation`,
    // `RemoveAnimation(string)`), the inventory resolution
    // (`ScriptUtils.cs` 45-53 over `SceneObjectPartInventory.cs`
    // 1174-1188) and the wire half of `ScheduleUpdate`
    // (`SceneObjectPart.cs` 3471-3500 into `LLClientView.cs` 5196-5244,
    // 5684-5712). A gone part answers the null host as every scene read and
    // write does (Q432c): the read the empty list, the writes nothing. The
    // pin's `DefaultAvatarAnimations` fallback for a name the inventory does
    // not resolve is not carried — its data is viewer-derived material the
    // port may not copy (AGENTS.md section 3) — so a miss starts nothing;
    // docs/found/Q477.md records the divergence and the probes that settled
    // the dictionary order and the `UUID.TryParse` grammar the stop argument
    // rides.

    /// The pin's animation asset type: `AssetType.Animation` (20), the type
    /// `ScriptUtils.GetAssetIdFromItemName` matches against `item.Type`
    /// (`SceneObjectPartInventory.cs` 1174-1188).
    pub(super) const ASSET_TYPE_ANIMATION: i32 = 20;

    /// `ScriptUtils.GetAssetIdFromItemName` (`ScriptUtils.cs` 45-53): the
    /// asset the part's inventory holds under `name` at the Animation asset
    /// type, the first match in the part's item order at `StringComparison
    /// .Ordinal` — case-sensitive, as the pin's (`SceneObjectPartInventory
    /// .cs` 1174-1188) — and `UUID.Zero` for a miss, which `AddAnimation`
    /// refuses (6002). The name arrives as the engine's text decoded lossily
    /// (the callers), as the pin's .NET string is whatever the engine's
    /// text became; a replacement character matches no stored name.
    pub(super) fn animation_asset_id(part: &ObjectPart, name: &str) -> Uuid {
        part.items
            .iter()
            .find(|item| item.asset_type == Self::ASSET_TYPE_ANIMATION && item.name == name)
            .map(|item| item.asset_id)
            .unwrap_or_else(Uuid::nil)
    }

    /// `llGetObjectAnimationNames` (Q477): the names the part plays, in the
    /// dictionary's enumeration order (`LSLSystemAPI.cs` 16985-16993 over
    /// `AnimationsNames`, `SceneObjectPart.cs` 5996-5998), and the empty
    /// list for the null or empty collection and for the gone part — the
    /// pin's null host reads `m_host?.AnimationsNames` as null and answers
    /// the empty list (16988-16989).
    pub(super) fn scene_get_object_animation_names(&self, call: &SceneCall) -> SceneAnswer {
        let names = self
            .scene_owner_local(&call.owner)
            .and_then(|local_id| self.objects.object_animation_names(local_id))
            .unwrap_or_default();
        SceneAnswer::Value(SceneValue::List(
            names
                .into_iter()
                .map(|name| ListValue::Text(name.into_bytes()))
                .collect(),
        ))
    }

    /// `llStartObjectAnimation` (Q477): the name resolves against the part's
    /// own inventory at the Animation asset type and the asset id goes to
    /// `AddAnimation` (`LSLSystemAPI.cs` 17000-17008, `SceneObjectPart.cs`
    /// 6000-6019). A miss resolves to `UUID.Zero`, which `AddAnimation`
    /// refuses, so nothing plays; Ferroan carries no default-avatar fallback
    /// (the section header above). The null host returns, and so does every
    /// refusal — the pin's body answers void either way. A start that lands
    /// offers the part's `Animations` word to the viewers
    /// (`ScheduleUpdate`, 3471-3500).
    pub(super) fn scene_start_object_animation(&self, call: &SceneCall) -> SceneAnswer {
        let nothing = SceneAnswer::Value(SceneValue::Void);
        let Some(local_id) = self.scene_owner_local(&call.owner) else {
            return nothing;
        };
        let Some(name) = call.args.texts.first() else {
            return SceneAnswer::Failed("llStartObjectAnimation arrived without its name".into());
        };
        // The name the pin stores and matches is the .NET string the engine's
        // text became; the lossy decoding is Ferroan's counterpart
        // (docs/found/Q477.md), and it is what the animation set holds.
        let name = String::from_utf8_lossy(name);
        let anim_id = self
            .objects
            .view(local_id)
            .map(|view| Self::animation_asset_id(&view.part, &name))
            .unwrap_or_else(Uuid::nil);
        if self.objects.add_object_animation(local_id, anim_id, &name) {
            self.offer_animations(local_id);
        }
        nothing
    }

    /// `llStopObjectAnimation` (Q477): `RemoveAnimation(string)`
    /// (`LSLSystemAPI.cs` 17011-17014 over `SceneObjectPart.cs` 6042-6076)
    /// — the argument parses as the pin's `UUID.TryParse` first, and a
    /// parsed id the part does not play stops the call without the name
    /// scan; a miss scans the playing names case-insensitively. A removal
    /// that lands offers the part's `Animations` word as the start does.
    pub(super) fn scene_stop_object_animation(&self, call: &SceneCall) -> SceneAnswer {
        let nothing = SceneAnswer::Value(SceneValue::Void);
        let Some(local_id) = self.scene_owner_local(&call.owner) else {
            return nothing;
        };
        let Some(arg) = call.args.texts.first() else {
            return SceneAnswer::Failed(
                "llStopObjectAnimation arrived without its argument".into(),
            );
        };
        // The pin's argument is a .NET string; the lossy decoding of text the
        // engine hands over that is not UTF-8 matches no played name or key,
        // so the call refuses exactly as an unmatched argument does.
        let arg = String::from_utf8_lossy(arg);
        if self.objects.remove_object_animation(local_id, &arg) {
            self.offer_animations(local_id);
        }
        nothing
    }
}
