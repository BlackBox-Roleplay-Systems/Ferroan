// Copyright (c) InWorldz Halcyon Developers
// Copyright (c) Contributors, http://opensimulator.org/
//
// Ported from LSL_Api.cs
// Massively adapted by InWorldz, LLC in March 2011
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
// Cite LSLSystemAPI.cs 1–7 and 9–37. The full Halcyon terms are also in
// licenses/Halcyon.txt.
//
// From HalcyonGrid/phlox (Source/Halcyon.Phlox/Glue/ISystemAPI.cs, commit e805a56).
// Licence: Apache License 2.0, see ThirdPartyLicenses/Phlox.txt and licenses/Phlox.txt.
// Modified 2026 by Legion Builds.
//
// Ported to Rust for Ferroan from
//   Source/Phlox.ScriptEngine/LSLSystemAPI.cs
//     (osForceAttachToAvatar 12954-12963, osForceDetachFromAvatar
//      13016-13024, osForceDropAttachment 13027-13034,
//      osForceDropAttachmentAt 13037-13044, osDropAttachment 13369-13377,
//      osDropAttachmentAt 13380-13388 and osGetNumberOfAttachments
//      14009-14023, and the `OsslCheck` every one of the nine opens with)
//   Source/InWorldz.Phlox/Glue/ISystemAPI.cs 601-608, 636-637 and 713 (the
//     declarations)
//   OpenSim-NGC/OpenSim-Tranquillity @
//     7dbaf74dd6d4c520d31875b7e37a31fade29323a
// Ferroan changes: the seven handlers keep the pin's order and its own line
// numbers at every step, and answer a refusal as the thrown text the pin's
// `VMException` carries. What they reach is this repository's other ports and
// keeps its own origin in its own file, so no second origin enters this header:
// Q571c's `AttachmentsModule.AttachObject` door, Q571h's
// `DetachSingleAttachmentToInv`, Q571d's two
// `DetachSingleAttachmentToGround` doors, Q571a's presence-side attachment
// registry and the pre-existing `scene_ossl_check`. No C# body is quoted into
// this file; the quotes live in the seven binding fragments that call it.
// Ferroan changes: Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT
//

//! Q512's (P4.G14.2) `os` attachment bindings: the seven calls this row
//! delivers over the attachment doors Q571 landed, and the two it does not.
//!
//! This file exists while `frame.rs` is being split (Q795): the row's new
//! scene methods land here and `frame.rs` carries only the `mod` line and the
//! dispatch arms, per the busy-file rule, the way `scene_script_attach.rs`
//! (Q478) and `scene_npc_movement.rs` (Q528) do. A method the frame's dispatch
//! or a neighbour reaches is `pub(super)`.
//!
//! The port is of `Source/Phlox.ScriptEngine/LSLSystemAPI.cs` at Pin10
//! `7dbaf74dd6`: `osForceAttachToAvatar` (12954-12963), `osForceDetachFromAvatar`
//! (13016-13024), `osForceDropAttachment` (13027-13034),
//! `osForceDropAttachmentAt` (13037-13044), `osDropAttachment` (13369-13377)
//! and `osDropAttachmentAt` (13380-13388), and `osGetNumberOfAttachments`
//! (14009-14023). Every one of the nine opens with a levelled `OsslCheck`,
//! which this module runs through [`Scene::scene_ossl_check`] — the pin's full
//! check with the real host owner and the calling script item's facts, under
//! the `NoWorld` stance D229 records — and answers a refusal as the thrown text
//! the pin's `VMException` carries, so the script stops with it on the debug
//! channel rather than hearing a shout.
//!
//! The row writes no second attach, detach or rez path. The attach rides Q571c's
//! `AttachmentsModule.AttachObject` door with this call site's three constants,
//! the same door Q478's `llAttachToAvatar` rides; the detach to inventory rides
//! Q571h's `DetachSingleAttachmentToInv` door; the two ground drops ride Q571d's
//! `DetachSingleAttachmentToGround` doors, the no-position form computing the
//! wearer-relative offset itself; and the count reads the presence-side lists
//! Q571a's registry fills through `Scene::attachments_at`, the port of
//! `ScenePresence.GetAttachments(uint)` that the registry landed waiting for a
//! consumer.
//!
//! Two of the nine are not here, and [docs/found/Q512.md](../../../../docs/found/Q512.md)
//! names the gap: `osForceAttachToAvatarFromInventory` (12982-12986) and
//! `osForceAttachToOtherAvatarFromInventory` (13008-13013, `TlVeryHigh` and the
//! parse guard ahead of the helper) both run the private helper at 12966-12979,
//! which moves the named item out of the prim's inventory into the avatar's with
//! `World.MoveTaskInventoryItem` (`Scene.Inventory.cs` 2127-2131, the overload
//! that names the avatar and hands on to the client form at 2056) and then rezzes
//! the moved item's id through `RezSingleAttachmentFromInventory` (12978). The
//! move has no Ferroan counterpart, and the rez it feeds is the region's rez
//! worker's — the frame thread cannot read an item or its asset (D6), so the only
//! door that answers it hands a request to the region and awaits a reply no
//! script call can hold. Its four refusals have nowhere to land either:
//! `Could not find object '<itemName>'` (12971), `Unable to attach, item
//! '<itemName>' is not an object.` (12972), `Unable to attach coalesced object,
//! item '<itemName>'` (12973, no full stop) and the move's own `message` (12977),
//! all four plain `ShoutError` on the debug channel under `Script error: ` (658-663,
//! which is why the script hears one and pauses nothing), while an avatar who is
//! not here returns silently (12975). Both names stay declared in
//! `slua-patch/ossl-builtins.txt` 270-271, so Ferroan's routing answers them with
//! its unbound-name placeholder — `Script error: Command not implemented: <name>`
//! on the debug channel and the script goes on — which is the pin's own
//! `NotImplemented` shape (278) for a function it does not carry, the rule
//! `crates/ferroan-scripting/entries/ossl-and-iw-routing.md` states.
//!
//! The pin's `RequestModuleInterface<IAttachmentsModule>` null gates have no
//! counterpart here either, for the reason Q478's module states: the module is
//! always installed, and a disabled one answers false or returns through the
//! door, which every one of these bodies ignores exactly as the pin's does.
//! `GetScriptExperienceId()` (12962) likewise: the group side carries no
//! experience id to read, and `docs/found/Q478.md` records the absence.

use super::*;

use super::scene_permissions::PERM_ATTACH;

impl Scene {
    // ── The Q512 attach bindings ───────────────────────────────────────────
    //
    // Each body cites the pin's lines under its own name. Four of the seven
    // share one leg — the four ground drops all read the part's owner and not
    // the wearer — and that leg is one helper below, because the pin's four
    // bodies carry it four times word for word.

    /// The pin's `OsslCheck(level, function)` for one of this row's calls, and
    /// the answer a refusal carries: the thrown text as a failed answer, which
    /// the engine writes into the Lua error and the script stops with
    /// (`OsslGate.cs` 115-128 throws `VMException`, and the comment at
    /// `LSLSystemAPI.cs` 11742 names the debug-channel message it leaves).
    /// `None` is the pass, and the body runs on.
    fn ossl_stop(
        &self,
        level: ThreatLevel,
        function: &'static str,
        call: &SceneCall,
    ) -> Option<SceneAnswer> {
        self.scene_ossl_check(level, function, call)
            .err()
            .map(|error| SceneAnswer::Failed(error.to_string().into()))
    }

    /// The four ground-drop bodies' shared leg, in their order: the part the
    /// call names, the group it resolves to, the worn test at 13030, 13040,
    /// 13373 and 13384, and then `World?.GetScenePresence(m_host.ParentGroup
    /// .OwnerID)` at 13032, 13042, 13375 and 13386. `None` is the pin's silent
    /// return at every one of them, and it covers both halves of the wearer
    /// question: an owner who has left the region is not there, and an object
    /// worn by someone other than its owner reaches the door with this owner's
    /// presence, where the door's own `so.AttachedAvatar != sp.UUID` refusal
    /// (`AttachmentsModule.cs` 839) stops it and changes nothing.
    ///
    /// The wearer is read off the group's owner and not off the presence-side
    /// lists, which is the pin's own choice and the difference between these
    /// four and `osForceDetachFromAvatar` below.
    fn drop_subject(&self, call: &SceneCall) -> Option<(Uuid, u32)> {
        let local_id = self.scene_owner_local(&call.owner)?;
        let facts = self.objects.describe(local_id)?;
        if !facts.attachment {
            return None;
        }
        // 13032 and its three peers: the owner's presence, or nothing.
        if !self.presences.contains_key(&facts.owner_id) {
            return None;
        }
        Some((facts.owner_id, facts.root_local_id))
    }

    /// The mask the two `osDrop*` bodies read at 13372 and 13383 —
    /// `((OsslItem?.PermsMask ?? 0) & PERMISSION_ATTACH) == 0` — as the caller's
    /// grant alone. [`Self::attach_grant`] is the pin's `OsslItem`: the part the
    /// call names and the grant its script item carries, and `None` for a null
    /// host, a call with no item and a row the part does not hold, which the
    /// pin's `?? 0` makes answer no permission and hear the shout. The other
    /// seven of the nine never read a mask; `osForceDropAttachment` is
    /// `osDropAttachment` with this line cut, which is the whole difference
    /// between the pair.
    fn drop_attach_mask(&self, call: &SceneCall) -> i32 {
        self.attach_grant(call).map_or(0, |(_, mask)| mask)
    }

    /// The pin's `ShoutError("Cannot drop attachment. Permissions not granted.")`
    /// (13372, 13383): the plain form, so the text rides DEBUG_CHANNEL under
    /// `Script error: ` and the script pauses nothing — the 15 ms the
    /// `ScriptShoutError` wrappers add (269-273) are not this body's, and the
    /// sleep is zero as Q478's attach forms carry their own plain shout.
    fn drop_permission_shout() -> SceneAnswer {
        SceneAnswer::ValueDelayed {
            value: SceneValue::Void,
            sleep_ms: 0,
            shout: Some(script_error_shout(
                "Cannot drop attachment. Permissions not granted.",
            )),
        }
    }

    /// `osForceAttachToAvatar` (`LSLSystemAPI.cs` 12954-12963): the gate, then
    /// the pin's own order — the part and its group, the owner's presence with
    /// the child-agent test, and only then `IsAttachment` — and Q571c's
    /// `AttachObject` door with this call site's three constants: `silent`
    /// false, `addToInventory` true and `append` true (12962, the same "appends"
    /// its comment carries). No permission is read, so this attaches where Q478's
    /// `llAttachToAvatar` shouts, and the wearer is the part's owner and not the
    /// caller, which is the "onto the owner" the pin's comment names. The
    /// door's answer is ignored as at 12962: a refused point reports through
    /// its own limit readout and the script hears nothing either way.
    pub(super) fn scene_force_attach_to_avatar(&mut self, call: &SceneCall) -> SceneAnswer {
        let silent = || SceneAnswer::Value(SceneValue::Void);
        if let Some(answer) = self.ossl_stop(ThreatLevel::High, "osForceAttachToAvatar", call) {
            return answer;
        }
        // 12957: `m_host?.ParentGroup == null`.
        let Some(local_id) = self.scene_owner_local(&call.owner) else {
            return silent();
        };
        let Some(facts) = self.objects.describe(local_id) else {
            return silent();
        };
        // 12959-12960: the owner's presence, and a child agent. The order is
        // the pin's and not Q478's: the wearer is read before `IsAttachment`,
        // so a child agent wearing an object that is already worn answers here.
        if !self
            .presences
            .get(&facts.owner_id)
            .is_some_and(|avatar| !avatar.body.is_child())
        {
            return silent();
        }
        // 12961: "as llAttachToAvatar: already attached fails silently".
        if facts.attachment {
            return silent();
        }
        let Some(&point) = call.args.ints.first() else {
            return SceneAnswer::Failed(
                "osForceAttachToAvatar arrived without its attach point".into(),
            );
        };
        // 12962: the door. The point narrows into the door's `u8` where the pin
        // casts to `uint`, and costs nothing: the door's own `&= 0x7f` keeps the
        // low seven bits ahead of the last-valid-point bound, and a `u8`
        // truncation preserves bits 0-7, so the masked point is the same for
        // every `int`. 257 wears at Chest in both, its low seven bits being 1;
        // 632 and -1 are refused in both, 120 and 127 being past the bound.
        self.attach_object(
            facts.owner_id,
            facts.root_local_id,
            point as u8,
            false,
            true,
            true,
        );
        silent()
    }

    /// `osForceDetachFromAvatar` (`LSLSystemAPI.cs` 13016-13024): the gate, the
    /// worn test at 13019, then the **wearer** and Q571h's
    /// `DetachSingleAttachmentToInv` door. No permission is read, so this
    /// detaches where Q478's `llDetachFromAvatar` shouts, and the presence it
    /// hands the door is the group's `AttachedAvatar` — the wearer — and not the
    /// owner, which is the difference between this and the four drops.
    ///
    /// Ferroan's group side carries no `AttachedAvatar` field, so the wearer is
    /// read off the presence-side lists through [`Self::wearer_of`], the
    /// stand-in Q478's detach leg already uses. That collapses two of the pin's
    /// tests into one and loses nothing: a group no presence holds answers none,
    /// which is the pin's null presence and its silent return, and an
    /// `AttachedAvatar` naming a presence that has left is the same case here,
    /// because a presence that left stops holding the group. The door's own
    /// 918-925 wearer refusal then re-reads the same fact and warns.
    pub(super) fn scene_force_detach_from_avatar(&mut self, call: &SceneCall) -> SceneAnswer {
        let silent = || SceneAnswer::Value(SceneValue::Void);
        if let Some(answer) = self.ossl_stop(ThreatLevel::High, "osForceDetachFromAvatar", call) {
            return answer;
        }
        // 13019: `m_host?.ParentGroup == null || !m_host.ParentGroup.IsAttachment`.
        let Some(local_id) = self.scene_owner_local(&call.owner) else {
            return silent();
        };
        let Some(facts) = self.objects.describe(local_id) else {
            return silent();
        };
        if !facts.attachment {
            return silent();
        }
        // 13020-13022: the wearer, and its null.
        let Some(wearer) = self.wearer_of(facts.root_local_id) else {
            return silent();
        };
        // 13023: the door. A temp attachment's zero `FromItemID` deletes the
        // group and writes nothing to the wearer's inventory, the pin's own
        // 930-931 reason; the door runs that branch and the save branch both.
        self.detach_single_attachment_to_inv(wearer, facts.root_local_id, Instant::now());
        silent()
    }

    /// `osForceDropAttachment` (`LSLSystemAPI.cs` 13027-13034): the gate, the
    /// shared leg, and Q571d's no-position ground door. The object lands 2.5
    /// metres along the wearer's own +X axis from where the wearer stands and
    /// unrotated, by the pin's 818-824 arithmetic, which the door runs from the
    /// presence's pose itself.
    pub(super) fn scene_force_drop_attachment(&mut self, call: &SceneCall) -> SceneAnswer {
        if let Some(answer) = self.ossl_stop(ThreatLevel::High, "osForceDropAttachment", call) {
            return answer;
        }
        let Some((owner, root)) = self.drop_subject(call) else {
            return SceneAnswer::Value(SceneValue::Void);
        };
        self.detach_single_attachment_to_ground(owner, root, Instant::now());
        SceneAnswer::Value(SceneValue::Void)
    }

    /// `osForceDropAttachmentAt` (`LSLSystemAPI.cs` 13037-13044): the same leg
    /// and Q571d's positioned door, with the script's own place and orientation
    /// written straight onto the rezzed group — `AbsolutePosition` at 874 and the
    /// `UpdateGroupRotationR` at 877, which 875's test runs only when the
    /// rotation is not `Quaternion.Identity`. No wearer pose and no offset is in
    /// it.
    pub(super) fn scene_force_drop_attachment_at(&mut self, call: &SceneCall) -> SceneAnswer {
        if let Some(answer) = self.ossl_stop(ThreatLevel::High, "osForceDropAttachmentAt", call) {
            return answer;
        }
        let Some((owner, root)) = self.drop_subject(call) else {
            return SceneAnswer::Value(SceneValue::Void);
        };
        let (Some(pos), Some(rot)) = (
            call.args.vectors.first().copied(),
            call.args.rotations.first().copied(),
        ) else {
            return SceneAnswer::Failed(
                "osForceDropAttachmentAt arrived without its position or rotation".into(),
            );
        };
        self.detach_single_attachment_to_ground_at(owner, root, pos, rot, Instant::now());
        SceneAnswer::Value(SceneValue::Void)
    }

    /// `osDropAttachment` (`LSLSystemAPI.cs` 13369-13377): `osForceDropAttachment`
    /// with the permission check in front of it, and the check runs before the
    /// worn test and before any presence is read, so a rezzed drive whose row
    /// carries no attach bit hears the shout whether or not the object is worn.
    pub(super) fn scene_drop_attachment(&mut self, call: &SceneCall) -> SceneAnswer {
        if let Some(answer) = self.ossl_stop(ThreatLevel::Moderate, "osDropAttachment", call) {
            return answer;
        }
        // 13372: the permission, and its shout.
        if self.drop_attach_mask(call) & PERM_ATTACH == 0 {
            return Self::drop_permission_shout();
        }
        let Some((owner, root)) = self.drop_subject(call) else {
            return SceneAnswer::Value(SceneValue::Void);
        };
        self.detach_single_attachment_to_ground(owner, root, Instant::now());
        SceneAnswer::Value(SceneValue::Void)
    }

    /// `osDropAttachmentAt` (`LSLSystemAPI.cs` 13380-13388): the same check and
    /// the same leg as the form above, with Q571d's positioned door.
    pub(super) fn scene_drop_attachment_at(&mut self, call: &SceneCall) -> SceneAnswer {
        if let Some(answer) = self.ossl_stop(ThreatLevel::Moderate, "osDropAttachmentAt", call) {
            return answer;
        }
        // 13383: the permission, and its shout.
        if self.drop_attach_mask(call) & PERM_ATTACH == 0 {
            return Self::drop_permission_shout();
        }
        let Some((owner, root)) = self.drop_subject(call) else {
            return SceneAnswer::Value(SceneValue::Void);
        };
        let (Some(pos), Some(rot)) = (
            call.args.vectors.first().copied(),
            call.args.rotations.first().copied(),
        ) else {
            return SceneAnswer::Failed(
                "osDropAttachmentAt arrived without its position or rotation".into(),
            );
        };
        self.detach_single_attachment_to_ground_at(owner, root, pos, rot, Instant::now());
        SceneAnswer::Value(SceneValue::Void)
    }

    /// `osGetNumberOfAttachments` (`LSLSystemAPI.cs` 14009-14023): the gate,
    /// then the strided pair answer — the point asked for and its count — over
    /// the points the script named. Four cases the body keeps apart: an empty
    /// point list, an avatar that is not a UUID and an avatar that is not on
    /// the region each answer the empty list (14013-14015), and none of the
    /// three is a wearer with nothing at the point asked, which answers one
    /// pair of zeros. The recording carries three of them: the one count
    /// fixture names three keys and all three are UUIDs, so the parse refusal's
    /// leg has no section and the drive beside it in
    /// `tests/ossl_attach_replay.rs` is its witness. A point at or below zero
    /// is appended and answers 0 (14020), so the negative point stays negative
    /// in the answer rather than becoming the guard, and a point named twice is
    /// answered twice.
    ///
    /// The count is `ScenePresence.GetAttachments(uint)`
    /// (`ScenePresence.cs` 5893-5910) through [`Self::attachments_at`]: every
    /// worn group whose point equals the point, and several objects may share a
    /// point. The pin casts an `int` to a `uint` and compares, so a point above
    /// the byte the presence list stores can never equal one and answers 0; a
    /// narrowing cast here would wrap 256 onto 0 and answer the zero point's
    /// count instead, so the bound is a test and not a truncation. Points at or
    /// below zero never reach it, behind 14020's guard.
    ///
    /// The list entries are read the way `LSLList.GetLSLIntegerItem`
    /// (`LSLList.cs` 414-435) reads one, through the shared accessor
    /// [`crate::particles::get_lsl_integer_item`]: an integer as it is, a float
    /// truncated toward zero, a text — and a key, which is a string inside
    /// Phlox's lists — through `Util.Encoding.CastToInt`, and anything else 0.
    /// The answer is bounded by the argument, which the scene list walk already
    /// charges against `script.scene-list-bytes` and `script.scene-list-depth`,
    /// so the pair list is at most twice a list the call could not have carried.
    pub(super) fn scene_get_number_of_attachments(&self, call: &SceneCall) -> SceneAnswer {
        let empty = || SceneAnswer::Value(SceneValue::List(Vec::new()));
        if let Some(answer) =
            self.ossl_stop(ThreatLevel::Moderate, "osGetNumberOfAttachments", call)
        {
            return answer;
        }
        // 14013: the length test first, then the parse.
        let Some(points) = call.args.lists.first() else {
            return empty();
        };
        if points.is_empty() {
            return empty();
        }
        // 14013: `UUID.TryParse(avatar, out UUID id)`. The key crossed as text,
        // a compressed key rendered to its 36 characters by the reader.
        let Some(id) = call
            .args
            .texts
            .first()
            .and_then(|text| try_parse_uuid(&String::from_utf8_lossy(text)))
        else {
            return empty();
        };
        // 14014-14015: `target == null`.
        if !self.presences.contains_key(&id) {
            return empty();
        }
        let mut values = Vec::with_capacity(points.len().saturating_mul(2));
        for entry in points {
            let point = crate::particles::get_lsl_integer_item(entry);
            values.push(ListValue::Int(point));
            let count = if point <= 0 || point > u8::MAX as i32 {
                0
            } else {
                self.attachments_at(id, point as u8).len() as i32
            };
            values.push(ListValue::Int(count));
        }
        SceneAnswer::Value(SceneValue::List(values))
    }
}
