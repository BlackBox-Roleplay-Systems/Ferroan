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
// Also cited, under its own notice (BSD-3-Clause (OpenSimulator)):
//   Source/OpenSim.Region.Framework/Scenes/SceneObjectPart.cs,
//   Source/OpenSim.Region.CoreModules/Avatar/Attachments/AttachmentsModule.cs,
//   Source/OpenSim.Region.Framework/Scenes/SceneObjectGroup.cs.
//
// Ported to Rust for Ferroan from
//   Source/Phlox.ScriptEngine/LSLSystemAPI.cs
//   Source/OpenSim.Region.Framework/Scenes/SceneObjectPart.cs
//   Source/Phlox.ScriptEngine/PhloxEngine.cs
//   Source/Phlox.ScriptEngine/PhloxExecutionScheduler.cs
//   Source/OpenSim.Region.CoreModules/Avatar/Attachments/AttachmentsModule.cs
//   Source/OpenSim.Region.Framework/Scenes/SceneObjectGroup.cs
//   OpenSim-NGC/OpenSim-Tranquillity @ 7dbaf74dd6d4c520d31875b7e37a31fade29323a
// Ferroan changes: Copyright (c) 2026 Ferroan contributors,
// SPDX-License-Identifier: MIT

//! Q478's (P4.G9.4) attach and detach bindings: the two attach forms, the
//! detach's gates, the worn point's read and the three list reads.
//!
//! This file exists while `frame.rs` is being split (Q795): the row's new
//! scene methods land here and `frame.rs` carries only the `mod` line and
//! the seven dispatch arms, per the busy-file rule, the way
//! `scene_permissions.rs` (Q809) and `scene_detach.rs` (Q571d) do. A method
//! the frame's dispatch or a neighbour reaches is `pub(super)`, which is the
//! visibility a private method of `crate::frame` had before the split.
//!
//! The port is of `Source/Phlox.ScriptEngine/LSLSystemAPI.cs` at Pin10
//! `7dbaf74dd6`: `llAttachToAvatar` (3912-3933), `llAttachToAvatarTemp`
//! (3945-3969) and the `GiveToTempWearer` its non-owner leg asks (3977-4010),
//! `llDetachFromAvatar` (4012-4030), `llGetAttached` (4032-4037),
//! `llGetAttachedList` (5090-5106), the integer form of
//! `llGetAttachedListFiltered` (5107-5124) and the list form (10342-10362).
//! The attach itself rides Q571c's `AttachmentsModule.AttachObject` door
//! (594-601) — the row adds no second way to attach — and the three list
//! reads walk the presence-side lists Q571a's registry fills through
//! `Scene::attachments_of` (`frame.rs` 33502). The `attach` event the door's
//! tail fires (743) is the row's second half: `Scene::offer_attach` posts it
//! to every LSLText item of the prim over the channel Q450c's `object_rez`
//! rides.
//!
//! Two of the pin's calls have no counterpart here, and
//! [docs/found/Q478.md](../../../../docs/found/Q478.md) records each with
//! the rest: the `RequestParcelCheck` the pin's `PhloxEngine.OnAttach`
//! (1321-1322) raises behind the event, which takes Q475's Phase-5 stance;
//! and `GetScriptExperienceId` (3932, 3968), whose experience rides
//! `AttachedExperienceID`, a field the group side does not carry (Q571c).
//! Two more left this list. The temp attach's `GiveToTempWearer` transfer
//! half (3981-4008) is landed as `give_to_temp_wearer` (`stored_scene.rs`),
//! which the handler runs for a wearer who is not the owner after it reads
//! the pin's transfer gate (3979) off the effective owner perms. And the
//! detach's `DetachSingleAttachmentToInv` (4029): Q571h landed it as
//! `detach_single_attachment_to_inv` (`scene_attachment_save.rs`), this
//! row's merge of origin/main brought the method in, and the detach runs
//! every gate and then calls it with the wearer and the group's root.
//! The pin's `RequestModuleInterface<IAttachmentsModule>` null gates
//! (3926-3927, 3957-3958 and 4025-4026) have none either: the module is
//! always installed here, and a disabled one answers false through the
//! door, which the pin's call site ignores (3932) exactly as this row's does.

use super::*;

use super::scene_permissions::PERM_ATTACH;

impl Scene {
    // ── The Q478 attach bindings ───────────────────────────────────────────
    //
    // Each body cites the pin's lines under its own name. The four gates the
    // bodies share — the null host, the null item, the permission and the
    // owner — read through `attach_grant`, `describe` and the presence list,
    // but in each body's own order, because the bodies order them differently:
    // the detach tests `IsAttachment` before the item (4014-4017) and the
    // plain attach tests it after (3924-3925).

    /// `Changed.OWNER` (`SceneObjectPart.cs` 48-65's enum, the member at 57):
    /// the flag `GiveToTempWearer` fires per part through
    /// `TriggerScriptChangedEvent` (3999) when a temp wearer takes the group,
    /// and the only post of it this row makes.
    const CHANGED_OWNER: i32 = 128;

    /// The pin's `GetInventorySelf()` grant (527-555) for one of this row's
    /// calls: the part the call's owner names and the grant its script item
    /// carries, `None` for the pin's null host and its null item — the rezzed
    /// drive's call names none, a part the scene no longer resolves or hides,
    /// a row the part does not hold. The shape is the camera getters'
    /// `camera_grant` and not Q476's `scene_script_grant`: a row that exists
    /// but was never granted answers `Some((zero, mask))` here, because the
    /// pin's permission gate (3917-3921, 3950-3954 and 4018-4022) runs before its
    /// `PermsGranter` check and a never-granted item must still hear the
    /// shout.
    /// `pub(super)` for Q512's two `osDrop*` forms, which read the same
    /// `OsslItem.PermsMask` through it (`LSLSystemAPI.cs` 13372 and 13383) and
    /// answer no permission for the `None` the pin's `?? 0` covers.
    pub(super) fn attach_grant(&self, call: &SceneCall) -> Option<(Uuid, i32)> {
        let local_id = self.scene_owner_local(&call.owner)?;
        let item_id = call.item?;
        self.objects.part_item_grant(local_id, item_id)
    }

    /// The worn groups' UUIDs as list texts, in the presence list's insertion
    /// order and past `keep` — the pin's `ret.Append(grp.UUID.ToString())`
    /// walk (5099-5103, 5117-5121 and 10357-10360). The engine sniffs those
    /// texts to the pin's `TYPE_KEY` the way it sniffs Q476's animation list
    /// (`scene_animation.rs` 171-178), so the recordings' list lines match.
    fn attached_list(
        &self,
        agent: Uuid,
        keep: impl Fn(&PresenceAttachment) -> bool,
    ) -> SceneAnswer {
        let values = self
            .attachments_of(agent)
            .iter()
            .filter(|entry| keep(entry))
            .map(|entry| ListValue::Text(entry.uuid.hyphenated().to_string().into_bytes()))
            .collect();
        SceneAnswer::Value(SceneValue::List(values))
    }

    /// The pin's `TriggerOnAttach` (743) counterpart, called from
    /// `attach_object_internal`'s tail once the seat landed on the
    /// `resumeScripts` false arm, the pin's own `else`: the event walks
    /// to every LSLText item of the prim over the posted-event channel, the
    /// walk Q450c's `object_rez` runs in `offer_object_rez` (`frame.rs`
    /// 21973-22012) and the pin's `DrainPrimLane` walk (2036-2044) runs behind
    /// `PhloxEngine.OnAttach`'s `PostObjectEvent` (1317-1319). The pin's
    /// trigger hands `EventManager.TriggerOnAttach` (1170-1189) the group's
    /// local id, its `FromItemID` and the wearer's UUID; the engine's handler
    /// carries the wearer alone (`avatarID.ToString()`, 1318 — the item id is
    /// a parameter the body drops), so the post carries the wearer's key and
    /// nothing else. The answer is the number of posts the walk made, and `0`
    /// when the region has no script thread open, for the reason
    /// `offer_object_rez` states: the pin posts nothing when its engine cannot
    /// take the event (`PhloxEngine.cs` 1779) and the drain lane ignores the
    /// answer (2043). A script whose state has no `attach()` handler counts
    /// like Q450c's does: it drops the event at delivery, as the pin's
    /// `FindEventHandler` null does (`PhloxExecutionScheduler.cs` 1811-1813).
    pub(super) fn offer_attach(&self, local_id: u32, wearer: Uuid) -> usize {
        let Some(part) = self.objects.script_part(local_id) else {
            // The part is gone or hidden between the seat and this read; the
            // pin's post would have found no part either.
            return 0;
        };
        let items: Vec<Uuid> = part
            .items
            .iter()
            .filter(|item| item.asset_type == ASSET_TYPE_LSL_TEXT)
            .map(|item| item.item_id)
            .collect();
        let mut offered = 0;
        match self.script_clock.thread.as_ref() {
            Some(thread) => {
                let key = *wearer.as_bytes();
                for item in &items {
                    match thread.post_attach(*item, key) {
                        Ok(()) => offered += 1,
                        Err(error) => {
                            log::warn!(
                                "ferroan-scene: the attach event did not reach {item}: {error}"
                            );
                        }
                    }
                }
            }
            None => {
                if !items.is_empty() {
                    log::warn!(
                        "ferroan-scene: the region's script thread is not open, so the attach \
                         event reached none of the {} scripts of {}",
                        items.len(),
                        part.uuid
                    );
                }
            }
        }
        offered
    }

    /// `llAttachToAvatar` (`LSLSystemAPI.cs` 3912-3933 at Pin10): the grant
    /// gates the call, then the pin's three silent gates in their order, then
    /// Q571c's `AttachObject` door with the call site's own three constants —
    /// `silent` false, `addToInventory` true and `append` true (3932, the SL
    /// "attach points can be occupied by multiple attachments" rule the
    /// pin's comment carries). The door's answer is ignored, as at 3932: a
    /// refused point reports through the limit's own readout and the script
    /// hears nothing either way. The point narrows into the door's `u8` from
    /// the call's `i32` where the pin casts to `uint`, and costs nothing: 632's
    /// mask keeps the low seven bits inside `resolve_point` ahead of 671-675's
    /// bound, so 129 wears at Chest in both. The pin resolves the
    /// group once (`m_host.ParentGroup`) and reads its owner at 3923 and its
    /// `IsAttachment` at 3925; `describe` carries both and the root in one
    /// read, and its `attachment` field is the registry test
    /// `objects.is_attachment` makes.
    pub(super) fn scene_attach_to_avatar(&mut self, call: &SceneCall) -> SceneAnswer {
        let silent = || SceneAnswer::Value(SceneValue::Void);
        // 3914: the null host.
        let Some(local_id) = self.scene_owner_local(&call.owner) else {
            return silent();
        };
        // 3915-3916: `GetInventorySelf` answers null.
        let Some((granter, mask)) = self.attach_grant(call) else {
            return silent();
        };
        // 3917-3921: the permission gate. The pin's `ShoutError` does not pause
        // (658-663, the plain form's own comment at 264-267), so the sleep is
        // zero where the `ScriptShoutError` shapes carry the throttle's 15 ms.
        if mask & PERM_ATTACH == 0 {
            return SceneAnswer::ValueDelayed {
                value: SceneValue::Void,
                sleep_ms: 0,
                shout: Some(script_error_shout(
                    "llAttachToAvatar: PERMISSION_ATTACH not granted.",
                )),
            };
        }
        // 3922-3923: "only the object's owner can be attached to" — a granter
        // that is not the part's owner answers the pin's silent return, and
        // with it the nil granter a never-granted row's mask let through above.
        let Some(facts) = self.objects.describe(local_id) else {
            return silent();
        };
        if granter != facts.owner_id {
            return silent();
        }
        // 3924-3925: the object already worn fails silently.
        if facts.attachment {
            return silent();
        }
        // 3928-3929: the granter's presence, and a child agent answers the
        // pin's silent return.
        let Some(avatar) = self.presences.get(&granter) else {
            return silent();
        };
        if avatar.body.is_child() {
            return silent();
        }
        let Some(&point) = call.args.ints.first() else {
            return SceneAnswer::Failed("llAttachToAvatar arrived without its attach point".into());
        };
        // 3932: the door. The answer is the pin's ignored one.
        self.attach_object(granter, facts.root_local_id, point as u8, false, true, true);
        silent()
    }

    /// `llAttachToAvatarTemp` (`LSLSystemAPI.cs` 3945-3969 at Pin10): the
    /// same gates over the same grant, then the two legs the plain form does
    /// not carry. The group's `IsDeleted` (3956) is the part the scene no
    /// longer resolves, which `describe`'s `None` above answers; and the
    /// non-owner leg (3962-3966) asks `GiveToTempWearer` (3977-4010), whose
    /// one false cause is the missing transfer right (3979), read here off
    /// the effective owner perms the way the buy path reads it
    /// (`frame.rs` 19648-19652). A wearer without the right hears the pin's
    /// `ScriptShoutError`, which carries the throttle's 15 ms (269-273), and
    /// nothing changes; a wearer with it takes the group —
    /// `give_to_temp_wearer` (`stored_scene.rs`) moves the owner, zeroes the
    /// grants and resets the sale, the `Changed.OWNER` event posts per part
    /// (3999) and the root's properties and full update are offered
    /// (4007-4008) — and the leg falls through to the door. The door then
    /// runs with `addToInventory` false (3968): the pin's comment at 3967
    /// carries why — the module deletes an attachment with no `FromItemID`
    /// on detach. The point narrows as in the plain form above.
    pub(super) fn scene_attach_to_avatar_temp(&mut self, call: &SceneCall) -> SceneAnswer {
        let silent = || SceneAnswer::Value(SceneValue::Void);
        // 3947: the null host, and with it the null parent group.
        let Some(local_id) = self.scene_owner_local(&call.owner) else {
            return silent();
        };
        // 3948-3949: `GetInventorySelf` answers null.
        let Some((granter, mask)) = self.attach_grant(call) else {
            return silent();
        };
        // 3950-3954: the permission gate, the plain `ShoutError` that does not pause.
        if mask & PERM_ATTACH == 0 {
            return SceneAnswer::ValueDelayed {
                value: SceneValue::Void,
                sleep_ms: 0,
                shout: Some(script_error_shout(
                    "llAttachToAvatarTemp: PERMISSION_ATTACH not granted.",
                )),
            };
        }
        // 3956: `IsDeleted || IsAttachment` — the gone part answers the
        // `describe` miss and the worn group the registry test.
        let Some(facts) = self.objects.describe(local_id) else {
            return silent();
        };
        if facts.attachment {
            return silent();
        }
        // 3959-3960: the granter's presence, and a child agent.
        let Some(avatar) = self.presences.get(&granter) else {
            return silent();
        };
        if avatar.body.is_child() {
            return silent();
        }
        // 3962-3966: the owner leg. The pin short-circuits on `sp.UUID ==
        // grp.OwnerID` and asks `GiveToTempWearer` only for a wearer who is
        // not the owner, and that method's one false is the missing
        // transfer right (3979), which the gate below reads first.
        if granter != facts.owner_id {
            // 3979: the transfer right on the effective owner perms, the
            // buy path's own reading (`frame.rs` 19648-19652).
            let Some((root_part, children)) = self.objects.buy_parts(facts.root_local_id) else {
                return silent();
            };
            let masks = LinksetPermissions::from_parts(&root_part, &children);
            if masks.effective_owner & ferroan_types::PERM_TRANSFER == 0 {
                return SceneAnswer::ValueDelayed {
                    value: SceneValue::Void,
                    sleep_ms: if self.chat_throttle { 15 } else { 0 },
                    shout: Some(script_error_shout(
                        "llAttachToAvatarTemp: No permission to transfer",
                    )),
                };
            }
            // 3981-4008: the store half — the owner, the fold, the grants
            // and the sale reset — with the packet-less group id and the
            // region's propagate and bypass, as the buy's commit carries
            // them (`frame.rs` 19663-19669).
            let propagated = self.objects.propagate_permissions();
            let bypass = self.objects.bypass_permissions();
            if !self.objects.give_to_temp_wearer(
                facts.root_local_id,
                granter,
                Uuid::nil(),
                propagated,
                bypass,
            ) {
                // The pin's false is the transfer right the gate above
                // read; the false that remains is Ferroan's own structural
                // one, a hidden or gone root, which the pin's caller cannot
                // reach. Nothing committed, so nothing is offered.
                return silent();
            }
            // 3999's `Changed.OWNER` per part, then the root's properties
            // and full update (4007-4008) — the frame's counterparts of
            // the event and the schedules, as the buy path's are.
            for part in std::iter::once(&root_part).chain(children.iter()) {
                self.post_part_changed(part.local_id, Self::CHANGED_OWNER);
            }
            self.offer_properties(granter, facts.root_local_id);
            self.offer_edit(&[Offer::Full(facts.root_local_id)]);
        }
        let Some(&point) = call.args.ints.first() else {
            return SceneAnswer::Failed(
                "llAttachToAvatarTemp arrived without its attach point".into(),
            );
        };
        // 3968: the door, with the inventory add off. The answer is ignored.
        self.attach_object(
            granter,
            facts.root_local_id,
            point as u8,
            false,
            false,
            true,
        );
        silent()
    }

    /// `llDetachFromAvatar` (`LSLSystemAPI.cs` 4012-4030 at Pin10): the
    /// gates in the body's own order — `IsAttachment` first (4014-4015), then
    /// the item, the permission and the owner — and then the pin's tail, the
    /// inventory form `DetachSingleAttachmentToInv` (4029), which the pin
    /// calls with the wearer's presence and the group. Q571h landed the
    /// method as `detach_single_attachment_to_inv`
    /// (`scene_attachment_save.rs`), and this row's merge of origin/main
    /// brought it in; this handler calls it with the wearer and the group's
    /// root and keeps the pin's void answer. The wearer test at 4027-4028
    /// carries no child-agent gate, unlike the three list reads (5095, 5113
    /// and 10347), and the group's `AttachedAvatar` field has no Ferroan home
    /// (Q571a), so `wearer_of` scans the presence lists — the stand-in the
    /// pin's `OnScriptStopped` read (`AttachmentsModule.cs` 305-306) gets —
    /// and its answer is the wearer the inventory form detaches.
    pub(super) fn scene_detach_from_avatar(&mut self, call: &SceneCall) -> SceneAnswer {
        let silent = || SceneAnswer::Value(SceneValue::Void);
        // 4014: the null host.
        let Some(local_id) = self.scene_owner_local(&call.owner) else {
            return silent();
        };
        // 4014-4015: a group that is not worn answers silently, before the
        // item is read.
        if !self.objects.is_attachment(local_id) {
            return silent();
        }
        // 4016-4017: `GetInventorySelf` answers null.
        let Some((granter, mask)) = self.attach_grant(call) else {
            return silent();
        };
        // 4018-4022: the permission gate, the plain `ShoutError` that does not pause.
        if mask & PERM_ATTACH == 0 {
            return SceneAnswer::ValueDelayed {
                value: SceneValue::Void,
                sleep_ms: 0,
                shout: Some(script_error_shout(
                    "llDetachFromAvatar: PERMISSION_ATTACH not granted.",
                )),
            };
        }
        // 4023-4024: the permission must be the owner's, silently otherwise.
        let Some(facts) = self.objects.describe(local_id) else {
            return silent();
        };
        if granter != facts.owner_id {
            return silent();
        }
        // 4027-4028: the wearer, read off the presence lists as the doc
        // gives, and a null one answers the pin's silent return.
        let Some(wearer) = self.wearer_of(facts.root_local_id) else {
            return silent();
        };
        // 4029: `DetachSingleAttachmentToInv`, Q571h's method with the
        // wearer and the group's root. The answer stays the pin's void.
        self.detach_single_attachment_to_inv(wearer, facts.root_local_id, Instant::now());
        silent()
    }

    /// `llGetAttached` (`LSLSystemAPI.cs` 4032-4037 at Pin10): the worn
    /// group's point, as an integer. A gone host answers 0 (4034), a group
    /// that is not worn answers 0 (4035), and the read is the group's
    /// `AttachmentPoint` (4036) — `objects.attachment_point` over the same
    /// registry-then-shape-state chain the pin's getter reads
    /// (`SceneObjectGroup.cs` 445-451), resolved to the part's root inside.
    pub(super) fn scene_get_attached(&self, call: &SceneCall) -> SceneAnswer {
        let zero = SceneAnswer::Value(SceneValue::Int(0));
        let Some(local_id) = self.scene_owner_local(&call.owner) else {
            return zero;
        };
        if !self.objects.is_attachment(local_id) {
            return zero;
        }
        SceneAnswer::Value(SceneValue::Int(
            self.objects.attachment_point(local_id) as i32
        ))
    }

    /// `llGetAttachedList` (`LSLSystemAPI.cs` 5090-5106 at Pin10): the
    /// avatar's public attachments' keys, in the order they were attached. A
    /// key that does not parse (5093, the `UUID.TryParse` gate), an avatar
    /// the region does not hold and a child agent (5095) all answer the
    /// one-entry `"NOT FOUND"` list; the walk skips every private HUD point
    /// entirely (5101-5103, the Halcyon and SL-wiki rule the pin's comment at
    /// 5092 carries), so a HUD worn at one of the eight private points (31-38,
    /// the range `SceneObjectGroup.cs` 467-473 tests) is absent from this read
    /// and from the options form below, which tests the private point before
    /// the point set (10359), while the integer form lists it. No host, no
    /// item and no permission is read.
    pub(super) fn scene_get_attached_list(&self, call: &SceneCall) -> SceneAnswer {
        let not_found = || {
            SceneAnswer::Value(SceneValue::List(vec![ListValue::Text(
                b"NOT FOUND".to_vec(),
            )]))
        };
        let Some(id) = call
            .args
            .texts
            .first()
            .and_then(|text| try_parse_uuid(&String::from_utf8_lossy(text)))
        else {
            return not_found();
        };
        let Some(avatar) = self.presences.get(&id) else {
            return not_found();
        };
        if avatar.body.is_child() {
            return not_found();
        }
        self.attached_list(id, |entry| {
            !crate::attachments::is_private_attachment_point(entry.point)
        })
    }

    /// The integer form of `llGetAttachedListFiltered`
    /// (`LSLSystemAPI.cs` 5107-5124 at Pin10): the same gates and the same
    /// `"NOT FOUND"` answer, then the walk's own filter — `attachmentPoint ==
    /// 0` answers every group (5120, under the comment at 5110: 0 returns all), else
    /// only the groups at the point. The private-point filter is absent here
    /// (5117-5121), so this form lists a HUD the plain read skips, which is
    /// the one difference between the two beyond the point test. No host, no
    /// item and no permission is read.
    pub(super) fn scene_get_attached_list_filtered(&self, call: &SceneCall) -> SceneAnswer {
        let not_found = || {
            SceneAnswer::Value(SceneValue::List(vec![ListValue::Text(
                b"NOT FOUND".to_vec(),
            )]))
        };
        let Some(id) = call
            .args
            .texts
            .first()
            .and_then(|text| try_parse_uuid(&String::from_utf8_lossy(text)))
        else {
            return not_found();
        };
        let Some(avatar) = self.presences.get(&id) else {
            return not_found();
        };
        if avatar.body.is_child() {
            return not_found();
        }
        let Some(&point) = call.args.ints.first() else {
            return SceneAnswer::Failed(
                "llGetAttachedListFiltered arrived without its attachment point".into(),
            );
        };
        self.attached_list(id, move |entry| point == 0 || entry.point as i32 == point)
    }

    /// The list form of `llGetAttachedListFiltered`
    /// (`LSLSystemAPI.cs` 10342-10362 at Pin10): the avatar's public
    /// attachments' keys limited by `[FILTER_INCLUDE, point]` pairs, repeated,
    /// in the order they were attached. A key that does not parse answers the
    /// `"NOT FOUND"` list (10344) and an avatar the region does not hold
    /// answers it too (10345-10346) — but a child agent answers
    /// `"NOT ON REGION"` (10347), a different text from the other two reads'
    /// (5095, 5113), as the engine's attachment-list rule the doc comment at
    /// 10335-10341 carries. The options walk (10351-10353) reads every
    /// even-index entry that is the integer 1 with an integer after it and
    /// collects the point; a list with no such pair leaves the set empty, and
    /// an empty set filters nothing (10359's second clause). The walk keeps
    /// the plain read's private-point filter — the same line's first — so a
    /// HUD comes only with `FILTER_FLAG_HUDS` and a shared experience, which
    /// the pin's engine attachment list never holds, so none is added
    /// (10338-10340). No host, no item and no permission is read.
    pub(super) fn scene_get_attached_list_filtered_list(&self, call: &SceneCall) -> SceneAnswer {
        let not_found = || {
            SceneAnswer::Value(SceneValue::List(vec![ListValue::Text(
                b"NOT FOUND".to_vec(),
            )]))
        };
        let Some(id) = call
            .args
            .texts
            .first()
            .and_then(|text| try_parse_uuid(&String::from_utf8_lossy(text)))
        else {
            return not_found();
        };
        let Some(avatar) = self.presences.get(&id) else {
            return not_found();
        };
        if avatar.body.is_child() {
            return SceneAnswer::Value(SceneValue::List(vec![ListValue::Text(
                b"NOT ON REGION".to_vec(),
            )]));
        }
        // 10351-10353: the pairs. `i + 1 < options.Length` is the strided
        // walk's bound, so a lone trailing entry reads nothing, and an entry
        // that is not the integer 1 — a float, a text, a key — skips its
        // pair the C# pattern's `is int` does. A null options list answers
        // the empty set, as `options != null` does at 10351.
        let points: HashSet<i32> = call
            .args
            .lists
            .first()
            .map(|options| {
                (0..options.len().saturating_sub(1))
                    .step_by(2)
                    .filter_map(|i| match (&options[i], &options[i + 1]) {
                        (ListValue::Int(1), ListValue::Int(point)) => Some(*point),
                        _ => None,
                    })
                    .collect()
            })
            .unwrap_or_default();
        self.attached_list(id, move |entry| {
            !crate::attachments::is_private_attachment_point(entry.point)
                && (points.is_empty() || points.contains(&(entry.point as i32)))
        })
    }
}
