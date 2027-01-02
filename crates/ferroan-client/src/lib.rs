// Copyright (c) 2026 Ferroan contributors
// SPDX-License-Identifier: MIT

//! The region side of one LLUDP circuit, the seed capability and an event queue.
//!
//! Category token buckets gate resends, land and task sends. Empty event polls
//! wait for the C# hold deadline.

#![cfg_attr(test, allow(clippy::unwrap_used, clippy::expect_used, clippy::panic))]

mod agent_animations;
mod appearance;
mod arrival;
mod caps;
mod chat;
mod circuit;
mod cross_attachment;
mod datagram_log;
mod entity_feed;
mod estate_owner_message;
pub mod friends;
mod group_chat;
mod group_notice_attachment;
mod group_notice_send;
mod map_items;
mod material;
mod task_batch;
pub use material::{Face, packet as material_packet};
pub use task_batch::{TaskBatch, TaskPackets, object_animation_payload, object_property_packets};
mod event_queue;
mod handshake;
mod json_rpc_root;
mod name_prefix;
mod names;
mod private_message;
mod return_hop;
mod server_teleport;
mod source_hop;
mod teleport;
mod throttle;
mod viewer_bakes;
mod world_map;

pub use agent_animations::{AgentAnimations, Anim};
pub use appearance::{
    AvatarWire, DEFAULT_TEXTURE as DEFAULT_AVATAR_TEXTURE, LiveAvatar, StoredAppearance,
};
pub use arrival::{
    ArrivalConfig, LandLayer, ParcelOverlayChunk, VIA_LOGIN, land_at_complete, land_at_initial,
};
pub use caps::{
    CapAnswer, CapExchange, CapGrantSet, CapService, CapTarget, CapsError, CapsRegistry,
    CapsServer, SeedFlags, UploaderRoutes,
};
pub use chat::{
    AudienceSource, ChatAudience, ChatListener, deliver_npc_chat, deliver_object_chat,
    deliver_script_say,
};
pub use circuit::{
    AddedPrim, AgentMotionUpdate, AppearanceUpdate, CircuitError, CircuitExpect, CircuitServer,
    CircuitStop, CircuitTiming, CreateWriteSlots, ExtraPhysicsUpdate, FlagUpdate,
    GROUP_ANSWER_PARTS, InventoryRez, LoginPose, LoginReservation, LoginScene,
    MAX_CREATE_WRITE_SLOTS, MAX_NAME_REPLIES, MovementComplete, ObjectEdit, ObjectSurface,
    PENDING_LOGINS, ParcelQuery, PermissionUpdate, RootArrival, SceneAgentData, SceneAnswer,
    SceneAvatarInterestsUpdate, SceneAvatarNotes, SceneAvatarProfile, SceneAvatarPropertiesUpdate,
    SceneCall, SceneClassifiedInfo, SceneDeparture, SceneGroupInvitee, SceneGroupMember,
    SceneGroupMembership, SceneGroupNotice, SceneGroupProfile, SceneGroupReply, SceneGroupRole,
    SceneGroupRoleMember, SceneGroupSettings, SceneGroupTitle, SceneGroupUpdate, SceneMove,
    ScenePickInfo, ScenePickerUser, ScenePresenceNotifications, SceneRefused, SceneReply,
    SceneResult, SceneUserInfo, ShapeUpdate, TeleportRequest, UdpCounters, ViewerAddresses,
    WriteHold, WriteHoldRelease, avatar_groups_reply_event, avatar_interests_packet,
    avatar_properties_packet,
};
pub use cross_attachment::CrossAttachment;
pub use entity_feed::{
    AVATAR_TERSE_LEN, AvatarPacket, EntityFeed, EntityUpdates, PropertySend, agent_alert,
    agent_alert_message, alert_message, attached_sound, attached_sound_gain_change,
    avatar_animation, blue_box_message, coarse_update, kill_packets, preload_sound, restart_notice,
    triggered_sound,
};
pub use estate_owner_message::{
    EstateAccessDeltaMessage, EstateBlueBoxMessage, EstateChangeInfoMessage,
    EstateExperienceDeltaMessage, RegionDebugMessage, RegionTerrainMessage, SetRegionInfoMessage,
    SimulatorBlueBoxMessage, TelehubMessage, TerrainHeightsMessage, TerrainTextureMessage,
};
pub use event_queue::{EventQueueError, windlight_refresh_event};
pub use group_chat::{
    DIALOG_SESSION_ADD, DIALOG_SESSION_DROP, DIALOG_SESSION_GROUP_START, DIALOG_SESSION_SEND,
    Packet as GroupChatPacket, is_session_dialog,
};
pub use group_notice_attachment::{
    DIALOG_GROUP_NOTICE_INVENTORY_ACCEPTED, DIALOG_GROUP_NOTICE_INVENTORY_DECLINED,
    Packet as GroupNoticeAttachmentPacket,
};
pub use group_notice_send::{DIALOG_GROUP_NOTICE, Packet as GroupNoticeSendPacket};
pub use handshake::{HandshakeConfig, StoredHandshake};
pub use map_items::{MapItem, item_replies, item_type};
pub use name_prefix::{QueryKey, culture_lower};
pub use names::{
    MAX_CIRCUIT_LOOKUPS, MAX_NAME_CACHE, MAX_NAME_LOOKUPS, NameFuture, NameSource, RegionNames,
    UserName,
};
pub use private_message::{
    DIALOG_BUSY_AUTO_RESPONSE, DIALOG_MESSAGE_FROM_AGENT, DIALOG_MESSAGE_FROM_OBJECT,
    DIALOG_START_TYPING, DIALOG_STOP_TYPING, Packet as PrivateMessagePacket, SYSTEM_NAME,
    UNDELIVERED_TEXT, is_answered_dialog, is_private_dialog,
};
pub use return_hop::{ROOT_WAIT, ReturnPose, ReturnSlot, UPDATE_WAIT};
pub use server_teleport::{
    GridRow, HomeFailedRead, HomeInfo, HomeOutcome, HomeSource, HomeUser, LandmarkAssetOutcome,
    LandmarkAssetSource, LandmarkRegionOutcome, LandmarkRegionSource, Read, RegionHandleOutcome,
    RegionHandleSource, SERVER_TELEPORT_QUEUE, ServerTeleportCommand, ServerTeleportHub,
    TeleportLandmarkDestination, TeleportNameDestination, TeleportNameOutcome, TeleportNameSource,
    home_outcome, landmark_asset_outcome, landmark_region_outcome, region_handle_outcome,
};
pub use source_hop::{
    CONNECT_INNER, DestinationCorner, FinishEvent, HopOut, HopPose, HopRequest, INTERNAL,
    NOT_FOUND, RESOLVE_FAILED, SourceHop, caps_seed, connect_reason, destination_corner,
    offline_map_block, report_unknown_region, teleport_finish_event,
};
pub use teleport::{IS_FLYING, TeleportRegion, VIA_LOCATION, compare_region_handles};
pub use throttle::{
    CLIENT_MAX_BPS, CLIENT_MAX_BPS_RANGE, CircuitThrottle, LEGACY_REGION_SIZE, SCENE_MAX_BPS,
    ThrottleShare, child_throttle_factor,
};
pub use viewer_bakes::{BakeSnapshot, CacheItem, TEXTURE_COUNT, WornLayer};
pub use world_map::{
    CircuitWorldMap, MAX_MAP_NAME_QUEUE, MAX_NAME_SEARCH, MapBlockRequestData, MapBlockRequested,
    MapBlockRow, MapBlockSource, MapNameRequestData, MapNameRequested, MapNameSource,
    MapSearchAlert, NO_MATCHES_ALERT, REGION_SIZE, SHORT_NAME_ALERT, WorldMap,
};
