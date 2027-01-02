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
// Ported to Rust for Ferroan from
//   Source/Phlox.ScriptEngine/LSLSystemAPI.cs
//     (the six bodies 11865-11871 `osGetHealth`, 13277-13290 `osCauseDamage`,
//      13293-13300 `osCauseHealing`, 13306-13319 `osSetHealth`,
//      13322-13328 `osSetHealRate` and 14109-14114 `osGetHealRate`, and the
//      `OsslCheck` they open with, 11748-11749)
//   Source/InWorldz.Phlox/Glue/SyscallShim.cs
//     (the six shims 7254-7259, 8402-8408, 8409-8414, 8415-8421, 8422-8427
//      and 8991-8996, and the two `RunAsync` routes among them)
//   Source/OpenSim.Region.Framework/Scenes/ScenePresence.cs
//     (`Health` 1029-1033, `HealRate` 1035-1052, `setHealthWithUpdate`
//      5799-5803 and the door `ApplyDamage` 5815-5855)
//   Source/Phlox.ScriptEngine/PhloxEngine.cs
//     (`OnAvatarDamage` 1871-1897, the `canWait` test at 1877 and the wait at
//      1888)
//   Source/OpenSim.Region.CoreModules/World/Land/LandObject.cs
//     (`LandData.Flags` and `ParcelFlags.AllowDamage`, 495 and 1020, the two
//      readers of the parcel's damage bit)
//   Source/OpenSim.Region.CoreModules/World/Land/LandManagementModule.cs
//     (`GetLandObject(float, float)` 972-975 and the three-argument form it
//      reaches, 1029-1042, the pin's nulls outside a parcel)
//   Source/OpenSim.Framework/LandData.cs
//     (`_flags`'s default mask 60-64 and the `Flags` property 410-420)
//   OpenSim-NGC/OpenSim-Tranquillity @ 7dbaf74dd6d4c520d31875b7e37a31fade29323a
// Ferroan changes: Copyright (c) 2026 Ferroan contributors,
// SPDX-License-Identifier: MIT

//! Q532 (P4.G18.3), health and damage for scripts: the six `os*` calls the
//! plan's health row names, and the one place the avatar's health is read and
//! written.
//!
//! The state is Q572's and this row adds none. [`crate::health::AvatarHealth`]
//! is the presence's health, its heal rate and the per-frame product the rate
//! forms, [`crate::health::set_health_with_update`] is the pin's
//! `ScenePresence.setHealthWithUpdate`, and the damage door —
//! [`crate::health::raise_damage`], `wait_for_damage_handlers`, `land_damage`,
//! behind Q474's `Scene::raise_damage_worn` — is `ScenePresence.ApplyDamage`
//! (`ScenePresence.cs` 5815-5855) as that row already ported it. The two rows
//! this one sits beside are Q474's ([`super::scene_damage_health`], the `ll*`
//! names) and Q533's (`frame.rs`, `osSetSpeed` and its siblings), and the split
//! is the pin's own: the three tables the shims name.
//!
//! The pin's bodies are the Phlox faces in `LSLSystemAPI.cs` — the recording
//! this row's oracle makes is the Phlox harness's — with the `OsslCheck` they
//! open with resolved through `Scene::scene_ossl_check`, the pin's
//! `OsslGate.Check` against the calling part's owner and script item and
//! [`ferroan_scripting::ossl_gate::NoWorld`], so a grant that reads a role or an
//! estate token fails closed as D229 records.
//!
//! # The two calls the pin defers, and what this row does with them
//!
//! `Shim_osCauseDamage` (`SyscallShim.cs` 8402-8408) and `Shim_osSetHealth`
//! (8415-8421) route through `RunAsync`, as Q474's `llDamage` and `llSetHealth`
//! do (7168-7175 and 6820-6826): the pin enqueues the body and the scheduler
//! drains it on a pool worker, so the thread that blocks in the door's bounded
//! `on_damage` wait (`ScenePresence.cs` 5827 through `PhloxEngine.cs` 1888)
//! is that worker and not the script thread, and the `canWait` test at 1877 reads
//! true. Ferroan's counterpart of that worker is the async lane's drain thread,
//! which is why Q474 gave those two calls the lane and split the door across two
//! frame requests.
//!
//! This row does **not** do that, and the difference is recorded rather than
//! hidden. Both calls are scene calls here, so the frame raises the door and the
//! caller it records is the script thread — the one thread `PhloxEngine.cs` 1877
//! skips the wait for — and the batch lands as it stands. A worn script's
//! `on_damage` handler is still posted and still runs, and its `llAdjustDamage`
//! still lands, but it lands **after** the batch it was meant to rewrite. The
//! faithful route needs two things this row cannot add without another item: a
//! lane marker on the `ossl` table carrying a float argument, which
//! `crates/ferroan-scripting/bindings_gen.rs` refuses over its table half
//! (`LANE_TABLES` names `ll` and `llcompat` and derives the LSL name by
//! prefixing `ll`, stale since Q474 added [`ferroan_scripting::LaneArg::Float`]
//! for the hand-registered `llDamage`) — its argument-kind half was stale the
//! same way and Q450f repaired it, `validate_lane` now admitting the six kinds
//! the wire carries and refusing a list alone — and a gate a lane worker can
//! read: the region's gate is a
//! thread-local (`crates/ferroan-scripting/src/executor.rs` 1833) the script
//! thread's `Command::Ossl` stores (`thread.rs` 1162, its handler 8385-8400),
//! and a drain worker never receives one — where the engine's own `ossl_check`
//! (`executor.rs` 1877-1885) lets every call through on a thread that has none,
//! so the threat level and permission line the pin runs first would be dropped
//! rather than deferred.
//! [`docs/found/Q532.md`](../../../../docs/found/Q532.md) records both.
//!
//! # What the pin leaves open at zero health
//!
//! `osCauseHealing` is the one call of the six with no floor. It writes
//! `Math.Min(100f, presence.Health + healing)` straight into the plain `Health`
//! field, so a negative healing drives the health below zero and nothing
//! notices: no door, no death test, no `TriggerAvatarKill`, and the client is
//! told a negative health. `Scene::scene_os_cause_healing` ports that as
//! written. Where the avatar then goes, and who is told, has no owner yet —
//! Q572's door owns death for the four calls that reach it and no row owns a
//! health the door never saw — and this row invents nothing for it.

use super::scene_damage_health::{HEALTH_UNRESOLVED, math_clamp};
use super::*;
use crate::health::{DamageBatch, DamageEntry, TYPE_GENERIC};

/// The pin's `ParcelFlags.AllowDamage`, the parcel bit `osCauseDamage` reads off
/// `World.GetLandData(m_host.GetWorldPosition())`'s `LandData.Flags`
/// (`LSLSystemAPI.cs` 13285-13287, `LandData.cs` 410-420). `ParcelFlags` is an
/// OpenMetaverse type and the pin's `Source/` tree carries no definition of it,
/// so the value is not readable off the reference and Q459's recording carries it
/// as a fixture line: `region-identity.txt` 3 records
/// `constant parcel-flags-allow-damage 32` from a parcel the harness set the bit
/// on (`tools/script-oracle/Sets/RegionIdentity.cs` 182-183).
const PARCEL_FLAG_ALLOW_DAMAGE: u32 = 32;

/// `osSetHealth`'s clamp, `Math.Clamp(health, 1f, 100f)` (`LSLSystemAPI.cs`
/// 13312). The low bound is **1** and not 0, which is this call's difference
/// from Q474's `llSetHealth` (20167, `Math.Clamp(…, 0f, 100f)`): setting 0 here
/// is a rise to 1 and fires no death, because the value never reaches the door's
/// dead test.
const SET_HEALTH_MIN: f32 = 1.0;
const SET_HEALTH_MAX: f32 = 100.0;

/// `osCauseHealing`'s only bound, `Math.Min(100f, presence.Health + healing)`
/// (`LSLSystemAPI.cs` 13299). .NET's two-argument float `Min` compares with `<`
/// and answers the second operand when the test is false, so a NaN heals to a
/// NaN and a negative infinity drives the health down without limit; only an
/// above-cap value is held.
const HEALING_MAX: f32 = 100.0;

impl Scene {
    /// `osGetHealth(string agent)` (`LSLSystemAPI.cs` 11865-11871): the gate at
    /// `OsslCheck(ThreatLevel.None, "osGetHealth")`, then an id the
    /// `UUID.TryParse` refuses or that is the zero id answers `-1f`, then
    /// `World.GetScenePresence(id)`, which answers `-1f` for an avatar the
    /// region does not hold, and the answer is the presence's `Health`.
    ///
    /// Two differences from Q474's `llGetHealth` (20124-20132, ported in
    /// [`super::scene_damage_health`]) are the pin's own and are ported as
    /// written: this body tests `id.IsZero()` and **not** `IsChildAgent`, so a
    /// child agent's health is this region's answer for it where `llGetHealth`
    /// answers `-1f`; and the parameter is declared `string`
    /// (`ossl-builtins.txt` 170) where `llGetHealth`'s is a `key`.
    pub(super) fn scene_os_get_health(&self, call: &SceneCall) -> SceneAnswer {
        if let Err(error) = self.scene_ossl_check(ThreatLevel::None, "osGetHealth", call) {
            return SceneAnswer::Failed(error.to_string().into());
        }
        let Some(id) = parse_avatar(call) else {
            return SceneAnswer::Value(SceneValue::Float(HEALTH_UNRESOLVED));
        };
        // 11868: `!UUID.TryParse(agent, out id) || id.IsZero()`. The `IsZero()`
        // half is ported as written and is unobservable: no presence sits at the
        // zero uuid, so the lookup below answers `HEALTH_UNRESOLVED` with this
        // branch removed. `docs/found/Q532.md`'s tenth bullet.
        if id.is_nil() {
            return SceneAnswer::Value(SceneValue::Float(HEALTH_UNRESOLVED));
        }
        // 11869-11870: the presence's own `Health` (1029-1033), a plain field
        // with no child test and no invulnerable test — a presence the door
        // refused still answers the value it holds.
        let health = self
            .presences
            .get(&id)
            .map_or(HEALTH_UNRESOLVED, |avatar| avatar.health.health());
        SceneAnswer::Value(SceneValue::Float(health))
    }

    /// `osGetHealRate(string avatar)` (`LSLSystemAPI.cs` 14109-14114): the gate
    /// at `OsslCheck(TlNone, "osGetHealRate")`, then an id the `UUID.TryParse`
    /// refuses answers `0f`, and the last line is
    /// `World?.GetScenePresence(id)?.HealRate ?? 0f` — the stored rate, not the
    /// per-frame product the setter forms beside it.
    ///
    /// The unresolved answer is `0` and not `-1`, where `osGetHealth` answers
    /// `-1f`: a heal rate of 0 is a legal stored value, so the pin cannot tell a
    /// rate it holds from an avatar it does not, and this ports that as written.
    /// No `IsZero()` test and no `IsChildAgent` test, unlike `osGetHealth`.
    pub(super) fn scene_os_get_heal_rate(&self, call: &SceneCall) -> SceneAnswer {
        if let Err(error) = self.scene_ossl_check(ThreatLevel::None, "osGetHealRate", call) {
            return SceneAnswer::Failed(error.to_string().into());
        }
        let Some(id) = parse_avatar(call) else {
            return SceneAnswer::Value(SceneValue::Float(0.0));
        };
        let rate = self
            .presences
            .get(&id)
            .map_or(0.0, |avatar| avatar.health.heal_rate());
        SceneAnswer::Value(SceneValue::Float(rate))
    }

    /// `osSetHealRate(string avatar, float healrate)`
    /// (`LSLSystemAPI.cs` 13322-13328): the gate at `OsslCheck(TlHigh,
    /// "osSetHealRate")`, then an id the `UUID.TryParse` refuses returns, then
    /// `World?.GetScenePresence(avatarId)` and, for a presence the region holds,
    /// `presence.HealRate = healrate`.
    ///
    /// The setter is `ScenePresence.HealRate`'s (`ScenePresence.cs` 1035-1052)
    /// and [`crate::health::AvatarHealth::set_heal_rate`] ports it: above 100
    /// stores the cap, at or below zero stores 0, otherwise the value, and then
    /// forms the per-frame product from the scene's frame time. A NaN stores NaN
    /// and multiplies into a NaN per-frame rate, which Q572 records as the
    /// field's own behaviour and not a bug this row repairs. No child test and
    /// no damage flag: the pin's body reads neither.
    pub(super) fn scene_os_set_heal_rate(&mut self, call: &SceneCall) -> SceneAnswer {
        if let Err(error) = self.scene_ossl_check(ThreatLevel::High, "osSetHealRate", call) {
            return SceneAnswer::Failed(error.to_string().into());
        }
        let gone = SceneAnswer::Value(SceneValue::Void);
        let Some(id) = parse_avatar(call) else {
            // 13325: the refusal returns before it touches the world.
            return gone;
        };
        let Some(rate) = call.args.floats.first() else {
            // The generated arm checked the marker's counts before the bridge
            // ran; a call without its float is a shape that check cannot
            // produce.
            return SceneAnswer::Failed("osSetHealRate arrived without its rate".into());
        };
        // 13326-13327: `World?.GetScenePresence(avatarId)`, and the write only
        // for a presence the region holds. The frame time is the pin's
        // `Scene.FrameTime` (1048), which this frame ticks at [`FRAME_TIME`];
        // `None` is the pin's null-scene branch (1049-1050) and stores the 0.05
        // [`crate::health::HEAL_RATE_PER_FRAME_DEFAULT`] carries.
        if let Some(avatar) = self.presences.get_mut(&id) {
            avatar.health.set_heal_rate(*rate, Some(FRAME_TIME));
        }
        gone
    }

    /// `osCauseHealing(string avatar, float healing)`
    /// (`LSLSystemAPI.cs` 13293-13300): the gate at `OsslCheck(TlHigh,
    /// "osCauseHealing")`, then an id the `UUID.TryParse` refuses returns, then
    /// `World?.GetScenePresence(avatarId)` answers null and returns, and the
    /// last line is `presence.setHealthWithUpdate(Math.Min(100f,
    /// presence.Health + healing))`.
    ///
    /// No child test, no damage flag of either kind and no door — so no
    /// `on_damage`, no `final_damage`, no death and no `TriggerAvatarKill` — and
    /// **no floor**: `Math.Min` holds the top only, so a negative healing drives
    /// the health below zero and the client is told the negative value. The
    /// module doc names what the pin leaves open there.
    pub(super) fn scene_os_cause_healing(&mut self, call: &SceneCall) -> SceneAnswer {
        if let Err(error) = self.scene_ossl_check(ThreatLevel::High, "osCauseHealing", call) {
            return SceneAnswer::Failed(error.to_string().into());
        }
        let gone = SceneAnswer::Value(SceneValue::Void);
        let Some(id) = parse_avatar(call) else {
            return gone;
        };
        let Some(healing) = call.args.floats.first() else {
            return SceneAnswer::Failed("osCauseHealing arrived without its healing".into());
        };
        let Some(avatar) = self.presences.get_mut(&id) else {
            // 13297-13298: `World?.GetScenePresence(avatarId)` answered null.
            return gone;
        };
        // 13299: `Math.Min(100f, presence.Health + healing)`, then the pin's
        // `setHealthWithUpdate`, which writes the field and tells the client
        // (`ScenePresence.cs` 5799-5803).
        let wanted = math_min(HEALING_MAX, avatar.health.health() + *healing);
        let health = crate::health::set_health_with_update(&mut avatar.health, wanted);
        self.send(&id, AvatarPacket::Health(health));
        gone
    }

    /// `osCauseDamage(string avatar, float damage)`
    /// (`LSLSystemAPI.cs` 13277-13290): the gate at `OsslCheck(TlHigh,
    /// "osCauseDamage")`, then a null world, a null host or an id the
    /// `UUID.TryParse` refuses all return, then an avatar the region does not
    /// hold or holds as a child agent, then the two damage flags — the parcel's
    /// `ParcelFlags.AllowDamage` at the host's world position **or** the region's
    /// `RegionSettings.AllowDamage`, either one admitting — and finally
    /// `presence.ApplyDamage(m_host.UUID, m_host.OwnerID, m_host.LocalId,
    /// damage, DamageEntry.TYPE_GENERIC, true)` inside a try whose catch logs.
    ///
    /// The damage crosses unclamped: the pin hands the door the script's own
    /// float and the clamp is the door's, on the health and not on the amount,
    /// so a negative amount heals through the door and a NaN leaves the health
    /// NaN. The parcel test is the pin's `||` and not the region's alone, which
    /// is this call's difference from Q474's `llDamage` (21741, the region's flag
    /// only) — a parcel that carries the bit admits the call in a region whose
    /// setting is off.
    ///
    /// A host the store no longer holds is this row's answer for the pin's null
    /// host: the pin's `m_host` is a live part whose script stops with it, so the
    /// two cannot be told apart from here and both do nothing.
    pub(super) fn scene_os_cause_damage(&mut self, call: &SceneCall) -> SceneAnswer {
        // Stopping the script on a refusal is Ferroan's choice and not the pin's
        // for this call: `Shim_osCauseDamage` (`SyscallShim.cs` 8402-8408) defers
        // the body through `RunAsync`, so the gate's `VMException` is thrown on a
        // pool worker, where `RunAsync`'s `try/finally` (1099-1105) completes the
        // syscall anyway and `DrainAsyncQueue`'s catch
        // (`PhloxExecutionScheduler.cs` 3509-3512) logs it and drops it. The
        // script keeps running in the pin and stops here. `docs/found/Q532.md`'s
        // second bullet records the mismatch and what closing it owes.
        if let Err(error) = self.scene_ossl_check(ThreatLevel::High, "osCauseDamage", call) {
            return SceneAnswer::Failed(error.to_string().into());
        }
        let gone = SceneAnswer::Value(SceneValue::Void);
        let Some(id) = parse_avatar(call) else {
            return gone;
        };
        let Some(local_id) = self.scene_owner_local(&call.owner) else {
            // 13280: `m_host == null`.
            return gone;
        };
        // 13281-13282: the presence, then the child test.
        let Some(child) = self
            .presences
            .get(&id)
            .map(|avatar| avatar.body.child_agent())
        else {
            return gone;
        };
        if child {
            return gone;
        }
        let Some((source, owner)) =
            self.with_target(local_id, |target| (target.part.uuid, target.part.owner_id))
        else {
            return gone;
        };
        // 13285-13287: the parcel's bit at the host's world position, then the
        // region's setting. A part the store holds but cannot pose — one it
        // hides — reads as no land data, which is the pin's null `GetLandData`
        // answer, and the region's own setting decides.
        let parcel_allows = self
            .objects
            .part_pose(local_id)
            .is_some_and(|pose| self.parcel_allows_damage(pose.world_position));
        if !parcel_allows && !self.allow_damage {
            return gone;
        }
        let Some(damage) = call.args.floats.first() else {
            return SceneAnswer::Failed("osCauseDamage arrived without its damage".into());
        };
        // 13288: the one-entry batch the pin's single-entry `ApplyDamage`
        // overload builds (`ScenePresence.cs` 5813-5814), through the door Q474
        // split. The caller recorded is the script thread the scene call was
        // raised on, which is the thread `PhloxEngine.cs` 1877 skips the wait
        // for; the module doc records what follows from that.
        let batch = DamageBatch::new(vec![DamageEntry::new(
            source,
            owner,
            local_id,
            *damage,
            TYPE_GENERIC,
        )]);
        let caller = self.damage_caller();
        if let Some(wait) = self.raise_damage_worn(id, batch, true, caller) {
            // Unreachable for the caller above, which owes no wait; landing
            // what came back is cheaper than dropping an unlanded batch.
            self.land_damage_worn(wait);
        }
        gone
    }

    /// `osSetHealth(string avatar, float health)`
    /// (`LSLSystemAPI.cs` 13306-13319): the gate at `OsslCheck(TlHigh,
    /// "osSetHealth")`, then a null world, a null host or an id the
    /// `UUID.TryParse` refuses all return, then an avatar the region does not
    /// hold or holds as a child agent, then `health = Math.Clamp(health, 1f,
    /// 100f)`, and then the split — a value **below** the presence's current
    /// health goes through `presence.ApplyDamage(m_host.UUID, m_host.OwnerID,
    /// m_host.LocalId, presence.Health - health, DamageEntry.TYPE_GENERIC, true)`
    /// inside a try whose catch logs, and a value at or above it goes through
    /// `presence.setHealthWithUpdate(health)`.
    ///
    /// Three differences from Q474's `llSetHealth` (20157-20171) are the pin's
    /// own and are ported as written: the clamp's low bound is **1** and not 0,
    /// so setting 0 is a rise to 1 and fires no death; there is **no damage
    /// flag** test of either kind, so a region with `AllowDamage` off still takes
    /// the write; and the rise half tells the client and fires no door, where
    /// `llSetHealth` raises a negative-amount batch through it whatever the
    /// direction.
    pub(super) fn scene_os_set_health(&mut self, call: &SceneCall) -> SceneAnswer {
        // The same mismatch as `scene_os_cause_damage`, for the same reason:
        // `Shim_osSetHealth` (`SyscallShim.cs` 8415-8421) defers the body through
        // `RunAsync`, so the pin's refusal is logged on a pool worker and the
        // script runs on. That comment records the citations; this row stops the
        // script for all six and `docs/found/Q532.md`'s second bullet records it.
        if let Err(error) = self.scene_ossl_check(ThreatLevel::High, "osSetHealth", call) {
            return SceneAnswer::Failed(error.to_string().into());
        }
        let gone = SceneAnswer::Value(SceneValue::Void);
        let Some(id) = parse_avatar(call) else {
            return gone;
        };
        let Some(local_id) = self.scene_owner_local(&call.owner) else {
            // 13309: `m_host == null`.
            return gone;
        };
        // 13310-13311: the presence, then the child test.
        let Some((child, current)) = self
            .presences
            .get(&id)
            .map(|avatar| (avatar.body.child_agent(), avatar.health.health()))
        else {
            return gone;
        };
        if child {
            return gone;
        }
        let Some(wanted) = call.args.floats.first() else {
            return SceneAnswer::Failed("osSetHealth arrived without its health".into());
        };
        // 13312: `Math.Clamp(health, 1f, 100f)`, .NET's float overload — a NaN
        // compares false against both bounds and passes through.
        let wanted = math_clamp(*wanted, SET_HEALTH_MIN, SET_HEALTH_MAX);
        if wanted < current {
            // 13313-13315: the fall is a damage through the one door, and the
            // amount the pin names is the difference.
            let Some((source, owner)) =
                self.with_target(local_id, |target| (target.part.uuid, target.part.owner_id))
            else {
                return gone;
            };
            let batch = DamageBatch::new(vec![DamageEntry::new(
                source,
                owner,
                local_id,
                current - wanted,
                TYPE_GENERIC,
            )]);
            let caller = self.damage_caller();
            if let Some(wait) = self.raise_damage_worn(id, batch, true, caller) {
                self.land_damage_worn(wait);
            }
            return gone;
        }
        // 13318: the rise or the hold, `setHealthWithUpdate` — the field and the
        // client, and no door.
        let Some(avatar) = self.presences.get_mut(&id) else {
            return gone;
        };
        let health = crate::health::set_health_with_update(&mut avatar.health, wanted);
        self.send(&id, AvatarPacket::Health(health));
        gone
    }

    /// The two damage flags `osCauseDamage` admits on (13285-13287), the parcel
    /// half: the parcel at a world position and its `AllowDamage` bit.
    ///
    /// The pin's `World.GetLandData(position)` (`Scene.cs` 5578-5594, both
    /// overloads) asks the land channel for a parcel and answers null for none,
    /// and the channel's float form truncates each axis to a whole metre before
    /// indexing it (`LandManagementModule.cs` 972-975 into 1029-1042, which
    /// returns null outside the region and for an empty land list). A region with
    /// no parcel map installed is the same null, so both read as "the parcel
    /// admits nothing" and the region's own setting decides.
    /// [`crate::parcels::ParcelMap::at_metres`] truncates the same way, and
    /// answers nothing for a position that is not finite.
    ///
    /// The recording's harness reads this half as false for a different reason
    /// and lands on the same branch: `SceneHelpers.cs` 203 seats a
    /// `TestLandChannel`, and `TestLandChannel.cs` 110-113's `GetLandObject(`
    /// float, float)` answers `GetNoLand()` at 78-83 — a **non-null** parcel
    /// over a fresh `LandData` whose default flag mask (`LandData.cs` 60-64)
    /// does not carry `AllowDamage`.
    /// `parcelAllows` is therefore false there and `RegionSettings.AllowDamage`
    /// is what admits every damage the recording raises.
    fn parcel_allows_damage(&self, position: [f32; 3]) -> bool {
        self.parcels
            .as_deref()
            .and_then(|map| map.at_metres(position[0], position[1]))
            .is_some_and(|parcel| parcel.flags & PARCEL_FLAG_ALLOW_DAMAGE != 0)
    }

    /// The thread a scripted damage was raised on, which is what
    /// `Scene::raise_damage_worn` compares against the pin's `canWait`
    /// (`PhloxEngine.cs` 1877).
    ///
    /// The scene call was raised on the script thread and is being answered on
    /// the frame's, so the honest answer is the thread the pin's body would run
    /// on — the script thread for these two, whose `RunAsync` route the module
    /// doc records — and a region that never started one has the frame's own
    /// thread, where `Scene::raise_damage_worn` takes its whole-door path anyway
    /// and the answer changes nothing.
    fn damage_caller(&self) -> ThreadId {
        self.script_clock
            .thread
            .as_ref()
            .map(|thread| thread.id())
            .unwrap_or_else(|| std::thread::current().id())
    }
}

/// The avatar id one of the six names, read with the pin's UUID grammar.
///
/// `None` is the pin's `!UUID.TryParse(…)`: every one of the six bodies opens
/// with that test and returns before it touches the world, so a text the grammar
/// refuses reaches no presence and changes nothing. The text is the key the
/// engine's strict parse compressed or passed raw, or — for `osGetHealth`, whose
/// parameter the compiler table declares `string` — the text the script handed
/// it, which is why that handler carries the zero-id test the other five do not.
fn parse_avatar(call: &SceneCall) -> Option<Uuid> {
    call.args
        .texts
        .first()
        .and_then(|text| try_parse_uuid(&String::from_utf8_lossy(text)))
}

/// .NET's `Math.Min(float, float)` (13299's `Math.Min(100f, …)`): the comparison
/// is `<` and the second operand answers when it is false, so a NaN — for which
/// every comparison is false — reaches the caller as it is and an infinity above
/// the cap is held.
///
/// This is not [`f32::min`], which is IEEE `minNum` and answers the non-NaN
/// operand: the pin's `Math.Min(100f, NaN)` is NaN and Rust's `100f32.min(NaN)`
/// is `100`, so the two differ exactly where this row's cases differ.
fn math_min(a: f32, b: f32) -> f32 {
    if a < b { a } else { b }
}
