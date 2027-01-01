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
// Also cited, and carrying no notice of its own:
//   Source/OpenSim.Region.ClientStack.LindenCaps/DisplayNameModule.cs.
//
// Ported to Rust for Ferroan from
//   Source/Phlox.ScriptEngine/LSLSystemAPI.cs
//   Source/OpenSim.Region.OptionalModules/World/NPC/NPCModule.cs
//   Source/OpenSim.Region.Framework/Scenes/ScenePresence.cs
//   Source/OpenSim.Region.Framework/Scenes/SceneGraph.cs
//   Source/OpenSim.Region.ClientStack.LindenCaps/DisplayNameModule.cs
//   OpenSim-NGC/OpenSim-Tranquillity @ 7dbaf74dd6d4c520d31875b7e37a31fade29323a
// Ferroan changes: Copyright (c) 2026 Ferroan contributors,
// SPDX-License-Identifier: MIT

//! Q484a's three names (P4.G9.10a, `TASKS.md` 676): the names the frame can
//! answer from the scene state it already owns, with no account service, no
//! display-name module and no prim-wide delivery. Every body here is
//! `Source/Phlox.ScriptEngine/LSLSystemAPI.cs` at Pin10 `7dbaf74dd6` —
//! `llKey2Name` 4305-4318, `llGetDisplayName` 4880-4887 and `llGetUsername`
//! 4894-4898 — and the signatures are the pinned engine's own `builtins.txt`
//! at secondlife/slua `a02d459aa0cb64a4c2b3dd4d841e67ba4a01d9b1` (113, 227 and
//! 254), the table that decides which argument crosses as a key and which as
//! text: all three take a `key` and answer a `string`.
//!
//! The frame thread answers every one of them (D39: the frame owns the scene
//! state). `frame.rs` holds the one dispatch arm that reaches this module and
//! the one `mod` line that declares it, as the busy-file rule for the Q795c
//! split asks: the row's scene methods live here and nowhere else.
//!
//! None of the three carries a gate, a permission test or a throttle at the
//! pin, and the three bodies reach `World` and nothing else, so no arm here
//! runs `scene_gate`. Every marker carries no `gate` key: it is the one
//! optional key a scene marker may also carry, and 329 of the 343 markers
//! under `crates/ferroan-scripting/src/bindings/` omit it. The `ll` table
//! carries no master-switch test either, so the generated arm runs none.
//!
//! The engine's deferral whitelist is a separate question, and the pin answers
//! it for two of the three — an earlier draft of this document said it named
//! none, which the file contradicts. `NeedsService` (`LSLSystemAPI.cs` 91-165)
//! names `llGetUsername` at 98 and returns `false` under the pin's own comment
//! "the region's own presences only"; it names `llGetDisplayName` at 100-107,
//! where a key that does not parse and a presence the region does not know both
//! return `false` and a known one returns
//! `World.RequestModuleInterface<IDisplayNameModule>() != null` at 106 — the
//! test the body itself makes at 4885, and the pin's own statement that the
//! display-name module is the only thing that can make this call defer.
//! `llKey2Name` the whitelist does not name; the `osKey2Name` case at 140 is
//! another function. Nothing here defers, then: in the module-absent branch
//! D-Q484a records, the whitelist returns `false` for all three, and that is
//! the branch this module answers.
//!
//! The reach is the frame's own name facts and no other, which is what makes
//! this row the half of Q484 the frame can answer: a presence the region holds
//! answers [`Self::presence_name`], the same string the collision refusal logs
//! (`NPCModule.cs` 173-174) and `llGetObjectDetails` already answers for the
//! same id (Q496, `LSLSystemAPI.cs` 11492-11542), and a part answers its
//! stored `name`. Q484b's two requests and `llName2Key` reach the account
//! service, which no production region has, and stay out of this row.
//!
//! What the row's recording cannot carry is recorded beside it, not here: the
//! pin's `llGetDisplayName` answers the region's `IDisplayNameModule` where it
//! has one, and Ferroan ports no such module, so this module answers the
//! module-absent branch for every region — the presence name. That divergence
//! is [`D-Q484a`](../../../../docs/decisions/D-Q484a-the-display-name-answer-is-the-presence-name.md)
//! and `docs/found/Q484a.md`, and the recording carries the branch Ferroan
//! answers.

use super::*;

/// The empty string every refusal and every miss in the row answers: the pin's
/// `string.Empty` at 4307, 4317, 4882, 4884 and 4896-4897.
fn name_empty() -> SceneAnswer {
    SceneAnswer::Value(SceneValue::Text(Vec::new()))
}

/// The key the call carries, or `None` where the pin's body answers `string.Empty`
/// before it looks anything up: no text slot at all — which cannot happen, the
/// generated arm having refused a block whose counts differ from the marker's
/// `args=k`, and is answered as the internal mismatch it would be — text that
/// [`crate::objects::omv_uuid_parsed`] does not parse, where the pin's
/// `UUID.TryParse` returns false (4307, 4882, 4896), or the zero key, which
/// parses and which the three bodies test for beside the parse (`key ==
/// UUID.Zero`).
///
/// The parse is OpenMetaverse's and not Rust's: [`crate::objects::omv_uuid_parsed`]
/// trims spaces and takes the 32- and 36-character forms only, the same
/// helper Q495's `llGetOwnerKey` runs for the same `UUID.TryParse` at 4297, so
/// the two rows cannot drift on what a key is.
fn name_fact_key(call: &SceneCall) -> Option<Uuid> {
    let target = call.args.texts.first()?;
    let text = String::from_utf8_lossy(target);
    let key = crate::objects::omv_uuid_parsed(&text)?;
    (!key.is_nil()).then_some(key)
}

impl Scene {
    /// The Q484a dispatch: the three scene bindings of the names row.
    ///
    /// `frame.rs` reaches this through one arm naming the three constants,
    /// which is the smallest hook the busy-file rule allows; every body is
    /// here. The arm in `frame.rs` names these three and no others, so an id
    /// that arrives here is the internal mismatch the bridge's own catch-all
    /// answers.
    pub(super) fn scene_name_facts(&self, call: &SceneCall) -> SceneAnswer {
        match call.func {
            SCENE_KEY2NAME => self.name_key2name(call),
            SCENE_GET_USERNAME => self.name_get_username(call),
            SCENE_GET_DISPLAY_NAME => self.name_get_display_name(call),
            other => {
                SceneAnswer::Failed(format!("scene call {other} has no name-facts handler").into())
            }
        }
    }

    /// The presence half of the reach: the name the frame holds for an agent
    /// the region has, `None` for one it has not.
    ///
    /// [`Self::presence_name`] is the pin's `ScenePresence.Name`
    /// (`ScenePresence.cs` 1200-1202, `String.Format("{0} {1}", Firstname,
    /// Lastname)` from the controlling client): the seat's look for an NPC and
    /// the viewer's look for everyone else, and empty for a presence with
    /// neither. A child agent reads it the same way — the pin's
    /// `SceneGraph.GetScenePresence` reads the region-wide presence map
    /// (`SceneGraph.cs` 995-1013) and so answers a child, which is what the
    /// body's own remarks at 4875-4877 say ("an avatar the region holds, root
    /// or child, else """).
    fn name_of_presence(&self, key: Uuid) -> Option<String> {
        let avatar = self.presences.get(&key)?;
        Some(self.presence_name(key, avatar))
    }

    /// The part half of the reach: a part's stored name, `None` for a key that
    /// is not a part in this scene.
    ///
    /// `SceneGraph.GetSceneObjectPart` (`SceneGraph.cs` 1316-1335) resolves
    /// through the scene-wide part map and answers a part whose parent group is
    /// neither null nor deleted, any part root or child; the frame's
    /// `local_id_of_uuid` plus `script_part` is the same lookup Q495's
    /// `llGetOwnerKey` runs at 4298 for the same call, so the two rows answer
    /// the same set of keys.
    fn name_of_part(&self, key: Uuid) -> Option<String> {
        let local = self.objects.local_id_of_uuid(key)?;
        let part = self.objects.script_part(local)?;
        Some(part.name.clone())
    }

    /// `llKey2Name` (`LSLSystemAPI.cs` 4305-4318), the row's one body that
    /// reads two facts and not one. An unparseable key or the zero key answers
    /// the empty string at 4307 — note that this is *not* what the body beside
    /// it at 4295-4304 does, `llGetOwnerKey` answering the zero key and the
    /// carried text for those two cases, so the two rows cannot share a
    /// helper; a presence in the region answers its `Name` at 4310-4311, else a
    /// part answers its `Name` at 4314-4315, else the empty string at 4317.
    /// The order is the pin's: the presence is looked for first, so a key that
    /// is both — which no scene holds, the two maps being disjoint — would
    /// answer the avatar.
    fn name_key2name(&self, call: &SceneCall) -> SceneAnswer {
        let Some(key) = name_fact_key(call) else {
            return name_empty();
        };
        if let Some(name) = self.name_of_presence(key) {
            return SceneAnswer::Value(SceneValue::Text(name.into_bytes()));
        }
        if let Some(name) = self.name_of_part(key) {
            return SceneAnswer::Value(SceneValue::Text(name.into_bytes()));
        }
        name_empty()
    }

    /// `llGetUsername` (`LSLSystemAPI.cs` 4894-4898): an unparseable key or the
    /// zero key answers the empty string at 4896, else
    /// `World?.GetScenePresence(key)?.Name ?? string.Empty` — an avatar the
    /// region holds, root or child, and no grid lookup, as the remarks at
    /// 4872-4878 say. A key that is a part answers the empty string here where
    /// `llKey2Name` answers the part's name: this body never reaches the part
    /// map. The two requests beside it, which answer for an absent avatar
    /// through the account service, are Q484b's.
    fn name_get_username(&self, call: &SceneCall) -> SceneAnswer {
        let Some(key) = name_fact_key(call) else {
            return name_empty();
        };
        match self.name_of_presence(key) {
            Some(name) => SceneAnswer::Value(SceneValue::Text(name.into_bytes())),
            None => name_empty(),
        }
    }

    /// `llGetDisplayName` (`LSLSystemAPI.cs` 4880-4887), and the row's one
    /// divergence. The pin's body answers an unparseable key or the zero key
    /// with the empty string at 4882, a key that is not a presence with the
    /// empty string at 4884, and then the region's `IDisplayNameModule` at
    /// 4885-4886: `names.GetDisplayName(key) ?? string.Empty` where the region
    /// has one, and `sp.Name` where it does not.
    ///
    /// Ferroan answers the second branch always. No row ports
    /// `IDisplayNameModule`, the pin's being a three-line supply over
    /// `UserManagementModule.GetUserData(avatar).ViewerDisplayName`
    /// (`DisplayNameModule.cs` 92-102) that the region registers only when
    /// `[ClientStack.LindenCaps] Cap_SetDisplayName` reads `localhost`
    /// (34-36) — and a region with no user-management module has no
    /// `GetUserData` to answer from either. The divergence, the config that
    /// would enable the module at the pin and what the module would answer
    /// there, is
    /// [`D-Q484a`](../../../../docs/decisions/D-Q484a-the-display-name-answer-is-the-presence-name.md).
    fn name_get_display_name(&self, call: &SceneCall) -> SceneAnswer {
        let Some(key) = name_fact_key(call) else {
            return name_empty();
        };
        match self.name_of_presence(key) {
            Some(name) => SceneAnswer::Value(SceneValue::Text(name.into_bytes())),
            None => name_empty(),
        }
    }
}
