// Copyright (c) 2026 Ferroan contributors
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
            let arrival = frame.arrive(
                agent,
                ferroan_scene::Presence {
                    position: pose.position,
                    rotation: pose.rotation,
                    velocity: pose.velocity,
                    control_flags: pose.control_flags,
                    draw_distance: pose.draw_distance,
                },
                look_at,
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
        // packet, `HandleSetGroupAcceptNotices` (12105-12115), is not routed
        // here: P5.24c (Q759) names that handler and owns it.
        SceneCall::ActivateGroup(_)
        | SceneCall::GroupMembers(_)
        | SceneCall::GroupNames(_)
        | SceneCall::GroupProfile(_)
        | SceneCall::GroupTitles(_)
        | SceneCall::GroupNoticesList(_)
        | SceneCall::GroupNotice(_) => SceneAnswer::Ready(Ok(SceneReply::Missing)),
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
    use ferroan_client::{
        ArrivalConfig, CircuitExpect, CircuitServer, HomeOutcome, HomeSource,
        LandmarkRegionOutcome, LandmarkRegionSource, ServerTeleportHub, TeleportNameOutcome,
        TeleportNameSource, TeleportRegion, VIA_LOCATION, VIA_LOGIN,
    };
    use ferroan_protocol::msgs::{
        RegionHandshake, TeleportFailed, TeleportLocal, TeleportLureRequest, TeleportStart,
        UseCircuitCode,
    };
    use ferroan_protocol::{Msg, build_packet, parse_packet};
    use ferroan_scene::ServerTeleport;
    use std::future::Future;
    use std::pin::Pin;
    use std::sync::{Arc, Mutex};
    use std::time::{Duration, Instant};
    use tokio::net::UdpSocket;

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

    /// The three grid reads `CircuitServer::install_server_teleport` takes and a
    /// lure never reaches: `ServerTeleport::Region` carries its own handle, so
    /// the leg resolves nothing (`EntityTransferModule.Teleport` 604-640 reads
    /// the handle and the position and sends). Every answer here is the one that
    /// sends no packet, so a mis-wired lure surfaces as a silence on the socket
    /// and not as a region this test invented.
    struct NoGrid;

    impl HomeSource for NoGrid {
        fn home(&self, _agent: Uuid) -> Pin<Box<dyn Future<Output = HomeOutcome> + Send + '_>> {
            Box::pin(std::future::ready(HomeOutcome::Failed))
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
        /// The production install, in the order `startup.rs` 2023-2039 makes it:
        /// the frame's sink pointed at the hub's own `deliver`, the hub and the
        /// three grid reads seated on the circuit server, the frame's
        /// scene-call door armed, and then one serve. Nothing here records a
        /// command. The only witness is what arrives on the socket, which is
        /// what the review's third FIX asks for.
        async fn open(frame: Arc<TerrainFrame>, agent: Uuid) -> Self {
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
            circuit.set_login_scene(Arc::new(move |agent, call| {
                scene_call(&scene_frame, agent, call)
            }));
            circuit.install_server_teleport(
                hub,
                Arc::new(NoGrid),
                Arc::new(NoGrid),
                Arc::new(NoGrid),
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
                source_hop: None,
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
