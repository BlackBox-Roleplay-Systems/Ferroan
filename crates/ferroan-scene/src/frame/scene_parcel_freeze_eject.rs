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
//   Source/OpenSim.Region.Framework/Scenes/GodController.cs
//   Source/OpenSim.Region.Framework/Scenes/ScenePresence.cs
//   Source/OpenSim.Region.CoreModules/World/Permissions/PermissionsModule.cs
//   Source/OpenSim.Framework/LandData.cs
//   OpenSim-NGC/OpenSim-Tranquillity @ 7dbaf74dd6d4c520d31875b7e37a31fade29323a
// Ferroan changes: Copyright (c) 2026 Ferroan contributors,
// SPDX-License-Identifier: MIT

//! The parcel freeze and the eject (Q658a): the region's post into the frame's
//! inbound queue, and the frame's apply behind it — `TerrainFrame::parcel_freeze`,
//! `TerrainFrame::parcel_eject`, `Scene::apply_parcel_freeze`,
//! `Scene::apply_parcel_eject` and `Scene::freeze_due`.
//!
//! This file exists while `frame.rs` is being split (Q795c moves the
//! `impl Scene` banner groups into `frame/scene_<area>.rs`): the row's new
//! scene methods land here and `frame.rs` carries only the `mod` line, per
//! the busy-file rule the dispatcher set for this item. The port is of
//! `LandManagementModule.ClientOnParcelFreezeUser` (2553-2585),
//! `OnEndParcelFrozen` (2586-2593) and `ClientOnParcelEjectUser` (2595-2629);
//! the destination walk is `Scene.GetNearestAllowedPosition` (6161-6201), which
//! [`Scene::get_nearest_allowed_position`] already carries for Q653 and which
//! this row's eject calls with the target's own parcel excluded.
//!
//! The pin's timer is a `System.Threading.Timer` on the thread pool (2573), so
//! it fires between frames and outlives the presence it names (2551). D39 puts
//! the frame loop on its own thread, so the deadline rides the presence and
//! [`Scene::freeze_due`] drains it from the tick, the shape
//! `AppearanceTiming` and `nav_poll_due` already take.

use super::*;
use crate::parcels::Parcel;
use crate::parcels::ParcelMap;

/// The delay 2573 hands the timer, in milliseconds. The fixture records the
/// same number as `freezeDelayMs` and the replay compares the two, so a change
/// to this constant reddens there rather than in a viewer;
/// `freeze-the-pin-s-own-timer-fires-at-thirty-seconds` is the pin's own
/// witness that the timer runs at all — the oracle arms it, reads the avatar
/// still frozen twenty seconds in, and reads the timer's entry gone inside the
/// wait that follows, which bounds the release between those two readings
/// without measuring it. The thirty seconds is 2573's number, and the replay's
/// second reading takes it from there. `pub(super)` for that comparison.
pub(super) const FREEZE_MILLIS: u64 = 30_000;

/// 2562's threshold on `GodController.UserLevel` (`GodController.cs`
/// 258-262). The same number the parcel's grid-administrator paths read, but
/// with no `allow_grid_gods` in front of it: the pin's test here is the
/// account level alone, so a level 200 account is refused on a region that
/// allows no grid gods, and a level 0 estate owner is frozen on one that
/// configures them.
pub(crate) const GOD_USER_LEVEL: i32 = 200;

/// 2570's alert to the target. The pin spells two spaces after the period and
/// the constant keeps them; the fixture records the text as the pin sends it.
const FROZEN_TAIL: &str =
    " has frozen you for 30 seconds.  You cannot move or interact with the world.";
/// 2571's alert to the caller.
const FROZEN_CALLER: &str = "Avatar Frozen.";
/// 2579's alert to the target.
const UNFROZEN_TAIL: &str = " has unfrozen you.";
/// 2580's alert to the caller.
const UNFROZEN_CALLER: &str = "Avatar Unfrozen.";
/// 2592's alert from the end of the timer. The pin sends it through
/// `SendAgentAlertMessage` with the modal flag false, where the five above go
/// through `SendAlertMessage`; the fixture records the two channels apart.
const FREEZE_WORN_OFF: &str = "The freeze has worn off; you may go about your business.";
/// 2615's alert to the target, which the pin spells as a head followed by the
/// caller's two name parts — the one of the six whose name comes last, so it is
/// the one constant here that is not a tail. No trailing period, as the pin
/// writes it.
const EJECT_HEAD: &str = "You have been ejected by ";
/// 2616's alert to the caller.
const EJECT_CALLER: &str = "Avatar Ejected.";

impl TerrainFrame {
    /// `FreezeUser` (Q658a). One inbound slot, no answer: the pin's handler
    /// answers with no packet on every refusal — the two presence gates
    /// (2556-2559), the power gate (2565-2566), and the god-level gate, whose
    /// false skips the whole body (2562) — and the two alerts it does send are
    /// the frame's.
    pub fn parcel_freeze(&self, agent: Uuid, flags: u32, target: Uuid) -> Result<(), TerrainError> {
        self.push(Inbound::ParcelFreeze {
            agent,
            flags,
            target,
        })
    }

    /// `EjectUser` (Q658a). One inbound slot, no answer, for the same reason.
    pub fn parcel_eject(&self, agent: Uuid, flags: u32, target: Uuid) -> Result<(), TerrainError> {
        self.push(Inbound::ParcelEject {
            agent,
            flags,
            target,
        })
    }
}

impl Scene {
    /// `ClientOnParcelFreezeUser` (2553-2585).
    ///
    /// The order is the pin's: the target's presence (2556-2557), the caller's
    /// (2558-2559), the god-level gate (2562), the parcel under the target and
    /// the parcel power (2564-2566), then the lowest bit's branch (2567). A
    /// refusal at any of the four sends nothing and changes nothing.
    ///
    /// The gate at 2562 reads `targetAvatar.GodController.UserLevel` and
    /// nothing else: the account level login stores on the presence
    /// (`ScenePresence.cs` 1208-1218), 0 when the account is missing, and not
    /// a config fold. [`Scene::is_god_mode`] is the other number — the
    /// `m_godlevel >= 200` the region installs from `StaffGate::is_god_mode`
    /// for the god mark at 2398 — and the two part company in both directions
    /// across the fixture's two cases, each on its own section: the
    /// estate-owner case installs `region_owner_is_god` and `implicit_gods`,
    /// which make an agent at account level 0 a god for 2398 while 2562
    /// freezes them, and the grid-god case keeps the shipped `[Permissions]`
    /// section, which carries neither mode key, so `is_god_mode` answers false
    /// for a level-200 grid god there and 2562 refuses them on the level alone
    /// — a gate that read the fold instead would freeze them. The fixture
    /// records the pair, `freeze-a-god-target-is-refused` and
    /// `freeze-an-estate-owner-target-is-frozen`.
    ///
    /// The pin's `land` can be null when no parcel covers the target, and
    /// `GenericParcelOwnerPermission` dereferences it without a test
    /// (`PermissionsModule.cs` 1140), so the pin throws there. Ferroan
    /// refuses instead: a packet handler that throws takes the circuit's thread
    /// with it, and no viewer depends on the difference. The refusal is the
    /// same shape as the power refusal at 2565-2566 and sends nothing either.
    /// docs/found/Q658a.md records it.
    pub(super) fn apply_parcel_freeze(
        &mut self,
        agent: Uuid,
        flags: u32,
        target: Uuid,
        now: Instant,
    ) {
        // 2556-2559: both presences. A departure removes the presence and the
        // viewer together, so a target that already left and a caller whose
        // circuit went are the same missing entry.
        if !self.presences.contains_key(&target) || !self.presences.contains_key(&agent) {
            return;
        }
        // 2562: the god-level gate. `GodController.UserLevel` is the account
        // level the presence was built with, and the region's cache is where
        // that level lives, so the test is the number alone: neither
        // `m_godlevel` (`Scene::is_god_mode`) nor `Permissions.IsAdministrator`
        // folds into it, and a level nobody fetched reads as the 0 a missing
        // account stores (`ScenePresence.cs` 1214-1217).
        if self.user_level(target).unwrap_or(0) >= GOD_USER_LEVEL {
            return;
        }
        let (position, caller) = {
            let Some(avatar) = self.presences.get(&target) else {
                return;
            };
            // 2564 reads `AbsolutePosition`, whose getter answers the pose
            // (ScenePresence.cs 788-795, mirrored in `motion.rs`).
            let position = avatar.pose.position;
            // 2570 and 2579 name the caller, which is the caller's own presence
            // and not the target's. [`Scene::presence_name_parts`] answers the
            // presence at the id it is handed, so it reads the caller's own
            // `Avatar` here: passing the target's would put an NPC target's seat
            // name where the caller's belongs. The frame drops a send to a
            // presence with no viewer, so no recorded case reaches the
            // difference and the fixture carries no NPC target either way.
            let Some(caller) = self.presences.get(&agent) else {
                return;
            };
            let (first, last) = self.presence_name_parts(agent, caller);
            (position, format!("{first} {last}"))
        };
        // 2564: `GetLandObject` truncates, the form `ParcelMap::at_metres` is.
        let Some(map) = self.parcels.clone() else {
            return;
        };
        let Some(parcel) = map.at_metres(position[0], position[1]) else {
            return;
        };
        // 2565-2566: `CanEditParcelProperties` with `LandEjectAndFreeze` and
        // `allowManager` true. The pin ignores that argument (TB233), as
        // `crate::parcels::edit::can_edit` records, and the call passes it the
        // same way.
        if !self.parcel_power(
            agent,
            &map,
            parcel,
            crate::parcels::edit::powers::LAND_EJECT_AND_FREEZE,
        ) {
            return;
        }
        if flags & 1 == 0 {
            // 2567's freeze branch. 2569 takes movement away and 2572-2574
            // starts the deadline; the two alerts run between them at the pin
            // and here run after both, which no reader can see — the deadline
            // is not observable until the tick drains it.
            if let Some(avatar) = self.presences.get_mut(&target) {
                avatar.body.set_allow_movement(false);
                avatar.frozen_until = Some(now + std::time::Duration::from_millis(FREEZE_MILLIS));
            }
            self.send(
                &target,
                AvatarPacket::Alert(format!("{caller}{FROZEN_TAIL}")),
            );
            self.send(&agent, AvatarPacket::Alert(FROZEN_CALLER.to_owned()));
        } else {
            // 2577's unfreeze branch. The pin alerts whether or not a timer was
            // running (2581-2582 removes one only if the key was there), and
            // `unfreeze-with-no-timer-running` records exactly that.
            if let Some(avatar) = self.presences.get_mut(&target) {
                avatar.body.set_allow_movement(true);
                avatar.frozen_until = None;
            }
            self.send(
                &target,
                AvatarPacket::Alert(format!("{caller}{UNFROZEN_TAIL}")),
            );
            self.send(&agent, AvatarPacket::Alert(UNFROZEN_CALLER.to_owned()));
        }
    }

    /// `ClientOnParcelEjectUser` (2595-2629).
    ///
    /// The order is the pin's: both presences in one test (2598-2600), the
    /// target's administratorship (2603), the parcel under the target and the
    /// power that admits the caller (2607-2610), the walk (2612), the move
    /// (2614), the two alerts (2615-2616) and the ban (2618-2628).
    ///
    /// 2608-2609 admits the caller on the parcel power **or** on its own
    /// administratorship, and the second disjunct is dead: `GenericParcelOwnerPermission`
    /// answers true for an administrator at `PermissionsModule.cs` 1149-1150,
    /// so `!CanEditParcelProperties(...)` already implies
    /// `!IsAdministrator(client.AgentId)`. The port keeps both halves as the
    /// pin writes them and the fixture records the pair on every case — no case
    /// answers `canEdit` false with `isAdministratorCaller` true — so the
    /// disjunct stays evidence rather than assertion.
    /// docs/found/Q658a.md records it.
    pub(super) fn apply_parcel_eject(
        &mut self,
        agent: Uuid,
        flags: u32,
        target: Uuid,
        map: Option<&Heightmap>,
    ) {
        // 2598-2600: both presences, as the freeze reads them.
        if !self.presences.contains_key(&target) || !self.presences.contains_key(&agent) {
            return;
        }
        // 2602-2604: `Permissions.IsAdministrator(target)`. The pin's comment
        // above it says "estate managers or gods", and the test is the
        // administrator rule alone — an estate manager is not refused here, and
        // the fixture carries no case that is one.
        if self.is_administrator(target) {
            return;
        }
        let Some(parcels) = self.parcels.clone() else {
            return;
        };
        let Some(position) = self
            .presences
            .get(&target)
            .map(|avatar| avatar.pose.position)
        else {
            return;
        };
        // 2607: the parcel under the target. A position under no parcel leaves
        // `land` null and 2608 throws at the pin, as it does in the freeze.
        let Some(parcel) = parcels.at_metres(position[0], position[1]) else {
            return;
        };
        let local_id = parcel.local_id;
        // 2608-2610: the parcel power, or the caller's own administratorship.
        let allowed = self.parcel_power(
            agent,
            &parcels,
            parcel,
            crate::parcels::edit::powers::LAND_EJECT_AND_FREEZE,
        );
        if !allowed && !self.is_administrator(agent) {
            return;
        }
        // 2612: the walk, with the parcel the target stands on excluded — the
        // argument Q653's caller passes null. The point it answers (6168-6176)
        // is the walk's own, and no case here takes the reverse-velocity road
        // at 6170-6174 differently from the centre fallback at 6176.
        let pos = self.get_nearest_allowed_position(target, map, Some(local_id));
        // 2614: `TeleportOnEject` (ScenePresence.cs 1893-1906).
        if let Some(avatar) = self.presences.get_mut(&target) {
            // 1894-1895: `IsSitting` (1020) and `StandUp(false)`. The pin's
            // `addPhys` false is the argument Ferroan's `Body::stand_up` does
            // not take; it adds no actor, and Q653's forced move already calls
            // the same one method for the same question.
            if avatar.body.is_sitting() {
                avatar.body.stand_up();
            }
            // 1898's `EndCarry` and 1900-1905's actor round trip have no
            // counterpart: Ferroan keeps no carried set on the presence and the
            // pose is the actor's read, so the position write below is the whole
            // of 1903. docs/found/Q658a.md records both. The round trip's other
            // half is the jump press, and this is where it stands in for one
            // (Q981): 1901 takes the actor away and 1905 builds a fresh one,
            // whose `_jumpLatched` starts false, so a press reported before the
            // eject belonged to the actor 1901 removed.
            avatar.body.drop_jump_press();
            avatar.pose.position = pos;
        }
        // 1906: `SendTerseUpdateToAllClients`. `update_presences` runs the
        // same broadcast every tick and sends when the stored
        // values are due, so the move reaches the viewers on the next tick
        // rather than inside this call — the deferral Q653's forced position
        // already takes.
        let caller = {
            // 2615 names `parcelManager` and not the target, so this reads the
            // caller's own presence, as the freeze above does.
            let Some(caller) = self.presences.get(&agent) else {
                return;
            };
            let (first, last) = self.presence_name_parts(agent, caller);
            format!("{first} {last}")
        };
        // 2615-2616: the two alerts, after the move as the pin orders them.
        self.send(
            &target,
            AvatarPacket::Alert(format!("{EJECT_HEAD}{caller}")),
        );
        self.send(&agent, AvatarPacket::Alert(EJECT_CALLER.to_owned()));
        // 2618-2628: the lowest bit bans the target — from the parcel 2607
        // resolved, the one it stood on and was moved out of, not the
        // destination. `Expires = 0` is the pin's "Perm" (2624), which
        // `list_replies` keeps as a never-expiring row.
        if flags & 1 != 0 {
            let mut updated = parcel.clone();
            // The pin's `Add` runs on the list the property hands back
            // (`LandData.cs` 574-584 is a getter and a setter over one field),
            // so it fires no `TriggerLandObjectUpdated` and nothing stores the
            // row: the ban lives as long as the region's land objects and no
            // longer, and a restart reads the parcel back without it. Ferroan
            // replaces the map and queues no store, so it loses the row the
            // same way.
            //
            // Ferroan's guard, not the pin's (Q658a,
            // `region.parcel-access-eject`): 2618-2627 appends one row per
            // packet with no flags-equality find and no replace, so a parcel
            // grows by one row for every eject with the lowest bit set and
            // nothing on the path counts the list. Past `MAX_PARCEL_ACCESS` the
            // ban stores nothing and the move and both alerts above stand —
            // 2614-2616 run before the ban at the pin, so the refusal lands on
            // the quantity the packet's gates already decide and holds nothing
            // else. The cap does not reap first, unlike
            // `region.parcel-access-update`: reaching it here takes 65,536
            // power-gated packets against one parcel, by which point every
            // writer of that parcel is at its room. `docs/limits/`'s row and
            // `docs/found/Q658a.md` carry the detail.
            let room =
                crate::parcels::access::MAX_PARCEL_ACCESS.saturating_sub(updated.access.len());
            if room == 0 {
                ferroan_diag::refuse(
                    ferroan_diag::REGION_PARCEL_ACCESS_EJECT,
                    ferroan_diag::Kind::Hard,
                    crate::parcels::access::MAX_PARCEL_ACCESS as u64,
                    (updated.access.len() + 1) as u64,
                    "land",
                );
            } else {
                updated.access.push(crate::parcels::LandAccess {
                    agent: target,
                    flags: crate::parcels::access::BAN,
                    expires: 0,
                });
                if let Some(next) = parcels.replaced(local_id, updated) {
                    self.parcels = Some(Arc::new(next));
                }
            }
        }
    }

    /// `OnEndParcelFrozen` (2586-2593) and the drop the row asks for when the
    /// frozen avatar is no longer where the freeze was applied.
    ///
    /// The pin's timer is on the thread pool and its dictionary is
    /// module-level, so it fires between frames, survives the presence and
    /// fires again on an avatar that has logged out, sat or crossed. This leg
    /// runs on the frame thread at the first tick past the deadline, the shape
    /// `appearance_due` and `nav_poll_due` take, and it drops a deadline whose
    /// avatar has sat (`Body::is_sitting`, the pin's `IsSitting` at 1020) or
    /// gone to another region (`Body::child_agent`) **without** the release
    /// alert: there is no client to alert, and an avatar that comes back is not
    /// the avatar the freeze named. docs/found/Q658a.md records the divergence.
    pub(super) fn freeze_due(&mut self, now: Instant) {
        let mut worn = Vec::new();
        for (agent, avatar) in &mut self.presences {
            let Some(until) = avatar.frozen_until else {
                continue;
            };
            if now < until {
                continue;
            }
            // 2589-2591: the timer goes, movement comes back. Both happen on
            // the two legs below, so an avatar that sat or crossed releases
            // here too and leaves no timer behind — the row's own words.
            avatar.frozen_until = None;
            avatar.body.set_allow_movement(true);
            // The divergence: 2592's alert follows the pin's timer wherever it
            // fires, so an avatar that sat or crossed still gets it, on a
            // presence that may no longer be the one the freeze named. Ferroan
            // drops those two silently — a seated avatar has no movement the
            // alert would release, a child agent is in another region and its
            // viewer is not this circuit's — and `docs/found/Q658a.md`
            // records it.
            if avatar.body.is_sitting() || avatar.body.child_agent() {
                continue;
            }
            worn.push(*agent);
        }
        // 2592: the release alert, one per avatar the deadline reached. The
        // sends run after the loop because the loop holds the presence map.
        for agent in worn {
            self.send(&agent, AvatarPacket::AgentAlert(FREEZE_WORN_OFF.to_owned()));
        }
    }

    /// `CanEditParcelProperties` (PermissionsModule.cs 1405-1411) for the one
    /// parcel this row's two handlers ask about: `LandEjectAndFreeze`, with the
    /// `allowManager` argument the pin ignores (TB233) passed as `true` because
    /// 2565 and 2608 pass it.
    ///
    /// The fold is the one `apply_parcel_clean_time` builds, over the same
    /// [`EditContext`]: the caller's group powers, its two administrator folds,
    /// the estate's three flags and the parcel's own cells. `pub(super)` for the
    /// replay, which reads the pin's own answer to the same question (294-296)
    /// before the drive and compares it against this one.
    pub(super) fn parcel_power(
        &self,
        agent: Uuid,
        map: &ParcelMap,
        parcel: &Parcel,
        power: u64,
    ) -> bool {
        let groups = self.login_groups(agent);
        let (administrator, estate_staff, estate, resell) = self.edit_answers(map, agent);
        let local_id = parcel.local_id;
        crate::parcels::edit::can_edit_parcel_properties(
            &crate::parcels::edit::EditContext {
                agent,
                memberships: &|group| groups.get(&group).copied(),
                administrator,
                permissions: self.permission_mode,
                estate_staff,
                allow_land_resell: resell,
                tax_free: estate.tax_free,
                deny_minors: estate.deny_minors,
                deny_anonymous: estate.deny_anonymous,
                contains: &|x, y| map.contains_point(local_id, x, y),
            },
            parcel,
            power,
            true,
        )
    }
}
