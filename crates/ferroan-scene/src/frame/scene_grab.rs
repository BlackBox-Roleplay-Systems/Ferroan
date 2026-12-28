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
//   Source/OpenSim.Region.Framework/Scenes/SceneObjectGroup.cs
//     (GrabMovement, SendGroupTerseUpdate, ObjectGrabHandler's lastTouchTime
//      stamp, ReleaseGrab, ReleaseSpin, SpinStart, SpinMovement,
//      NonPhysicalSpinMovement, UpdateGroupPosition, UpdateGroupRotationR)
//   Source/OpenSim.Region.Framework/Scenes/Scene.PacketHandlers.cs
//     (ProcessObjectGrab, ProcessObjectGrabUpdate, ProcessObjectDeGrab)
//   Source/OpenSim.Region.Framework/Scenes/ScenePresence.cs
//     (SendAttachmentUpdate, the recipient route a worn group's terse update
//      takes at SceneObjectGroup.cs 4163-4167)
//   Source/Phlox.ScriptEngine/PhloxEngine.cs (the detect params)
//   Source/OpenSim.Region.ScriptEngine.Shared/Helpers.cs
//     (initializeSurfaceTouch, SurfaceTouchArgs)
//   OpenSim-NGC/OpenSim-Tranquillity @ 7dbaf74dd6d4c520d31875b7e37a31fade29323a
// Ferroan changes: Copyright (c) 2026 Ferroan contributors,
// SPDX-License-Identifier: MIT

//! The viewer's touch (Q837, P4.20a): the three grab packets — `ObjectGrab`
//! (117), `ObjectGrabUpdate` (118) and `ObjectDeGrab` (119) — from the
//! region's post through the frame's inbound queue to the script thread's
//! `touch_start`, `touch` and `touch_end` posts, with the touched part and,
//! by the pin's pass rule, its root.
//!
//! This file exists while `frame.rs` is being split (Q795c): the row's new
//! frame and scene methods land here and `frame.rs` carries only the `mod`
//! line and the [`GrabSurface`] re-export, per the busy-file rule the
//! dispatcher set for the row, the way [`super::scene_object_owner`] does for
//! Q757's. The port of the pin's three handlers — `ProcessObjectGrab`,
//! `ProcessObjectGrabUpdate` and `ProcessObjectDeGrab`
//! (`Scene.PacketHandlers.cs` 315–429 at Pin10 `7dbaf74dd6`) — and of the
//! detect params they build (`PhloxEngine.cs` 1115–1196) is here. The
//! circuit's decode of the three packets and their `SurfaceInfo` blocks is
//! `ferroan-client`'s `circuit.rs`; the pin's gate and pass rule over the
//! held sessions is `ScriptThread::post_object_touch` — Q272's seam — which
//! the handlers below reach with the route, the record and the never-wait
//! post.
//!
//! The drag and the turn are Q859's (P5.106), and this file carries their
//! non-physical half: the `CanMoveObject` gate over `ProcessObjectGrabUpdate`
//! (`Scene.PacketHandlers.cs` 366–368) and over the two spin handlers
//! (437–478), `SceneObjectGroup.GrabMovement`'s non-physical branch
//! (`SceneObjectGroup.cs` 4881–4940 at Pin10 `7dbaf74dd6`),
//! `SendGroupTerseUpdate` (4156–4174), the `lastTouchTime` stamp
//! `ObjectGrabHandler` writes (2970–2987), the two releases (325–326,
//! 408–409, 5054–5061, 5182–5189) and `SpinStart` (5135–5142),
//! `SpinMovement` (5274–5306), `NonPhysicalSpinMovement` (5314–5318) and
//! `UpdateGroupRotationR` (5973–5976).
//!
//! The physical half is pending and `docs/found/Q859.md` names it:
//! `SteerGrab`/`StartGrab`/`EndGrab` (4955–5115), `SteerSpin` with the
//! look-at rotation target `TryGetSpinTarget` reads once a frame
//! (5147–5154, 5237–5260), the script move and hover save-restore, the
//! `Grabbed` actor flag and the Pin9 recording. On a non-physical group the
//! pin never sets `m_grabbed` (4987) or `m_spinning` (5250) — both sit behind
//! its `pa.IsPhysical` test (4904, 5286) — so the two releases are the no-ops
//! their own guards make here, and `lastTouchTime` (4850) is the only state
//! this half adds. The findings Q837 left and the ones Q859 finds are in
//! `docs/found/Q837.md` and `docs/found/Q859.md`.

use super::*;

use ferroan_scripting::{
    DETECT_TYPE_ACTIVE, DETECT_TYPE_AGENT, DetectRecord, NIL_KEY, ObjectEvent, ObjectPost,
    ObjectTouchPart, ObjectTouchRoute, SharedRuntime, TOUCH_INVALID_FACE, TOUCH_INVALID_TEXCOORD,
};

/// The drag window a touch opens, in milliseconds: `GrabMovement`'s
/// `now - lastTouchTime < 250` (`SceneObjectGroup.cs` 4923 at Pin10
/// `7dbaf74dd6`, Q859). The clock is the one [`Scene::collision_now_ms`] reads
/// and `lastTouchTime` starts at 0 (4850), so the arithmetic is the pin's on a
/// boot clock and a region less than this old refuses its first drag.
const LAST_TOUCH_WINDOW_MS: i64 = 250;

/// The displacement a group move must exceed for its scripts to hear it, in
/// metres: `SceneObjectGroup.cs` 972's `ApproxEquals(val, 1e-3f)` at Pin10
/// `7dbaf74dd6` (Q859). A move smaller than this on every axis is the pin's
/// "did not move" and fires no `changed` event.
const POSITION_EVENT_TOLERANCE: f32 = 1e-3;

/// One `SurfaceInfo` block of a grab packet, the frame's copy of the
/// circuit's `ferroan_client::ObjectSurface` (Q837): the face the viewer
/// touched and its surface data, in the wire's own field names. The scene
/// crate cannot name the client's type — the client depends on the scene, not
/// the other way — so the region converts one to the other at its post, the
/// way the ban-lines type stands beside the client's packet.
///
/// The pin's adapters convert every block of the packet 1:1
/// (`LLClientView.cs` 9890–9971) and the region's handlers take the first
/// block only (`Scene.PacketHandlers.cs` 328–330, 377–379, 411–413), so a
/// post carries `Option` of this and an absent block leaves the detect
/// record's invalid defaults — `Helpers.cs` 156–164's `initializeSurfaceTouch`
/// behind the write-only `SurfaceTouchArgs` setter (169–188).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct GrabSurface {
    /// The block's `UVCoord`: the record's `touch_uv`.
    pub uv_coord: [f32; 3],
    /// The block's `STCoord`: the texture point, the record's `touch_st`.
    pub st_coord: [f32; 3],
    /// The block's `FaceIndex`: the record's `touch_face`.
    pub face_index: i32,
    /// The block's `Position`: the surface point, the record's `touch_pos`.
    pub position: [f32; 3],
    /// The block's `Normal`: the record's `touch_normal`.
    pub normal: [f32; 3],
    /// The block's `Binormal`: the record's `touch_binormal`.
    pub binormal: [f32; 3],
}

impl TerrainFrame {
    /// `ObjectGrab` (117, Q837): the region's post, carrying the touched
    /// part's local id and the packet's first `SurfaceInfo` block. One
    /// inbound slot, no answer; a full queue drops it, as the packet's other
    /// posts do. The pin's handler returns void and the frame's apply posts
    /// to the script thread without waiting, so no answer exists to carry.
    pub fn object_grab(
        &self,
        agent: Uuid,
        local_id: u32,
        surface: Option<GrabSurface>,
    ) -> Result<(), TerrainError> {
        self.push(Inbound::ObjectGrab {
            agent,
            local_id,
            surface,
        })
    }

    /// `ObjectGrabUpdate` (118, Q837): the held drag's position update — the
    /// touched part's uuid, the position the packet names and its first
    /// `SurfaceInfo` block. The packet's `GrabOffsetInitial` and
    /// `TimeSinceLast` ride to the movement this row leaves out, so the post
    /// does not carry them. One inbound slot, no answer.
    pub fn object_grab_update(
        &self,
        agent: Uuid,
        object_id: Uuid,
        grab_position: [f32; 3],
        surface: Option<GrabSurface>,
    ) -> Result<(), TerrainError> {
        self.push(Inbound::ObjectGrabUpdate {
            agent,
            object_id,
            grab_position,
            surface,
        })
    }

    /// `ObjectDeGrab` (119, Q837): the viewer let go — the touched part's
    /// local id and the packet's first `SurfaceInfo` block. One inbound
    /// slot, no answer.
    pub fn object_de_grab(
        &self,
        agent: Uuid,
        local_id: u32,
        surface: Option<GrabSurface>,
    ) -> Result<(), TerrainError> {
        self.push(Inbound::ObjectDeGrab {
            agent,
            local_id,
            surface,
        })
    }

    /// `ObjectSpinStart` (120, Q859): the viewer's rotate-drag landing on the
    /// object — the grabbed part's uuid. One inbound slot, no answer; the pin's
    /// `ProcessSpinStart` (`Scene.PacketHandlers.cs` 437–447) returns void.
    pub fn object_spin_start(&self, agent: Uuid, object_id: Uuid) -> Result<(), TerrainError> {
        self.push(Inbound::ObjectSpinStart { agent, object_id })
    }

    /// `ObjectSpinUpdate` (121, Q859): the held turn's rotation — the grabbed
    /// part's uuid and the absolute rotation the viewer wants, in the wire's own
    /// `[x, y, z, w]` order. One inbound slot, no answer; the rotation rides
    /// [`super::Inbound`] as four `f32`, the eight-bytes-shorter form the
    /// circuit's `Reader::quat` already produces, and no length needs bounding
    /// beside the queue's.
    pub fn object_spin_update(
        &self,
        agent: Uuid,
        object_id: Uuid,
        rotation: [f32; 4],
    ) -> Result<(), TerrainError> {
        self.push(Inbound::ObjectSpinUpdate {
            agent,
            object_id,
            rotation,
        })
    }

    /// `ObjectSpinStop` (122, Q859): the viewer let go of a rotate-drag — the
    /// grabbed part's uuid. One inbound slot, no answer; `ProcessSpinObjectStop`
    /// (`Scene.PacketHandlers.cs` 475–478) returns void.
    pub fn object_spin_stop(&self, agent: Uuid, object_id: Uuid) -> Result<(), TerrainError> {
        self.push(Inbound::ObjectSpinStop { agent, object_id })
    }
}

impl Scene {
    /// `ProcessObjectGrab` (`Scene.PacketHandlers.cs` 315–353, Q837): the
    /// viewer's hand landing on the object, with Q859's two releases (325–326)
    /// and `ObjectGrabHandler`'s `lastTouchTime` stamp (334) ahead of the touch
    /// post, which rides [`Self::post_touch`], carrying the pin's gate and pass
    /// rule to the script thread.
    ///
    /// 317–320: a part the region does not hold — gone, hidden or never
    /// admitted — posts nothing, as `GetSceneObjectPart`'s null is. The
    /// packet's grab offset is not read: the pin's `OnObjectGrab`
    /// (`PhloxEngine.cs` 1115–1126) receives it and builds the detect params
    /// with `Vector3.Zero` anyway (1123), so the record's grab is zero here
    /// too, and the offset's other reader is the pin's `GrabMovement`, whose
    /// non-physical branch takes its offset from the first update and not from
    /// this packet (`SceneObjectGroup.cs` 4878).
    pub(super) fn apply_object_grab(
        &self,
        agent: Uuid,
        local_id: u32,
        surface: Option<GrabSurface>,
    ) {
        let Some(part) = self.objects.script_part(local_id) else {
            return;
        };
        // 325–326: a new grab by the agent that holds a drag means the earlier
        // release never arrived, so both holds are released before the handler
        // runs. 334: `ObjectGrabHandler` stamps the group's `lastTouchTime`
        // when the part the hand landed on — or the root alone, for a root
        // grab — holds an `anytouch` script event. The stamp is the handler's
        // only effect on a non-physical group: `OnGrabGroup` raises an event and
        // `OnGrabPart` calls a virtual with an empty body
        // (`SceneObjectGroup.cs` 2989–3003, `SceneObjectPart.cs` 2783–2785), and
        // Ferroan holds no event fan-out.
        let root_id = self.objects.root_local(local_id).unwrap_or(local_id);
        self.release_grab(agent, root_id);
        self.release_spin(agent, root_id);
        self.stamp_last_touch(local_id, root_id);
        self.post_touch(
            agent,
            &part,
            ObjectEvent::TouchStart,
            false,
            [0.0; 3],
            surface,
        );
    }

    /// `ProcessObjectGrabUpdate` (`Scene.PacketHandlers.cs` 355–398, Q837 and
    /// Q859): the held drag's position update — the gate, the movement, the
    /// terse update outside the gate, and the detect's grab offset. The
    /// packet's `GrabOffsetInitial` and `TimeSinceLast` ride nowhere: the pin's
    /// `GrabMovement` takes its offset from the first update of a drag and not
    /// from either field (`SceneObjectGroup.cs` 4878), and `HandleObjectGrabUpdate`
    /// passes only the former on (`LLClientView.cs` 9942–9943).
    ///
    /// 358–364: the part by its full uuid — the resolution
    /// `GetSceneObjectPart(objectID)` (`Scene.cs` 5894) answers and
    /// `StoredScene::local_of_uuid` ports — and the pin's `group == null ||
    /// group.IsDeleted` silence. The frame's group resolves through the root,
    /// so an unresolvable root is the deleted or hidden group's stand-in and
    /// answers the same silence.
    ///
    /// 381: `Vector3 grabOffset = pos - part.AbsolutePosition;` — the detect
    /// record's grab, which `OnObjectGrabbing` (`PhloxEngine.cs` 1135–1145)
    /// passes on at 1141. It is measured *after* the movement, from the position
    /// the movement left, because the pin reads the live part at 381 and
    /// `GrabMovement` has already run at 368; on an admitted move the touched
    /// part and its root are therefore resolved twice — the pin's two are
    /// references to live objects and these are snapshots — and the offset a
    /// root grab reports is zero-to-within-the-turn the group took rather than
    /// the whole delta.
    pub(super) fn apply_object_grab_update(
        &mut self,
        agent: Uuid,
        object_id: Uuid,
        grab_position: [f32; 3],
        surface: Option<GrabSurface>,
    ) {
        let Some(local_id) = self.objects.local_of_uuid(object_id) else {
            return;
        };
        let Some(mut part) = self.objects.script_part(local_id) else {
            return;
        };
        let Some(mut root) = self
            .objects
            .root_local(local_id)
            .and_then(|root_id| self.objects.script_part(root_id))
        else {
            return;
        };
        // 366–368 (Q859): `CanMoveObject` over the group, then `GrabMovement`.
        // The gate is the handler's and not the movement's — the pin's
        // `GrabMovement` asks no permission of its own — so a viewer who may
        // not move the object posts the touch and gets the terse update below
        // and nothing else.
        let admitted = self.allows_move(agent, local_id);
        if admitted {
            let root_id = root.local_id;
            self.grab_movement(&part, &root, grab_position);
            // 381 reads the live part, and the pin's `part` and
            // `group.RootPart` are references to the two live objects, so an
            // admitted move leaves both of these snapshots behind: the offset
            // is measured from the place the group took, and a child's absolute
            // place moves with the root `UpdateGroupPosition` wrote (5881). A
            // part that resolved a moment ago and answers absent now is the
            // hidden state's stand-in and keeps the read it has.
            if let Some(moved) = self.objects.script_part(local_id) {
                part = moved;
            }
            if let Some(moved) = self.objects.script_part(root_id) {
                root = moved;
            }
        }
        // 371–375 (Q859), outside the gate: the group's terse update, so a
        // viewer who may not move the object still has its position reset on
        // the simulator and stays in sync with the rest of the world.
        self.send_group_terse_update(root.local_id);
        let absolute = crate::stored_scene::absolute_position(&part, &root);
        let grab = [
            grab_position[0] - absolute[0],
            grab_position[1] - absolute[1],
            grab_position[2] - absolute[2],
        ];
        self.post_touch(agent, &part, ObjectEvent::Touch, true, grab, surface);
    }

    /// `ProcessObjectDeGrab` (`Scene.PacketHandlers.cs` 400–429, Q837 and
    /// Q859): the viewer let go — the two releases (408–409) ahead of the
    /// `touch_end` post, whose grab is zero as the start's is
    /// (`PhloxEngine.cs` 1147–1156, 1153). A viewer that never sends the end
    /// leaves the hold to the next grab's own release (325–326).
    pub(super) fn apply_object_de_grab(
        &self,
        agent: Uuid,
        local_id: u32,
        surface: Option<GrabSurface>,
    ) {
        let Some(part) = self.objects.script_part(local_id) else {
            return;
        };
        let root_id = self.objects.root_local(local_id).unwrap_or(local_id);
        self.release_grab(agent, root_id);
        self.release_spin(agent, root_id);
        self.post_touch(
            agent,
            &part,
            ObjectEvent::TouchEnd,
            false,
            [0.0; 3],
            surface,
        );
    }

    /// `ProcessSpinStart` (`Scene.PacketHandlers.cs` 437–447, Q859): the
    /// viewer's rotate-drag landing on the object. `GetGroupByPrim(objectID)`
    /// (439) resolves the grabbed part's uuid to its group — the resolution
    /// `StoredScene::root_of_uuid` ports — and an absent group is the pin's
    /// null silence. The gate is `CanMoveObject` (442) and there is no terse
    /// update here: a turn begins with the first update, which carries the
    /// rotation to steer to (`SceneObjectGroup.cs` 5131–5134).
    pub(super) fn apply_object_spin_start(&self, agent: Uuid, object_id: Uuid) {
        let Some(root) = self.objects.root_of_uuid(object_id) else {
            return;
        };
        if !self.allows_move(agent, root) {
            return;
        }
        self.spin_start(agent, root);
    }

    /// `ProcessSpinObject` (`Scene.PacketHandlers.cs` 455–470, Q859): the held
    /// turn's rotation. The gate is `CanMoveObject` (460) and
    /// `SendGroupTerseUpdate` (468) runs outside it, as it does for a drag
    /// (371–375) and for the reason the pin's own comment at 464–467 gives.
    pub(super) fn apply_object_spin_update(
        &self,
        agent: Uuid,
        object_id: Uuid,
        rotation: [f32; 4],
    ) {
        let Some(root) = self.objects.root_of_uuid(object_id) else {
            return;
        };
        if self.allows_move(agent, root) {
            self.spin_movement(root, rotation);
        }
        self.send_group_terse_update(root);
    }

    /// `ProcessSpinObjectStop` (`Scene.PacketHandlers.cs` 475–478, Q859): the
    /// viewer let go of a rotate-drag. No permission gate — the pin's `?.` at
    /// 477 releases the turn whatever the agent may or may not move — and no
    /// terse update.
    pub(super) fn apply_object_spin_stop(&self, agent: Uuid, object_id: Uuid) {
        let Some(root) = self.objects.root_of_uuid(object_id) else {
            return;
        };
        self.release_spin(agent, root);
    }

    // ── Q859: the drag and the turn, non-physical ───────────────────────────

    /// `SceneObjectGroup.GrabMovement`'s non-physical branch
    /// (`SceneObjectGroup.cs` 4914–4938, Q859), reached from
    /// `ProcessObjectGrabUpdate` behind `CanMoveObject`.
    ///
    /// The physical branch (4902–4913) is pending: it steers the root actor
    /// with the pin's move-to-target through `SteerGrab` (4955–4977), which
    /// this scene has no actor for, and `IsPhysicalDragRefused` (4947–4949)
    /// with it. `EndGrab` at 4916 is the pin's first step there and the no-op
    /// [`Self::release_grab`] makes on a non-physical group.
    ///
    /// 4883–4889 and 4939: `TriggerGroupMove` and `BlockGrabOverride`. The
    /// trigger answers true — Ferroan holds no event fan-out, as every other
    /// trigger here does — and the group flag no row ports, so it reads false;
    /// `docs/found/Q859.md` names both.
    fn grab_movement(&mut self, part: &ObjectPart, root: &ObjectPart, pos: [f32; 3]) {
        // 4891–4900: the grabbed part, which the handler resolved a moment ago,
        // and its own `BlockGrab` — the bit `llSetStatus`'s two grab bits hold
        // (`objects.rs` 259–265). A part that blocks a grab ends the hold and
        // moves nothing.
        if part.block_grab {
            return;
        }
        // 4902–4916: the **root's** actor state selects the branch, and a
        // physical root's drag is steered, not written: `SteerGrab` (4912) hands
        // the body to the look-at controller, and a vehicle the engine refuses
        // takes an `EndGrab` instead (4906–4910). Neither is ported — the
        // steering is pending in `docs/found/Q859.md` — so the direct write at
        // the end of this function is refused for a physical root. Taking it
        // would set a pose Jolt is integrating and the body would fight the
        // write on the next step; the refusal is what the pin's branch selection
        // costs here, and the group stays where it is.
        if self.objects.has_physical_actor(root.local_id) {
            return;
        }
        // 4918–4919: an attachment does not move by hand, and the pin returns
        // before the window and before `UpdateGroupPosition`, whose attachment
        // branch (5861–5863) would write the root's `AttachedPos` — a write
        // target the attach rows (P2.13c) own, as `scene_position.rs` records
        // for `llSetPos`.
        if self.objects.is_attachment(root.local_id) {
            return;
        }
        // 4921–4927: the window a touch opened. `lastTouchTime` starts at 0
        // (4850), so a region less than [`LAST_TOUCH_WINDOW_MS`] old refuses
        // the first drag and re-stamps — the pin's own arithmetic on a boot
        // clock, on the one millisecond clock [`Self::collision_now_ms`] reads,
        // which `frame/scene_state.rs` records as carrying `GetTimeStampMS` for
        // the group windows.
        let now = self.collision_now_ms();
        let root_id = root.local_id;
        if now - self.objects.last_touch(root_id) < LAST_TOUCH_WINDOW_MS {
            self.objects.set_last_touch(root_id, now);
            return;
        }
        // 4929–4934: a touch or pass may have become active. The pin tests the
        // grabbed part's mask or the root's, unconditionally and without the
        // `!is_root` clause the NPC module's second step has
        // (`NPCAvatar.cs` 174–178, over `npc::touchable`), so a root grab tests
        // the same part twice and answers the same.
        if self.holds_anytouch(part.local_id) || self.holds_anytouch(root_id) {
            self.objects.set_last_touch(root_id, now);
            return;
        }
        // 4936–4937: the drag is admitted — the window clears and the group
        // takes the position the viewer asked for.
        self.objects.set_last_touch(root_id, 0);
        self.update_group_position(root_id, pos);
    }

    /// `SceneObjectGroup.SpinStart` (5135–5142, Q859): a new start by the agent
    /// that holds a turn means the earlier stop never arrived, so that turn
    /// ends. The turn itself begins with the first update (5131–5134), so this
    /// writes nothing.
    ///
    /// 5137: `BlockGrabOverride` is not ported (`docs/found/Q859.md`) and the
    /// root's `BlockGrab` is the stored bit. 5140–5141:
    /// `TriggerGroupSpinStart` answers true, so the release follows, and is the
    /// no-op above.
    fn spin_start(&self, agent: Uuid, root: u32) {
        if self.root_blocks_grab(root) {
            return;
        }
        self.release_spin(agent, root);
    }

    /// `SceneObjectGroup.SpinMovement` (5274–5306, Q859): the non-physical
    /// branch (5300–5304) ends the hold and puts the group at the rotation the
    /// viewer asks for.
    ///
    /// 5276–5280: the two block flags, then `EndSpin` — the no-op above.
    /// 5282: `TriggerGroupSpin` answers true. The physical branch (5284–5299)
    /// is pending: it takes the grabbed part's own `BlockGrab` (5288–5292),
    /// asks `IsPhysicalDragRefused` (5292) and steers the look-at controller
    /// through `SteerSpin` (5237–5260), which this scene has no controller for.
    fn spin_movement(&self, root: u32, rotation: [f32; 4]) {
        if self.root_blocks_grab(root) {
            return;
        }
        // 5284–5299: as the drag's, the root's actor state selects the branch
        // and a physical root's turn is steered through `SteerSpin` (5298)
        // rather than written. The steering is pending, so the non-physical
        // write below is refused for a physical root: turning a body Jolt is
        // integrating by setting its pose would be fought by the next step.
        if self.objects.has_physical_actor(root) {
            return;
        }
        self.non_physical_spin_movement(root, rotation);
    }

    /// `NonPhysicalSpinMovement` (5314–5318, Q859): a non-physical linkset turns
    /// by hand only when it is not an attachment and holds no script — "as with
    /// dragging, scripted objects must be blocked from spinning" (5308–5311).
    /// `ScriptCount()` (6629–6637) counts the group's LSL task-inventory items,
    /// the count [`Self::lsl_script_count`] gives over one group's parts, taken
    /// here over the live list [`StoredScene::group_parts`] returns.
    fn non_physical_spin_movement(&self, root: u32, rotation: [f32; 4]) {
        if self.objects.is_attachment(root) {
            return;
        }
        let Some((_, parts)) = self.objects.group_parts(root) else {
            return;
        };
        let scripts = parts.iter().fold(0usize, |total, part| {
            total
                + part
                    .items
                    .iter()
                    .filter(|item| item.inv_type == crate::region_start::INV_TYPE_LSL)
                    .count()
        });
        if scripts != 0 {
            return;
        }
        self.update_group_rotation(root, rotation);
    }

    /// `UpdateGroupRotationR` (5973–5976, Q859) through
    /// `SceneObjectPart.UpdateRotation` (5188–5199): the root's own
    /// `RotationOffset` write and its terse update, the children's local
    /// rotations unchanged and their world rotations following the root. The
    /// write is the group branch of the change path, the one `llSetRot`'s root
    /// branch rides (`scene_position.rs` 298–303), and the rotation carries the
    /// setter's `Normalize` (1012–1016) that a non-physical root reads back: the
    /// getter's actor branch (1005–1008) needs a `PhysActor`, which a group with
    /// no physics does not have, so what the part reports is the normalised
    /// field.
    ///
    /// The gate before the write compares the pin's raw target with the stored
    /// rotation, and a target whose normalisation equals what is stored writes
    /// nothing here where the pin writes. The difference is unobservable on this
    /// path: `ProcessSpinObject` sends the group's terse update whatever the
    /// write did (468), and the stored value is the one the pin stores either
    /// way.
    fn update_group_rotation(&self, root: u32, rotation: [f32; 4]) {
        let applied = self.objects.apply_change(
            root,
            object_change::Change {
                kind: object_change::GROUP | object_change::ROTATION,
                position: [0.0; 3],
                rotation: pin_normalize(rotation),
                scale: [0.0; 3],
            },
            // `can_edit` carries the kind through `authorize`
            // (`object_change.rs` 307–322) the way `scene_set_rot` does: the
            // pin reaches `UpdateGroupRotationR` directly and not through
            // `ClientChangeObject`, so no edit decision gates it, and
            // `CanMoveObject` is the handler's gate (460).
            object_change::EditDecision {
                can_edit: true,
                can_move: false,
                can_entry: false,
            },
        );
        self.offer_edit(&applied.offers);
    }

    /// `UpdateGroupPosition` (5857–5888, Q859) for an admitted drag: the
    /// group's absolute position through the `AbsolutePosition` setter's
    /// crossing, and the group terse update the pin schedules at 5885–5887
    /// outside the event gate so the client snaps back when the move was
    /// refused.
    ///
    /// 5859: `TriggerGroupMove` answers true. 5861–5863 is the attachment
    /// branch, refused upstream at 4918–4919. 5865–5879 is `StatusSandbox`'s
    /// cap — squared distance to 100.5, scaled back to 10 m — with its
    /// `ScriptSetPhysicsStatus(false)` and debug chat, which no row ports;
    /// `docs/found/Q859.md` names the gap, and the flag the script field edit
    /// stores (`objects.rs` 270) is read by nothing here. A move the cap leaves
    /// past the region edge is refused by the crossing, and this path now starts
    /// that crossing with it: the group leaves for the neighbour and the viewers
    /// get the snap-back, both from the one destination. `llSetPos` keeps its
    /// own `&self` path and its recorded gap.
    fn update_group_position(&mut self, root: u32, pos: [f32; 3]) {
        // 968–972: the changed event is gated on the root having moved, and the
        // pin reads that comparison before the write. Ferroan reads the field
        // before and after instead, so a move the region refuses writes nothing
        // here and fires nothing either — the setter's own order, where it
        // returns at 954 before the comparison is reached — and the sandbox
        // cap's refusal agrees. The pin's other half, `m_dupeInProgress ||
        // IsDeleted`, has no state on this path: a duplicate in flight is not a
        // dragged group, and a deleted one resolved a moment above.
        let before = self
            .objects
            .script_part(root)
            .map(|part| part.group_position);
        let applied = self.objects.apply_change(
            root,
            object_change::Change {
                kind: object_change::GROUP | object_change::POSITION,
                position: pos,
                rotation: [0.0, 0.0, 0.0, 1.0],
                scale: [0.0; 3],
            },
            // As `update_group_rotation`: the pin reaches
            // `UpdateGroupPosition` directly and not through
            // `ClientChangeObject`, and the entry gate the viewer's own group
            // move rides (`CanObjectEntry`, 6121) is not `GrabMovement`'s.
            object_change::EditDecision {
                can_edit: true,
                can_move: false,
                can_entry: true,
            },
        );
        // Read before the crossing below can move the group again.
        let moved = self.root_moved(root, before.as_ref());
        // 938–955: a destination outside the region starts the crossing and
        // returns before the group moves, so the object leaves for the
        // neighbour and the viewers get the snap-back the offer below carries.
        // `start_crossing` ignores a root already in transit, as 945's
        // `!inTransit` does, and deletes a `DIE_AT_EDGE` root with a kill
        // instead, as 1192–1204 does. It is the call the ordinary edit's own
        // crossing arm makes (`frame.rs` 23244–23252) on the same figure.
        if let Some(target) = applied.cross {
            self.start_crossing(root, target);
        }
        self.offer_edit(&applied.offers);
        // 991–996: the move tells every part of the linkset, the pin walking
        // `m_parts.GetArray()` and firing `Changed.POSITION` on each. Its first
        // gate is the displacement read above. Its second, the group's own
        // `ScriptEvents & scriptEvents.changed`, is the subscription the frame
        // does not track: it posts regardless and a script whose state declares
        // no `changed` handler drops the post at its delivery, as
        // [`Scene::post_part_changed`] records (D256). The per-part gate inside
        // `TriggerScriptChangedEvent` (`SceneObjectPart.cs` 4754) is the same
        // approximation one level down.
        if moved && let Some((_, parts)) = self.objects.group_parts(root) {
            for part in parts {
                self.post_part_changed(part.local_id, Self::CHANGED_POSITION);
            }
        }
    }

    /// Whether the root's group position moved by more than the pin's `1e-3f`,
    /// the negation of `SceneObjectGroup.cs` 972's
    /// `m_rootPart.GroupPosition.ApproxEquals(val, 1e-3f)`: every axis within
    /// the tolerance counts as no move, which is the per-component reading the
    /// pin's `ApproxEquals` call sites carry and the one Ferroan's own ports of
    /// it use (`avatars.rs` 813). A reading the store cannot answer compares as
    /// no move, so a move it does not hold fires nothing.
    fn root_moved(&self, root: u32, before: Option<&[f32; 3]>) -> bool {
        let Some(before) = before else {
            return false;
        };
        let Some(part) = self.objects.script_part(root) else {
            return false;
        };
        !before
            .iter()
            .zip(part.group_position)
            .all(|(from, to)| (from - to).abs() <= POSITION_EVENT_TOLERANCE)
    }

    /// `SceneObjectGroup.SendGroupTerseUpdate` (4156–4174, Q859): the terse
    /// update every part of the group takes, sent outside the permission gate at
    /// `Scene.PacketHandlers.cs` 371–375 and 464–468 so that a viewer who may
    /// not move the object still has its position reset on the simulator and
    /// stays in sync with the rest of the world.
    ///
    /// 4158–4159: a deleted group is one the store does not hold, which the
    /// resolution above already refused, and `inTransit` is the group's stored
    /// transit mark. 4161–4169 is the attachment branch, and its flags are the
    /// pin's `PrimUpdateFlags.TerseUpdate` (4166) and not a full update: a full
    /// offer here sent the whole prim block — name, permissions and shape with
    /// it — to every open viewer of a worn group, where the pin sends the wearer
    /// the terse flags alone.
    ///
    /// A group whose wearer is found takes the branch and returns, as 4167's
    /// `return` does; a group whose wearer is **not** found falls to the
    /// all-parts loop at 4171–4173, which is 4164's null test and not an
    /// omission. [`Self::wearer_of`] is the read of `AttachedAvatar` the
    /// presence-side lists stand in for (Q571a), the same stand-in the detach
    /// path takes (`scene_script_attach.rs` 395) and the push path takes
    /// (`scene_push.rs` 332).
    ///
    /// [`SceneObjectPart.SendTerseUpdateToAllClientsInternal`] (3714–3736)
    /// sends at once and clears the part's queued flag; [`Self::offer_edit`]
    /// queues for the frame's next offer, the shape every other write path here
    /// takes (`scene_position.rs` 244). The queue merges a repeat offer for a
    /// part already waiting, so the update `UpdateGroupPosition` scheduled
    /// (5887) and this one do not double-send.
    fn send_group_terse_update(&self, root: u32) {
        if self.objects.in_transit(root) {
            return;
        }
        let Some((_, parts)) = self.objects.group_parts(root) else {
            return;
        };
        // Terse for a worn group as for one on the ground: 4166 asks the
        // wearer's update for `PrimUpdateFlags.TerseUpdate`, and the loop
        // behind it (4171–4173) is terse for every part alike.
        let offers: Vec<Offer> = parts
            .iter()
            .map(|part| Offer::Terse(part.local_id))
            .collect();
        if self.objects.is_attachment(root)
            && let Some(wearer) = self.wearer_of(root)
        {
            self.offer_worn_terse(wearer, root, &offers);
            return;
        }
        self.offer_edit(&offers);
    }

    /// `ScenePresence.SendAttachmentUpdate` (6165–6226 at Pin10
    /// `7dbaf74dd6`) for the terse update 4166 asks for — Q859's review FIX 5,
    /// the three recipient checks the offers used to fan out past.
    ///
    /// The pin's flags computation strips `Animations` from a part whose shape
    /// is no mesh or whose `Animations` is null (6178–6200) and returns at
    /// `nparts == 0` (6203). Neither can bite here: `PrimUpdateFlags.TerseUpdate`
    /// is `Position | Rotation | Velocity | Acceleration | AngularVelocity`
    /// (`IClientAPI.cs` 645) and carries no `Animations` bit (648), so
    /// `cur &= ~Animations` is a no-op, `nparts` is every part of the link order
    /// — the list [`Self::send_group_terse_update`] built — and 6221's extra send
    /// of the root with the raw `update` is the same word a second time, which
    /// the entity queue merges into the waiting entry (`entity_queue.rs` 389).
    ///
    /// 6167–6168's `IsChildAgent` has a counterpart in the presence's body;
    /// its `IsInTransit` has none, a presence carrying no transit flag in
    /// Ferroan, and the group's own transit mark — the read at the head of
    /// [`Self::send_group_terse_update`], against 4158's `inTransit` — is the
    /// one this crate holds and is already refused before the wearer is looked
    /// up. That guard reads `in_transit` alone, so 4158's other half,
    /// `IsDeleted`, is not carried here either.
    fn offer_worn_terse(&self, wearer: Uuid, root: u32, offers: &[Offer]) {
        // 6167: `if (IsChildAgent || IsInTransit) return;`.
        let Some(wearer_avatar) = self.presences.get(&wearer) else {
            return;
        };
        if wearer_avatar.body.is_child() {
            return;
        }
        // 6206–6207: the wearer's own `ControllingClient`.
        self.offer_to(wearer, offers);
        // 6209–6210: a private attachment point stops before the fan-out, so a
        // HUD is seen by its wearer alone. The point is the group's own
        // registry entry — the seated byte the seat wrote
        // (`stored_scene.rs` 10771's reader) — and the range is
        // `SceneObjectGroup.HasPrivateAttachmentPoint` (467–473), which
        // [`crate::attachments::is_private_attachment_point`] carries.
        if crate::attachments::is_private_attachment_point(self.objects.attachment_point(root)) {
            return;
        }
        // 6212–6226: every other presence, and `p == this` is the wearer. 6221
        // and 6224 dereference `p.ControllingClient` with no null test, and the
        // pin gives it none anywhere: the property is a plain setter (769),
        // assigned once when the presence is built (1199) and nulled in its
        // `Dispose` (1311, "gc gets confused with this cycling"), while 6212's
        // `GetScenePresences` hands back the registry's values with no deleted
        // filter (`SceneGraph.cs` 963–977). [`Self::is_open`] is Ferroan's
        // answer to that gap and not a translation of a test the pin makes: a
        // presence with no viewer, or one whose circuit is closed, fails and is
        // passed over.
        for (agent, avatar) in &self.presences {
            if *agent == wearer || !self.is_open(agent) {
                continue;
            }
            // 6218: the *wearer's* hide flag and the wearer's parcel against
            // the other presence's, and a viewer-UI god is never hidden from.
            // Two absent parcels compare equal, as two `UUID.Zero` do at the
            // pin's `NotEqual`; `parcel_hide` is Ferroan's derived `!SeeAVs`,
            // written with the parcel's id (`frame.rs` 21185), so a hidden
            // wearer normally carries one.
            if wearer_avatar.parcel_hide
                && wearer_avatar.parcel != avatar.parcel
                && !self
                    .viewers
                    .get(agent)
                    .is_some_and(|viewer| viewer.link.god.viewer_ui_god())
            {
                continue;
            }
            self.offer_to(*agent, offers);
        }
    }

    /// `SceneObjectGroup.ReleaseGrab` (5054–5061, Q859): only the agent that
    /// holds the drag can end it, and a drag exists only when `StartGrab` set
    /// `m_grabbed` (4987) — which sits behind the pin's `pa.IsPhysical` test
    /// (4904). A non-physical group holds no drag, so the release is the no-op
    /// `m_grabbed && m_grabAgent == agent` (5058) makes and `EndGrab` (5075)
    /// never runs. The physical half lands with `SteerGrab` and is pending in
    /// `docs/found/Q859.md`.
    fn release_grab(&self, _agent: Uuid, _root: u32) {}

    /// `SceneObjectGroup.ReleaseSpin` (5182–5189, Q859), as above: `m_spinning`
    /// is set only by `SteerSpin` (5250), reached only from the physical branch
    /// of `SpinMovement` (5286–5298), so a non-physical group holds no turn and
    /// `EndSpin` (5203–5232) returns at its own guard (5207–5208). The callers
    /// are `ProcessObjectGrab` (326), `ProcessObjectDeGrab` (409),
    /// `ProcessSpinObjectStop` (477) and `SpinStart` (5141).
    fn release_spin(&self, _agent: Uuid, _root: u32) {}

    /// The root's `BlockGrab` (`SceneObjectGroup.cs` 5137, 5276): the stored bit
    /// `llSetStatus`'s two grab bits hold (`objects.rs` 259–265), which no store
    /// column carries, so a restored root is false as the pin's is. An
    /// unresolvable root answers false, the null host's stand-in.
    fn root_blocks_grab(&self, root: u32) -> bool {
        self.objects
            .script_part(root)
            .is_some_and(|part| part.block_grab)
    }

    /// `SceneObjectGroup.ObjectGrabHandler`'s stamp (`SceneObjectGroup.cs`
    /// 2970–2987, Q859): the group's `lastTouchTime` takes the clock reading
    /// when the hand landed on a part that answers [`Self::holds_anytouch`].
    /// 2973–2978 is the root's own branch and tests the root alone; 2979–2986
    /// is a child's and tests the child or the root.
    fn stamp_last_touch(&self, local_id: u32, root_id: u32) {
        let touched = if local_id == root_id {
            self.holds_anytouch(root_id)
        } else {
            self.holds_anytouch(local_id) || self.holds_anytouch(root_id)
        };
        if touched {
            self.objects
                .set_last_touch(root_id, self.collision_now_ms());
        }
    }

    /// Whether the part's scripts subscribe one of the touch trio — the pin's
    /// `ScriptEvents & scriptEvents.anytouch`, tested on the root alone at
    /// `SceneObjectGroup.cs` 2975, on the grabbed part or the root at 2983 and
    /// again inside the admitted drag at 4930. The mask is the pin's
    /// `AggregatedScriptEvents` (`SceneObjectPart.cs` 5451-5465), the OR of the
    /// per-item words the engine writes at the reset (`XMRInstRun.cs` 888) and
    /// at every state change (`XMRInstBackend.cs` 609). The script thread
    /// publishes each one's current word to [`SharedRuntime`], which is the only
    /// handle the frame thread has on it: the engine's own is not `Send`, and a
    /// state change moves the word inside a drive.
    ///
    /// So a script that stopped, one that was never started and one whose state
    /// declares no touch handler all answer false and the drag runs — the three
    /// cases the inventory-presence test this replaces could not tell apart, and
    /// the reason a timer-only script used to hold its group still. Which of the
    /// three events a script declares, and so whether a *post* is dropped, stays
    /// the engine's gate at delivery; `anytouch` is the union of the same three
    /// bits the engine's mask carries (`SceneObjectGroup.cs` 155).
    ///
    /// With no script thread running nothing is held and a part answers false:
    /// the pin's aggregate of an empty dictionary is zero, and a region that
    /// started no engine holds no subscription.
    fn holds_anytouch(&self, local_id: u32) -> bool {
        let Some(runtime) = self.script_runtime.as_ref() else {
            return false;
        };
        let Some(items) = self.objects.script_item_ids(local_id) else {
            return false;
        };
        runtime.subscription_mask(&items) & SharedRuntime::ANYTOUCH != 0
    }

    /// The shared body of the three handlers (Q837): the route the pin's gate
    /// and pass rule run over, the detect record the post carries and the one
    /// never-wait post to the script thread.
    ///
    /// `part` is the touched part; `event` the pin's event for this packet —
    /// `touch_start` (340), `touch` (386) or `touch_end` (419); `grab_update`
    /// marks the update's post so the scheduler folds it into the repeat
    /// already waiting or fires it as an event of its own (`GrabUpdateParams`,
    /// `PhloxEngine.cs` 1193–1196); `grab` the record's offset — the zero the
    /// start and the end post (`PhloxEngine.cs` 1123, 1153) or the moved
    /// offset the update computes (381); `surface` the packet's first block,
    /// which the region's handlers take alone (328–330, 377–379, 411–413).
    ///
    /// Every size on this path comes from the packet and is bounded where it
    /// enters. The surface block is the wire's fixed sixty-four-byte struct,
    /// decoded by the circuit; the ids are `u32` and uuid; the item lists are
    /// the store's own rows for the two parts, bounded by `region.objects`
    /// (100,000) and `region.linkset-prims` (10,000) the way the owner walk's
    /// lists are. The post itself rides `region.scene-inbound`, whose 256-deep
    /// queue refuses it like the other inbound posts do, and from there the
    /// script thread's 64-deep mailbox, which refuses a full one with
    /// [`ferroan_scripting::ScheduleError::Backlog`] — logged and dropped, as
    /// the changed fan-out's post is. No bound here is new, so no new limit id
    /// is owed.
    ///
    /// The post never waits, as [`ferroan_scripting::ScriptThread::post_object_touch`]
    /// documents: the frame posts from inside the scene call's answer, so a
    /// wait for admission would deadlock the call in flight. The pin's gate —
    /// the part's `ScriptEvents` bit for the event — is the script thread's
    /// scan of the held sessions' subscriptions, which answers the same
    /// question over what is actually held (D256); what the frame adds is the
    /// skip below, which stands in for the gate only where no post could
    /// carry anything at all.
    fn post_touch(
        &self,
        agent: Uuid,
        part: &ObjectPart,
        event: ObjectEvent,
        grab_update: bool,
        grab: [f32; 3],
        surface: Option<GrabSurface>,
    ) {
        let Some(thread) = self.script_clock.thread.as_ref() else {
            // No script thread runs: nothing holds a session to post to, and
            // the pin's engine posts to no interpreter either.
            return;
        };
        // The touched part's LSL items and the root's — the rows the pin's
        // lane walk posts to (`PhloxEngine.cs` 2036–2044, through
        // `StoredScene::script_item_ids`), in the inventory's own order.
        let Some(items) = self.objects.script_item_ids(part.local_id) else {
            // The part resolved a moment ago and the item read answers the
            // hidden or unknown one: nothing could hold a session for it.
            return;
        };
        // The root branch the pin gates on `partLocalId != rootLocalId`
        // (349, 394, 425): the touched part's own post is the root's when
        // they are the same part, and an unresolvable root stands the branch
        // down too — the pin's group is never null beside a part it
        // resolved, so this is the frame's own silence for a state its store
        // does not produce.
        let root = self
            .objects
            .root_local(part.local_id)
            .filter(|&root_id| root_id != part.local_id)
            .and_then(|root_id| {
                self.objects
                    .script_item_ids(root_id)
                    .map(|items| ObjectTouchPart {
                        local_id: root_id,
                        items,
                    })
            });
        // The pin's gate posts nothing when no script of either part
        // subscribes the event, and a part with no script row at all cannot
        // hold a session; a post that could carry neither list is skipped, so
        // a flood of touches on unscripted objects cannot fill the thread's
        // mailbox and refuse the posts that have somewhere to go. With a list
        // to carry, the thread's scan answers the same question the pin's bit
        // does over the held sessions, and a post no script subscribes drops
        // there, as the pin's `PostScriptEvent` walk drops it for a part with
        // no LSL items.
        if items.is_empty() && root.as_ref().is_none_or(|root| root.items.is_empty()) {
            return;
        }
        let route = ObjectTouchRoute {
            touched: part.local_id,
            pass_touches: part.pass_touches,
            items,
            root,
        };
        let record = self.touch_detect_record(agent, part, grab, surface);
        let post = ObjectPost {
            event,
            grab_update,
            // The touch kinds post the record count and not a position
            // (`ObjectPost::count`, which cites the pin's `new object[] { 1 }`,
            // `PhloxEngine.cs` 1189–1190, 1193–1196).
            pos: [0.0; 3],
            detect: DetectVars::one(record),
        };
        if let Err(error) = thread.post_object_touch(route, post) {
            log::warn!("ferroan-scene: a touch event did not reach the script thread: {error}");
        }
    }

    /// `BuildTouchDetectParams` (`PhloxEngine.cs` 1168–1186 at Pin10
    /// `7dbaf74dd6`, Q837): the toucher's detect record, the one record the
    /// post carries (`PostTouchEvent`'s `new DetectParams[] { dp }`,
    /// 1189–1190), stored as `ConvertDetectParams` (2477–2511) stores it.
    /// This is the frame's first production fill of a [`DetectRecord`]: the
    /// collision records physics builds ride the worker's own path, and the
    /// replay tests build theirs from the oracle's recording.
    ///
    /// The record starts at the pin's constructor defaults
    /// (`Helpers.cs` 103–116 with `initializeSurfaceTouch`, 156–164): nil
    /// keys, the empty name, the zero type, link number 0, the position, the
    /// grab offset and the touch position zero, the all-zero rotation and the
    /// zero velocity. The presence fills the avatar's half through `Populate`
    /// (`Helpers.cs` 191–224) when the scene has one — the name (200), the
    /// owner (202), the position (203), the rotation (204), the velocity
    /// (205) — and the overwrites of 1171–1184 stand over both branches: the
    /// key (1171), the type (1181), the link number (1182), the offset (1183)
    /// and the surface data (1184). The type overwrite (1181) is why
    /// `Populate`'s seated PASSIVE/ACTIVE nuance (Helpers.cs 213–219) never
    /// reaches a touch: the record types [`DETECT_TYPE_AGENT`], and
    /// [`DETECT_TYPE_ACTIVE`] only while the avatar moves — the pin's own
    /// comment at 1180 names the overwrite's reason, a touch comes from an
    /// avatar and the seated state is not the seat's.
    ///
    /// The group is the one field the frame cannot read: the pin carries the
    /// presence's active group (`Helpers.cs` 221,
    /// `presence.ControllingClient.ActiveGroupId`), which the frame thread has
    /// no synchronous reader for — the buy path takes it from the circuit — so
    /// the record answers the nil group and `docs/found/Q837.md` records the
    /// divergence.
    fn touch_detect_record(
        &self,
        agent: Uuid,
        touched: &ObjectPart,
        grab: [f32; 3],
        surface: Option<GrabSurface>,
    ) -> DetectRecord {
        let avatar = self.presences.get(&agent);
        // The name's two sources: the presence's — its construction took the
        // two parts off the controlling client (`ScenePresence.cs`
        // 1200–1201), which is what `Populate` spells at `Helpers.cs` 200 —
        // or, when the scene has no presence for the agent, the viewer's: the
        // pin's `remoteClient.Name` (1177), which is the client's own
        // `FirstName + " " + LastName` (`LLClientView.cs` 451). A viewer the
        // frame never saw has no look either, and the record answers the
        // constructor's empty name (109) — a session the region cannot name
        // posts under no name, as the pin's own default is.
        let (first, last) = match avatar {
            Some(avatar) => self.presence_name_parts(agent, avatar),
            None => self
                .presence_look(agent)
                .map_or((String::new(), String::new()), |look| {
                    (look.first_name.clone(), look.last_name.clone())
                }),
        };
        // The pose's three: the position (`Helpers.cs` 203), the rotation
        // under the record's rule (204) and the velocity (205), which the
        // type reads beside it. The presence-absent branch leaves all three
        // at the constructor's zeros — the all-zero rotation the rule stores
        // as identity — and the type AGENT alone, `sp` being null for the
        // pin's velocity test at 1181 too.
        let (pos, rot, vel, kind) = match avatar {
            Some(avatar) => {
                let velocity = avatar.pose.velocity;
                (
                    avatar.pose.position,
                    crate::look_at::normalize_quat(avatar.pose.rotation),
                    velocity,
                    if velocity != [0.0; 3] {
                        DETECT_TYPE_AGENT | DETECT_TYPE_ACTIVE
                    } else {
                        DETECT_TYPE_AGENT
                    },
                )
            }
            None => (
                [0.0; 3],
                crate::look_at::normalize_quat([0.0; 4]),
                [0.0; 3],
                DETECT_TYPE_AGENT,
            ),
        };
        // The surface data: the pin's write-only setter copies the event's
        // six fields (`Helpers.cs` 169–188) and a null event leaves the
        // invalid defaults (`initializeSurfaceTouch`, 156–164). The region's
        // handlers take the packet's first block alone (328–330, 377–379,
        // 411–413), which is the `Option` this carries.
        let (touch_face, touch_st, touch_uv, touch_pos, touch_normal, touch_binormal) = surface
            .map_or(
                (
                    TOUCH_INVALID_FACE,
                    TOUCH_INVALID_TEXCOORD,
                    TOUCH_INVALID_TEXCOORD,
                    [0.0; 3],
                    [0.0; 3],
                    [0.0; 3],
                ),
                |surface| {
                    (
                        surface.face_index,
                        surface.st_coord,
                        surface.uv_coord,
                        surface.position,
                        surface.normal,
                        surface.binormal,
                    )
                },
            );
        DetectRecord {
            // The key the packet's agent carries, in the canonical text the
            // pin stores (`Key.ToString()`, `PhloxEngine.cs` 2486).
            key: agent.to_string(),
            // The owner: `Populate` stores the presence's own key
            // (`Helpers.cs` 202) and the absent branch the client's agent id
            // (`PhloxEngine.cs` 1178) — the same key either way.
            owner: agent.to_string(),
            group: NIL_KEY.to_string(),
            name: format!("{first} {last}"),
            kind,
            pos,
            rot,
            grab,
            vel,
            // `touched.LinkNum` (`PhloxEngine.cs` 1182) — the touched part's,
            // which is the child's on both routes: `TouchedPart` (1158–1160)
            // resolves the root branch back to the part the hand landed on,
            // so the record names the child even when the root's scripts take
            // the post.
            link_number: touched.link_num,
            touch_face,
            touch_st,
            touch_uv,
            touch_pos,
            touch_normal,
            touch_binormal,
        }
    }
}
