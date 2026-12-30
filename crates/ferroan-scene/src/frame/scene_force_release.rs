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
//! The body runs in the pin's order, and three of its legs have no Ferroan
//! counterpart, each recorded in [docs/found/Q475.md](../../../../docs/found/Q475.md)
//! by the row that left them:
//!
//! * the `physActor_OnPhysicsRequestingCameraData` unsubscribe at 6555-6556 —
//!   Ferroan's physics camera path reads no per-registration hook;
//! * `EventManager.TriggerScriptControlsReleased` at 6569-6570 — the engine-side
//!   listener has no home until the core-release lifecycle row;
//! * `ExperienceHoldsSeat()` at 6575 — Ferroan has no `ExperienceModule`, which
//!   is the pin's own third clause (3624-3626) and so answers `false` for every
//!   sitter here, leaving the guard as the pin's first term alone.
//!
//! The stand-up at 6574-6575 is the one leg the recording cannot drive: its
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
//! permission clear can unregister one.
//!
//! No cap and no new limit id. The bound on the work is the presence's own
//! registration dictionary, whose ceiling Q475's header states, and the bound on
//! the permission clear is the group's part count, which the frame already walks
//! for every other group write.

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
    /// cannot resolve or has removed and deduplicating the rest; `IgnoredControls`
    /// goes to zero and the dictionary empties (6559-6560); the viewer is told
    /// every control is released (6562); each holder's script items lose the
    /// take-control bit, but only the ones this presence granted
    /// (6566-6567); and an avatar sitting on an object stands up (6574-6575), a
    /// ground sitter keeping its seat — the guard being `IsSatOnObject` (1019)
    /// and not `IsSitting` (1020), read across both of Ferroan's seat records
    /// the way `scene_un_sit` reads the same `ParentID`.
    ///
    /// A presence the frame does not hold returns without doing anything. The
    /// pin's handler is a method on the presence, so it cannot be reached for one
    /// that is gone, and the circuit's own `SceneAgent` null check
    /// (`LLClientView.cs` 12444) is the sibling row's.
    pub(super) fn force_script_control_release(&mut self, agent: Uuid) {
        // 6546-6558: `m_scene.GetSceneObjectGroup(c.objectID)` answers null for a
        // group the scene does not hold and `IsDeleted` for one it has removed,
        // and [`StoredScene::local_of_uuid`] answers `None` for both, so the two
        // skip legs are the one `else` here. The dedupe is the pin's
        // `!holders.Contains(sog)` over the group reference, on the group's local
        // id, which names the same object. The borrow of the presence ends with
        // this block, so the writes below can take it mutably.
        let holders: Vec<u32> = match self.presences.get(&agent) {
            Some(avatar) => {
                let mut holders: Vec<u32> = Vec::new();
                for (_, held) in avatar.controls.registrations() {
                    let Some(root) = self.objects.local_of_uuid(held.object_id) else {
                        continue;
                    };
                    if !holders.contains(&root) {
                        holders.push(root);
                    }
                }
                holders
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
        // the trigger Ferroan has no counterpart for; the answer is dropped and
        // the dictionary is empty either way.
        avatar.controls.ignored_controls = CONTROL_ZERO;
        avatar.controls.take_all();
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
        // 6569-6570: `TriggerScriptControlsReleased` has no counterpart (Q475).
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
            // The door the seat came from: each releases its own record, and the
            // other's would leave the seat reference bound.
            if viewer {
                self.clear_seat(agent);
            } else {
                self.stand_up_presence(agent);
            }
        }
    }
}
