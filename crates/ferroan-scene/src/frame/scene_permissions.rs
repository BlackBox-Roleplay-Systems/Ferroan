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
//   Source/OpenSim.Region.ClientStack.LindenUDP/LLClientView.cs,
//   Source/OpenSim.Framework/Util.cs.
// Also cited, under its own notice (MPL-2.0):
//   Source/Phlox.ScriptEngine/SlConst.cs.
//
// Ported to Rust for Ferroan from
//   Source/Phlox.ScriptEngine/LSLSystemAPI.cs
//   Source/OpenSim.Region.ClientStack.LindenUDP/LLClientView.cs
//   Source/Phlox.ScriptEngine/SlConst.cs
//   Source/Phlox.ScriptEngine/PhloxEngine.cs
//   Source/OpenSim.Framework/Util.cs
//   OpenSim-NGC/OpenSim-Tranquillity @ 7dbaf74dd6d4c520d31875b7e37a31fade29323a
// Ferroan changes: Copyright (c) 2026 Ferroan contributors,
// SPDX-License-Identifier: MIT

//! Q809's (P4.12a) region half of script permissions: the grant an
//! `llRequestPermissions` opens, the question it puts to the granter's viewer,
//! the answer the viewer gives and the grant the answer writes.
//!
//! This module is Q809's own, not a Q795 move: the row adds no banner group to
//! `frame.rs`, so its handlers live here from the start and `frame.rs` carries
//! the one `mod` line, the two `scene_ids` names the dispatch matches on, those
//! two arms, the one-post [`TerrainFrame::script_answer`] door beside the other
//! inbound doors, the `Scene::perms_questions` field, its initialiser at the
//! three construction sites and the `ScriptQuestion` arm of the `packet_kinds`
//! test helper. The shape is the split child modules' — an `impl Scene` block,
//! every method `pub(super)`, the measurement and the map in
//! [docs/found/Q795.md](../../../../docs/found/Q795.md).
//!
//! The pin's bodies are, all at Pin10 `7dbaf74dd6`: `LSLSystemAPI.cs`
//! 3324-3404 (`llRequestPermissions`), 3301-3322 (`handleScriptAnswer`),
//! 3201-3222 (`PermsChange`), 3238-3264 (`GetImplicitPermissions`),
//! 3266-3285 (`RequestImplicitPermissions`), 3472-3502 (`EndPermissions`),
//! 3509-3522 (`ControlsHolder`), 3413-3419 (`llGetPermissions`), with the
//! region's own `LLClientView.SendScriptQuestion` (`LLClientView.cs`
//! 12481-12499) and `HandleScriptAnswerYes` (10121-10125). The grant is written
//! in the one place `PermsChange` writes it —
//! [`StoredScene::set_item_grant`](crate::StoredScene::set_item_grant) — so
//! [`Scene::scene_get_permissions`], Q475's `scene_get_permissions_key` and
//! every permission-gated call read the same two words off the same stored item
//! row.
//!
//! Six parts of the pin's flow have no counterpart here, each recorded in
//! [docs/found/Q809.md](../../../../docs/found/Q809.md): the
//! `ClearGrantClaim`/`ForgetExperienceGrant` pair (3333-3334) and the
//! experience terms of `PermsChange` (3201-3222), which is the experience
//! permissions row's (22040, out of Q809's scope); `IsScriptMuted`
//! (3375-3379, 3587), Ferroan holding no script-mute list so the test
//! answers the pin's own `mutes == null` branch; `IsTempAttachment`
//! (3339-3343, 3579), whose second conjunct reads
//! `ParentGroup.FromItemID` and Ferroan's runtime attachment registry carries no
//! from-item id; `GetImplicitPermissions`' bot leg (3253-3262), whose owner
//! lives on the NPC module's own record behind `Scene::npc_attachments` and
//! that trait carrying no owner reader; `RequestParcelCheck` (3493-3494), which
//! Q475 recorded as a no-op until Phase 5 supplies parcel script rules; and
//! `CancelPermissionRequests` (3186-3194), whose three triggers this row
//! carries one of. The reset is this row's own and is carried: the pin's
//! `OnScriptReset` (691-697) ends the question and every permission, and the
//! drive reaches `Scene::scene_perms_end` for it through the bridge's
//! `end_permissions` and `Request::PermsEnd`, answered on the frame thread
//! the way the listen release of the same reset is — the grant and the
//! controls being frame state under D39 that `apply_reset`'s own thread
//! cannot write, and `set_item_grant`'s runtime mutex (6753-6756) forbidding
//! a second lock there. An unload and `OwnerChanged` at 3559 reach none of
//! it: Ferroan holds no path that unloads a held session, and the owner
//! change is another row's seam (docs/found/Q809.md). What the pin does
//! on a granter's disconnect this module does carry: `handleConnectionClosed`
//! (3296-3299) clears the wait, and Ferroan's `Request::Remove` handler now
//! retains the leaving agent's own questions as their presence goes — the item
//! grant left standing exactly as the pin's handler leaves it — so the end is
//! read at the departure, and the request-time sweep stays the backstop for a
//! presence removed through one of the other four sites, dropping an entry
//! whose granter has left the region or whose item has gone under
//! [`ferroan_diag::REGION_PERMS_OPEN_QUESTIONS`]'s drop action, and the cap
//! is then a backstop and not a wedge. The `WhileOurs` and `WhileHeld` thread guards (3434, 3488
//! and the two inside `PermsChange`) have no counterpart for the reason Q475's
//! `scene_take_controls` states: the frame thread owns the scene state alone and
//! runs the call to its answer on that thread (D39), so there is no window for a
//! guard to close.
//!
//! The pin's `m_host.UUID` and `m_itemID` are two ids and Ferroan's
//! `SceneCall` names one script by two things — the part `owner` resolves and
//! the item `item` carries — so the question stores both: the packet's `TaskID`
//! carries the asking part's UUID and its `ItemID` the item, and
//! [`Scene::script_answer`] compares the answer against both, which is the
//! pin's two tests (3303 and 3305) rather than one.

use super::*;

use ferroan_diag::{REGION_PERMS_OPEN_QUESTIONS, REGION_PERMS_QUESTION_TEXT, drop_bound};

/// `SlConst.PERMISSION_ATTACH` (`SlConst.cs` 211 at Pin10): one of the bits
/// [`IMPLICIT_ATTACHMENT`] grants an attachment's wearer. `pub(super)` for
/// Q478's attach and detach gates, which test the calling item's mask against
/// it (3917, 3950 and 4018 at Pin10) from the sibling module
/// `scene_script_attach`.
pub(super) const PERM_ATTACH: i32 = 32;
/// `SlConst.PERMISSION_TRACK_CAMERA` (`SlConst.cs` 220 at Pin10): the camera
/// bit both implicit grants carry.
const PERM_TRACK_CAMERA: i32 = 1024;
/// `SlConst.PERMISSION_CONTROL_CAMERA` (`SlConst.cs` 213 at Pin10): the camera
/// bit both implicit grants carry.
const PERM_CONTROL_CAMERA: i32 = 2048;
/// `ALL_PERMISSIONS` (`LSLSystemAPI.cs` 3454 at Pin10): the sentinel
/// `EndPermissions` reads as every bit, and the one value of `revoke`
/// [`Scene::end_permissions`] takes besides [`PERM_TAKE_CONTROLS`].
/// `pub(super)` for Q721's revocation walk, which ends a grant the way the
/// pin's `ExperienceGrantEndedByCore` does (`LSLSystemAPI.cs` 1224-1229) and
/// so names the same sentinel from the sibling module
/// `scene_experience_revoke`.
pub(super) const ALL_PERMISSIONS: i32 = -1;
/// `GetImplicitPermissions`' attachment-wearer mask (3244-3247 at Pin10):
/// `TAKE_CONTROLS | TRIGGER_ANIMATION | ATTACH | TRACK_CAMERA |
/// CONTROL_CAMERA | OVERRIDE_ANIMATIONS`.
const IMPLICIT_ATTACHMENT: i32 = PERM_TAKE_CONTROLS
    | PERM_TRIGGER_ANIMATION
    | PERM_ATTACH
    | PERM_TRACK_CAMERA
    | PERM_CONTROL_CAMERA
    | PERM_OVERRIDE_ANIMATIONS;
/// `GetImplicitPermissions`' sitter mask (3248-3250 at Pin10):
/// `TAKE_CONTROLS | TRIGGER_ANIMATION | TRACK_CAMERA | CONTROL_CAMERA`.
const IMPLICIT_SITTER: i32 =
    PERM_TAKE_CONTROLS | PERM_TRIGGER_ANIMATION | PERM_TRACK_CAMERA | PERM_CONTROL_CAMERA;
/// The pin's `ScriptSleep(200)` (3366 at Pin10): the pause the absent-granter
/// branch leaves on the script before it posts the zero mask.
const ABSENT_GRANTER_SLEEP_MS: u32 = 200;
/// The open questions one region may hold, [`ferroan_diag::REGION_PERMS_OPEN_QUESTIONS`].
/// 64 because a question is open only for a script the script thread holds and
/// the thread holds 64 (`script.region-held`), which is the count a region can
/// legitimately reach; the pin caps nothing, its two words dying with the script
/// instance (docs/limits/region.perms-open-questions.md). Private, and the
/// cap's own case in `tests/permissions_state.rs` counts the limit file's 64
/// rather than this constant, so a change here turns that case red instead of
/// moving with it.
const QUESTIONS_CAP: usize = 64;

/// One permission question an `llRequestPermissions` left open: the Ferroan
/// home of the pin's `m_waitingForScriptAnswer` and `m_requestedPerms`
/// (`LSLSystemAPI.cs` 3166-3168 at Pin10), which the pin keeps per script
/// instance and Ferroan keeps per item in [`Scene::perms_questions`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct PermsQuestion {
    /// The asking part's UUID, the value the question's `TaskID` carries and
    /// the pin's `taskID != m_host.UUID` test (3303) compares the answer
    /// against.
    pub(super) task: Uuid,
    /// The part the asking script belongs to, the local id the stored item's
    /// grant is keyed by. The pin holds `m_host` itself; Ferroan holds the
    /// address, and a part that has gone answers nothing from
    /// [`StoredScene::set_item_grant`](crate::StoredScene::set_item_grant),
    /// which is the pin's `GetInventorySelf() == null` return (3311-3312).
    pub(super) local_id: u32,
    /// The granter the question went to — the pin's
    /// `m_waitingForScriptAnswer`, an `IClientAPI` and here the agent whose
    /// viewer holds it. An answer from any other agent is not this question's
    /// (3309).
    pub(super) granter: Uuid,
    /// The mask the request asked for, the pin's `m_requestedPerms` (3168 and
    /// 3399): an answer is stored AND-ed against it, so a viewer can grant only
    /// what was asked (3314).
    pub(super) mask: i32,
}

impl Scene {
    /// `llRequestPermissions` (Q809): `LSLSystemAPI.cs` 3324-3404 at Pin10
    /// `7dbaf74dd6`, in the pin's order. The call answers the pin's own
    /// `void`: every branch ends in silence, the absent granter's 200 ms pause
    /// rides [`SceneAnswer::ValueDelayed`]'s sleep, and the
    /// `run_time_permissions` post rides the script thread's never-wait channel
    /// inside the call, as [`Scene::post_part_changed`] does for the changed
    /// fan-out.
    ///
    /// The agent key arrives as text: the shim's `scene_key` answers a key
    /// object as the compact bytes the engine's key-to-string cast writes and a
    /// string or an LSL-mode key as it is, and the pin's first test is
    /// `UUID.TryParse(agent, out agentID)` (3326), which
    /// [`try_parse_uuid`](crate::descendents::try_parse_uuid) is Ferroan's port
    /// of. An unparseable agent is that test's silent return.
    ///
    /// The child-agent check the dispatch names for this call is not the pin's:
    /// `llRequestPermissions` carries none (3324-3404 has no such test, and the
    /// child return at 3430-3431 is `llTakeControls`'), so a child granter is
    /// present here and is asked (docs/found/Q809.md).
    pub(super) fn scene_request_permissions(&mut self, call: &SceneCall) -> SceneAnswer {
        let gone = || SceneAnswer::Value(SceneValue::Void);
        // 3326: the parse, bare — no shout and no state.
        let Some(agent_arg) = call.args.texts.first() else {
            return SceneAnswer::Failed("llRequestPermissions arrived without its agent".into());
        };
        let Ok(agent_text) = std::str::from_utf8(agent_arg) else {
            return gone();
        };
        let Some(agent) = crate::descendents::try_parse_uuid(agent_text) else {
            return gone();
        };
        let Some(&perm) = call.args.ints.first() else {
            return SceneAnswer::Failed("llRequestPermissions arrived without its mask".into());
        };
        // 3327 `IsOurs()` — the frame's answer to "the region let go of this
        // instance" is that the owner resolves to no part — and 3328-3329
        // `InventorySelf() == UUID.Zero`, which is a call naming no item and an
        // item the stored part no longer holds. All three are the pin's silent
        // return.
        let Some(local_id) = self.scene_owner_local(&call.owner) else {
            return gone();
        };
        let Some(item_id) = call.item else {
            return gone();
        };
        let Some((part, root)) = self.objects.parts_of(local_id) else {
            return gone();
        };
        if !part.items.iter().any(|item| item.item_id == item_id) {
            return gone();
        }
        // 3331-3332 read the item under `InventoryLock.Read`; the frame thread
        // owns the stored part alone (D39), so the read is the one above.
        // 3333-3334 `ClearGrantClaim` and `ForgetExperienceGrant` have no
        // counterpart: the grant claim is a restore artifact and the experience
        // grant is 22040's.
        // 3339-3343, the temporary-attachment teleport cut, is not carried: its
        // second conjunct is `ParentGroup.FromItemID.IsZero()` and Ferroan's
        // runtime attachment registry keys the root and answers only the seated
        // point, so the "temporary" half of the test has no data here, and
        // cutting the bit and shouting for every attachment would be a wider
        // divergence than the omission (docs/found/Q809.md).
        // 3345-3352: the zero agent and the zero mask end every permission,
        // release the controls and post the zero mask.
        if agent.is_nil() || perm == 0 {
            self.end_permissions(local_id, item_id, ALL_PERMISSIONS);
            self.post_run_time_permissions(item_id, 0);
            return gone();
        }
        // 3356-3357: another avatar, or a request without the take-controls
        // bit, revokes that permission now — and the pin proceeds after it, so
        // this is not a return.
        let held = self
            .objects
            .part_item_grant(local_id, item_id)
            .unwrap_or((Uuid::nil(), 0));
        if held.0 != agent || perm & PERM_TAKE_CONTROLS == 0 {
            self.end_permissions(local_id, item_id, PERM_TAKE_CONTROLS);
        }
        // 3359-3360: a sitter and an attachment wearer are granted without a
        // question, and the pin returns.
        if let Some(root_id) = self.objects.root_local(local_id) {
            let implicit = self.implicit_permissions(root_id, agent);
            // 3269-3270 `RequestImplicitPermissions`' two refusals: nothing
            // implicit, and a request asking for a bit the implicit mask does
            // not carry.
            if implicit != 0 && perm & !implicit == 0 {
                // 3273-3278's write, then `PermsChange` and the post of the
                // mask re-read after it (3281-3283). The write is the same
                // `set_item_grant` the answer's uses, so the two paths leave
                // the item's two words in the one shape.
                self.objects.set_item_grant(local_id, item_id, agent, perm);
                self.post_run_time_permissions(item_id, perm);
                return gone();
            }
        }
        // 3362-3371: the granter's presence. An absent granter ends every
        // permission, releases the controls, sleeps 200 ms and posts the zero
        // mask.
        if !self.presences.contains_key(&agent) {
            self.end_permissions(local_id, item_id, ALL_PERMISSIONS);
            self.post_run_time_permissions(item_id, 0);
            return SceneAnswer::ValueDelayed {
                value: SceneValue::Void,
                sleep_ms: ABSENT_GRANTER_SLEEP_MS,
                shout: None,
            };
        }
        // 3375-3379, `IsScriptMuted`: Ferroan holds no script-mute list, so the
        // test answers the pin's `mutes == null` branch (3587-3591) — not
        // muted — and no request is ended unanswered here.
        // 3381-3385, the owner's name. The pin starts from the root part's
        // owner key and overwrites it with the account's first and last name
        // when `UserAccountService.GetUserAccount` answers one; Ferroan's frame
        // holds no user-account service, so the lookup is the pin's null one and
        // the name stays the owner's key text. `"(unknown)"` (3385) is
        // unreachable at the pin for the same reason: a UUID's text is never
        // empty. 3387-3388 re-read the item and use nothing, a dead read not
        // carried.
        let owner_name = root.owner_id.to_string();
        // 3390-3400, the open question. The pin holds one per script instance
        // and a second request always sends a second question, overwriting
        // `m_requestedPerms` — so an answer to the first is AND-ed against the
        // later mask. The registry is keyed by the item and the insert
        // replaces, which is that.
        //
        // The pin ends an open question when the granter's viewer disconnects:
        // the request subscribes `handleConnectionClosed` (3396) and that
        // handler (3296-3299) clears the wait under the same lock, through
        // `ClearWaitingForScriptAnswer` (3288-3294). Ferroan's registry has no
        // seam of its own at any of the sites that remove a presence, so the
        // same end is read here, on every request and where the cap would
        // otherwise bite:
        // an entry whose granter is no longer a presence, or whose stored part
        // no longer holds its item, is stale in the pin's own sense and is
        // dropped, and the drop is reported under the same id with its own
        // action. Without the sweep 64 abandoned questions would refuse every
        // request in the region for its life -- a wedge the pin cannot reach,
        // its two words dying with the script instance -- and the cap's own
        // justification, that a question is open only while its granter can
        // still answer, would be enforced nowhere.
        let held_before = self.perms_questions.len();
        let mut stale: Vec<Uuid> = Vec::new();
        for (open_item, question) in &self.perms_questions {
            let gone = !self.presences.contains_key(&question.granter)
                || self
                    .objects
                    .part_item_grant(question.local_id, *open_item)
                    .is_none();
            if gone {
                stale.push(*open_item);
            }
        }
        for open_item in stale {
            self.perms_questions.remove(&open_item);
        }
        let swept = held_before - self.perms_questions.len();
        if swept > 0 {
            drop_bound(
                REGION_PERMS_OPEN_QUESTIONS,
                Kind::Hard,
                u64::try_from(QUESTIONS_CAP).unwrap_or(u64::MAX),
                u64::try_from(swept).unwrap_or(u64::MAX),
                "perms-open-questions",
            );
            log::warn!(
                "ferroan-scene: {swept} permission question(s) were dropped whose granter had left the region or whose item was gone"
            );
        }
        // The cap is Ferroan's own: the pin caps nothing, its two words dying
        // with the script instance. 64 because a question is open only for a
        // script the script thread holds and the thread holds 64
        // (`script.region-held`), which is the count a region can legitimately
        // reach (docs/limits/region.perms-open-questions.md).
        let open = self.perms_questions.len();
        if !self.perms_questions.contains_key(&item_id) && open >= QUESTIONS_CAP {
            refuse(
                REGION_PERMS_OPEN_QUESTIONS,
                Kind::Hard,
                u64::try_from(QUESTIONS_CAP).unwrap_or(u64::MAX),
                u64::try_from(open).unwrap_or(u64::MAX),
                "perms-open-questions",
            );
            log::warn!(
                "ferroan-scene: an llRequestPermissions was refused at the open-question cap; the script hears no question and no run_time_permissions"
            );
            return gone();
        }
        self.perms_questions.insert(
            item_id,
            PermsQuestion {
                task: part.uuid,
                local_id,
                granter: agent,
                mask: perm,
            },
        );
        // 3401-3403: the question to the granter's viewer.
        self.send_script_question(&agent, item_id, part.uuid, &root.name, &owner_name, perm);
        gone()
    }

    /// `llGetPermissions` (Q809): `LSLSystemAPI.cs` 3413-3419 at Pin10
    /// `7dbaf74dd6` — the script's own item's `PermsMask`, and the null item's
    /// 0. The pin's third term, `AutomaticLinkPermission ? PermsMask |
    /// PERMISSION_CHANGE_LINKS`, is the `[YEngine] AutomaticLinkPermission`
    /// config whose default is false (`PhloxEngine.cs` 299); Ferroan carries no
    /// such config and answers the false branch, the divergence Q507 recorded
    /// for the take's gate (docs/found/Q507.md).
    ///
    /// The region start installs this name through Q475's reconciled wrapper
    /// (`ll_start_get_permissions_reconciled`), so a session the frame drives
    /// reads the grant from here and a host-less one reads the record its start
    /// seeded: the grant [`Scene::scene_request_permissions`] writes is the
    /// grant this answer carries, which is the one place the two must agree.
    pub(super) fn scene_get_permissions(&self, call: &SceneCall) -> SceneAnswer {
        let zero = || SceneAnswer::Value(SceneValue::Int(0));
        let Some(local_id) = self.scene_owner_local(&call.owner) else {
            return zero();
        };
        let Some(item_id) = call.item else {
            return zero();
        };
        let Some((_, mask)) = self.objects.part_item_grant(local_id, item_id) else {
            return zero();
        };
        SceneAnswer::Value(SceneValue::Int(mask))
    }

    /// The granter's answer to one open question (Q809):
    /// `LSLSystemAPI.cs` 3301-3322 at Pin10 `7dbaf74dd6`, run in frame order
    /// over the inbound queue. Every failure is the pin's silent return, and
    /// the pin logs none of them.
    ///
    /// The answering agent is the circuit's authenticated one and not the
    /// packet's own `AgentData`, which `LLClientView.HandleScriptAnswerYes`
    /// (10121-10125) never reads and `handleScriptAnswer` writes onto the item
    /// as `client.AgentId` (3317). The packet is `NotTrusted` and carries
    /// `AgentID` and `SessionID` in its own `AgentData` block, which the
    /// circuit's id check holds against the viewer's session before this runs.
    ///
    /// Every field the answer carries is bounded before it is used, which is the
    /// dispatch's fifth bullet: `task_id` and `item_id` are compared against the
    /// one registry entry and never taken as a size or an index, `agent` is the
    /// circuit's authenticated one and not the packet's, and `questions` — the
    /// only word a viewer chooses — is AND-ed against the mask the request asked
    /// for (3314), so no answer writes a bit nothing asked for and no field of it
    /// reaches a length, a count or a capacity.
    ///
    /// The pin's `PermsChange` also writes the `SilentEstateManagement`
    /// misc attribute (3203-3206) and ends an experience grant (3211-3217);
    /// Ferroan's bridge holds no per-session attribute map and experience
    /// permissions are 22040's, so neither rides here (docs/found/Q809.md).
    pub(super) fn script_answer(
        &mut self,
        agent: Uuid,
        task_id: Uuid,
        item_id: Uuid,
        questions: i32,
    ) {
        // 3303 and 3305: the answer names the part and the item, and both are
        // compared against the one entry the registry holds for that item.
        let Some(question) = self
            .perms_questions
            .get(&item_id)
            .filter(|held| held.task == task_id)
            .cloned()
        else {
            return;
        };
        // 3309: the answer must come from the viewer the question went to.
        if question.granter != agent {
            return;
        }
        // 3310: the wait ends before the item is looked up, so a gone item
        // still ends the question.
        self.perms_questions.remove(&item_id);
        // 3311-3312: `GetInventorySelf() == null` returns, the question already
        // ended. A part that has gone answers no grant.
        if self
            .objects
            .part_item_grant(question.local_id, item_id)
            .is_none()
        {
            return;
        }
        // 3314: a viewer can only grant what was asked; extra bits in the
        // answer are not a grant.
        let granted = questions & question.mask;
        // 3315-3316: without the take-controls bit the permission ends first,
        // and the pin proceeds to the write either way.
        if granted & PERM_TAKE_CONTROLS == 0 {
            self.end_permissions(question.local_id, item_id, PERM_TAKE_CONTROLS);
        }
        // 3317: `PermsChange` writes the answering agent and the mask
        // verbatim, so a "no" leaves the granter as the answering agent with a
        // zero mask (3214-3215).
        self.objects
            .set_item_grant(question.local_id, item_id, agent, granted);
        // 3318-3320: the post carries the mask re-read after the write, which
        // is the word just written unless the part went between the two.
        let mask = self
            .objects
            .part_item_grant(question.local_id, item_id)
            .map_or(granted, |(_, written)| written);
        self.post_run_time_permissions(item_id, mask);
    }

    /// `GetImplicitPermissions` (3238-3264 at Pin10), the two legs Ferroan can
    /// answer: an attachment's wearer and a sitter anywhere on the linkset. The
    /// pin's third leg — a bot owned by the object's owner, or one sitting on a
    /// part its owner owns, granted `PERMISSION_TRIGGER_ANIMATION` — has no
    /// counterpart: the NPC's owner lives on the NPC module's own record behind
    /// `Scene::npc_attachments` and that trait carries no owner reader
    /// (docs/found/Q809.md).
    ///
    /// The sitter walk is [`Scene::sitters_of_group`], which passes a child
    /// agent over; the pin's `HasSittingAvatar` does not, and a sitter that
    /// crossed to a child agent is not asked here (docs/found/Q809.md).
    fn implicit_permissions(&self, root: u32, agent: Uuid) -> i32 {
        if agent.is_nil() {
            return 0;
        }
        if self.objects.is_attachment(root) && self.wearer_of(root) == Some(agent) {
            return IMPLICIT_ATTACHMENT;
        }
        if self
            .sitters_of_group(root)
            .iter()
            .any(|(sitter, _)| *sitter == agent)
        {
            return IMPLICIT_SITTER;
        }
        0
    }

    /// `EndPermissions` (3472-3502 at Pin10) with `releaseControls` and
    /// `forgetControls` both true, which is the shape every caller in
    /// `llRequestPermissions` and `handleScriptAnswer` uses and the shape
    /// `ExperienceGrantEndedByCore` uses too (`LSLSystemAPI.cs` 1224-1229), so
    /// Q721's revocation walk reaches it from the sibling module
    /// `scene_experience_revoke` and it is `pub(super)` for that. The grant end
    /// is the pin's: `revoke == ALL_PERMISSIONS` zeroes the mask and the granter
    /// with it, and any other revoke clears those bits and keeps the granter
    /// while the mask is non-zero (3498-3502).
    ///
    /// The release leg is Q475's `scene_release_controls` holder scan and
    /// unregistration, duplicated rather than called because that method takes
    /// a `SceneCall` and answers a value while this leg runs inside another
    /// call's answer.
    ///
    /// The pin's `hadRecord` (3478) is the `Control` record's presence, and
    /// since Q799's review FIX 3 that record has a Ferroan home of its own:
    /// [`Scene::control_records`]. Q475's reading — the registration itself —
    /// stays here, and the two agree wherever the holder scan can find
    /// anything, because a registration is written at one place only
    /// ([`Scene::register_taken_controls`]) and that place writes the record
    /// beside it. What Q475's reading cannot say and the record now can is
    /// whether there was ever a take whose words a start should read back, which
    /// is why [`Scene::scene_controls_release`] and
    /// [`Scene::scene_controls_retake`] gate on the record. `RequestParcelCheck`
    /// (3493-3494) has no counterpart for the reason Q475 records, and the
    /// pin's `GrantChanged()` at 3484 — the item saved again for the record it
    /// lost — has none either, a runtime-only record leaving nothing persisted
    /// to lose.
    ///
    /// The holder it releases is **one**, because the pin's `ControlsHolder`
    /// (3505-3521) resolves one: a reset, a stand-up, a drop and an owner change
    /// end one script's controls for the avatar that took them. An object's
    /// departure is the pin's other route and does not come through here —
    /// [`Scene::scene_script_end`] walks every root presence with a registration
    /// for the item, as `ReleaseCoreHoldsOnRemove` does.
    ///
    /// `pub(super)` for two callers in sibling modules. Q721's revocation walk
    /// ends a grant through this method from `scene_experience_revoke` the way
    /// the pin's `ExperienceGrantEndedByCore` does (`LSLSystemAPI.cs`
    /// 1224-1229); Q841's split left the grant leg in [`Scene::end_item_grant`]
    /// and did not change who may call this one. The viewer's Release Keys
    /// reaches it from `scene_force_release` too:
    /// `LSLSystemAPI.ControlsReleasedByCore` (3530-3541 at Pin10) ends the
    /// grant of a script the core let go of, and Q930's FIX 1 runs that leg
    /// over the ids 6569-6570 released. (Q930)
    pub(super) fn end_permissions(&mut self, local_id: u32, item: Uuid, revoke: i32) {
        let grant = self.objects.part_item_grant(local_id, item);
        // 3486 and 3499 read `item?.PermsGranter ?? UUID.Zero` and
        // `item.PermsMask`: a gone row reads as the zero grant, the holder scan
        // still runs, and 3498 returns before the write.
        let (granter, mask) = grant.unwrap_or((Uuid::nil(), 0));
        let had_record = self
            .presences
            .values()
            .any(|avatar| avatar.controls.has_script_controls(item));
        // 3479-3485, with `forgetControls` true at every caller: the record goes.
        // No test sees the removal, and the reason is the grant end below: every
        // caller passes a revoke that clears the take-controls bit, and
        // `scene_controls_retake` reads the grant and refuses on it, so a start
        // takes nothing back with or without the record. It stays because the pin
        // removes it here, and because a route that moved the record away from
        // the grant would leave it the only thing standing. The scan above ran
        // first, as the pin's `hadRecord` at 3478 is read before the removal at
        // 3481 and feeds the holder scan at 3486.
        self.control_records.remove(&item);
        // 3509-3522 `ControlsHolder`: the granter when it holds them and is not
        // a child; else, with a record, any root avatar that does.
        let holder = self
            .presences
            .get(&granter)
            .filter(|avatar| !avatar.body.is_child())
            .filter(|avatar| avatar.controls.has_script_controls(item))
            .map(|_| granter)
            .or_else(|| {
                if !had_record {
                    return None;
                }
                self.presences
                    .iter()
                    .find(|(_, avatar)| {
                        !avatar.body.is_child() && avatar.controls.has_script_controls(item)
                    })
                    .map(|(agent, _)| *agent)
            });
        if let Some(holder) = holder {
            self.release_script_controls(holder, item);
        }
        self.end_item_grant(local_id, item, revoke, granter, mask, grant.is_none());
    }

    /// `EndPermissions`' grant leg on its own (3497-3502 at Pin10
    /// `7dbaf74dd6`): `item == null` returns before the write, `revoke == 0`
    /// returns before it, `ALL_PERMISSIONS` zeroes the mask and the granter with
    /// it and any other revoke clears those bits and keeps the granter while the
    /// mask is non-zero. Split out so the departure route can run it after its
    /// own controls walk without going through the single-holder resolution
    /// above.
    fn end_item_grant(
        &mut self,
        local_id: u32,
        item: Uuid,
        revoke: i32,
        granter: Uuid,
        mask: i32,
        no_row: bool,
    ) {
        if no_row || revoke == 0 {
            return;
        }
        let new_mask = if revoke == ALL_PERMISSIONS {
            0
        } else {
            mask & !revoke
        };
        let new_granter = if new_mask == 0 { Uuid::nil() } else { granter };
        if new_mask != mask || new_granter != granter {
            self.objects
                .set_item_grant(local_id, item, new_granter, new_mask);
        }
    }

    /// `ScenePresence.UnRegisterControlEventsToScript` for one holder
    /// (6651-6677 at Pin10 `7dbaf74dd6`): the two packets carry the removed
    /// registration's event word, then the removal and the ignore-union
    /// recomputation ride with it.
    fn release_script_controls(&mut self, holder: Uuid, item: Uuid) {
        let event_controls = self.presences.get(&holder).and_then(|avatar| {
            avatar
                .controls
                .registrations()
                .iter()
                .find(|(item_id, _)| *item_id == item)
                .map(|(_, held)| held.event_controls)
        });
        if let Some(event_controls) = event_controls {
            self.send_take_controls(&holder, event_controls, false, false);
            self.send_take_controls(&holder, event_controls, true, false);
        }
        if let Some(avatar) = self.presences.get_mut(&holder) {
            avatar.controls.unregister(item);
        }
    }

    /// The controls leg of an object's departure, and the pin's is a walk and
    /// not a resolution: `ReleaseCoreHoldsOnRemove` (`PhloxEngine.cs` 915-927 at
    /// Pin10 `7dbaf74dd6`) runs `m_Scene.ForEachRootScenePresence(sp => { if
    /// (!sp.HasScriptControls(itemID)) return; ... sp.UnRegisterControlEventsToScript(localID, itemID); })`,
    /// so **every** root presence holding a registration for the item loses it,
    /// and a presence with none is skipped rather than chosen. Two avatars that
    /// took the same script's controls therefore both lose them, and a
    /// registration the item does not name survives on all of them — the
    /// unregister is keyed by the item, as `scriptedcontrols.TryGetValue` is.
    ///
    /// A child agent is not visited, because the pin's walk is over root
    /// presences; [`Self::end_permissions`] drops one the same way, for the
    /// reason Q475 records: its controls went with the crossing.
    fn release_script_controls_on_every_holder(&mut self, item: Uuid) {
        let holders: Vec<Uuid> = self
            .presences
            .iter()
            .filter(|(_, avatar)| {
                !avatar.body.is_child() && avatar.controls.has_script_controls(item)
            })
            .map(|(agent, _)| *agent)
            .collect();
        for holder in holders {
            self.release_script_controls(holder, item);
        }
    }

    /// The permission end a script reset asks for (Q809's review FIX):
    /// `CancelPermissionRequests` (`LSLSystemAPI.cs` 3186-3194 at Pin10
    /// `7dbaf74dd6`, called from `ReleaseScriptResources` at 837 under the
    /// `end != ScriptEnd.StateChange` guard at 829) and then `EndPermissions`
    /// (695, 3472-3502) with every permission, the controls released and the
    /// record forgotten. [`Scene::scene_request_permissions`] and
    /// [`Scene::script_answer`] reach [`Scene::end_permissions`] from a request
    /// or an answer; this reaches it from the drive's reset arm, through
    /// [`ferroan_scripting::SceneBridge::end_permissions`] and
    /// [`Request::PermsEnd`], which is why it runs here on the frame thread
    /// rather than from `apply_reset` on the script thread's (D39).
    ///
    /// Nothing is posted. The pin's two halves raise no event, which is what
    /// separates this from [`Scene::script_answer`]'s post and the absent
    /// granter's post of the zero mask: a reset gives the script a fresh
    /// `state_entry`, and a `run_time_permissions` delivered to it would be one
    /// the pin never delivers.
    ///
    /// The order is the pin's. The question goes first and goes whatever the
    /// item is, because `CancelPermissionRequests` sits outside the `WhileHeld`
    /// that wraps the release's other legs (830-838) and so runs with no
    /// inventory at all; it is the pin's `m_waitingForScriptAnswer` and
    /// `m_requestedPerms` (3166-3168) dying with the instance. The end then runs
    /// against the part the owner resolves, and a part the store no longer holds
    /// has no grant row to zero — the pin's `item == null` return at 3497,
    /// reached with the question already dropped.
    ///
    /// A state change does not reach this. `OnStateChange` (704) runs
    /// `ReleaseScriptResources(ScriptEnd.StateChange)`, whose guard at 829
    /// excludes the cancel and whose caller ends nothing, so the pin leaves the
    /// question, the grant and any registration standing there; a fresh start
    /// (703) removes the listens and nothing else. An unload and `OwnerChanged`
    /// (3559) are the pin's other two triggers and other rows' seams, Ferroan
    /// holding no path that unloads a held session (docs/found/Q809.md).
    pub(super) fn scene_perms_end(&mut self, owner: &SceneOwner, item: Option<Uuid>) {
        // The pin's null item: `None` names no script, so there is no question
        // keyed to one and no grant to end, as `Remove(UUID)`'s empty-map guard
        // is for the release.
        let Some(item) = item else {
            return;
        };
        // 837 and 3186-3194: `ClearWaitingForScriptAnswer(m_waitingForScriptAnswer)`
        // and `m_requestedPerms = 0`. The registry is keyed by the item, so this
        // is that pair, and an answer arriving after the reset finds no entry and
        // writes nothing — the pin's own test at 3309, under its comment at 3308:
        // "The question this answer belongs to must still be waiting: a reset, an
        // owner change or an unload ends it."
        self.perms_questions.remove(&item);
        // 3327's `IsOurs()`: a part the store no longer holds resolves to no
        // local id, and the grant is keyed by one.
        let Some(local_id) = self.scene_owner_local(owner) else {
            return;
        };
        // 695: `EndPermissions(ALL_PERMISSIONS, releaseControls: true,
        // forgetControls: true)`, the one shape every caller here uses and the
        // one [`Scene::end_permissions`] documents.
        self.end_permissions(local_id, item, ALL_PERMISSIONS);
    }

    /// The same two legs for an object's own departure (Q841), reached with
    /// the part's local id rather than through an owner.
    ///
    /// [`Self::scene_perms_end`] resolves the part through
    /// `SceneOwner::Part(uuid)` and `local_id_of_uuid`, and by the time the
    /// frame drains a script end the group has already left the store:
    /// `StoredScene::remove_group` hid its parts, so the UUID answers no local
    /// id and the release would return before it wrote anything. The store
    /// records the part with the item when it records the end, so this takes
    /// the part directly and the two legs run against the row the pin's
    /// `ReleaseCoreHoldsOnRemove` (`PhloxEngine.cs` 915-927 at Pin10
    /// `7dbaf74dd6`) reaches — `sp.UnRegisterControlEventsToScript(localID,
    /// itemID)` for every root presence that holds the script's controls, then
    /// the grant the record keeps.
    ///
    /// The question goes first, as it does there: `CancelPermissionRequests`
    /// (`LSLSystemAPI.cs` 837, 3186-3194) runs with no inventory at all, and
    /// an answer arriving after the object left finds no entry and writes
    /// nothing.
    ///
    /// The order against the script thread's own steps is the pin's: the pin
    /// releases the core holds inside `DeleteSceneObject`, on the caller's
    /// thread and before `PostUnloadRequest`, and the frame releases them in
    /// the iteration the group left and before it posts the end
    /// ([`Scene::scene_listen_release`] runs beside it, for the same reason).
    /// [`Self::end_permissions`] documents that `RequestParcelCheck` (3493-3494)
    /// has no counterpart, and that holds here.
    pub(super) fn scene_script_end(&mut self, part: u32, item: Uuid) {
        self.perms_questions.remove(&item);
        // The pin's walk, not its `ControlsHolder` resolution: every root
        // presence holding a registration for the item loses it
        // (`PhloxEngine.cs` 915-927 at Pin10 `7dbaf74dd6`), where a reset ends
        // one avatar's. See [`Self::release_script_controls_on_every_holder`].
        self.release_script_controls_on_every_holder(item);
        let grant = self.objects.part_item_grant(part, item);
        let (granter, mask) = grant.unwrap_or((Uuid::nil(), 0));
        self.end_item_grant(part, item, ALL_PERMISSIONS, granter, mask, grant.is_none());
    }

    /// One `ScriptQuestion` to one viewer (Q809):
    /// `LLClientView.SendScriptQuestion` (12481-12499 at Pin10), the five
    /// fields the pin fills and the experience block the template's second
    /// group carries. Ferroan holds no experience for a script's permission
    /// request — 22040 is out of Q809's scope — so the block carries the zero
    /// id, which is what `GetScriptExperienceId()` answers for a script with
    /// none and what the pin's `if (experience != UUID.Zero)` (12490-12496)
    /// leaves unset; the template's group is a second `Single` block and the
    /// generated writer emits it either way, which is the shape
    /// `fixtures/oracle/packet/ScriptQuestion.bin` measures.
    ///
    /// Both texts go through the pin's own conversion: `Util.StringToBytes256`
    /// (`Util.cs` 2880-2883) is `Utils.StringToBytes(str, 255)`, 254 bytes of
    /// text and a NUL, which is the bound the template's one-byte `Variable 1`
    /// length allows and which
    /// [`text_field_with`](crate::create_update::text_field_with) reports under
    /// [`REGION_PERMS_QUESTION_TEXT`].
    fn send_script_question(
        &self,
        agent: &Uuid,
        item_id: Uuid,
        task: Uuid,
        name: &str,
        owner: &str,
        mask: i32,
    ) {
        use ferroan_protocol::msgs::{ScriptQuestion, script_question::Data as ScriptQuestionData};
        let packet = ScriptQuestion {
            data: ScriptQuestionData {
                task_id: task,
                item_id,
                object_name: crate::create_update::text_field_with(
                    name,
                    REGION_PERMS_QUESTION_TEXT,
                    "perms-question",
                ),
                object_owner: crate::create_update::text_field_with(
                    owner,
                    REGION_PERMS_QUESTION_TEXT,
                    "perms-question",
                ),
                questions: mask,
            },
            ..Default::default()
        };
        self.send(agent, AvatarPacket::ScriptQuestion(Box::new(packet)));
    }

    /// One `run_time_permissions` post to the script whose item asked (Q809):
    /// the pin's `PostScriptEvent(m_itemID, ...)` with the mask it re-reads
    /// after the write (3281-3283, 3318-3320, 3367-3369). The post never waits,
    /// for the reason [`Scene::post_part_changed`] states — the frame posts
    /// while the script thread may sit inside a scene call the frame owes — and
    /// an item the thread does not hold drops there as the pin's
    /// `PostScriptEvent` answers false. A refused post is logged and dropped,
    /// as the changed fan-out's is.
    fn post_run_time_permissions(&self, item: Uuid, mask: i32) {
        let Some(thread) = self.script_clock.thread.as_ref() else {
            return;
        };
        if let Err(error) = thread.post_run_time_permissions(item, mask) {
            log::warn!(
                "ferroan-scene: a run_time_permissions event did not reach the script thread: {error}"
            );
        }
    }
}
