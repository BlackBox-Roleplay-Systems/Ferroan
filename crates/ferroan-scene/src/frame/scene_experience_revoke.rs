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
// Source/OpenSim.Region.ClientStack.LindenCaps/ExperienceModule.cs at
// 7dbaf74dd6d4c520d31875b7e37a31fade29323a has no licence header.
// LICENSE.txt at that revision says OpenSimulator-originated code is BSD
// (Copyright (c) Contributors, http://opensimulator.org/, the notice above)
// and new Tranquillity files are MPL-2.0:
//
// Copyright (c) 2025 Utopia Skye LLC
//
// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.
//
// The file's history in Tranquillity starts in 2023, so which of the two
// applies is not certain. This port keeps both, as
// `crates/ferroan-region/src/experience_caps.rs`'s header does for the same
// source file. Both allow the port to form part of Ferroan's MIT-licensed work.
//
// Ported to Rust for Ferroan from
//   Source/OpenSim.Region.ClientStack.LindenCaps/ExperienceModule.cs
//     (`UpdateScriptExperiencePerms` 656-699 and `EndExperienceGrant`
//      701-719, with the `ACCESS_LIST_ALLOWED` constant at 649 and the
//      subscription at 75 that raises the first cause)
//     OpenSim-NGC/OpenSim-Tranquillity @ 7dbaf74dd6d4c520d31875b7e37a31fade29323a
// Ferroan changes: Copyright (c) 2026 Ferroan contributors,
// SPDX-License-Identifier: MIT

//! Q721's (P5.52a) frame half: the revocation walk `UpdateScriptExperiencePerms`
//! (656-699) is, and the grant end `EndExperienceGrant` (701-719) is.
//!
//! The walk answers one question for one avatar — which of the Experience grants
//! this avatar gave can still stand — and ends every one that cannot. Both of
//! the pin's causes reach it and the third has no cause to reach it with:
//!
//! * **The parcel entry** (cause 1) fires at once. `AddRegion` subscribes
//!   `OnAvatarEnteringNewParcel` at 75 and its handler (78-81) calls
//!   `UpdateScriptExperiencePerms(avatar, false, UUID.Zero)`, so `via_agent` is
//!   false and 704's reason is 17.
//! * **The avatar blocks** (cause 2) fires at once. `SetExperiencePermissions`
//!   reaches it at 382 inside `if(updated)` (370) and `if (!allow)` (377), after
//!   `TryGetScenePresence` (380), so `via_agent` is true, `blockedExperience` is
//!   the experience named, and the reason is 4.
//! * **The estate's lists or the parcel's entries change** (cause 3) has **no
//!   trigger**. `AddRegion` (68-76) subscribes one delegate and nothing else, and
//!   the pin's only raiser of `OnAvatarEnteringNewParcel` is client movement
//!   (`LandManagementModule.cs` 536-554, the raise at 550). Both lists are read
//!   fresh inside every call — the estate's at 660 and the parcel's at 662 — so a
//!   change to either lands at the avatar's next parcel entry or its next block,
//!   which re-derive 666's intersection from the values standing then.
//!
//! [docs/found/Q721.md](../../../../docs/found/Q721.md) records the three causes
//! with these citations, the two-region question the row sends to TB227 and the
//! detach split at 691-697.

use super::*;

use super::scene_permissions::ALL_PERMISSIONS;
use crate::experience_revoke::{
    EXPERIENCE_GRANT_MASK, XP_ERROR_NOT_PERMITTED, XP_ERROR_NOT_PERMITTED_LAND,
};
use crate::objects::InventoryItem;
use crate::parcels::access::EXPERIENCE_ALLOW;

/// 704's choice, named so a test can hold it to the pin without a script thread:
///
/// ```csharp
/// // I've decided to just hard code the ints rather than include Shared.Api.Runtime in LindenCaps
/// int reason = via_agent ? 4 /*ScriptBaseClass.XP_ERROR_NOT_PERMITTED*/
///                        : 17 /*ScriptBaseClass.XP_ERROR_NOT_PERMITTED_LAND*/;
/// ```
///
/// `via_agent` is the pin's own argument and the two callers fix it: the parcel
/// entry's handler passes `false` at 80 and the block passes `true` at 382, so
/// reason 17 is the land's answer and reason 4 is the avatar's own act. It is a
/// function and not an inline expression because no hand-built scene holds a
/// script thread — `FrameScriptClock::idle()` leaves it `None` and
/// [`Scene::post_experience_denied`] answers at its own guard — so the mapping is
/// the only part of the post a crate-level test can reach, and
/// `the_two_reasons_follow_the_pins_cause` is what stops the two being swapped.
fn denial_reason(via_agent: bool) -> i32 {
    if via_agent {
        XP_ERROR_NOT_PERMITTED
    } else {
        XP_ERROR_NOT_PERMITTED_LAND
    }
}

impl Scene {
    /// `UpdateScriptExperiencePerms` (656-699 at Pin10
    /// `7dbaf74dd6d4c520d31875b7e37a31fade29323a`), in the pin's order.
    ///
    /// `via_agent` is true when the avatar blocked `blocked` from the experience
    /// profile and false when it entered a parcel, which is 652-654's own doc and
    /// is what 704 chooses the reason from. The pin's two callers are the two
    /// above; [`Request::ExperienceRevoke`](super::Request) carries the second
    /// here from the region's `ExperiencePreferences` PUT and
    /// [`Scene::note_parcel_crossings`] raises the first.
    ///
    /// An avatar the scene holds no presence for ends the walk before it reads
    /// anything: 658 asks for the land under `avatar.AbsolutePosition`, and the
    /// pin's block path has already answered that with its `TryGetScenePresence`
    /// (380). The parcel path has no re-check of its own and needs none, its
    /// raiser walking the presence map.
    ///
    /// The four reads at 658-664 are the pin's and in its order, and 666's
    /// intersection is where the estate's and the parcel's lists meet the
    /// avatar's own cache. [`ExperienceAllowed`](crate::ExperienceAllowed) is
    /// 664's dictionary read; the crate module's doc says why it is a trait and
    /// not a copy.
    pub(super) fn update_script_experience_perms(
        &mut self,
        agent: Uuid,
        via_agent: bool,
        blocked: Uuid,
    ) {
        // 658: `m_scene.LandChannel.GetLandObject(avatar.AbsolutePosition)`. The
        // avatar's own position is the presence's, which is what the pin reads
        // off the `ScenePresence` it was handed.
        let Some(position) = self
            .presences
            .get(&agent)
            .map(|avatar| avatar.pose.position)
        else {
            return;
        };
        let allowed = self.experience_allowed_set(agent, position);
        // 668-698: `m_scene.ForEachSOG(sog => sog.ForEachPart(part => ...))`.
        //
        // The pin's walk catches each group's throw and logs it
        // (`SceneGraph.cs` 1425-1440) and carries on with the next; Ferroan's
        // walk cannot throw, so there is nothing to catch and the log line has
        // no counterpart. The pin's order is the entity dictionary's, and
        // [`StoredScene::live_roots`](crate::StoredScene::live_roots) answers
        // sorted local ids instead — a difference in the order the posts and the
        // writes are offered and in nothing else, since each item is visited
        // once and no visit reads another's answer.
        //
        // 691-697's attachment leg is not carried: `sog.IsAttachment &&
        // sog.AttachedExperienceID != UUID.Zero` has no Ferroan field to read,
        // and [docs/found/Q721.md](../../../../docs/found/Q721.md) records the
        // split and the three reasons for it.
        for root in self.objects.live_roots() {
            let Some((_root, parts)) = self.objects.group_parts(root) else {
                continue;
            };
            for part in &parts {
                // 672: `foreach (TaskInventoryItem item in
                // part.Inventory.GetInventoryItems())` — every row of the task
                // inventory, not the script rows alone. A notecard that carries
                // an Experience id is in the pin's walk and is in this one; what
                // it cannot do is hold a running script, so 718's leg reaches no
                // engine for it (see [`Self::end_experience_grant`]).
                for item in &part.items {
                    // 675: `item.PermsMask == 408628 && item.PermsGranter ==
                    // avatar.UUID`. The mask test is an equality and not a bit
                    // test, so a grant with one bit more or one bit less is not
                    // this branch's, and the granter test is what leaves another
                    // avatar's grant alone.
                    if item.perms_mask == EXPERIENCE_GRANT_MASK && item.perms_granter == agent {
                        // 677-678: the pin's nested test. An allowed Experience
                        // keeps its grant, and the `else if` at 682 is reached
                        // by neither, which the `continue` below reproduces.
                        if !allowed.contains(&item.experience_id) {
                            self.end_experience_grant(
                                part.local_id,
                                part.uuid,
                                item,
                                agent,
                                via_agent,
                            );
                        }
                        continue;
                    }
                    // 680-686: "A block ends every grant the avatar gave to a
                    // script of the blocked Experience, whatever mask the script
                    // engine recorded for it: the item carries no other mark of
                    // an Experience grant." The four conjuncts are the pin's and
                    // in its order; `via_agent` is the one that keeps an ordinary
                    // parcel entry from ending a grant of another Experience.
                    if via_agent
                        && !blocked.is_nil()
                        && item.experience_id == blocked
                        && item.perms_granter == agent
                        && item.perms_mask != 0
                    {
                        self.end_experience_grant(part.local_id, part.uuid, item, agent, via_agent);
                    }
                }
            }
        }
    }

    /// 658-666's four reads and their intersection, as one list.
    ///
    /// 660 is `AllowedExperiences.Union(KeyExperiences)` — the estate's two lists
    /// and not its third, [`blocked_experiences`](crate::region_info::EstateInfo)
    /// being read nowhere in this walk. A blocked Experience drops out at 666
    /// through the avatar's own cache, which is what
    /// [`ExperienceClient::set_permissions`](ferroan_region::ExperienceClient::set_permissions)
    /// wrote when the block was stored, and not through the estate's block list.
    ///
    /// 662 is `ParcelAccessList.Where(x => (int)x.Flags == ACCESS_LIST_ALLOWED)`,
    /// an **equality against 8** and not a bit test: a row carrying 8 with the
    /// access or ban bit, or carrying `0x10` alone, admits nothing here. The
    /// block bit is read by the access-list bucket
    /// ([`EXPERIENCE_BLOCK`](crate::parcels::access::EXPERIENCE_BLOCK)), which is
    /// Q662's and P5.54's and not this walk's. The pin tests no row's `Expires`,
    /// and neither does this.
    fn experience_allowed_set(&self, agent: Uuid, position: [f32; 3]) -> Vec<Uuid> {
        // 660.
        let mut allowed = self.region_info.estate.allowed_experiences.clone();
        allowed.extend(self.region_info.estate.key_experiences.iter().copied());
        // 662: the parcel under the avatar, and nothing for one outside the
        // region's land — the pin's `GetLandObject` answers a land object whose
        // `LandData` has no rows, and an empty list is the same answer.
        if let Some(parcels) = self.parcels.as_ref()
            && let Some(parcel) = parcels.at_metres(position[0], position[1])
        {
            for entry in &parcel.access {
                if entry.flags == EXPERIENCE_ALLOW {
                    allowed.push(entry.agent);
                }
            }
        }
        // 664, through the installed cache. No handle installed is the pin's
        // `m_ExperiencePermissions.ContainsKey(avatar.UUID) == false` branch: an
        // empty allowed set, which fails 666 for every id and so revokes every
        // grant the avatar gave.
        let agent_allowed = self
            .experience_allowed
            .as_ref()
            .map(|cache| cache.allowed_experiences(agent))
            .unwrap_or_default();
        // 666: `estate_experiences.Union(parcel_experiences).Where(x =>
        // agent_allowed.Contains(x))`.
        allowed.retain(|id| agent_allowed.contains(id));
        allowed
    }

    /// `EndExperienceGrant` (701-719), in the pin's order.
    ///
    /// 704's reason is the `via_agent` the caller was handed, and 705 reads the
    /// mask **before** 707-708 clear it, so the cleared value is the one 718
    /// carries and not the zero the clear leaves.
    ///
    /// 710-716 post to every script module the region holds. Ferroan holds one
    /// script thread
    /// ([`ferroan_scripting::ScriptThread`](ferroan_scripting::ScriptThread)) and
    /// the pin's `m_ScriptModules` (105) is the region's one `IScriptModule`
    /// array under Phlox, so this is one post and not a fan-out; the post never
    /// waits, for the reason [`Scene::post_run_time_permissions`] states, and an
    /// item the thread does not hold drops there as the pin's `PostScriptEvent`
    /// answers false.
    ///
    /// 718's trigger has one subscriber in the pin, Phlox's
    /// `OnExperiencePermissionsRevoked` (`PhloxEngine.cs` 484, the handler at
    /// 1445-1449), which reaches `ExperienceGrantEndedByCore`
    /// (`LSLSystemAPI.cs` 1211-1218) on the scheduler thread. Of its three legs
    /// this carries the first: [`Scene::end_permissions`] is Q809's port of
    /// `EndPermissions` (3472-3502) and the pin's
    /// `EndExperienceGrant` (1224-1229) calls it with every permission, the
    /// controls released and the record forgotten. The other two have no
    /// counterpart and are recorded in
    /// [docs/found/Q721.md](../../../../docs/found/Q721.md):
    /// `CancelPendingExperiencePermFor` (1216) ends a request the script is
    /// still waiting on, which is P4.G5.2 (Q444)'s and this row is barred from,
    /// and `ForgetExperienceGrant` plus `GrantChanged` (1227-1228, 1231-1236)
    /// end saved-grant state Ferroan holds none of, as Q809 records for the same
    /// pair at 3333-3334.
    ///
    /// 1215's "an item whose grant has since gone to another avatar is left
    /// alone" test needs no branch here. The core cleared the granter to zero at
    /// 707 before it raised, the two runs are on one frame step with nothing
    /// between them, and the read-back is the zero the clear wrote.
    fn end_experience_grant(
        &mut self,
        local_id: u32,
        part: Uuid,
        item: &InventoryItem,
        agent: Uuid,
        via_agent: bool,
    ) {
        // 704.
        let reason = denial_reason(via_agent);
        // 705, read before the clear.
        let revoked_mask = item.perms_mask;
        let experience = item.experience_id;
        // 707-708: the grant the pin's `EndExperienceGrant` clears. `set_item_grant`
        // is the one writer of the two words and Q809's is its only caller
        // today, so the clear and an answered request leave the item in the one
        // shape. The pin ends its write with `ForceInventoryPersistence` and
        // `HasGroupChanged = true` through `PermsChange`; this row's clear goes
        // through the same writer and so carries the same persistence stamp, and
        // the group flag has no aggregate here to flip, as
        // [`StoredScene::set_item_grant`](crate::StoredScene::set_item_grant)
        // states.
        self.objects
            .set_item_grant(local_id, item.item_id, Uuid::nil(), 0);
        // 710-716.
        self.post_experience_denied(item.item_id, agent, reason);
        // 718, whose one subscriber's first leg this is. The trigger's own
        // delegate list is swallowed per handler
        // (`EventManager.cs` 2688-2706) and Ferroan's single call cannot throw.
        self.end_permissions(local_id, item.item_id, ALL_PERMISSIONS);
        // 718's four ids the pin carries and Ferroan's walk does not need: the
        // part is `part.uuid`, the item is `item.item_id`, the granter is `agent`
        // and the Experience is `experience`, and the only subscriber reads the
        // item and the Experience. `revoked_mask` and `reason` are recorded for
        // the same reason 705 reads it early: they are what the pin tells the
        // engine, and an engine that keeps a grant for a mask ends it by the
        // mask. `experience` is the one the trigger names, read here before the
        // clear leaves it — 707-708 clear the two permission words and not the
        // item's Experience id, so the pin's 718 reads the same value this does.
        let _ = (part, experience, revoked_mask);
    }

    /// One `experience_permissions_denied` post to the script whose item's grant
    /// ended (Q721): 712-715's `PostScriptEvent(item.ItemID,
    /// "experience_permissions_denied", { agent.ToString(), reason })`. The agent
    /// goes as the key's bytes and not as its text, which is what the engine's
    /// `key` parameter is and what
    /// [`Scene::scene_link_object_message`]'s sender key does for the same
    /// conversion.
    fn post_experience_denied(&self, item: Uuid, agent: Uuid, reason: i32) {
        let Some(thread) = self.script_clock.thread.as_ref() else {
            return;
        };
        if let Err(error) =
            thread.post_experience_permissions_denied(item, *agent.as_bytes(), reason)
        {
            log::warn!(
                "ferroan-scene: an experience_permissions_denied event did not reach the script \
                 thread: {error}"
            );
        }
    }
}

/// 662's row test, as the walk applies it: the pin compares
/// `(int)x.Flags == ACCESS_LIST_ALLOWED` and not a bit, so a row carrying the
/// allow bit with another bit, and a row carrying the block bit with or without
/// one, each admit nothing. The two constants and the equality are
/// [`experience_revoke`]'s and [`crate::parcels::access`]'s; what is tested here
/// is that the walk asks the equality and not a mask, which is the difference a
/// `flags & EXPERIENCE_ALLOW != 0` would make on a row of 9 or of 0x10.
///
/// The branch cases the row's third build point asks for — another avatar's
/// grant, another Experience, an ordinary request, two causes together — are in
/// `frame/tests/experience_revoke.rs`, where they drive the walk itself and read
/// the cleared words and the post it leaves. A literal re-asserted here would
/// stay green under a mutation of the walk.
#[cfg(test)]
mod tests {
    use super::*;
    use crate::parcels::access::EXPERIENCE_BLOCK;

    /// The two access-list bits 662's equality and Q662's row use, held to the
    /// pin's numbers: `ACCESS_LIST_ALLOWED` is 649, the const the comment at 648
    /// says "need to be added to the existing AccessList enum!", and the block bit
    /// is the one the brief names beside it. What the equality *sorts* is not
    /// asserted here — re-implementing 662's predicate and asserting it against
    /// itself stays green under a mutation of the walk — but
    /// `a_row_carrying_the_allow_bit_with_another_admits_nothing` in
    /// `frame/tests/experience_revoke.rs` drives all four shapes through the walk
    /// itself and fails on a bit test.
    #[test]
    fn the_two_access_bits_are_the_pins_numbers() {
        assert_eq!(EXPERIENCE_ALLOW, 8, "649");
        assert_eq!(
            EXPERIENCE_BLOCK, 0x10,
            "the block bit the row names beside it"
        );
    }

    /// 652-654's doc and 704's choice: the block path posts 4 and the parcel
    /// path posts 17, and the two are never the same number, so a recording that
    /// shows one is showing which cause ran.
    #[test]
    fn the_two_reasons_are_neither_zero_nor_each_other() {
        assert_eq!(XP_ERROR_NOT_PERMITTED, 4);
        assert_eq!(XP_ERROR_NOT_PERMITTED_LAND, 17);
        assert_ne!(XP_ERROR_NOT_PERMITTED, XP_ERROR_NOT_PERMITTED_LAND);
        assert_ne!(0, XP_ERROR_NOT_PERMITTED);
        assert_ne!(0, XP_ERROR_NOT_PERMITTED_LAND);
    }

    /// 704's choice mapped to 652-654's doc, which is the half of the post a
    /// crate-level test can reach: 80's `false` is the land's answer and 382's
    /// `true` is the avatar's own act. Swapping the two constants inside
    /// [`denial_reason`] fails this, and no other test in the crate can see it,
    /// because a hand-built scene holds `FrameScriptClock::idle()` and so no
    /// script thread for [`Scene::post_experience_denied`] to post to.
    #[test]
    fn the_two_reasons_follow_the_pins_cause() {
        assert_eq!(
            denial_reason(true),
            XP_ERROR_NOT_PERMITTED,
            "382's `true` is the block, and 704 gives it 4"
        );
        assert_eq!(
            denial_reason(false),
            XP_ERROR_NOT_PERMITTED_LAND,
            "80's `false` is the parcel entry, and 704 gives it 17"
        );
        assert_ne!(
            denial_reason(true),
            denial_reason(false),
            "the two causes are told apart by the number the script reads"
        );
    }

    // ---- The capture: fixtures/experience/revoke.json ----

    /// The pin the fixture was generated at (REFERENCES.md, Pin10), held the way
    /// `terrain_brush.rs` holds its own: a fixture from another revision fails
    /// here first, and `cargo xtask experience revoke-verify` rebuilds the
    /// document byte for byte at the same pin, so the two together mean a pin
    /// move cannot pass quietly.
    const FIXTURE_REVISION: &str = "7dbaf74dd6d4c520d31875b7e37a31fade29323a";

    /// `fixtures/experience/revoke.json`: the rows `cargo xtask experience
    /// revoke-generate` wrote from `tools/experience-caps-oracle`, each one the
    /// pin's own `ExperienceModule` driven over a placed scene. The `facts` block
    /// is the half of that document these constants answer to. Two of its six are
    /// read out of the assemblies the pin links — `access_list_allowed` is 649's
    /// const and `access_list_members` the OpenMetaverse enum 662's cast names —
    /// and four are the literals the pin holds no constant for, transcribed by
    /// the oracle from 674 and 704. Nothing here re-encodes them.
    fn revoke_fixture() -> serde_json::Value {
        let path = concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../fixtures/experience/revoke.json"
        );
        let fixture: serde_json::Value =
            serde_json::from_slice(&std::fs::read(path).unwrap()).unwrap();
        assert_eq!(
            fixture["pin"],
            serde_json::json!(FIXTURE_REVISION),
            "the capture was not generated at the pin this module was ported at"
        );
        assert_eq!(fixture["backend"], serde_json::json!("in-process"));
        fixture
    }

    /// The capture reads the numbers this crate carries, which is the half of the
    /// match a literal cannot witness: every other test here holds them against a
    /// number typed in this file, or against what `denial_reason` answers. Five of
    /// the fixture's six `facts` are compared across this test and the one beside
    /// it; the sixth, `ordinary_mask`, is not, because this crate carries no
    /// constant for it — 22 is three bits of `LSL_Constants.cs` 77–80 in an
    /// assembly the oracle does not link, and 682's row reaches it by reflection
    /// rather than by a constant.
    ///
    /// Only two of those five are readings of the pin, so this is not pin-move
    /// protection for all of them. `access_list_allowed` and the `AccessList`
    /// members come out of the assemblies the pin links, and a move of 649's const
    /// or of that enum moves the fixture and reddens these two cases; `grant_mask`,
    /// `reason_block` and `reason_parcel` are the oracle's own literals —
    /// `RevokeRows.GrantMask` and the two ints `Facts()` writes — so a pin move
    /// that changed 674's mask or 704's ints would leave all three green and the
    /// document still carrying 408628, 4 and 17. What catches that move is
    /// `revoke-verify`, on the rows and not on `facts`: the rows inject the
    /// oracle's mask against 675's own literal and the post carries the reason 704
    /// computed. A moved 675 would leave that branch untaken on every row, so a
    /// parcel row recording a revocation would record none — the parcel handler
    /// calls the walk with `via_agent` false, and 682's `else if` cannot fire for
    /// it — while a row driven `via_agent` true would still end through 682 and
    /// record the same mask and the same reason; a moved 704 would post a different
    /// reason on every row that does end. That reading is of 675, 704 and the
    /// recorded rows, and no pin move has been driven.
    #[test]
    fn the_capture_reads_the_constants_this_crate_carries() {
        let fixture = revoke_fixture();
        let facts = &fixture["facts"];
        assert_eq!(
            facts["grant_mask"].as_i64(),
            Some(i64::from(EXPERIENCE_GRANT_MASK)),
            "675's mask, under the pin's own \"Todo: fix the enum\" at 674"
        );
        assert_eq!(
            facts["reason_block"].as_i64(),
            Some(i64::from(XP_ERROR_NOT_PERMITTED)),
            "704's `via_agent ? 4 : 17`, the true arm"
        );
        assert_eq!(
            facts["reason_parcel"].as_i64(),
            Some(i64::from(XP_ERROR_NOT_PERMITTED_LAND)),
            "704's false arm, which 80's subscription passes"
        );
        assert_eq!(
            facts["access_list_allowed"].as_u64(),
            Some(u64::from(EXPERIENCE_ALLOW)),
            "649's const, which the oracle read out of the module"
        );
    }

    /// 648's comment says the flag "need[s] to be added to the existing
    /// AccessList enum!", and the oracle read that enum out of the assemblies:
    /// its three members are `Access` 1, `Ban` 2 and `Both` 3, and neither bit
    /// this crate carries is one of them. So the equality at 662 compares against
    /// a value outside the enum, which is why a row carrying `8 | 1` admits
    /// nothing. A pin move that added either bit as a member moves the fixture
    /// and reddens here — the moment 662's predicate would have to be re-read
    /// against the enum it now belongs to.
    #[test]
    fn the_pins_access_list_enum_holds_neither_bit_this_crate_carries() {
        let fixture = revoke_fixture();
        let members = &fixture["facts"]["access_list_members"];
        let named = members.as_object().unwrap();
        assert_eq!(
            named.len(),
            3,
            "the enum the oracle read has three members: {named:?}"
        );
        for bit in [u64::from(EXPERIENCE_ALLOW), u64::from(EXPERIENCE_BLOCK)] {
            let who: Vec<&str> = named
                .iter()
                .filter(|(_, value)| value.as_u64() == Some(bit))
                .map(|(name, _)| name.as_str())
                .collect();
            assert!(
                who.is_empty(),
                "the pin's AccessList enum grew a member at {bit}, named {who:?}, \
                 so 662's equality and 648's comment both have to be re-read"
            );
        }
    }

    /// The document carries a recording for each of the row's three causes and
    /// none outside them, so the three are told apart rather than averaged into
    /// one. This is a coverage assertion and not a count: a regeneration that
    /// dropped a cause fails here, and one that doubled a cause's rows does not,
    /// because what the walk decides is per row and not per cause.
    #[test]
    fn the_capture_carries_a_recording_for_each_of_the_three_causes() {
        let fixture = revoke_fixture();
        let cases = fixture["cases"].as_array().unwrap();
        let mut causes: Vec<&str> = cases
            .iter()
            .filter_map(|case| case["cause"].as_str())
            .collect();
        causes.sort_unstable();
        causes.dedup();
        assert_eq!(causes, ["block", "lists", "parcel"]);
    }
}
