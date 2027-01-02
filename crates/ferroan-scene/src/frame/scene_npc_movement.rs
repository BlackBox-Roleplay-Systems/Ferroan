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
// Also cited, under its own notice (BSD-3-Clause (Halcyon)):
//   Source/Phlox.ScriptEngine/LSLSystemAPI.cs,
//   Source/OpenSim.Region.OptionalModules/World/NPC/BotManager.cs.
//
// Ported to Rust for Ferroan from
//   Source/Phlox.ScriptEngine/LSLSystemAPI.cs
//   Source/OpenSim.Region.OptionalModules/World/NPC/BotManager.cs
//   Source/OpenSim.Region.OptionalModules/World/NPC/NPCModule.cs
//   Source/OpenSim.Region.Framework/Scenes/ScenePresence.cs
//   Source/OpenSim.Region.Framework/Scenes/SceneObjectPart.cs
//   Source/OpenSim.Region.ScriptEngine.Shared/Api/ScriptBase/LSL_Constants.cs
//   Source/OpenSim.Region.ScriptEngine.Shared/Api/OSSL_Api.cs
//   OpenSim-NGC/OpenSim-Tranquillity @ 7dbaf74dd6d4c520d31875b7e37a31fade29323a
// Ferroan changes: Copyright (c) 2026 Ferroan contributors,
// SPDX-License-Identifier: MIT

//! Q528's NPC movement bindings: the six `osNpc*` calls P4.G17.3 names, over
//! the NPC module's seat and the bot session's navigation record.
//!
//! This module is Q528's own, not a Q795 move: `frame.rs` is being split into
//! one child module per banner group and this row adds none of them, so its
//! handlers live here from the start and `frame.rs` carries the one `mod` line
//! and the six dispatch arms of [`Scene::scene_call`]. The shape is the split
//! child modules' — an `impl Scene` block, every method `pub(super)`, the
//! measurement and the map in [docs/found/Q795.md](../../../../docs/found/Q795.md).
//!
//! The pin's six bodies are `LSLSystemAPI.cs` 14423-14466 at Pin10
//! `7dbaf74dd6`, over the helpers at 14322-14324 and 14355-14359, and the
//! module doors they reach are `BotManager.SetBotNavigationPoints`
//! (`BotManager.cs` 620-647), `StopMovement` (1263-1268), `SetBotRotation`
//! (1397-1404) and `GetBotWithPermission` (276-282) over
//! `NPCModule.CheckPermissions` (`NPCModule.cs` 451-467 and 482-486). The row's
//! findings — the YEngine sibling's different door, the name that says "move to
//! target" over a whole-navigation stop, and the two pose reads a seated NPC
//! would answer differently — are in
//! [docs/found/Q528.md](../../../../docs/found/Q528.md).

use super::*;

impl Scene {
    // ── Q528 (P4.G17.3): the osNpc movement bindings ───────────────────────

    /// `NPCModule.CheckPermissions` (`NPCModule.cs` 451-467 over 482-486): the
    /// module's own record for the id and then the four clauses — the caller
    /// is the NPC, the caller is the zero id, the NPC is unowned, or the
    /// caller owns it. This is the gate `osNpcGetPos` and `osNpcGetRot` run in
    /// their own bodies (`LSLSystemAPI.cs` 14426 and 14448, through
    /// `BotManager.CheckPermission` 596-599, which is the module's predicate
    /// and nothing else); it reads the **NPC** record's owner, and an id the
    /// module does not hold answers false whatever the session holds.
    ///
    /// [`Self::bot_door_gate`] (`frame.rs` 23543-23548) is the pin's
    /// `GetBotWithPermission` (276-282) — this predicate **plus** the session's
    /// own record — and is what the four bot doors of this row run, the two
    /// move calls one level down inside the navigation door
    /// ([`Self::set_bot_navigation_points`], `frame/scene_bot_nav.rs` 73-120) and
    /// `osNpcSetRot` inside [`Self::set_bot_rotation`] (`frame.rs` 23797-23807).
    /// The two pose getters run the module's predicate alone and so cannot use
    /// it: the pin's bodies call `CheckPermission`, not `GetBotWithPermission`,
    /// and a bot the session dropped while the NPC record stands would answer
    /// the two getters and be refused by the four doors.
    ///
    /// Q639's two collision doors (`frame/scene_bot_collision.rs`) read it as
    /// well, which is the pin's own pair: `GetBotWithPermission` runs at 1803
    /// and 1811, the session's record first and then this predicate. The owner
    /// both read is the one value both records carry for every create the
    /// module offers — `CreateBotIn` (`BotManager.cs` 531-550) stores `npcOwner`
    /// on the session's record at 544 and passes the same value to `CreateNPC`
    /// as the NPC's owner, as `BotRecord.owner`'s own comment records
    /// (`bot.rs` 615-618) — and not for every id: `CreateNPC`'s ten-argument
    /// form (158-160) takes a caller-chosen agent id beside its own owner,
    /// 168-176 refuses a chosen id only against a **live** presence, and
    /// `DeleteNPC` (417-449) touches `m_avatars` alone, so an id reused after a
    /// delete parts the two records and the pin's gate reads the current one.
    /// The two collision doors read the current one; `bot_door_gate` and
    /// `remove_bot` (`frame.rs` 23478-23497) still read the session's.
    /// [docs/found/Q639.md](../../../../docs/found/Q639.md) records the split.
    pub(super) fn npc_check_permissions(&self, id: Uuid, caller: Uuid) -> bool {
        self.npcs
            .get(&id)
            .is_some_and(|record| crate::bot::permits(id, record.owner, caller))
    }

    /// `NpcKey` (`LSLSystemAPI.cs` 14324): `UUID.TryParse(npc, out id) &&
    /// id.IsNotZero()`. The all-zeros key is the one text a script can hand a
    /// `key` parameter and fail this, `NULL_KEY`; any other text the engine's
    /// strict parse refuses never reaches the frame, and the defensive branch
    /// here is the same one `osSetSpeed`'s id rides.
    fn npc_call_key(call: &SceneCall) -> Option<Uuid> {
        let text = call.args.texts.first()?;
        let id = crate::descendents::try_parse_uuid(&String::from_utf8_lossy(text))?;
        (!id.is_nil()).then_some(id)
    }

    /// `m_host.OwnerID` for one call: the calling part's owner, or the zero id
    /// for a part the store no longer holds. The same read
    /// [`Self::scene_ossl_check`] makes for the gate's caller
    /// (`frame.rs` 41677-41680), and the value every one of the six bodies
    /// hands the module as its caller.
    fn npc_host_owner(&self, call: &SceneCall) -> Uuid {
        self.scene_owner_local(&call.owner)
            .and_then(|local_id| self.with_target(local_id, |target| target.part.owner_id))
            .unwrap_or_else(Uuid::nil)
    }

    /// The pin's `NpcMove` (`LSLSystemAPI.cs` 14355-14359): the one-point
    /// navigation set both move bodies reach, with an empty options dictionary
    /// and the calling part's owner as the door's caller.
    ///
    /// This handler runs **no** gate of its own: `SetBotNavigationPoints`
    /// (`BotManager.cs` 620-647) runs the pin's `GetBotWithPermission` at
    /// 623-624 and records nothing for a caller it refuses, so a second gate
    /// here would answer the same refusal twice and could only disagree with
    /// the door it wraps. An admitted set runs `StopAllMovement` (626), stores
    /// the list, the mode and the reset index (628-631), resolves the two
    /// options at their defaults — the empty dictionary leaves
    /// `NavFollowIndefinitely` at the clear `StopAllMovement` made and
    /// `NavTeleportAfterMs` at the 60 s default (636-643) — and sends the bot
    /// at its first node (645-646). [`Self::set_bot_navigation_points`]
    /// (`frame/scene_bot_nav.rs` 40-87) is that port, and the waypoint bound it
    /// charges is `region.bot-nav-points`; a one-point set is inside it.
    fn npc_move(
        &mut self,
        id: Uuid,
        target: [f32; 3],
        mode: crate::bot::TravelMode,
        owner: Uuid,
        map: Option<&Heightmap>,
    ) {
        let input = crate::bot::BotNavigation {
            points: vec![target],
            modes: vec![mode],
            options: crate::bot::BotOptions::new(),
        };
        self.set_bot_navigation_points(id, &input, owner, map);
    }

    /// `osNpcGetPos` (Q528): `LSLSystemAPI.cs` 14423-14428. The
    /// `OsslCheck(TlHigh, "osNpcGetPos")` gate the generated dispatch's
    /// master-switch test does not carry, then the module's absence, the key
    /// and the permission any of which answers `Vector3.Zero`, and then
    /// `World.GetScenePresence(id)?.AbsolutePosition ?? Vector3.Zero` — the
    /// seat's own world position, which the frame stores in the pose
    /// (`ScenePresence.cs` 784-823, and `motion.rs` 854-856 records that the
    /// pin's getter reads the actor's position into `m_pos` first, so both
    /// sides read one value).
    pub(super) fn scene_npc_get_pos(&self, call: &SceneCall) -> SceneAnswer {
        let zero = SceneAnswer::Value(SceneValue::Vector([0.0; 3]));
        if let Err(error) = self.scene_ossl_check(ThreatLevel::High, "osNpcGetPos", call) {
            return SceneAnswer::Failed(error.to_string().into());
        }
        let Some(id) = Self::npc_call_key(call) else {
            return zero;
        };
        if !self.npc_check_permissions(id, Self::npc_host_owner(self, call)) {
            return zero;
        }
        let position = self
            .presences
            .get(&id)
            .map_or([0.0; 3], |avatar| avatar.pose.position);
        SceneAnswer::Value(SceneValue::Vector(position))
    }

    /// `osNpcGetRot` (Q528): `LSLSystemAPI.cs` 14445-14450. The same chain as
    /// the read above answering `Quaternion.Identity`, then
    /// `World.GetScenePresence(id)?.GetWorldRotation() ?? Quaternion.Identity`.
    ///
    /// `GetWorldRotation` (`ScenePresence.cs` 1062-1073) is the presence's own
    /// rotation except while it is seated on a part, where it is the part's
    /// `GetWorldRotation` (`SceneObjectPart.cs` 2760-2764 — a root's own
    /// rotation offset, a member's the root's times its own) **times** the
    /// presence's local one. The pose carries the local rotation on both sides
    /// of that split: the sit door writes `HandleAgentSit`'s local value
    /// through `turn_to` (`ScenePresence.cs` 3899-3911 sets `Rotation`, whose
    /// setter at 945-950 is the local body rotation and whose remarks send a
    /// caller wanting the world rotation to `GetWorldRotation`; Q629, P5.42),
    /// and `osNpcSetRot` writes the same local store
    /// (`BotManager.cs` 1397-1404), so a later get while seated still has to
    /// apply the part's world rotation. This handler composes that read: while
    /// `sitting_on()` names a part still in the scene, the seat part's
    /// `GetWorldRotation` — read through the store's `sit_facts`, the door the
    /// sit path itself reads (Q629) — times `pose.rotation`; unseated, or on a
    /// seat whose part has left the scene, `pose.rotation` alone, the pin's
    /// null-`ParentPart` branch (1064-1072: `IsSatOnObject` is `ParentID != 0`
    /// at 1019, and `ParentPart` is the separate reference at 1027). The
    /// recording stages no seat; the seated check is the replay's
    /// `the_seated_pose_read_composes_the_part_world_rotation`, and
    /// docs/found/Q528.md records the read as the one case this row's recording
    /// does not carry.
    pub(super) fn scene_npc_get_rot(&self, call: &SceneCall) -> SceneAnswer {
        let identity = SceneAnswer::Value(SceneValue::Rotation([0.0, 0.0, 0.0, 1.0]));
        if let Err(error) = self.scene_ossl_check(ThreatLevel::High, "osNpcGetRot", call) {
            return SceneAnswer::Failed(error.to_string().into());
        }
        let Some(id) = Self::npc_call_key(call) else {
            return identity;
        };
        if !self.npc_check_permissions(id, Self::npc_host_owner(self, call)) {
            return identity;
        }
        // `GetWorldRotation` (1062-1073): the seat part's world rotation times
        // the presence's local one while seated on a part the scene still
        // holds, and the local one alone otherwise — the pose carries the
        // local value on both sides of the split (the sit door's `turn_to`
        // and `osNpcSetRot` both write it).
        let mut rotation = [0.0, 0.0, 0.0, 1.0];
        if let Some(avatar) = self.presences.get(&id) {
            rotation = avatar.pose.rotation;
            if let Some(seat) = avatar.body.sitting_on()
                && let Some(facts) = self.objects.sit_facts(seat.part)
            {
                rotation = quat_mul(facts.world_rotation, rotation);
            }
        }
        SceneAnswer::Value(SceneValue::Rotation(rotation))
    }

    /// `osNpcMoveTo` (Q528): `LSLSystemAPI.cs` 14431-14435. The gate, then
    /// `NpcMove(npc, pos, TravelMode.Fly)` — this form takes no options, so
    /// its mode is always `Fly` and `MoveToNextNavPoint`
    /// (`BotManager.cs` 710-711) resolves it to `noFly` false and
    /// `running` false. The pin's comment at 14434 records why: "upstream:
    /// noFly false, land at target".
    pub(super) fn scene_npc_move_to(
        &mut self,
        call: &SceneCall,
        map: Option<&Heightmap>,
    ) -> SceneAnswer {
        let gone = SceneAnswer::Value(SceneValue::Void);
        if let Err(error) = self.scene_ossl_check(ThreatLevel::High, "osNpcMoveTo", call) {
            return SceneAnswer::Failed(error.to_string().into());
        }
        let Some(id) = Self::npc_call_key(call) else {
            return gone;
        };
        let Some(target) = call.args.vectors.first() else {
            return SceneAnswer::Failed("osNpcMoveTo arrived without its position".into());
        };
        let owner = Self::npc_host_owner(self, call);
        self.npc_move(id, *target, crate::bot::TravelMode::Fly, owner, map);
        gone
    }

    /// `osNpcMoveToTarget` (Q528): `LSLSystemAPI.cs` 14438-14442. The same
    /// `NpcMove` door with the mode the options integer picks:
    ///
    /// ```text
    /// (options & OS_NPC_RUNNING) != 0 ? TravelMode.Run
    ///     : (options & OS_NPC_NO_FLY) != 0 ? TravelMode.Walk : TravelMode.Fly
    /// ```
    ///
    /// with the Phlox layer's own constants at 14322, `OS_NPC_NO_FLY = 1` and
    /// `OS_NPC_RUNNING = 4`, matching `ScriptBaseClass.OS_NPC_NO_FLY` and
    /// `OS_NPC_RUNNING` (`LSL_Constants.cs` 924 and 926). The test order is
    /// running first, so an options integer carrying both bits runs; `Run`
    /// resolves to `noFly` true and `running` true, `Walk` to `noFly` true and
    /// `running` false, and `Fly` to both false.
    ///
    /// The YEngine sibling (`OSSL_Api.cs` 3157-3177) is not this row's
    /// reference: it calls `INPCModule.MoveToTarget` with the three flags and
    /// never reaches the navigation door, so its options carry no mode at all
    /// (D124). docs/found/Q528.md records the divergence.
    pub(super) fn scene_npc_move_to_target(
        &mut self,
        call: &SceneCall,
        map: Option<&Heightmap>,
    ) -> SceneAnswer {
        let gone = SceneAnswer::Value(SceneValue::Void);
        if let Err(error) = self.scene_ossl_check(ThreatLevel::High, "osNpcMoveToTarget", call) {
            return SceneAnswer::Failed(error.to_string().into());
        }
        let Some(id) = Self::npc_call_key(call) else {
            return gone;
        };
        let Some(target) = call.args.vectors.first() else {
            return SceneAnswer::Failed("osNpcMoveToTarget arrived without its target".into());
        };
        let options = *call.args.ints.first().unwrap_or(&0);
        // 14322's two flags, and the ternary's order.
        const OS_NPC_NO_FLY: i32 = 1;
        const OS_NPC_RUNNING: i32 = 4;
        let mode = if options & OS_NPC_RUNNING != 0 {
            crate::bot::TravelMode::Run
        } else if options & OS_NPC_NO_FLY != 0 {
            crate::bot::TravelMode::Walk
        } else {
            crate::bot::TravelMode::Fly
        };
        let owner = Self::npc_host_owner(self, call);
        self.npc_move(id, *target, mode, owner, map);
        gone
    }

    /// `osNpcSetRot` (Q528): `LSLSystemAPI.cs` 14453-14458. The gate, then
    /// `NpcMgr()` and `NpcKey` — this body runs **no** `CheckPermission` of its
    /// own, unlike the two pose getters — and then
    /// `mgr.SetBotRotation(id, rotation, m_host.OwnerID)`, whose gate is
    /// `GetBotWithPermission` (`BotManager.cs` 1399-1400) and whose write is
    /// `sp.Rotation = rotation` (1403).
    ///
    /// [`Self::set_bot_rotation`] (`frame.rs` 23797-23807) is that port: the
    /// session's gate and then the presence's own `IsUsableRotation` guard
    /// (`ScenePresence.cs` 958-968, 987-991 — every component finite and a
    /// squared length of at least 1e-6), which keeps the previous rotation for
    /// a value that breaks it and logs nothing. The pin's actor orientation
    /// write (970-980) has no actor on the stand-in, as Q634's jump impulse
    /// has none.
    pub(super) fn scene_npc_set_rot(&mut self, call: &SceneCall) -> SceneAnswer {
        let gone = SceneAnswer::Value(SceneValue::Void);
        if let Err(error) = self.scene_ossl_check(ThreatLevel::High, "osNpcSetRot", call) {
            return SceneAnswer::Failed(error.to_string().into());
        }
        let Some(id) = Self::npc_call_key(call) else {
            return gone;
        };
        let Some(rotation) = call.args.rotations.first() else {
            return SceneAnswer::Failed("osNpcSetRot arrived without its rotation".into());
        };
        let owner = Self::npc_host_owner(self, call);
        self.set_bot_rotation(id, *rotation, owner);
        gone
    }

    /// `osNpcStopMoveToTarget` (Q528): `LSLSystemAPI.cs` 14461-14466. The
    /// gate, then `NpcMgr()` and `NpcKey` — again no `CheckPermission` of the
    /// body's own — and then `mgr.StopMovement(id, m_host.OwnerID)`.
    ///
    /// `StopMovement` (`BotManager.cs` 1263-1268) is the permission gate over
    /// `StopAllMovement` (329-343), and the name says less than the body does:
    /// it ends the whole navigation, the follow and the wander with it, not
    /// only a move to a target. [`Self::bot_door_gate`] (`frame.rs`
    /// 23543-23548) is the pin's `GetBotWithPermission` (276-282), which
    /// `StopMovement` runs at 1265-1266, and [`Self::stop_all_movement`]
    /// (`frame/scene_bot_nav.rs` 185-198) is the body under it — the clears at
    /// 331-339 and the module's `StopMoveToTarget` (340-342, `NPCModule.cs`
    /// 274-292), and the pause flag (75) it leaves alone (Q635). A seated NPC is
    /// not refused: the pin stops a seated NPC's move the same way.
    ///
    /// The four values the pin's `StopAllMovement` does **not** clear are
    /// `NavModes` (77), `NavNoFly` and `NavRunning` (110) and `CurrentNavTarget`
    /// (108), and all four survive the stop still describing the move that ended:
    /// the mode list, the two flags `MoveToNextNavPoint` resolved from it
    /// (710-711, 733-735), and the node the arrival test reads (733). The
    /// recording's stop section reads them back for that reason, and Ferroan's
    /// record keeps them for the same reason — `bot.rs` 664-693 and
    /// `scene_bot_nav.rs` 185-198.
    pub(super) fn scene_npc_stop_move_to_target(&mut self, call: &SceneCall) -> SceneAnswer {
        let gone = SceneAnswer::Value(SceneValue::Void);
        if let Err(error) = self.scene_ossl_check(ThreatLevel::High, "osNpcStopMoveToTarget", call)
        {
            return SceneAnswer::Failed(error.to_string().into());
        }
        let Some(id) = Self::npc_call_key(call) else {
            return gone;
        };
        let owner = Self::npc_host_owner(self, call);
        if self.bot_door_gate(id, owner) {
            self.stop_all_movement(id);
        }
        gone
    }
}
