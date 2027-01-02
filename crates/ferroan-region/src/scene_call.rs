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
//   Source/Phlox.ScriptEngine/LSLSystemAPI.cs.
//
// Ported to Rust for Ferroan from
//   Source/OpenSim.Framework/ChildAgentDataUpdate.cs
//   Source/Phlox.ScriptEngine/LSLSystemAPI.cs
//   Source/OpenSim.Region.CoreModules/Framework/EntityTransfer/EntityTransferModule.cs
//   Source/OpenSim.Region.ClientStack.LindenUDP/LLClientView.cs
//   Source/OpenSim.Region.Framework/Scenes/ScenePresence.cs
//   Source/OpenSim.Region.CoreModules/World/Land/LandManagementModule.cs
//   Source/OpenSim.Region.CoreModules/Avatar/Attachments/AttachmentsModule.cs
//   Source/OpenSim.Region.Framework/Scenes/Scene.Inventory.cs
//   Source/OpenSim.Framework/IClientAPI.cs
//   Source/OpenSim.Region.ClientStack.LindenCaps/BunchOfCaps/BunchOfCaps.cs
//   Source/OpenSim.Region.CoreModules/Framework/UserManagement/UserManagementModule.cs
//   Source/OpenSim.Region.CoreModules/World/Estate/EstateManagementModule.cs
//   plus 12 more, each cited with its lines in the comments below.
//   OpenSim-NGC/OpenSim-Tranquillity @ 7dbaf74dd6d4c520d31875b7e37a31fade29323a
// Ferroan changes: Copyright (c) 2026 Ferroan contributors,
// SPDX-License-Identifier: MIT

//! The scene-call dispatch: the match that posts one `SceneCall` to
//! the frame and answers it, and the conversion helpers the match
//! arms and the circuit's own calls read.
//!
//! Q795d moved these out of the region binary's `main.rs` and edited
//! no body, so a feature that edits one of them lands here and not
//! in `main.rs`, and a merge that changes one of them lands here too.
//! The split command runs only against an unsplit `main.rs`: once the
//! move has landed, main's `main.rs` declares this module and the
//! command refuses it, so a later round resolves in the child
//! modules, or restores the `main.rs` from before the declarations
//! landed and re-runs `split-region all`. Every item is
//! `pub(super)`, which is the visibility a private item of the crate
//! root had before the move: the whole binary, and no one outside
//! it. The measurement behind the split and the rest of the map are
//! in [docs/found/Q795.md](../../../docs/found/Q795.md).

use super::*;
use ferroan_client::AddedPrim;
use ferroan_client::AppearanceUpdate;
use ferroan_client::ExtraPhysicsUpdate;
use ferroan_client::FlagUpdate;
use ferroan_client::ObjectEdit;
use ferroan_client::PermissionUpdate;
use ferroan_client::SceneCall;
use ferroan_client::ShapeUpdate;
use std::net::SocketAddr;

pub(super) fn motion_of(update: ferroan_client::AgentMotionUpdate) -> ferroan_scene::MotionUpdate {
    ferroan_scene::MotionUpdate {
        now_ms: ferroan_scene::clock_ms(update.received),
        sequence: update.sequence,
        child: update.child,
        in_transit: update.in_transit,
        body_rotation: update.body_rotation,
        head_rotation: update.head_rotation,
        state: update.state,
        camera_center: update.camera_center,
        camera_at: update.camera_at,
        camera_left: update.camera_left,
        camera_up: update.camera_up,
        far: update.far,
        control_flags: update.control_flags,
        flags: update.flags,
    }
}

/// The hop's attachments as the frame's own type (Q571i): the pin's `Unpack`
/// (`ChildAgentDataUpdate.cs` 900–905) reads the same four keys back, and the
/// frame's crossing receiver lands the groups they name.
pub(super) fn cross_attachments(
    attachments: Vec<ferroan_client::CrossAttachment>,
) -> Vec<ferroan_scene::CrossAttachment> {
    attachments
        .into_iter()
        .map(|entry| ferroan_scene::CrossAttachment {
            sog: entry.sog,
            extra: entry.extra,
            modified: entry.modified,
            state: entry.state,
        })
        .collect()
}

/// The frame's answered attachments as the circuit's type: the departing
/// region's worn groups ride the `Departure` reply out to the hop
/// (`CopyAttachments` 315–345 at the pin).
pub(super) fn departure_attachments(
    attachments: Vec<ferroan_scene::CrossAttachment>,
) -> Vec<ferroan_client::CrossAttachment> {
    attachments
        .into_iter()
        .map(|entry| ferroan_client::CrossAttachment {
            sog: entry.sog,
            extra: entry.extra,
            modified: entry.modified,
            state: entry.state,
        })
        .collect()
}

pub(super) fn rez_of(added: AddedPrim) -> ferroan_scene::RezRequest {
    ferroan_scene::RezRequest {
        group: added.group,
        pcode: added.pcode,
        state: added.state,
        path_curve: added.path_curve,
        profile_curve: added.profile_curve,
        path_begin: added.path_begin,
        path_end: added.path_end,
        path_scale_x: added.path_scale_x,
        path_scale_y: added.path_scale_y,
        path_shear_x: added.path_shear_x,
        path_shear_y: added.path_shear_y,
        path_twist: added.path_twist,
        path_twist_begin: added.path_twist_begin,
        path_radius_offset: added.path_radius_offset,
        path_taper_x: added.path_taper_x,
        path_taper_y: added.path_taper_y,
        path_revolutions: added.path_revolutions,
        path_skew: added.path_skew,
        profile_begin: added.profile_begin,
        profile_end: added.profile_end,
        profile_hollow: added.profile_hollow,
        ray_start: added.ray_start,
        ray_end: added.ray_end,
        ray_target: added.ray_target,
        ray_end_is_intersection: added.ray_end_is_intersection,
        scale: added.scale,
        rotation: added.rotation,
        add_flags: added.add_flags,
    }
}

/// One circuit call onto the frame. Nothing here waits for the frame thread.
pub(super) fn scene_call(frame: &TerrainFrame, agent: Uuid, call: SceneCall) -> SceneAnswer {
    scene_call_with_address(frame, agent, call, None)
}

/// The arrival seat with the recipient's active group named inside the arrival
/// itself (Q451's review FIX A). [`scene_call_with_address`]'s
/// [`SceneCall::Arrive`] arm is this seat with `None`, which is every caller but
/// the region's login-scene closure: that one reads the group off its own thread
/// first (`group_bridge::arrival_active_group`) and rides it in, because
/// the pin's presence carries its client view's group from the constructor's last
/// statement (`ScenePresence.cs` 1253 at Pin10 `7dbaf74dd6`) and is published
/// only after it (`SceneGraph.cs` 732). A group posted *behind* the arrival left
/// the window the review found — the presence seated, announced and past
/// `llTransferOwnership`'s presence gate (`LSLSystemAPI.cs` 10625-10626) while
/// its group was still the nil the presence starts at, so a deed made inside the
/// window wrote nil onto every part where 3981 carries the wearer's group into
/// `SetOwner` (`SceneObjectGroup.cs` 3928).
pub(super) fn scene_call_arrival(
    frame: &TerrainFrame,
    agent: Uuid,
    pose: ferroan_client::LoginPose,
    look_at: [f32; 3],
    viewer_address: Option<SocketAddr>,
    active_group: Option<Uuid>,
) -> SceneAnswer {
    let arrival = frame.arrive_with_active_group(
        agent,
        ferroan_scene::Presence {
            position: pose.position,
            rotation: pose.rotation,
            velocity: pose.velocity,
            control_flags: pose.control_flags,
            draw_distance: pose.draw_distance,
        },
        look_at,
        active_group,
    );
    // Q374a: post the address behind the arrival on the same channel, so
    // the presence the frame seats exists when it lands; a stopped frame
    // drops both. The pin compares this to the request's trimmed
    // `x-remote-ip` (`LSLSystemAPI.cs` 15389–15390) and reads no
    // forwarded-for header; Q374's predicate is the first reader.
    if let Some(address) = viewer_address {
        let _ = frame.set_viewer_address(agent, address);
    }
    answered(arrival, |stored| Ok(pose_reply(stored)))
}

/// [`scene_call`] with the owner viewer's circuit address for the arrival seat
/// (Q374a). Only [`SceneCall::Arrive`] reads it: the address is carried onto the
/// presence the frame seats, the way the pin's `IsFromOwnersViewerInRegion` reads
/// the owner viewer's `RemoteEndPoint.Address` (`LSLSystemAPI.cs` 15387). The
/// region consults the circuit for an arrival alone, so every other caller passes
/// `None` and no address reaches the frame.
pub(super) fn scene_call_with_address(
    frame: &TerrainFrame,
    agent: Uuid,
    call: SceneCall,
    viewer_address: Option<SocketAddr>,
) -> SceneAnswer {
    match call {
        SceneCall::Pose(pose, owner) => answered(
            frame.post_login(
                agent,
                ferroan_scene::Presence {
                    position: pose.position,
                    rotation: pose.rotation,
                    velocity: pose.velocity,
                    control_flags: pose.control_flags,
                    draw_distance: pose.draw_distance,
                },
                owner,
            ),
            |stored| Ok(pose_reply(stored)),
        ),
        SceneCall::Teleport(request) => answered(
            frame.teleport_local(
                agent,
                ferroan_scene::LocalTeleport {
                    position: request.position,
                    // The client path carries no velocity of its own, and zeroes
                    // what the presence had. The pin lands a viewer's within-region
                    // request in `EntityTransferModule.TeleportAgentWithinRegion`
                    // (`EntityTransferModule.cs` 703-776, from
                    // `HandleTeleportLocationRequest`, `LLClientView.cs` 10776),
                    // which sets `sp.Velocity = Vector3.Zero` at 764 and then calls
                    // `sp.Teleport(position)` at 765 - `TeleportWithMomentum(pos,
                    // Vector3.Zero)` (`ScenePresence.cs` 1838-1841), whose momentum
                    // write at 1889 is therefore zero. So this passes zero, as the
                    // move it stands in for does. The velocity this request now
                    // carries belongs to the script door, `ScenePresence.LocalTeleport`
                    // (1909), which `osLocalTeleportAgent` reaches; Q511c bound that
                    // door and gave it its own handler and its own
                    // `ServerTeleport::RequestLocalTeleport` variant rather than
                    // this request, so the zero stays the viewer's own and
                    // `docs/found/Q511b.md`'s open gap is closed by a path of its
                    // own.
                    velocity: [0.0; 3],
                    look_at: request.look_at,
                    half_height: request.half_height,
                    default_landing: request.default_landing,
                    size_x: request.size_x,
                    size_y: request.size_y,
                    flags: request.flags,
                },
            ),
            |stored| {
                Ok(SceneReply::Moved(ferroan_client::SceneMove {
                    position: stored.pose.position,
                    look_at: stored.look_at,
                    flags: stored.flags,
                }))
            },
        ),
        SceneCall::TeleportLureRequest { lure_id, flags } => {
            // The lure's arrival half (Q863). The pin's handler is void and its
            // refusals are packets, so this posts and answers nothing:
            // `LureModule.OnTeleportLureRequest` 192-201 parses the lure id and
            // calls `Scene.RequestTeleportLocation`, whose presence leg and
            // sink the frame already holds for Q482c's server-initiated
            // teleports.
            queued(frame.teleport_lure_request(agent, lure_id, flags))
        }
        SceneCall::Complete(pose) => answered(
            frame.complete_hop(
                agent,
                ferroan_scene::HopReturn {
                    position: pose.position,
                    look_at: pose.look_at,
                    data: ferroan_scene::ReturnData {
                        velocity: pose.velocity,
                        far: pose.far,
                        body_rotation: pose.body_rotation,
                        head_rotation: pose.head_rotation,
                        control_flags: pose.control_flags,
                        always_run: pose.always_run,
                        animations: scene_animations(pose.animations),
                    },
                    // `Unpack` (892–908) read the four keys back at the PUT;
                    // the frame's receiver lands them once the pose is stored
                    // (Q571i).
                    attachments: cross_attachments(pose.attachments),
                    // The crossing's group restore, resolved at the PUT against
                    // the membership the group service answers (`ScenePresence.cs`
                    // 5462–5479). `None` for a teleport, which carries no group
                    // and so leaves the presence's own cached active group alone
                    // (Q762).
                    active_group: pose.active_group,
                },
            ),
            |stored| Ok(pose_reply(stored)),
        ),
        SceneCall::Arrive(pose, look_at) => {
            scene_call_arrival(frame, agent, pose, look_at, viewer_address, None)
        }
        SceneCall::InitialLand => answered(frame.initial_land(agent), |()| Ok(SceneReply::Applied)),
        // `ClientSendDetailedEstateData` (Q715): the frame queues the
        // `estateupdateinfo` packet and the four `setaccess` lists onto this
        // viewer's own feed before it answers, so the post is applied and the
        // count carries nothing the circuit reads. The gate ran in the
        // login-scene closure, as the pin's runs in `HandleEstateOwnerMessage`
        // before it raises the event.
        SceneCall::EstateInfoRequest { invoice } => {
            answered(frame.estate_floater(agent, invoice), |_queued| {
                Ok(SceneReply::Applied)
            })
        }
        SceneCall::EstateChangeInfo(_) => {
            // The login-scene closure routes this call to
            // `ferroan_region::estate_change_info::estate_change_write`, which
            // asks the pin's 11265 gate before the write; the arm keeps the
            // match exhaustive and refuses if it is reached directly, where
            // there is no gate to ask and no staff state to ask it with.
            SceneAnswer::Ready(Err(SceneRefused))
        }
        SceneCall::Telehub(_) => {
            // The same shape for Q743's `telehub`: the login-scene closure
            // routes it to `ferroan_region::telehub::estate_telehub`, which asks
            // the pin's 11274 gate before the queue send; the arm keeps the
            // match exhaustive and refuses if it is reached directly, where
            // there is no gate to ask and no staff state to ask it with.
            SceneAnswer::Ready(Err(SceneRefused))
        }
        SceneCall::EstateRestart(_)
        | SceneCall::EstateTeleportHomeOne { .. }
        | SceneCall::EstateTeleportHomeAll => {
            // Q726's three estate commands keep the match exhaustive the same
            // way: the login-scene closure routes `restart` to the restart
            // worker's schedule and the two home raises to
            // `ferroan_region::estate`'s home methods, each behind the pin's
            // `CanIssueEstateCommand` gate; an arm reached directly has no gate
            // to ask and no staff state to ask it with, so it refuses.
            SceneAnswer::Ready(Err(SceneRefused))
        }
        SceneCall::Read => answered(frame.presence(agent), |stored| {
            Ok(stored.map_or(SceneReply::Missing, pose_reply))
        }),
        SceneCall::Departure => answered(frame.departure(agent), |departure| {
            let departure = departure.map_or(
                ferroan_client::SceneDeparture {
                    flying: false,
                    pose: ferroan_client::HopPose::default(),
                    attachments: Vec::new(),
                },
                |departure| ferroan_client::SceneDeparture {
                    flying: departure.flying,
                    pose: ferroan_client::HopPose {
                        always_run: departure.always_run,
                        center: departure.camera_center,
                        head_rotation: departure.head_rotation,
                        body_rotation: departure.body_rotation,
                        animations: agent_animations(departure.animations),
                    },
                    // `CopyAttachments` 315–345: what the departing frame
                    // wore answers here and rides out as `attach_objects`.
                    attachments: departure_attachments(departure.attachments),
                },
            );
            Ok(SceneReply::Departure(departure))
        }),
        SceneCall::Places(ids) => answered(frame.chat_positions(&ids), |places| {
            Ok(SceneReply::Places(places))
        }),
        // Q836's viewer chat: the listen match and the pose lookup in one
        // round trip, the match first, so the script hears the line before the
        // circuit serves the avatars with the poses it answers.
        SceneCall::ViewerChat(chat, ids) => answered(frame.viewer_chat(chat, &ids), |places| {
            Ok(SceneReply::Places(places))
        }),
        SceneCall::AgentUpdate(update) => queued(frame.agent_update(agent, motion_of(update))),
        SceneCall::AlwaysRun(always_run) => queued(frame.set_always_run(agent, always_run)),
        SceneCall::InTransit(transit, local_transit) => {
            queued(frame.set_in_transit(agent, transit, local_transit))
        }
        SceneCall::AgentAnimation(changes) => queued(frame.agent_animation(agent, changes)),
        SceneCall::ViewerEffect(effects) => queued(frame.viewer_effect(agent, effects)),
        SceneCall::SetAppearance(input) => queued(frame.set_appearance(agent, input)),
        SceneCall::NowWearing(rows) => queued(frame.now_wearing(agent, rows)),
        SceneCall::HandshakeReply(flags) => queued(frame.handshake_reply(agent, flags)),
        SceneCall::ParcelRequest(query) => answered(
            frame.parcel_request(
                agent,
                ferroan_scene::parcels::PropertiesRequest {
                    west: query.west,
                    south: query.south,
                    east: query.east,
                    north: query.north,
                    sequence_id: query.sequence_id,
                    snap_selection: query.snap_selection,
                },
            ),
            |()| Ok(SceneReply::Applied),
        ),
        SceneCall::PropertiesFamily {
            object_id,
            request_flags,
        } => queued(frame.properties_family(agent, object_id, request_flags)),
        SceneCall::ObjectSelect(local_ids) => queued(frame.object_select(agent, local_ids)),
        SceneCall::DeRezDelete {
            destination_id,
            local_ids,
        } => queued(frame.derez_delete(agent, destination_id, local_ids)),
        SceneCall::DeRezTake {
            take_copy,
            destination_id,
            local_ids,
        } => queued(frame.derez_take(agent, take_copy, destination_id, local_ids)),
        SceneCall::ObjectAdd(request) => queued(frame.object_add(agent, rez_of(request))),
        SceneCall::RezObject(rez) => queued(frame.rez_object(
            ferroan_scene::inventory_rez::RezObjectRequest {
                attachment: None,
                agent,
                item_id: rez.item_id,
                group: rez.group,
                ray_start: rez.ray_start,
                ray_end: rez.ray_end,
                ray_target: rez.ray_target,
                ray_end_is_intersection: rez.ray_end_is_intersection,
                rez_selected: rez.rez_selected,
            },
        )),
        SceneCall::InventoryOffer(offer) => queued(frame.offer_item(agent, offer)),
        SceneCall::InventoryResponse(packet) => queued(frame.response_item(agent, packet)),
        SceneCall::InventoryMove(items) => queued(frame.inventory_move_items(agent, items)),
        SceneCall::InventoryRemove(items) => queued(frame.inventory_remove_items(agent, items)),
        SceneCall::InventoryCreate(item) => queued(frame.inventory_create_item(agent, item)),
        SceneCall::InventoryFolder(op) => queued(frame.inventory_folder_op(agent, op)),
        SceneCall::InventoryUpdate(items) => queued(frame.inventory_update_items(agent, items)),
        SceneCall::InventoryCopy(items) => queued(frame.inventory_copy_items(agent, items)),
        SceneCall::InventoryLink(link) => queued(frame.inventory_link_items(agent, link)),
        // Q929's two, admitted onto the same bounded queue as the move and the
        // removal above and answered the same way: `queued` is `SceneAnswer::Ready`
        // carrying `Applied`, which is what the circuit tells the viewer for a
        // post it took. Neither raises anything back — the pin's two handlers send
        // the client nothing — so the viewer's only witness is the item's own row
        // and the next login's gesture list.
        SceneCall::ActivateGestures(items) => queued(frame.activate_gestures(agent, items)),
        SceneCall::DeactivateGestures(items) => queued(frame.deactivate_gestures(agent, items)),
        SceneCall::ObjectName(edits) => queued(frame.object_name(agent, edits)),
        SceneCall::ObjectDescription(edits) => queued(frame.object_description(agent, edits)),
        SceneCall::ObjectSaleInfo(blocks) => queued(frame.object_sale_info(agent, blocks)),
        SceneCall::ObjectBuy { category, blocks } => {
            queued(frame.object_buy(agent, category, blocks))
        }
        SceneCall::ParcelPropertiesUpdate { local_id, args } => {
            queued(frame.parcel_properties_update(agent, local_id, args))
        }
        SceneCall::ParcelGodForceOwner { local_id, owner } => {
            queued(frame.parcel_god_force_owner(agent, local_id, owner))
        }
        SceneCall::ParcelGodMark { local_id } => {
            // The login-scene closure routes this call to [`god_mark_post`],
            // which resolves the two existence tests before the frame; the arm
            // keeps the match exhaustive and answers the shipped region's —
            // neither id configured, so the ini alert — if it is reached
            // directly, as [`SceneCall::AgentDataUpdateRequest`] does for the
            // groups bridge.
            queued(frame.parcel_god_mark(
                agent,
                local_id,
                ferroan_scene::parcels::god::LandManagementConfig::default(),
                false,
                false,
            ))
        }
        SceneCall::RequestGodlikePowers { godlike } => {
            queued(frame.request_godlike_powers(agent, godlike))
        }
        SceneCall::ParcelBuy(args) => queued(frame.parcel_buy(args)),
        SceneCall::ParcelSetOtherCleanTime { local_id, seconds } => {
            queued(frame.parcel_clean_time(agent, local_id, seconds))
        }
        SceneCall::ParcelObjectOwners { local_id } => {
            queued(frame.parcel_object_owners(agent, local_id))
        }
        SceneCall::ParcelFreeze { flags, target } => {
            queued(frame.parcel_freeze(agent, flags, target))
        }
        SceneCall::ParcelEject { flags, target } => {
            queued(frame.parcel_eject(agent, flags, target))
        }
        SceneCall::ParcelDwellRequest { local_id } => {
            queued(frame.parcel_dwell_request(agent, local_id))
        }
        SceneCall::ParcelDivide {
            west,
            south,
            east,
            north,
        } => queued(frame.parcel_divide(agent, west, south, east, north)),
        SceneCall::ParcelJoin {
            west,
            south,
            east,
            north,
        } => queued(frame.parcel_join(agent, west, south, east, north)),
        SceneCall::ParcelInfoRequest(parcel_id) => {
            queued(frame.parcel_info_request(agent, parcel_id))
        }
        SceneCall::ParcelReturnObjects {
            local_id,
            return_type,
            owner_ids,
            task_ids,
        } => queued(frame.parcel_return_objects(agent, local_id, return_type, owner_ids, task_ids)),
        SceneCall::ParcelAccessRequest { local_id } => {
            answered(frame.parcel_access_request(agent, local_id), |()| {
                Ok(SceneReply::Applied)
            })
        }
        SceneCall::ParcelAccessUpdate {
            flags,
            transaction_id,
            local_id,
            entries,
        } => queued(frame.parcel_access_update(agent, flags, transaction_id, local_id, entries)),
        SceneCall::ParcelBuyPass { local_id } => queued(frame.parcel_buy_pass(agent, local_id)),
        // `SetHome` (324, Q658b): the frame's one inbound slot and no answer,
        // as `ClientOnSetHome` (`LandManagementModule.cs` 2646-2696) returns
        // nothing. Every outcome is an alert, and the alert comes back from the
        // set-home worker through `Request::SetHomeAlert` rather than down this
        // leg, because the chain's last four reads are service calls.
        SceneCall::SetHome { position, look_at } => {
            queued(frame.set_home(agent, position, look_at))
        }
        SceneCall::ModifyTerrain(blocks) => queued(frame.modify_terrain(agent, blocks)),
        SceneCall::ParcelSelectObjects {
            local_id,
            request_type,
            return_ids,
        } => queued(frame.parcel_select_objects(agent, local_id, request_type, return_ids)),
        SceneCall::ParcelRelease { local_id } => queued(frame.parcel_release(agent, local_id)),
        SceneCall::ParcelReclaim { local_id } => queued(frame.parcel_reclaim(agent, local_id)),
        SceneCall::ParcelDeedToGroup { local_id, group_id } => {
            queued(frame.parcel_deed_to_group(agent, local_id, group_id))
        }
        // `ObjectAttach` (112, Q571c): the local id the viewer asked to wear,
        // the packet's `AttachmentPoint` with its `0x80` append bit still on,
        // and the circuit's own agent, which the frame reads as the wearer. One
        // post, no answer, as `Client_OnObjectAttach`
        // (`AttachmentsModule.cs` 1454–1503) returns nothing.
        SceneCall::ObjectAttach { local_id, point } => {
            queued(frame.object_attach(agent, local_id, point))
        }
        SceneCall::ObjectDeselect(local_ids) => queued(frame.object_deselect(local_ids)),
        // `ObjectDrop` (114, Q571d): the dropped local id and the circuit's
        // own agent, which the frame reads as the wearer. One post, no answer,
        // as `Client_OnObjectDrop` (`AttachmentsModule.cs` 1537–1546) returns
        // nothing.
        SceneCall::ObjectDrop(local_id) => queued(frame.object_drop(agent, local_id)),
        // `ObjectDetach` (113, Q571h): the local id the viewer detached from its
        // own attachment list, and the circuit's own agent, which the frame reads
        // as the wearer. One post, no answer, as `Client_OnObjectDetach`
        // (`AttachmentsModule.cs` 1505–1516) returns nothing; the frame's own
        // body refuses when the attachments module is not installed or the agent
        // has no presence.
        SceneCall::ObjectDetach(local_id) => queued(frame.object_detach(agent, local_id)),
        // `DetachAttachmentIntoInv` (397, Q571h): the item id the viewer asked to
        // detach into, a UUID rather than a local id, and the circuit's own
        // agent. One post, no answer, as `Client_OnDetachAttachmentIntoInv`
        // (`AttachmentsModule.cs` 1518–1534) returns nothing; the frame matches
        // the id against the worn group's `FromItemID` and refuses when the
        // module is not installed or the agent has no presence.
        SceneCall::DetachAttachmentIntoInv(item) => {
            queued(frame.detach_attachment_into_inv(agent, item))
        }
        // The viewer's two wear requests (395 and 396, Q571e1). The
        // login-scene closure routes both to `rez_single_attachment_post` and
        // `rez_multiple_attachments_post`, which ask the frame for the plan its
        // gates leave and post the rez that plan answers; the arms keep the
        // match exhaustive and post nothing if they are reached directly, as
        // `SceneCall::AgentDataUpdateRequest` does for the groups bridge.
        SceneCall::RezSingleAttachmentFromInv(_, _) => SceneAnswer::Ready(Ok(SceneReply::Applied)),
        SceneCall::RezMultipleAttachmentsFromInv(_) => SceneAnswer::Ready(Ok(SceneReply::Applied)),
        SceneCall::EconomyDataRequest => queued(frame.economy_data_request(agent)),
        SceneCall::MoneyBalance {
            client_session,
            request_agent,
            request_session,
            transaction_id,
        } => queued(frame.money_balance_request(
            agent,
            client_session,
            request_agent,
            request_session,
            transaction_id,
        )),
        SceneCall::RequestPayPrice { object_id } => {
            queued(frame.request_pay_price(agent, object_id))
        }
        SceneCall::SitRequest { target, offset } => {
            queued(frame.sit_request(agent, target, offset))
        }
        SceneCall::AgentSit => queued(frame.agent_sit(agent)),
        // Q809: the granter's viewer answered a permission question. The pin's
        // handler is void (`LSLSystemAPI.cs` 3301-3322), the grant and the
        // `run_time_permissions` post are the frame's, and the post rides the
        // script thread's never-wait channel, so this is one post and no
        // answer — a full inbound queue refuses it and the question stays
        // open, which is the pin's shape for an answer that arrives after the
        // question ended.
        SceneCall::ScriptAnswer {
            task_id,
            item_id,
            questions,
        } => queued(frame.script_answer(agent, task_id, item_id, questions)),
        // Q846's three viewer packets. All three are one post and no answer:
        // the pin's handlers return void, and the one thing that goes back out
        // — the answer to a `GetScriptRunning` — leaves from inside the frame
        // (`Scene::get_script_running`), not down this channel. A shipped
        // region answers it as the LLSD element `IEventQueue.ScriptRunningEvent`
        // through the sink `startup.rs` 1953–1967 installs over
        // `CapsRegistry::enqueue_raw_for`; the `ScriptRunningReply` packet is
        // the branch the pin takes only where the region holds no event queue
        // (`LLClientView.cs` 3697–3717), and the one this frame takes when no
        // sink is installed (`scene_script_control.rs` 222–236). A full inbound
        // queue refuses the post, which at the pin is the same silence a
        // refusal produces.
        SceneCall::GetScriptRunning { object_id, item_id } => {
            queued(frame.get_script_running(agent, object_id, item_id))
        }
        SceneCall::SetScriptRunning {
            object_id,
            item_id,
            running,
        } => queued(frame.set_script_running(agent, object_id, item_id, running)),
        SceneCall::ScriptReset { object_id, item_id } => {
            queued(frame.reset_script(agent, object_id, item_id))
        }
        // Q930: the viewer's "Release Keys". `HandleForceScriptControlRelease`
        // (`LLClientView.cs` 9614-9617) reads no field of the packet and its one
        // subscriber is the agent's own `ScenePresence` (1372), so the arm is
        // the frame's post and nothing else: the presence's
        // `HandleForceReleaseControls` (6542-6576) drops every registration,
        // sends one `ScriptControlChange` of `int.MaxValue` back, clears the
        // take-control bit off this presence's own script grants, and stands
        // an object sitter up while a ground sitter keeps its seat. A full
        // inbound queue refuses the post, which at the pin is the same silence
        // a refusal produces.
        SceneCall::ForceScriptControlRelease => queued(frame.force_script_control_release(agent)),
        SceneCall::MultipleObjectUpdate(edits) => {
            queued(frame.object_change(agent, edits_of(edits)))
        }
        SceneCall::Objects(ids) => answered(frame.request_objects(agent, ids), |()| {
            Ok(SceneReply::Applied)
        }),
        SceneCall::PrimAppearance(edits) => {
            queued(frame.prim_appearance(agent, appearances_of(edits)))
        }
        SceneCall::PrimFlags(update) => queued(frame.prim_flags(agent, flag_of(update))),
        SceneCall::PrimPermissions(edits) => {
            queued(frame.prim_permissions(agent, permissions_of(edits)))
        }
        SceneCall::ObjectLink { parent, children } => {
            queued(frame.object_link(agent, parent, children))
        }
        SceneCall::ObjectDelink(local_ids) => queued(frame.object_delink(agent, local_ids)),
        // Q837's three grab packets (P4.20a): the circuit decodes the touched
        // part and the packet's first surface block, and the frame's apply
        // arms post the pin's `touch_start`, `touch` and `touch_end` to the
        // script thread without waiting. One post, no answer, as the pin's
        // handlers return void.
        SceneCall::ObjectGrab { local_id, surface } => {
            queued(frame.object_grab(agent, local_id, grab_surface_of(surface)))
        }
        SceneCall::ObjectGrabUpdate {
            object_id,
            grab_position,
            surface,
        } => queued(frame.object_grab_update(
            agent,
            object_id,
            grab_position,
            grab_surface_of(surface),
        )),
        SceneCall::ObjectDeGrab { local_id, surface } => {
            queued(frame.object_de_grab(agent, local_id, grab_surface_of(surface)))
        }
        // Q859's three spin packets (P5.106): the circuit decodes the grabbed
        // part's uuid and, for the update, the packet's own rotation. The frame
        // holds the turn and the drag, so each is one post and no answer, as
        // the pin's three handlers return void.
        SceneCall::ObjectSpinStart { object_id } => {
            queued(frame.object_spin_start(agent, object_id))
        }
        SceneCall::ObjectSpinUpdate {
            object_id,
            rotation,
        } => queued(frame.object_spin_update(agent, object_id, rotation)),
        SceneCall::ObjectSpinStop { object_id } => queued(frame.object_spin_stop(agent, object_id)),
        SceneCall::ObjectDuplicate {
            group_id,
            offset,
            flags,
            local_ids,
        } => queued(frame.object_duplicate(agent, group_id, offset, flags, local_ids)),
        // `ObjectDuplicateOnRay` (91, Q864): the ray's two ends, the target
        // prim's uuid and the packet's two copy flags beside every block's
        // local id. `HandleObjectDuplicateOnRay` (`LLClientView.cs`
        // 10079–10098) folds the group through the membership cache and then
        // walks the blocks, invoking `Scene.doObjectDuplicateOnRay` once per
        // block, so the post carries the whole packet. `BypassRaycast` and
        // `RayEndIsIntersection` are arguments of that body and it reads
        // neither, so they do not ride. One post, no answer, as the pin's
        // handler returns void.
        SceneCall::ObjectDuplicateOnRay {
            group_id,
            flags,
            ray_start,
            ray_end,
            ray_target,
            copy_centers,
            copy_rotates,
            local_ids,
        } => queued(frame.object_duplicate_on_ray(
            agent,
            group_id,
            flags,
            ray_start,
            ray_end,
            ray_target,
            copy_centers,
            copy_rotates,
            local_ids,
        )),
        // `ObjectOwner` (100, Q757): the header's new owner and group and
        // every local id the packet listed, in its own order. The gate that
        // refuses a deed and the walk that answers the asker both run in the
        // frame, so one post carries the whole request. One post, no answer,
        // as `Scene.ObjectOwner` (`Scene.Inventory.cs` 3581–3653) returns
        // nothing and `HandleObjectOwner` (`LLClientView.cs` 11536–11547)
        // invokes it without waiting.
        SceneCall::ObjectOwner {
            owner_id,
            group_id,
            local_ids,
        } => queued(frame.object_owner(agent, owner_id, group_id, local_ids)),
        SceneCall::AgentDataUpdateRequest => {
            // The login-scene closure routes this call to the groups bridge
            // before it reaches the frame; the arm keeps the match exhaustive
            // and answers with no group if it is reached directly.
            SceneAnswer::Ready(Ok(SceneReply::Missing))
        }
        SceneCall::GroupChat(_) => {
            // Q753: the same routing. A group chat session's four dialogs are
            // answered by the module over the caps registry's event queues and
            // carry no reply, so reaching the frame means no module was
            // installed — which is the shipped configuration, `[Groups]
            // MessagingModule` unset. The pin raises `OnInstantMessage` with no
            // handler in that case and the viewer is given nothing, so the
            // answer is the post's own: accepted, nothing to read back.
            SceneAnswer::Ready(Ok(SceneReply::Applied))
        }
        SceneCall::PrivateMessage(_) => {
            // Q943: the same routing, and the same shape of absence. The pin's
            // first line in `OnInstantMessage` is the null transfer-module guard
            // (143-144): with no `IMessageTransferModule` the module returns,
            // nothing is delivered and the sender is given nothing, which
            // `InstantMessageModule.RegionLoaded` (77-97) logs once as "No
            // message transfer module, IM will not work!". Ferroan's transfer
            // module is the frame and a region always has one, so reaching this
            // arm means the dispatch closure did not route the post, and the
            // answer is the post's own: accepted, nothing to read back.
            SceneAnswer::Ready(Ok(SceneReply::Applied))
        }
        SceneCall::GroupNoticeSend(_) => {
            // Q942: the same routing again. A group notice is answered by the
            // groups module over the groups connector — `GroupsModule.cs`
            // 427-533 — and carries no reply of its own, so reaching the frame
            // means no connector was installed. The pin's arm returns at 347-348
            // with no client, or at 436 with a membership that is not there, and
            // gives the viewer nothing either way, so the answer is the post's
            // own: accepted, nothing to read back.
            SceneAnswer::Ready(Ok(SceneReply::Applied))
        }
        SceneCall::GroupNoticeAttachment(_) => {
            // Q771: the same routing a third time. The accept and decline arms
            // (`GroupsModule.cs` 535-587 and 589-648) are read by the groups
            // module over the groups connector and carry no reply of their own;
            // the two things they do send the viewer — the create-update at 586
            // or 647 and the refusal alert at 582 — travel this client's feed
            // from the region's worker. Reaching the frame means no connector was
            // installed, which is the pin's own silence at 537 and 591 when
            // notices are off, so the answer is the post's own: accepted, nothing
            // to read back.
            SceneAnswer::Ready(Ok(SceneReply::Applied))
        }
        // Q758's four group requests, and Q762's (366), take the same routing as
        // the 386 above: the login-scene closure answers them from the groups
        // bridge, which is where the pin's `GroupsModule` does it too, and the
        // frame holds no group record of its own. Each arm answers with nothing
        // if the call is reached directly, which is the pin's module-null shape —
        // no packet, no error, and the viewer's request simply goes unanswered
        // (`LLClientView.cs` 11808-11809, 11848-11849, 11883-11884 and
        // 11943-11944; the names handler is the module's own method at
        // `GroupsModule.cs` 323, so its registration at 8534 is the test and
        // there is no null to read).
        // Q767's two group notice packets take the same routing as the four
        // above: `HandleGroupNoticesListRequest` and `HandleGroupNoticeRequest`
        // (`LLClientView.cs` 12135-12167 and 12169-12176) each return at their
        // `m_GroupsModule is null` test and send nothing, so the login-scene
        // closure answers them from the groups connector and the frame holds no
        // group record of its own. Each arm answers with nothing if the call is
        // reached directly, which is that same module-null shape. The row's third
        // packet, `HandleSetGroupAcceptNotices` (12105-12115), is routed by the
        // arm below: P5.24c (Q759) names that handler and owns it.
        // Q763's two role reads take the same routing again:
        // `HandleGroupRoleDataRequest` and `HandleGroupRoleMembersRequest`
        // (`LLClientView.cs` 11987-12022 and 12024-12068) each return at their
        // `m_GroupsModule is null` test and send nothing, so the login-scene
        // closure answers them from the groups connector and the frame holds no
        // role record of its own.
        SceneCall::ActivateGroup(_)
        | SceneCall::GroupMembers(_)
        | SceneCall::GroupNames(_)
        | SceneCall::GroupProfile(_)
        | SceneCall::GroupRoleData(_)
        | SceneCall::GroupRoleMembers(_)
        | SceneCall::GroupTitles(_)
        | SceneCall::GroupNoticesList(_)
        | SceneCall::GroupNotice(_) => SceneAnswer::Ready(Ok(SceneReply::Missing)),
        // Q759's three group writes take the same routing as the six above: the
        // login-scene closure answers them from the groups bridge, which is
        // where the pin's `GroupsModule` does it too, and the frame holds no
        // group record of its own. Each arm answers with nothing if the call is
        // reached directly, which is the pin's module-null shape
        // (`LLClientView.cs` 12072-12073, 12090-12091 and 12107-12108): no
        // packet, no error, and the viewer's request simply goes unanswered.
        SceneCall::CreateGroup { .. }
        | SceneCall::UpdateGroupInfo { .. }
        | SceneCall::SetGroupAcceptNotices { .. } => SceneAnswer::Ready(Ok(SceneReply::Missing)),
        // Q760's invite and the two dialogs that answer one take the same
        // routing: `HandleInviteGroupRequest` (`LLClientView.cs` 12247-12260)
        // returns at its `m_GroupsModule is null` test (12249) and sends nothing,
        // and `GroupsModule.OnInstantMessage`'s invitation arm (358-421) reads
        // every invite through `m_groupData`, which no region without the module
        // has. The login-scene closure answers both from the groups bridge and
        // the frame holds no group record of its own, so each arm answers with
        // nothing if the call is reached directly — the same module-null shape,
        // and for the dialogs the same result the pin's 363-367 reaches for an
        // invite id no row names: no packet, no error, and the viewer's request
        // simply goes unanswered.
        SceneCall::InviteGroup { .. } | SceneCall::GroupInviteResponse { .. } => {
            SceneAnswer::Ready(Ok(SceneReply::Missing))
        }
        // Q860's (261) generic messages take the same routing: the login-scene
        // closure answers them from the profiles bridge, which is where the pin's
        // `UserProfileModule` does it too, and the frame holds no profile record
        // of its own. That closure returns before it falls through to this
        // match, so on the production route the arm below is never reached and
        // stands to keep the match exhaustive; reached directly, it answers with
        // nothing, which is the pin's shape for a module that registered nothing
        // — no `[UserProfiles] ProfileServiceURL`, or one that is empty: no
        // packet, no error, and the viewer's request simply goes unanswered
        // (`LLClientView.cs` 8985-8986).
        SceneCall::GenericMessage { .. } => SceneAnswer::Ready(Ok(SceneReply::Missing)),
        // Q861's four profile writes belong to `UserProfileModule` as much as
        // the (261) above does — the same connector, the same cache and the same
        // one subscriber (429-450) — and the frame holds no profile record of
        // its own for any of them, so the same answer stands for the same reason.
        SceneCall::AvatarNotesUpdate(_)
        | SceneCall::ClassifiedDelete(_)
        | SceneCall::PickDelete(_)
        | SceneCall::UpdateUserInfo(_) => SceneAnswer::Ready(Ok(SceneReply::Missing)),
        // Q921's (399). `circuit_dispatch` answers it before the frame is
        // reached, and the frame holds no profile connector to ask, so the arm
        // that stands here to keep the match exhaustive gives the answer
        // `user_preferences.rs` gives for a region with no subscriber: the pin's
        // `HandleUserInfoRequest` `else` (9549-9553), which is a packet and not a
        // silence, and unlike Q861's four above it is not `[UserProfiles]
        // ProfileServiceURL`'s absence that produces it.
        SceneCall::UserInfoRequest => SceneAnswer::Ready(Ok(user_preferences::no_subscriber())),
        // Q921's (174), which `circuit_dispatch` answers before the frame is
        // reached — the write, the cache flush and the (169) the pin re-enters at
        // 1785 all read the profile connector — so this arm stands only to keep
        // the match exhaustive, and answers the (169) arm's silence: a region with
        // no subscriber has no `OnUpdateAvatarProperties` handler (429), so
        // `HandlerAvatarPropertiesUpdate`'s 9088-9089 null test returns and the
        // viewer hears nothing. `avatar_properties.rs` gives that answer.
        SceneCall::AvatarPropertiesUpdate(_) => SceneAnswer::Ready(Ok(SceneReply::Missing)),
        // Q927's (175), which `circuit_dispatch` answers before the frame is
        // reached — the write, the cache flush and the (169) the pin re-enters at
        // 1626 all read the profile connector — so this arm stands only to keep the
        // match exhaustive, and answers the (174) arm's silence above: 430 is the
        // third of the three subscriptions `OnNewClient` makes together at
        // 428-430, so a region with no subscriber has no
        // `OnAvatarInterestUpdate` handler either, 12419's `?.Invoke` finds an
        // empty delegate, and the viewer hears nothing. `avatar_properties.rs`
        // gives that answer.
        SceneCall::AvatarInterestsUpdate(_) => SceneAnswer::Ready(Ok(SceneReply::Missing)),
        // Q921's (43), which `circuit_dispatch` answers before the frame is
        // reached — the books, the cache and the profile service are all the
        // connector's and the frame holds none of them — so this arm stands only
        // to keep the match exhaustive, and answers the (169) arm's silence above:
        // a region with no subscriber has no `OnClassifiedInfoRequest` handler
        // (435), so `HandleClassifiedInfoRequest` (`LLClientView.cs` 12289-12295)
        // invokes an empty delegate and the viewer hears nothing.
        // `classified_info.rs` gives that answer.
        SceneCall::ClassifiedInfoRequest(_) => SceneAnswer::Ready(Ok(SceneReply::Missing)),
        // Q866's five group finance and vote requests take no routing: the
        // circuit posts them and the answer is this arm. The pin's five
        // handlers (`LLClientView.cs` 11815-11844) invoke events that no
        // module subscribes at Pin10 `7dbaf74dd6` in any configuration — the
        // declarations are `IClientAPI.cs` 1007-1015 and `LLClientView.cs`
        // 269-277, and nothing in the tree joins one — and the five `Send*`
        // methods that would answer them are dead (1496 and 1552 commented
        // out "not in use and broken"; 1613, 1636 and 1669 with no caller),
        // so the pin's answer to the (353), (355), (357), (359) and (361) is
        // silence, with or without a money server. The money server that
        // would subscribe is Q38b to Q38h.
        SceneCall::GroupAccountSummary(_)
        | SceneCall::GroupAccountDetails { .. }
        | SceneCall::GroupAccountTransactions { .. }
        | SceneCall::GroupActiveProposals { .. }
        | SceneCall::GroupVoteHistory { .. } => SceneAnswer::Ready(Ok(SceneReply::Missing)),
        // `GroupsModule.SendScenePresenceUpdate` (1507-1527) is the one group
        // call the frame does own: it stores the title on the presence and
        // broadcasts when it changed and the presence is not a child. The
        // circuit posts it between the two packets an activate answers with,
        // where the pin runs it (`GroupsModule.cs` 1644), so it is one post and
        // no answer the circuit reads.
        SceneCall::GroupTitle(title) => queued(frame.group_title(agent, title)),
        // `LLClientView.SendAgentDataUpdate` (3164-3168) caches the id it is
        // handed and the circuit posts it here on the send's way (Q762). The
        // frame holds no client to cache it on, so the word rides on the
        // presence record and `Seat::active_group` reads it back for the cap's
        // zero-id fallback at `BunchOfCaps.cs` 2210. One post, no answer.
        SceneCall::ActiveGroup(group) => queued(frame.set_active_group(agent, group)),
        SceneCall::RequestOnlineNotification(_) => {
            // Q862: the login-scene closure routes this call to the presence
            // bridge before it reaches the frame, as
            // `PresenceModule.OnRequestOnlineNotification` answers it from the
            // presence connector and not from the scene. The frame holds no
            // presence record of its own to read, so the arm keeps the match
            // exhaustive and answers with nothing if the call is reached
            // directly, which is the pin's null `IPresenceService` reaching
            // `HandleGenericMessage`'s catch (`LLClientView.cs` 9008-9012): no
            // packet, no error, and the viewer's message simply goes unanswered.
            SceneAnswer::Ready(Ok(SceneReply::Missing))
        }
        SceneCall::FriendshipOffer(_) => {
            // Q914: the login-scene closure routes this call to the region's
            // friends module before it reaches the frame, as
            // `FriendsModule.OnInstantMessage` (667-696 at Pin10
            // `7dbaf74dd6d4c520d31875b7e37a31fade29323a`) answers it from the
            // friends service and from the frame's own per-agent sends and not
            // from the scene. The frame holds no friend list of its own, so the
            // arm keeps the match exhaustive and answers with nothing if the call
            // is reached directly — the same shape Q862's arm above gives, and
            // the same outcome the pin's null `IFriendsService` reaches.
            SceneAnswer::Ready(Ok(SceneReply::Missing))
        }
        SceneCall::FriendshipAccept { .. } => {
            // The same routing as `FriendshipOffer` above, for the same reason.
            // This is the one of the three whose answer carries a packet — the
            // (322) `AddFriendship` writes at 757 — and a call reached directly
            // would have no module to write it from.
            SceneAnswer::Ready(Ok(SceneReply::Missing))
        }
        SceneCall::FriendshipDecline { .. } => {
            // The same routing as `FriendshipOffer` above, for the same reason.
            // `OnDenyFriendRequest` (775-802) answers no packet, so this arm's
            // `Missing` is what the pin's own nothing looks like from here.
            SceneAnswer::Ready(Ok(SceneReply::Missing))
        }
        SceneCall::TerminateFriendship { .. } => {
            // Q972: the same routing again, for the same reason.
            // `FriendsModule.RemoveFriendship` (804-832) answers the caller a
            // (300) and the friend one through the frame, and neither comes off
            // the scene's own state, so a call reached here directly has no module
            // to write either from.
            SceneAnswer::Ready(Ok(SceneReply::Missing))
        }
        SceneCall::GrantUserRights { .. } => {
            // Q972: the same routing again. `FriendsModule.GrantRights`
            // (891-946) reads the caller's list out of the module's own cache and
            // writes the caller a (321), so the frame holds nothing to answer it
            // with either.
            SceneAnswer::Ready(Ok(SceneReply::Missing))
        }
        SceneCall::AvatarPicker { .. } => {
            // Q920: the login-scene closure routes this call to the people-search
            // bridge before it reaches the frame, as
            // `UserManagementModule.HandleAvatarPickerRequest`
            // (`UserManagementModule.cs` 240-247 at Pin10
            // `7dbaf74dd6d4c520d31875b7e37a31fade29323a`) answers it from the
            // account service and the name cache and not from the scene. The frame
            // holds no people record of its own to read, so the arm keeps the
            // match exhaustive.
            //
            // Its answer is the empty list and not
            // [`SceneReply::Missing`], and the difference is the pin's own guard
            // rather than a preference: `GetUserData` returns
            // `new List<UserData>()` at 278-279 when the module has no account
            // service, and `SendAvatarPickerReply` then sends a (28) whose count
            // byte is zero and whose length is 43 (`LLClientView.cs`
            // 3106-3112) — a packet the viewer reads as "nobody matched", and not
            // the absence of a packet.
            //
            // This arm's answer is **not** the disabled module's, and the two are
            // easy to run together now that the gate exists. A region whose
            // `[Modules] UserManagementModule` names no module, or carries no
            // `[Modules]` section at all, has no subscriber for a (26) and
            // `circuit_dispatch.rs` answers `SceneReply::Missing` ahead of this
            // match — that is the pin's silence, TB427's shape and a value naming
            // neither module's, and it puts no (28) on the wire. Reaching *this*
            // arm instead means the closure was never installed, and the honest
            // answer is the one a region with no account service gives.
            SceneAnswer::Ready(Ok(SceneReply::AvatarPicker(Vec::new())))
        }
        SceneCall::SetRegionInfo(_) => {
            // The login-scene closure routes this call to the region's write
            // queue before it reaches the frame; the arm keeps the match
            // exhaustive and refuses if it is reached directly, where there
            // is no queue to hand the write to.
            SceneAnswer::Ready(Err(SceneRefused))
        }
        SceneCall::SetTerrainTextures(_) | SceneCall::SetTerrainHeights(_) => {
            // The same routing as `SetRegionInfo` above, for the same reason:
            // Q621's two (260) terrain methods go through the region's write
            // queue, which the login-scene closure installs before the frame
            // sees the call. Reaching this arm means the queue was never
            // installed, and there is no write to answer.
            SceneAnswer::Ready(Err(SceneRefused))
        }
        SceneCall::ChangeEstateCovenant(_) => {
            // The same routing again (Q724): `estatechangecovenantid` goes
            // through the region's write queue behind the estate gate, which
            // the login-scene closure installs before the frame sees the call.
            SceneAnswer::Ready(Err(SceneRefused))
        }
        // `HandleEstateCovenantRequest` (EstateManagementModule.cs
        // 1922-1924) answers the (203) request with the reply the frame builds
        // from the live model (Q724). No gate: the pin's case reads no
        // permission.
        SceneCall::EstateCovenantRequest => queued(frame.estate_covenant_request(agent)),
        SceneCall::SetRegionTerrain(_) => {
            // The same routing again for Q622's `setregionterrain`: the water
            // write mutates the one `RegionSettings` object the other three
            // paths carry, so it queues onto the same worker.
            SceneAnswer::Ready(Err(SceneRefused))
        }
        SceneCall::RefreshMapVisibility => {
            // The login-scene closure routes this call behind the estate gate
            // before it reaches the frame; the arm keeps the match exhaustive
            // and refuses if it is reached directly, where the gate has not
            // run.
            SceneAnswer::Ready(Err(SceneRefused))
        }
        SceneCall::BakeTerrain => {
            // The same routing for Q739's `terrain`/`bake`: the packet's
            // gate (LLClientView.cs 11236) and the handler's owner gate
            // (TerrainModule.cs 1551) run in the login-scene closure, which
            // this dispatcher does not carry. The arm keeps the match
            // exhaustive and refuses if it is reached directly, where
            // neither gate has run and the bake would write unasked.
            SceneAnswer::Ready(Err(SceneRefused))
        }
        SceneCall::RequestTerrain(_) => {
            // The same routing for Q737's `terrain`/`download filename`: the
            // packet's gate (LLClientView.cs 11236, the download's only one —
            // `HandleTerrainRequest` runs no owner gate) runs in the
            // login-scene closure, which this dispatcher does not carry. The
            // arm keeps the match exhaustive and refuses if it is reached
            // directly, where the gate has not run and the terrain would be
            // saved and offered to a viewer who never asked.
            SceneAnswer::Ready(Err(SceneRefused))
        }
        SceneCall::UploadTerrain(_) => {
            // The same routing for Q738's `terrain`/`upload filename`, which
            // the pin's `terrain` case (LLClientView.cs 11235-11262) gates on
            // the same ask as the download at 11236 — `HandleUploadTerrain`
            // (EstateManagementModule.cs 1826-1856) runs no gate of its own.
            // The arm keeps the match exhaustive and refuses if it is reached
            // directly, where the gate has not run and a viewer who may not
            // issue estate commands would get a `RequestXfer` and a place
            // held in the region.
            SceneAnswer::Ready(Err(SceneRefused))
        }
        // `RequestRegionInfo` (141, Q714) reaches the frame directly, with no
        // gate ahead of it. `HandleRequestRegionInfo`
        // (`LLClientView.cs` 11352-11356) invokes `OnRegionInfoRequest` and
        // `HandleRegionInfoRequest` (`EstateManagementModule.cs` 1894-1920)
        // reads no permission, so unlike the (260) methods above there is no
        // `CanIssueEstateCommand` to run and nothing for the login-scene
        // closure to intercept. The frame answers with one `RegionInfo` packet
        // to the viewer who asked.
        SceneCall::RequestRegionInfo => queued(frame.request_region_info(agent)),
        SceneCall::SetRegionDebug(_) => {
            // The login-scene closure routes this call too (Q741): it needs
            // the staff gate and the commands module's presence, which this
            // dispatcher does not carry. The arm keeps the match exhaustive
            // and refuses if it is reached directly, where neither is in hand.
            SceneAnswer::Ready(Err(SceneRefused))
        }
        SceneCall::CommitEstateTerrainTexture => {
            // `HandleCommitEstateTerrainTextureRequest`
            // (EstateManagementModule.cs 715–718) is the pin's empty handler:
            // its one line is the commented-out `sendRegionHandshakeToAll()`
            // (717), so a commit changes no setting and resends no handshake
            // (Q623, P5.18d). The case carries no estate gate
            // (LLClientView.cs 11092–11094), so unlike the gated terrain writes
            // and `refreshmapvisibility` above the login-scene closure does not
            // route this call and this arm is the handler: it answers without
            // touching the frame, as the empty handler does.
            SceneAnswer::Ready(Ok(SceneReply::Applied))
        }
        SceneCall::EstateAccessDelta(_) => {
            // The login-scene closure routes this call to the estate delta
            // handler before it reaches the frame (Q617); the arm keeps the
            // match exhaustive and refuses if it is reached directly, where
            // the gate and the manager list are not in hand.
            SceneAnswer::Ready(Err(SceneRefused))
        }
        SceneCall::EstateExperienceDelta(..) => {
            // The login-scene closure routes this call to the estate experience
            // delta handler before it reaches the frame (Q720); the arm keeps
            // the match exhaustive and refuses if it is reached directly, where
            // the outer gate, the worker's recheck and the fan-out facts are
            // not in hand.
            SceneAnswer::Ready(Err(SceneRefused))
        }
        SceneCall::SimulatorBlueBox(_) | SceneCall::EstateBlueBox(_) => {
            // The login-scene closure routes the two (260) blue-box cases to
            // `ferroan_region::estate_messages` before they reach the frame
            // (Q664): the packet's `CanIssueEstateCommand` gate
            // (LLClientView.cs 11166, 11176) runs there, where the staff
            // state lives, and the `instantmessage` raise needs the estate
            // handler the dispatcher does not carry. The arms keep the match
            // exhaustive and refuse if reached directly, where neither the
            // gate nor the handler is in hand.
            SceneAnswer::Ready(Err(SceneRefused))
        }
        // `HandleSoundTrigger` (`LLClientView.cs` 9516–9525) invokes
        // `OnSoundTrigger` with the circuit's agent id as the owner, the
        // object and the parent, so all three are this agent. The packet's own
        // three ids are never read.
        SceneCall::SoundTrigger {
            sound_id,
            gain,
            position,
            handle,
        } => queued(frame.trigger_sound(ferroan_scene::sound::TriggerSound {
            sound_id,
            owner_id: agent,
            object_id: agent,
            parent_id: agent,
            gain: f64::from(gain),
            position,
            handle,
        })),
        // Q735's Xfer machine: the circuit decodes the three viewer packets
        // (`LLClientView.cs` 10348-10370) and posts them; the chunks the
        // module answers with ride the viewer feed back, so these arms carry
        // no reply. The request's two readings are the circuit's at arrival,
        // as the post's doc records.
        SceneCall::XferRequest {
            xfer_id,
            file_name,
            task_throttle,
            ping_ms,
        } => queued(frame.xfer_request(agent, xfer_id, file_name, task_throttle, ping_ms)),
        SceneCall::XferConfirm { xfer_id, packet } => queued(frame.xfer_confirm(xfer_id, packet)),
        SceneCall::XferAbort { xfer_id } => queued(frame.xfer_abort(agent, xfer_id)),
        // Q738's upload: the viewer's `SendXferPacket` reaches the terrain
        // upload machine through the frame the same way the download's chunks
        // reach Q735's. The pin's `HandleSendXferPacket`
        // (`LLClientView.cs` 10354-10358) runs no gate at all — it invokes
        // `OnXferReceive`, whose one subscriber is the upload's own client
        // (`EstateManagementModule.cs` 1845) and whose handler matches the id
        // (`EstateTerrainXferHandler.cs` 89-90) — so this arm carries the agent
        // the circuit received the packet on and lets the frame answer it only
        // when that is the viewer the region's one place belongs to.
        SceneCall::XferUploadPacket {
            xfer_id,
            packet,
            data,
        } => queued(frame.xfer_upload_packet(agent, xfer_id, packet, data)),
        // Q856's task-inventory file: the viewer asked for one prim's contents.
        // The pin's handler (`LLClientView.cs` 10592-10596) runs no gate and the
        // region's own check — `CanEditObjectInventory`
        // (`PermissionsModule.cs` 1390-1403), which sets the two figures the
        // file's asset ids and its privileged mask are built from — runs on the
        // frame, so this arm carries the agent the packet arrived on and the
        // local id and posts both. The answer is the `ReplyTaskInventory` and the
        // registered file, which come back on the viewer's feed; this arm
        // carries no reply, as Q735's three do.
        SceneCall::RequestTaskInventory { local_id } => {
            queued(frame.request_task_inventory(agent, local_id))
        }
        // Q915's task-inventory move (P5.117): the (288)
        // `MoveTaskInventory` for one item out of one prim's contents into the
        // folder the viewer named. `HandleMoveTaskInventory`
        // (`LLClientView.cs` 10643-10650) reads `AgentData.FolderID`,
        // `InventoryData.LocalID` and `InventoryData.ItemID` and raises
        // `OnMoveTaskItem`; `Scene.cs` 3689 wires it to
        // `Scene.ClientMoveTaskInventoryItem` (`Scene.Inventory.cs`
        // 2082-2114), which resolves the prim, finds the row, puts
        // `CanCopyObjectInventory` (`PermissionsModule.cs` 2273-2309) over it
        // and builds the copy with `CreateAgentInventoryItemFromTask`
        // (1950-2023). All four read the store, so this arm carries the agent
        // the packet arrived on and the three ids and posts them, and the frame
        // thread runs them. It carries the circuit's own admission generation
        // beside them (Q915's design, point 1): the pin queues this handler on
        // the receiving client's `JobEngine` (`LLClientView.cs` 786, one engine
        // per view at 555), and the frame — which cannot see the circuit — needs
        // that identity to tell a drag of the seated circuit from one the
        // departing circuit still handles. The answer is not this arm's either:
        // `MoveTaskInventoryItem`'s 2067 gives the copy to the inventory
        // worker, whose add owes the mover an `UpdateCreateInventoryItem`
        // (711-715) and whose completion the frame applies to run 2069's
        // prim-side removal. Both come back on the viewer's feed, and this arm
        // carries no reply, as Q856's request above does.
        SceneCall::MoveTaskInventory {
            local_id,
            item_id,
            folder_id,
            generation,
        } => queued(frame.move_task_inventory(agent, local_id, item_id, folder_id, generation)),
        // Q939's asset transfer (P5.117): the viewer opened a notecard or a
        // script. `HandleTransferRequest` (`LLClientView.cs` 10192-10221 at
        // Pin10) reads the packet's source and branches on it, and the gate is
        // `HandleSimInventoryTransferRequestWithPermsCheck` (10223-10332); both
        // run on the frame, so this arm carries the packet's four fields and the
        // agent the packet arrived on. The answer is a `TransferInfo` and one or
        // more `TransferPacket`s on that viewer's feed, or silence: every
        // refusal in the gate is a bare `return`. This arm carries no reply, as
        // Q735's and Q856's do.
        SceneCall::TransferRequest {
            transfer_id,
            channel_type,
            source_type,
            params,
        } => queued(frame.transfer_request(agent, transfer_id, channel_type, source_type, params)),
        // Q939's (155) abort: `HandleTransferAbort` (11586-11588) is registered
        // at 8530 and empty, and `SendTransferAbort` (3318-3325) has no caller
        // in the tree. The post carries the packet to a frame arm that answers
        // nothing, so the packet is recognised rather than dropped unexamined.
        SceneCall::TransferAbort {
            transfer_id,
            channel_type,
        } => queued(frame.transfer_abort(agent, transfer_id, channel_type)),
        // Q897's new script: the viewer put a script into an object's Contents.
        // The pin's handler (`LLClientView.cs` 10652-10686) compares the
        // packet's `AgentData` with its own client and then invokes
        // `OnRezScript`, whose subscriber is the scene; the gate
        // (`PermissionsModule.cs` 2445-2470) and the write
        // (`SceneObjectPartInventory.cs` 1072-1108) run on the frame, and the
        // script's text is an asset the frame thread cannot fetch (D39), so
        // this arm carries the job the circuit decoded and posts it to the
        // frame's queue. The viewer's reply is the `SendPropertiesToClient`
        // (`Scene.Inventory.cs` 2584) the region puts on its feed, and this arm
        // carries no reply, as Q856's does not.
        SceneCall::RezScript(job) => queued(frame.rez_new_script(job)),
        // Q938's task-inventory delete: the (287)
        // `RemoveTaskInventory` for one item the viewer took out of one prim's
        // contents. `HandleRemoveTaskInventory` (`LLClientView.cs` 10637-10641)
        // reads `InventoryData.ItemID` and `InventoryData.LocalID` and raises
        // `OnRemoveTaskItem`; `Scene.cs` 3687 wires it to
        // `Scene.RemoveTaskInventory` (`Scene.Inventory.cs` 1899-1944), which
        // resolves the prim, puts `CanEditObjectInventory`
        // (`PermissionsModule.cs` 1390-1403) over it, finds the row and reads
        // the agent's Trash folder. The four are store reads and they run on the
        // frame thread, so this arm carries the agent the packet arrived on, the
        // two ids and the circuit's own admission generation and posts them, as
        // 288's arm above does. The answer is not this arm's either: the row goes
        // to the inventory worker, whose add owes the remover an
        // `UpdateCreateInventoryItem` (`Scene.Inventory.cs` 711-715 at 2067) and
        // whose completion the frame applies to run 1931's re-check, 1939's
        // prim-side removal and 1943's `SendPropertiesToClient`. Both come back
        // on the viewer's feed, and this arm carries no reply, as Q915's does.
        SceneCall::RemoveTaskInventory {
            local_id,
            item_id,
            generation,
        } => queued(frame.remove_task_inventory(agent, local_id, item_id, generation)),
        // Q885's viewer profile row (P5.47d): the (169)
        // `AvatarPropertiesRequest` for one avatar. `UserProfileModule
        // .RequestAvatarProperties`'s NPC arm (`UserProfileModule.cs` 1647-1655)
        // reads three fields off a presence this region holds and calls no
        // service, so the frame — which owns the bot — is the place that answers
        // it. `HandleAvatarPropertiesRequest` (`LLClientView.cs` 9060-9064) reads
        // the packet's `AgentData.AvatarID` and nothing else, so `target` is the
        // whole of the post and the agent the circuit received it on is not read
        // here.
        //
        // Q885 left the rest of the call to a later row, and Q921 answered it
        // from the login-scene closure rather than from here, because the resident
        // route reads four connectors — the profile service, the account service,
        // the groups module and the caps registry — and the frame has none of
        // them. The closure therefore answers **every** `AvatarProperties` call
        // now, unlike Q758's four group requests and Q860's four profile reads
        // above, which it answers only for the ids its own connectors hold, and
        // this arm is the frame-side door for a caller that reaches it directly.
        //
        // The closure does hold one thing before either: the module's
        // subscription, and not the answer. A region whose `[UserProfiles]`
        // section is missing or whose `ProfileServiceURL` is empty never
        // subscribed `RequestAvatarProperties` at `UserProfileModule.cs` 428, so
        // the packet has no handler and the viewer hears nothing;
        // `circuit_dispatch.rs` refuses the call there and this arm is reached
        // only for a subscribed region.
        //
        // The answer is the three `INPC` fields for a root NPC this region holds
        // and `Missing` for every other id, which is the pin's fall-through past
        // 1655 to the profile-service cache and the `AsyncPropsRequest` (1657
        // onward) — Q860's route and not this row's — and Ferroan's nothing on
        // this one.
        //
        // Q921 answers that fall-through, and it answers it from the login-scene
        // closure and not from here: `circuit_dispatch.rs` returns
        // `avatar_properties::avatar_properties_request` for every
        // `AvatarProperties` call, because the resident route reads four
        // connectors and the frame has none of them. This arm is what a caller
        // that reaches the frame directly gets, and it shares the reply builder
        // with the resident route's NPC leg (1647-1655) so the two cannot drift:
        // an NPC is an NPC whichever door the (169) came through, and
        // `avatar_properties.rs` asks `FindPresence` before the cache exactly as
        // this arm's caller does before its own.
        SceneCall::AvatarProperties { target } => {
            answered(frame.avatar_properties(target), move |profile| {
                Ok(npc_profile_reply(target, profile))
            })
        }
    }
}

/// 1647-1655's NPC answer: the three `INPC` fields off a root presence this
/// region holds, and the pin's 1648 null answered as `Missing`, which
/// `circuit_avatar_properties.rs` 190-192 maps to no packet at all.
///
/// Two callers and one builder. `scene_call`'s arm above is the frame-side door;
/// `avatar_properties.rs`'s `resident` is the (169) route, which asks
/// `FindPresence` at 1647 before it asks the cache at 1657 and so needs the same
/// three fields from the same presence. Q885 (row P5.47d) wrote the first and
/// Q921 the second, and the pin's two arms are one sender — 1650-1653 and
/// 1653-1655 are the same two calls with the same literals — so they are one
/// function here too.
pub(super) fn npc_profile_reply(
    target: Uuid,
    profile: Option<ferroan_scene::npc::NpcAvatarProfile>,
) -> SceneReply {
    profile.map_or(SceneReply::Missing, |profile| SceneReply::NpcProfile {
        target,
        about: profile.about,
        born: profile.born,
        image: profile.image,
    })
}

pub(super) fn flag_of(update: FlagUpdate) -> ferroan_scene::PrimFlagEdit {
    ferroan_scene::PrimFlagEdit::Flags {
        local_id: update.local_id,
        use_physics: update.use_physics,
        temporary: update.temporary,
        phantom: update.phantom,
        extra: update.extra.map(extra_of),
    }
}

pub(super) fn extra_of(extra: ExtraPhysicsUpdate) -> ferroan_scene::ExtraPhysics {
    ferroan_scene::ExtraPhysics {
        shape_type: extra.shape_type,
        density: extra.density,
        friction: extra.friction,
        restitution: extra.restitution,
        gravity_multiplier: extra.gravity_multiplier,
    }
}

/// God and the permission gate are decided on the frame. These two fields are placeholders.
pub(super) fn permissions_of(edits: Vec<PermissionUpdate>) -> Vec<ferroan_scene::PrimFlagEdit> {
    edits
        .into_iter()
        .map(|edit| ferroan_scene::PrimFlagEdit::Permissions {
            local_id: edit.local_id,
            field: edit.field,
            set: edit.set,
            mask: edit.mask,
            god: false,
            can_change: false,
        })
        .collect()
}

pub(super) fn appearances_of(edits: Vec<AppearanceUpdate>) -> Vec<ferroan_scene::AppearanceEdit> {
    edits
        .into_iter()
        .map(|edit| match edit {
            AppearanceUpdate::Texture { local_id, bytes } => {
                ferroan_scene::AppearanceEdit::Texture { local_id, bytes }
            }
            AppearanceUpdate::Shape { local_id, fields } => ferroan_scene::AppearanceEdit::Shape {
                local_id,
                fields: shape_of(fields),
            },
            AppearanceUpdate::Extra {
                local_id,
                kind,
                in_use,
                data,
            } => ferroan_scene::AppearanceEdit::Extra {
                local_id,
                kind,
                in_use,
                data,
                // A viewer's update carries no values of its own: the stored
                // part reads them back out of the payload, which is what
                // `ReadInUpdateExtraParam` does.
                floats: None,
            },
            AppearanceUpdate::Click { local_id, action } => {
                ferroan_scene::AppearanceEdit::Click { local_id, action }
            }
            AppearanceUpdate::Material { local_id, material } => {
                ferroan_scene::AppearanceEdit::Material { local_id, material }
            }
        })
        .collect()
}

pub(super) fn shape_of(fields: ShapeUpdate) -> ferroan_scene::ShapeFields {
    ferroan_scene::ShapeFields {
        path_begin: fields.path_begin,
        path_end: fields.path_end,
        path_scale_x: fields.path_scale_x,
        path_scale_y: fields.path_scale_y,
        path_shear_x: fields.path_shear_x,
        path_shear_y: fields.path_shear_y,
        path_skew: fields.path_skew,
        profile_begin: fields.profile_begin,
        profile_end: fields.profile_end,
        path_curve: fields.path_curve,
        profile_curve: fields.profile_curve,
        profile_hollow: fields.profile_hollow,
        path_radius_offset: fields.path_radius_offset,
        path_revolutions: fields.path_revolutions,
        path_taper_x: fields.path_taper_x,
        path_taper_y: fields.path_taper_y,
        path_twist: fields.path_twist,
        path_twist_begin: fields.path_twist_begin,
    }
}

pub(super) fn edits_of(edits: Vec<ObjectEdit>) -> Vec<ferroan_scene::PrimEdit> {
    edits
        .into_iter()
        .map(|edit| ferroan_scene::PrimEdit {
            local_id: edit.local_id,
            kind: edit.kind,
            data: edit.data,
        })
        .collect()
}

/// The circuit's decoded `SurfaceInfo` block as the frame's own type (Q837):
/// the scene crate cannot name the client's, the client depends on the scene,
/// not the other way, so the two types stand side by side with the same six
/// fields and the post converts one to the other, field for field.
pub(super) fn grab_surface_of(
    surface: Option<ferroan_client::ObjectSurface>,
) -> Option<ferroan_scene::GrabSurface> {
    surface.map(|surface| ferroan_scene::GrabSurface {
        uv_coord: surface.uv_coord,
        st_coord: surface.st_coord,
        face_index: surface.face_index,
        position: surface.position,
        normal: surface.normal,
        binormal: surface.binormal,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use ferroan_client::ReturnPose;
    use ferroan_client::{
        ArrivalConfig, CircuitExpect, CircuitServer, HomeFailedRead, HomeInfo, HomeOutcome,
        HomeSource, LandmarkAssetOutcome, LandmarkAssetSource, LandmarkRegionOutcome,
        LandmarkRegionSource, RegionHandleOutcome, RegionHandleSource, ServerTeleportHub,
        SourceHop, TeleportNameOutcome, TeleportNameSource, TeleportRegion, VIA_LOCATION,
        VIA_LOGIN,
    };
    use ferroan_protocol::msgs::{
        CompleteAgentMovement, RegionHandleRequest, RegionHandshake, RegionIDAndHandleReply,
        TeleportFailed, TeleportLandmarkRequest, TeleportLocal, TeleportLureRequest, TeleportStart,
        UseCircuitCode,
    };
    use ferroan_protocol::{Msg, build_packet, parse_packet};
    use ferroan_region::source_hop::HopLogin;
    use ferroan_scene::ServerTeleport;
    use std::future::Future;
    use std::pin::Pin;
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::sync::{Arc, Mutex};
    use std::time::{Duration, Instant};
    use tokio::net::UdpSocket;
    use tokio::sync::Notify;

    /// The lure id `fixtures/parcel-id/cases.txt` records as
    /// `lure x=4 y=8 z=2`: `Util.BuildFakeParcelID(ulong, uint, uint, uint)`
    /// (`Source/OpenSim.Framework/Util.cs` 2497-2507 at Pin10
    /// `7dbaf74dd6d4c520d31875b7e37a31fade29323a`) over the fixture's first
    /// region handle, which is what `LureModule.OnStartLure` 158-162 packs and
    /// what the packet a lured viewer sends carries back as its `LureID`.
    const LURE_ID: &str = "00000100-0000-0100-0400-020008000000";
    const LURE_HANDLE: u64 = 281474976776192;

    /// The converter keeps the six fields apart, each carrying its own value.
    /// Neither of the two suites that reach this path can: the pin library's
    /// grab datagrams fill every vector with `1 2 3`, so a swap of `UVCoord`
    /// and `STCoord` here is invisible to them, and the scene's replay builds
    /// `GrabSurface` directly and never crosses this function. The pin takes
    /// the two by name (`LLClientView.cs` 9890–9915) and `DetectParams`'
    /// write-only `SurfaceTouchArgs` setter stores `STCoord` as `touchST` and
    /// `UVCoord` as `touchUV` (`Helpers.cs` 169–188, at 181–182).
    #[test]
    fn the_grab_surface_converter_keeps_the_six_fields_apart() {
        let from = ferroan_client::ObjectSurface {
            uv_coord: [1.0, 2.0, 3.0],
            st_coord: [4.0, 5.0, 6.0],
            face_index: 7,
            position: [8.0, 9.0, 10.0],
            normal: [11.0, 12.0, 13.0],
            binormal: [14.0, 15.0, 16.0],
        };
        assert_eq!(
            super::grab_surface_of(Some(from)),
            Some(ferroan_scene::GrabSurface {
                uv_coord: [1.0, 2.0, 3.0],
                st_coord: [4.0, 5.0, 6.0],
                face_index: 7,
                position: [8.0, 9.0, 10.0],
                normal: [11.0, 12.0, 13.0],
                binormal: [14.0, 15.0, 16.0],
            })
        );
        assert_eq!(super::grab_surface_of(None), None);
    }

    /// Q854 (P5.101): the dispatch arm carries the circuit's agent and every
    /// block the packet had. Neither suite that reaches a move can: the
    /// circuit's tests stop at the `SceneCall` they post, and the scene's frame
    /// test starts from the `MoveItems` an arm would have handed over, so a
    /// deleted arm — or an agent taken from anywhere but this function's own
    /// parameter — stays green in both. The pin's handler builds each block
    /// with `c.m_agentId` as its owner (`LLClientView.cs` 10535) and
    /// `Scene.MoveInventoryItem` gives that same agent to `MoveItems` and to
    /// every read-back (`Scene.Inventory.cs` 1687), so the arm's `agent` is
    /// the whole of the identity a move carries and no block supplies another.
    #[test]
    fn the_inventory_move_arm_carries_the_circuits_agent_and_every_block() {
        let frame = ferroan_scene::TerrainFrame::start_without_map().expect("the frame");
        let mut inbox = frame
            .inventory_op_inbox()
            .expect("the frame hands out its inventory inbox");
        let mover = uuid::Uuid::from_u128(0x854_0001);
        let blocks = vec![
            ferroan_scene::inventory_ops::MoveItem {
                id: uuid::Uuid::from_u128(0x854_0040),
                folder: uuid::Uuid::from_u128(0x854_0010),
                name: "First".to_owned(),
            },
            ferroan_scene::inventory_ops::MoveItem {
                id: uuid::Uuid::from_u128(0x854_0041),
                folder: uuid::Uuid::from_u128(0x854_0011),
                name: String::new(),
            },
        ];
        let _answer = super::scene_call(
            &frame,
            mover,
            ferroan_client::SceneCall::InventoryMove(ferroan_scene::inventory_ops::MoveItems {
                items: blocks.clone(),
            }),
        );
        let job = inbox.try_recv().expect("the arm queued the move");
        // Q855 put both kinds of job on this one queue under one bound, so the
        // test says which kind the arm queued rather than reading fields off
        // the enum.
        let ferroan_scene::inventory_ops::OpJob::Move(job) = job else {
            panic!("a move call queues a move job");
        };
        assert_eq!(job.actor, mover, "the circuit's agent and not another");
        assert_eq!(job.items, blocks, "every block, in packet order");
        assert!(
            inbox.try_recv().is_err(),
            "one call is one job and not one per block"
        );
    }

    /// Q863's lure arrival through the region's own arm and into the frame's
    /// server-teleport door. The circuit's two tests stop at the posted
    /// `SceneCall` and `scene_lure.rs`'s two stop at the conversion, so
    /// neither reddens if this arm is deleted or if `teleport_lure_request`
    /// stops calling `server_teleport`; this one does. The pin's handler is
    /// void (`LureModule.cs` 192-201) and its refusals are packets, so what is
    /// asserted is the door's own record and not a reply beyond the circuit's
    /// `Applied`.
    ///
    /// The gate is installed first, as the region installs it at startup: the
    /// frame's field defaults to false, the pin's `m_Enabled` initializer
    /// (46), so a test that installs nothing proves the gate closed and not
    /// the arm. `a_region_that_disabled_the_lure_module_moves_nobody` below is
    /// the other side of the same install.
    #[test]
    fn the_lure_arm_carries_the_parsed_spec_to_the_server_teleport_door() {
        let frame = TerrainFrame::start_without_map().unwrap();
        frame
            .set_lure_module(true)
            .unwrap()
            .blocking_wait()
            .unwrap();
        let agent = Uuid::from_u128(7);
        frame
            .post_login(
                agent,
                ferroan_scene::Presence {
                    position: [128.0, 128.0, 25.0],
                    rotation: [0.0, 0.0, 0.0, 1.0],
                    velocity: [0.0, 0.0, 0.0],
                    control_flags: 0,
                    draw_distance: 255.0,
                },
                Uuid::nil(),
            )
            .unwrap()
            .blocking_wait()
            .unwrap();
        let seen: Arc<Mutex<Vec<(Uuid, ServerTeleport)>>> = Arc::new(Mutex::new(Vec::new()));
        let recording = Arc::clone(&seen);
        frame
            .set_server_teleport_sender(Arc::new(move |who, spec| {
                recording
                    .lock()
                    .unwrap_or_else(|poisoned| poisoned.into_inner())
                    .push((who, spec));
                true
            }))
            .unwrap()
            .blocking_wait()
            .unwrap();

        let answer = super::scene_call(
            &frame,
            agent,
            SceneCall::TeleportLureRequest {
                lure_id: Uuid::parse_str(LURE_ID).unwrap(),
                flags: 0x0000_020a,
            },
        );
        assert!(
            matches!(answer, SceneAnswer::Ready(Ok(SceneReply::Applied))),
            "a handler the pin leaves void still answers the circuit Applied"
        );

        // The post is applied on the frame thread and not here, so the door's
        // record is polled to a deadline and not read after a fixed sleep.
        let deadline = Instant::now() + Duration::from_secs(5);
        let landed = loop {
            let guard = seen.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
            if let Some(landed) = guard.first().cloned() {
                break landed;
            }
            drop(guard);
            assert!(
                Instant::now() < deadline,
                "the server-teleport door was never reached"
            );
            std::thread::sleep(Duration::from_millis(5));
        };
        assert_eq!(
            landed,
            (
                agent,
                ServerTeleport::Region {
                    handle: LURE_HANDLE,
                    position: [4.0, 8.0, 2.0],
                    look_at: [0.0; 3],
                    flags: 0x0000_020a,
                }
            )
        );
    }

    /// Q863 FIX 1, the gate's other side: a region whose `[Messaging]` section
    /// named another handler, or that names no message transfer module — which
    /// `LureModule.RegionLoaded` (74-96) treats the same way — decodes the
    /// packet and moves nobody. The pin gets there by never subscribing
    /// (`AddRegion` 62-63, then `OnNewClient` 110-115) and by clearing
    /// `m_Enabled` and unsubscribing (89-93); Ferroan gets there by the frame
    /// thread reading the same flag in `Scene::lure_request`.
    ///
    /// Nothing is installed here, so `lure_module` keeps its false field
    /// initializer, and the witness is not a sleep: the frame runs one queue in
    /// order, so the read-back below answers only after every request posted
    /// before it has run, and the door's record is complete when it does.
    /// Delete the gate from `lure_request` and this reddens.
    #[test]
    fn a_region_that_disabled_the_lure_module_moves_nobody() {
        let frame = TerrainFrame::start_without_map().unwrap();
        let agent = Uuid::from_u128(8);
        frame
            .post_login(
                agent,
                ferroan_scene::Presence {
                    position: [128.0, 128.0, 25.0],
                    rotation: [0.0, 0.0, 0.0, 1.0],
                    velocity: [0.0, 0.0, 0.0],
                    control_flags: 0,
                    draw_distance: 255.0,
                },
                Uuid::nil(),
            )
            .unwrap()
            .blocking_wait()
            .unwrap();
        let seen: Arc<Mutex<Vec<(Uuid, ServerTeleport)>>> = Arc::new(Mutex::new(Vec::new()));
        let recording = Arc::clone(&seen);
        frame
            .set_server_teleport_sender(Arc::new(move |who, spec| {
                recording
                    .lock()
                    .unwrap_or_else(|poisoned| poisoned.into_inner())
                    .push((who, spec));
                true
            }))
            .unwrap()
            .blocking_wait()
            .unwrap();

        let answer = super::scene_call(
            &frame,
            agent,
            SceneCall::TeleportLureRequest {
                lure_id: Uuid::parse_str(LURE_ID).unwrap(),
                flags: 0x0000_020a,
            },
        );
        assert!(
            matches!(answer, SceneAnswer::Ready(Ok(SceneReply::Applied))),
            "the pin's handler is void, so a disabled module still answers Applied"
        );
        // The drain. `ban_lines` is a read-back on the frame's one queue, so
        // its answer lands after the lure post above has run.
        frame.ban_lines().unwrap().blocking_wait().unwrap();
        let guard = seen.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
        assert!(
            guard.is_empty(),
            "the lure moved a presence with the module disabled: {guard:?}"
        );
    }

    /// Q762's cached active group through the region's own arm and onto the
    /// frame's presence record, read back the way the cap reads it.
    /// `circuit_tests.rs` 1436 stops at the posted `SceneCall` and asserts the
    /// word the packet carried, and `group_member_data.rs`'s rows stop at the
    /// seat the cap reads, so neither reddens if this arm is deleted, if it
    /// answers with something other than the post, or if the two words it hands
    /// `set_active_group` are swapped -- which writes one avatar's cache onto
    /// another, since the frame holds the agent as the caller's and not as the
    /// call's. This one does, and reads `Seat::active_group` back.
    ///
    /// The read-back needs no deadline: the frame thread drains the inbound
    /// channel before it answers every request (`frame.rs` 13104-13119, and the
    /// run loop's own note at 13425-13426), so a `Seat` request sent after the
    /// post is answered after the post has run -- the same one queue the
    /// lure tests above rely on. A missing avatar is left alone, as the pin's
    /// `agentid.Equals(m_agentId)` test leaves another client's cache alone
    /// (`GroupsModule.cs` 1658-1672), so the second avatar below is the
    /// witness that the word landed on the caller's seat and not on every seat.
    #[test]
    fn the_active_group_arm_writes_the_packets_word_onto_the_callers_seat() {
        let frame = TerrainFrame::start_without_map().unwrap();
        let agent = Uuid::from_u128(0x762_0001);
        let other = Uuid::from_u128(0x762_0002);
        let group = Uuid::from_u128(0x762_0003);
        for who in [agent, other] {
            frame
                .post_login(
                    who,
                    ferroan_scene::Presence {
                        position: [128.0, 128.0, 25.0],
                        rotation: [0.0, 0.0, 0.0, 1.0],
                        velocity: [0.0, 0.0, 0.0],
                        control_flags: 0,
                        draw_distance: 255.0,
                    },
                    Uuid::nil(),
                )
                .unwrap()
                .blocking_wait()
                .unwrap();
        }

        let answer = super::scene_call(&frame, agent, SceneCall::ActiveGroup(group));
        assert!(
            matches!(answer, SceneAnswer::Ready(Ok(SceneReply::Applied))),
            "the arm is one post and answers the circuit Applied"
        );

        let seat = frame
            .seated(agent)
            .unwrap()
            .blocking_wait()
            .unwrap()
            .expect("the arm's agent is seated");
        assert_eq!(
            seat.active_group, group,
            "the word the circuit posted, on the caller's own seat"
        );
        let other_seat = frame
            .seated(other)
            .unwrap()
            .blocking_wait()
            .unwrap()
            .expect("the other agent is seated too");
        assert_eq!(
            other_seat.active_group,
            Uuid::nil(),
            "another avatar's cache is left alone, as the pin's equality test leaves it"
        );
    }

    /// This region's own world location, and the handle it packs to.
    /// `RegionInfo.RegionHandle` is `Util.UIntsToLong(WorldLocX, WorldLocY)`
    /// (`Source/OpenSim.Framework/RegionInfo.cs` 426-430 at Pin10
    /// `7dbaf74dd6`, over `Util.cs` 398-401), which is also how
    /// `IGridService.cs` 495-498 answers a region row, so the handle's high word
    /// is the world X and its low word the world Y - and *not* `RegionLocX`,
    /// which is the same figure divided by `Constants.RegionSize` (256,
    /// `Constants.cs` 46) and is what `SceneHelpers.SetupScene`'s x and y
    /// arguments are (`RegionInfo.cs` 397-401's setter scales by it). The pair
    /// here is that legacy (1000, 1001) scaled, so it is a location the pin's own
    /// rig builds and a world location any multiple of 256 is:
    /// `fixtures/lure-acceptance` records the acceptance over exactly this
    /// handle, and `Util.CompareRegionHandles` (`Util.cs` 455-467) reads
    /// `region.WorldLocX` beside the lure's own high word.
    const OWN_WORLD_X: u32 = 256_000;
    const OWN_WORLD_Y: u32 = 256_256;
    const OWN_HANDLE: u64 = ((OWN_WORLD_X as u64) << 32) | OWN_WORLD_Y as u64;

    /// `TeleportFlags.ViaLure`, measured out of the pin's compiled enum by
    /// `fixtures/estate-handler/teleport-flags.json` at Pin10
    /// `7dbaf74dd6` rather than read off a comment. It is the value the
    /// reference client passes when it accepts a lure
    /// (`OpenMetaverse/AgentManager.cs` 2991, at the 1.2.9 library
    /// `docs/REFERENCES.md` 14 names) and the one
    /// `LureModule.OnTeleportLureRequest` 200 carries forward unchanged.
    const VIA_LURE: u32 = 1 << 2;

    /// `LLClientView.SendLocalTeleport`'s location id, the 2
    /// `ferroan-client`'s `teleport::LOCATION_ID` holds and the recording's
    /// `TeleportLocal` carries.
    const LOCATION_ID: u32 = 2;

    /// The recording's within-leg target and look:
    /// `fixtures/script-teleport/README.md`, "the within and cross-back legs
    /// both target (40, 200, 30) looking (1, 0, 0)".
    const LEG_TARGET: [f32; 3] = [40.0, 200.0, 30.0];
    const LOOK: [f32; 3] = [1.0, 0.0, 0.0];

    /// A stored home look-at the same-region landing cannot produce, for the home
    /// form whose home is this region. `TeleportAgentWithinRegion` zeroes
    /// `lookAt.Z` and replaces a horizontal whose x and y are both under 0.01 with
    /// (1, 0) (`EntityTransferModule.cs` 753-759), so a **zero** ask comes back as
    /// [`LOOK`]: a case that stored [`LOOK`] could not tell a home leg that passed
    /// `uinfo.HomeLookAt` through at 1753 from one that dropped it, because both
    /// write the same three numbers. Flat, so 753 leaves it alone and north, so
    /// 755-759 does not replace it: what the wire carries is what the stored row
    /// carried. Not [`HOME_LOOK`], which is the hop leg's ask and is reduced on
    /// the way there by the pin's own two steps.
    const HOME_HERE_LOOK: [f32; 3] = [0.0, 1.0, 0.0];

    /// The five grid reads `CircuitServer::install_server_teleport` takes beside
    /// the hub, and which a lure never reaches: `ServerTeleport::Region` carries
    /// its own handle, so the leg resolves nothing (`EntityTransferModule.Teleport`
    /// 604-640 reads the handle and the position and sends). Every answer here is
    /// the connector's outage answer — the null the pin's own connectors return
    /// for a failure (`GridServicesConnector.cs` 243-248,
    /// `GridUserServicesConnector.cs` 240) — and what the circuit does with it is
    /// no longer one thing for all five: the home, landmark-region and
    /// landmark-asset legs answer the sentence of their own stage (1656, 1728,
    /// 1749), while the name and region-handle legs stay silent, the name leg's
    /// `Failed` arm being a different pin call site the review's finding 2 did not
    /// name. A lure reads none of the five legs, so a mis-wired lure still surfaces
    /// as a silence on the socket and not as a region this test invented; what the
    /// stub no longer promises is that a leg which *is* read stays quiet, and that
    /// promise now rests on the test opening no door that reads it.
    ///
    /// Q916's two viewer doors join the same stub for the same reason: a lure
    /// test sends no (65) and no (309), and a door that answers a packet this
    /// rig never opens would be a region the test invented. The Q916 tests below
    /// install [`GridReads`] with the one leg their door reads answered and the
    /// other four left here.
    struct NoGrid;

    impl HomeSource for NoGrid {
        fn home(&self, _agent: Uuid) -> Pin<Box<dyn Future<Output = HomeOutcome> + Send + '_>> {
            // The first read the home leg makes and the one a stub has no row
            // for: `GetGridUserInfo` (`EntityTransferModule.cs` 1722), whose
            // connector answers null on an outage (`GridUserServicesConnector.cs`
            // 240) and whose null is the pin's "Your home region not found"
            // (1728).
            Box::pin(std::future::ready(HomeOutcome::Failed(
                HomeFailedRead::UserInfo,
            )))
        }
    }

    impl TeleportNameSource for NoGrid {
        fn region_handle_by_name<'a>(
            &'a self,
            _scope: Uuid,
            _name: &'a str,
        ) -> Pin<Box<dyn Future<Output = TeleportNameOutcome> + Send + 'a>> {
            Box::pin(std::future::ready(TeleportNameOutcome::Failed))
        }
    }

    impl LandmarkRegionSource for NoGrid {
        fn region_by_uuid(
            &self,
            _region_id: Uuid,
        ) -> Pin<Box<dyn Future<Output = LandmarkRegionOutcome> + Send + '_>> {
            Box::pin(std::future::ready(LandmarkRegionOutcome::Failed))
        }
    }

    impl LandmarkAssetSource for NoGrid {
        fn landmark_asset(
            &self,
            _landmark_id: Uuid,
        ) -> Pin<Box<dyn Future<Output = LandmarkAssetOutcome> + Send + '_>> {
            Box::pin(std::future::ready(LandmarkAssetOutcome::Failed))
        }
    }

    impl RegionHandleSource for NoGrid {
        fn region_handle(
            &self,
            _scope: Uuid,
            _region_id: Uuid,
        ) -> Pin<Box<dyn Future<Output = RegionHandleOutcome> + Send + '_>> {
            Box::pin(std::future::ready(RegionHandleOutcome::Failed))
        }
    }

    /// The five grid reads [`CircuitServer::install_server_teleport`] takes
    /// beside the hub. A Q916 test installs the one leg its door reads and leaves
    /// the other four on [`NoGrid`]: a door that answered a leg this test never
    /// opened would be a region the test invented, and the rig's own rule is that
    /// the only witness is what arrives on the socket. The four stay unread, and
    /// that is what keeps them off the socket: the home and landmark legs answer
    /// their outage with the sentence of their own stage now, so a leg that were
    /// read would put a packet on the wire rather than leave a silence.
    #[derive(Clone)]
    struct GridReads {
        home: Arc<dyn HomeSource>,
        name: Arc<dyn TeleportNameSource>,
        landmark: Arc<dyn LandmarkRegionSource>,
        landmark_asset: Arc<dyn LandmarkAssetSource>,
        region_handle: Arc<dyn RegionHandleSource>,
    }

    impl GridReads {
        /// Every leg on [`NoGrid`]: what a test that opens no teleport packet
        /// installs, and what [`Viewer::open`] installs. The name describes the
        /// socket and not the answers — no leg is read, so none speaks, and the
        /// home and landmark legs would each answer with the sentence of their own
        /// stage had one been read.
        fn every_leg_silent() -> Self {
            Self {
                home: Arc::new(NoGrid),
                name: Arc::new(NoGrid),
                landmark: Arc::new(NoGrid),
                landmark_asset: Arc::new(NoGrid),
                region_handle: Arc::new(NoGrid),
            }
        }
    }

    /// `LLClientView.cs` 10717's `c.m_assetService.Get(lmid.ToString())`,
    /// answered from one fixed outcome with the identifier it was asked for
    /// recorded.
    ///
    /// The recording is the witness a fixed outcome alone is not. The pin's read
    /// takes the packet's own `Info.LandmarkID`, and a door that read an
    /// identifier it invented — the circuit's region id, the agent's, a zero —
    /// would still be answered by a fixed outcome and would still send the packet
    /// the test asserts. Recording the argument is what tells "the door read what
    /// the viewer named" from "the door read something and answered".
    struct FixedLandmarkAsset {
        asked: Arc<Mutex<Vec<Uuid>>>,
        answer: LandmarkAssetOutcome,
    }

    impl LandmarkAssetSource for FixedLandmarkAsset {
        fn landmark_asset(
            &self,
            landmark_id: Uuid,
        ) -> Pin<Box<dyn Future<Output = LandmarkAssetOutcome> + Send + '_>> {
            self.asked.lock().unwrap().push(landmark_id);
            Box::pin(std::future::ready(self.answer.clone()))
        }
    }

    /// `ServiceThrottleModule.OnRegionHandleRequest`'s row read
    /// (`ServiceThrottleModule.cs` 107-134 at Pin10 `7dbaf74dd6`): one region the
    /// grid knows, answered with the handle it holds, and every other identifier
    /// answered the way the pin answers a row it does not have — `r == null` at
    /// 127, whose `r != null` and `r.RegionHandle != 0` are one test, and both of
    /// which send nothing.
    ///
    /// Both arguments are recorded, because the pin passes `UUID.Zero` as the
    /// scope and not this circuit's own region id, and passes the packet's own
    /// `RequestBlock.RegionID` through to `SendRegionHandle` at 128 rather than
    /// one read back off the row. A door that passed either argument wrong would
    /// still answer and still reply; the two recorded arguments are the only
    /// thing that says it did not.
    struct GridRegionHandles {
        known: Uuid,
        handle: u64,
        asked: Arc<Mutex<Vec<(Uuid, Uuid)>>>,
    }

    impl RegionHandleSource for GridRegionHandles {
        fn region_handle(
            &self,
            scope: Uuid,
            region_id: Uuid,
        ) -> Pin<Box<dyn Future<Output = RegionHandleOutcome> + Send + '_>> {
            self.asked.lock().unwrap().push((scope, region_id));
            let outcome = if region_id == self.known {
                RegionHandleOutcome::Found(self.handle)
            } else {
                RegionHandleOutcome::NotFound
            };
            Box::pin(std::future::ready(outcome))
        }
    }

    /// `EntityTransferModule.TeleportHome`'s `GetGridUserInfo` and
    /// `GetRegionByUUID` pair (`EntityTransferModule.cs` 1722-1753 at Pin10
    /// `7dbaf74dd6`), answered from one fixed outcome with the agent it was asked
    /// for recorded.
    ///
    /// The agent is the witness here and not the outcome. The pin's home leg is
    /// raised as `c.OnTeleportHomeRequest?.Invoke(c.m_agentId, c)`
    /// (`LLClientView.cs` 10750), so the read is of the **circuit's own** agent
    /// and never of the identifier the packet's `Info` block carries — a viewer
    /// whose packet named another agent would still be sent home to the circuit's
    /// own. A door that read the packet's agent would answer this stub the same
    /// way and send the same pair.
    struct FixedHome {
        asked: Arc<Mutex<Vec<Uuid>>>,
        answer: HomeOutcome,
    }

    impl HomeSource for FixedHome {
        fn home(&self, agent: Uuid) -> Pin<Box<dyn Future<Output = HomeOutcome> + Send + '_>> {
            self.asked.lock().unwrap().push(agent);
            Box::pin(std::future::ready(self.answer))
        }
    }

    /// `EntityTransferModule.cs` 1653's `GetRegionByUUID` row read, answered from
    /// one fixed outcome. The pin's missing row is [`LandmarkRegionOutcome::NotFound`],
    /// which sends `SendTeleportFailed("Landmark region not found")` (1656), and
    /// [`NoGrid`] answers this leg with [`LandmarkRegionOutcome::Failed`] — which
    /// sends the same sentence, because the connector answers null for an outage
    /// (243-248) and 1653 cannot tell an outage from a row the grid does not hold.
    /// A test of that sentence may install either; these install the pin's missing
    /// row, the case the sentence was recorded for.
    struct FixedLandmarkRegion {
        answer: LandmarkRegionOutcome,
    }

    impl LandmarkRegionSource for FixedLandmarkRegion {
        fn region_by_uuid(
            &self,
            _region_id: Uuid,
        ) -> Pin<Box<dyn Future<Output = LandmarkRegionOutcome> + Send + '_>> {
            Box::pin(std::future::ready(self.answer))
        }
    }

    /// A viewer on a real circuit: the region's own `CircuitServer` serving one
    /// login on a bound port, and a UDP socket connected to it that collects
    /// every datagram the region sends. Both tasks die with the struct, as
    /// `source_hop.rs`'s `Opened` does.
    struct Viewer {
        expect: CircuitExpect,
        socket: Arc<UdpSocket>,
        gathered: Arc<Mutex<Vec<Vec<u8>>>>,
        serving: tokio::task::JoinHandle<()>,
        collecting: tokio::task::JoinHandle<()>,
    }

    impl Drop for Viewer {
        fn drop(&mut self) {
            self.serving.abort();
            self.collecting.abort();
        }
    }

    impl Viewer {
        /// The production install with every grid leg silent, which is what a
        /// test that opens no teleport packet wants.
        async fn open(frame: Arc<TerrainFrame>, agent: Uuid) -> Self {
            Self::open_with(frame, agent, GridReads::every_leg_silent()).await
        }

        /// The production install, in the order `startup.rs` 2023-2039 makes it:
        /// the frame's sink pointed at the hub's own `deliver`, the hub and the
        /// five grid reads seated on the circuit server, the frame's
        /// scene-call door armed, and then one serve. Nothing here records a
        /// command. The only witness is what arrives on the socket, which is
        /// what the review's third FIX asks for.
        async fn open_with(frame: Arc<TerrainFrame>, agent: Uuid, reads: GridReads) -> Self {
            Self::open_inner(frame, agent, reads, None).await
        }

        /// [`Self::open_with`] with a source hop installed, for the two tests
        /// below whose destination is a **second region on the same grid**.
        ///
        /// `teleport_to` answers a handle that is not this region's through
        /// `begin_hop_for` when one is installed and with `FAIL_PROCESS` when none
        /// is (`circuit.rs` 8968-8976), and the viewer's own fixture carries none.
        /// That is the right stance for a rig whose only witness is the socket — a
        /// hop leaves no packet behind on the departing region — but it left the
        /// non-local destination untested rather than wrong: every landmark and
        /// home test here names this region's own handle, so a circuit that
        /// accepted only local destinations would have passed all of them.
        async fn open_with_hop(
            frame: Arc<TerrainFrame>,
            agent: Uuid,
            reads: GridReads,
            hop: SourceHop,
        ) -> Self {
            Self::open_inner(frame, agent, reads, Some(hop)).await
        }

        async fn open_inner(
            frame: Arc<TerrainFrame>,
            agent: Uuid,
            reads: GridReads,
            source_hop: Option<SourceHop>,
        ) -> Self {
            let expect = CircuitExpect {
                agent_id: agent,
                session_id: Uuid::from_u128(0x863_0002),
                generation: Uuid::nil(),
                circuit_code: 71,
                region_id: Uuid::from_u128(9),
            };
            let hub = ServerTeleportHub::new();
            let sink = hub.clone();
            frame
                .set_server_teleport_sender(Arc::new(move |agent, spec| sink.deliver(agent, spec)))
                .unwrap()
                .wait()
                .await
                .unwrap();
            let circuit = CircuitServer::bind().await.unwrap();
            let scene_frame = Arc::clone(&frame);
            // The frame's live outfit map, as the region's dispatch installs it
            // (Q917 FIX 1): a real circuit here reads the same window the frame
            // folds into.
            circuit.set_outfit_window(frame.outfit_window());
            circuit.set_login_scene(Arc::new(move |agent, call| {
                scene_call(&scene_frame, agent, call)
            }));
            circuit.install_server_teleport(
                hub,
                reads.home,
                reads.name,
                reads.landmark,
                reads.landmark_asset,
                reads.region_handle,
            );
            let address = circuit.local_addr().unwrap();
            // The region this one is: a 256 m square at world (256000, 256256),
            // map tile (1000, 1001), so a lure over `OWN_HANDLE` lands inside it
            // and the move stays within-grid.
            let arrival = ArrivalConfig {
                position: [128.0, 128.0, 25.0],
                look_at: LOOK,
                region_handle: OWN_HANDLE,
                channel_version: "Ferroan lure test".to_owned(),
                land: Vec::new(),
                overlay: Vec::new(),
                teleport_flags: VIA_LOGIN,
                crossing_flags: 0,
                active_group: Uuid::nil(),
                avatar: None,
                teleport: Some(TeleportRegion {
                    world_x: OWN_WORLD_X,
                    world_y: OWN_WORLD_Y,
                    size_x: 256.0,
                    size_y: 256.0,
                    default_landing: [128.0, 128.0, 30.0],
                    half_height: 0.9,
                    allow_movement: true,
                    godlike: false,
                    position: Arc::new(Mutex::new([128.0, 128.0, 25.0])),
                }),
                source_hop,
                return_slot: None,
                movement: None,
                updates: None,
                bake: None,
            };
            let serving = tokio::spawn(async move {
                let _ = circuit.serve_one_with_arrival(expect, arrival).await;
            });
            let socket = Arc::new(UdpSocket::bind("127.0.0.1:0").await.unwrap());
            socket.connect(address).await.unwrap();
            let gathered = Arc::new(Mutex::new(Vec::new()));
            let reading = Arc::clone(&socket);
            let store = Arc::clone(&gathered);
            let collecting = tokio::spawn(async move {
                let mut buf = [0u8; 4096];
                while let Ok(len) = reading.recv(&mut buf).await {
                    store.lock().unwrap().push(buf[..len].to_vec());
                }
            });
            let viewer = Self {
                expect,
                socket,
                gathered,
                serving,
                collecting,
            };
            let mut login = UseCircuitCode::default();
            login.circuit_code.id = viewer.expect.agent_id;
            login.circuit_code.session_id = viewer.expect.session_id;
            login.circuit_code.code = viewer.expect.circuit_code;
            viewer.send(&login, 1).await;
            // The handshake is the serve's first send and it goes out after the
            // seat is registered (circuit.rs 3661-3663 before 3679), so waiting
            // for it is what makes the hub's `deliver` find the agent instead of
            // answering the pin's silent null leg.
            viewer.await_id(RegionHandshake::ID).await;
            viewer
        }

        async fn send<M: Msg>(&self, message: &M, sequence: u32) {
            let mut bytes = Vec::new();
            // A test caller, and the sibling test callers in `main.rs`,
            // `source_hop.rs` and `simulation.rs` unwrap the same refusal:
            // `build_packet` answers `SplitError::ListTooLong` for a variable
            // list past the count byte (`udp.count-byte`), no message this
            // viewer sends carries one, and dropping the answer here would
            // send an empty datagram instead of showing the refusal.
            build_packet(message, sequence, true, false, &[], &mut bytes).unwrap();
            self.socket.send(&bytes).await.unwrap();
        }

        /// Send bytes exactly as they stand, for the recorded datagram below.
        async fn send_raw(&self, bytes: &[u8]) {
            self.socket.send(bytes).await.unwrap();
        }

        /// Every datagram gathered so far whose message number is `id`, in
        /// arrival order, each beside its index in the whole gather.
        fn hits(&self, id: ferroan_protocol::MsgId) -> Vec<(usize, Vec<u8>)> {
            self.gathered
                .lock()
                .unwrap()
                .iter()
                .enumerate()
                .filter(|(_, bytes)| parse_packet(bytes).is_ok_and(|packet| packet.id == id))
                .map(|(index, bytes)| (index, bytes.clone()))
                .collect()
        }

        /// Waits for at least one `id` to arrive, then reads the gather. The
        /// deadline is a guard and not the assertion: a refusal on the way
        /// arrives as a `TeleportFailed`, which the caller looks for.
        async fn await_id(&self, id: ferroan_protocol::MsgId) -> Vec<(usize, Vec<u8>)> {
            let deadline = Instant::now() + Duration::from_secs(10);
            loop {
                let hits = self.hits(id);
                if !hits.is_empty() {
                    return hits;
                }
                if Instant::now() >= deadline {
                    let arrived: Vec<ferroan_protocol::MsgId> = self
                        .gathered
                        .lock()
                        .unwrap()
                        .iter()
                        .filter_map(|bytes| parse_packet(bytes).ok().map(|packet| packet.id))
                        .collect();
                    panic!(
                        "no {id:?} reached the viewer in 10 s; the {len} datagrams that did: {arrived:?}",
                        len = arrived.len()
                    );
                }
                tokio::time::sleep(Duration::from_millis(20)).await;
            }
        }
    }

    /// Q863 FIX 3, the closing test's other half: a lure's acceptance all the
    /// way to the viewer's own circuit over a real socket, with the region's
    /// production install and no recorder anywhere on the path.
    ///
    /// The lure's three other tests each stop one hop short of the viewer.
    /// `the_lure_arm_carries_the_parsed_spec_to_the_server_teleport_door`
    /// replaces the production sender with a recorder, so it witnesses the spec
    /// and not the delivery, and `a_region_that_disabled_the_lure_module_moves_nobody`
    /// witnesses the gate's other side the same way; `ferroan-client`'s
    /// `a_teleport_lure_request_posts_for_the_circuits_own_agent` stops at the
    /// scene-call post. Each stays green if the running region never puts the
    /// answer on the wire. Here the frame's sink is [`ServerTeleportHub::deliver`]
    /// itself, the circuit is the region's own [`CircuitServer`] serving one
    /// login, and the assertions are the datagrams a viewer would read.
    ///
    /// The reference is Pin10's own within-grid acceptance, recorded from the
    /// pinned C# region server in
    /// [fixtures/script-teleport/neighbour.cap](../../../fixtures/script-teleport/README.md)
    /// and read out of that file below rather than transcribed. The lure's
    /// request names the same target, and the answer is compared against the
    /// recorded one field by field. Two things differ and the test says so
    /// instead of hiding them: the capture's leg carries `ViaLocation` because
    /// it is the LSL `llTeleportAgent` empty-landmark body
    /// (`LSLSystemAPI.cs` 4599-4611) while a lure carries `ViaLure`, and the
    /// capture's agent id is the login fixture's placeholder, which the
    /// fixture's own README names. `ferroan-client`'s
    /// `a_server_within_region_spec_is_the_captured_pair` compares the two
    /// datagrams byte for byte against what Ferroan's encoder writes for a
    /// `WithinRegion` spec; this test compares the *values a lure's answer
    /// carries* against the values the recording holds, which is the half a
    /// fake IO cannot see. The parcel fixture establishes the coordinate
    /// conversion only — that x, y and z land in their own slots — and says
    /// nothing about an acceptance.
    ///
    /// The destination is this region's own handle, which is what makes the move
    /// within-grid: `EntityTransferModule.TeleportAgentWithinRegion`
    /// (`EntityTransferModule.cs` 695-775) is the pin's leg for a request whose
    /// handle is `World.RegionInfo.RegionHandle`, and the capture's within leg
    /// reaches it the same way.
    #[tokio::test]
    async fn a_lure_acceptance_reaches_the_viewer_over_a_real_circuit() {
        let agent = Uuid::from_u128(0x863_0001);
        let frame = Arc::new(TerrainFrame::start_without_map().unwrap());
        frame
            .post_login(
                agent,
                ferroan_scene::Presence {
                    position: [128.0, 128.0, 25.0],
                    rotation: [0.0, 0.0, 0.0, 1.0],
                    velocity: [0.0, 0.0, 0.0],
                    control_flags: 0,
                    draw_distance: 255.0,
                },
                Uuid::nil(),
            )
            .unwrap()
            .wait()
            .await
            .unwrap();
        // The gate the first FIX added, installed as `load_terrain` installs it:
        // the frame's field defaults to the pin's false `m_Enabled` initializer
        // (`LureModule.cs` 46), so a test that installs nothing proves the gate
        // closed and not the arrival.
        frame.set_lure_module(true).unwrap().wait().await.unwrap();

        let viewer = Viewer::open(frame, agent).await;
        let mut request = TeleportLureRequest::default();
        request.info.agent_id = viewer.expect.agent_id;
        request.info.session_id = viewer.expect.session_id;
        request.info.lure_id = ferroan_scene::land_id::build_fake_parcel_id_z(
            OWN_HANDLE,
            LEG_TARGET[0] as u32,
            LEG_TARGET[1] as u32,
            LEG_TARGET[2] as u32,
        );
        request.info.teleport_flags = VIA_LURE;
        viewer.send(&request, 2).await;

        let starts = viewer.await_id(TeleportStart::ID).await;
        let locals = viewer.await_id(TeleportLocal::ID).await;
        assert_eq!(
            (starts.len(), locals.len()),
            (1, 1),
            "the pin sends one TeleportStart and one TeleportLocal per acceptance"
        );
        assert!(
            starts[0].0 < locals[0].0,
            "the start precedes the local, as `SendTeleportStart` then `SendLocalTeleport` write them (`EntityTransferModule.cs` 752, 761)"
        );
        assert!(
            viewer.hits(TeleportFailed::ID).is_empty(),
            "the acceptance was refused on the wire"
        );
        let sent_start = parse_packet(&starts[0].1).unwrap();
        let sent_local = parse_packet(&locals[0].1).unwrap();
        assert_eq!(
            sent_start
                .decode::<TeleportStart>()
                .unwrap()
                .info
                .teleport_flags,
            VIA_LURE,
            "the flags the viewer sent are the ones the start carries"
        );
        let landed = sent_local.decode::<TeleportLocal>().unwrap();
        assert_eq!(
            landed.info.agent_id, viewer.expect.agent_id,
            "the answer names the circuit's own agent"
        );
        assert_eq!(landed.info.location_id, LOCATION_ID);
        assert_eq!(landed.info.position.to_array(), LEG_TARGET);
        assert_eq!(landed.info.look_at.to_array(), LOOK);
        assert_eq!(
            landed.info.teleport_flags, VIA_LURE,
            "the lure's flag rides through `TeleportAgentWithinRegion` unchanged, folded with `IsFlying` at 746-747 only for a flying presence"
        );

        // The recorded acceptance, read out of the pinned C# region's capture by
        // the same rule the client's captured-pair test applies: the first
        // `TeleportLocal`, which this capture holds exactly one of.
        let capture = ferroan_capture::read_capture(include_bytes!(
            "../../../fixtures/script-teleport/neighbour.cap"
        ))
        .unwrap();
        let recorded_at = capture
            .iter()
            .position(|record| {
                record.kind == ferroan_capture::Kind::UdpOut
                    && parse_packet(&record.bytes)
                        .is_ok_and(|packet| packet.id == TeleportLocal::ID)
            })
            .expect("the capture keeps the C# region's TeleportLocal");
        let recorded = parse_packet(&capture[recorded_at].bytes)
            .unwrap()
            .decode::<TeleportLocal>()
            .unwrap();
        assert_eq!(recorded.info.location_id, LOCATION_ID);
        assert_eq!(
            recorded.info.position.to_array(),
            landed.info.position.to_array(),
            "the lure lands where the recording's within leg landed"
        );
        assert_eq!(
            recorded.info.look_at.to_array(),
            landed.info.look_at.to_array(),
            "the recording's leg passes (1, 0, 0) itself, and the lure's `Vector3.Zero` (`LureModule.cs` 200) is rewritten to the same pair by `EntityTransferModule.cs` 753-759"
        );
        assert_ne!(
            recorded.info.agent_id, landed.info.agent_id,
            "the fixture replaced the owner with a placeholder, so the two agents differ by construction and the agent is compared against the circuit above and not here"
        );
        assert_eq!(
            recorded.info.teleport_flags, VIA_LOCATION,
            "the recording's leg is the LSL `llTeleportAgent` body, which passes `ViaLocation`; the lure's is `ViaLure`"
        );
    }

    /// Q863 FIX 3 replayed against a recorded request instead of a built one:
    /// `fixtures/oracle/packet/TeleportLureRequest.bin`, the 62 bytes
    /// `cargo xtask oracle generate` wrote from the pinned libopenmetaverse
    /// encoder — the library the reference client's `ViaLure` send rides — sent
    /// over the same installed path with no byte of it edited.
    ///
    /// Its fields are the template's fixed values, so the lure id it names is
    /// not a region this one is and the acceptance cannot succeed: the handle in
    /// bytes 0-7 is `0x7766554433221100`, whose high word is nowhere near this
    /// region's, so `CompareRegionHandles` puts the target outside and the pin's
    /// leg answers `SendTeleportFailed` (`EntityTransferModule.Teleport` 604-640)
    /// where Ferroan's circuit answers the same sentence. What the test asserts
    /// is the answer the viewer would read — one `TeleportFailed`, no
    /// `TeleportLocal`, and the failure naming the circuit's own agent and not
    /// the `00112233-4455-6677-8899-aabbccddeeff` the packet's `Info` block
    /// holds, which is the second FIX's outcome witnessed end to end rather than
    /// at the circuit's own arm.
    ///
    /// The datagram goes on the wire unedited, sequence 0 and all. The circuit
    /// rejects only a sequence it has already seen (`RecentSequences::note`,
    /// `reliability.rs` 100-111) and the login above took 1, so 0 is fresh.
    #[tokio::test]
    async fn a_recorded_lure_request_answers_the_viewer_through_the_installed_path() {
        let agent = Uuid::from_u128(0x863_0003);
        let frame = Arc::new(TerrainFrame::start_without_map().unwrap());
        frame
            .post_login(
                agent,
                ferroan_scene::Presence {
                    position: [128.0, 128.0, 25.0],
                    rotation: [0.0, 0.0, 0.0, 1.0],
                    velocity: [0.0, 0.0, 0.0],
                    control_flags: 0,
                    draw_distance: 255.0,
                },
                Uuid::nil(),
            )
            .unwrap()
            .wait()
            .await
            .unwrap();
        frame.set_lure_module(true).unwrap().wait().await.unwrap();

        let viewer = Viewer::open(frame, agent).await;
        let recorded: &[u8] =
            include_bytes!("../../../fixtures/oracle/packet/TeleportLureRequest.bin");
        assert_eq!(recorded.len(), 62, "the manifest records 62 bytes");
        viewer.send_raw(recorded).await;

        let failed = viewer.await_id(TeleportFailed::ID).await;
        assert_eq!(failed.len(), 1, "one refusal and nothing else");
        assert!(
            viewer.hits(TeleportLocal::ID).is_empty(),
            "a lure whose handle is not this region must not land the viewer"
        );
        let refusal = parse_packet(&failed[0].1).unwrap();
        let refusal = refusal.decode::<TeleportFailed>().unwrap();
        assert_eq!(
            refusal.info.agent_id, viewer.expect.agent_id,
            "the failure names the circuit's own agent, not the packet's"
        );
        assert_eq!(
            ferroan_protocol::field_str(&refusal.info.reason),
            "Could not process the teleport",
            "the sentence `ferroan-client`'s `teleport::FAIL_PROCESS` holds, which the pin's own leg sends"
        );
    }

    /// Q916's three flag bits, measured out of the pin's compiled
    /// `OpenSim.Framework.Constants+TeleportFlags` enum by
    /// `fixtures/estate-handler/teleport-flags.json` at Pin10 `7dbaf74dd6` — the
    /// recording `ferroan-client`'s own
    /// `the_landmark_flag_constants_are_the_pins_measured_members` reads — and
    /// not off a Rust constant, which is the value under test. `VIA_LURE` above
    /// comes from the same file for the same reason.
    ///
    /// The two same-grid hop tests below do **not** use these three: they take
    /// their bits out of the recording through [`pin_flag`], because a constant
    /// written `1 << 3` cannot witness its own value and the review asks for the
    /// flags the pin's enum carries. These stay for the tests that predate it.
    const SET_LAST_TO_TARGET: u32 = 1 << 1;
    const VIA_LANDMARK: u32 = 1 << 3;
    const VIA_HOME: u32 = 1 << 5;

    /// `fixtures/estate-handler/teleport-flags.json`, the pin's compiled
    /// `TeleportFlags` enum, recorded by
    /// `crates/ferroan-region/tests/estate_handler_fixtures.rs`.
    const FLAG_FIXTURE: &str = include_str!("../../../fixtures/estate-handler/teleport-flags.json");

    /// One member's value off that recording, with the recording's own pin and
    /// enum asserted beside it: a fixture read is only a witness if it is the
    /// fixture for the revision this row uses.
    fn pin_flag(name: &str) -> u32 {
        let flags: serde_json::Value =
            serde_json::from_str(FLAG_FIXTURE).expect("the flag fixture parses");
        assert_eq!(
            flags["revision"].as_str().expect("a revision"),
            "7dbaf74dd6d4c520d31875b7e37a31fade29323a",
            "the recording is of the pin this row uses"
        );
        assert_eq!(
            flags["enum"].as_str().expect("an enum"),
            "OpenSim.Framework.Constants+TeleportFlags",
            "the pin's own enum and not a copy of it"
        );
        let value = flags["members"]
            .as_array()
            .unwrap_or_else(|| panic!("the recording carries its members"))
            .iter()
            .find(|member| member["name"].as_str() == Some(name))
            .unwrap_or_else(|| panic!("the pin's enum carries no {name}"))["value"]
            .as_u64()
            .expect("a flag value");
        assert!(
            value <= u32::MAX as u64,
            "{name} fits the uint32 the wire carries"
        );
        value as u32
    }

    /// `fixtures/oracle/packet/RegionHandleRequest.bin`: the 26 bytes the pinned
    /// libopenmetaverse encoder wrote for a (309), which
    /// `fixtures/oracle/manifest.json` records as 26 and round-tripped. Its
    /// `RequestBlock.RegionID` is that generator's placeholder, and the tests
    /// below read it out of the file through Ferroan's own decoder rather than
    /// transcribing it, so the identifier the door is asked about is the one the
    /// pinned library put on the wire.
    const RECORDED_REGION_HANDLE_REQUEST: &[u8] =
        include_bytes!("../../../fixtures/oracle/packet/RegionHandleRequest.bin");

    /// `fixtures/oracle/packet/RegionIDAndHandleReply.bin`: the 34 bytes the same
    /// encoder wrote for a (310), the placeholder identifier beside a handle.
    /// Its last [`REPLY_BODY_BYTES`] are the message's whole body —
    /// `ReplyBlock` is a `UUID` and a `uint64` and nothing else — which is what
    /// the byte comparison below takes. Taking it from the tail is what keeps
    /// that comparison off the sequence, which the circuit assigns for itself
    /// and no two encoders could share. The header's first byte is compared
    /// after all, and not the whole header: its reliability and coding bits are
    /// the pin's, fixed by the template's marking of a (310), so the recording
    /// carries them and the comparison below reads them off the recording rather
    /// than restating them from Ferroan's own template.
    const RECORDED_REGION_HANDLE_REPLY: &[u8] =
        include_bytes!("../../../fixtures/oracle/packet/RegionIDAndHandleReply.bin");

    /// `ReplyBlock`'s body length: a `UUID` and a `uint64`.
    const REPLY_BODY_BYTES: usize = 24;

    /// The two bits of a header's first byte that a (310)'s reliability and its
    /// coding are read from: [`ferroan_protocol::PacketFlags::RELIABLE`], which
    /// the template's `Trusted` marking asks for, and
    /// [`ferroan_protocol::PacketFlags::ZEROCODED`], which its `Unencoded`
    /// marking withholds. The other two bits are left out because they are not
    /// the message's: `RESENT` belongs to a retry and `ACK` to whatever the
    /// sender was carrying behind it, so a capture and a live datagram can
    /// differ on them without either being wrong about a (310).
    const HANDLE_REPLY_MARKED_BITS: u8 =
        ferroan_protocol::PacketFlags::RELIABLE | ferroan_protocol::PacketFlags::ZEROCODED;

    /// The frame every Q916 viewer test starts from: one presence at the
    /// arrival's own position, as the lure tests above post. The circuit's
    /// `teleport_to` moves the presence and the frame answers the move, so a
    /// door test with no presence would be refused for a reason that has nothing
    /// to do with the door and would read as a green test over a door that never
    /// answered.
    async fn posted_frame(agent: Uuid) -> Arc<TerrainFrame> {
        let frame = Arc::new(TerrainFrame::start_without_map().unwrap());
        frame
            .post_login(
                agent,
                ferroan_scene::Presence {
                    position: [128.0, 128.0, 25.0],
                    rotation: [0.0, 0.0, 0.0, 1.0],
                    velocity: [0.0, 0.0, 0.0],
                    control_flags: 0,
                    draw_distance: 255.0,
                },
                Uuid::nil(),
            )
            .unwrap()
            .wait()
            .await
            .unwrap();
        frame
    }

    /// The `RegionHandleRequest` door, from the pinned encoder's own bytes to
    /// the pinned encoder's own reply.
    ///
    /// This is the closing comparison the Q916 brief asks for and not a unit
    /// test of the circuit's arm: the request goes on the wire **unedited**, the
    /// region decodes it, dispatches it, reads the grid and answers, and the
    /// answer's body is compared byte for byte against what the pinned
    /// libopenmetaverse library wrote for a (310). Two things could make that
    /// comparison vacuous and neither holds. The handle the grid answers is the
    /// recording's own, so the bytes are the recording's own and not a value
    /// Ferroan invented to match itself; and the identifier the reply carries is
    /// asserted against the **request**'s, read out of the other fixture, so an
    /// echo of the wrong identifier fails even though the handle happens to be
    /// right.
    ///
    /// The read's arguments are the third witness. `ServiceThrottleModule.cs`
    /// 124 passes `UUID.Zero` as the scope and the packet's own region
    /// identifier, and 132 sends that same identifier back rather than one read
    /// off the row; a door that passed this circuit's region id as the scope, or
    /// a handle's own region back, would still answer and still reply.
    #[tokio::test]
    async fn a_recorded_region_handle_request_is_answered_with_the_recorded_reply() {
        let agent = Uuid::from_u128(0x916_0001);
        let frame = posted_frame(agent).await;
        let recorded_request = parse_packet(RECORDED_REGION_HANDLE_REQUEST)
            .unwrap()
            .decode::<RegionHandleRequest>()
            .unwrap();
        let recorded_reply = parse_packet(RECORDED_REGION_HANDLE_REPLY)
            .unwrap()
            .decode::<RegionIDAndHandleReply>()
            .unwrap();
        let asked = Arc::new(Mutex::new(Vec::new()));
        let reads = GridReads {
            region_handle: Arc::new(GridRegionHandles {
                known: recorded_request.request_block.region_id,
                handle: recorded_reply.reply_block.region_handle,
                asked: Arc::clone(&asked),
            }),
            ..GridReads::every_leg_silent()
        };
        let viewer = Viewer::open_with(frame, agent, reads).await;

        assert_eq!(
            RECORDED_REGION_HANDLE_REQUEST.len(),
            26,
            "the manifest records 26 bytes for the request"
        );
        assert_eq!(
            RECORDED_REGION_HANDLE_REPLY.len(),
            REPLY_BODY_BYTES + 10,
            "the manifest records 34 bytes for the reply, a 24 byte body and the header"
        );
        viewer.send_raw(RECORDED_REGION_HANDLE_REQUEST).await;

        let replies = viewer.await_id(RegionIDAndHandleReply::ID).await;
        assert_eq!(
            replies.len(),
            1,
            "one reply to one request, as `SendRegionHandle` writes exactly one packet"
        );
        let sent = &replies[0].1;
        assert!(
            sent.len() >= REPLY_BODY_BYTES,
            "the datagram is shorter than the message's own body"
        );
        assert_eq!(
            &sent[sent.len() - REPLY_BODY_BYTES..],
            &RECORDED_REGION_HANDLE_REPLY[RECORDED_REGION_HANDLE_REPLY.len() - REPLY_BODY_BYTES..],
            "Ferroan's (310) body is the pinned library's, byte for byte"
        );
        let answered_packet = parse_packet(sent).unwrap();
        // The header's marked bits, read off the pinned encoder's own capture
        // rather than restated from Ferroan's template. A (310) that left
        // unreliable, or zero-coded where the template marks it `Unencoded`,
        // would carry the same 24 body bytes and pass every comparison above:
        // the body is the message's content and says nothing about how it was
        // sent. This is the one part of the header that is the message's and
        // not the session's, so it is the part worth comparing.
        assert_eq!(
            answered_packet.flags & HANDLE_REPLY_MARKED_BITS,
            RECORDED_REGION_HANDLE_REPLY[0] & HANDLE_REPLY_MARKED_BITS,
            "the reply's reliability and coding are the pinned encoder's: the \
             recording's first byte carries {} and so must this",
            RECORDED_REGION_HANDLE_REPLY[0] & HANDLE_REPLY_MARKED_BITS
        );
        let answered = answered_packet.decode::<RegionIDAndHandleReply>().unwrap();
        assert_eq!(
            answered.reply_block.region_id, recorded_request.request_block.region_id,
            "the reply carries the identifier the request named, as 132 passes it through"
        );
        assert_eq!(
            answered.reply_block.region_handle, recorded_reply.reply_block.region_handle,
            "and the handle the grid answered"
        );
        assert_ne!(
            answered.reply_block.region_handle, OWN_HANDLE,
            "which is not this region's own handle: a door that answered the region it serves instead of the row the grid holds would pass every assertion above and fail here"
        );
        assert_ne!(
            answered.reply_block.region_handle, 0,
            "nor zero, which 131 refuses to send"
        );
        let asked = asked.lock().unwrap();
        assert_eq!(
            asked.as_slice(),
            [(Uuid::nil(), recorded_request.request_block.region_id)].as_slice(),
            "one read, at the pin's own scope, for the packet's own identifier"
        );
    }

    /// The same door's silence, witnessed without a sleep: the request the grid
    /// does not know goes first, a request it does know goes second, and the
    /// viewer gets exactly one reply — the known one's.
    ///
    /// `ServiceThrottleModule.cs` 125-127 sends nothing for a null row and
    /// nothing for a row whose `RegionHandle` is zero, and the viewer's own
    /// landmark list waits on that silence rather than on a refusal. Counting the
    /// replies after both requests is what proves the first one made none: a door
    /// that answered every request would send two, and one that answered the
    /// wrong one would send a reply whose identifier is the unknown's.
    #[tokio::test]
    async fn a_region_the_grid_does_not_know_gets_no_reply_and_a_known_one_still_does() {
        let agent = Uuid::from_u128(0x916_0003);
        let frame = posted_frame(agent).await;
        let known = Uuid::from_u128(0x916_0004);
        let unknown = Uuid::from_u128(0x916_0005);
        // A figure that is neither this region's own handle nor zero, so a door
        // that answered either would be caught by the assertion below and not by
        // the shape of the test.
        const GRID_HANDLE: u64 = 0x0001_0002_0003_0004;
        let asked = Arc::new(Mutex::new(Vec::new()));
        let reads = GridReads {
            region_handle: Arc::new(GridRegionHandles {
                known,
                handle: GRID_HANDLE,
                asked: Arc::clone(&asked),
            }),
            ..GridReads::every_leg_silent()
        };
        let viewer = Viewer::open_with(frame, agent, reads).await;

        let mut asked_unknown = RegionHandleRequest::default();
        asked_unknown.request_block.region_id = unknown;
        viewer.send(&asked_unknown, 2).await;
        let mut asked_known = RegionHandleRequest::default();
        asked_known.request_block.region_id = known;
        viewer.send(&asked_known, 3).await;

        let replies = viewer.await_id(RegionIDAndHandleReply::ID).await;
        assert_eq!(
            replies.len(),
            1,
            "the unknown identifier produced no packet and the known one produced one"
        );
        let answered = parse_packet(&replies[0].1)
            .unwrap()
            .decode::<RegionIDAndHandleReply>()
            .unwrap();
        assert_eq!(
            answered.reply_block.region_id, known,
            "the one reply is the known region's"
        );
        assert_eq!(
            answered.reply_block.region_handle, GRID_HANDLE,
            "and carries the handle the grid's row holds"
        );
        let mut asked = asked.lock().unwrap();
        asked.sort();
        assert_eq!(
            asked.as_slice(),
            [(Uuid::nil(), known), (Uuid::nil(), unknown),].as_slice(),
            "both identifiers reached the read, each at the pin's own zero scope"
        );
    }

    /// A viewer whose two landmark legs answer fixed outcomes, with the
    /// identifiers the asset leg was asked for recorded. The home, name and
    /// region-handle legs stay on [`NoGrid`] and this door reads none of the
    /// three, so nothing on them reaches the socket.
    async fn landmark_viewer(
        agent: Uuid,
        asset: LandmarkAssetOutcome,
        region: LandmarkRegionOutcome,
    ) -> (Viewer, Arc<Mutex<Vec<Uuid>>>) {
        let frame = posted_frame(agent).await;
        let asked = Arc::new(Mutex::new(Vec::new()));
        let reads = GridReads {
            landmark: Arc::new(FixedLandmarkRegion { answer: region }),
            landmark_asset: Arc::new(FixedLandmarkAsset {
                asked: Arc::clone(&asked),
                answer: asset,
            }),
            ..GridReads::every_leg_silent()
        };
        (Viewer::open_with(frame, agent, reads).await, asked)
    }

    /// A parsed landmark naming this region's own handle at the recording's
    /// within-leg target, so the destination row's lookup finds a region the
    /// move stays inside and `Util.CompareRegionHandles` reduces the position
    /// rather than refusing it.
    fn landmark_here() -> LandmarkAssetOutcome {
        LandmarkAssetOutcome::Parsed(ferroan_scene::landmark_asset::AssetLandmark {
            version: 2,
            region_id: Uuid::from_u128(0x916_0002),
            position: LEG_TARGET,
            region_handle: OWN_HANDLE,
            gatekeeper: String::new().into_boxed_str(),
        })
    }

    /// The destination row `landmark_here`'s identifier resolves to: this region,
    /// at its own world location and size, so the landmark's own position lies
    /// inside the rectangle the pin reduces it against (`Util.cs` 455-467).
    const ROW_HERE: LandmarkRegionOutcome = LandmarkRegionOutcome::Found {
        handle: OWN_HANDLE,
        world_x: OWN_WORLD_X,
        world_y: OWN_WORLD_Y,
        size_x: 256.0,
        size_y: 256.0,
    };

    /// A region **one east of this one on the same grid**: world X 256 256
    /// against this region's 256 000, the same Y, and the handle those two pack
    /// to (`RegionInfo.RegionHandle` is `Util.UIntsToLong`, as `OWN_HANDLE`'s note
    /// records). The 256 m offset is what puts it out of this region's rectangle —
    /// `teleport::region_offset` compares the handle's high word against the
    /// region's own world X and the difference has to fall inside
    /// `[0, size_x)` (`Util.cs` 484-496's own arithmetic, which is also
    /// `CompareRegionHandles`'s) — so a destination named with it is a hop and
    /// never a local landing.
    const FAR_WORLD_X: u32 = OWN_WORLD_X + 256;
    const FAR_WORLD_Y: u32 = OWN_WORLD_Y;
    const FAR_HANDLE: u64 = ((FAR_WORLD_X as u64) << 32) | FAR_WORLD_Y as u64;
    /// The identifier `landmark_far`'s row answers for, and one this region is not.
    const FAR_REGION: Uuid = Uuid::from_u128(0x916_000b);

    /// The destination row `landmark_far`'s identifier resolves to: the region one
    /// east, at its own world location and size, so the landmark's own position
    /// lies inside **that** rectangle and `Util.CompareRegionHandles` reduces it
    /// rather than taking the `else` at `EntityTransferModule.cs` 1665-1667.
    const ROW_FAR: LandmarkRegionOutcome = LandmarkRegionOutcome::Found {
        handle: FAR_HANDLE,
        world_x: FAR_WORLD_X,
        world_y: FAR_WORLD_Y,
        size_x: 256.0,
        size_y: 256.0,
    };

    /// A parsed landmark in [`ROW_FAR`]'s region, carrying that region's own handle
    /// and [`LEG_TARGET`] inside its rectangle.
    fn landmark_far() -> LandmarkAssetOutcome {
        LandmarkAssetOutcome::Parsed(ferroan_scene::landmark_asset::AssetLandmark {
            version: 2,
            region_id: FAR_REGION,
            position: LEG_TARGET,
            region_handle: FAR_HANDLE,
            gatekeeper: String::new().into_boxed_str(),
        })
    }

    /// The departing region's own uuid and legacy `[Fixture Region] Location`.
    /// `OWN_WORLD_X` and `OWN_WORLD_Y` above are that pair scaled by 256, and the
    /// uuid is the one this rig's `CircuitExpect` already names, so the hop's
    /// source end and the circuit's expectation are one region and not two.
    const OWN_REGION: Uuid = Uuid::from_u128(9);
    const OWN_LOCATION: &str = "1000,1001";

    /// The second region's legacy location: (1001, 1001) scaled, which is the
    /// world pair `FAR_HANDLE`'s two words carry and one cell east of the first.
    const SECOND_LOCATION: &str = "1001,1001";
    /// Its size in metres, written into its grid row and read back out of the
    /// teleport finish the viewer is sent.
    const SECOND_SIZE: u32 = 256;

    /// The caps path the hop names for the arrival and the one the viewer's event
    /// queue is read from. `CapsRegistry::register_agent` takes a path that starts
    /// `/CAPS/` and ends `0000/`, and `AgentFields::parse` refuses any path that
    /// is not alphanumeric and dashes, so one uuid serves both.
    const SEED: Uuid = Uuid::from_u128(0x916_0001);

    /// The stored home look-at the home form carries. The pin flattens a look to
    /// its horizontal at axis (`look_axes`, `source_hop.rs` 958) and normalises it
    /// (`arrival_look`, `simulation.rs` 2666), and that pair is exact on a unit
    /// horizontal, so the destination stores `[0, 1, 0]` — the ask, and not a
    /// division this test would have to reproduce to state.
    const HOME_LOOK: [f32; 3] = [0.0, 1.0, 0.5];

    /// A region's own configuration: the base its presence and account services
    /// are read from, the grid it belongs to, its uuid and its legacy location
    /// pair. The shape is `child_drive.rs`'s, which is the one rig in this crate
    /// that already serves a real `SimulationState` over HTTP.
    ///
    /// `server_uri` is whatever `[Network]` and the region section make of it, and
    /// nothing a completed transfer contacts: the destination is reached through
    /// the grid row's own `serverURI`, and the release URI the hop stores on the
    /// arriving seat is never called back while the test holds that seat.
    fn region_at(base: &str, grid: &str, region: Uuid, location: &str) -> RegionConfig {
        let server = Config::parse(&format!(
            "[Network]\nbind_ip_address=127.0.0.1\nhttp_listener_port=9000\n[GridService]\nGridServerURI={grid}\n[PresenceService]\nPresenceServerURI={base}\n[GridUserService]\nGridUserServerURI={base}\n[Map]\nGenerateMaptiles=false\n"
        ))
        .expect("the rig's own server section parses");
        let regions = Config::parse(&format!(
            "[Fixture Region]\nRegionUUID={region}\nLocation={location}\nInternalAddress=127.0.0.1\nInternalPort=9000\nExternalHostName=127.0.0.1\n"
        ))
        .expect("the rig's own region section parses");
        RegionConfig::from_configs(&server, &regions).expect("the rig's own region loads")
    }

    /// The grid both regions of the rig belong to. It answers
    /// `get_region_by_position` with the second region's row and records every
    /// form it was asked with.
    ///
    /// The record is the witness that the handle was resolved **through the grid**
    /// and not handed to the hop ready-made: `source_hop.rs` 810's
    /// `grid_destination` packs the handle's own world cell into `X` and `Y` and
    /// reads the row back, so the cell asserted below is arithmetic on
    /// `FAR_HANDLE` and nothing in the test supplies it to the hop.
    struct MockGrid {
        base: String,
        asked: Arc<Mutex<Vec<String>>>,
        serving: tokio::task::JoinHandle<()>,
    }

    impl Drop for MockGrid {
        fn drop(&mut self) {
            self.serving.abort();
        }
    }

    impl MockGrid {
        /// One row for the region, registered the way a region registers itself.
        ///
        /// `serverPort` is the region's **UDP** port and `serverHttpPort` its HTTP
        /// one, which is the pair `grid.rs` 2551-2554 writes when a region
        /// registers: `serverIP` from `external_host`, `serverHttpPort` from
        /// `http_bind`, `serverURI` from `server_uri` and `serverPort` from
        /// `udp_bind`. The pin reads the two cells apart the same way —
        /// `serverPort` into `InternalEndPoint` and `serverHttpPort` into
        /// `HttpPort` (`IGridService.cs` 370-381) — and `GridRegion.ExternalEndPoint`
        /// (473-476) pairs the external host with the **internal** port, so the
        /// endpoint a viewer is handed is the UDP one.
        /// `EntityTransferModule.ViewerEndPoint` 418-429 reads that endpoint and
        /// 1241 sends it in the teleport finish.
        ///
        /// This rig used to pass the HTTP listener's port as `serverPort`, which
        /// made the finish name a port nothing serves UDP on: the review measured
        /// the two cases advertising 37169 and 33893 with the circuits on 42017
        /// and 56478, and both passed only because the case connected its viewer
        /// to `second.udp` directly instead of to what its own row said.
        async fn start(region: Uuid, served: &str, http_port: u16, udp_port: u16) -> Self {
            let mut row = ferroan_http::FieldMap::new();
            for (key, value) in [
                ("uuid", region.to_string()),
                ("locX", FAR_WORLD_X.to_string()),
                ("locY", FAR_WORLD_Y.to_string()),
                ("sizeX", SECOND_SIZE.to_string()),
                ("sizeY", SECOND_SIZE.to_string()),
                ("regionName", "Second region".to_string()),
                ("serverIP", "127.0.0.1".to_string()),
                ("serverHttpPort", http_port.to_string()),
                ("serverURI", served.to_string()),
                ("serverPort", udp_port.to_string()),
            ] {
                row.insert(key.to_owned(), ferroan_http::Field::Str(value));
            }
            let mut reply = ferroan_http::FieldMap::new();
            reply.insert("result".to_owned(), ferroan_http::Field::Map(row));
            let body = ferroan_http::build_xml_response(&reply).expect("the row writes");
            let asked = Arc::new(Mutex::new(Vec::new()));
            let recorded = Arc::clone(&asked);
            let listener = TcpListener::bind("127.0.0.1:0")
                .await
                .expect("a loopback port");
            let base = format!(
                "http://{}",
                listener.local_addr().expect("the bound address")
            );
            let app = axum::Router::new().route(
                "/grid",
                axum::routing::post(move |form: String| {
                    let recorded = Arc::clone(&recorded);
                    let body = body.clone();
                    async move {
                        recorded.lock().expect("the grid's record").push(form);
                        (
                            axum::http::StatusCode::OK,
                            [(axum::http::header::CONTENT_TYPE, "application/xml")],
                            body,
                        )
                    }
                }),
            );
            let serving = tokio::spawn(async move {
                axum::serve(listener, app).await.expect("the grid serves");
            });
            Self {
                base,
                asked,
                serving,
            }
        }

        /// The one form the grid's destination lookup made, waited for.
        ///
        /// The hop runs on its own task, so the post is still in flight when the
        /// case that sent the packet comes to read it. The wait is bounded, and
        /// its failure names every form the grid did see, so a case that never
        /// reached the grid is told apart from one that reached it under another
        /// method.
        async fn lookup(&self) -> String {
            let deadline = Instant::now() + Duration::from_secs(30);
            loop {
                let found = self
                    .asked
                    .lock()
                    .expect("the grid's record")
                    .iter()
                    .find(|form| form.contains("METHOD=get_region_by_position"))
                    .cloned();
                if let Some(form) = found {
                    return form;
                }
                let left = deadline.saturating_duration_since(Instant::now());
                if left.is_zero() {
                    let asked = self.asked.lock().expect("the grid's record");
                    panic!(
                        "the grid was never asked for a region by position within the \
                         bound, so the handle was not resolved through it; the forms it \
                         saw: {asked:?}"
                    );
                }
                tokio::time::sleep(left.min(Duration::from_millis(20))).await;
            }
        }
    }

    /// Whether this request is the destination's `CreateAgent` post — the one
    /// form `simulation_client.rs` 524 sends as `POST {srv}/agent/{agent}/`, a
    /// single path segment under `/agent/`. The access query is `POST
    /// /agent/{agent}/{region}/`, two segments (476), and the agent update is
    /// the create's own path sent as a PUT (577-585), so neither is held: the
    /// gate holds the one post the hop makes **after** the teleport start
    /// (`source_hop.rs` 651 before 688), which is what makes the order of the
    /// start and the finish observable rather than buffered.
    fn is_create(req: &axum::extract::Request) -> bool {
        if *req.method() != axum::http::Method::POST {
            return false;
        }
        let Some(rest) = req.uri().path().strip_prefix("/agent/") else {
            return false;
        };
        let rest = rest.strip_suffix('/').unwrap_or(rest);
        !rest.is_empty() && !rest.contains('/')
    }

    /// How long an unreleased create gate holds before it lets the post through.
    /// Past the case's own 10 s start wait and the create's 30 s timeout
    /// (`simulation_client.rs` 73), so a case whose start never arrives fails on
    /// its own witness and not on this bound.
    const CREATE_GATE_BOUND: Duration = Duration::from_secs(20);

    /// The destination's create response, held until the case releases it
    /// (Q916, the review's second finding 6).
    ///
    /// The review moved the start send at `source_hop.rs` 651 to immediately
    /// after the finish enqueue at 720 and both packet-65 cases still passed:
    /// the case read a start the gather had buffered (2830) and a finish it
    /// polled the queue for (2849), and neither read dates against the other.
    /// Holding the create — which production sends after the start — makes the
    /// order observable: the case below observes the start **while** the create
    /// is held and releases the gate only then, so a hop that reaches the start
    /// after the finish cannot have sent it by the time the gate is asked, and
    /// the reversed sequence fails on the start wait instead of passing.
    #[derive(Default)]
    struct CreateGate {
        released: AtomicBool,
        notify: Notify,
    }

    impl CreateGate {
        /// Hold one create response until [`Self::release`], or the bound.
        async fn wait(&self) {
            if self.released.load(Ordering::Acquire) {
                return;
            }
            let notified = self.notify.notified();
            tokio::pin!(notified);
            // Re-checked after the pin: a release landing between the load above
            // and the pin would notify no waiter, and the hold would then run to
            // its bound for nothing.
            if self.released.load(Ordering::Acquire) {
                return;
            }
            let bound = tokio::time::sleep(CREATE_GATE_BOUND);
            tokio::pin!(bound);
            tokio::select! {
                _ = &mut notified => {}
                _ = &mut bound => {
                    tracing::warn!(
                        "the rig's create gate was never released; the create goes through"
                    );
                }
            }
        }

        /// Let the held create through. One latch: every later post passes.
        fn release(&self) {
            self.released.store(true, Ordering::Release);
            self.notify.notify_waiters();
        }
    }

    /// The second region of the same grid, as a real region: a `SimulationState`
    /// served on its own loopback listener, with the mock presence service its
    /// `CreateAgent` verifies against and the dispatch queue its accept posts to.
    ///
    /// The review's finding 6 is that a recording hop copies the transfer's
    /// arguments, ignores its output channel and returns, so both same-grid cases
    /// read a record the **source** wrote and passed even if the receiving region
    /// never created the avatar or placed it anywhere. This is the receiving
    /// region. Everything the two cases below assert about the arrival is read out
    /// of its own accept queue and out of the seat it stored, and nothing on the
    /// way in is recorded.
    struct SecondRegion {
        /// The HTTP listener's own address, which `base` is built from and which
        /// the grid row carries as `serverHttpPort`. It is **not** the endpoint a
        /// viewer is told to reach: that is the circuit's UDP port, `udp` below,
        /// and the row names it as `serverPort`.
        endpoint: SocketAddr,
        /// The base its own routes are served on, which the grid row names as
        /// the region's `serverURI`.
        base: String,
        /// What the region's own dispatcher reads: one accepted avatar per
        /// transfer.
        accepted: mpsc::Receiver<AcceptedAgent>,
        serving: tokio::task::JoinHandle<()>,
        /// The region's own state, kept so the case can read the root avatar
        /// back out of it after the dispatcher has promoted the arrival.
        state: SimulationState,
        /// The circuit the region's dispatcher serves. Taken by
        /// [`Self::spawn_dispatcher`].
        circuit: Option<CircuitServer>,
        /// The circuit's own bound address: what the grid row registers as
        /// `serverPort`, what `source_hop.rs` 620 reads back off the row and 713
        /// packs into the teleport finish, and the endpoint the case's viewer
        /// decodes out of that event and connects to. The case does not hand this
        /// address to the viewer directly, which is what let the review's finding
        /// stand: a row naming another port passed both cases.
        udp: SocketAddr,
        /// The region's configuration, taken by the dispatcher with the circuit.
        config: Option<RegionConfig>,
        caps: CapsRegistry,
        hop: HopEnv,
        /// The destination's create response, held until the case releases it.
        gate: Arc<CreateGate>,
        /// The region's dispatcher task, aborted with the rig.
        dispatcher: Option<tokio::task::JoinHandle<()>>,
    }

    impl Drop for SecondRegion {
        fn drop(&mut self) {
            self.serving.abort();
            if let Some(dispatcher) = self.dispatcher.take() {
                dispatcher.abort();
            }
        }
    }

    impl SecondRegion {
        async fn start(region: Uuid, agent: Uuid) -> Self {
            let listener = TcpListener::bind("127.0.0.1:0")
                .await
                .expect("a loopback port");
            let endpoint = listener.local_addr().expect("the bound address");
            let base = format!("http://{endpoint}");
            let (sender, accepted) = ferroan_region::simulation::dispatch_queue();
            let config = region_at(&base, &base, region, SECOND_LOCATION);
            let caps = CapsRegistry::new(&base).expect("the region's own caps registry");
            let state = SimulationState::new(&config, caps.clone(), sender);
            // The circuit the region's own dispatcher serves, bound to the state
            // the way `startup.rs` binds it, so the accepted avatar is served on
            // a real UDP listener and the destination viewer connects to the
            // region and not to a circuit the case opens beside it.
            let circuit = CircuitServer::bind().await.expect("a loopback circuit");
            let udp = circuit.local_addr().expect("the bound circuit address");
            state.bind_circuit(circuit.clone());
            let hop = HopEnv::from_region(&config, caps.clone(), HopPresence::live(state.clone()));
            let gate = Arc::new(CreateGate::default());
            // `Scene.VerifyUserPresence` reads the session's row back and compares
            // its `UserID` with the agent's (`simulation.rs` 2116, over
            // `PresenceServicesConnector.GetAgent`), so the service answers the
            // agent this region is asked about. The framing is the pin's:
            // `PresenceServerPostHandler.cs` 183-205 puts `PresenceInfo`'s own
            // `ToKeyValuePairs` — `IPresenceService.cs` 49-55, `UserID` and
            // `RegionID`, the two keys below — under the `result` key and writes it
            // with `ServerUtils.BuildXmlResponse`, whose `BuildXmlData` (434-458)
            // marks a nested dictionary `type="List"` at 445-447 and writes the
            // pairs as its children, which is the shape `Field::Map` comes back as.
            let reply = format!(
                "<?xml version=\"1.0\"?><ServerResponse><result type=\"List\"><UserID>{agent}</UserID><RegionID>00000000-0000-0000-0000-000000000000</RegionID></result></ServerResponse>"
            );
            let hold = Arc::clone(&gate);
            let app = state
                .clone()
                .router()
                .merge(caps.router())
                .route(
                    "/presence",
                    axum::routing::post(move || {
                        let reply = reply.clone();
                        async move { reply }
                    }),
                )
                .layer(axum::middleware::from_fn(
                    move |req: axum::extract::Request, next: axum::middleware::Next| {
                        let hold = Arc::clone(&hold);
                        async move {
                            if is_create(&req) {
                                hold.wait().await;
                            }
                            next.run(req).await
                        }
                    },
                ));
            let serving = tokio::spawn(async move {
                axum::serve(
                    listener,
                    app.into_make_service_with_connect_info::<SocketAddr>(),
                )
                .await
                .expect("the second region serves");
            });
            Self {
                endpoint,
                base,
                accepted,
                serving,
                state,
                circuit: Some(circuit),
                udp,
                config: Some(config),
                caps,
                hop,
                gate,
                dispatcher: None,
            }
        }

        /// Serve the accepted avatar through the region's own dispatcher, the way
        /// `startup.rs` runs it: [`crate::circuit_dispatch::dispatch_circuits`]
        /// over the region's circuit, configuration, caps, hop, staff gate and
        /// state, with the accepted agent handed to its queue.
        ///
        /// This is what the review's first finding 6 asks for. The case used to
        /// call `accepted.mark_root()` itself (the old 2818), so the receiving
        /// dispatcher's own promotion never ran in the test and disabling it at
        /// `circuit_dispatch.rs` 1292 changed nothing. With the avatar served by
        /// the production dispatcher, the root transition is the dispatcher's:
        /// the viewer's `CompleteAgentMovement` on the destination circuit takes
        /// the child arm at `circuit.rs` 5360, the serve loop's pose arm runs
        /// `finish_return` and `promote`, and the `promoted` arm at
        /// `circuit_dispatch.rs` 1344 calls `mark_root`. (The review mutated
        /// 1292, the fresh-arrival arm a **login** takes; a hop child arrives
        /// through 1344, and the case below witnesses that one.)
        fn spawn_dispatcher(&mut self, accepted: AcceptedAgent) {
            let circuit = self.circuit.take().expect("the rig serves one dispatcher");
            let config = self.config.take().expect("the rig builds one dispatcher");
            let caps = self.caps.clone();
            let state = self.state.clone();
            let hop = self.hop.clone();
            let staff = state.staff_gate();
            let started = crate::StartGate::new();
            let (stop_tx, stop_rx) = watch::channel(false);
            let (writes_tx, writes_rx) =
                mpsc::channel(ferroan_region::region_info_write::WRITE_QUEUE);
            let (tx, rx) = mpsc::channel(1);
            let dispatcher = tokio::spawn(async move {
                // The stop sender and the write queue's receiver stay alive for
                // the run: a dropped stop sender reads as a stop at `dispatch`'s
                // check, and the accepted avatar would be settled instead of
                // served, and a dropped receiver closes the write queue. Neither
                // is this rig's.
                let _keep = (stop_tx, writes_rx);
                let _ = tx.send(accepted).await;
                drop(tx);
                let _ = crate::circuit_dispatch::dispatch_circuits(
                    circuit, config, None, rx, stop_rx, started, hop, staff, writes_tx, caps, None,
                    None, None, None, state,
                )
                .await;
            });
            self.dispatcher = Some(dispatcher);
        }

        /// The avatar this region accepted.
        ///
        /// One bounded wait and not a poll: the arrival crosses three HTTP hops
        /// and a spawned hop task before it lands on this queue, and the queue
        /// holds it until it does. The bound is elapsed time and not a yield
        /// count, the shape `await_id` above uses.
        async fn arrival(&mut self) -> AcceptedAgent {
            match tokio::time::timeout(Duration::from_secs(30), self.accepted.recv()).await {
                Ok(Some(accepted)) => accepted,
                Ok(None) => panic!("the second region's dispatch queue closed"),
                Err(_) => panic!(
                    "no avatar was accepted at the second region within 30 s, so \
                     the transfer never reached it"
                ),
            }
        }

        /// The pose the second region stored for the arrival.
        ///
        /// `store_update` runs before the `wait_for_root` below it
        /// (`simulation.rs` 2232 and 2258) and refuses a nil `origin` at
        /// `return_hop.rs` 189, so a non-nil `origin` is a pose the region's own
        /// `UpdateAgent` wrote and the nil one is the seat's untouched default.
        /// The seat is polled and not awaited on a channel because a region posts
        /// no event when it stores one.
        async fn stored_pose(&self, accepted: &AcceptedAgent) -> ReturnPose {
            let deadline = Instant::now() + Duration::from_secs(30);
            loop {
                let pose = accepted.return_slot.pose();
                if pose.origin != Uuid::nil() {
                    return pose;
                }
                if Instant::now() >= deadline {
                    panic!(
                        "the second region stored no agent data for the arrival \
                         within 30 s, so its UpdateAgent never landed"
                    );
                }
                tokio::time::sleep(Duration::from_millis(20)).await;
            }
        }
    }

    /// The viewer's socket on the **destination** circuit: one connected UDP
    /// socket that sends, and nothing else (Q916, the review's first finding 6).
    ///
    /// The pin's viewer is one agent on two circuits: it leaves the source and,
    /// on the teleport finish, contacts the destination and sends
    /// `CompleteMovementIntoRegion` there, "which triggers a whole shebang of
    /// things there, including MakeRoot" (`EntityTransferModule.cs` 1250-1251 at
    /// Pin10 `7dbaf74dd6`). This is that second leg. The destination region is
    /// served by the region's own dispatcher and not by this struct, so there is
    /// no serve task and no gather here: the case's assertions read the region —
    /// the slot the dispatcher promoted, the identity and root count it published
    /// — and the circuit's own packets are not the witness.
    struct DestinationViewer {
        socket: UdpSocket,
    }

    impl DestinationViewer {
        async fn connect(address: SocketAddr) -> Self {
            let socket = UdpSocket::bind("127.0.0.1:0")
                .await
                .expect("a loopback port");
            socket
                .connect(address)
                .await
                .expect("the destination circuit");
            Self { socket }
        }

        /// Send one message the way [`Viewer::send`] does: reliable, unthrottled,
        /// and the build refusal surfaced rather than dropped, for the same
        /// reason the sibling callers in `main.rs`, `source_hop.rs` and
        /// `simulation.rs` surface it.
        async fn send<M: Msg>(&self, message: &M, sequence: u32) {
            let mut bytes = Vec::new();
            build_packet(message, sequence, true, false, &[], &mut bytes).unwrap();
            self.socket.send(&bytes).await.unwrap();
        }
    }

    /// The `TeleportFinish` event off the source's own event queue.
    ///
    /// A poll and not one post, because the hop enqueues the finish at
    /// `source_hop.rs` 720 only after the create response the case released at its
    /// gate comes back, and the arrival `second.arrival()` waits for is posted
    /// while that response is still in flight. The queue long-polls an empty one
    /// for `HOLD` — 58 s, `event_queue.rs` 53 — and wakes on an enqueue
    /// (`notify_waiters()` at 248), so the post returns the event as soon as it
    /// stands there; the loop is for the other two answers, an expired hold and a
    /// concurrent poll, which `caps.rs` 1203 and 1206 write as 502 and 503 over
    /// `PollReply::Empty` and `PollReply::Busy`. A non-success status is therefore
    /// the queue saying it has nothing yet and not a failed read. Events drain on
    /// a reply (`state.events.drain(..)` at 280), so each poll answers with what
    /// stands on the queue at that instant and the loop keeps looking for the one
    /// it names.
    async fn teleport_finish(events: &str) -> ferroan_llsd::Llsd {
        let deadline = Instant::now() + Duration::from_secs(90);
        loop {
            let reply = reqwest::Client::new()
                .post(events)
                .body(Vec::new())
                .send()
                .await
                .expect("the event queue answers");
            let status = reply.status();
            if status.is_success() {
                let value = ferroan_llsd::from_xml(&reply.bytes().await.expect("its body"))
                    .expect("the queue reply is LLSD");
                for event in value.get("events").as_array() {
                    if event.get("message").as_str() == "TeleportFinish" {
                        return event.clone();
                    }
                }
            }
            assert!(
                Instant::now() < deadline,
                "no TeleportFinish stood on the source's event queue within the \
                 bound, so the hop never enqueued one; the last poll answered {status}"
            );
        }
    }

    /// Both forms of packet 65, driven to the second region of the same grid and
    /// read back **at that region** (Q916, the review's finding 6).
    ///
    /// The review's finding 6 replaced the transfer with a recording: the
    /// arguments were copied, the output channel ignored and the call returned, so
    /// the landmark and home cases passed even if no receiving region ever created
    /// the avatar. This drives the production hop instead — `HopEnv::from_region`
    /// over the source's own configuration and `HopEnv::install`, the two calls
    /// `circuit_dispatch.rs` 1178 and `startup.rs` 3525 make — against a second
    /// `SimulationState` served on its own listener, with the destination resolved
    /// through a grid that answers with that region's row. No argument of the
    /// transfer is written here: the handle comes from the packet's own leg, the
    /// position from the module's reduction and the endpoint from the grid row.
    ///
    /// The endpoint reaches the viewer decoded and not handed over. The row
    /// registers the circuit's UDP port as `serverPort` beside the HTTP
    /// `serverURI`, `source_hop.rs` 620 reads that endpoint off the row and 713
    /// packs it into `TeleportFinish`, and the case connects to the address and
    /// port it decodes back out. The review's finding was that both cases passed
    /// with an unreachable destination: the row named the HTTP listener's port
    /// while the case connected its viewer to the circuit's socket directly, and
    /// read the finish only after the root promotion that connection had caused.
    ///
    /// The source's presence is [`HopPresence::Idle`], which is what this rig's
    /// viewer is: it opens one circuit on a bare `CircuitServer` and never goes
    /// through a source `SimulationState`, so there is no session to demote. A
    /// far hop with no session still completes, and the two presence calls a far
    /// hop makes on success are no-ops on `Idle`.
    ///
    /// What is asserted is read at the destination and on the viewer's two
    /// channels, and the review's two findings 6 are what those reads witness.
    /// The root transition is the receiving dispatcher's own now: the avatar is
    /// handed to `dispatch_circuits` and the viewer completes movement on the
    /// destination circuit, so the promoted root's identity, position and look-at
    /// are read back off the region and not written by the case (the old 2818
    /// called `accepted.mark_root()` itself, before the viewer read the finish or
    /// connected to the destination). The notification order is observable rather
    /// than inferred: the destination's create response is held by a gate until
    /// the viewer has read the teleport start, so a hop that sent the start only
    /// after the finish enqueue — `source_hop.rs` 651 moved below 720 — leaves the
    /// create held and no start to gather, and the case fails on its ten-second
    /// start wait. The two channels' production order is `source_hop.rs` 651 (the
    /// start) then 720 (the finish enqueue), and `source_hop.rs`'s own
    /// `a_successful_hop_sends_start_then_the_finish_event` pins the whole
    /// interleaving against a real `CapsServer`.
    ///
    /// `reads` is the source's grid leg for this form, `packet` the identifier the
    /// viewer sent (nil is the home form), `flags` the pair the pin's module sends
    /// read off its compiled enum, and `stored` the look-at the destination ends
    /// up holding.
    async fn the_transfer_completes_at_the_second_region(
        reads: GridReads,
        agent: Uuid,
        packet: Uuid,
        flags: u32,
        stored: [f32; 3],
    ) {
        let mut second = SecondRegion::start(FAR_REGION, agent).await;
        let grid = MockGrid::start(
            FAR_REGION,
            &second.base,
            second.endpoint.port(),
            second.udp.port(),
        )
        .await;
        let caps_listener = TcpListener::bind("127.0.0.1:0")
            .await
            .expect("a loopback port");
        let source_base = format!(
            "http://{}",
            caps_listener.local_addr().expect("the bound address")
        );
        let source = region_at(&source_base, &grid.base, OWN_REGION, OWN_LOCATION);
        let hop_caps = CapsRegistry::new(&source_base).expect("the source's own caps registry");
        let seed = format!("/CAPS/{SEED}0000/");
        hop_caps
            .register_agent(&seed, agent)
            .expect("the viewer's seed registers");
        // Served before the first read below. The listener is bound and nothing
        // answers on it until something accepts, and a post into an unaccepted
        // backlog is a post that never comes back.
        let serving_caps = hop_caps.clone();
        let _caps_serving = tokio::spawn(async move {
            axum::serve(caps_listener, serving_caps.router())
                .await
                .expect("the source's caps serve");
        });
        // The viewer's own event queue, read the way a viewer reads it: the seed
        // names the queue and one post to that URL answers with what stands on it.
        // This is `child_drive.rs`'s read and `source_hop.rs`'s `poll_finish`.
        let events = {
            let reply = reqwest::Client::new()
                .post(format!("{source_base}{seed}"))
                .header("content-type", "application/llsd+xml")
                .body("<llsd><array><string>EventQueueGet</string></array></llsd>")
                .send()
                .await
                .expect("the seed answers");
            assert!(reply.status().is_success(), "the seed capability answers");
            ferroan_llsd::from_xml(reply.text().await.expect("the seed's body").as_bytes())
                .expect("the seed reply is LLSD")
                .get("EventQueueGet")
                .as_str()
                .to_owned()
        };
        let hop =
            HopEnv::from_region(&source, hop_caps.clone(), HopPresence::Idle).install(HopLogin {
                agent_id: agent,
                session_id: Uuid::from_u128(0x863_0002),
                secure_session_id: Uuid::from_u128(0x863_0003),
                circuit_code: 71,
                caps_path: SEED.to_string(),
                first_name: "Ferroan".to_owned(),
                last_name: "Hop".to_owned(),
                viewer: "Ferroan Bot 0.1.0".to_owned(),
                channel: "Ferroan Bot".to_owned(),
                mac: "aabb".to_owned(),
                id0: "ccdd".to_owned(),
                service_urls: vec![("HomeURI".to_owned(), "/".to_owned())],
                appearance: None,
            });
        let viewer = Viewer::open_with_hop(posted_frame(agent).await, agent, reads, hop).await;

        let mut request = TeleportLandmarkRequest::default();
        request.info.agent_id = viewer.expect.agent_id;
        request.info.session_id = viewer.expect.session_id;
        request.info.landmark_id = packet;
        viewer.send(&request, 2).await;

        // The lookup the handle earned, read before anything else so a case that
        // never reached the grid fails on the grid and not on a timeout.
        let lookup = grid.lookup().await;
        assert!(
            lookup.contains(&format!("X={FAR_WORLD_X}"))
                && lookup.contains(&format!("Y={FAR_WORLD_Y}")),
            "the grid was asked for the cell the destination handle names, so the \
             handle was resolved and not copied; the form: {lookup}"
        );

        // The viewer's two channels, read in the order the production sequence
        // puts them in, and in an order that witnesses itself (Q916, the review's
        // second finding 6). The start goes out at `source_hop.rs` 651 and the
        // destination's create at 688, so with the create held by the gate the
        // start is already on the wire by the time it is read here: a hop that
        // reached the start only after the finish enqueue — the review's
        // mutation — would have its create still held and no start to gather, and
        // this wait fails instead of passing. The finish is read at the end of the
        // case, after the gate is released and the queue has it.
        let started = viewer.await_id(TeleportStart::ID).await;
        assert_eq!(started.len(), 1, "one teleport start, not one per leg");
        // Not `packet`, the identifier the case passed in: this is the datagram
        // the region sent back.
        let start_datagram = parse_packet(&started[0].1).expect("the gathered datagram parses");
        assert!(start_datagram.reliable(), "the start is a reliable packet");
        let start = start_datagram
            .decode::<TeleportStart>()
            .expect("a teleport start");
        assert_eq!(
            start.info.teleport_flags, flags,
            "the flags the viewer was sent are the module's own"
        );
        // The start is observed while the destination's create is still held, so
        // the create — and with it the accept, the seat and the finish — runs now,
        // in production's own order. Releasing the gate here is what lets the rest
        // of the case proceed; a hop that never sent the start would leave this
        // wait at its ten-second deadline and the gate still held.
        second.gate.release();

        let accepted = second.arrival().await;
        assert_eq!(
            accepted.expect.agent_id, agent,
            "the avatar the second region accepted is the one the viewer named"
        );
        assert_eq!(
            accepted.expect.region_id, FAR_REGION,
            "and it landed in the region the grid row named, not in the departing one"
        );
        assert_eq!(
            accepted.start_pos, LEG_TARGET,
            "the position the module asked for, carried by the transfer itself"
        );
        assert_eq!(
            accepted.teleport_flags, flags,
            "the module's own flags, from the pin's compiled enum and not from a \
             Rust constant"
        );
        assert!(
            !accepted.via_login,
            "a transfer child is not a login, which is what keeps the destination \
             from refusing it (`AgentFields::parse`)"
        );
        assert_eq!(
            (accepted.first_name.as_str(), accepted.last_name.as_str()),
            ("Ferroan", "Hop"),
            "the login the hop carried across"
        );

        let pose = second.stored_pose(&accepted).await;
        assert_eq!(
            pose.position, LEG_TARGET,
            "the position the second region seated the avatar at"
        );
        assert_eq!(
            pose.look_at, stored,
            "the look-at the second region stored, reduced the way the pin reduces \
             it and not zeroed on the way"
        );
        assert_eq!(
            pose.origin, OWN_REGION,
            "the region it came from, which `store_update` refuses to leave nil"
        );

        // The root transition is the receiving dispatcher's own now (Q916, the
        // review's first finding 6), and not a `mark_root` the case calls. The
        // avatar is handed to the region's `dispatch_circuits`, the viewer
        // completes movement on the destination circuit, and the dispatcher's
        // promoted arm at `circuit_dispatch.rs` 1344 promotes it. The seat the
        // root ends up holding is read back off the same slot the hop's update is
        // waiting on, which is what releases that update's `wait_for_root`.
        let slot = accepted.return_slot.clone();
        let generation = accepted.generation();
        let (dest_agent, dest_session, dest_code) = (
            accepted.expect.agent_id,
            accepted.expect.session_id,
            accepted.expect.circuit_code,
        );
        second.spawn_dispatcher(accepted);

        // The viewer reads the finish **before** it contacts the destination,
        // which is the order the pin puts the two in: `EntityTransferModule.cs`
        // 1241 sends the viewer's endpoint inside `TeleportFinish`, and 1250-1251
        // says receipt of it is what makes the client send
        // `CompleteMovementIntoRegion` at the destination, "which triggers a whole
        // shebang of things there, including MakeRoot". The hop enqueues the
        // finish at `source_hop.rs` 720 and posts its `update_agent` only after
        // that, so the event stands on the source's queue while the dispatcher
        // this case just started is still taking the arrival.
        assert!(
            viewer
                .hits(ferroan_protocol::msgs::TeleportFinish::ID)
                .is_empty(),
            "TeleportFinish is an event on the caps queue and never a packet"
        );
        let finish = teleport_finish(&events).await;
        let body = finish.get("body").get("Info").at(0);
        assert_eq!(
            body.get("RegionHandle").as_u64(),
            FAR_HANDLE,
            "the finish names the second region and not the one the viewer left"
        );
        // Not the flags above. The pin overwrites them here: `EventQueueGetHandlers.cs`
        // 118-122, under its own comment "not sure why flags get overwritten here",
        // reduces whatever the caller passed to `ViaLocation`, or
        // `ViaLocation | IsFlying` for a flying avatar. The module's own pair is
        // what the **start** packet carries; the finish carries the reduction, and
        // the expected value is read out of the same compiled enum as `flags` is.
        assert_eq!(
            body.get("TeleportFlags").as_u32(),
            pin_flag("ViaLocation"),
            "the finish carries the pin's reduction of the flags, not the \
             module's pair the start carried"
        );
        assert_eq!(
            body.get("RegionSizeX").as_u32(),
            SECOND_SIZE,
            "the second region's own size, from the grid row"
        );
        assert_eq!(body.get("SimIP").as_binary(), [127, 0, 0, 1]);
        // The port is the circuit's and not the HTTP listener's: `serverPort` is
        // the UDP cell a region registers (`grid.rs` 2554) and the one
        // `GridRegion.ExternalEndPoint` pairs with the host the viewer is told to
        // reach (`IGridService.cs` 473-476). The rig used to advertise the HTTP
        // port here — 37169 and 33893 against circuits on 42017 and 56478 — and
        // both cases passed anyway, because the case connected its viewer to
        // `second.udp` rather than to what its own row said.
        assert_eq!(
            body.get("SimPort").as_i32(),
            i32::from(second.udp.port()),
            "the circuit the destination's dispatcher serves"
        );
        // The viewer connects where the finish told it to. Decoding the event is
        // what makes the destination the rig's witness and not the case's: this
        // endpoint is the one `source_hop.rs` 620 read off the grid row and 713
        // packed into the event, so a row naming an unreachable port fails here
        // instead of the case reaching past it to a socket of its own choosing.
        let octets: [u8; 4] = body
            .get("SimIP")
            .as_binary()
            .try_into()
            .expect("SimIP is four address bytes");
        let decoded = SocketAddr::from((
            std::net::Ipv4Addr::from(octets),
            u16::try_from(body.get("SimPort").as_i32()).expect("SimPort is a port"),
        ));
        assert_eq!(
            decoded, second.udp,
            "the endpoint the finish decodes to is the circuit the dispatcher serves"
        );
        let destination = DestinationViewer::connect(decoded).await;
        // The circuit code the viewer answers with is the one the destination
        // handed back in the accept, and the movement completion below is what the
        // pin says receipt of the finish triggers.
        let mut code = UseCircuitCode::default();
        code.circuit_code.id = dest_agent;
        code.circuit_code.session_id = dest_session;
        code.circuit_code.code = dest_code;
        destination.send(&code, 1).await;
        let mut movement = CompleteAgentMovement::default();
        movement.agent_data.agent_id = dest_agent;
        movement.agent_data.session_id = dest_session;
        movement.agent_data.circuit_code = dest_code;
        destination.send(&movement, 2).await;

        // The production promotion, waited for on the seat itself: `note_rooted`
        // runs inside `mark_root`, which only the dispatcher's promoted arm
        // calls, so a dispatcher that never promotes — or one whose promotion is
        // disabled, the review's mutation — never roots this seat and the poll
        // runs out its budget. The wait is a bounded poll and not one long
        // `wait_root`: `wait_root` reads the rooted flag and only then registers
        // its wakeup, so a `notify_one` landing in that window is missed and a
        // single long wait sits out its whole budget after the seat is already
        // root. Polling re-reads the flag through `wait_root`'s own rooted test
        // every 100 ms, so the root is found within a poll of the promotion and
        // the budget still bounds a dispatcher that never promotes.
        let rooted_deadline = Instant::now() + Duration::from_secs(25);
        let mut rooted = false;
        while Instant::now() < rooted_deadline {
            if slot.wait_root(Duration::from_millis(100)).await {
                rooted = true;
                break;
            }
        }
        assert!(
            rooted,
            "the destination's dispatcher never promoted the arrival to root, so \
             the viewer's CompleteAgentMovement on the destination circuit did not \
             make it root"
        );
        assert!(
            !slot.is_child(),
            "the promoted avatar is no longer a child, which `note_rooted` clears"
        );
        // The root avatar's identity, read back out of the region: the prepared
        // identity `mark_root` publishes at `simulation.rs` 505, this generation's,
        // for this agent.
        let identity = second
            .state
            .child_identity(agent)
            .expect("the region published the arrival's identity as its root");
        assert_eq!(identity.agent_id, agent, "the root is the arriving avatar");
        assert_eq!(
            identity.generation, generation,
            "and it is the generation the dispatcher promoted, not a later one"
        );
        assert_eq!(
            (identity.first_name.as_str(), identity.last_name.as_str()),
            ("Ferroan", "Hop"),
            "the root avatar carries the login the hop carried across"
        );
        // The region's own root count, which `publish_agents` writes from the
        // session `mark_root` sets: zero before the promotion, one after.
        let diag = second.state.meters().diag_lines();
        assert!(
            diag.contains("root_agents: 1"),
            "the region counts one root avatar after the promotion; the \
             diagnostics: {diag}"
        );
        // The root avatar's position and look-at: the seat the region stored, read
        // after the promotion, which is the seat the root now holds and the
        // position the dispatcher reported to the grid.
        let root_pose = slot.pose();
        assert_eq!(
            root_pose.position, LEG_TARGET,
            "the root avatar holds the position the second region seated it at"
        );
        assert_eq!(
            root_pose.look_at, stored,
            "and the look-at the destination stored, reduced the way the pin \
             reduces it"
        );
        assert!(
            viewer.hits(TeleportFailed::ID).is_empty(),
            "the transfer completed, so the viewer was told nothing failed"
        );
        assert!(
            viewer.hits(TeleportLocal::ID).is_empty(),
            "and it was not told to land locally"
        );
    }

    /// A (65) naming a landmark in a **second region on the same grid** completes
    /// the transfer there: the avatar is accepted at that region, seated at the
    /// position the module asked for, and the viewer gets the teleport start and
    /// then the finish (Q916, the review's finding 6).
    ///
    /// The reduction is the witness that the row was read and not only the asset.
    /// `EntityTransferModule.RequestTeleportLandmark` 1660 calls
    /// `Util.CompareRegionHandles` with the landmark's handle, its position and
    /// the **row's** world location and size, and keeps the reduced offset on
    /// success or the landmark's own position on the `else` at 1665. The landmark
    /// below carries `FAR_HANDLE` and a position inside `ROW_FAR`'s rectangle, so
    /// the two differences are zero, the position reduces to itself and the
    /// transfer carries `[40, 200, 30]` — which is what the second region's seat
    /// holds. A door that skipped the compare and passed the landmark's own
    /// position through would carry the same bytes here, which is why `ROW_HERE`'s
    /// own case, whose rectangle and handle are this region's, is the one that
    /// witnesses the reduction; what this case witnesses is the destination.
    ///
    /// The flags are `SetLastToTarget | ViaLandmark`, both branches of 1660-1667's
    /// own pair, and the look-at is zero because the pin's viewer-side caller hands
    /// the module `Vector3.Zero` at 1640 and the module passes it unchanged to
    /// both `RequestTeleportLocation` calls. `look_axes` answers unit X for a zero
    /// look, so `[1, 0, 0]` is what the destination stores.
    #[tokio::test]
    async fn a_landmark_request_to_a_second_region_on_the_same_grid_completes_there() {
        let agent = Uuid::from_u128(0x916_000c);
        let landmark_id = Uuid::from_u128(0x916_000d);
        let asked = Arc::new(Mutex::new(Vec::new()));
        let reads = GridReads {
            landmark: Arc::new(FixedLandmarkRegion { answer: ROW_FAR }),
            landmark_asset: Arc::new(FixedLandmarkAsset {
                asked: Arc::clone(&asked),
                answer: landmark_far(),
            }),
            ..GridReads::every_leg_silent()
        };
        the_transfer_completes_at_the_second_region(
            reads,
            agent,
            landmark_id,
            pin_flag("SetLastToTarget") | pin_flag("ViaLandmark"),
            [1.0, 0.0, 0.0],
        )
        .await;
        assert_eq!(
            *asked.lock().unwrap(),
            vec![landmark_id],
            "the asset read is the packet's own identifier"
        );
    }

    /// A (65) whose identifier is zero and whose **home is a second region on the
    /// same grid** completes the transfer there the same way, with the home leg's
    /// own flags and the stored home's look-at (Q916, the review's finding 6).
    ///
    /// The second form of the packet: `TeleportHome` reads `uinfo.HomeRegionID`,
    /// resolves it through `GetRegionByUUID` and calls `Teleport(sp,
    /// regionInfo.RegionHandle, uinfo.HomePosition, uinfo.HomeLookAt,
    /// SetLastToTarget | ViaHome)` (`EntityTransferModule.cs` 1742-1754), which is
    /// the same core the landmark leg reaches through `RequestTeleportLocation`.
    /// The case above and this one together exercise both forms to a destination a
    /// local-only circuit could not serve and a receiving region that never seated
    /// anyone could not pass.
    ///
    /// The look-at is the stored home's and not zero, which is the difference from
    /// the landmark leg and the reason this case carries one: `TeleportHome` passes
    /// `uinfo.HomeLookAt` through at 1753 and nothing rewrites it on this path. It
    /// is `HOME_LOOK` rather than an arbitrary vector because the pin's flattening
    /// is exact on a unit horizontal, so what the destination stores is the ask
    /// and not a normalisation this test would have to reproduce to state.
    #[tokio::test]
    async fn a_home_request_to_a_second_region_on_the_same_grid_completes_there() {
        let agent = Uuid::from_u128(0x916_000e);
        let asked = Arc::new(Mutex::new(Vec::new()));
        let reads = GridReads {
            home: Arc::new(FixedHome {
                asked: Arc::clone(&asked),
                answer: HomeOutcome::Found(HomeInfo {
                    handle: FAR_HANDLE,
                    position: LEG_TARGET,
                    look_at: HOME_LOOK,
                }),
            }),
            ..GridReads::every_leg_silent()
        };
        the_transfer_completes_at_the_second_region(
            reads,
            agent,
            Uuid::nil(),
            pin_flag("SetLastToTarget") | pin_flag("ViaHome"),
            [0.0, 1.0, 0.0],
        )
        .await;
        assert_eq!(
            *asked.lock().unwrap(),
            vec![agent],
            "one home read, for the circuit's own agent"
        );
    }

    /// A (65) whose identifier is zero is the whole home request, and the pin
    /// sends the viewer home without reading any asset:
    /// `LLClientView.cs` 10750 raises `OnTeleportHomeRequest(c.m_agentId, c)`
    /// inside the `else` of `if (!lmid.IsZero())` at 10714 and returns, so the
    /// asset read at 10717 is never reached.
    ///
    /// The recording of the agent the home read was asked for is the witness that
    /// branch ran and not the teleport. The pin passes **the circuit's own**
    /// agent id and not the packet's, so the request below names a different one
    /// on purpose: a door that read the packet's identifier would still send the
    /// viewer home and would still carry the same pair, and only the recorded
    /// argument says which of the two it used. The flags are the second witness —
    /// `SetLastToTarget | ViaHome` is `EntityTransferModule.TeleportHome` 1753-1754's
    /// own pair, and a door that reached the landmark leg instead would carry
    /// `ViaLandmark`.
    ///
    /// The look-at is the third, and it only witnesses because of what it is.
    /// `TeleportHome` passes `uinfo.HomeLookAt` through at 1753 and this home is
    /// the region's own, so the landing is `TeleportAgentWithinRegion` and 753-759
    /// runs on it: Z is zeroed and a horizontal under 0.01 becomes (1, 0). A
    /// stored [`LOOK`] is therefore the same three numbers a **dropped** look-at
    /// produces, and the case would stay green over a leg that never read the
    /// stored row's look-at at all. [`HOME_HERE_LOOK`] is flat and north, so the
    /// rewrite leaves it alone and the wire carries exactly what the row carried.
    #[tokio::test]
    async fn a_landmark_request_with_a_zero_identifier_sends_the_viewer_home() {
        let agent = Uuid::from_u128(0x916_0006);
        let frame = posted_frame(agent).await;
        let asked = Arc::new(Mutex::new(Vec::new()));
        let asset_asked = Arc::new(Mutex::new(Vec::new()));
        let reads = GridReads {
            home: Arc::new(FixedHome {
                asked: Arc::clone(&asked),
                answer: HomeOutcome::Found(HomeInfo {
                    handle: OWN_HANDLE,
                    position: LEG_TARGET,
                    look_at: HOME_HERE_LOOK,
                }),
            }),
            landmark_asset: Arc::new(FixedLandmarkAsset {
                asked: Arc::clone(&asset_asked),
                answer: LandmarkAssetOutcome::Failed,
            }),
            ..GridReads::every_leg_silent()
        };
        let viewer = Viewer::open_with(frame, agent, reads).await;

        let mut request = TeleportLandmarkRequest::default();
        request.info.agent_id = Uuid::from_u128(0x916_0007);
        request.info.session_id = Uuid::from_u128(0x916_0008);
        request.info.landmark_id = Uuid::nil();
        viewer.send(&request, 2).await;

        let starts = viewer.await_id(TeleportStart::ID).await;
        let locals = viewer.await_id(TeleportLocal::ID).await;
        assert_eq!(
            (starts.len(), locals.len()),
            (1, 1),
            "one acceptance, as the home leg's `Teleport` writes"
        );
        assert!(
            viewer.hits(TeleportFailed::ID).is_empty(),
            "the home leg was not refused"
        );
        let sent_start = parse_packet(&starts[0].1).unwrap();
        let sent_local = parse_packet(&locals[0].1).unwrap();
        assert!(
            starts[0].0 < locals[0].0,
            "the start precedes the local, as 752 and 761 write them"
        );
        let flags = SET_LAST_TO_TARGET | VIA_HOME;
        assert_eq!(
            sent_start
                .decode::<TeleportStart>()
                .unwrap()
                .info
                .teleport_flags,
            flags,
            "`SetLastToTarget | ViaHome`, the home leg's own pair"
        );
        let landed = sent_local.decode::<TeleportLocal>().unwrap();
        assert_eq!(landed.info.teleport_flags, flags);
        assert_eq!(
            landed.info.agent_id, viewer.expect.agent_id,
            "the answer names the circuit's own agent"
        );
        assert_eq!(landed.info.position.to_array(), LEG_TARGET);
        assert_eq!(
            landed.info.look_at.to_array(),
            HOME_HERE_LOOK,
            "the stored home look-at, passed through at 1753 and left alone by \
             753-759, which zeroes its Z and replaces a horizontal under 0.01 with \
             (1, 0): a home leg that dropped the stored look-at would write \
             (1, 0, 0) here instead"
        );
        assert_eq!(
            asked.lock().unwrap().as_slice(),
            [viewer.expect.agent_id].as_slice(),
            "one home read, for the circuit's own agent and not for the one the packet named"
        );
        assert!(
            asset_asked.lock().unwrap().is_empty(),
            "and no landmark asset read at all: 10714's `else` returns before 10717"
        );
    }

    /// A (65) whose identifier names a landmark the grid holds: the asset is
    /// read, the destination row is read, the position is reduced and the viewer
    /// lands where the landmark names.
    ///
    /// The reduction is the reason this test's landmark carries this region's own
    /// handle. `EntityTransferModule.RequestTeleportLandmark` 1660 calls
    /// `Util.CompareRegionHandles` with the landmark's handle, its position and
    /// the destination row's world location and size, and keeps the reduced
    /// position when the compare succeeds; with the landmark's handle equal to
    /// the row's, the two differences are zero and a position inside the 256 m
    /// rectangle reduces to itself, so the target the viewer lands on is the
    /// landmark's own and the move stays within this region. A landmark naming
    /// another region would take the hop leg instead, which the Q916 brief's
    /// foreign-grid part defers.
    ///
    /// `look_at` is the third witness and the weakest-looking one. The asset
    /// carries no look-at, the pin's viewer-side caller hands the module
    /// `Vector3.Zero` (1640) and the module passes that unchanged to both of its
    /// `RequestTeleportLocation` calls (1663, 1667); the landing then zeroes its z
    /// and replaces a horizontal whose x and y are both under 0.01 with
    /// `(1, 0, 0)` (753-759). The pair on the wire therefore witnesses that the
    /// rewrite ran on a zero, and not that a zero is what arrived: this rig's
    /// presence carries [`LOOK`] as its own look-at and the rewrite leaves that
    /// alone, so a door that passed the presence's look-at instead would write the
    /// same three numbers. The case does not claim to tell the two apart.
    #[tokio::test]
    async fn a_landmark_request_reaches_the_viewer_where_the_landmark_names() {
        let agent = Uuid::from_u128(0x916_0009);
        let landmark_id = Uuid::from_u128(0x916_000a);
        let (viewer, asked) = landmark_viewer(agent, landmark_here(), ROW_HERE).await;

        let mut request = TeleportLandmarkRequest::default();
        request.info.agent_id = viewer.expect.agent_id;
        request.info.session_id = viewer.expect.session_id;
        request.info.landmark_id = landmark_id;
        viewer.send(&request, 2).await;

        let starts = viewer.await_id(TeleportStart::ID).await;
        let locals = viewer.await_id(TeleportLocal::ID).await;
        assert_eq!(
            (starts.len(), locals.len()),
            (1, 1),
            "one acceptance, as the landmark leg's `Teleport` writes"
        );
        assert!(
            viewer.hits(TeleportFailed::ID).is_empty(),
            "the landmark leg was refused: the grid holds the asset and the region"
        );
        assert!(
            starts[0].0 < locals[0].0,
            "the start precedes the local, as 752 and 761 write them"
        );
        let sent_start = parse_packet(&starts[0].1).unwrap();
        let sent_local = parse_packet(&locals[0].1).unwrap();
        let flags = SET_LAST_TO_TARGET | VIA_LANDMARK;
        assert_eq!(
            sent_start
                .decode::<TeleportStart>()
                .unwrap()
                .info
                .teleport_flags,
            flags,
            "`SetLastToTarget | ViaLandmark`, the pair 1663 and 1667 hand \
             `RequestTeleportLocation` whatever flags the caller passed"
        );
        let landed = sent_local.decode::<TeleportLocal>().unwrap();
        assert_eq!(landed.info.teleport_flags, flags);
        assert_eq!(landed.info.agent_id, viewer.expect.agent_id);
        assert_eq!(
            landed.info.position.to_array(),
            LEG_TARGET,
            "the reduced position, which is the landmark's own inside this region's rectangle"
        );
        assert_eq!(
            landed.info.look_at.to_array(),
            LOOK,
            "the pin's `Vector3.Zero` at 1640, rewritten by the landing at 753-759"
        );
        assert_eq!(
            asked.lock().unwrap().as_slice(),
            [landmark_id].as_slice(),
            "one asset read, for the identifier the packet named"
        );
    }

    /// The pin's first asset sentence. `lma is null` at 10729 — after
    /// `FindAssetInUserAssetServer` (10724) has also answered null — is
    /// `SendTeleportFailed("Could not find the landmark asset data")` (10730),
    /// and it is the whole of the grid's answer for a landmark it does not hold.
    ///
    /// The sentence is transcribed here rather than read out of
    /// `ferroan-client`'s constant on purpose: the constant is the value under
    /// test, and a test that read it back would stay green over a door that sent
    /// any other string. The precedent in this file is the recorded lure's own
    /// refusal, which names `teleport::FAIL_PROCESS` in a comment and asserts the
    /// words.
    #[tokio::test]
    async fn a_landmark_the_grid_does_not_hold_answers_the_viewers_own_sentence() {
        let agent = Uuid::from_u128(0x916_000b);
        let landmark_id = Uuid::from_u128(0x916_000c);
        let (viewer, asked) = landmark_viewer(agent, LandmarkAssetOutcome::Missing, ROW_HERE).await;

        let mut request = TeleportLandmarkRequest::default();
        request.info.agent_id = viewer.expect.agent_id;
        request.info.session_id = viewer.expect.session_id;
        request.info.landmark_id = landmark_id;
        viewer.send(&request, 2).await;

        let failed = viewer.await_id(TeleportFailed::ID).await;
        assert_eq!(failed.len(), 1, "one refusal and nothing else");
        assert!(
            viewer.hits(TeleportLocal::ID).is_empty(),
            "a landmark the grid does not hold must not land the viewer"
        );
        let refusal = parse_packet(&failed[0].1)
            .unwrap()
            .decode::<TeleportFailed>()
            .unwrap();
        assert_eq!(
            refusal.info.agent_id, viewer.expect.agent_id,
            "the refusal names the circuit's own agent"
        );
        assert_eq!(
            ferroan_protocol::field_str(&refusal.info.reason),
            "Could not find the landmark asset data",
            "`ferroan-client`'s `teleport::LANDMARK_NO_ASSET`, which 10730 sends"
        );
        assert_eq!(
            asked.lock().unwrap().as_slice(),
            [landmark_id].as_slice(),
            "and the read the refusal answers did happen, for the packet's identifier"
        );
    }

    /// The pin's second asset sentence, for a body `AssetLandmark` refuses.
    /// 10739-10745 catches the `FormatException` its constructor's walk throws
    /// and sends `"Could not read the landmark asset data"` (10743); the two
    /// refusals the decode names — no usable `region_id`, no usable `local_pos`
    /// (`AssetLandmark.cs` 109-112) — are one `catch` in the pin and so one
    /// sentence on the wire.
    #[tokio::test]
    async fn a_landmark_the_viewer_cannot_read_answers_the_second_sentence() {
        let agent = Uuid::from_u128(0x916_000d);
        let (viewer, _asked) =
            landmark_viewer(agent, LandmarkAssetOutcome::Unreadable, ROW_HERE).await;

        let mut request = TeleportLandmarkRequest::default();
        request.info.agent_id = viewer.expect.agent_id;
        request.info.session_id = viewer.expect.session_id;
        request.info.landmark_id = Uuid::from_u128(0x916_000e);
        viewer.send(&request, 2).await;

        let failed = viewer.await_id(TeleportFailed::ID).await;
        assert_eq!(failed.len(), 1, "one refusal and nothing else");
        assert!(
            viewer.hits(TeleportLocal::ID).is_empty(),
            "a landmark that could not be read must not land the viewer"
        );
        let refusal = parse_packet(&failed[0].1)
            .unwrap()
            .decode::<TeleportFailed>()
            .unwrap();
        assert_eq!(
            ferroan_protocol::field_str(&refusal.info.reason),
            "Could not read the landmark asset data",
            "`ferroan-client`'s `teleport::LANDMARK_UNREADABLE`, which 10743 sends"
        );
    }

    /// Ferroan's own ceiling and the pin's one sentence. A body past
    /// `region.landmark-asset-text-bytes` is not read, and from the viewer's side
    /// a body too long to read is a body that could not be read, so the answer is
    /// 10743's and not a sentence of Ferroan's own. The two are told apart in the
    /// limit's readout and not on the wire, which is what this test holds open:
    /// the pin parses whatever its length (`AssetLandmark.InternData` 64-113
    /// bounds nothing) and a viewer must not be able to tell the two apart.
    #[tokio::test]
    async fn a_landmark_past_the_decode_ceiling_answers_the_same_sentence() {
        let agent = Uuid::from_u128(0x916_000f);
        let (viewer, _asked) =
            landmark_viewer(agent, LandmarkAssetOutcome::Oversize, ROW_HERE).await;

        let mut request = TeleportLandmarkRequest::default();
        request.info.agent_id = viewer.expect.agent_id;
        request.info.session_id = viewer.expect.session_id;
        request.info.landmark_id = Uuid::from_u128(0x916_0010);
        viewer.send(&request, 2).await;

        let failed = viewer.await_id(TeleportFailed::ID).await;
        assert_eq!(failed.len(), 1, "one refusal and nothing else");
        let refusal = parse_packet(&failed[0].1)
            .unwrap()
            .decode::<TeleportFailed>()
            .unwrap();
        assert_eq!(
            ferroan_protocol::field_str(&refusal.info.reason),
            "Could not read the landmark asset data",
            "the pin's sentence, and not one naming a ceiling the viewer has no use for"
        );
    }

    /// The pin's third sentence, and the one the destination row answers.
    /// `EntityTransferModule.RequestTeleportLandmark` 1653 tests the row for
    /// null — which is also what a row whose cells cannot be read answers — and
    /// 1656 sends `"Landmark region not found"`. It is a different sentence from
    /// the two above and from the name leg's, and it arrives **after** the asset
    /// was read, so a door that read the asset and then refused it here has to
    /// have read the asset first; the recorded identifier below is that witness.
    #[tokio::test]
    async fn a_landmark_whose_region_the_grid_does_not_know_answers_the_third() {
        let agent = Uuid::from_u128(0x916_0011);
        let landmark_id = Uuid::from_u128(0x916_0012);
        let (viewer, asked) =
            landmark_viewer(agent, landmark_here(), LandmarkRegionOutcome::NotFound).await;

        let mut request = TeleportLandmarkRequest::default();
        request.info.agent_id = viewer.expect.agent_id;
        request.info.session_id = viewer.expect.session_id;
        request.info.landmark_id = landmark_id;
        viewer.send(&request, 2).await;

        let failed = viewer.await_id(TeleportFailed::ID).await;
        assert_eq!(failed.len(), 1, "one refusal and nothing else");
        assert!(
            viewer.hits(TeleportLocal::ID).is_empty(),
            "a landmark whose region the grid does not know must not land the viewer"
        );
        let refusal = parse_packet(&failed[0].1)
            .unwrap()
            .decode::<TeleportFailed>()
            .unwrap();
        assert_eq!(
            ferroan_protocol::field_str(&refusal.info.reason),
            "Landmark region not found",
            "`ferroan-client`'s `teleport::LANDMARK_NO_REGION`, which 1656 sends"
        );
        assert_eq!(
            asked.lock().unwrap().as_slice(),
            [landmark_id].as_slice(),
            "the asset was read before the row was, as 10717 precedes 10754"
        );
    }

    /// `fixtures/lure-acceptance/answer.txt`, the pin's own answer to the packet
    /// beside it: `key value...` lines under `#` comments. Small by construction -
    /// a digest of one exchange and not a dump - so it is read whole at compile
    /// time and owes no run-time bound.
    const ANSWER: &str = include_str!("../../../fixtures/lure-acceptance/answer.txt");

    /// `fixtures/lure-acceptance/request.bin`, the bytes the pinned OpenMetaverse
    /// encoder wrote for that exchange, replayed below unedited.
    const REQUEST: &[u8] = include_bytes!("../../../fixtures/lure-acceptance/request.bin");

    /// The answer's rows, as the key and the rest of the line split on spaces.
    /// Comments and blank lines are dropped, so a fixture that grows a header
    /// cannot slide a row into another row's place.
    fn answer_rows() -> Vec<(&'static str, Vec<String>)> {
        ANSWER
            .lines()
            .map(str::trim)
            .filter(|line| !line.is_empty() && !line.starts_with('#'))
            .map(|line| {
                let mut fields = line.split(' ');
                let key = fields.next().unwrap_or("");
                (key, fields.map(String::from).collect())
            })
            .collect()
    }

    /// Every recorded row under `key`, in the file's order.
    fn answer_rows_for(key: &'static str) -> Vec<Vec<String>> {
        answer_rows()
            .into_iter()
            .filter(|(name, _)| *name == key)
            .map(|(_, value)| value)
            .collect()
    }

    /// The recorded value of `key`. A fixture that lost the line fails here by
    /// name rather than passing one row off as another's.
    fn answer_value(key: &str) -> String {
        let (_, value) = answer_rows()
            .into_iter()
            .find(|(name, _)| *name == key)
            .unwrap_or_else(|| panic!("answer.txt carries no `{key}` line"));
        match value.into_iter().next() {
            Some(text) => text,
            None => panic!("the `{key}` line of answer.txt carries no value"),
        }
    }

    /// The number a single-value answer line carries.
    fn answer_number(key: &str) -> u64 {
        let text = answer_value(key);
        match text.parse() {
            Ok(number) => number,
            Err(error) => panic!("answer.txt's `{key}` figure {text:?} is not a number: {error}"),
        }
    }

    /// The text a recorded row carries after `tag`.
    fn recorded_text(values: &[String], tag: &str) -> String {
        let start = values
            .iter()
            .position(|value| value == tag)
            .unwrap_or_else(|| panic!("the recorded row carries no `{tag}`: {values:?}"));
        match values.get(start + 1) {
            Some(text) => text.clone(),
            None => panic!("the `{tag}` figure is missing: {values:?}"),
        }
    }

    /// The number a recorded row carries after `tag`.
    fn recorded_number(values: &[String], tag: &str) -> u64 {
        let text = recorded_text(values, tag);
        match text.parse() {
            Ok(number) => number,
            Err(error) => panic!("the recorded `{tag}` figure {text:?} is not a number: {error}"),
        }
    }

    /// The three numbers a recorded row carries after `tag`.
    fn recorded_vector(values: &[String], tag: &str) -> [f32; 3] {
        let start = values
            .iter()
            .position(|value| value == tag)
            .unwrap_or_else(|| panic!("the recorded row carries no `{tag}`: {values:?}"));
        let tail = values
            .get(start + 1..start + 4)
            .unwrap_or_else(|| panic!("the `{tag}` figures are short: {values:?}"));
        let mut figures = [0f32; 3];
        for (slot, value) in figures.iter_mut().zip(tail) {
            match value.parse() {
                Ok(number) => *slot = number,
                Err(error) => {
                    panic!("the recorded `{tag}` figure {value:?} is not a number: {error}")
                }
            }
        }
        figures
    }

    /// Q863's closing FIX, and the only one of the three that replays a *success*.
    ///
    /// The review's words: both earlier tests could pass without replaying a
    /// successful request of the kind the reference client sends. `a_lure_acceptance_reaches_the_viewer_over_a_real_circuit`
    /// builds its packet 71 with Ferroan's own encoder and compares the answer
    /// against `fixtures/script-teleport/neighbour.cap`, whose leg is an LSL
    /// `llTeleportAgent` and carries `ViaLocation`; this one sends a recorded
    /// packet unedited and compares the answer against the recording of the pin
    /// answering those very bytes.
    ///
    /// The fixture is one exchange taken in one run
    /// ([tools/lure-acceptance-oracle](../../../tools/lure-acceptance-oracle/README.md)):
    /// `request.bin` is packet 71 as `UtopiaSkye.OpenMetaverse` 1.2.9's encoder
    /// writes it for a lure the reference client accepts, and `answer.txt` is the
    /// ordered `TeleportStart` and `TeleportLocal` the pin's
    /// `LureModule.OnTeleportLureRequest` (192-201) and `EntityTransferModule`'s
    /// within-region leg (695-775) answered *those* bytes with - the program
    /// decodes them again with the pinned decoder, the read
    /// `LLClientView.HandleTeleportLureRequest` 12280-12287 makes, and drives the
    /// handler from what it read. Every expectation below is read out of that
    /// file. Nothing here decodes the packet with Ferroan's own reader: that
    /// would be a round trip and proves nothing (D150).
    ///
    /// What the recording carries that neither earlier test does: a request whose
    /// handle *is* this region's, so the acceptance succeeds; the flag word a lure
    /// actually carries, `ViaLure`, on both packets of the answer; and the
    /// (1, 0, 0) look the pin writes for the `Vector3.Zero` its handler passes
    /// (`EntityTransferModule.cs` 753-759). The rig's premises are recorded beside
    /// them - a normal resident and not the rig's default god, a walking presence
    /// and not a flying one, movement allowed, and nothing sent to the viewer
    /// beside the pair - because each of those would fold another bit into the
    /// flags or refuse the request outright, and a recording that did not say so
    /// could not be told from a different exchange.
    #[tokio::test]
    async fn a_recorded_lure_acceptance_lands_the_viewer_where_the_pin_landed_it() {
        let agent = Uuid::from_u128(0x863_0001);
        let frame = Arc::new(TerrainFrame::start_without_map().unwrap());
        frame
            .post_login(
                agent,
                ferroan_scene::Presence {
                    position: [128.0, 128.0, 25.0],
                    rotation: [0.0, 0.0, 0.0, 1.0],
                    velocity: [0.0, 0.0, 0.0],
                    control_flags: 0,
                    draw_distance: 255.0,
                },
                Uuid::nil(),
            )
            .unwrap()
            .wait()
            .await
            .unwrap();
        frame.set_lure_module(true).unwrap().wait().await.unwrap();

        let viewer = Viewer::open(frame, agent).await;

        // The recording's premises, read before the wire is touched.
        assert_eq!(
            Uuid::parse_str(&answer_value("agent")).ok(),
            Some(viewer.expect.agent_id),
            "the recorded packet is for the circuit's own agent, which is what `circuit.rs` 3939 posts for"
        );
        assert_eq!(
            Uuid::parse_str(&answer_value("session")).ok(),
            Some(viewer.expect.session_id),
            "and carries the session id `Viewer::open` seats"
        );
        assert_eq!(
            answer_number("region-handle"),
            OWN_HANDLE,
            "the pin's own `RegionInfo.RegionHandle` (`RegionInfo.cs` 426-430) is the handle this circuit installs"
        );
        assert_eq!(
            answer_number("handle"),
            OWN_HANDLE,
            "and so is the figure the program packed the lure from"
        );
        assert_eq!(
            answer_number("region-world-x") as u32,
            OWN_WORLD_X,
            "the region's world X, the handle's high word"
        );
        assert_eq!(
            answer_number("region-world-y") as u32,
            OWN_WORLD_Y,
            "the region's world Y, the handle's low word"
        );
        assert_eq!(
            answer_number("region-tile-x"),
            u64::from(OWN_WORLD_X / 256),
            "the same region as the map tile `SceneHelpers.SetupScene` was handed, `Constants.RegionSize` 256 apart"
        );

        let lure = match Uuid::parse_str(&answer_value("lure")) {
            Ok(id) => id,
            Err(error) => panic!("answer.txt's `lure` is not a UUID: {error}"),
        };
        let (handle, x, y, z) = ferroan_scene::land_id::parse_fake_parcel_id_with_z(lure);
        assert_eq!(
            handle, OWN_HANDLE,
            "the lure's handle is this region's, which is what makes the acceptance within-grid and not a refusal"
        );
        assert_eq!(
            (x, y, z),
            (
                LEG_TARGET[0] as u32,
                LEG_TARGET[1] as u32,
                LEG_TARGET[2] as u32,
            ),
            "and the point inside it the lure names, read back by `Util.ParseFakeParcelID`'s five-argument body (2521-2528)"
        );
        assert_eq!(
            ferroan_scene::land_id::build_fake_parcel_id_z(OWN_HANDLE, x, y, z),
            lure,
            "Ferroan's builder and the pin's `Util.BuildFakeParcelID` (2497-2507) agree on the recorded lure id, byte for byte"
        );

        assert_eq!(
            answer_number("request-bytes") as usize,
            REQUEST.len(),
            "the answer describes the request the fixture carries"
        );
        assert_eq!(
            answer_number("request-flags"),
            u64::from(VIA_LURE),
            "the request carries `TeleportFlags.ViaLure`"
        );
        assert_eq!(
            answer_value("request-flag-name"),
            "ViaLure",
            "the flag word's own name in the pin's enum, the second witness beside `fixtures/estate-handler/teleport-flags.json`"
        );
        // The pinned decoder's read-back of the bytes the pinned encoder wrote:
        // what the rig was driven from is what the file carries, so the answer
        // below is an answer to *these* bytes and not to figures beside them.
        assert_eq!(
            answer_value("decoded-agent"),
            answer_value("agent"),
            "the decoder reads the agent back off the bytes it was written from"
        );
        assert_eq!(
            answer_value("decoded-session"),
            answer_value("session"),
            "and the session with it"
        );
        assert_eq!(
            answer_value("decoded-lure"),
            answer_value("lure"),
            "and the lure id"
        );
        assert_eq!(
            answer_number("decoded-flags"),
            answer_number("request-flags"),
            "and the flag word"
        );
        assert_eq!(
            answer_value("sent-other"),
            "-",
            "the region sent the viewer nothing beside the pair, so the two rows below are the whole answer"
        );
        assert_eq!(
            answer_value("grid-god"),
            "0",
            "a normal resident: `IsGridGod` answers true with no handler registered (`Scene.Permissions.cs` 897-910) and `Teleport` folds `Godlike` into the flags at 626-629"
        );
        assert_eq!(
            answer_value("flying"),
            "0",
            "a walking presence, so `TeleportAgentWithinRegion` folds no `IsFlying` at 746-747"
        );
        assert_eq!(
            answer_value("allow-movement"),
            "1",
            "`Teleport` refuses a frozen agent at 656-661"
        );

        let events = answer_rows_for("event");
        assert_eq!(
            events.len(),
            2,
            "the pin answered one start and one local and nothing else"
        );
        assert_eq!(
            events[0].first().map(String::as_str),
            Some("1"),
            "the rows are numbered in the order they went out"
        );
        assert_eq!(
            events[0].get(1).map(String::as_str),
            Some("TeleportStart"),
            "the first is the start"
        );
        assert_eq!(events[1].first().map(String::as_str), Some("2"));
        assert_eq!(
            events[1].get(1).map(String::as_str),
            Some("TeleportLocal"),
            "the second is the local"
        );
        let recorded_start_flags = recorded_number(&events[0], "flags");
        let recorded_local_flags = recorded_number(&events[1], "flags");
        let recorded_position = recorded_vector(&events[1], "position");
        let recorded_look = recorded_vector(&events[1], "look");
        assert_eq!(
            recorded_start_flags, recorded_local_flags,
            "one flag word on both packets, as `TeleportAgentWithinRegion` passes it from `SendTeleportStart` (752) to `SendLocalTeleport` (761)"
        );
        assert_eq!(
            recorded_local_flags,
            answer_number("request-flags"),
            "with `flying` and `grid-god` both 0 the leg folds nothing into the flags, so what went in is what came out"
        );
        assert_eq!(
            recorded_position, LEG_TARGET,
            "the recording lands on the point the lure names, so it is the same target the test above builds"
        );

        // The recorded packet, unedited, over the installed circuit.
        viewer.send_raw(REQUEST).await;

        let starts = viewer.await_id(TeleportStart::ID).await;
        let locals = viewer.await_id(TeleportLocal::ID).await;
        assert_eq!(
            (starts.len(), locals.len()),
            (1, 1),
            "the pin's leg answered one start and one local, and so must this one"
        );
        assert!(
            starts[0].0 < locals[0].0,
            "the start precedes the local, in the order the pin's leg writes them (`EntityTransferModule.cs` 752, 761)"
        );
        assert!(
            viewer.hits(TeleportFailed::ID).is_empty(),
            "the recording is an acceptance, so a refusal on the wire is the wrong answer"
        );
        let sent_start = parse_packet(&starts[0].1)
            .unwrap()
            .decode::<TeleportStart>()
            .unwrap();
        let landed = parse_packet(&locals[0].1)
            .unwrap()
            .decode::<TeleportLocal>()
            .unwrap();
        assert_eq!(
            u64::from(sent_start.info.teleport_flags),
            recorded_start_flags,
            "the start carries the flags the pin recorded"
        );
        assert_eq!(
            landed.info.agent_id, viewer.expect.agent_id,
            "the answer names the circuit's own agent"
        );
        assert_eq!(
            landed.info.location_id, LOCATION_ID,
            "`LLClientView.SendLocalTeleport`'s location id (2299-2306), which the recording's packet carries"
        );
        assert_eq!(
            landed.info.position.to_array(),
            recorded_position,
            "the viewer lands where the pin landed it"
        );
        assert_eq!(
            landed.info.look_at.to_array(),
            recorded_look,
            "and looks where the pin made it look"
        );
        assert_eq!(
            u64::from(landed.info.teleport_flags),
            recorded_local_flags,
            "the local carries the same flag word, `ViaLure` and nothing folded into it"
        );
    }

    /// The five group finance and vote calls answer [`super::SceneReply::Missing`]
    /// and nothing else, whatever the frame holds: the pin's five handlers
    /// (`LLClientView.cs` 11815-11844) invoke events that no module subscribes
    /// at Pin10 `7dbaf74dd6` in any configuration — the declarations are
    /// `IClientAPI.cs` 1007-1015 and `LLClientView.cs` 269-277, and nothing in
    /// the tree joins one — and the five `Send*` methods that would answer them
    /// are dead (1496 and 1552 commented out "not in use and broken"; 1613,
    /// 1636 and 1669 with no caller). The money server that would subscribe is
    /// Q38b to Q38h; until then this arm is the region's whole answer, and the
    /// circuit posts nothing for a `Missing`, which is the silence the money
    /// oracle records over the pin's own `LLClientView`.
    #[test]
    fn the_five_group_finance_and_vote_calls_answer_missing() {
        let frame = ferroan_scene::TerrainFrame::start_without_map().expect("the frame starts");
        let agent = uuid::Uuid::from_u128(0x99);
        let group = uuid::Uuid::from_u128(0x66);
        let request = uuid::Uuid::from_u128(0x77);
        let calls = [
            super::SceneCall::GroupAccountSummary(group),
            super::SceneCall::GroupAccountDetails {
                group,
                request_id: request,
            },
            super::SceneCall::GroupAccountTransactions {
                group,
                request_id: request,
            },
            super::SceneCall::GroupActiveProposals {
                group,
                transaction_id: request,
            },
            super::SceneCall::GroupVoteHistory {
                group,
                transaction_id: request,
            },
        ];
        for call in calls {
            assert!(matches!(
                super::scene_call(&frame, agent, call),
                super::SceneAnswer::Ready(Ok(super::SceneReply::Missing))
            ));
        }
    }

    /// Q930 (P5.112): the release arm is the frame's post and nothing else.
    /// `HandleForceScriptControlRelease` (`LLClientView.cs` 9614-9617) takes the
    /// packet as `_`, and its one subscriber is the agent's own `ScenePresence`
    /// (1372), so there is no gate, no permission and no reply for the region to
    /// add between the circuit's post and the frame's thread. The answer is the
    /// post's and no other: `Applied` once the frame took it, `SceneRefused`
    /// when the inbound queue was full — which at the pin is the same silence a
    /// refusal produces, the button simply not having worked. The behavior the
    /// post reaches is `crates/ferroan-scene`'s, and two of its test modules
    /// carry it: `frame/tests/controls_state.rs` over the recording's driven
    /// rows, and `frame/tests/force_release_stand_up.rs` over the stand-up at
    /// 6574-6575, which the recording cannot drive.
    #[test]
    fn the_force_script_control_release_arm_posts_the_frames_door() {
        let frame = ferroan_scene::TerrainFrame::start_without_map().expect("the frame");
        let agent = uuid::Uuid::from_u128(0x930_0001);
        assert!(
            matches!(
                super::scene_call(&frame, agent, super::SceneCall::ForceScriptControlRelease),
                super::SceneAnswer::Ready(Ok(super::SceneReply::Applied))
            ),
            "the arm posts the frame's door and answers with the post"
        );
    }

    /// Q855 (P5.102): the removal arm carries the circuit's agent and both of
    /// the packet's id lists, in their packet order and nil among them. The same
    /// gap the move's test above names applies here and is wider: the three
    /// removal packets are one arm and one job kind, so a deleted arm, an agent
    /// taken from anywhere but this function's own parameter, or the two lists
    /// swapped stay green in the circuit's suite (which stops at the `SceneCall`
    /// it posts) and in the scene's (which starts from the job an arm would have
    /// handed over). `Scene.RemoveInventoryItem` and `Scene.RemoveInventoryFolder`
    /// (`Scene.Inventory.cs` 1862 and 1874) each give `remoteClient.AgentId` to
    /// the one delete, and `HandleRemoveInventoryObjects` (10575-10590) raises
    /// the folder event before the item event, so the order the two lists arrive
    /// in is the order the pin deletes them in.
    #[test]
    fn the_inventory_remove_arm_carries_the_circuits_agent_and_both_lists() {
        let frame = ferroan_scene::TerrainFrame::start_without_map().expect("the frame");
        let mut inbox = frame
            .inventory_op_inbox()
            .expect("the frame hands out its inventory inbox");
        let remover = uuid::Uuid::from_u128(0x855_0001);
        let stranger = uuid::Uuid::from_u128(0x855_0002);
        let folders = vec![
            uuid::Uuid::from_u128(0x855_0010),
            uuid::Uuid::nil(),
            uuid::Uuid::from_u128(0x855_0011),
        ];
        let items = vec![
            uuid::Uuid::from_u128(0x855_0040),
            uuid::Uuid::from_u128(0x855_0041),
        ];
        let _answer = super::scene_call(
            &frame,
            remover,
            ferroan_client::SceneCall::InventoryRemove(ferroan_scene::inventory_ops::RemoveItems {
                folders: folders.clone(),
                items: items.clone(),
                // 284 raises both events (10584 and 10589).
                folder_event: true,
                item_event: true,
            }),
        );
        let job = inbox.try_recv().expect("the arm queued the removal");
        let ferroan_scene::inventory_ops::OpJob::Remove(job) = job else {
            panic!("a removal call queues a removal job");
        };
        assert_eq!(
            job.actor, remover,
            "the circuit's agent and not another, and not {stranger}"
        );
        assert_eq!(
            job.folders, folders,
            "every folder id, in packet order and nil among them: the arm does not check them, the worker does"
        );
        assert_eq!(job.items, items, "every item id, in packet order");
        assert!(
            job.folder_event && job.item_event,
            "both of the packet's event bits travel with the lists: the arm does not read them to decide either"
        );
        assert!(
            inbox.try_recv().is_err(),
            "one call is one job and not one per list"
        );
    }

    /// Q929: the two gesture arms carry the circuit's agent and every block's item
    /// id, in packet order and nil among them, and differ in the one field the job
    /// carries. The gap the move's and the removal's tests name applies here and is
    /// wider, because these are the only two arms whose jobs differ by a bool and a
    /// swap of the two stays green everywhere else: the circuit's suite stops at the
    /// `SceneCall` it posts, and the region's whole-way test sends its 317 over a
    /// row the 316 left at two bits and asserts `Flags=2`, so it reddens on a swap
    /// — but only because it happened to seed such a row. This test is the one that
    /// says which arm is which without depending on a fixture's choice.
    ///
    /// The nil is the other half. `HandleActivateGestures` (11504-11518) raises one
    /// event per block whatever the id, and the module's `GetItem` at 86 asks for
    /// it and takes the null branch at 92-94, so an arm that dropped nils would post
    /// a shorter list and the log line the pin writes would never be written.
    #[test]
    fn the_gesture_arms_carry_the_circuits_agent_and_every_block() {
        let frame = ferroan_scene::TerrainFrame::start_without_map().expect("the frame");
        let mut inbox = frame
            .inventory_op_inbox()
            .expect("the frame hands out its inventory inbox");
        let actor = uuid::Uuid::from_u128(0x929_0001);
        let stranger = uuid::Uuid::from_u128(0x929_0002);
        let items = vec![
            uuid::Uuid::from_u128(0x929_0040),
            uuid::Uuid::nil(),
            uuid::Uuid::from_u128(0x929_0041),
        ];
        for (call, active) in [
            (
                ferroan_client::SceneCall::ActivateGestures(items.clone()),
                true,
            ),
            (
                ferroan_client::SceneCall::DeactivateGestures(items.clone()),
                false,
            ),
        ] {
            let _answer = super::scene_call(&frame, actor, call);
            let job = inbox.try_recv().expect("a gesture call queues a job");
            let ferroan_scene::inventory_ops::OpJob::Gesture(job) = job else {
                panic!("a gesture call queues a gesture job");
            };
            assert_eq!(
                job.actor, actor,
                "the circuit's agent and not another, and not {stranger}"
            );
            assert_eq!(
                job.items, items,
                "every block's item id, in packet order and nil among them: the arm filters nothing, the module's null branch does the work"
            );
            assert_eq!(
                job.active, active,
                "the arm's own bit: a 316 sets it and a 317 clears it"
            );
        }
        assert!(
            inbox.try_recv().is_err(),
            "two calls are two jobs and not one per block"
        );
    }

    /// Q855, the arm's half of the idless packet: a removal whose two lists are
    /// empty still travels with both event bits set, because the bits are the
    /// packet's id's and not the lengths of the lists it carried. The populated
    /// case above asserts those two bits as well, but over three folders and two
    /// items, so it stays green when the arm decides them by asking the lists —
    /// an emptiness check on each — and that reading spends neither request
    /// where the pin spends both: `fixtures/give/cases.json`'s `remove-no-ids`
    /// runs both pinned scene methods over two empty lists and records
    /// `calls: ["deleteFolders", "deleteItems"]`. The frame's own copy of the
    /// two fields is `crates/ferroan-scene/src/frame.rs` 8577-8578, which this
    /// arm reaches, so this is the test that reddens when either moves.
    #[test]
    fn an_idless_removal_travels_the_arm_with_both_events_still_set() {
        let frame = ferroan_scene::TerrainFrame::start_without_map().expect("the frame");
        let mut inbox = frame
            .inventory_op_inbox()
            .expect("the frame hands out its inventory inbox");
        let remover = uuid::Uuid::from_u128(0x855_0003);
        let _answer = super::scene_call(
            &frame,
            remover,
            ferroan_client::SceneCall::InventoryRemove(ferroan_scene::inventory_ops::RemoveItems {
                folders: vec![],
                items: vec![],
                folder_event: true,
                item_event: true,
            }),
        );
        let job = inbox.try_recv().expect("the arm queued the idless removal");
        let ferroan_scene::inventory_ops::OpJob::Remove(job) = job else {
            panic!("an idless removal still queues a removal job");
        };
        assert_eq!(job.actor, remover, "the circuit's authenticated agent");
        assert!(
            job.folders.is_empty() && job.items.is_empty(),
            "and both lists empty, the frame not filtering them"
        );
        assert!(
            job.folder_event && job.item_event,
            "both events still travel with no list to raise them from"
        );
    }
}
