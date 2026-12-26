// Copyright (c) 2026 Ferroan contributors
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
//! The drag movement is out of the row, as the brief names it: the pin's
//! `ReleaseGrab`/`ReleaseSpin` (325–326, 408–409), `ObjectGrabHandler` (334),
//! `CanMoveObject`/`GrabMovement` (366–368) and `SendGroupTerseUpdate` (375)
//! move the object, and `docs/found/Q124.md` describes that movement. No row
//! owns it on the region side. The findings and the movement left out are
//! recorded in `docs/found/Q837.md`.

use super::*;

use ferroan_scripting::{
    DETECT_TYPE_ACTIVE, DETECT_TYPE_AGENT, DetectRecord, NIL_KEY, ObjectEvent, ObjectPost,
    ObjectTouchPart, ObjectTouchRoute, TOUCH_INVALID_FACE, TOUCH_INVALID_TEXCOORD,
};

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
}

impl Scene {
    /// `ProcessObjectGrab` (`Scene.PacketHandlers.cs` 315–353, Q837): the
    /// viewer's hand landing on the object. The pin's movement half —
    /// `ReleaseGrab`/`ReleaseSpin` (325–326) and `ObjectGrabHandler` (334) —
    /// is out of the row, as the module header names it; what remains is the
    /// part resolution and the touch post, and the post rides
    /// [`Self::post_touch`], which carries the pin's gate and pass rule to
    /// the script thread.
    ///
    /// 317–320: a part the region does not hold — gone, hidden or never
    /// admitted — posts nothing, as `GetSceneObjectPart`'s null is. The
    /// packet's grab offset is not read: the pin's `OnObjectGrab`
    /// (`PhloxEngine.cs` 1115–1126) receives it and builds the detect params
    /// with `Vector3.Zero` anyway (1123), so the record's grab is zero here
    /// too, and the offset's other reader is the movement the row leaves out.
    pub(super) fn apply_object_grab(
        &self,
        agent: Uuid,
        local_id: u32,
        surface: Option<GrabSurface>,
    ) {
        let Some(part) = self.objects.script_part(local_id) else {
            return;
        };
        self.post_touch(
            agent,
            &part,
            ObjectEvent::TouchStart,
            false,
            [0.0; 3],
            surface,
        );
    }

    /// `ProcessObjectGrabUpdate` (`Scene.PacketHandlers.cs` 355–398, Q837):
    /// the held drag's position update. The pin's movement half —
    /// `CanMoveObject`/`GrabMovement` (366–368) and `SendGroupTerseUpdate`
    /// (375) — is out of the row, as is the packet's `GrabOffsetInitial` and
    /// `TimeSinceLast`, which ride that movement; what remains is the part
    /// resolution, the detect's grab offset and the touch post.
    ///
    /// 358–364: the part by its full uuid — the resolution
    /// `GetSceneObjectPart(objectID)` (`Scene.cs` 5894) answers and
    /// `StoredScene::local_of_uuid` ports — and the pin's `group == null ||
    /// group.IsDeleted` silence. The frame's group resolves through the root,
    /// so an unresolvable root is the deleted or hidden group's stand-in and
    /// answers the same silence; the position the offset measures from is
    /// the touched part's own world position, 381's `part.AbsolutePosition`.
    pub(super) fn apply_object_grab_update(
        &self,
        agent: Uuid,
        object_id: Uuid,
        grab_position: [f32; 3],
        surface: Option<GrabSurface>,
    ) {
        let Some(local_id) = self.objects.local_of_uuid(object_id) else {
            return;
        };
        let Some(part) = self.objects.script_part(local_id) else {
            return;
        };
        let Some(root) = self
            .objects
            .root_local(local_id)
            .and_then(|root_id| self.objects.script_part(root_id))
        else {
            return;
        };
        // 381: `Vector3 grabOffset = pos - part.AbsolutePosition;` — the
        // detect record's grab, which `OnObjectGrabbing`
        // (`PhloxEngine.cs` 1135–1145) passes on at 1141.
        let absolute = crate::stored_scene::absolute_position(&part, &root);
        let grab = [
            grab_position[0] - absolute[0],
            grab_position[1] - absolute[1],
            grab_position[2] - absolute[2],
        ];
        self.post_touch(agent, &part, ObjectEvent::Touch, true, grab, surface);
    }

    /// `ProcessObjectDeGrab` (`Scene.PacketHandlers.cs` 400–429, Q837): the
    /// viewer let go — a viewer that never sends the end leaves the hold to
    /// the movement's own release, which is out of the row. The pin's
    /// `ReleaseGrab`/`ReleaseSpin` (408–409) is out of the row too; the
    /// handler's own reads are the part and the surface block, and the post's
    /// grab is zero as the start's is (`PhloxEngine.cs` 1147–1156, 1153).
    pub(super) fn apply_object_de_grab(
        &self,
        agent: Uuid,
        local_id: u32,
        surface: Option<GrabSurface>,
    ) {
        let Some(part) = self.objects.script_part(local_id) else {
            return;
        };
        self.post_touch(
            agent,
            &part,
            ObjectEvent::TouchEnd,
            false,
            [0.0; 3],
            surface,
        );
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
