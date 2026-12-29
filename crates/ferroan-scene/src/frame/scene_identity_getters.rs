// Copyright (c) 2015, InWorldz Halcyon Developers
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
// Cite LSLSystemAPI.cs 1–7 and 9–37, and the contributor lines and BSD grant at
// 1–3 of the OpenSimulator files named below. The full Halcyon terms are also in
// licenses/Halcyon.txt and the OpenSimulator terms in
// licenses/OpenSimulator-BSD-3-Clause.txt.
//
// This port remains available under the licences above and forms part of
// Ferroan's MIT-licensed work.
//
// Ported to Rust for Ferroan from
//   Source/Phlox.ScriptEngine/LSLSystemAPI.cs (the fifteen bodies and the helpers
//     they read: GetInventorySelf 527-555, llGetKey 1792, llGetOwner 1793,
//     llGetCreator 1794, llGetObjectName 1795, llSetObjectName 1798-1804,
//     llGetObjectDesc 1805, llSetObjectDesc 1807-1813, CapPrimName 1821-1825,
//     llGetNumberOfPrims 1841-1846, llGetLinkNumber 1847-1848, llGetScriptName
//     1850, llGetOwnerKey 4295-4304, GetLinkParts 7050-7080, GetLinkSitters
//     7090-7112, llGetLinkKey 9407-9417, llGetObjectLinkKey 9419-9431,
//     llGetLinkName 9441-9466 and llGetObjectPrimCount 11369-11374)
//   Source/OpenSim.Region.Framework/Scenes/SceneObjectPart.cs (OwnerID
//     1540-1545, CreatorID 566-571 and its CreatorIdentification setter
//     599-624, the rez constructor's four-way assignment 486, Name 692-698 and
//     its setter 699-718, Description 1152-1158, AddSittingAvatar 5863-5882 and
//     RemoveSittingAvatar 5892-5914)
//   Source/OpenSim.Region.Framework/Scenes/SceneObjectGroup.cs
//     (GetSittingAvatars 6751-6755 with its remarks 6743-6750,
//     GetSittingAvatarsCount 6777-6781, GetLinkNumPart 4192-4216, SetOwnerId
//     3190-3206 and SetOwner 3918-3944)
//   Source/OpenSim.Region.Framework/Scenes/SceneGraph.cs (GetSceneObjectPart
//     1316-1335)
//   Source/OpenSim.Region.Framework/Scenes/ScenePresence.cs (Name 1200-1202)
//   OpenSim-NGC/OpenSim-Tranquillity @ 7dbaf74dd6d4c520d31875b7e37a31fade29323a
// Ferroan changes: Copyright (c) 2026 Ferroan contributors,
// SPDX-License-Identifier: MIT

//! Q495's identity row (P4.G12.1, `TASKS.md` 670): the fifteen names, keys
//! and link numbers and the name and description setters. Every body here is
//! `Source/Phlox.ScriptEngine/LSLSystemAPI.cs` at Pin10 `7dbaf74dd6`, and the
//! signatures are the pinned engine's own `builtins.txt` at secondlife/slua
//! `a02d459aa0cb64a4c2b3dd4d841e67ba4a01d9b1` — the table that decides which
//! argument crosses as a key and which as text, not the pin's
//! `Source/InWorldz.Phlox/Glue/ISystemAPI.cs`.
//!
//! The frame thread answers every one of them (D39: the frame owns the scene
//! state). `frame.rs` holds the one dispatch arm that reaches this module and
//! the one `mod` line that declares it, as the busy-file rule for the Q795c
//! split asks: the row's scene methods live here and nowhere else.
//!
//! None of the fifteen carries a gate, a permission test, a throttle or a
//! service deferral at the pin — the engine's deferral whitelist
//! (`NeedsService`, `LSLSystemAPI.cs` 91-165) names none of them — so no arm
//! here runs `scene_gate`, and every marker carries no `gate` key.
//!
//! What the row's recording cannot carry is recorded beside it, not here:
//! the pin orders a group's seated avatars by the order they sat
//! (`SceneObjectGroup.m_sittingAvatars`, appended by
//! `SceneObjectPart.AddSittingAvatar` 5863-5882 and compacted by
//! `RemoveSittingAvatar` 5892-5914), and Ferroan's frame keeps no sit order —
//! [`Scene::sitters_of_group`] walks a `HashMap` — so [`Self::identity_sitters`]
//! orders the group's sitters by agent id instead. With one sitter, which is
//! what the recording seats, the two orders agree and every answer the pin
//! gives is the one answered here; with two, the pin's sit order and this
//! module's id order can disagree, and `docs/found/Q495.md` records it.

use super::*;

/// The name cap `CapPrimName` (`LSLSystemAPI.cs` 1821-1825) applies: 63
/// **.NET characters**, which are UTF-16 code units, counted before the store
/// and not by it. `SceneObjectPart.Name`'s setter (`SceneObjectPart.cs`
/// 699-718) keeps the value it is given uncapped in `osUTF8LargeName` — the
/// field the getter at 697 serves — and a second 63-unit copy in
/// `osUTF8Name`, so a stored name is as long as this cap allows and no
/// shorter.
const PRIM_NAME_CAP: usize = 63;

/// `CapPrimName` (`LSLSystemAPI.cs` 1821-1825): `name ??= string.Empty`, then
/// `name.Length <= 63 ? name : name.Substring(0, 63)`.
///
/// `.Length` and `Substring` count UTF-16 code units, so the cap is not a byte
/// cap and not a character cap: a 70-character name of `é` (two UTF-8 bytes
/// apiece, one unit each) is cut to 63 characters and 126 bytes, while a 70
/// ASCII character name is cut to 63 bytes. A null argument becomes the empty
/// string, and the cut is silent — no error, no event, and the pin's own test
/// at `Tests/InWorldz.Phlox.Tests/PrimParamsFaceAndValidationTests.cs`
/// 207-214 asserts `llGetObjectName()` answers 63 `n`s after a 100-`n` write.
///
/// When the cap lands inside a character outside the BMP the pin's
/// `Substring(0, 63)` keeps the leading UTF-16 unit of the pair, and the
/// `osUTF8` the setter builds encodes that unpaired surrogate the way
/// `Encoding.UTF8` does, as U+FFFD. The recording carries no such name — the
/// row's cap case is a multi-byte BMP one, which discriminates the unit count
/// from a byte count without the surrogate — so that branch is this
/// module's reading of .NET's encoder and not a measured answer;
/// `docs/found/Q495.md` records it.
fn cap_prim_name(name: &str) -> String {
    let mut cut = String::with_capacity(name.len().min(PRIM_NAME_CAP * 4));
    let mut units = 0usize;
    for ch in name.chars() {
        let width = ch.len_utf16();
        if units + width > PRIM_NAME_CAP {
            // The cap lands inside this character. A single surviving unit of
            // a pair is the unpaired surrogate `osUTF8` replaces.
            if width == 2 && PRIM_NAME_CAP - units == 1 {
                cut.push('\u{FFFD}');
            }
            break;
        }
        cut.push(ch);
        units += width;
    }
    cut
}

/// `UUID.Zero.ToString()`: the zero key in the lowercase hyphenated "D" form
/// every key answer in the row uses (`Tests/InWorldz.Phlox.Tests`' own
/// `NullKey` literal is that string, interchangeably with
/// `UUID.Zero.ToString()`).
fn zero_key() -> Vec<u8> {
    Uuid::nil().to_string().into_bytes()
}

impl Scene {
    /// The Q495 dispatch: the fifteen scene bindings of the identity row.
    /// `llGetOwner` is the fifteenth and the one the row's text did not expect
    /// to bind: P4.12 (Q246) shipped `ll_get_owner` for the permission session
    /// alone, and an ordinary region script had no `llGetOwner` at all, so this
    /// row binds the pin's one body for the region as id 49514 and
    /// `docs/found/Q495.md` carries the reading.
    ///
    /// `frame.rs` reaches this through one match arm naming the fifteen
    /// constants, which is the smallest hook the busy-file rule allows; every
    /// body is here.
    pub(super) fn scene_identity_getters(&self, call: &SceneCall) -> SceneAnswer {
        match call.func {
            SCENE_GET_KEY => self.identity_get_key(call),
            SCENE_GET_OWNER => self.identity_get_owner(call),
            SCENE_GET_LINK_NUMBER => self.identity_get_link_number(call),
            SCENE_GET_LINK_KEY => self.identity_get_link_key(call),
            SCENE_GET_LINK_NAME => self.identity_get_link_name(call),
            SCENE_GET_SCRIPT_NAME => self.identity_get_script_name(call),
            SCENE_GET_OWNER_KEY => self.identity_get_owner_key(call),
            SCENE_GET_OBJECT_NAME => self.identity_get_object_name(call),
            SCENE_SET_OBJECT_NAME => self.identity_set_object_name(call),
            SCENE_GET_OBJECT_DESC => self.identity_get_object_desc(call),
            SCENE_SET_OBJECT_DESC => self.identity_set_object_desc(call),
            SCENE_GET_CREATOR => self.identity_get_creator(call),
            SCENE_GET_NUMBER_OF_PRIMS => self.identity_get_number_of_prims(call),
            SCENE_GET_OBJECT_PRIM_COUNT => self.identity_get_object_prim_count(call),
            SCENE_GET_OBJECT_LINK_KEY => self.identity_get_object_link_key(call),
            // The arm in `frame.rs` names these fifteen and no others, so an
            // id that arrives here is the internal mismatch the bridge's own
            // catch-all answers.
            other => {
                SceneAnswer::Failed(format!("scene call {other} has no identity handler").into())
            }
        }
    }

    // ── The reads of the calling part ─────────────────────────────────────

    /// `llGetKey` (`LSLSystemAPI.cs` 1792): `m_host?.UUID.ToString() ??
    /// UUID.Zero.ToString()` — the **calling prim's** UUID, which for a script
    /// in a child prim is the child's and not the root's
    /// (`Tests/InWorldz.Phlox.Tests/LslSystemApiSeamTests.cs` 101-102 asserts
    /// it equals `rig.H.Prim.UUID`).
    fn identity_get_key(&self, call: &SceneCall) -> SceneAnswer {
        let Some(host) = self.scene_owner_local(&call.owner) else {
            return SceneAnswer::Value(SceneValue::Key(zero_key()));
        };
        let uuid = self
            .objects
            .script_part(host)
            .map_or_else(Uuid::nil, |part| part.uuid);
        SceneAnswer::Value(SceneValue::Key(uuid.to_string().into_bytes()))
    }

    /// `llGetOwner` (`LSLSystemAPI.cs` 1793): `m_host?.OwnerID.ToString() ??
    /// UUID.Zero.ToString()` — the **calling prim's** owner, which for a script
    /// in a child prim is the same key the root's answers, because one group has
    /// one owner and a link does not transfer it. The stored `owner_id` is the
    /// pin's `OwnerID` (`SceneObjectPart.cs` 1540-1545), seeded from the rezzer at 486
    /// and written by an ownership transfer, so a transferred object answers its
    /// new owner while `llGetCreator` beside it answers the one that rezzy it.
    ///
    /// P4.12 (Q246) bound this name for the permission session only —
    /// `executor.cpp` 19301's `ll_get_owner`, installed by `register_perms`
    /// 19590-19591 and reached from `populate_perms` and from no ordinary
    /// script's populate path — so before this row an ordinary region script
    /// calling `llGetOwner` stopped with the engine's "attempt to call a nil
    /// value". The two carriers answer the pin's one body: the probe's from the
    /// owner key its host handed the session (`ferroan_executor.h` 1240-1245),
    /// this one from the calling part's stored owner, which is the same field.
    /// The probe's `ll` table is built by `populate_perms`, which never calls
    /// `register_scene`, so the two installations do not meet and P4.12's
    /// recording is untouched. `docs/found/Q495.md` carries the reading.
    fn identity_get_owner(&self, call: &SceneCall) -> SceneAnswer {
        let Some(host) = self.scene_owner_local(&call.owner) else {
            return SceneAnswer::Value(SceneValue::Key(zero_key()));
        };
        let owner = self
            .objects
            .script_part(host)
            .map_or_else(Uuid::nil, |part| part.owner_id);
        SceneAnswer::Value(SceneValue::Key(owner.to_string().into_bytes()))
    }

    /// `llGetCreator` (`LSLSystemAPI.cs` 1794): `m_host?.CreatorID.ToString()
    /// ?? UUID.Zero.ToString()`. `CreatorID` is the part's own
    /// (`SceneObjectPart.cs` 566-571) and no ownership transfer writes it —
    /// the rez constructor sets `RezzerID = LastOwnerID = CreatorID = OwnerID`
    /// at 486, the `CreatorIdentification` setter parses it at 599-624, and
    /// neither `SetOwnerId` (`SceneObjectGroup.cs` 3190-3206) nor `SetOwner`
    /// (3918-3944) touches it — so a transferred object still answers the
    /// creator it was rezzy with. The stored field carries the pin's
    /// `CreatorIdentification` text, and [`crate::object_properties::creator_uuid`]
    /// is the head parse `DETAIL_CREATOR` and `iwGetLinkInventoryCreator`
    /// already read through.
    fn identity_get_creator(&self, call: &SceneCall) -> SceneAnswer {
        let Some(host) = self.scene_owner_local(&call.owner) else {
            return SceneAnswer::Value(SceneValue::Key(zero_key()));
        };
        let creator = self
            .objects
            .script_part(host)
            .map(|part| crate::object_properties::creator_uuid(&part.creator_id))
            .unwrap_or_else(Uuid::nil);
        SceneAnswer::Value(SceneValue::Key(creator.to_string().into_bytes()))
    }

    /// `llGetObjectName` (`LSLSystemAPI.cs` 1795): `m_host?.Name ??
    /// string.Empty` — the calling prim's own name, and the pin's `Name` getter
    /// (`SceneObjectPart.cs` 692-698) serves the **uncapped** `osUTF8LargeName`,
    /// not the 63-unit `osUTF8Name` the setter also keeps. Ferroan's stored
    /// `name` is that large field: the prim-row loaders cut the description,
    /// the two labels and the text and leave the name to be cut when the
    /// property block is encoded (`object_properties.rs`), so a name a
    /// non-script writer stored longer than the cap reads back whole here, as
    /// it does at the pin.
    fn identity_get_object_name(&self, call: &SceneCall) -> SceneAnswer {
        let Some(host) = self.scene_owner_local(&call.owner) else {
            return SceneAnswer::Value(SceneValue::Text(Vec::new()));
        };
        let name = self
            .objects
            .script_part(host)
            .map_or_else(String::new, |part| part.name);
        SceneAnswer::Value(SceneValue::Text(name.into_bytes()))
    }

    /// `llGetObjectDesc` (`LSLSystemAPI.cs` 1805): `m_host?.Description ??
    /// string.Empty`, the calling prim's own description, which its setter
    /// (`SceneObjectPart.cs` 1152-1158) cut to 127 bytes for every writer and
    /// answers empty for a null one.
    fn identity_get_object_desc(&self, call: &SceneCall) -> SceneAnswer {
        let Some(host) = self.scene_owner_local(&call.owner) else {
            return SceneAnswer::Value(SceneValue::Text(Vec::new()));
        };
        let desc = self
            .objects
            .script_part(host)
            .map_or_else(String::new, |part| part.description);
        SceneAnswer::Value(SceneValue::Text(desc.into_bytes()))
    }

    /// `llGetScriptName` (`LSLSystemAPI.cs` 1850): `GetInventorySelf()?.Name
    /// ?? string.Empty`. `GetInventorySelf` (527-555) reads the host's task
    /// inventory under `m_itemID` — the calling script's own item, which
    /// [`SceneCall::item`] carries — and answers the row only when
    /// `item.Type == 10`, the LSLText asset type, so the answer is the
    /// **inventory item's** name and not a file name, and a part holding no
    /// such row answers the empty string. The drive that runs a rezzed script
    /// carries no item, which is the pin's null item and the empty answer.
    fn identity_get_script_name(&self, call: &SceneCall) -> SceneAnswer {
        let Some(host) = self.scene_owner_local(&call.owner) else {
            return SceneAnswer::Value(SceneValue::Text(Vec::new()));
        };
        let Some(item) = call.item else {
            return SceneAnswer::Value(SceneValue::Text(Vec::new()));
        };
        let name = self
            .objects
            .script_item_name(host, item)
            .unwrap_or_default();
        SceneAnswer::Value(SceneValue::Text(name.into_bytes()))
    }

    // ── The counts and the link numbers ───────────────────────────────────

    /// `llGetLinkNumber` (`LSLSystemAPI.cs` 1847-1848):
    /// `m_host?.ParentGroup != null && m_host.ParentGroup.PrimCount > 1 ?
    /// m_host.LinkNum : 0`. The comment at 1847 states the guard's reason —
    /// Halcyon checks `PrimCount`, so a root left alone by a break reads 0
    /// whatever `LinkNum` it kept — and the pin's own test is
    /// `Tests/InWorldz.Phlox.Tests/LinksetNameNumberBreakTests.cs` 71-77, which
    /// sets `h.Prim.LinkNum = 1` on a delinked root and asserts 0. A gone host
    /// or a gone group answers 0 through the same test.
    fn identity_get_link_number(&self, call: &SceneCall) -> SceneAnswer {
        let Some(host) = self.scene_owner_local(&call.owner) else {
            return SceneAnswer::Value(SceneValue::Int(0));
        };
        let Some(members) = self.objects.group_local_ids(host) else {
            return SceneAnswer::Value(SceneValue::Int(0));
        };
        if members.len() <= 1 {
            return SceneAnswer::Value(SceneValue::Int(0));
        }
        let link = self
            .objects
            .script_part(host)
            .map_or(0, |part| part.link_num);
        SceneAnswer::Value(SceneValue::Int(link))
    }

    /// `llGetNumberOfPrims` (`LSLSystemAPI.cs` 1841-1846): Halcyon's
    /// `LinkCount`, the prims **plus the avatars seated on them** —
    /// `group == null ? 1 : group.PrimCount + group.GetSittingAvatarsCount()`.
    /// `GetSittingAvatarsCount` (`SceneObjectGroup.cs` 6777-6781) is the length
    /// of the group's sitting list, and it covers every sitter on any part of
    /// the group, as [`Scene::sitting_roots`] reads it for the parcel tally.
    /// `llGetObjectPrimCount` (11369-11374) is the count without the sitters,
    /// and the two disagree by exactly the seated avatars.
    fn identity_get_number_of_prims(&self, call: &SceneCall) -> SceneAnswer {
        let Some(host) = self.scene_owner_local(&call.owner) else {
            // A null host has no group, and the pin answers 1 for it.
            return SceneAnswer::Value(SceneValue::Int(1));
        };
        let Some(members) = self.objects.group_local_ids(host) else {
            return SceneAnswer::Value(SceneValue::Int(1));
        };
        let sitters = self
            .objects
            .root_local(host)
            .map_or(0, |root| self.identity_sitters(root).len());
        SceneAnswer::Value(SceneValue::Int(members.len() as i32 + sitters as i32))
    }

    /// `llGetObjectPrimCount` (`LSLSystemAPI.cs` 11369-11374): an unparseable
    /// key answers 0, and the answer is the addressed part's
    /// `ParentGroup.PrimCount` — any part of the scene, root or child, and the
    /// whole group's count. Sitters are not added, unlike
    /// [`Self::identity_get_number_of_prims`]. A key that names no part answers
    /// 0; `SceneGraph.GetSceneObjectPart` (`SceneGraph.cs` 1316-1335) answers
    /// null unless the part's group is neither null nor deleted, which is the
    /// gone-group leg here.
    fn identity_get_object_prim_count(&self, call: &SceneCall) -> SceneAnswer {
        let Some(target) = call.args.texts.first() else {
            return SceneAnswer::Failed("llGetObjectPrimCount arrived without its key".into());
        };
        let answered = |count: usize| SceneAnswer::Value(SceneValue::Int(count as i32));
        let Some(key) = crate::objects::omv_uuid_parsed(&String::from_utf8_lossy(target)) else {
            return answered(0);
        };
        let Some(local) = self.objects.local_id_of_uuid(key) else {
            return answered(0);
        };
        let Some(root) = self.objects.root_local(local) else {
            return answered(0);
        };
        answered(
            self.objects
                .group_local_ids(root)
                .map_or(0, |members| members.len()),
        )
    }

    // ── The link-number reads ─────────────────────────────────────────────

    /// `llGetLinkKey` (`LSLSystemAPI.cs` 9407-9417): a gone host and a gone
    /// group each answer the zero key, and otherwise the link number's prims —
    /// `GetLinkParts(linknumber).Take(2)` — and its seated avatars
    /// ([`Self::identity_link_sitters`], the pin's `GetLinkSitters`
    /// 7090-7112) are counted together, the answer being the one selection's
    /// key only when the two counts add up to exactly one: a prim's UUID for
    /// one prim, an avatar's UUID for one sitter. `.Take(2)` is the pin's own
    /// cheap test for "more than one", so a multi-prim selector answers the
    /// zero key without resolving it.
    ///
    /// Note the constant table is `GetLinkParts`'s and not
    /// [`Self::identity_get_link_name`]'s: link 0 answers the **root** here
    /// (7068-7070), the opposite of what `llGetLinkName` answers for 0 from
    /// the root, and `LINK_SET` in a two-prim linkset selects two prims and so
    /// answers the zero key. The pin's tests are
    /// `Tests/InWorldz.Phlox.Tests/LinkSelectorTests.cs` 141-185 and
    /// `SeatedAvatarLinkTests.cs` 121-138.
    fn identity_get_link_key(&self, call: &SceneCall) -> SceneAnswer {
        let gone = SceneAnswer::Value(SceneValue::Key(zero_key()));
        let Some(host) = self.scene_owner_local(&call.owner) else {
            return gone;
        };
        let Some(link) = call.args.ints.first() else {
            return SceneAnswer::Failed("llGetLinkKey arrived without its link number".into());
        };
        let prims: Vec<u32> = self
            .objects
            .link_parts(host, *link)
            .into_iter()
            .take(2)
            .collect();
        let sitters = self.identity_link_sitters(host, *link);
        if prims.len() + sitters.len() != 1 {
            return gone;
        }
        if let Some(&local) = prims.first() {
            let uuid = self
                .objects
                .script_part(local)
                .map_or_else(Uuid::nil, |part| part.uuid);
            return SceneAnswer::Value(SceneValue::Key(uuid.to_string().into_bytes()));
        }
        SceneAnswer::Value(SceneValue::Key(sitters[0].to_string().into_bytes()))
    }

    /// `llGetLinkName` (`LSLSystemAPI.cs` 9441-9466), with the rule its
    /// 9433-9440 comment states.
    ///
    /// Two things make this body unlike its neighbours. First, its miss answer
    /// is `nullKey`, and `nullKey` is `UUID.Zero.ToString()` (9443) — the zero
    /// key's **text**, not the empty string, because the SL wiki's "if link is
    /// out of bounds, NULL_KEY is returned" is the pin's wording for a string
    /// answer. Second, it does **not** consult `GetLinkParts`: it has Halcyon's
    /// own table, so `LINK_THIS` names the host in both linkset legs, the test
    /// preceding the negative branch at 9457 and 9462; from the root the other
    /// negatives — `LINK_SET`, `LINK_ALL_OTHERS`, `LINK_ALL_CHILDREN` and an
    /// unknown one alike — name link 2 through `GetLinkNumPart(2)`, and 0 names
    /// nothing; from a child, 0, `LINK_ROOT` and those same negatives name the
    /// root; and in a single-prim group only 0 and `LINK_THIS` name the prim.
    /// Only `linknumber >
    /// PrimCount` reaches the sitters, and there the answer is the one sitter's
    /// own name — `ScenePresence.Name`, "firstname lastname"
    /// (`ScenePresence.cs` 1200-1202) — or `nullKey`.
    ///
    /// The table's numbers are the engine's own and not the SL wiki's:
    /// `LINK_ROOT` 1, `LINK_SET` -1, `LINK_ALL_OTHERS` -2, `LINK_ALL_CHILDREN`
    /// -3 and `LINK_THIS` **-4** (`SlConst.cs` 134-138, the compiler's table at
    /// `DefaultConstants.cs` 291-295 — which is what an LSL script's `LINK_THIS`
    /// resolves to — and `LSLSystemAPI.cs` 6931-6933's own comment, "(-1 is
    /// LINK_SET, not LINK_THIS.)"). `0` and `LINK_THIS` are therefore different
    /// numbers here, and the `link == 0` leg is live rather than shadowed by the
    /// `LINK_THIS` test above it: the recording holds both, `linkname_this`
    /// answering the root's name against `linkname_0`'s zero key's text in the
    /// linkset section and `IdentityChild` against `IdentityRoot` in the child's.
    ///
    /// The pin's table is `Tests/InWorldz.Phlox.Tests/LinksetNameNumberBreakTests.cs`
    /// 90-130, which asserts all of it, and `SeatedAvatarLinkTests.cs`
    /// 135-136 and 313-327 for the sitter legs.
    fn identity_get_link_name(&self, call: &SceneCall) -> SceneAnswer {
        // The pin's `nullKey` is the zero key's text and not the empty string
        // (9443), so every miss below answers [`zero_key`].
        let miss = SceneAnswer::Value(SceneValue::Text(zero_key()));
        let Some(host) = self.scene_owner_local(&call.owner) else {
            return miss;
        };
        let Some(members) = self.objects.group_local_ids(host) else {
            return miss;
        };
        if self.objects.script_part(host).is_none() {
            return miss;
        }
        let Some(link) = call.args.ints.first() else {
            return SceneAnswer::Failed("llGetLinkName arrived without its link number".into());
        };
        let link = *link;
        let prim_count = members.len() as i32;
        if link > prim_count {
            let sitters = self.identity_link_sitters(host, link);
            let Some(agent) = (sitters.len() == 1).then(|| sitters[0]) else {
                return miss;
            };
            let name = self
                .identity_sitter_name(agent)
                .unwrap_or_else(|| Uuid::nil().to_string());
            return SceneAnswer::Value(SceneValue::Text(name.into_bytes()));
        }
        let root = self.objects.root_local(host);
        let part = if prim_count == 1 {
            (link == 0 || link == LINK_THIS).then_some(host)
        } else if root == Some(host) {
            if link == LINK_THIS || link == LINK_ROOT {
                Some(host)
            } else if link < 0 {
                self.identity_link_num_part(host, 2)
            } else if link == 0 {
                None
            } else {
                self.identity_link_num_part(host, link)
            }
        } else if link == LINK_THIS {
            Some(host)
        } else if link <= 1 {
            root
        } else {
            self.identity_link_num_part(host, link)
        };
        let name = part
            .and_then(|id| self.objects.script_part(id))
            .map_or_else(|| Uuid::nil().to_string(), |part| part.name);
        SceneAnswer::Value(SceneValue::Text(name.into_bytes()))
    }

    /// `llGetObjectLinkKey` (`LSLSystemAPI.cs` 9419-9431): `llGetLinkKey`'s
    /// rule over **any** object, not just this one, and much blunter than it —
    /// no sitters and no constant table. An unparseable key, a zero key, a key
    /// that names no part and a part with no group each answer the zero key;
    /// link number 0 or 1 answers the addressed group's **root** part's UUID;
    /// and any other number answers `group.GetLinkNumPart(linknumber)`'s part
    /// when there is one, which is null for a negative and for a number no part
    /// carries (`SceneObjectGroup.cs` 4192-4216).
    fn identity_get_object_link_key(&self, call: &SceneCall) -> SceneAnswer {
        let gone = SceneAnswer::Value(SceneValue::Key(zero_key()));
        let Some(target) = call.args.texts.first() else {
            return SceneAnswer::Failed("llGetObjectLinkKey arrived without its object key".into());
        };
        let Some(link) = call.args.ints.first() else {
            return SceneAnswer::Failed(
                "llGetObjectLinkKey arrived without its link number".into(),
            );
        };
        // The pin's own zero test at 9422, beside the parse: `UUID.TryParse`
        // parses the zero key, and the body refuses it before the lookup.
        let Some(key) = crate::objects::omv_uuid_parsed(&String::from_utf8_lossy(target)) else {
            return gone;
        };
        if key.is_nil() {
            return gone;
        }
        let Some(local) = self.objects.local_id_of_uuid(key) else {
            return gone;
        };
        let Some(root) = self.objects.root_local(local) else {
            return gone;
        };
        let part = if *link == 0 || *link == LINK_ROOT {
            Some(root)
        } else {
            self.identity_link_num_part(root, *link)
        };
        let uuid = part
            .and_then(|id| self.objects.script_part(id))
            .map_or_else(Uuid::nil, |part| part.uuid);
        SceneAnswer::Value(SceneValue::Key(uuid.to_string().into_bytes()))
    }

    /// `llGetOwnerKey` (`LSLSystemAPI.cs` 4295-4304), whose four outcomes the
    /// body's own comments name: an unparseable key answers the zero key; a key
    /// that is a part in this scene answers that part's `OwnerID` — any part,
    /// root or child, since `SceneGraph.GetSceneObjectPart` resolves through the
    /// scene-wide part map (`SceneGraph.cs` 1316-1335); a key that is a presence
    /// in the region answers **the key itself**, avatars owning themselves; and
    /// a key that is neither answers `id` — the string the call carried, not the
    /// parsed key, verbatim, as 4303's comment says. That last branch is the
    /// only return path in the row that is not a `UUID.ToString()`, so it can
    /// answer text that is not a UUID at all; the key the engine hands this
    /// handler is already its canonical text (`scene_key`, executor.cpp
    /// 2775-2807), so the branch carries that text.
    fn identity_get_owner_key(&self, call: &SceneCall) -> SceneAnswer {
        let Some(target) = call.args.texts.first() else {
            return SceneAnswer::Failed("llGetOwnerKey arrived without its key".into());
        };
        let text = String::from_utf8_lossy(target);
        let Some(key) = crate::objects::omv_uuid_parsed(&text) else {
            return SceneAnswer::Value(SceneValue::Key(zero_key()));
        };
        if let Some(local) = self.objects.local_id_of_uuid(key)
            && let Some(part) = self.objects.script_part(local)
        {
            return SceneAnswer::Value(SceneValue::Key(part.owner_id.to_string().into_bytes()));
        }
        if self.presences.contains_key(&key) {
            return SceneAnswer::Value(SceneValue::Key(key.to_string().into_bytes()));
        }
        SceneAnswer::Value(SceneValue::Key(text.as_bytes().to_vec()))
    }

    // ── The two setters ───────────────────────────────────────────────────

    /// `llSetObjectName` (`LSLSystemAPI.cs` 1798-1804): a gone host returns;
    /// else `m_host.Name = CapPrimName(name)`, `HasGroupChanged = true` when
    /// there is a group, and `m_host.SendPropertiesToAllClients()`. The
    /// comment at 1796-1797 says why the push is there: the name rides the full
    /// `ObjectProperties` reply, so a viewer that is not pushed keeps what it had
    /// at its last select. That reply's name field is written at
    /// `LLClientView.cs` 6471, inside `CreateObjectPropertiesBlock` (6430); the
    /// comment's own figure 6381 is not that field at Pin10, that line writing
    /// `GravityMultiplier`. The pin's test
    /// `Tests/InWorldz.Phlox.Tests/TouchLabelToViewerTests.cs` 56, 58-77
    /// asserts both the stored name and that the prim reached
    /// `client.ObjectPropertiesSent`. No permission gate: any script may rename
    /// its prim.
    ///
    /// `Name`'s setter (`SceneObjectPart.cs` 699-718) schedules no full update,
    /// so the write carries no CRC step — `(0, true)`, the shape the two
    /// context-menu labels carry — and `apply_script_field` marks the group
    /// changed and revises the part's update block as every script write does.
    fn identity_set_object_name(&self, call: &SceneCall) -> SceneAnswer {
        let gone = SceneAnswer::Value(SceneValue::Void);
        let Some(local_id) = self.scene_owner_local(&call.owner) else {
            return gone;
        };
        let Some(text) = call.args.texts.first() else {
            return SceneAnswer::Failed("llSetObjectName arrived without its name".into());
        };
        let name = cap_prim_name(&String::from_utf8_lossy(text));
        let effect = self
            .objects
            .apply_script_field(local_id, &ScriptFieldEdit::Name { name });
        self.offer_script_effect(&effect);
        SceneAnswer::Value(SceneValue::Void)
    }

    /// `llSetObjectDesc` (`LSLSystemAPI.cs` 1807-1813), the name setter's shape
    /// with the description: `CapPrimDesc` at 127 UTF-8 bytes with a split
    /// character dropped whole, then the same group-changed mark and the same
    /// properties push, the description field at `LLClientView.cs` 6474 — the
    /// comment at 1806 carries that older figure 6384 as well. No permission gate.
    ///
    /// The cut is the store's and not this handler's, and the two are one bound
    /// rather than two. `CapPrimDesc` (1832-1840) and
    /// `SceneObjectPart.Description`'s setter (`SceneObjectPart.cs`
    /// 1156-1157, `new osUTF8(value, 127)`) apply the same 127-byte
    /// whole-character cut, and [`ScriptFieldEdit::Description`] already passes
    /// the value through [`crate::object_properties::cut_stored_text`] at
    /// `DESCRIPTION_LIMIT` — `osutf8_len`'s `floor_char_boundary`, the same
    /// drop, and the cut every other script field write takes. Cutting here as
    /// well would leave the stored value inside the bound, and whether the
    /// report then fires is the cut's doing and not its place: a cut here that
    /// does not report would leave a 200-byte write truncating in silence,
    /// while `cut_stored_text` here would report from this call and leave the
    /// count the same. The handler hands over the text as it arrived and the
    /// store's bound is the row's one description bound, and
    /// `crates/ferroan-scene/tests/identity_desc_cap_readout.rs` measures the
    /// count the past-cap writes leave. The
    /// name setter keeps its own cut because the store has no bound to take it:
    /// `Name`'s getter serves the uncapped `osUTF8LargeName` and
    /// [`ScriptFieldEdit::Name`] stores what it is given.
    fn identity_set_object_desc(&self, call: &SceneCall) -> SceneAnswer {
        let gone = SceneAnswer::Value(SceneValue::Void);
        let Some(local_id) = self.scene_owner_local(&call.owner) else {
            return gone;
        };
        let Some(text) = call.args.texts.first() else {
            return SceneAnswer::Failed("llSetObjectDesc arrived without its description".into());
        };
        let desc = String::from_utf8_lossy(text).into_owned();
        let effect = self
            .objects
            .apply_script_field(local_id, &ScriptFieldEdit::Description { desc });
        self.offer_script_effect(&effect);
        SceneAnswer::Value(SceneValue::Void)
    }

    // ── The resolvers the row's bodies share ──────────────────────────────

    /// `GetSittingAvatars` (`SceneObjectGroup.cs` 6751-6755) over the group
    /// whose root is `root`: every presence seated on any part of it, child
    /// agents excepted exactly as [`Scene::sitting_roots`] excepts them for the
    /// parcel tally, and a ground sit — which has no part to name — passing
    /// over as the pin's `ParentID == 0` filter does.
    ///
    /// The pin orders this list by the order the avatars sat
    /// (`SceneObjectGroup.cs` 6743-6750's own remarks, and
    /// `Tests/InWorldz.Phlox.Tests/SeatedAvatarLinkTests.cs` 61-71, which seats
    /// one avatar first and adds the other to the scene first so the two orders
    /// differ). Ferroan's frame keeps no sit order, so this sorts by agent id:
    /// a deterministic stand-in that answers the same as the pin's for one
    /// sitter, which is what the row's recording seats.
    ///
    /// Q541's counts row reads the same list — `osGetSittingAvatarsCount` in
    /// both forms is `m_sittingAvatars.Count`
    /// (`LSLSystemAPI.cs` 14193 and 14196-14200) and `osGetLinkNumber`'s
    /// sitting tail indexes it at `m_parts.Count + 1`
    /// (`SceneObjectGroup.cs` 6918-6931) — so the walk is `pub(super)` and the
    /// two rows cannot answer from two different walks.
    pub(super) fn identity_sitters(&self, root: u32) -> Vec<Uuid> {
        let mut sitters: Vec<Uuid> = Vec::new();
        for (agent, avatar) in &self.presences {
            if avatar.body.child_agent() {
                continue;
            }
            let part = avatar
                .seat
                .as_ref()
                .map(|seat| seat.part)
                .or_else(|| avatar.body.sitting_on().map(|sitting| sitting.part));
            let Some(part) = part else {
                continue;
            };
            if self.objects.root_of_uuid(part) == Some(root) {
                sitters.push(*agent);
            }
        }
        sitters.sort_unstable();
        sitters
    }

    /// `GetLinkSitters` (`LSLSystemAPI.cs` 7090-7112): the avatars a link
    /// number selects. `LINK_SET`, `LINK_ALL_OTHERS` and `LINK_ALL_CHILDREN`
    /// each take in **every** sitter of the group; a number past the group's
    /// prim count takes the sitter at `linknumber - PrimCount - 1`, seated
    /// avatars taking the link numbers after the last prim in sit order and
    /// closing up when one stands; and every other selector is prims only. A
    /// gone host or a gone group selects nothing, as the pin's `m_host?` leg at
    /// 7093-7094 does.
    fn identity_link_sitters(&self, host: u32, link_number: i32) -> Vec<Uuid> {
        let Some(root) = self.objects.root_local(host) else {
            return Vec::new();
        };
        let members = self.objects.group_local_ids(host).unwrap_or_default();
        let all = self.identity_sitters(root);
        match link_number {
            LINK_SET | LINK_ALL_OTHERS | LINK_ALL_CHILDREN => all,
            n => {
                // `i = linknumber - PrimCount - 1`, and the pin adds it only
                // inside `i < sitters.Count`. A negative index is the pin's
                // guard's own refusal, read here as an arithmetic one.
                let index = i64::from(n) - i64::from(members.len() as i32) - 1;
                if index < 0 {
                    return Vec::new();
                }
                all.get(usize::try_from(index).unwrap_or(usize::MAX))
                    .copied()
                    .into_iter()
                    .collect()
            }
        }
    }

    /// `SceneObjectGroup.GetLinkNumPart` (`SceneObjectGroup.cs` 4192-4216),
    /// the bare resolver `llGetLinkName` and `llGetObjectLinkKey` call: a
    /// number below 0 selects nothing, 0 and 1 select the root, and above that
    /// the position check `parts[linknum - 1]` validated by the part's own
    /// `LinkNum` comes first and a linear scan in storage order second. Both
    /// reads are in the order `m_parts.GetArray()` gives — the order
    /// [`StoredScene::group_local_ids`] answers — and unlike
    /// [`StoredScene::link_parts`] this carries no `1 < n <= PrimCount` guard,
    /// because the pin's two callers do not apply one.
    fn identity_link_num_part(&self, host: u32, link_number: i32) -> Option<u32> {
        if link_number < 2 {
            // "unlike SL 0 or 1 will mean root", 4196.
            return if link_number < 0 {
                None
            } else {
                self.objects.root_local(host)
            };
        }
        let stored = self.objects.group_local_ids(host)?;
        let wanted = usize::try_from(link_number).ok()?;
        if wanted <= stored.len() {
            let at = stored[wanted - 1];
            if self.objects.part_link_num(at) == Some(link_number) {
                return Some(at);
            }
        }
        stored
            .into_iter()
            .find(|&id| self.objects.part_link_num(id) == Some(link_number))
    }

    /// `ScenePresence.Name` for one seated avatar: "firstname lastname", the
    /// format `ScenePresence.cs` 1200-1202 builds from the client's own two
    /// names, read here through [`Scene::presence_name`] — the frame's own port
    /// of that format for the collision refusal, which takes a seated NPC's
    /// look or an open viewer's. [`Scene::root_look`] is **not** the read: it
    /// refuses a presence whose body is not yet an actor
    /// (`is_child()` is `child || !actor`, `motion.rs` 586-591), and a frame
    /// stand-in seated through the viewer pipeline carries no physics actor, so
    /// it would answer nothing for exactly the sitter this row records. The
    /// pin's name is never absent, so a presence that is gone is the frame's own
    /// gap and the caller answers what the pin's null part answers.
    fn identity_sitter_name(&self, agent: Uuid) -> Option<String> {
        let avatar = self.presences.get(&agent)?;
        Some(self.presence_name(agent, avatar))
    }
}
