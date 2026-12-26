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

// Ported to Rust for Ferroan from
//   Source/OpenSim.Region.CoreModules/World/Estate/EstateManagementModule.cs
//     (HandleOnEstateManageTelehub 1573-1616 and SendTelehubInfo 2413-2443)
//   Source/OpenSim.Region.CoreModules/World/Estate/TelehubManager.cs
//     (Connect 48-54, Disconnect 57-65, AddSpawnPoint 68-81 and
//       RemoveSpawnPoint 84-91)
//   Source/OpenSim.Framework/RegionSettings.cs
//     (TelehubObject 481-484 and l_SpawnPoints 486-517)
//   Source/OpenSim.Region.Framework/Scenes/Scene.cs
//     (GetSceneObjectPart 5883-5886 and GetSceneObjectGroup 5823-5826)
//   Source/OpenSim.Region.Framework/Scenes/SceneGraph.cs
//     (GetSceneObjectPart 1268-1287 and GetSceneObjectGroup 1228-1233)
//   Source/OpenSim.Region.Framework/Scenes/SceneObjectGroup.cs
//     (Name 594-599, GroupRotation 634-638, AbsolutePosition 931-934 and
//       UUID 2033-2036)
//   Source/OpenSim.Region.ClientStack.LindenUDP/LLClientView.cs
//     (SendTelehubInfo 6727-6742)
//   OpenSim-NGC/OpenSim-Tranquillity
//    7dbaf74dd6d4c520d31875b7e37a31fade29323a
// Ferroan changes: Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

//! The frame half of the telehub (Q743): the five commands
//! `HandleOnEstateManageTelehub` runs, and the `TelehubInfo` packet
//! `SendTelehubInfo` answers with.
//!
//! The types and the two spawn-point conversions live in [`crate::telehub`];
//! this module holds the `impl TerrainFrame` door, the `impl Scene` body and the
//! group reads, as Q795c's split asks. `frame.rs` carries only the module
//! declaration, the two [`Request`] variants and their arms, the two install
//! methods and their call sites.
//!
//! The body keeps the pin's order and its two ways of answering nothing. A
//! command whose addressed part is not in the scene `return`s at 1586 or 1601
//! and the viewer gets no packet. Every other command reaches the reply at
//! 1614 and gets one, including an unknown word, a `delete` on a region with no
//! telehub and a `spawnpoint add` whose telehub group is gone. A `spawnpoint
//! remove` whose index the pin's unchecked `RemoveAt` (`RegionSettings.cs` 503)
//! would throw on throws here too: nothing is stored, no reply goes out, and the
//! region logs the refusal in place of the exception the packet job queue would
//! have swallowed.
//!
//! What the frame mutates is the installed copy of `RegionInfo.RegionSettings`:
//! [`Scene::telehub_object`], which Q658b's set-home group arm already reads
//! (`LandManagementModule.cs` 2659-2660, 2673), and `Scene::spawn_points`. The
//! answer carries the two columns a `Save()` would persist, and the region's
//! write worker stores them. The swap of `RegionInfo.RegionSettings` for the
//! region's own row store is P2.0e4.w2 and is not here.

use super::*;

use crate::settings::MAX_SPAWN_POINTS;
use crate::telehub::{
    TelehubCommand, TelehubInput, TelehubOutcome, TelehubSave, TelehubStop, get_location,
    set_location, spawn_points_overflow,
};
use ferroan_protocol::{msgs, str_field};

/// `Quaternion.Identity` (OpenMetaverse 1.2.9): what `SendTelehubInfo` 2426
/// passes to `GetLocation`, and what `LLClientView.SendTelehubInfo` 6733 stores
/// as the packet's `TelehubRot` when the region has no telehub.
const IDENTITY: [f32; 4] = [0.0, 0.0, 0.0, 1.0];

/// The four things `SendTelehubInfo` (2418-2433) reads off the connected group:
/// its uuid and its root part's name, `AbsolutePosition` and `GroupRotation`
/// (`SceneObjectGroup.cs` 2033-2036, 594-599, 931-934, 634-638).
struct TelehubGroup {
    uuid: Uuid,
    name: String,
    position: [f32; 3],
    rotation: [f32; 4],
}

impl TerrainFrame {
    /// One (260) `telehub` command (Q743): the `switch`
    /// `HandleOnEstateManageTelehub` (`EstateManagementModule.cs` 1573-1616)
    /// runs on the command word, the `TelehubManager` call each arm makes
    /// (48-91), and the `SendTelehubInfo` (2413-2443) at 1614-1615 that answers
    /// the viewer whoever ran.
    ///
    /// The gate is not here. `LLClientView.cs` 11274 asks
    /// `CanIssueEstateCommand(agentId, false)` before the conversions and before
    /// the event, on the region side where the staff state lives, and a gate
    /// failure raises nothing.
    ///
    /// The answer carries the two columns a `Save()` would persist rather than
    /// the installed state, because the region's write worker stores those and
    /// the live model is the record of them.
    pub fn telehub_command(
        &self,
        input: TelehubInput,
    ) -> Result<Pending<TelehubOutcome>, TerrainError> {
        let (reply, answer) = pending();
        self.request(Request::Telehub { input, reply })?;
        Ok(answer)
    }

    /// `RegionInfo.RegionSettings.l_SpawnPoints` (Q743), which the set-home
    /// chain's group arm and the telehub floater's reply both read. The region
    /// calls this once at startup beside [`Self::set_telehub_object`], as it
    /// does the water height.
    ///
    /// The two install in two requests because [`Self::set_telehub_object`] is
    /// Q658b's and its call sites are not this item's to change. The pin holds
    /// the object and its list as one object, so a login that landed between the
    /// two requests would read an object with an empty list; the window is the
    /// startup handshake and no viewer is on the circuit yet.
    ///
    /// The stored list is already cut at [`MAX_SPAWN_POINTS`] by the row reader
    /// (`settings.rs` 110-111), which keeps the first that many in row order and
    /// reports anything past it under the same id.
    pub fn set_telehub_spawn_points(
        &self,
        spawn_points: Vec<crate::settings::SpawnPoint>,
    ) -> Result<Pending<()>, TerrainError> {
        let (reply, answer) = pending();
        self.request(Request::TelehubSpawnPoints {
            spawn_points,
            reply,
        })?;
        Ok(answer)
    }
}

impl Scene {
    /// `HandleOnEstateManageTelehub`'s body, in the pin's order: the `switch`
    /// (1577-1612) and then the reply (1614-1615).
    pub(super) fn telehub_command(&mut self, input: TelehubInput) -> TelehubOutcome {
        match input.command {
            // 1579-1580's empty case and 1610-1611's `default`: no mutation, and
            // the reply at 1614. `info ui` is the floater's refresh and the one
            // command whose whole purpose is the reply.
            TelehubCommand::InfoUi | TelehubCommand::Unknown => self.telehub_answer(&input, false),
            TelehubCommand::Connect => self.telehub_connect(input),
            TelehubCommand::Delete => self.telehub_delete(input),
            TelehubCommand::SpawnPointAdd => self.telehub_spawn_add(input),
            TelehubCommand::SpawnPointRemove => self.telehub_spawn_remove(input),
        }
    }

    /// `case "connect"` (1582-1590): `Scene.GetSceneObjectPart((uint)param1)` at
    /// 1584, the null `return` at 1586, and
    /// `TelehubManager.Connect(part.ParentGroup)` at 1589.
    ///
    /// `Connect` (48-54) has no guard of its own. It clears the list first, so a
    /// connect replaces both columns and a previous telehub's spawn points do
    /// not survive it; then it assigns `grp.UUID` — the **root** part's uuid
    /// (2033-2036), not the addressed part's, so a connect on a child connects
    /// its group; then it saves.
    ///
    /// `GetSceneObjectPart` answers null in three cases (`SceneGraph.cs`
    /// 1279-1280): an unknown local id, a part whose parent group is gone, and a
    /// part the scene no longer holds. All three are [`TelehubStop::PartMissing`],
    /// which stores nothing **and answers nothing**, because the `return` at
    /// 1586 skips 1614.
    fn telehub_connect(&mut self, input: TelehubInput) -> TelehubOutcome {
        let Some(group) = self.telehub_group_of(input.param1) else {
            return self.telehub_stopped(TelehubStop::PartMissing);
        };
        // 50-53: clear, assign, save. The order is the pin's and a reader
        // between the two assignments would see neither, so it is kept.
        self.spawn_points.clear();
        self.telehub_object = group.uuid;
        self.telehub_answer(&input, true)
    }

    /// `case "delete"` (1592-1595): `TelehubManager.Disconnect` (57-65).
    ///
    /// The nil guard at 59-60 returns before both assignments and before the
    /// `Save()` at 64, so a `delete` on a region with no telehub stores nothing
    /// — but the `break` at 1595 runs, the reply at 1614 goes out, and the viewer
    /// gets the "no telehub" block 2437-2441 describes. The guard is observable
    /// only through the store, which is the region's to write.
    fn telehub_delete(&mut self, input: TelehubInput) -> TelehubOutcome {
        if !self.telehub_object.is_nil() {
            // 62-64: nil the object, clear the list, save.
            self.telehub_object = Uuid::nil();
            self.spawn_points.clear();
            return self.telehub_answer(&input, true);
        }
        // 60: `if (...TelehubObject.IsZero()) return;` — no save. The installed
        // state is already what the reply describes.
        self.telehub_answer(&input, false)
    }

    /// `case "spawnpoint add"` (1597-1603): the part read at 1599, the null
    /// `return` at 1601, and
    /// `TelehubManager.AddSpawnPoint(part.AbsolutePosition)` at 1602.
    ///
    /// The two guards inside `AddSpawnPoint` (70-75) come **after** the part
    /// read, and the difference is observable: the `return` at 1601 skips the
    /// reply, while a guard inside `AddSpawnPoint` returns to the `break` at
    /// 1603 and the reply runs. So a null part answers nothing and a missing
    /// telehub answers with the "no telehub" block.
    ///
    /// 78 is `sp.SetLocation(grp.AbsolutePosition, grp.GroupRotation, point)`,
    /// where `grp` is the group the **stored object** names (73-75) and the two
    /// group reads are its **root's** (931-934, 634-638), while `point` is the
    /// **addressed part's** `AbsolutePosition` (1602). So the frame the offset is
    /// measured in belongs to the connected telehub and not to the part that was
    /// clicked: a spawn point added from a child of the group is measured from
    /// that group's root and placed at the child, and one added from a prim in
    /// **another object** is measured from the telehub and placed at that prim.
    /// The two readings part company only there, which is why the fixture's
    /// `spawn-add-other-object*` cases build a second unlinked group.
    fn telehub_spawn_add(&mut self, input: TelehubInput) -> TelehubOutcome {
        // 1599-1601, before any telehub guard.
        let Some(pose) = self.objects.part_pose(input.param1) else {
            return self.telehub_stopped(TelehubStop::PartMissing);
        };
        // 70-71 and 73-75: no telehub, or the stored object is no longer a group
        // in the scene. Nothing is stored and the reply still runs. The group is
        // kept, because 78 measures the point in **its** frame.
        let Some(hub) = self.telehub_group() else {
            return self.telehub_answer(&input, false);
        };
        // The bound the pin does not have: `RegionSettings.AddSpawnPoint`
        // (`RegionSettings.cs` 495-498) is an unconditional `List.Add` at 497,
        // so a viewer could fill the region's rows without limit and every store
        // write would then read them back. The refusal keeps the first
        // [`MAX_SPAWN_POINTS`] and reports under the id the row reader and the
        // settings writer already bound; the reply still describes the unchanged
        // state, because the pin's `break` at 1603 runs and `SendTelehubInfo` at
        // 1615 goes out whatever the list holds. The reply's own block count is
        // one byte on the wire (`SpawnPointBlock Variable`,
        // `crates/ferroan-protocol/message_template.msg` 257-260), which the
        // generated writer saturates at 255 (`crates/ferroan-protocol/build.rs`
        // 840-842 emits the `.min(255)` and the one-byte count), so the bound's
        // last row is one more
        // than the wire can name; `docs/found/Q743.md` records that.
        if spawn_points_overflow(self.spawn_points.len()) {
            ferroan_diag::refuse(
                ferroan_diag::REGION_SPAWN_POINTS,
                Kind::Hard,
                MAX_SPAWN_POINTS as u64,
                MAX_SPAWN_POINTS as u64 + 1,
                "telehub",
            );
            return self.telehub_answer(&input, false);
        }
        // 77-79: the offset, the append, and the save. 78's two group arguments
        // are the connected telehub's own `AbsolutePosition` and `GroupRotation`
        // — its root's group position and its root's `RotationOffset`
        // (931-934, 634-638) — and not the addressed part's, so a prim outside
        // the telehub's linkset is measured from the telehub. `pose` supplies
        // only the third argument, the part's own `AbsolutePosition` (1602).
        let spawn = set_location(hub.position, hub.rotation, pose.world_position);
        self.spawn_points.push(spawn);
        self.telehub_answer(&input, true)
    }

    /// `case "spawnpoint remove"` (1605-1608):
    /// `TelehubManager.RemoveSpawnPoint((int)param1)` at 1607.
    ///
    /// Unlike `AddSpawnPoint`, `RemoveSpawnPoint` (84-91) does not re-resolve the
    /// group: it checks only that the stored object is not nil (86-87) and then
    /// removes. So a spawn point can be removed while the telehub group is gone,
    /// and the list shrinks.
    ///
    /// `RegionSettings.RemoveSpawnPoint` (501-504) is `l_SpawnPoints.RemoveAt`
    /// with no bounds check, and the index is `(int)param1` with no range
    /// validation either (1607), so `param1 = 0xFFFFFFFF` arrives as `-1`. An
    /// index past the end, equal to the count or negative throws
    /// `ArgumentOutOfRangeException`, which is caught nowhere on the chain:
    /// nothing is stored, no reply goes out, and the connection lives.
    /// [`TelehubStop::SpawnPointIndex`] is that, and the region logs it in place
    /// of the exception the packet job queue would have swallowed.
    fn telehub_spawn_remove(&mut self, input: TelehubInput) -> TelehubOutcome {
        // 86-87: no telehub, nothing removed, nothing stored, and the reply
        // still runs.
        if self.telehub_object.is_nil() {
            return self.telehub_answer(&input, false);
        }
        // 1607's `(int)param1`. `u32 as i32` wraps exactly as the C# explicit
        // conversion does, so a `param1` above `i32::MAX` arrives negative.
        let index = input.param1 as i32;
        // 503: `RemoveAt` throws on a negative index and on an index at or past
        // the count. The list is bounded by [`MAX_SPAWN_POINTS`], so the count
        // comparison cannot overflow.
        if index < 0 || index as usize >= self.spawn_points.len() {
            return self.telehub_stopped(TelehubStop::SpawnPointIndex);
        }
        self.spawn_points.remove(index as usize);
        self.telehub_answer(&input, true)
    }

    /// The installed state as the two columns a `Save()` persists:
    /// `RegionInfo.RegionSettings.TelehubObject` and `l_SpawnPoints`
    /// (`RegionSettings.cs` 481-484, 486-517).
    fn telehub_save(&self) -> TelehubSave {
        TelehubSave {
            telehub_object: self.telehub_object,
            spawn_points: self.spawn_points.clone(),
        }
    }

    /// The answer for the `return` at 1586 and 1601: no packet and no store, and
    /// the two columns as they stand, because that is the state a later command
    /// or a save would read and the region's refusal log names it.
    fn telehub_stopped(&self, stop: TelehubStop) -> TelehubOutcome {
        TelehubOutcome {
            replied: false,
            stopped: Some(stop),
            state: self.telehub_save(),
            saved: false,
        }
    }

    /// The reply every command that reached 1614 sends, with whether a `Save()`
    /// ran as given. The packet is built after the mutation and so are the two
    /// columns, so both describe the state the command left.
    fn telehub_answer(&mut self, input: &TelehubInput, saved: bool) -> TelehubOutcome {
        let packet = self.telehub_info_packet();
        let state = self.telehub_save();
        self.send(&input.agent, AvatarPacket::TelehubInfo(Box::new(packet)));
        TelehubOutcome {
            replied: true,
            stopped: None,
            state,
            saved,
        }
    }

    /// The group a part local id names, through the pin's three lookups: the
    /// part itself for its pose, the part's facts for its group's root, and the
    /// root for its uuid. A `None` from any of them is the pin's null part,
    /// because a part the scene holds always has a group and a root
    /// (`SceneGraph.cs` 1279-1280 refuses a part whose `ParentGroup` is null or
    /// deleted).
    fn telehub_group_of(&self, local_id: u32) -> Option<TelehubGroup> {
        let pose = self.objects.part_pose(local_id)?;
        let facts = self.objects.describe(local_id)?;
        let root = self.objects.script_part(facts.root_local_id)?;
        Some(TelehubGroup {
            uuid: root.uuid,
            name: root.name,
            position: pose.root_position,
            rotation: pose.root_rotation,
        })
    }

    /// The group the installed telehub object names, which
    /// `SendTelehubInfo` 2419-2420 resolves in one condition. A nil object, an
    /// object the scene no longer holds and a group that is not a group all
    /// answer `None`, and the caller then sends the "no telehub" block without
    /// clearing the stored object — the pin's own behaviour, which leaves a stale
    /// uuid stored and keeps reporting no telehub until someone connects again.
    fn telehub_group(&self) -> Option<TelehubGroup> {
        if self.telehub_object.is_nil() {
            return None;
        }
        let root = self.objects.root_of_uuid(self.telehub_object)?;
        let part = self.objects.script_part(root)?;
        let pose = self.objects.part_pose(root)?;
        Some(TelehubGroup {
            uuid: part.uuid,
            name: part.name,
            position: pose.root_position,
            rotation: pose.root_rotation,
        })
    }

    /// The `TelehubInfo` packet `LLClientView.SendTelehubInfo` (6727-6742)
    /// builds from the four arguments `SendTelehubInfo` (2418-2441) hands it.
    ///
    /// The connected branch (2422-2433) sends the group's own uuid, its root
    /// part's name, its `AbsolutePosition` and its `GroupRotation`, and each
    /// spawn point as `sp.GetLocation(Vector3.Zero, Quaternion.Identity)`
    /// (2426) — the direction and the distance with nothing turned and nothing
    /// added, which is why a moved or a turned telehub changes `TelehubPos` and
    /// `TelehubRot` and leaves the spawn-point blocks alone.
    ///
    /// The name is `Utils.StringToBytes`, which is UTF-8 plus one trailing NUL
    /// and — for the empty string the nil branch passes — a **zero-length** array
    /// and not a one-byte NUL. [`str_field`] on `""` would give `[0]`, so the
    /// empty name is written as nothing. The wire clamps a longer name at 255
    /// bytes (`Writer::var1`), which is the pin's `(byte)ObjectName.Length`.
    fn telehub_info_packet(&self) -> msgs::TelehubInfo {
        let mut packet = msgs::TelehubInfo::default();
        let Some(group) = self.telehub_group() else {
            // 2437-2441: the nil uuid, the empty name, the zero position, the
            // identity rotation and no spawn-point blocks. The rotation is
            // installed and not left to the derived `Default`, because 2441
            // passes `Quaternion.Identity` and a zero quadruple would put a
            // rotation the pin never sent on the wire.
            packet.telehub_block.telehub_rot = glam::Quat::from_array(IDENTITY);
            return packet;
        };
        packet.telehub_block.object_id = group.uuid;
        packet.telehub_block.object_name = if group.name.is_empty() {
            Vec::new()
        } else {
            str_field(&group.name)
        };
        packet.telehub_block.telehub_pos = Vec3::from(group.position);
        packet.telehub_block.telehub_rot = glam::Quat::from_array(group.rotation);
        packet.spawn_point_block = self
            .spawn_points
            .iter()
            .map(|spawn| msgs::telehub_info::SpawnPointBlock {
                spawn_point_pos: Vec3::from(get_location(spawn, [0.0; 3], IDENTITY)),
            })
            .collect();
        packet
    }
}
