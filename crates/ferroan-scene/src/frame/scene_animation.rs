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
//   Source/OpenSim.Region.Framework/Scenes/Animation/ScenePresenceAnimator.cs
//   Source/OpenSim.Region.Framework/Scenes/Animation/MovementAnimationOverrides.cs
//   OpenSim-NGC/OpenSim-Tranquillity @ 7dbaf74dd6d4c520d31875b7e37a31fade29323a
// Ferroan changes: Copyright (c) 2026 Ferroan contributors,
// SPDX-License-Identifier: MIT

//! Q476's animation bindings: the grant, the start and the stop,
//! and the override a script sets and resets.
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
    // ── The Q476 animation bindings ───────────────────────────────────────
    //
    // The pin's bodies are `LSLSystemAPI.cs` 4653-4686 (the two reads),
    // 4697-4737 (the name resolutions), 4736-4782 (the start and stop paths),
    // 4783-4806, 4807-4847 and 4848-4871 (the override trio) at Pin10
    // 7dbaf74dd6, with the animator's scripted paths at
    // `ScenePresenceAnimator.cs` 81-139 and the overrides at
    // `MovementAnimationOverrides.cs`. A gone part, a missing item, a zero
    // granter and a refused permission answer as the pin's null-host, null-
    // item, zero-granter and refused branches do: the writes nothing and the
    // reads the empty value. The pin's `ShoutError`/`ScriptShoutError` texts
    // on DEBUG_CHANNEL, its `AnimationGranterAbsent` (3569-3579) permission
    // clearing with the `run_time_permissions` post, and its
    // `TriggerScenePresenceUpdated` (no subscriber exists in the pin's
    // `Source/`) have no counterpart in the bridge, and docs/found/Q476.md
    // records each. The pin's second override-permission leg — the experience
    // permission (`HasExperiencePermission`, 21829-21845) — has no Ferroan
    // wiring; a script that holds no experience never reaches it, so the
    // recordings cannot tell the two apart.

    /// `InventoryAnimation` (`LSLSystemAPI.cs` 4719-4727 at Pin10) and
    /// `llSetAnimationOverride`'s inventory leg (`FindInventoryItem`,
    /// 19519-19528): the part's own inventory animation — the item whose name
    /// matches exactly and whose asset type is `AssetType.Animation` — by its
    /// asset id. The pin walks its task inventory in the dictionary's own
    /// order and takes the first match; the stored part keeps admission
    /// order, and a replayed part holds one animation item. A gone or hidden
    /// part holds none, as the pin's null-host walk answers none.
    pub(super) fn inventory_animation(&self, local_id: u32, name: &str) -> Option<Uuid> {
        let part = self.objects.script_part(local_id)?;
        part.items
            .iter()
            .find(|item| item.name == name && item.asset_type == ASSET_TYPE_ANIMATION)
            .map(|item| item.asset_id)
    }

    /// The pin's `GetInventorySelf` preamble (Q476): the part the call's
    /// owner names and the grant its script item carries, `None` for the
    /// pin's null host, its null item (a rezzed drive's call names none) and
    /// an item that is not the script's own.
    pub(super) fn scene_script_grant(&self, call: &SceneCall) -> Option<(u32, Uuid, i32)> {
        let local_id = self.scene_owner_local(&call.owner)?;
        let item_id = call.item?;
        let (granter, mask) = self.objects.part_item_grant(local_id, item_id)?;
        if granter.is_nil() {
            return None;
        }
        Some((local_id, granter, mask))
    }

    /// `llStartAnimation` (`LSLSystemAPI.cs` 4736 and 4752-4766 at Pin10):
    /// the script's own item's grant gates the call, the granter's presence
    /// answers it, and the name resolves against the part's inventory first
    /// and the built-in table second (`AnimationToStart`, 4697-4704) — never
    /// a key the table does not hold. The pin resolves after the presence
    /// check (4758-4759); both of Ferroan's failure branches are silent, so
    /// the two orders are unobservable here. A child granter and a refused
    /// permission answer the pin's silent branches; the pin's "Could not find
    /// animation" shout has no counterpart (found notes).
    pub(super) fn scene_start_animation(&mut self, call: &SceneCall) -> SceneAnswer {
        let silent = || SceneAnswer::Value(SceneValue::Void);
        let Some((local_id, granter, mask)) = self.scene_script_grant(call) else {
            return silent();
        };
        if mask & PERM_TRIGGER_ANIMATION == 0 {
            return silent();
        }
        let Some(name) = call.args.texts.first() else {
            return SceneAnswer::Failed("llStartAnimation arrived without its name".into());
        };
        let name = String::from_utf8_lossy(name);
        let Some(animation) = self
            .inventory_animation(local_id, &name)
            .or_else(|| get_default_animation(&name))
        else {
            return silent();
        };
        let object_id = self.objects.part_uuid(local_id).unwrap_or(Uuid::nil());
        let Some(avatar) = self.presences.get_mut(&granter) else {
            // The pin's AnimationGranterAbsent: no counterpart, silent.
            return silent();
        };
        if avatar.body.is_child() {
            return silent();
        }
        avatar.body.add_scripted_animation(animation, object_id);
        silent()
    }

    /// `llStopAnimation` (`LSLSystemAPI.cs` 4738 and 4768-4782 at Pin10): the
    /// same gates, and the stop form's own resolution — `AnimationToStop`
    /// (4710-4717): a parseable key as given first, then the part's
    /// inventory, then the built-in table — with no shout when nothing is
    /// found. Removing an id the set does not hold, and removing the default,
    /// are the pin's false branches: nothing changes.
    pub(super) fn scene_stop_animation(&mut self, call: &SceneCall) -> SceneAnswer {
        let silent = || SceneAnswer::Value(SceneValue::Void);
        let Some((local_id, granter, mask)) = self.scene_script_grant(call) else {
            return silent();
        };
        if mask & PERM_TRIGGER_ANIMATION == 0 {
            return silent();
        }
        let Some(name) = call.args.texts.first() else {
            return SceneAnswer::Failed("llStopAnimation arrived without its name".into());
        };
        let name = String::from_utf8_lossy(name);
        let Some(animation) = try_parse_uuid(&name)
            .or_else(|| self.inventory_animation(local_id, &name))
            .or_else(|| get_default_animation(&name))
        else {
            return silent();
        };
        let Some(avatar) = self.presences.get_mut(&granter) else {
            return silent();
        };
        if avatar.body.is_child() {
            return silent();
        }
        avatar.body.remove_scripted_animation(animation);
        silent()
    }

    /// `llGetAnimation` (`LSLSystemAPI.cs` 4653-4666 at Pin10): the movement
    /// state name the avatar's animator reports — no host, no item and no
    /// permission involved. An id that does not parse (the pin's
    /// `UUID.TryParse` gate, 4654) and an avatar the region does not hold or
    /// holds as a child answer ""; the answer is the animator's current
    /// movement (`CurrentMovementAnimation`, `ScenePresenceAnimator.cs` 78 at
    /// Pin10 — "STAND" for a presence that has not moved).
    pub(super) fn scene_get_animation(&self, call: &SceneCall) -> SceneAnswer {
        let empty = || SceneAnswer::Value(SceneValue::Text(Vec::new()));
        let Some(id) = call
            .args
            .texts
            .first()
            .and_then(|text| try_parse_uuid(&String::from_utf8_lossy(text)))
        else {
            return empty();
        };
        match self.presences.get(&id) {
            Some(avatar) if !avatar.body.is_child() => SceneAnswer::Value(SceneValue::Text(
                avatar.body.animator().current().name().as_bytes().to_vec(),
            )),
            _ => empty(),
        }
    }

    /// `llGetAnimationList` (`LSLSystemAPI.cs` 4668-4686 at Pin10): every
    /// animation the avatar's animator holds, the default first — the pin's
    /// `GetAnimationArray` (`ScenePresenceAnimator.cs` 614-618), as text
    /// entries: the pin's list holds each UUID's string (`anim.ToString()`),
    /// and the engine sniffs those texts to the pin's `TYPE_KEY` at the
    /// script's own `llGetListEntryType` call (Q476's
    /// `ll-entry-type-sniff` patch), so the recording's t4 lines match. The
    /// same gates as `llGetAnimation`: no host, no item, no permission.
    pub(super) fn scene_get_animation_list(&self, call: &SceneCall) -> SceneAnswer {
        let empty = || SceneAnswer::Value(SceneValue::List(Vec::new()));
        let Some(id) = call
            .args
            .texts
            .first()
            .and_then(|text| try_parse_uuid(&String::from_utf8_lossy(text)))
        else {
            return empty();
        };
        let Some(avatar) = self.presences.get(&id) else {
            return empty();
        };
        if avatar.body.is_child() {
            return empty();
        }
        let values = avatar
            .body
            .animator()
            .animations()
            .arrays()
            .iter()
            .map(|anim| ListValue::Text(anim.animation.hyphenated().to_string().into_bytes()))
            .collect();
        SceneAnswer::Value(SceneValue::List(values))
    }

    /// `llGetAnimationOverride` (`LSLSystemAPI.cs` 4783-4806 at Pin10): the
    /// state's override animation — by the built-in table's name when the
    /// table holds the id (4802-4804), by the UUID's own text otherwise. A
    /// null item or a zero granter answers "" silently (4785-4788); a refused
    /// permission answers "" where the pin shouts first (4790-4794); an
    /// absent or child granter (4797-4798) and an unset state (4800-4801)
    /// answer "".
    pub(super) fn scene_get_animation_override(&self, call: &SceneCall) -> SceneAnswer {
        let empty = || SceneAnswer::Value(SceneValue::Text(Vec::new()));
        let Some((_, granter, mask)) = self.scene_script_grant(call) else {
            return empty();
        };
        if mask & PERM_OVERRIDE_ANIMATIONS == 0 {
            // The pin's ShoutError (4793) then ""; the bridge carries none.
            return empty();
        }
        let Some(avatar) = self.presences.get(&granter) else {
            return empty();
        };
        if avatar.body.is_child() {
            return empty();
        }
        let Some(state) = call.args.texts.first() else {
            return SceneAnswer::Failed("llGetAnimationOverride arrived without its state".into());
        };
        let state = String::from_utf8_lossy(state);
        let animation = avatar.overrides.get_override(&state);
        if animation.is_nil() {
            return empty();
        }
        let text = animation_name(animation)
            .map(str::to_owned)
            .unwrap_or_else(|| animation.hyphenated().to_string());
        SceneAnswer::Value(SceneValue::Text(text.into_bytes()))
    }

    /// `llSetAnimationOverride` (`LSLSystemAPI.cs` 4807-4847 at Pin10): the
    /// same gates, then the animation resolves as a parseable UUID first (any
    /// UUID, not only a built-in's, 4827), the built-in table second (4829)
    /// and the part's inventory third (4832), and nothing found is the pin's
    /// "not found" shout's branch (4837-4841) — silent here, storing nothing.
    /// A refused permission stores nothing where the pin shouts first. The
    /// pin checks the presence before it resolves (4823-4824); both of
    /// Ferroan's failure branches are silent, so the orders are
    /// unobservable here.
    pub(super) fn scene_set_animation_override(&mut self, call: &SceneCall) -> SceneAnswer {
        let silent = || SceneAnswer::Value(SceneValue::Void);
        let Some((local_id, granter, mask)) = self.scene_script_grant(call) else {
            return silent();
        };
        if mask & PERM_OVERRIDE_ANIMATIONS == 0 {
            return silent();
        }
        let Some(state) = call.args.texts.first() else {
            return SceneAnswer::Failed("llSetAnimationOverride arrived without its state".into());
        };
        let Some(anim) = call.args.texts.get(1) else {
            return SceneAnswer::Failed(
                "llSetAnimationOverride arrived without its animation".into(),
            );
        };
        let state = String::from_utf8_lossy(state);
        let anim = String::from_utf8_lossy(anim);
        let Some(animation) = try_parse_uuid(&anim)
            .or_else(|| get_default_animation(&anim))
            .or_else(|| self.inventory_animation(local_id, &anim))
        else {
            return silent();
        };
        let Some(avatar) = self.presences.get_mut(&granter) else {
            return silent();
        };
        if avatar.body.is_child() {
            return silent();
        }
        avatar.overrides.set_override(&state, animation);
        silent()
    }

    /// `llResetAnimationOverride` (`LSLSystemAPI.cs` 4848-4871 at Pin10): the
    /// same gates, then the clear — the named state, or every state for
    /// "ALL" (`MovementAnimationOverrides.SetOverride` with the zero id,
    /// 4867). A refused permission clears nothing where the pin shouts first.
    pub(super) fn scene_reset_animation_override(&mut self, call: &SceneCall) -> SceneAnswer {
        let silent = || SceneAnswer::Value(SceneValue::Void);
        let Some((_, granter, mask)) = self.scene_script_grant(call) else {
            return silent();
        };
        if mask & PERM_OVERRIDE_ANIMATIONS == 0 {
            return silent();
        }
        let Some(state) = call.args.texts.first() else {
            return SceneAnswer::Failed(
                "llResetAnimationOverride arrived without its state".into(),
            );
        };
        let state = String::from_utf8_lossy(state);
        let Some(avatar) = self.presences.get_mut(&granter) else {
            return silent();
        };
        if avatar.body.is_child() {
            return silent();
        }
        avatar.overrides.set_override(&state, Uuid::nil());
        silent()
    }
}
