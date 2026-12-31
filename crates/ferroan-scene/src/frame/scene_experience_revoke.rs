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

/// What the walk made of itself (Q721's review FIX 3), the three states
/// `UpdateScriptExperiencePerms` (656-699 at Pin10
/// `7dbaf74dd6d4c520d31875b7e37a31fade29323a`) can end in and the one the
/// region's block caller has to tell apart from the others.
///
/// The pin answers no value here — 656-699 is `void` — because its two callers
/// already know which of the three they are in: the block path tested
/// `TryGetScenePresence` at 380 before it called, and the third state is a throw
/// out of 662 rather than a return. The enum is Ferroan's, and it carries the
/// three states back to the one caller that can act on a difference, which is
/// the region's `ExperiencePreferences` PUT: [`RevokeWalk::NoLand`] is the pin's
/// `NullReferenceException` and the only one of the three that changes what the
/// viewer is answered.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RevokeWalk {
    /// The walk ran to 698: every item the region holds was tested against 675's
    /// and 682-683's conditions and every grant that failed them ended.
    Walked,
    /// 658 found no presence for the agent, so nothing was read and nothing
    /// changed. This is the pin's 380 `TryGetScenePresence` answering false on
    /// the block path — an avatar that has gone between the service write and
    /// the walk — and the parcel path's raiser cannot meet it at all, its own
    /// walk of the presence map having produced the avatar.
    NoPresence,
    /// 658's `GetLandObject` answered null, so 662's `land.LandData` threw and
    /// the walk stopped **before** `ForEachSOG` at 668. Nothing was read past
    /// 660 and nothing changed.
    ///
    /// The pin's null has three sources, all of them
    /// `LandManagementModule.GetLandObject` (1029-1055 at Pin10, reached from
    /// 658 through `LandChannel.cs` 121-124's `Vector3` overload into 103-106's
    /// float one, and from there into `LandManagementModule.cs` 972-975, which is
    /// the overload that passes `returnNullIfLandObjectOutsideBounds: true`): a
    /// point outside the region, which is the border crossing the comment at
    /// 1033-1034 names, an empty `m_landList` (1041-1042), and an
    /// `IndexOutOfRangeException` off a hole in `m_landIDList` (1050-1052).
    /// Ferroan's counterparts are
    /// [`ParcelMap::at_metres`](crate::parcels::ParcelMap::at_metres) answering
    /// `None` for the first and the third and `Scene::parcels` being `None` for
    /// the second.
    NoLand,
}

/// One `experience_permissions_denied` the frame could not hand to the script
/// thread because the thread's shared command queue was full, held for the next
/// tick (Q721's review FIX 5).
///
/// The three fields are the three 712-715's post carries and nothing else: the
/// item the grant ended on, the agent whose block or entry ended it, and the
/// reason 704 chose. The pin holds no such list and needs none — its `PostEvent`
/// (`PhloxExecutionScheduler.cs` 757 at Pin10) enqueues on an unbounded
/// `Queue<PendingEvent>` and cannot refuse — so this is Ferroan's own state and
/// its own bound, and [docs/found/Q721.md](../../../../docs/found/Q721.md)
/// records the difference.
#[derive(Clone, Copy, Debug)]
pub(crate) struct DeniedPost {
    pub(crate) item: Uuid,
    pub(crate) agent: Uuid,
    pub(crate) reason: i32,
}

/// [`EXPERIENCE_DENIED_PENDING`]'s figure: the denials the frame holds while the
/// script thread's shared command queue is full, oldest first.
///
/// 64 is [`ferroan_scripting::COMMAND_QUEUE`](ferroan_scripting::COMMAND_QUEUE)'s
/// own depth. It is a **reporting** figure and not a capacity (Q721's review FIX
/// on the denial bound): the held list grows past it rather than refusing at it,
/// because a refusal here has only two ends and the pin reaches neither. Refuse
/// the post and the post is lost for good — 707-708 have zeroed the item's two
/// words and no later walk re-qualifies it. Refuse the *clear* instead, which is
/// what this figure used to gate, and the grant stands with the script still
/// holding the permission, the walk still answers `Walked` and the viewer still
/// gets its 200. The pin does neither: `EndExperienceGrant` clears at 707-708 and
/// posts at 712 unconditionally, and its `PostEvent`
/// (`PhloxExecutionScheduler.cs` 757 at Pin10) enqueues on an unbounded
/// `Queue<PendingEvent>` that cannot refuse.
///
/// What 64 marks is the point at which the frame is holding more denials than one
/// full command queue can take, which is a script thread that is not draining. A
/// walk that ends past it reports the occupancy under
/// `region.experience-denied-pending`; nothing is refused and no grant is left
/// standing.
///
/// The list's own bound is not this figure but the number of items that can owe:
/// [`Scene::hold_experience_denial`] holds at most one denial per item id, so the
/// list is as long as the task-inventory rows the region holds, which
/// `region.objects` (100,000 prims) and `object.task-items` (10,000 rows in one
/// part) bound and which report under their own ids. This change adds no bound.
pub(super) const EXPERIENCE_DENIED_PENDING: usize = 64;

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
    /// A land lookup that answers nothing ends the walk the same way and for the
    /// same reason (Q721's review FIX 2): the pin reads `land.LandData` at 662
    /// and a null `land` throws there, before `ForEachSOG` at 668, so no item is
    /// visited and no grant changes. [`RevokeWalk::NoLand`] carries that back to
    /// the caller, which is the only place the difference is observable — the
    /// parcel entry's raiser swallows the pin's throw per subscriber
    /// (`EventManager.cs` 2069-2078 at Pin10) and logs and carries on, while the
    /// block caller's throw reaches `SimpleStreamHandler.Handle`'s catch
    /// (98-101) and answers 500 with no body.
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
    ) -> RevokeWalk {
        // 658: `m_scene.LandChannel.GetLandObject(avatar.AbsolutePosition)`. The
        // avatar's own position is the presence's, which is what the pin reads
        // off the `ScenePresence` it was handed.
        let Some(position) = self
            .presences
            .get(&agent)
            .map(|avatar| avatar.pose.position)
        else {
            return RevokeWalk::NoPresence;
        };
        // 662's `land.LandData`, whose null is the pin's throw. The lookup is
        // answered before anything is mutated: 668's walk is the first writer in
        // the method and 707-708's clear is the first write inside it, so
        // stopping here leaves the stored scene exactly as the walk found it.
        let Some(allowed) = self.experience_allowed_set(agent, position) else {
            return RevokeWalk::NoLand;
        };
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
        //
        // Neither loop here is bounded by anything in this file, and the bound is
        // not missing: the three nested loops visit a set fixed when the scene was
        // loaded and rezzed, under two hard bounds that each report under their own
        // id. `region.objects` is 100,000 prims per region and bounds the roots and
        // the parts under them - see `MAX_REGION_OBJECTS` at
        // `crates/ferroan-scene/src/objects.rs` 139 and
        // [docs/limits/region.objects.md](../../../../docs/limits/region.objects.md).
        // `object.task-items` is 10,000 rows in one part and bounds the innermost
        // loop: [docs/limits/object.task-items.md](../../../../docs/limits/object.task-items.md).
        // Nothing the walk writes changes either count, so one pass is finite work
        // and no pass can lengthen the next.
        //
        // What a pass may **change** is bounded tighter than that, and the bound is
        // on the posts and not on the clear (Q721's review FIX on the denial
        // bound): every grant this pass reaches is cleared at 707-708 whatever the
        // script thread's queue did, and a denial the queue refused is held rather
        // than dropped. The held list is one denial per item, so a pass that ends
        // 10,000 grants holds 10,000 rows and ends all 10,000, which is what
        // `region.objects` and `object.task-items` bound.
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
        // Q721's review FIX on the denial bound: 698 is reached with every grant
        // the pass found ended, so the only state a `Walked` can leave behind is a
        // denial the script thread's queue has not taken yet. Report the occupancy
        // when the frame is holding more of them than one full command queue can
        // take. The two walks that stopped early above read and wrote nothing and
        // owe no report: whatever the list holds then is the previous pass's.
        self.report_experience_denials_held();
        RevokeWalk::Walked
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
    ///
    /// `None` is the pin's null `land` at 658 and its throw at 662
    /// (Q721's review FIX 2), and it is answered **before** the intersection is
    /// built rather than after: 662's `land.LandData` dereference is the first
    /// statement in the method that can fail, and a walk that carried on with
    /// estate rows alone would decide 677 against a set 662 had emptied by an
    /// absence rather than by a row. The three `None`s are the pin's three nulls
    /// — see [`RevokeWalk::NoLand`].
    fn experience_allowed_set(&self, agent: Uuid, position: [f32; 3]) -> Option<Vec<Uuid>> {
        // 660.
        let mut allowed = self.region_info.estate.allowed_experiences.clone();
        allowed.extend(self.region_info.estate.key_experiences.iter().copied());
        // 662: the parcel under the avatar. A region that loaded no land at all
        // is the pin's `m_landList.Count == 0` (1041-1042) and a position the
        // map holds no parcel for is its out-of-bounds (1031-1036) or its
        // `IndexOutOfRangeException` (1050-1052); all three answer null there and
        // throw here, so all three stop the walk.
        let parcels = self.parcels.as_ref()?;
        let parcel = parcels.at_metres(position[0], position[1])?;
        for entry in &parcel.access {
            if entry.flags == EXPERIENCE_ALLOW {
                allowed.push(entry.agent);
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
        Some(allowed)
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
        // Q721's review FIX on the denial bound: **nothing here waits on the
        // script thread's queue.** The pin clears at 707-708 and posts at 712
        // unconditionally, and no queue state leaves a grant standing there, so
        // neither may a bound of Ferroan's. An earlier revision asked
        // `denial_slot_free` ahead of the clear and returned when the 64 held
        // denials were full; that left the grant's two words standing and
        // `end_permissions` uncalled, so the script kept the permission, the walk
        // still answered `Walked` and the PUT still turned only `NoLand` into an
        // error, and the viewer got its 200 for a block that had not ended. The
        // recovery that reason claimed — the avatar's next parcel entry or next
        // block — is not true for an ordinary mask either: the 682 branch needs
        // `via_agent` and the blocked id, so a parcel entry never reaches it, and
        // only a second block of the same Experience would.
        //
        // What the bound does now is hold, never refuse. A post the queue refuses
        // goes on [`Scene::experience_denials`] under one mark per item
        // ([`Scene::hold_experience_denial`]) and is re-offered every tick by
        // [`Scene::experience_denials_due`], so the notification survives and the
        // grant does not; the list's bound is the number of items the region holds
        // and not a figure that can turn a clear into a no-op.
        //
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
    ///
    /// A refusal from the script thread's **shared** command queue is temporary
    /// and the denial is held for the next tick (Q721's review FIX 5), because
    /// 707-708 have already cleared the item and a cleared item no longer
    /// qualifies on a later walk: dropping it here would lose the event for good.
    /// The pin cannot meet the state and so has no counterpart — its `PostEvent`
    /// (`PhloxExecutionScheduler.cs` 757 at Pin10) enqueues on an unbounded
    /// `Queue<PendingEvent>` and answers nothing — and the only depth the pin
    /// tests is the **recipient script's own** runtime queue, at dequeue
    /// (`PhloxExecutionScheduler.cs` 1828, `MAX_EVENT_QUEUE_DEPTH` 64), where a
    /// dropped `experience_permissions_denied` is logged and the event is lost.
    /// Ferroan's shared channel is a different bound on a different thing, so
    /// its refusal is retried rather than copied into a drop. Any other refusal
    /// — `ScheduleError::Closed`, the thread gone — is permanent and is logged as
    /// it always was, since nothing can re-deliver to a thread that has closed.
    fn post_experience_denied(&mut self, item: Uuid, agent: Uuid, reason: i32) {
        let posted = self.script_clock.thread.as_ref().map(|thread| {
            thread.post_experience_permissions_denied(item, *agent.as_bytes(), reason)
        });
        match posted {
            None => {}
            Some(Ok(())) => {}
            Some(Err(ferroan_scripting::ScheduleError::Backlog)) => {
                self.hold_experience_denial(item, agent, reason);
            }
            Some(Err(error)) => {
                log::warn!(
                    "ferroan-scene: an experience_permissions_denied event did not reach the script \
                     thread: {error}"
                );
            }
        }
    }

    /// Hold one denied post the script thread's command queue refused temporarily,
    /// oldest first (Q721's review FIX 5), under **one mark per item** (Q721's
    /// review FIX on the denial bound).
    ///
    /// Nothing is refused here. An item that already owes a denial is not held a
    /// second time, and that mark is what bounds the list: the walk cannot reach a
    /// cleared item again, because 707-708 have zeroed the two words 675's mask
    /// equality and 682's `PermsMask != 0` both read, so a second hold for one id
    /// can only come from a grant re-established while the queue was still full,
    /// and the item already owes its script one. The list is therefore as long as
    /// the task-inventory rows the region holds — `region.objects` and
    /// `object.task-items`, each reporting under its own id — and never as long as
    /// the number of times a block was repeated.
    ///
    /// The words held are the first denial's and not the last. The pin's queue is
    /// unbounded and would carry both, so this is a Ferroan divergence on
    /// Ferroan's own state; it is recorded in
    /// [docs/limits/region.experience-denied-pending.md](../../../../docs/limits/region.experience-denied-pending.md).
    fn hold_experience_denial(&mut self, item: Uuid, agent: Uuid, reason: i32) {
        if !self.experience_denial_items.insert(item) {
            return;
        }
        self.experience_denials.push_back(DeniedPost {
            item,
            agent,
            reason,
        });
    }

    /// Report the denials the frame is holding, once the held list crosses
    /// [`EXPERIENCE_DENIED_PENDING`]'s high-water line (Q721's review FIX on the
    /// denial bound).
    ///
    /// This is a report and not a refusal: the walk has ended every grant it
    /// reached whatever the script thread did, and the post is held and re-offered
    /// rather than dropped. What the readout says is that the frame is holding
    /// more denials than one full command queue can take, which is a script thread
    /// that is not draining, and it is the same occupancy signal every other soft
    /// limit in `ferroan-diag` gives — once when the line is crossed and again
    /// only after the list falls back below it. A walk that stopped at 658 or 662
    /// reads and writes nothing and owes no report, so only the `Walked` exit
    /// calls this.
    fn report_experience_denials_held(&self) {
        ferroan_diag::observe(
            ferroan_diag::REGION_EXPERIENCE_DENIED_PENDING,
            EXPERIENCE_DENIED_PENDING as u64,
            self.experience_denials.len() as u64,
            "experience denied",
        );
    }

    /// Re-offer the denials [`Scene::post_experience_denied`] held while the
    /// script thread's command queue was full (Q721's review FIX 5), once per
    /// frame tick from [`frame`](super)'s `tick`.
    ///
    /// Front to back, stopping at the first refusal: a queue that is full again
    /// cannot take the next one either, and re-offering past it would spend the
    /// tick's work on a channel that has not drained. A held denial that posts is
    /// removed; one the closed thread refuses is removed and logged, since
    /// nothing re-delivers to a thread that has closed.
    ///
    /// The work a tick offers is bounded by the queue and not by the list: the
    /// loop stops at the first refusal, so a tick hands over at most what the
    /// queue took and the rest wait for the next one, however long the list is.
    /// The pin has no counterpart to this method: its `PostEvent` (757) cannot
    /// refuse, so there is no state in which an event waits for a later offer.
    pub(super) fn experience_denials_due(&mut self) {
        if self.experience_denials.is_empty() {
            return;
        }
        let Some(thread) = self.script_clock.thread.as_ref() else {
            // No thread is the pin's empty `m_ScriptModules` and the state a
            // hand-built scene is in; the held denials stay held rather than
            // being dropped, since a thread installed later would take them.
            return;
        };
        // The head, and nothing past it: a queue full again refuses the next one
        // too, so the walk stops and the rest wait for the tick after. Removing
        // the head slides the next one into its place, which is why the loop reads
        // one index and never advances it. The mark goes with the row: an item
        // whose denial has been delivered owes nothing, and keeping its id would
        // stop the next block of the same Experience from being held at all.
        while !self.experience_denials.is_empty() {
            let held = self.experience_denials[0];
            match thread.post_experience_permissions_denied(
                held.item,
                *held.agent.as_bytes(),
                held.reason,
            ) {
                Ok(()) => {
                    self.experience_denials.pop_front();
                    self.experience_denial_items.remove(&held.item);
                }
                Err(ferroan_scripting::ScheduleError::Backlog) => break,
                Err(error) => {
                    log::warn!(
                        "ferroan-scene: a held experience_permissions_denied event did not reach \
                         the script thread: {error}"
                    );
                    self.experience_denials.pop_front();
                    self.experience_denial_items.remove(&held.item);
                }
            }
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
