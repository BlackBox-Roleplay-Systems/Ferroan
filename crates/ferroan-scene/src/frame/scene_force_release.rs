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
// Ported to Rust for Ferroan from
//   Source/OpenSim.Region.ClientStack.LindenUDP/LLClientView.cs
//     (the registration 8572 and HandleForceScriptControlRelease 9614-9617)
//   Source/OpenSim.Region.Framework/Scenes/ScenePresence.cs
//     (HandleForceReleaseControls 6542-6576, TakeAllScriptControls
//      6623-6634, ExperienceHoldsSeat 3613-3630, StandUp 3334-3436)
//   Source/OpenSim.Region.Framework/Scenes/SceneObjectGroup.Inventory.cs
//     (RemoveScriptsPermissions 118-123)
//   Source/OpenSim.Region.Framework/Scenes/SceneObjectPartInventory.cs
//     (RemoveScriptsPermissions 926-968)
//   Source/OpenSim.Region.Framework/Scenes/SceneGraph.cs
//     (GetSceneObjectGroup 1228-1233)
//   Source/OpenSim.Region.Framework/Scenes/SceneObjectGroup.cs
//     (LinkToNewRoot 4467-4469)
//   Source/Phlox.ScriptEngine/PhloxEngine.cs
//     (OnScriptControlsReleased 1379-1393)
//   Source/Phlox.ScriptEngine/LSLSystemAPI.cs
//     (ControlsReleasedByCore 3530-3541, EndPermissions 3472-3502)
//   OpenSim-NGC/OpenSim-Tranquillity @ 7dbaf74dd6d4c520d31875b7e37a31fade29323a
// The full terms are also in licenses/OpenSimulator-BSD-3-Clause.txt.
// Ferroan changes: Copyright (c) 2026 Ferroan contributors,
// SPDX-License-Identifier: MIT

//! The viewer's "Release Keys" button (Q930, P5.112): `ForceScriptControlRelease`
//! (192), which the circuit posts and the frame runs as
//! [`Scene::force_script_control_release`].
//!
//! This file exists while `frame.rs` is being split (Q795c): the row's frame
//! method lands here and `frame.rs` carries only the `mod` line, the door and
//! the `Inbound` arm, per the busy-file rule, the way [`super::scene_lure`] does
//! for Q863's.
//!
//! The pin's two halves. `LLClientView.HandleForceScriptControlRelease`
//! (9614-9617) takes the packet as `_` and ignores it — the agent it acts on is
//! the client's own `m_agentId`, never a field of the packet — and invokes
//! `OnForceReleaseControls`. The one subscriber is `ScenePresence`, which
//! subscribes at 1372 and unsubscribes at 1393, and runs
//! `HandleForceReleaseControls` (6542-6576). The second call site is
//! `MakeRootAgent` at 1461, for a child agent whose sit-target part vanished;
//! Ferroan's crossing path is Q475's and not this row's, so only the viewer's
//! button reaches here.
//!
//! The body runs in the pin's order, and two of its legs have no Ferroan
//! counterpart, each recorded in [docs/found/Q475.md](../../../../docs/found/Q475.md)
//! by the row that left them:
//!
//! * the `physActor_OnPhysicsRequestingCameraData` unsubscribe at 6555-6556 —
//!   Ferroan's physics camera path reads no per-registration hook;
//! * `ExperienceHoldsSeat()` at 6575 — Ferroan has no `ExperienceModule`, which
//!   is the pin's own third clause (3624-3626) and so answers `false` for every
//!   sitter here, leaving the guard as the pin's first term alone.
//!
//! The third, `EventManager.TriggerScriptControlsReleased` at 6569-6570, has had
//! one since Q930's review round: `PhloxEngine.OnScriptControlsReleased`
//! (1379-1393) is `Scene::controls_released_by_core` below, and the parcel
//! recheck its loop raises beside it (`RequestParcelCheckForItem`, 1390) is
//! still the trigger Q475 records as having no home.
//!
//! The stand-up at 6574-6575 carries the two legs `StandUp`'s sat-on-object
//! branch runs before it releases the seat: `part.ParentGroup.RemoveScriptsPermissions(this,
//! 2048 | 4)` over every part of the seat's linkset (3352-3354), and
//! `ControllingClient.SendClearFollowCamProperties(part.ParentUUID)` (3356).
//! They run here and not inside `Scene::clear_seat` or
//! `Scene::stand_up_presence`, because those two doors serve other rows as well
//! and the pin's own stand-up routes already record the seat release as this
//! row's (`frame/inbound.rs` 1419-1422 and `frame.rs` 20189-20190 each name it
//! as the core-release lifecycle's).
//!
//! The stand-up is also the one leg the recording cannot drive: its
//! `isSatOnObject` is false on all nineteen rows, because the permissions
//! oracle cannot seat a presence. `force_release_stand_up.rs` in the tests
//! seats one against a `&mut Scene` instead, over both of Ferroan's sit
//! pipelines and the ground sit the guard refuses; the entry file beside this
//! one carries the figures.
//!
//! `TakeAllScriptControls` (6623-6634) is [`ControlState::take_all`] and sends
//! nothing itself; the one packet the path emits is `SendTakeControls` at 6562,
//! and the `UnRegisterControlEventsToScript` legs the permission clear spends
//! (SceneObjectPartInventory.cs 958-965) find an already-empty dictionary, so
//! they raise no packet and no event either. That is why the whole path is one
//! `ScriptControlChange` and not three: the registrations are gone before the
//! permission clear can unregister one. The engine leg at 6569-6570 adds nothing
//! to that count for the same reason — `EndPermissions`' holder scan (3505-3521)
//! reads the dictionary the press has just emptied.
//!
//! One bound is new and it carries a limit id. The bound on the work stays the
//! presence's own registration dictionary, whose ceiling Q475's header states,
//! and the bound on every group the path writes stays that group's part count,
//! which the frame already walks for every other group write: once per holder for
//! the strip at 6566-6567 and once for the seat's linkset at 3352-3354. What
//! this round added is a walk of its own. The row the pin's `GetInventorySelf()`
//! (3532) reads belongs to the script's own host and not to the group 6468
//! recorded, and a part that has left that group — delinked, which wraps it in a
//! new group at `SceneObjectGroup.cs` 4630 — is still the host of its own script.
//! `StoredScene::parts_holding_items` therefore walks the region for the ids the
//! recorded group could not answer, once per press and not once per id, and stops
//! at the region's own object bound reporting on `region.release-host-walks`
//! ([`docs/limits/region.release-host-walks.md`](../../../../docs/limits/region.release-host-walks.md)).
//! A press whose registrations all still name the group their part belongs to
//! walks no region at all: `StoredScene::part_holding_item` answers those, and
//! the region walk runs only for the ids it cannot.

use super::scene_detach::SCRIPT_PERMISSIONS_TO_REMOVE;
use super::*;
use crate::controls::CONTROL_ZERO;
use uuid::Uuid;

impl Scene {
    /// `ScenePresence.HandleForceReleaseControls` (6542-6576) at Pin10
    /// `7dbaf74dd6`, reached from the viewer's `ForceScriptControlRelease`
    /// packet and from nothing else here.
    ///
    /// The pin's order, leg by leg. The holders are collected under the same
    /// pass that reads the registrations (6546-6558), skipping a group the scene
    /// cannot resolve, has removed, or no longer holds as a group, and
    /// deduplicating the rest; `IgnoredControls` goes to zero and the dictionary
    /// empties (6559-6560); the viewer is told every control is released (6562);
    /// each holder's script items lose the take-control bit, but only the ones
    /// this presence granted (6566-6567); the released ids go to the script
    /// engine (6569-6570), which ends both permission bits and forgets each
    /// script's control record; and an avatar sitting on an object stands up
    /// (6574-6575), a ground sitter keeping its seat — the guard being
    /// `IsSatOnObject` (1019) and not `IsSitting` (1020), read across both of
    /// Ferroan's seat records the way `scene_un_sit` reads the same `ParentID`.
    ///
    /// A presence the frame does not hold returns without doing anything. The
    /// pin's handler is a method on the presence, so it cannot be reached for one
    /// that is gone, and the circuit's own `SceneAgent` null check
    /// (`LLClientView.cs` 12444) is the sibling row's.
    pub(super) fn force_script_control_release(&mut self, agent: Uuid) {
        // 6546-6558: `m_scene.GetSceneObjectGroup(c.objectID)` answers null for a
        // group the scene does not hold and `IsDeleted` for one it has removed,
        // and [`StoredScene::local_of_uuid`] answers `None` for both, so the two
        // skip legs are the first `else` here. The dedupe is the pin's
        // `!holders.Contains(sog)` over the group reference, on the group's local
        // id, which names the same object. The borrow of the presence ends with
        // this block, so the writes below can take it mutably.
        //
        // `registered` is the pass's second answer, and Ferroan's own: 6569-6570
        // hands the engine a bare list of item ids, and the engine resolves each
        // through the script's own host inventory (`LSLSystemAPI.cs` 3532), which
        // Ferroan has no index for. The registration carries the group id 6468
        // recorded beside the item, so the pair is collected here and the walk
        // below starts from it. It is collected whether or not the group still
        // resolves, because the engine leg and the holder list answer to
        // different guards: a holder the group resolution skipped is still a
        // script the press released.
        let (holders, registered) = match self.presences.get(&agent) {
            Some(avatar) => {
                let mut holders: Vec<u32> = Vec::new();
                let mut registered: Vec<(Uuid, Uuid)> = Vec::new();
                for (item, held) in avatar.controls.registrations() {
                    registered.push((*item, held.object_id));
                    let Some(local) = self.objects.local_of_uuid(held.object_id) else {
                        continue;
                    };
                    // `SceneGraph.cs` 1228-1233 answers the entity behind the
                    // recorded UUID only when it *is* a `SceneObjectGroup`, and
                    // `SceneObjectGroup.cs` 4467-4469 removes and disposes the
                    // old group when its parts are linked under a new root. A
                    // holder relinked beneath another object therefore resolves
                    // to nothing here, and the group it belongs to now is not the
                    // group the registration recorded — so the strip at
                    // 6566-6567 must not reach it, and least of all the new
                    // root's own scripts. `root_local` is the reading of "is this
                    // still a group": a member answers its root's id, which is a
                    // different one, and the row is skipped.
                    if self.objects.root_local(local) != Some(local) {
                        continue;
                    }
                    if !holders.contains(&local) {
                        holders.push(local);
                    }
                }
                (holders, registered)
            }
            // The pin's handler is a method on the presence, so it cannot be
            // reached for one the scene does not hold; the frame answers the same
            // way rather than panic.
            None => return,
        };
        let Some(avatar) = self.presences.get_mut(&agent) else {
            return;
        };
        // 6559-6560: the ignored word goes to zero before the dictionary empties,
        // as the pin writes it inside the same lock. `TakeAllScriptControls`
        // answers the item ids the pin's `released` local carries to 6569-6570,
        // and null when the dictionary was already empty — which is 6569's own
        // guard on the trigger.
        avatar.controls.ignored_controls = CONTROL_ZERO;
        let released = avatar.controls.take_all();
        // 6562: `ControllingClient.SendTakeControls(int.MaxValue, false, false)`.
        // `int.MaxValue` is 2147483647, which is the same word the packet's
        // unsigned `controls` field carries.
        self.send_take_controls(&agent, i32::MAX as u32, false, false);
        // 6566-6567: `sog.RemoveScriptsPermissions(this, 4)`, the granter-filtered
        // overload (SceneObjectGroup.Inventory.cs 118-123), so an item another
        // avatar granted keeps its mask and its granter.
        for root in &holders {
            let taken =
                self.objects
                    .remove_scripts_permissions_for(*root, agent, PERM_TAKE_CONTROLS);
            // SceneObjectPartInventory.cs 958-965: one unregister per item that
            // carried the bit, behind `!sp.IsDeleted`. Every registration is
            // already gone, so each finds nothing and sends nothing — the leg is
            // run because the pin runs it, and a path that had not emptied the
            // dictionary first would show here as extra packets.
            for item in taken {
                if let Some(avatar) = self.presences.get_mut(&agent) {
                    avatar.controls.unregister(item);
                }
            }
        }
        // 6569-6570: `if (released != null) TriggerScriptControlsReleased(UUID,
        // released)`. The engine leg runs here, in the trigger's own position,
        // and in the pin's order — after the strip, so the granter it reads is
        // the one 951-952 left, and before the stand, whose own strip is the
        // same two bits over the seat's group.
        if released.is_some() {
            self.controls_released_by_core(agent, &registered);
        }
        // 6574-6575: `IsSatOnObject && !ExperienceHoldsSeat()`. The first term is
        // `IsSatOnObject` (1019, `ParentID != 0`) and **not** `IsSitting` (1020),
        // whose other term is `SitGround`: a presence sitting on the ground keeps
        // its seat through this button. Ferroan holds no `ExperienceModule`,
        // which is the pin's own false at 3624-3626, so the second term is always
        // true here and the guard is the first alone.
        //
        // The pin's one seat is Ferroan's two records, one per sit pipeline: the
        // viewer's wire sit (`PhysicsSitResponse` 3749-3750, and the inline seat
        // `send_sit_response` writes) records `Avatar::seat`, while the NPC door
        // (`HandleAgentSit` 3922-3924) writes `Body::sit`. The read is the one
        // `scene_un_sit` makes of the same `ParentID`, and so is the stand: the
        // pin's one `StandUp()` (3334-3436) is two doors here, each releasing
        // its own record. A ground sitter holds neither, which is 6574 reading
        // 1019 and not 1020.
        let viewer = self
            .presences
            .get(&agent)
            .is_some_and(|avatar| avatar.seat.is_some());
        let object_seat = viewer
            || self
                .presences
                .get(&agent)
                .is_some_and(|avatar| avatar.body.sitting_on().is_some());
        if object_seat {
            // 3347-3356, the two legs `StandUp`'s sat-on-object branch runs
            // before it releases the seat, read here because the door below drops
            // the record that names the seat. 3347's
            // `UnRegisterSeatControls(part.ParentGroup.UUID)` has no leg to run:
            // it unregisters the seat group's registrations, and 6560 emptied the
            // dictionary already.
            if let Some(seat) = self.seat_group_root(agent) {
                // 3352-3354: `part.ParentGroup.RemoveScriptsPermissions(this,
                // 2048 | 4)`, over every part of the linkset — a child prim's
                // script that holds camera permission and never took the
                // controls is in it, and the strip at 6567 cannot reach one.
                self.objects.remove_scripts_permissions_for(
                    seat,
                    agent,
                    SCRIPT_PERMISSIONS_TO_REMOVE,
                );
                // 3356: `ControllingClient.SendClearFollowCamProperties(part.ParentUUID)`,
                // the group's own uuid, which the seat set with `llSetCameraParams`.
                self.send_clear_follow_cam_properties(agent, seat);
            }
            // The door the seat came from: each releases its own record, and the
            // other's would leave the seat reference bound.
            if viewer {
                self.clear_seat(agent);
            } else {
                self.stand_up_presence(agent);
            }
        }
    }

    /// The seat group's root local id, read across both of Ferroan's seat records
    /// the way the guard above reads them. Both words are the pin's
    /// `part.ParentGroup` (3352) and `part.ParentUUID` (3356): the viewer's wire
    /// sit stores `ObjectSeat::root_local` and the NPC door's stores
    /// `SitSeat::group_local_id`, each `ParentPart.ParentGroup.LocalId`. `None`
    /// is a presence the frame does not hold or one holding neither record, which
    /// is 6574's guard already answered.
    fn seat_group_root(&self, agent: Uuid) -> Option<u32> {
        self.presences.get(&agent).and_then(|avatar| {
            avatar
                .seat
                .as_ref()
                .map(|seat| seat.root_local)
                .or_else(|| avatar.body.sitting_on().map(|seat| seat.group_local_id))
        })
    }

    /// `PhloxEngine.OnScriptControlsReleased` (1379-1393 at Pin10
    /// `7dbaf74dd6`) and, for one released item,
    /// `LSLSystemAPI.ControlsReleasedByCore` (3530-3541): the engine half of the
    /// trigger at 6569-6570, which Q475 left without a home and Q930's review
    /// round gave this row.
    ///
    /// The pin runs the two halves on different threads — the trigger fires on
    /// the releasing thread and `RequestControlsReleasedByCore`
    /// (`PhloxExecutionScheduler.cs` 2627) queues the item, which the scheduler
    /// drains at 2652-2668 — because the engine owns the script instance.
    /// Ferroan holds the instance's two observable words on the scene instead,
    /// the `Control` record beside the registration and the grant on the stored
    /// item, and the frame thread runs alone over both (D39), so the leg runs
    /// here and in the trigger's own position. The figures it leaves are the
    /// pin's: the grant loses both bits and the record goes.
    ///
    /// `mustRelease` (1381-1386) is the presence's own three tests, and the
    /// fourth term beside it, `t_ownControlChange == 0` (1382), holds on this
    /// path and not on a script's own: that flag marks a register or unregister
    /// Phlox itself makes (`LSLSystemAPI.cs` 3526-3528), and the button is the
    /// viewer's.
    ///
    /// The host of each released item is resolved before the loop and not inside
    /// it: from the group the registration recorded first, and then from the
    /// region for whatever that could not answer. 6468 records the group the part
    /// belonged to at the take, and a delink leaves that group while leaving the
    /// part and its inventory where they are, so a resolution bound to the
    /// recorded group skips the item and the script keeps all three bits. The
    /// pin's own resolution reads no group at all
    /// (`PhloxExecutionScheduler.cs` 2661, `m_Apis.TryGetValue(req.ItemId, …)`).
    ///
    /// The three per-item guards are the pin's, in its order: the item's own host
    /// row and its granter (3532-3533), the `Control` record (3535-3536, "already
    /// ended here"), and "taken again since" (3538-3539). What follows is
    /// `EndPermissions(TAKE_CONTROLS | CONTROL_CAMERA, releaseControls: true,
    /// forgetControls: true)` (3540-3541), which is `Scene::end_permissions`: its
    /// holder scan finds no registration, because 6560 emptied the dictionary
    /// before the trigger, so the leg adds no packet.
    fn controls_released_by_core(&mut self, agent: Uuid, registered: &[(Uuid, Uuid)]) {
        if !self
            .presences
            .get(&agent)
            .is_some_and(|avatar| !avatar.body.is_child() && !avatar.in_transit)
        {
            return;
        }
        // The host of every released item, resolved before the loop and not
        // inside it, and not through the group the registration recorded: 3532's
        // `GetInventorySelf()` is the script's own host row, and the host a part
        // has *now* is not the group 6468 named. A delink wraps that same part in
        // a new group (`SceneObjectGroup.cs` 4630 at Pin10) and a link under
        // another root replaces the group (4467-4469), so the recorded UUID can
        // resolve to a group the part has left and the walk then finds nothing for
        // the item and this leg skips it — the state the review's FIX names, and
        // the one the holder loop's root-only skip above is *not* about: that skip
        // guards the strip at 6566-6567, a different operation over the grants of
        // the part the registration named, and the FIX leaves it as it is.
        //
        // The pin never resolves this way at all. `ProcessPermsEnds` answers
        // `m_Apis.TryGetValue(req.ItemId, …)` (`PhloxExecutionScheduler.cs` 2661)
        // out of the engine's map of loaded instances, which holds no group, and
        // the instance reads its own host's inventory (3532, over `m_host`). The
        // group walk is therefore the fast path and not the answer: it is bounded
        // by the linkset, it answers every row of the recording, and the ids it
        // cannot answer go to one walk over the region for all of them at once
        // rather than one per id, because the pin's own resolution is a hash
        // lookup and costs nothing per item.
        let mut hosts: HashMap<Uuid, u32> = HashMap::new();
        let mut elsewhere: Vec<Uuid> = Vec::new();
        for (item, object) in registered {
            match self.objects.part_holding_item(*object, *item) {
                Some(local_id) => {
                    hosts.insert(*item, local_id);
                }
                None => elsewhere.push(*item),
            }
        }
        if !elsewhere.is_empty() {
            let (found, population) = self
                .objects
                .parts_holding_items(&elsewhere, crate::objects::MAX_REGION_OBJECTS as usize);
            if let Some(population) = population {
                ferroan_diag::refuse(
                    ferroan_diag::REGION_RELEASE_HOST_WALKS,
                    ferroan_diag::Kind::Hard,
                    crate::objects::MAX_REGION_OBJECTS,
                    population,
                    "region",
                );
            }
            for (item, local_id) in found {
                hosts.entry(item).or_insert(local_id);
            }
        }
        for (item, _object) in registered {
            // 3532: the script's own host row, whichever of the two resolutions
            // above answered it and whatever group the part belongs to now.
            let Some(local_id) = hosts.get(item).copied() else {
                continue;
            };
            // 3533: only the permission holder's grant ends, so a strip that
            // reached zero and took the granter with it (951-952) leaves this leg
            // nothing to do.
            if self
                .objects
                .part_item_grant(local_id, *item)
                .is_none_or(|(granter, _)| granter != agent)
            {
                continue;
            }
            // 3535-3536: no record, nothing to forget.
            if !self.control_records.contains_key(item) {
                continue;
            }
            // 3538-3539: taken again since the release.
            if self
                .presences
                .get(&agent)
                .is_some_and(|avatar| avatar.controls.has_script_controls(*item))
            {
                continue;
            }
            // 3540-3541: `SlConst.PERMISSION_TAKE_CONTROLS |
            // SlConst.PERMISSION_CONTROL_CAMERA`, the two bits
            // `SCRIPT_PERMISSIONS_TO_REMOVE` already names.
            self.end_permissions(local_id, *item, SCRIPT_PERMISSIONS_TO_REMOVE);
        }
    }
}
