// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT
//
// The packed movement inside ObjectUpdate and ImprovedTerseObjectUpdate
// follows libopenmetaverse
//   OpenMetaverse/ObjectManager.cs
//   libopenmetaverse @ a3596616c1c8cf23d2cfb9c71e0b0b4dd36d7d6b
// The default box uses the same path quanta as Primitive.PackEndCut and
// Primitive.PackPathScale in that tree. This file is new Rust.

//! Packets the scenarios send, and the positions the region sends back.

use ferroan_protocol::msgs::{
    AgentMovementComplete, AgentUpdate, AlertMessage, ChatFromSimulator, ChatFromViewer,
    DeRezObject, ImprovedTerseObjectUpdate, KillObject, MultipleObjectUpdate, ObjectAdd,
    ObjectDescription, ObjectDeselect, ObjectFlagUpdate, ObjectName, ObjectProperties,
    ObjectPropertiesFamily, ObjectSelect, ObjectUpdate, ParcelObjectOwnersRequest,
    ParcelSelectObjects, RequestObjectPropertiesFamily, TeleportFailed, TeleportFinish,
    TeleportLocal, TeleportLocationRequest,
};
use ferroan_protocol::{IncomingPacket, Msg, field_str, str_field};
use glam::{Quat, Vec3};
use uuid::Uuid;

use crate::session::Agent;

/// Walk forward, from libopenmetaverse `AgentManager.ControlFlags`.
pub const CONTROL_AT_POS: u32 = 1;
/// Walk back, the same source's `AGENT_CONTROL_AT_NEG`.
pub const CONTROL_AT_NEG: u32 = 2;
/// Say, as opposed to whisper (0) or shout (2).
pub const CHAT_SAY: u8 = 1;
/// A boxed prim.
pub const PCODE_PRIM: u8 = 9;
/// An avatar.
pub const PCODE_AVATAR: u8 = 47;
/// Straight path. libopenmetaverse `PathCurve.Line`.
const PATH_LINE: u8 = 16;
/// Square profile.
const PROFILE_SQUARE: u8 = 1;
/// Wood. The value viewers send for an ordinary box.
const MATERIAL_WOOD: u8 = 3;
/// `PrimFlags.CreateSelected`.
const CREATE_SELECTED: u32 = 2;
/// `PrimFlags.Physics`, the bit `ObjectFlagUpdate`'s `UsePhysics` writes
/// (`SceneObjectPart.UpdatePrimFlags`, `SceneObjectPart.cs` 4951-4954 at Pin10
/// `7dbaf74dd6`).
const FLAG_PHYSICS: u32 = 1;
/// `PrimFlags.Phantom`, the bit `IsPhantom` writes (4956-4959).
const FLAG_PHANTOM: u32 = 0x400;
/// `PrimFlags.CastShadows`. `HandleObjectFlagUpdate` reads neither this bit nor
/// the packet's `CastsShadows` field (`LLClientView.cs` 9834-9836), so a flag
/// update echoes the region's own word and never moves it.
const FLAG_CAST_SHADOWS: u32 = 0x0080_0000;
/// `PrimFlags.TemporaryOnRez`, the bit `IsTemporary` writes (4961-4964) and
/// `Scene.CleanTempObjects` tests (`Scene.cs` 6022).
pub const FLAG_TEMPORARY: u32 = 0x2000_0000;
/// `MultipleObjectUpdate` position.
pub const UPDATE_POSITION: u8 = 1;
/// `MultipleObjectUpdate` rotation. The twelve data bytes are packed X, Y and Z.
pub const UPDATE_ROTATION: u8 = 2;
/// `MultipleObjectUpdate` scale.
pub const UPDATE_SCALE: u8 = 4;
/// Group position. `ObjectChangeType.groupP`.
pub const UPDATE_GROUP_POSITION: u8 = 9;
/// Group rotation. The twelve data bytes are packed X, Y and Z.
pub const UPDATE_GROUP_ROTATION: u8 = 0x0A;
/// Uniform group scale. `ObjectChangeType.groupUS`.
pub const UPDATE_GROUP_SCALE: u8 = 0x1C;
/// `DeRezAction.Delete`. The region does not handle `ObjectDelete`.
const DEREZ_DELETE: u8 = 6;
/// `DeRezAction.TakeCopy`.
const DEREZ_TAKE_COPY: u8 = 1;
const CHAT_BYTES: usize = 1023;

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SeenObject {
    pub local_id: u32,
    pub full_id: Uuid,
    pub position: [f32; 3],
    pub scale: [f32; 3],
    pub pcode: u8,
    /// Rebuilt from the packed X, Y and Z in a 60-byte full update.
    pub rotation: [f32; 4],
}

pub fn agent_update(agent: Agent, position: Vec3, facing: Quat, controls: u32) -> AgentUpdate {
    let mut message = AgentUpdate::default();
    message.agent_data.agent_id = agent.agent_id;
    message.agent_data.session_id = agent.session_id;
    message.agent_data.body_rotation = facing;
    message.agent_data.head_rotation = facing;
    message.agent_data.camera_center = position;
    let forward = horizontal_forward(facing);
    message.agent_data.camera_at_axis = forward;
    message.agent_data.camera_left_axis = Vec3::Z.cross(forward);
    message.agent_data.camera_up_axis = Vec3::Z;
    message.agent_data.far = 128.0;
    message.agent_data.control_flags = controls;
    message
}

pub fn say(agent: Agent, text: &str) -> ChatFromViewer {
    let mut message = ChatFromViewer::default();
    message.agent_data.agent_id = agent.agent_id;
    message.agent_data.session_id = agent.session_id;
    message.chat_data.message = str_field(&truncate_chat(text));
    message.chat_data.type_ = CHAT_SAY;
    message.chat_data.channel = 0;
    message
}

/// One prim, at `position`, of `scale` metres and turned by `rotation`.
///
/// Both regions take the scale and the rotation off this packet and keep them,
/// which is what makes them the only two claims a rezzed piece can make about
/// its own shape. Pin10 `LLClientView.cs` `HandleObjectAdd` (9658) passes
/// `datablk.Rotation` to `Scene.AddNewPrim` (2691), whose
/// `GetShapeFromAddPacket` (13021) takes `Scale = addPacket.ObjectData.Scale`
/// verbatim; the group it builds gets `rot` as the root part's `RotationOffset`
/// (`SceneObjectGroup.cs` 2259, `SceneObjectPart.cs` 495), and that is the field
/// the object-data block writes back out (`LLClientView.cs` 7729, 60 bytes with
/// the rotation at offset 36 as three floats and a rebuilt W).
pub fn prim_at(agent: Agent, position: Vec3, scale: Vec3, rotation: Quat) -> ObjectAdd {
    let mut message = ObjectAdd::default();
    message.agent_data.agent_id = agent.agent_id;
    message.agent_data.session_id = agent.session_id;
    message.object_data.p_code = PCODE_PRIM;
    message.object_data.material = MATERIAL_WOOD;
    message.object_data.add_flags = CREATE_SELECTED;
    message.object_data.path_curve = PATH_LINE;
    message.object_data.profile_curve = PROFILE_SQUARE;
    message.object_data.path_end = pack_end(1.0);
    message.object_data.path_scale_x = pack_path_scale(1.0);
    message.object_data.path_scale_y = pack_path_scale(1.0);
    message.object_data.profile_end = pack_end(1.0);
    message.object_data.bypass_raycast = 1;
    message.object_data.ray_start = position;
    message.object_data.ray_end = position;
    message.object_data.scale = scale;
    message.object_data.rotation = rotation;
    message
}

/// `ObjectAdd` for an unrotated prim. [`prim_at`] is the same message with the
/// rotation a pitched piece carries.
pub fn box_at(agent: Agent, position: Vec3, scale: Vec3) -> ObjectAdd {
    prim_at(agent, position, scale, Quat::IDENTITY)
}

/// `ObjectAdd` with a real ray. [`box_at`] is the coincident placement.
pub fn ray_box(agent: Agent, scale: Vec3, start: Vec3, end: Vec3, target: Uuid) -> ObjectAdd {
    let mut message = box_at(agent, end, scale);
    message.object_data.ray_start = start;
    message.object_data.ray_end = end;
    message.object_data.ray_target_id = target;
    message
}

pub fn request_properties(agent: Agent, object_id: Uuid) -> RequestObjectPropertiesFamily {
    let mut message = RequestObjectPropertiesFamily::default();
    message.agent_data.agent_id = agent.agent_id;
    message.agent_data.session_id = agent.session_id;
    message.object_data.object_id = object_id;
    message
}

pub fn rename(agent: Agent, local_id: u32, name: &str) -> ObjectName {
    let mut message = ObjectName::default();
    message.agent_data.agent_id = agent.agent_id;
    message.agent_data.session_id = agent.session_id;
    message
        .object_data
        .push(ferroan_protocol::msgs::object_name::ObjectData {
            local_id,
            name: str_field(name),
        });
    message
}

pub fn describe(agent: Agent, local_id: u32, text: &str) -> ObjectDescription {
    let mut message = ObjectDescription::default();
    message.agent_data.agent_id = agent.agent_id;
    message.agent_data.session_id = agent.session_id;
    message
        .object_data
        .push(ferroan_protocol::msgs::object_description::ObjectData {
            local_id,
            description: str_field(text),
        });
    message
}

pub fn transform(agent: Agent, local_id: u32, kind: u8, value: Vec3) -> MultipleObjectUpdate {
    let mut message = MultipleObjectUpdate::default();
    message.agent_data.agent_id = agent.agent_id;
    message.agent_data.session_id = agent.session_id;
    message
        .object_data
        .push(ferroan_protocol::msgs::multiple_object_update::ObjectData {
            object_local_id: local_id,
            type_: kind,
            data: vec3_bytes(value),
        });
    message
}

/// `ObjectFlagUpdate`, the viewer's object-flag edit: the region's own last
/// `UpdateFlags` word with one bit changed.
///
/// The pin reads `UsePhysics`, `IsPhantom` and `IsTemporary` off the agent
/// block and treats an empty extra-physics block list as "no physics change",
/// setting `PhysShapeType.invalid` and taking the flag branch rather than
/// `UpdateExtraPhysics` (`LLClientView.cs` 9834-9851 and
/// `SceneGraph.cs` 1777-1786 at Pin10 `7dbaf74dd6`). `omitted_trailing_blocks`
/// stays at its default zero, so the body writes a zero count byte and the
/// region sees an empty list.
///
/// `current` is echoed rather than guessed, because `UpdatePrimFlags` returns
/// without scheduling anything when all four of its flags already hold
/// (`SceneObjectPart.cs` 4937-4942), and a viewer that invented a physics or
/// phantom bit would change the object it means only to mark temporary.
pub fn flag_update(agent: Agent, current: u32, local_id: u32, temporary: bool) -> ObjectFlagUpdate {
    let mut message = ObjectFlagUpdate::default();
    message.agent_data.agent_id = agent.agent_id;
    message.agent_data.session_id = agent.session_id;
    message.agent_data.object_local_id = local_id;
    message.agent_data.use_physics = current & FLAG_PHYSICS != 0;
    message.agent_data.is_temporary = temporary;
    message.agent_data.is_phantom = current & FLAG_PHANTOM != 0;
    message.agent_data.casts_shadows = current & FLAG_CAST_SHADOWS != 0;
    message
}

pub fn select_objects(agent: Agent, local_ids: &[u32]) -> ObjectSelect {
    let mut message = ObjectSelect::default();
    message.agent_data.agent_id = agent.agent_id;
    message.agent_data.session_id = agent.session_id;
    message.object_data = local_ids
        .iter()
        .map(
            |local_id| ferroan_protocol::msgs::object_select::ObjectData {
                object_local_id: *local_id,
            },
        )
        .collect();
    message
}

pub fn deselect_objects(agent: Agent, local_ids: &[u32]) -> ObjectDeselect {
    let mut message = ObjectDeselect::default();
    message.agent_data.agent_id = agent.agent_id;
    message.agent_data.session_id = agent.session_id;
    message.object_data = local_ids
        .iter()
        .map(
            |local_id| ferroan_protocol::msgs::object_deselect::ObjectData {
                object_local_id: *local_id,
            },
        )
        .collect();
    message
}

/// `ParcelObjectOwnersRequest`: the parcel whose prim tally the region is asked to
/// recount and to send back, with no list of return ids.
///
/// The packet a viewer sends before a parcel select, and the reason is a staleness
/// rather than a permission. `LandObject.primsOverMe` is the list
/// `SendForceObjectSelect` (`LandObject.cs` 1750-1772 at Pin10 `7dbaf74dd6`) walks,
/// and the recount rebuilds it from nothing: `ResetOverMeRecords` plus a re-add of
/// every entity of the region (`LandManagementModule.cs` 1195-1211), run from
/// `TriggerParcelPrimCountUpdate`. Additions reach the same list as they happen
/// too -- the module subscribes `OnObjectAddedToScene` at 162 and its handler adds
/// the prim to the land under it at 1142 -- so a list can be current and still not
/// be the one the parcel's own tally was written from. A select on its own
/// therefore reads whatever the last recount left, and an empty list sends
/// **nothing at all**, because `SendForceClientSelectObjects`'
/// `while (ObjectIDs.Count > 0)` (`LLClientView.cs` 6928) never runs for one.
///
/// **The recount is not all the packet does, and the trigger is not this packet's
/// alone.** `GetPrimsFree` (`LandObject.cs` 81), the two land edits (769, 783) and
/// the two land-update sends (997, 1009) run it as well, beside the module's own
/// request handler (1213-1216). `ClientOnParcelObjectOwnerRequest` (1711-1727)
/// recounts at 1725 and then answers at 1726 with `land.SendLandObjectOwners`,
/// which re-reads the same permission gate at 1794, tallies `primsOverMe` by owner
/// under its lock and hands the tally to `LLClientView.SendLandObjectOwners`
/// (6975-7007), which `OutPacket`s a `ParcelObjectOwnersReply` at 7006: one data
/// block per owner, and an empty tally still a packet (7003). A client that may
/// not edit the parcel is turned away at 1722 before either, and that is the one
/// case where the request really does send nothing back.
///
/// `ParcelData` carries the local id and nothing else; there is no return-id list
/// on this packet and none is wanted, since the answer is a tally and not a
/// selection. This walk sends the recount and reads neither the recount nor the
/// tally, because the reply is not in the `select-land` step's answer list and a
/// packet a step does not name for itself is traffic.
pub fn parcel_owners(agent: Agent, local_id: i32) -> ParcelObjectOwnersRequest {
    let mut message = ParcelObjectOwnersRequest::default();
    message.agent_data.agent_id = agent.agent_id;
    message.agent_data.session_id = agent.session_id;
    message.parcel_data.local_id = local_id;
    message
}

/// `ParcelSelectObjects`: select the parcel's prims of `return_type`, asking for no
/// return ids of the walker's own.
///
/// `ReturnIDs` stays empty, and that is only correct for the request types that do
/// not read it. `LandObject.SendForceObjectSelect` (1755-1772 at Pin10
/// `7dbaf74dd6`) picks a filter per request type, and the one that consults
/// `returnIDs` is `ObjectReturnType.List`, which asks for the prims owned by each
/// id in that list; the owner, group and other filters compare against the parcel
/// and the requesting client instead. A viewer that wants a list by owner sends the
/// ids, and this walk sends none because it asks for the owner's and its own box is
/// in that set whatever the list says.
///
/// `return_type` is the caller's number and not a constant here: the three the pin
/// reads are `LandChannel.LAND_SELECT_OBJECTS_OWNER` 2, `..._GROUP` 4 and
/// `..._OTHER` 8 (`LandChannel.cs` 49-51).
pub fn parcel_select(agent: Agent, local_id: i32, return_type: u32) -> ParcelSelectObjects {
    let mut message = ParcelSelectObjects::default();
    message.agent_data.agent_id = agent.agent_id;
    message.agent_data.session_id = agent.session_id;
    message.parcel_data.local_id = local_id;
    message.parcel_data.return_type = return_type;
    message
}

pub fn delete_object(agent: Agent, local_id: u32) -> DeRezObject {
    let mut message = DeRezObject::default();
    message.agent_data.agent_id = agent.agent_id;
    message.agent_data.session_id = agent.session_id;
    message.agent_block.destination = DEREZ_DELETE;
    message.agent_block.packet_count = 1;
    message
        .object_data
        .push(ferroan_protocol::msgs::de_rez_object::ObjectData {
            object_local_id: local_id,
        });
    message
}

/// `DeRezObject` with `TakeCopy` and a zero destination folder, so the
/// region picks the Objects folder.
pub fn take_copy(agent: Agent, local_id: u32) -> DeRezObject {
    let mut message = delete_object(agent, local_id);
    message.agent_block.destination = DEREZ_TAKE_COPY;
    message.agent_block.transaction_id = Uuid::new_v4();
    message
}

/// The body of an `AlertMessage`.
pub fn alert_text(packet: &IncomingPacket) -> Option<String> {
    if packet.id != AlertMessage::ID {
        return None;
    }
    let decoded = packet.decode::<AlertMessage>().ok()?;
    Some(field_str(&decoded.alert_data.message))
}

pub fn teleport_to(agent: Agent, region_handle: u64, position: Vec3) -> TeleportLocationRequest {
    teleport_to_looking_at(agent, region_handle, position, Vec3::X)
}

/// The same request with an explicit look direction.
///
/// `look_at` is the direction the region turns the walker onto once it lands:
/// the pin's `EntityTransferModule.TeleportAgentWithinRegion` 701-776 zeroes the
/// velocity, sends `TeleportStart` and `TeleportLocal` with `lookAt.Z = 0`, then
/// calls `sp.RotateToLookAt(lookAt)`; Ferroan's `local_teleport` carries the
/// request's look direction through the same shape. [`teleport_to`] keeps
/// `Vec3::X` because every caller that predates this - the script-teleport
/// scenario's own request, the harness's seed and culling paths - wants the
/// region's default facing; the wall approach passes the arrival's own horizontal
/// facing so the walker lands looking down the walk line it is about to walk.
pub fn teleport_to_looking_at(
    agent: Agent,
    region_handle: u64,
    position: Vec3,
    look_at: Vec3,
) -> TeleportLocationRequest {
    let mut message = TeleportLocationRequest::default();
    message.agent_data.agent_id = agent.agent_id;
    message.agent_data.session_id = agent.session_id;
    message.info.region_handle = region_handle;
    message.info.position = position;
    message.info.look_at = look_at;
    message
}

/// A rotation whose horizontal forward axis is `look_at`, or +X when that
/// vector has no horizontal length. Identity faces +X.
pub fn facing_look(look_at: Vec3) -> Quat {
    let flat = Vec3::new(look_at.x, look_at.y, 0.0);
    if flat.length_squared() < 1.0e-6 {
        Quat::IDENTITY
    } else {
        Quat::from_rotation_arc(Vec3::X, flat.normalize())
    }
}

pub fn horizontal_forward(facing: Quat) -> Vec3 {
    let forward = facing * Vec3::X;
    let flat = Vec3::new(forward.x, forward.y, 0.0);
    if flat.length_squared() < 1.0e-6 {
        Vec3::X
    } else {
        flat.normalize()
    }
}

pub fn movement_position(packet: &IncomingPacket) -> Option<Vec3> {
    if packet.id != AgentMovementComplete::ID {
        return None;
    }
    let decoded = packet.decode::<AgentMovementComplete>().ok()?;
    Some(decoded.data.position)
}

pub fn movement_look(packet: &IncomingPacket) -> Option<(Vec3, u64)> {
    if packet.id != AgentMovementComplete::ID {
        return None;
    }
    let decoded = packet.decode::<AgentMovementComplete>().ok()?;
    Some((decoded.data.look_at, decoded.data.region_handle))
}

pub fn chat_heard(packet: &IncomingPacket) -> Option<(String, Uuid, u8, String)> {
    if packet.id != ChatFromSimulator::ID {
        return None;
    }
    let decoded = packet.decode::<ChatFromSimulator>().ok()?;
    Some((
        field_str(&decoded.chat_data.from_name),
        decoded.chat_data.source_id,
        decoded.chat_data.chat_type,
        field_str(&decoded.chat_data.message),
    ))
}

pub fn objects_in(packet: &IncomingPacket) -> Vec<SeenObject> {
    if packet.id != ObjectUpdate::ID {
        return Vec::new();
    }
    let Ok(update) = packet.decode::<ObjectUpdate>() else {
        return Vec::new();
    };
    update
        .object_data
        .iter()
        .filter_map(|block| {
            let position = position_in_object_data(&block.object_data)?;
            Some(SeenObject {
                local_id: block.id,
                full_id: block.full_id,
                position: [position.x, position.y, position.z],
                scale: [block.scale.x, block.scale.y, block.scale.z],
                pcode: block.p_code,
                rotation: rotation_in_object_data(&block.object_data),
            })
        })
        .collect()
}

pub fn terse_in(packet: &IncomingPacket) -> Vec<(u32, bool, Vec3)> {
    if packet.id != ImprovedTerseObjectUpdate::ID {
        return Vec::new();
    }
    let Ok(update) = packet.decode::<ImprovedTerseObjectUpdate>() else {
        return Vec::new();
    };
    update
        .object_data
        .iter()
        .filter_map(|block| terse_position(&block.data))
        .collect()
}

pub fn property_text(packet: &IncomingPacket, object_id: Uuid) -> Option<(String, String)> {
    if packet.id == ObjectProperties::ID
        && let Ok(decoded) = packet.decode::<ObjectProperties>()
    {
        for block in decoded.object_data {
            if block.object_id == object_id {
                return Some((field_str(&block.name), field_str(&block.description)));
            }
        }
    }
    None
}

pub fn property_name(packet: &IncomingPacket, object_id: Uuid) -> Option<String> {
    if packet.id == ObjectProperties::ID
        && let Ok(decoded) = packet.decode::<ObjectProperties>()
    {
        for block in decoded.object_data {
            if block.object_id == object_id {
                return Some(field_str(&block.name));
            }
        }
    }
    // A properties-family request is answered with ObjectPropertiesFamily,
    // not ObjectProperties.
    if packet.id == ObjectPropertiesFamily::ID
        && let Ok(decoded) = packet.decode::<ObjectPropertiesFamily>()
        && decoded.object_data.object_id == object_id
    {
        return Some(field_str(&decoded.object_data.name));
    }
    None
}

pub fn killed(packet: &IncomingPacket) -> Vec<u32> {
    if packet.id != KillObject::ID {
        return Vec::new();
    }
    let Ok(kill) = packet.decode::<KillObject>() else {
        return Vec::new();
    };
    kill.object_data.iter().map(|block| block.id).collect()
}

/// The `UpdateFlags` word a full `ObjectUpdate` carries for `local_id`.
///
/// This is where a viewer reads an object's flags back. `UpdatePrimFlags` ends
/// by scheduling one for the whole group (`SceneObjectPart.cs` 5022-5026 at
/// Pin10 `7dbaf74dd6`), so an edit to `TemporaryOnRez` comes back here and
/// nowhere else; a packet that carries no block for `local_id` is not an
/// answer about it.
pub fn prim_flags(packet: &IncomingPacket, local_id: u32) -> Option<u32> {
    if packet.id != ObjectUpdate::ID {
        return None;
    }
    let update = packet.decode::<ObjectUpdate>().ok()?;
    update
        .object_data
        .iter()
        .find(|block| block.id == local_id && block.p_code == PCODE_PRIM)
        .map(|block| block.update_flags)
}

/// The `ParentID` an `ObjectUpdate` block for `local_id` carries.
///
/// This is where a viewer reads a link back. `Scene.LinkObjects` hands its reply
/// to `SceneObjectPart.SendPropertiesToClient` (2094-2097 at Pin10
/// `7dbaf74dd6`), which enqueues an entity update and writes it from
/// `ProcessEntityPropertyRequests` (6221) under a header this crate does not
/// decode; the object update that follows the link carries the whole group, and
/// `ParentID` on the child's block is the only field on the wire that says the
/// child has been given one. Zero is no parent.
pub fn parent_of(packet: &IncomingPacket, local_id: u32) -> Option<u32> {
    if packet.id != ObjectUpdate::ID {
        return None;
    }
    let update = packet.decode::<ObjectUpdate>().ok()?;
    update
        .object_data
        .iter()
        .find(|block| block.id == local_id)
        .map(|block| block.parent_id)
}

pub fn teleport_failure(packet: &IncomingPacket) -> Option<String> {
    if packet.id != TeleportFailed::ID {
        return None;
    }
    packet
        .decode::<TeleportFailed>()
        .ok()
        .map(|reply| field_str(&reply.info.reason))
}

pub fn teleport_landed(packet: &IncomingPacket) -> Option<Vec3> {
    if packet.id != TeleportLocal::ID {
        return None;
    }
    packet
        .decode::<TeleportLocal>()
        .ok()
        .map(|reply| reply.info.position)
}

/// Where `TeleportFinish` tells the viewer to open the next circuit.
///
/// `seed_capability` is the variable block, decoded as a UTF-8 string.
pub struct TeleportArrival {
    pub sim_ip: [u8; 4],
    pub sim_port: u16,
    pub region_handle: u64,
    pub seed_capability: String,
}

pub fn teleport_arrival(packet: &IncomingPacket) -> Option<TeleportArrival> {
    if packet.id != TeleportFinish::ID {
        return None;
    }
    let reply = packet.decode::<TeleportFinish>().ok()?;
    Some(TeleportArrival {
        sim_ip: reply.info.sim_ip,
        sim_port: reply.info.sim_port,
        region_handle: reply.info.region_handle,
        seed_capability: field_str(&reply.info.seed_capability),
    })
}

pub fn position_in_object_data(data: &[u8]) -> Option<Vec3> {
    let offset = match data.len() {
        76 | 48 => 16,
        60 | 32 | 16 => 0,
        _ => return None,
    };
    match data.len() {
        76 | 60 => read_vec3(data, offset),
        32 | 48 => Some(Vec3::new(
            unpack_u16(data, offset, -128.0, 384.0)?,
            unpack_u16(data, offset + 2, -128.0, 384.0)?,
            unpack_u16(data, offset + 4, -256.0, 768.0)?,
        )),
        16 => Some(Vec3::new(
            unpack_u8(data, offset, -256.0, 256.0)?,
            unpack_u8(data, offset + 1, -256.0, 256.0)?,
            unpack_u8(data, offset + 2, -256.0, 256.0)?,
        )),
        _ => None,
    }
}

pub fn terse_position(data: &[u8]) -> Option<(u32, bool, Vec3)> {
    if data.len() < 6 {
        return None;
    }
    let local_id = u32::from_le_bytes(data[0..4].try_into().ok()?);
    let avatar = data[5] != 0;
    let mut at = 6;
    if avatar {
        at += 16;
    }
    let position = read_vec3(data, at)?;
    Some((local_id, avatar, position))
}

/// One avatar block's collision plane and position, from either shape (Q830).
///
/// The two shapes put the plane at different offsets and carry different ids, so
/// a reader that wants the bytes has to be told which it holds. `full` says
/// which; `full_id` is nil for a terse block, which carries no full id.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct AvatarPlane {
    /// The block's local id.
    pub local_id: u32,
    /// A full block's `FullID`, and `Uuid::nil()` for a terse one.
    pub full_id: Uuid,
    /// The 16 collision-plane bytes exactly as the block carried them, with
    /// nothing normalised: a region that has not computed a plane sends
    /// `Vector4.UnitW`, and that is part of what the sample witnesses.
    pub plane: [u8; 16],
    /// The block's position, Z included.
    pub position: Vec3,
    /// Whether a full `ObjectUpdate` carried it.
    pub full: bool,
}

/// Every avatar block in one packet, full or terse, as [`AvatarPlane`].
///
/// The other two readers hand back what a scenario asserts on - a position, a
/// scale - and drop the bytes. The comparator's whole question is the bytes, so
/// this one keeps them and nothing else.
pub fn avatar_planes(packet: &IncomingPacket) -> Vec<AvatarPlane> {
    if packet.id == ObjectUpdate::ID {
        let Ok(update) = packet.decode::<ObjectUpdate>() else {
            return Vec::new();
        };
        return update
            .object_data
            .iter()
            .filter_map(|block| {
                if block.p_code != PCODE_AVATAR {
                    return None;
                }
                let plane = plane_in_object_data(&block.object_data)?;
                let position = position_in_object_data(&block.object_data)?;
                Some(AvatarPlane {
                    local_id: block.id,
                    full_id: block.full_id,
                    plane,
                    position,
                    full: true,
                })
            })
            .collect();
    }
    if packet.id == ImprovedTerseObjectUpdate::ID {
        let Ok(update) = packet.decode::<ImprovedTerseObjectUpdate>() else {
            return Vec::new();
        };
        return update
            .object_data
            .iter()
            .filter_map(|block| {
                let (local_id, avatar, position) = terse_position(&block.data)?;
                if !avatar {
                    return None;
                }
                let plane = terse_plane(&block.data)?;
                Some(AvatarPlane {
                    local_id,
                    full_id: Uuid::nil(),
                    plane,
                    position,
                    full: false,
                })
            })
            .collect();
    }
    Vec::new()
}

/// The 16 collision-plane bytes of a full avatar block, exactly as they came.
///
/// The plane heads the 76-byte block and the position follows it at 16
/// (`LLClientView.cs` 7429 and `position_in_object_data`'s own offset table at
/// Pin10 `7dbaf74dd6`). No other block length carries one, so the length is the
/// whole test and a 48-byte prim block answers `None` rather than a plane read
/// out of somebody's scale.
pub fn plane_in_object_data(data: &[u8]) -> Option<[u8; 16]> {
    if data.len() != 76 {
        return None;
    }
    data[0..16].try_into().ok()
}

/// The 16 collision-plane bytes of a terse avatar block, exactly as they came.
///
/// `CreateAvatartImprovedTerseBlock` (`LLClientView.cs` 7283 at Pin10
/// `7dbaf74dd6`) writes the block size, then the local id, the state, the avatar
/// flag, the plane and then the position; the size byte is the packet's own and
/// the decoder drops it, which is why [`terse_position`] reads the flag at 5 and
/// the plane sits between the flag and the position.
pub fn terse_plane(data: &[u8]) -> Option<[u8; 16]> {
    if data.len() < 22 || data[5] == 0 {
        return None;
    }
    data[6..22].try_into().ok()
}

pub fn is_j2c(bytes: &[u8]) -> bool {
    bytes.len() >= 2 && bytes[0] == 0xff && bytes[1] == 0x4f
}

fn pack_end(end: f32) -> u16 {
    50_000u16.saturating_sub((end * 50_000.0).round() as u16)
}

fn pack_path_scale(scale: f32) -> u8 {
    200u8.saturating_sub((scale * 100.0).round() as u8)
}

fn truncate_chat(text: &str) -> String {
    if text.len() <= CHAT_BYTES {
        return text.to_owned();
    }
    let mut end = CHAT_BYTES;
    while !text.is_char_boundary(end) {
        end -= 1;
    }
    text[..end].to_owned()
}

fn vec3_bytes(value: Vec3) -> Vec<u8> {
    let mut bytes = Vec::with_capacity(12);
    bytes.extend(value.x.to_le_bytes());
    bytes.extend(value.y.to_le_bytes());
    bytes.extend(value.z.to_le_bytes());
    bytes
}

/// Packed X, Y and Z at offset 36 of a 60-byte prim update. W is rebuilt.
fn rotation_in_object_data(data: &[u8]) -> [f32; 4] {
    if data.len() != 60 {
        return [0.0, 0.0, 0.0, 1.0];
    }
    let mut xyz = [0.0; 3];
    for (index, component) in xyz.iter_mut().enumerate() {
        let at = 36 + index * 4;
        let Ok(bytes) = <[u8; 4]>::try_from(&data[at..at + 4]) else {
            return [0.0, 0.0, 0.0, 1.0];
        };
        *component = f32::from_le_bytes(bytes);
    }
    let [x, y, z] = xyz;
    let sum = 1.0 - x * x - y * y - z * z;
    let w = if sum > 1.0e-6 { sum.sqrt() } else { 0.0 };
    [x, y, z, w]
}

fn read_vec3(data: &[u8], offset: usize) -> Option<Vec3> {
    Some(Vec3::new(
        read_f32(data, offset)?,
        read_f32(data, offset + 4)?,
        read_f32(data, offset + 8)?,
    ))
}

fn read_f32(data: &[u8], offset: usize) -> Option<f32> {
    let bytes: [u8; 4] = data.get(offset..offset + 4)?.try_into().ok()?;
    Some(f32::from_le_bytes(bytes))
}

fn unpack_u16(data: &[u8], offset: usize, min: f32, max: f32) -> Option<f32> {
    let bytes: [u8; 2] = data.get(offset..offset + 2)?.try_into().ok()?;
    let value = u16::from_le_bytes(bytes) as f32 / 65535.0;
    Some(min + value * (max - min))
}

fn unpack_u8(data: &[u8], offset: usize, min: f32, max: f32) -> Option<f32> {
    let value = *data.get(offset)? as f32 / 255.0;
    Some(min + value * (max - min))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_full_object_update_stores_position_after_the_collision_plane() {
        let mut data = vec![0u8; 60];
        data.splice(0..12, vec3_bytes(Vec3::new(10.0, 20.0, 30.0)));
        let position = position_in_object_data(&data).unwrap();
        assert_eq!(position, Vec3::new(10.0, 20.0, 30.0));

        let mut avatar = vec![0u8; 76];
        avatar.splice(16..28, vec3_bytes(Vec3::new(1.5, 2.5, 3.5)));
        let position = position_in_object_data(&avatar).unwrap();
        assert_eq!(position, Vec3::new(1.5, 2.5, 3.5));
    }

    #[test]
    fn a_terse_update_skips_the_avatar_collision_plane() {
        let mut data = vec![0u8; 6 + 16 + 12];
        data[0..4].copy_from_slice(&7u32.to_le_bytes());
        data[5] = 1;
        let at = 6 + 16;
        data[at..at + 12].copy_from_slice(&vec3_bytes(Vec3::new(4.0, 5.0, 6.0)));
        let (local_id, avatar, position) = terse_position(&data).unwrap();
        assert_eq!(local_id, 7);
        assert!(avatar);
        assert_eq!(position, Vec3::new(4.0, 5.0, 6.0));
    }

    #[test]
    fn the_default_box_uses_the_packed_end_and_scale() {
        let agent = Agent {
            agent_id: Uuid::nil(),
            session_id: Uuid::nil(),
            circuit_code: 1,
        };
        let prim = box_at(agent, Vec3::new(128.0, 128.0, 22.0), Vec3::splat(0.5));
        assert_eq!(prim.object_data.path_curve, PATH_LINE);
        assert_eq!(prim.object_data.path_end, 0);
        assert_eq!(prim.object_data.path_scale_x, 100);
        assert_eq!(prim.object_data.profile_curve, PROFILE_SQUARE);
        assert_eq!(prim.object_data.bypass_raycast, 1);
        assert_eq!(prim.object_data.p_code, PCODE_PRIM);
    }

    #[test]
    fn a_ray_box_keeps_the_start_and_the_target() {
        let agent = Agent {
            agent_id: Uuid::nil(),
            session_id: Uuid::nil(),
            circuit_code: 1,
        };
        let target = Uuid::from_u128(0x1111_1111_1111_1111_1111_1111_1111_1111);
        let prim = ray_box(
            agent,
            Vec3::splat(0.5),
            Vec3::new(200.0, 40.0, 40.0),
            Vec3::new(200.0, 40.0, 10.0),
            target,
        );
        assert_eq!(prim.object_data.ray_start, Vec3::new(200.0, 40.0, 40.0));
        assert_eq!(prim.object_data.ray_end, Vec3::new(200.0, 40.0, 10.0));
        assert_eq!(prim.object_data.ray_target_id, target);
        assert_eq!(prim.object_data.bypass_raycast, 1);
        assert_eq!(prim.object_data.add_flags, CREATE_SELECTED);
    }

    #[test]
    fn say_is_channel_zero_and_jpeg2000_starts_with_the_codestream_marker() {
        let agent = Agent {
            agent_id: Uuid::from_u128(1),
            session_id: Uuid::from_u128(2),
            circuit_code: 3,
        };
        let chat = say(agent, "hello");
        assert_eq!(chat.chat_data.channel, 0);
        assert_eq!(chat.chat_data.type_, CHAT_SAY);
        assert_eq!(field_str(&chat.chat_data.message), "hello");
        assert!(is_j2c(&[0xff, 0x4f, 0xff, 0x51]));
        assert!(!is_j2c(&[0x00, 0x00, 0x00, 0x0c]));
    }

    #[test]
    fn forward_control_faces_the_look_vector() {
        let facing = facing_look(Vec3::Y);
        let forward = horizontal_forward(facing);
        assert!(forward.y > 0.9);
        assert!(forward.x.abs() < 0.1);
        assert_eq!(horizontal_forward(Quat::IDENTITY), Vec3::X);
    }

    /// The C# home region's own UDP, as `fixtures/avatars/README.md` records
    /// it. The plane bytes are read off this rather than off a buffer built
    /// here, because sixteen bytes from the wrong offset are still sixteen
    /// bytes and would still look like evidence.
    const AVATARS_CAPTURE: &[u8] = include_bytes!("../../../fixtures/avatars/avatars.cap");

    /// `Vector4.UnitW`: the plane a region writes when it has not computed one.
    const UNIT_W: [u8; 16] = [0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0x80, 0x3f];

    fn captured_packets() -> impl Iterator<Item = IncomingPacket> {
        ferroan_capture::read_capture(AVATARS_CAPTURE)
            .unwrap()
            .into_iter()
            .filter(|record| record.kind == ferroan_capture::Kind::UdpOut)
            .map(|record| ferroan_protocol::parse_packet(&record.bytes).unwrap())
    }

    /// Q830: `avatar_planes` reads the collision plane out of both block shapes
    /// on the real wire, and tells the shapes apart by what they carry.
    #[test]
    fn avatar_planes_reads_both_block_shapes_off_the_real_wire() {
        let mut full: Vec<AvatarPlane> = Vec::new();
        let mut terse: Vec<AvatarPlane> = Vec::new();
        for packet in captured_packets() {
            for plane in avatar_planes(&packet) {
                if plane.full {
                    full.push(plane);
                } else {
                    terse.push(plane);
                }
            }
        }
        assert!(!full.is_empty(), "the capture holds no full avatar block");
        assert!(!terse.is_empty(), "the capture holds no terse avatar block");
        assert!(
            full.iter().all(|plane| plane.full_id != Uuid::nil()),
            "a full block with no FullID is not the region's own"
        );
        assert!(
            terse.iter().all(|plane| plane.full_id == Uuid::nil()),
            "a terse block carries no FullID, so none was invented for it"
        );
        assert!(
            full.iter()
                .any(|plane| terse.iter().any(|other| other.local_id == plane.local_id)),
            "no local id appears in both shapes, so the two readers disagree \
             about which avatar is which"
        );
        // The README: "Once physics has landed an avatar, C# writes its
        // collision plane into later full updates." An arrival update precedes
        // that, and sends `Vector4.UnitW` - which is the witness this item is
        // about, so it has to survive the read unchanged.
        assert!(
            full.iter().any(|plane| plane.plane == UNIT_W),
            "no full block carries the un-computed plane an arrival update sends"
        );
        // The same witness in the terse shape, and the one that pins the terse
        // offset against the wire rather than against a buffer built to match
        // the reader: the capture holds terse avatar blocks whose plane is
        // `UnitW` until physics lands, and a read one byte off starts at the
        // avatar flag or ends inside the position, neither of which reads as
        // fourteen zero bytes and then `80 3f`.
        assert!(
            terse.iter().any(|plane| plane.plane == UNIT_W),
            "no terse block carries the un-computed plane ({} read, the first \
             {:?})",
            terse.len(),
            terse.first().map(|plane| plane.plane)
        );
    }

    /// Q830: the full-block plane is the head of a 76-byte block and nothing
    /// else. A 48-byte prim block's head is a position, so a reader with the
    /// length gate off would report a prim's position as an avatar's plane.
    #[test]
    fn the_full_block_plane_is_the_head_of_a_76_byte_block_and_nothing_else() {
        let mut avatar = vec![0u8; 76];
        avatar[0..16].copy_from_slice(&UNIT_W);
        avatar.splice(16..28, vec3_bytes(Vec3::new(1.5, 2.5, 3.5)));
        assert_eq!(plane_in_object_data(&avatar), Some(UNIT_W));
        assert_eq!(
            position_in_object_data(&avatar),
            Some(Vec3::new(1.5, 2.5, 3.5)),
            "the plane and the position are read from the same block"
        );
        for len in [0, 15, 16, 48, 60, 75, 77] {
            assert_eq!(
                plane_in_object_data(&vec![0u8; len]),
                None,
                "a {len}-byte block carries no avatar plane"
            );
        }
    }

    /// Q830: the terse-block plane sits between the avatar flag and the
    /// position, and a block whose flag is clear is a prim and has none.
    #[test]
    fn the_terse_block_plane_sits_between_the_flag_and_the_position() {
        let marker = [
            0xde, 0xad, 0xbe, 0xef, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0x80, 0x3f,
        ];
        let mut data = vec![0u8; 6 + 16 + 12];
        data[0..4].copy_from_slice(&7u32.to_le_bytes());
        data[5] = 1;
        data[6..22].copy_from_slice(&marker);
        data[22..34].copy_from_slice(&vec3_bytes(Vec3::new(4.0, 5.0, 6.0)));
        assert_eq!(terse_plane(&data), Some(marker));
        let (local_id, avatar, position) = terse_position(&data).unwrap();
        assert_eq!((local_id, avatar), (7, true));
        assert_eq!(position, Vec3::new(4.0, 5.0, 6.0));
        // The flag is what tells a prim block from an avatar block, and the 16
        // bytes at the same offset in a prim block are somebody else's data.
        data[5] = 0;
        assert_eq!(terse_plane(&data), None);
        // A block too short to hold flag and plane has none, however it reads.
        assert_eq!(terse_plane(&[0u8; 21]), None);
        assert_eq!(terse_plane(&[]), None);
    }

    /// Q967: the land select carries the return type and not only the parcel.
    ///
    /// `LandObject.SendForceObjectSelect` (1750-1772 at Pin10 `7dbaf74dd6`) picks
    /// its filter from `return_type`, and a builder that set the parcel and left the
    /// type at its default would send a request the region answers with an empty
    /// `primsOverMe` -- which `LLClientView.cs` 6928 sends **nothing** for, so the
    /// step would look untried rather than wrong and no run would say so. The field
    /// is asserted here because it is the one the filter is chosen from.
    #[test]
    fn the_parcel_select_carries_the_return_type_and_not_only_the_parcel() {
        let agent = Agent {
            agent_id: Uuid::from_u128(0x9671),
            session_id: Uuid::from_u128(0x9672),
            circuit_code: 3,
        };
        let request = parcel_select(agent, 1, 2);
        assert_eq!(request.agent_data.agent_id, agent.agent_id);
        assert_eq!(request.agent_data.session_id, agent.session_id);
        assert_eq!(request.parcel_data.local_id, 1);
        assert_eq!(
            request.parcel_data.return_type, 2,
            "the owner filter is `LandChannel.LAND_SELECT_OBJECTS_OWNER`, which is 2"
        );
        assert!(
            request.return_i_ds.is_empty(),
            "the request carries no ids of its own: the owner filter compares against \
             the parcel and the requesting client, and a list would narrow it"
        );
    }

    /// Q967: the owners request names the parcel and the agent, and nothing else.
    ///
    /// `LandManagementModule.ClientOnParcelObjectOwnerRequest` (1711-1727) reads the
    /// parcel's local id, runs `TriggerParcelPrimCountUpdate` on it at 1725 and
    /// answers at 1726 with the parcel's owners, so the packet exists to make the
    /// recount happen and to fetch the tally, and the only field a builder can get
    /// wrong is the one the recount is run for. The builder writes three fields --
    /// `agent_data.agent_id`, `agent_data.session_id` and `parcel_data.local_id` --
    /// and not a fourth, so the test holds those three and not the answer. The agent
    /// is not a free field: the gate at 1722 reads `remote_client.AgentId` and turns
    /// a client that may not edit the parcel away before either half runs. The walk
    /// reads neither half -- the reply is not in the step's answer list.
    #[test]
    fn the_parcel_owners_request_names_the_parcel_and_the_agent() {
        let agent = Agent {
            agent_id: Uuid::from_u128(0x9673),
            session_id: Uuid::from_u128(0x9674),
            circuit_code: 4,
        };
        let request = parcel_owners(agent, 1);
        assert_eq!(request.agent_data.agent_id, agent.agent_id);
        assert_eq!(request.agent_data.session_id, agent.session_id);
        assert_eq!(
            request.parcel_data.local_id, 1,
            "the recount runs for the parcel named here, and the walk's parcel is 1"
        );
    }
}
